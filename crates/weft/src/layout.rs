//! Taffy on Weft's own node storage. Each node keeps the questions its parent
//! asked it and the answers (see `layout_cache`). A change marks the node. The
//! next pass asks the node its old questions again, and goes up to the parent
//! only when an answer differs, so a box that keeps its answers ends the pass.

use taffy::prelude::{AvailableSpace, NodeId as TaffyId};
use taffy::style::{Display, Position};
use taffy::{
    CacheTree, LayoutBlockContainer, LayoutContainingBlock, LayoutFlexboxContainer, LayoutInput,
    LayoutOutput, LayoutPartialTree, RunMode, TraversePartialTree, compute_block_layout, compute_cached_layout,
    compute_flexbox_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
};

use std::rc::Rc;

use crate::grid_layout::compute_grid;
use crate::layout_cache::Answer;
use crate::rich::shape_text;
use crate::text::{LineSpan, ShapeCache, ShapedRun, TextBackend, TextStyle, breaks_alike, limit_lines, min_content_width, wrap_lines};
use crate::tree::{NONE, Node, TextNode, Ui};

/// The Taffy id of node `n`: its slot in the lower 32 bits, its generation in
/// the upper 32. A node that takes a freed slot has another id, so an answer
/// that lists nodes does not look the same when one is swapped for another.
pub(crate) fn taffy_id(nodes: &[Node], n: u32) -> TaffyId {
    TaffyId::from(u64::from(nodes[n as usize].generation) << 32 | u64::from(n))
}

/// The slot of the node a Taffy id names.
#[inline]
pub(crate) fn ix(id: TaffyId) -> usize {
    u64::from(id) as u32 as usize
}

pub struct ChildIter<'a> {
    nodes: &'a [Node],
    children: std::slice::Iter<'a, u32>,
}

impl Iterator for ChildIter<'_> {
    type Item = TaffyId;
    fn next(&mut self) -> Option<TaffyId> {
        self.children.next().map(|&c| taffy_id(self.nodes, c))
    }
}

impl TraversePartialTree for Ui {
    type ChildIter<'a> = ChildIter<'a>;

    fn child_ids(&self, id: TaffyId) -> Self::ChildIter<'_> {
        ChildIter { nodes: &self.nodes, children: self.nodes[ix(id)].children.iter() }
    }

    fn child_count(&self, id: TaffyId) -> usize {
        self.nodes[ix(id)].children.len()
    }

    fn get_child_id(&self, id: TaffyId, index: usize) -> TaffyId {
        taffy_id(&self.nodes, self.nodes[ix(id)].children[index])
    }
}

impl LayoutPartialTree for Ui {
    type CoreContainerStyle<'a> = &'a taffy::Style;
    type CustomIdent = <taffy::Style as taffy::CoreStyle>::CustomIdent;

