//! Taffy on Weft's own node storage. Each node keeps Taffy's cache; a change
//! clears the cache of the node and its ancestors only, so the next layout
//! reuses every clean subtree.

use taffy::prelude::{AvailableSpace, NodeId as TaffyId};
use taffy::style::Display;
use taffy::{
    CacheTree, LayoutBlockContainer, LayoutContainingBlock, LayoutFlexboxContainer, LayoutInput,
    LayoutOutput, LayoutPartialTree, RunMode, TraversePartialTree, compute_block_layout, compute_cached_layout,
    compute_flexbox_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
};
#[cfg(test)]
use taffy::Cache;

use crate::text::{LineSpan, ShapeCache, TextBackend, min_content_width, wrap_lines};
use crate::tree::{TextNode, Ui};

#[inline]
fn ix(id: TaffyId) -> usize {
    usize::from(id)
}

pub struct ChildIter<'a>(std::slice::Iter<'a, u32>);

impl Iterator for ChildIter<'_> {
    type Item = TaffyId;
    fn next(&mut self) -> Option<TaffyId> {
        self.0.next().map(|&c| TaffyId::from(c as usize))
    }
}

impl TraversePartialTree for Ui {
    type ChildIter<'a> = ChildIter<'a>;

    fn child_ids(&self, id: TaffyId) -> Self::ChildIter<'_> {
        ChildIter(self.nodes[ix(id)].children.iter())
    }

    fn child_count(&self, id: TaffyId) -> usize {
        self.nodes[ix(id)].children.len()
    }

    fn get_child_id(&self, id: TaffyId, index: usize) -> TaffyId {
        TaffyId::from(self.nodes[ix(id)].children[index] as usize)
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
        let node = &mut self.nodes[ix(id)];
        let moved = node.layout.location != layout.location
            || node.layout.size != layout.size
            || node.layout.scrollable_overflow_rect != layout.scrollable_overflow_rect;
        node.layout = *layout;
        if moved {
            if let Some(t) = node.text.as_deref_mut() {
                t.lines_width = f32::NAN;
            }
            // An input's field is painted in the input's own layer, and clamps
            // its scroll to the box when it is encoded, so the box moving encodes it too.
            let field = node.input.is_some().then(|| node.children[0]);
            let layer = node.layer;
            self.layers[layer as usize].needs_encode = true;
            if let Some(field) = field {
                let field_layer = self.nodes[field as usize].layer;
                self.layers[field_layer as usize].needs_encode = true;
            }
        }
    }

    fn compute_child_layout(&mut self, id: TaffyId, inputs: LayoutInput) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return taffy::compute_hidden_layout(self, id);
        }
        compute_cached_layout(self, id, inputs, |ui, id, inputs| {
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
            let mut output = match ui.nodes[i].style.display {
                Display::Flex => compute_flexbox_layout(ui, id, inputs),
                Display::None => return taffy::compute_hidden_layout(ui, id),
                _ => compute_block_layout(ui, id, inputs, None),
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(ui, id, &mut output);
            }
            output
        })
    }
}

pub(crate) fn ensure_run(t: &mut TextNode, backend: &mut dyn TextBackend, shapes: &mut ShapeCache, frame: u64, count: &mut u32) {
    if t.run.is_none() {
        *count += 1;
        t.run = Some(shapes.shape(backend, t.font, t.style.size, &t.text, frame));
    }
}

/// Lines for `width`; a single line when the text does not wrap.
pub(crate) fn ensure_lines(t: &mut TextNode, width: f32) {
    let run = t.run.as_ref().expect("shaped before lines");
    if !t.style.wrap || width.is_infinite() {
        if t.lines_width.is_nan() || t.lines.len() != 1 {
            t.lines.clear();
            t.lines.push(LineSpan::whole(run));
            t.lines_width = width;
        }
        return;
    }
    if t.lines_width == width {
        return;
    }
    if run.width <= width + 0.01 && !t.text.contains('\n') {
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
    let run = t.run.as_ref().unwrap();
    let limit = match (known.width, available.width) {
        (Some(w), _) => w,
        (None, AvailableSpace::Definite(w)) => w,
        (None, AvailableSpace::MinContent) if t.style.wrap => min_content_width(run, &t.text),
        _ => f32::INFINITY,
    };
    ensure_lines(t, limit);
    let widest = t.lines.iter().fold(0f32, |w, l| w.max(l.width));
    taffy::Size {
        width: known.width.unwrap_or(widest),
        height: known.height.unwrap_or(t.lines.len() as f32 * line_height),
    }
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

impl CacheTree for Ui {
    fn cache_get(&mut self, id: TaffyId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.nodes[ix(id)].cache.get(input)
    }

    fn cache_store(&mut self, id: TaffyId, input: &LayoutInput, output: LayoutOutput) {
        self.nodes[ix(id)].cache.store(input, output)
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

/// Most layout passes one call of [`Ui::layout`] runs. Opening an anchored
/// overlay under another anchored overlay takes five: measure both, place the
/// outer one, find the inner one placed from the outer one's old place,
/// measure it again and place it, then check it. Five covers one level of
/// nesting in one call, and a move needs no more than that.
const LAYOUT_ROUNDS: usize = 5;

impl Ui {
    /// Lays out what changed since the last call, and places the anchored
    /// overlays. Clean subtrees come from Taffy's per-node cache. A still
    /// page runs no pass.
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

    /// One layout pass over the page and the overlay host.
    fn lay_out_once(&mut self) {
        self.layout_dirty = false;
        self.hover_stale = true;
        self.work.layout_runs += 1;
        let size = taffy::Size {
            width: AvailableSpace::Definite(self.viewport.w),
            height: AvailableSpace::Definite(self.viewport.h),
        };
        compute_root_layout(self, TaffyId::from(self.root as usize), size);
        compute_root_layout(self, TaffyId::from(self.overlay_host as usize), size);
        self.clamp_scrolls();
    }

    /// Clears every cache: the next layout starts from scratch. For tests
    /// and for comparing against incremental layout.
    #[cfg(test)]
    pub(crate) fn invalidate_all_layout(&mut self) {
        for n in &mut self.nodes {
            n.cache = Cache::new();
        }
        self.layout_dirty = true;
    }
}
