//! Giving memory back while nothing is drawn. What a trim drops is made again
//! by the next frame that needs it, so a trim never changes a pixel.

use std::collections::BinaryHeap;

use crate::layout_cache::LayoutCache;
use crate::shared::Shared;
use crate::tree::{NONE, Node, TextNode, Ui};

/// How much [`Ui::trim_memory`] gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    /// The window is shown and nothing has moved for a while. Drops the spare
    /// buffers, the shaped text that no node shows and the room of removed
    /// nodes. The next frame encodes nothing more than it would have. A
    /// renderer drops its GPU buffers too, and copies them anew for that frame.
    Idle,
    /// Nobody sees the window. Drops, on top of [`Trim::Idle`], everything that
    /// can be made again from the tree: the instances of every layer, and the
    /// glyphs and icons in the atlases. The next frame encodes every layer.
    Hidden,
}

/// Free room in the node arena below which it is not worth a copy of the arena.
const SPARE_NODES: usize = 64;

impl Ui {
    /// Gives memory back that the page does not need while it stands still.
    /// The platform's window calls it by itself: a moment after the last
    /// frame, and when the window is hidden. A renderer must not draw between
    /// a [`Trim::Hidden`] and the next [`Ui::prepare`].
    pub fn trim_memory(&mut self, how: Trim) {
        if how == Trim::Hidden {
            self.drop_drawing();
            self.empty_queues();
        }
        self.shapes.drop_unused();
        self.scratch = Vec::new();
        self.encode_changed = Vec::new();
        self.freed_instances = Vec::new();
        self.in_place_job = Default::default();
        self.drop_kept();
        self.layout_asked.shrink_to_fit();
        self.layout_scratch = Default::default();
        self.paint_dirty.shrink_to_fit();
        self.layout_changes.shrink_to_fit();
        for layer in &mut self.layers {
            layer.spare = Vec::new();
            layer.spare_cmds = Vec::new();
            layer.dirty.shrink_to_fit();
            layer.instances.shrink_to_fit();
        }
        self.trim_nodes();
    }

    /// Drops what the tree can draw again, and asks for the frame that does.
    fn drop_drawing(&mut self) {
        for layer in self.layers.iter_mut().filter(|l| l.live) {
            layer.instances = Vec::new();
            layer.cmds = Vec::new();
            layer.mark_whole();
        }
        self.plan = Vec::new();
        self.text.release();
        // What found no room before has an empty atlas now.
        self.text.out_of_room();
        self.atlas_owed = false;
        self.atlas_hold = None;
        self.glyph_memo.clear();
        self.icon_masks = Default::default();
        self.wants_frame = true;
    }

    /// Lays out what changed and empties the queues of paint, so that none names
    /// a freed node. No frame may come for as long as the window is hidden.
    /// Every layer is to be encoded whole, which draws what the queues held.
    fn empty_queues(&mut self) {
        self.lay_out();
        for n in std::mem::take(&mut self.paint_dirty) {
            self.nodes[n as usize].paint_queued = false;
        }
        for layer in &mut self.layers {
            layer.dirty = Vec::new();
        }
    }

    /// Gives back what removed nodes and layers left for new ones.
    fn drop_kept(&mut self) {
        (self.spare_texts, self.spare_styles) = (Vec::new(), Vec::new());
        self.styles.clear();
        self.paints.clear();
        for &n in &self.free {
            let node = &mut self.nodes[n as usize];
            (node.children, node.cache) = (Vec::new(), LayoutCache::new());
        }
        for layer in self.layers.iter_mut().filter(|l| !l.live) {
            (layer.instances, layer.cmds, layer.dirty) = (Vec::new(), Vec::new(), Vec::new());
        }
        self.kept_layers = 0;
    }

    /// Cuts the freed slots at the end of the node arena off. Only when no
    /// queue holds a node by its slot: a queue may still name a freed one.
    fn trim_nodes(&mut self) {
        let quiet = !self.layout_dirty
            && self.layout_changes.is_empty()
            && self.layout_queue.is_empty()
            && self.paint_dirty.is_empty()
            && self.layers.iter().all(|l| !l.live || l.dirty.is_empty());
        if !quiet {
            return;
        }
        let kept = self.nodes.iter().rposition(|n| n.live).map_or(0, |last| last + 1);
        let cut = self.nodes.len() - kept;
        if cut > 0 {
            // A new node in one of these slots gets a generation none of them had, so an old id stays stale.
            let newest = self.nodes[kept..].iter().map(|n| n.generation).max().unwrap_or(0);
            self.first_generation = self.first_generation.max(newest.wrapping_add(1));
            self.nodes.truncate(kept);
            self.free.retain(|&n| (n as usize) < kept);
            self.free.shrink_to_fit();
        }
        if self.nodes.capacity() - self.nodes.len() > SPARE_NODES.max(self.nodes.len() / 4) {
            self.nodes.shrink_to_fit();
        }
        self.layout_queue = BinaryHeap::new();
    }
}