    fn get_core_container_style(&self, id: TaffyId) -> Self::CoreContainerStyle<'_> {
        &self.nodes[ix(id)].style
    }

    fn set_unrounded_layout(&mut self, id: TaffyId, layout: &taffy::Layout) {
        self.work.nodes_laid_out += 1;
        // Taffy takes a percent of a negative content box as a negative size, as in a flex item whose padding is larger than
        // its row. A box is never negative, so the size is clamped here.
        let layout = &taffy::Layout { size: taffy::Size { width: layout.size.width.max(0.), height: layout.size.height.max(0.) }, ..*layout };
        let node = &mut self.nodes[ix(id)];
        let placed = node.layout.location != layout.location || node.layout.size != layout.size;
        let moved = placed || node.layout.scrollable_overflow_rect != layout.scrollable_overflow_rect;
        node.layout = *layout;
        if moved {
            let parent = node.parent;
            if let Some(t) = node.text.as_deref_mut() {
                t.lines_width = f32::NAN;
            }
            // An input's field is painted in the input's own layer, and clamps
            // its scroll to the box when it is encoded, so the box moving encodes it too.
            let field = node.input.is_some().then(|| node.children[0]);
            let layer = node.layer;
            self.touch_in(ix(id) as u32, layer);
            self.mark_partial(layer);
            if let Some(field) = field {
                self.touch(field);
                let field_layer = self.nodes[field as usize].layer;
                self.mark_partial(field_layer);
            }
            if placed {
                self.hit_stale(parent);
            }
        }
    }

    fn compute_child_layout(&mut self, id: TaffyId, inputs: LayoutInput) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return taffy::compute_hidden_layout(self, id);
        }
        compute_cached_layout(self, id, inputs, |ui, id, inputs| {
            #[cfg(test)]
            {
                ui.computed += 1;
            }
            let i = ix(id);
            if ui.nodes[i].text.is_some() {
                let Ui { nodes, text, shapes, frame, work: stats, .. } = ui;
                let node = &mut nodes[i];
                let style = &node.style;
                let t = node.text.as_deref_mut().unwrap();
                return compute_leaf_layout(inputs, style, |_, _| 0., |known, available| {
                    measure_text(t, &mut **text, shapes, *frame, &mut stats.shapes, known, available)
                });
            }
            let placed = ui.work.nodes_laid_out;
            let is_grid = ui.nodes[i].grid.as_ref().is_some_and(|g| g.container);
            let mut output = match ui.nodes[i].style.display {
                Display::None => return taffy::compute_hidden_layout(ui, id),
                Display::Flex => compute_flexbox_layout(ui, id, inputs),
                _ if is_grid => compute_grid(ui, id, inputs),
                _ => compute_block_layout(ui, id, inputs, None),
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(ui, id, &mut output);
            } else if ui.work.nodes_laid_out != placed {
                // Taffy places the insides of baseline-aligned items even to measure their row.
                ui.nodes[i].cache.outdate_last();
            }
            output
        })
    }
}

pub(crate) fn ensure_run(t: &mut TextNode, backend: &mut dyn TextBackend, shapes: &mut ShapeCache, frame: u64, count: &mut u32) {
    if t.run.is_none() {
        *count += 1;
        t.run = Some(shape_text(t.font, t.style.size, &t.text, &t.spans, backend, shapes, frame));
    }
}

/// The shaped "…" of a text with a line limit. `None` for a text without one.
pub(crate) fn ellipsis_run(t: &TextNode, backend: &mut dyn TextBackend, shapes: &mut ShapeCache, frame: u64) -> Option<Rc<ShapedRun>> {
    (t.style.max_lines > 0).then(|| shapes.shape(backend, t.font, t.style.size, "\u{2026}", frame))
}

/// Lines for `width`. With `ellipsis`, the text's line limit applies and the
/// last line ends in the ellipsis when text is left out.
pub(crate) fn ensure_lines(t: &mut TextNode, width: f32, ellipsis: Option<&Rc<ShapedRun>>) {
    match ellipsis {
        Some(ellipsis) => ensure_limited_lines(t, width, ellipsis),
        None => ensure_unlimited_lines(t, width),
    }
}

fn ensure_limited_lines(t: &mut TextNode, width: f32, ellipsis: &Rc<ShapedRun>) {
    if t.lines_width == width {
        return;
    }
    let run = t.run.as_ref().expect("shaped before lines");
    let cut = limit_lines(run, &t.text, t.style.wrap, t.style.max_lines as usize, width, ellipsis.width, &mut t.lines);
    t.cut = cut.then(|| ellipsis.clone());
    t.lines_width = width;
}

/// Lines for `width` of a text with no line limit. A text that does not wrap
/// is one whole line. A wrapping text is one whole line when it fits and has
/// no newline, and wraps otherwise. Any width other than the one the lines were
/// made for makes new lines, so a stale line is never kept.
fn ensure_unlimited_lines(t: &mut TextNode, width: f32) {
    if t.lines_width == width {
        return;
    }
    let run = t.run.as_ref().expect("shaped before lines");
    if !t.style.wrap || (run.width <= width + 0.01 && !t.text.contains('\n')) {
        t.lines.clear();
        t.lines.push(LineSpan::whole(run));
    } else {
        wrap_lines(run, &t.text, width, &mut t.lines);
    }
    t.lines_width = width;
}

fn measure_text(
    t: &mut TextNode,
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
    count: &mut u32,
    known: taffy::Size<Option<f32>>,
    available: taffy::Size<AvailableSpace>,
) -> taffy::Size<f32> {
    ensure_run(t, backend, shapes, frame, count);
    let line_height = t.style.line_height_px();
    if let (Some(width), Some(height)) = (known.width, known.height) {
        return taffy::Size { width, height };
    }
    let ellipsis = ellipsis_run(t, backend, shapes, frame);
    let run = t.run.as_ref().unwrap();
    let limit = match (known.width, available.width) {
        (Some(w), _) => w,
        (None, AvailableSpace::Definite(w)) => w,
        (None, AvailableSpace::MinContent) => min_content_limit(&t.style, &t.text, run, ellipsis.as_deref()),
        _ => f32::INFINITY,
    };
    ensure_lines(t, limit, ellipsis.as_ref());
    let widest = widest_line(&t.lines, t.cut.is_some(), limit);
    taffy::Size {
        width: known.width.unwrap_or(widest),
        height: known.height.unwrap_or(t.lines.len() as f32 * line_height),
    }
}

/// The width of the widest line of a text laid out at `limit`. A cut text is
/// not wider than `limit`, even when the ellipsis alone is wider.
fn widest_line(lines: &[LineSpan], cut: bool, limit: f32) -> f32 {
    let widest = lines.iter().fold(0f32, |w, l| w.max(l.width));
    if cut { widest.min(limit) } else { widest }
}

/// The width a text with no width given is laid out at for its min-content
/// width: the widest word, or with one line the ellipsis or the whole text,
/// whichever is narrower.
fn min_content_limit(style: &TextStyle, text: &str, run: &ShapedRun, ellipsis: Option<&ShapedRun>) -> f32 {
    match ellipsis {
        Some(e) if !style.wrap || style.max_lines == 1 => e.width.min(run.width),
        _ if style.wrap => min_content_width(run, text),
        _ => f32::INFINITY,
    }
}

/// Whether `set_text` may give `t` the text `new_text`, shaped as `new_run`, by
/// patching its one line and running no layout. A layout would then give the
/// same box and the same one line. That holds when the old text is one whole
/// line that is not cut, the new run has the same width, and the new text has
/// no newline. A text that wraps or has a line limit also needs its glyphs and
/// spaces in the same places: it breaks or is cut at some width, and the
/// answers kept for that width are for the old text.
pub(crate) fn patches_in_place(t: &TextNode, new_run: &ShapedRun, new_text: &str) -> bool {
    let Some(old_run) = t.run.as_deref() else { return false };
    let one_whole_line = t.lines.len() == 1 && t.lines[0] == LineSpan::whole(old_run) && t.cut.is_none() && !t.lines_width.is_nan();
    let breaks_with_width = t.style.wrap || t.style.max_lines > 0;
    one_whole_line
        && new_run.width == old_run.width
        && !new_text.contains('\n')
        && (!breaks_with_width || breaks_alike(old_run, &t.text, new_run, new_text))
}

impl LayoutContainingBlock for Ui {
    type OofItemStyle<'a> = &'a taffy::Style;

    fn get_oof_item_style(&self, id: TaffyId) -> Self::OofItemStyle<'_> {
        &self.nodes[ix(id)].style
    }

    fn clear_hoisted_children(&mut self, id: TaffyId) {
        self.nodes[ix(id)].hoisted.clear();
    }

    fn add_hoisted_children(&mut self, id: TaffyId, hoisted: &[TaffyId]) {
        self.nodes[ix(id)].hoisted.extend_from_slice(hoisted);
    }
}

/// Whether the layout of a node with this style reads the height of its parent:
/// a percent in its height, its least height or its greatest height. Taffy
/// reads the parent's height nowhere else to lay a node out.
fn reads_parent_height(style: &taffy::Style) -> bool {
    let percent = |length: taffy::style::CompactLength| length.tag() == taffy::style::CompactLength::PERCENT_TAG;
    percent(style.size.height.into_raw()) || percent(style.min_size.height.into_raw()) || percent(style.max_size.height.into_raw())
}

/// The question as the cache keeps it: the parent's height is in it only when the node reads it.
fn keyed(style: &taffy::Style, input: &LayoutInput) -> LayoutInput {
    let mut keyed = *input;
    if keyed.parent_size.height.is_some() && !reads_parent_height(style) {
        keyed.parent_size.height = None;
    }
    keyed
}

impl CacheTree for Ui {
    fn cache_get(&mut self, id: TaffyId, input: &LayoutInput) -> Option<LayoutOutput> {
        let node = &mut self.nodes[ix(id)];
        node.cache.get(&keyed(&node.style, input))
    }