impl Node {
    /// Drops what a freed node holds on the heap, and with it what the app's
    /// closures captured. Only the room of its layout cache stays, for the node
    /// that takes the slot, until a trim. Its text part goes to the caller.
    pub(crate) fn let_go(&mut self) -> Option<Box<TextNode>> {
        self.live = false;
        self.style = Shared::default();
        self.paint = Shared::default();
        self.grid = None;
        self.hover = None;
        self.active = None;
        self.focus = None;
        self.transition = None;
        self.anim = None;
        self.handlers = None;
        self.input = None;
        self.painter = None;
        self.access = None;
        self.cache.reset();
        debug_assert!(self.parent != NONE, "a root is never freed");
        self.text.take()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::scene::{Instance, buffer_room};
    use crate::text::FakeText;
    use crate::{El, NodeId, canvas, div, rgb, size, text};

    fn ui(page: El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
        ui.prepare();
        ui
    }

    fn rows(n: usize) -> El {
        div().flex_col().children((0..n).map(|i| text(format!("row {i}")).bg(rgb(i as u32))))
    }

    fn drawn(ui: &Ui) -> Vec<Vec<Instance>> {
        (0..ui.layer_slots() as u32).map(|l| ui.layer_instances(l).0.to_vec()).collect()
    }

    fn add(ui: &mut Ui, el: El) -> NodeId {
        ui.append(ui.root(), el).expect("appended")
    }

    #[test]
    fn an_idle_trim_changes_no_instance_and_wants_no_frame() {
        let mut ui = ui(rows(50));
        let before = drawn(&ui);
        ui.trim_memory(Trim::Idle);
        assert!(!ui.wants_frame());
        assert!(drawn(&ui) == before);
    }

    #[test]
    fn a_hidden_trim_holds_no_instance_and_the_next_frame_draws_the_same() {
        let mut ui = ui(rows(50));
        let before = drawn(&ui);
        ui.trim_memory(Trim::Hidden);
        assert!(drawn(&ui).iter().all(Vec::is_empty) && ui.plan().is_empty());
        assert!(ui.wants_frame());
        ui.prepare();
        assert!(drawn(&ui) == before);
    }

    #[test]
    fn the_room_of_a_closed_page_is_given_back() {
        let mut ui = ui(div());
        let few = ui.nodes.len();
        let page = add(&mut ui, rows(5_000));
        ui.prepare();
        ui.remove(page);
        ui.prepare();
        assert!(ui.nodes.capacity() > 5_000);
        ui.trim_memory(Trim::Idle);
        assert_eq!(ui.nodes.len(), few);
        assert!(ui.nodes.capacity() <= few + SPARE_NODES);
        assert!(ui.free.iter().all(|&n| (n as usize) < few));
    }

    #[test]
    fn what_removed_nodes_left_for_new_ones_is_given_back() {
        let row = |i: usize| div().layer().child(text(format!("row {i}")).text_sm()).child(div().w(4.).h(4.));
        let mut ui = ui(div());
        let page = add(&mut ui, div().flex_col().children((0..20).map(row)));
        // It is after the page, so the slots of the page's nodes stay when the page goes.
        let last = add(&mut ui, text("last"));
        ui.prepare();
        ui.remove(page);
        ui.prepare();
        assert!(!ui.spare_texts.is_empty() && !ui.spare_styles.is_empty() && ui.kept_layers > 0);
        ui.trim_memory(Trim::Idle);
        assert!(ui.is_live(last));
        assert_eq!((ui.spare_texts.capacity(), ui.spare_styles.capacity(), ui.kept_layers), (0, 0, 0));
        assert!(!ui.free.is_empty());
        assert!(ui.free.iter().all(|&n| ui.nodes[n as usize].children.capacity() == 0));
        let gone = |l: &&crate::tree::Layer| !l.live;
        assert!(ui.layers.iter().filter(gone).count() >= 20);
        assert!(
            ui.layers.iter().filter(gone).all(|l| l.instances.capacity() + l.cmds.capacity() + l.dirty.capacity() == 0)
        );
        // New nodes take the slots, and look as they do on a page of their own.
        let again = add(&mut ui, div().flex_col().children((0..20).map(row)));
        ui.prepare();
        assert!(ui.is_live(again));
    }

    #[test]
    fn an_id_from_before_a_trim_never_names_a_new_node() {
        let mut ui = ui(div());
        let mut old = Vec::new();
        for _ in 0..5 {
            let id = add(&mut ui, text("x"));
            assert!(!old.contains(&id), "an id came back");
            old.push(id);
            ui.prepare();
            ui.remove(id);
            ui.prepare();
            ui.trim_memory(Trim::Idle);
        }
        add(&mut ui, text("new"));
        assert!(old.iter().all(|&id| !ui.is_live(id)));
    }

    #[test]
    fn a_page_closed_in_a_hidden_window_is_given_back_with_no_frame() {
        let mut ui = ui(div());
        let few = ui.nodes.len();
        let id = add(&mut ui, rows(10));
        ui.prepare();
        ui.remove(id);
        ui.trim_memory(Trim::Idle);
        assert!(ui.nodes.len() > few, "a queue still names the freed nodes");
        ui.trim_memory(Trim::Hidden);
        assert_eq!(ui.nodes.len(), few);
        ui.prepare();
    }

    #[test]
    fn a_removed_node_lets_go_of_what_its_painter_captured() {
        let mut ui = ui(div());
        let held = Rc::new(());
        let inside = held.clone();
        let id = add(
            &mut ui,
            canvas(move |_| {
                let _ = &inside;
            }),
        );
        assert_eq!(Rc::strong_count(&held), 2);
        ui.remove(id);
        assert_eq!(Rc::strong_count(&held), 1);
    }

    #[test]
    fn a_still_layer_gives_its_second_buffer_back_while_the_window_animates() {
        let mut ui = ui(div());
        let page = add(&mut ui, rows(200).layer());
        let hot = add(&mut ui, div().w(5.).h(5.).bg(rgb(1)));
        ui.prepare();
        // More rows than are written in place, so the encode is a partial one.
        for n in ui.children(page).iter().take(120).copied().collect::<Vec<_>>() {
            ui.set_text(n, "a longer row than it was");
        }
        ui.prepare();
        let layer = ui.nodes[page.idx as usize].own_layer as usize;
        let before = ui.layer_instances(layer as u32).0.to_vec();
        assert!(ui.layers[layer].spare.capacity() > 0, "a partial encode keeps the old buffer");
        for step in 0..60 {
            ui.set_bg(hot, rgb(step));
            ui.prepare();
        }
        assert!(ui.layers[layer].spare.capacity() > 0, "it may be used again soon");
        for step in 0..180 {
            ui.set_bg(hot, rgb(step));
            ui.prepare();
        }
        assert_eq!((ui.layers[layer].spare.capacity(), ui.layers[layer].spare_cmds.capacity()), (0, 0));
        assert!(ui.layer_instances(layer as u32).0 == before);
    }

    #[test]
    fn a_big_buffer_has_at_most_an_eighth_to_spare() {
        assert_eq!(buffer_room(64), 64);
        assert_eq!(buffer_room(65), 128);
        assert_eq!(buffer_room(64 << 10), 64 << 10);
        for bytes in [(64 << 10) + 64, 100_000, 1 << 20, (1 << 20) + 64, 41_529_024] {
            let room = buffer_room(bytes);
            assert!(room >= bytes && room - bytes <= bytes / 8, "{room} bytes for {bytes}");
            assert_eq!(room % 4, 0, "a renderer copies whole words");
        }
    }

    #[test]
    fn a_trim_keeps_the_shapes_on_the_page_and_drops_the_others() {
        let mut ui = ui(div().child(text("stays")));
        let gone = add(&mut ui, text("goes"));
        ui.prepare();
        ui.remove(gone);
        ui.prepare();
        let before = ui.shapes.len();
        ui.trim_memory(Trim::Idle);
        assert!(ui.shapes.len() < before && ui.shapes.len() >= 1);
    }
}