    fn cache_store(&mut self, id: TaffyId, input: &LayoutInput, output: LayoutOutput) {
        let node = &mut self.nodes[ix(id)];
        node.cache.store(&keyed(&node.style, input), output)
    }

    fn cache_clear(&mut self, id: TaffyId) {
        self.nodes[ix(id)].cache.clear();
    }
}

impl LayoutFlexboxContainer for Ui {
    type FlexboxContainerStyle<'a> = &'a taffy::Style;
    type FlexboxItemStyle<'a> = &'a taffy::Style;

    fn get_flexbox_container_style(&self, id: TaffyId) -> Self::FlexboxContainerStyle<'_> {
        &self.nodes[ix(id)].style
    }

    fn get_flexbox_child_style(&self, id: TaffyId) -> Self::FlexboxItemStyle<'_> {
        &self.nodes[ix(id)].style
    }
}

impl LayoutBlockContainer for Ui {
    type BlockContainerStyle<'a> = &'a taffy::Style;
    type BlockItemStyle<'a> = &'a taffy::Style;

    fn get_block_container_style(&self, id: TaffyId) -> Self::BlockContainerStyle<'_> {
        &self.nodes[ix(id)].style
    }

    fn get_block_child_style(&self, id: TaffyId) -> Self::BlockItemStyle<'_> {
        &self.nodes[ix(id)].style
    }
}

/// A pass that marks at least one node in this many lays out from the top,
/// as a pass did before the queue. Queueing most of the nodes costs more than that walk.
/// A single mark always takes the queue, so one change lays out only what it changed.
const TOP_DOWN_SHARE: usize = 8;

/// Most layout passes one call of [`Ui::layout`] runs. Opening an anchored
/// overlay under another anchored overlay takes five: measure both, place the
/// outer one, find the inner one placed from the outer one's old place,
/// measure it again and place it, then check it. Five covers one level of
/// nesting in one call, and a move needs no more than that.
const LAYOUT_ROUNDS: usize = 5;

impl Ui {
    /// Lays out what changed since the last call, and places the anchored
    /// overlays. A still page runs no pass.
    pub fn layout(&mut self) {
        for _ in 0..LAYOUT_ROUNDS {
            if self.layout_dirty {
                self.lay_out_once();
            }
            if !self.place_anchored() {
                return;
            }
        }
    }

    /// One layout pass: queues the marked nodes, works through the queue, and
    /// lays out the page and the overlay host if the pass reached them.
    fn lay_out_once(&mut self) {
        self.layout_dirty = false;
        self.hover_stale = true;
        self.work.layout_runs += 1;
        let marks = self.layout_changes.len();
        if marks > 1 && marks * TOP_DOWN_SHARE >= self.nodes.len() {
            self.clear_marked_paths();
            self.lay_out_top(self.root);
            self.lay_out_top(self.overlay_host);
        } else {
            self.queue_changes();
            let (root_reached, host_reached) = self.run_queue();
            if root_reached {
                self.lay_out_top(self.root);
            }
            if host_reached {
                self.lay_out_top(self.overlay_host);
            }
        }
        self.clamp_scrolls();
    }

    /// Clears the caches from each marked node up to the page, for a pass from the top.
    /// The walk stops where it meets a node already cleared, so each node is cleared once.
    fn clear_marked_paths(&mut self) {
        for i in 0..self.layout_changes.len() {
            let mut a = self.layout_changes[i];
            while a != NONE && !self.nodes[a as usize].layout_queued {
                self.nodes[a as usize].layout_queued = true;
                self.nodes[a as usize].cache.clear();
                a = self.nodes[a as usize].parent;
            }
        }
        self.layout_changes.clear();
        for node in &mut self.nodes {
            node.layout_queued = false;
        }
    }

    /// Queues every node marked since the last pass. A node is queued once.
    fn queue_changes(&mut self) {
        for n in std::mem::take(&mut self.layout_changes) {
            if self.nodes[n as usize].layout_queued {
                continue;
            }
            let depth = self.depth_of(n);
            self.enqueue(n, depth);
        }
    }

    /// Takes nodes off the queue, the deepest first, until it is empty. A node
    /// whose answers changed queues its parent. Returns whether the queue
    /// reached the page and the overlay host.
    fn run_queue(&mut self) -> (bool, bool) {
        let (mut root_reached, mut host_reached) = (false, false);
        while let Some((depth, n)) = self.layout_queue.pop() {
            self.nodes[n as usize].layout_queued = false;
            if !self.nodes[n as usize].live {
                continue;
            }
            if n == self.root {
                root_reached = true;
            } else if n == self.overlay_host {
                host_reached = true;
            } else if self.lay_out_node(n) {
                // Only the page and the overlay host have no parent, and they are handled above.
                // So a node here has a parent, and a node with a parent is at least one level down.
                let parent = self.nodes[n as usize].parent;
                self.enqueue(parent, depth - 1);
            }
        }
        (root_reached, host_reached)
    }

    /// Does one node's part of the pass. Returns true when its parent must be asked again.
    fn lay_out_node(&mut self, n: u32) -> bool {
        let i = n as usize;
        if self.nodes[i].style.display == Display::None {
            self.nodes[i].cache.clear();
            return false;
        }
        if self.placed_by_ancestor(n) && self.nodes[i].cache.has_final() {
            // Its place is not in its parent's answers: it is placed again from the top.
            self.ask_again(n);
            self.lay_out_from_top(n);
            return false;
        }
        if self.nodes[i].cache.forgot() || !self.nodes[i].cache.has_final() {
            self.nodes[i].cache.clear();
            return true;
        }
        self.ask_again(n)
    }

    /// Clears the caches between `n` and the page or the overlay host, and queues that top node.
    fn lay_out_from_top(&mut self, n: u32) {
        let mut a = self.nodes[n as usize].parent;
        while a != self.root && a != self.overlay_host {
            debug_assert!(a != NONE, "a node outside the page and the overlay host");
            self.nodes[a as usize].cache.clear();
            a = self.nodes[a as usize].parent;
        }
        self.enqueue(a, 0);
    }

    /// Queues `n` for the pass, once. `NONE` and nodes already queued are skipped.
    fn enqueue(&mut self, n: u32, depth: u32) {
        if n == NONE || !self.nodes[n as usize].live || self.nodes[n as usize].layout_queued {
            return;
        }
        self.nodes[n as usize].layout_queued = true;
        self.layout_queue.push((depth, n));
    }

    /// How many ancestors `n` has.
    fn depth_of(&self, mut n: u32) -> u32 {
        let mut depth = 0;
        while n != NONE && self.nodes[n as usize].parent != NONE {
            n = self.nodes[n as usize].parent;
            depth += 1;
        }
        depth
    }

    /// Whether `n` is placed by a containing block above its parent: a fixed
    /// node, or an absolute one whose parent is not positioned.
    fn placed_by_ancestor(&self, n: u32) -> bool {
        let parent = self.nodes[n as usize].parent;
        match self.nodes[n as usize].style.position {
            Position::Fixed => true,
            Position::Absolute => matches!(self.nodes[parent as usize].style.position, Position::Static),
            Position::Relative | Position::Static | Position::Sticky => false,
        }
    }

    /// Asks `n` its questions again and returns whether an answer the parent
    /// relies on differs from the one kept. The questions stop at the first
    /// that differs. A final layout whose scrollable overflow differs, but
    /// reaches the parent the same way, is not a difference: the node keeps its
    /// new overflow for itself, if it is the last question.
    fn ask_again(&mut self, n: u32) -> bool {
        let mut asked = std::mem::take(&mut self.layout_asked);
        self.nodes[n as usize].cache.take(&mut asked);
        let id = taffy_id(&self.nodes, n);
        let last = asked.len().wrapping_sub(1);
        let mut differs = false;
        for (k, question) in asked.iter().enumerate() {
            let fresh = LayoutPartialTree::compute_child_layout(self, id, question.input);
            match &question.answer {
                Answer::Size(size) => {
                    if !same_size(fresh.size, *size, question.input.axis) {
                        differs = true;
                        break;
                    }
                }
                Answer::Output(kept) => {
                    if fresh == *kept {
                        continue;
                    }
                    if !same_but_overflow(&fresh, kept) || !self.reaches_parent_alike(n, &fresh, kept) {
                        differs = true;
                        break;
                    }
                    if k == last {
                        self.set_own_overflow(n, fresh.scrollable_overflow_rect);
                    }
                }
            }
        }
        asked.clear();
        self.layout_asked = asked;
        differs
    }

    /// Whether the two outputs give their parent the same scrollable overflow
    /// contribution: the same extents, on the axes the node's overflow lets reach
    /// the parent. See [`overflow_reaching_parent`].
    fn reaches_parent_alike(&self, n: u32, fresh: &LayoutOutput, kept: &LayoutOutput) -> bool {
        let style = &self.nodes[n as usize].style;
        let (overflow, contain) = (style.overflow, style.contain);
        overflow_reaching_parent(fresh, overflow, contain) == overflow_reaching_parent(kept, overflow, contain)
    }

    /// Sets the scrollable overflow of `n` as its own layout, through
    /// `set_unrounded_layout`, so that touching and counting stay in one place.
    fn set_own_overflow(&mut self, n: u32, rect: taffy::Rect<f32>) {
        let id = taffy_id(&self.nodes, n);
        let mut layout = self.nodes[n as usize].layout;
        layout.scrollable_overflow_rect = rect;
        LayoutPartialTree::set_unrounded_layout(self, id, &layout);
    }

    /// Lays out a node that has no parent: the page's root or the overlay host.
    fn lay_out_top(&mut self, n: u32) {
        self.nodes[n as usize].cache.clear();
        let size = taffy::Size {
            width: AvailableSpace::Definite(self.viewport.w),
            height: AvailableSpace::Definite(self.viewport.h),
        };
        compute_root_layout(self, taffy_id(&self.nodes, n), size);
    }

    /// Marks every node for layout from scratch. For tests and for comparing
    /// against incremental layout.
    #[cfg(test)]
    pub(crate) fn invalidate_all_layout(&mut self) {
        for n in &mut self.nodes {
            n.cache.clear();
            if let Some(t) = n.text.as_deref_mut() {
                t.lines_width = f32::NAN;
            }
        }
        self.layout_changes.push(self.root);
        self.layout_changes.push(self.overlay_host);
        self.layout_dirty = true;
    }
}

/// Whether a measured size gives the same answer on the axes asked. Taffy
/// only promises the axis asked, so the other one may differ.
fn same_size(fresh: taffy::Size<f32>, kept: taffy::Size<f32>, axis: taffy::RequestedAxis) -> bool {
    match axis {
        taffy::RequestedAxis::Horizontal => fresh.width == kept.width,
        taffy::RequestedAxis::Vertical => fresh.height == kept.height,
        taffy::RequestedAxis::Both => fresh == kept,
    }
}

/// Whether two outputs are the same in everything but their scrollable overflow rectangle.
fn same_but_overflow(fresh: &LayoutOutput, kept: &LayoutOutput) -> bool {
    let mut f = fresh.clone();
    f.scrollable_overflow_rect = kept.scrollable_overflow_rect;
    f == *kept
}

/// The extents a node gives its parent for scrollable overflow, as Taffy's
/// `compute_scrollable_overflow_contribution` takes them from the node: on the
/// axes its overflow lets escape, the rectangle's extents, otherwise its size.
/// Taffy then places the contribution by the node's location. Two outputs with
/// equal extents give the parent the same contribution wherever the parent places
/// the node, so the parent is not asked again.
fn overflow_reaching_parent(output: &LayoutOutput, overflow: taffy::Point<taffy::Overflow>, contain: taffy::Contain) -> [f32; 4] {
    let is_scroll = overflow.x.is_scroll_container() || overflow.y.is_scroll_container();
    let escapes = |o: taffy::Overflow| !is_scroll && !contain.contains_scrollable_overflow() && o == taffy::Overflow::Visible;
    let (px, py) = (escapes(overflow.x), escapes(overflow.y));
    let rect = output.scrollable_overflow_rect;
    let (w, h) = (output.size.width, output.size.height);
    let end_w = if px { w.max(rect.right) } else { w };
    let end_h = if py { h.max(rect.bottom) } else { h };
    if end_w <= 0.0 || end_h <= 0.0 {
        return [0.0; 4];
    }
    [if px { rect.left.min(0.0) } else { 0.0 }, end_w, if py { rect.top.min(0.0) } else { 0.0 }, end_h]
}
