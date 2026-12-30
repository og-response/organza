//! Layout on Organza's own node storage. Each node keeps the questions its parent
//! asked it and the answers (see `layout_cache`). A change marks the node. The
//! next pass asks the node its old questions again, and goes up to the parent
//! only when an answer differs, so a box that keeps its answers ends the pass.

use std::rc::Rc;

use crate::block_layout::compute_block;
use crate::flex_layout::compute_flex;
use crate::grid_layout::compute_grid;
use crate::layout_cache::{Answer, Key};
use crate::layout_math::overflow_reaching_parent;
use crate::layout_types::{AvailableSpace, Layout, LayoutInput, LayoutOutput, RequestedAxis, RunMode, SizingMode};
use crate::leaf_layout::compute_leaf;
use crate::rich::shape_text;
use crate::root_layout::compute_root;
use crate::style::{Dimension, Display, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, Style};
use crate::text::{
    Ellipsis, LineSpan, ShapeCache, ShapedRun, TextBackend, TextStyle, breaks_alike, cut_inside, limit_lines,
    min_content_width, wrap_lines,
};
use crate::tree::{NONE, Node, TextNode, Ui};

/// The layout of one node. The layout of each kind of container asks its children through these.
impl Ui {
    /// Asks node `n` a question. The boxes out of the flow that it hands up are the last
    /// `candidates` entries of that stack in the scratch, from the corner of the node.
    pub(crate) fn layout_child(&mut self, n: u32, input: &LayoutInput) -> LayoutOutput {
        if input.run_mode == RunMode::PerformHiddenLayout {
            return self.hide(n);
        }
        let (node, scratch) = (&mut self.nodes[n as usize], &mut self.layout_scratch);
        let question = keyed(node, input);
        #[cfg(test)]
        let question = if scratch.whole_questions { *input } else { question };
        let key = Key::new(&question);
        if let Some(kept) = node.cache.get(&key, node.text.is_some(), &mut scratch.candidates) {
            scratch.tells_open |= kept.tells_open;
            return kept.output;
        }
        let told = std::mem::take(&mut scratch.tells_open);
        let output = self.compute(n, &question);
        let (node, scratch) = (&mut self.nodes[n as usize], &mut self.layout_scratch);
        let tells = scratch.tells_open && reads_offered_height(node);
        #[cfg(test)]
        let tells = tells || scratch.whole_questions;
        let from = scratch.candidates.len() - output.candidates as usize;
        scratch.tells_open = node.cache.store(key, output, tells, &scratch.candidates[from..]) || told;
        output
    }

    /// The answer of a node that its cache does not have.
    fn compute(&mut self, n: u32, input: &LayoutInput) -> LayoutOutput {
        #[cfg(test)]
        {
            self.computed += 1;
        }
        #[cfg(test)]
        let recorded = self.layout_scratch.texts_without_baseline;
        #[cfg(not(test))]
        let recorded = false;
        let Ui { nodes, text, shapes, frame, work, .. } = self;
        let node = &mut nodes[n as usize];
        if let Some(t) = node.text.as_deref_mut() {
            return compute_leaf(input, &node.style, |known, available| {
                let size = measure_text(t, &mut **text, shapes, *frame, &mut work.shapes, known, available);
                let metrics = t.run.as_ref().expect("shaped to be measured").metrics;
                (size, (!recorded).then(|| metrics.baseline(t.style.line_height_px())))
            });
        }
        let placed = work.nodes_laid_out;
        let output = match node.style.display {
            Display::None => return self.hide(n),
            Display::Flex => compute_flex(self, n, input),
            _ if node.rare.grid.as_ref().is_some_and(|g| g.container) => {
                let output = compute_grid(self, n, input);
                self.layout_scratch.tells_open = true;
                output
            }
            _ => compute_block(self, n, input),
        };
        if input.run_mode != RunMode::PerformLayout && self.work.nodes_laid_out != placed {
            // A flex row places the insides of baseline-aligned items even to measure itself.
            self.nodes[n as usize].cache.outdate_last();
        }
        output
    }

    /// Gives a node that is not shown, and everything below it, a box of no size.
    fn hide(&mut self, n: u32) -> LayoutOutput {
        self.nodes[n as usize].cache.clear();
        self.set_layout(n, &Layout::ZERO);
        for at in 0..self.nodes[n as usize].children.len() {
            self.layout_child(self.nodes[n as usize].children[at], &LayoutInput::HIDDEN);
        }
        LayoutOutput::from_outer_size(Size::ZERO)
    }

    /// Gives the children of `n` that are not shown themselves a box of no size.
    pub(crate) fn hide_children(&mut self, n: u32, sizing_mode: SizingMode) {
        for at in 0..self.nodes[n as usize].children.len() {
            let child = self.nodes[n as usize].children[at];
            if self.nodes[child as usize].style.display == Display::None {
                self.set_layout(child, &Layout::ZERO);
                self.layout_child(child, &LayoutInput::unsized_layout(sizing_mode));
            }
        }
    }

    /// Leaves out the boxes that an answer handed up, when only its size is wanted.
    pub(crate) fn drop_candidates(&mut self, output: &LayoutOutput) {
        let keep = self.layout_scratch.candidates.len() - output.candidates as usize;
        self.layout_scratch.candidates.cut(keep);
    }

    /// Gives node `n` its box, and marks what must be drawn again because of it.
    pub(crate) fn set_layout(&mut self, n: u32, layout: &Layout) {
        self.work.nodes_laid_out += 1;
        // A percent of a negative content box is a negative size, as in a flex item whose padding is larger than
        // its row. A box is never negative, so the size is clamped here.
        let layout = &Layout { size: layout.size.map(|v| v.max(0.)), ..*layout };
        let node = &mut self.nodes[n as usize];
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
            let field = node.rare.input.is_some().then(|| node.children[0]);
            let layer = node.layer;
            self.touch_in(n, layer);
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
}

pub(crate) fn ensure_run(
    t: &mut TextNode,
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
    count: &mut u32,
) {
    if t.run.is_none() {
        *count += 1;
        t.run = Some(shape_text(t.font, &t.style, &t.text, &t.spans, backend, shapes, frame));
    }
}

/// The shaped "…" of a text with a line limit. `None` for a text without one.
pub(crate) fn ellipsis_run(
    t: &TextNode,
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
) -> Option<Rc<ShapedRun>> {
    (t.style.max_lines > 0).then(|| shape_text(t.font, &t.style, "\u{2026}", &[], backend, shapes, frame))
}

/// Lines for `width`. With `ellipsis`, the text's line limit applies and the
/// last line has the ellipsis where text is left out.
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
    let last = t.cut.take();
    t.cut = if cut && t.cuts_inside() {
        // The memory of the last cut serves this one. An ellipsis alone is the shape cache's too.
        let mut rest = last.filter(|run| Rc::strong_count(run) == 1).unwrap_or_default();
        let out = Rc::get_mut(&mut rest).expect("only this text holds what is left of it");
        cut_inside(run, &t.text, width, ellipsis, t.style.ellipsis == Ellipsis::Middle, out);
        t.lines.clear();
        t.lines.push(LineSpan::whole(&rest));
        Some(rest)
    } else {
        cut.then(|| ellipsis.clone())
    };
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
    t.cut = None;
    t.lines_width = width;
}

fn measure_text(
    t: &mut TextNode,
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
    count: &mut u32,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
) -> Size<f32> {
    ensure_run(t, backend, shapes, frame, count);
    let line_height = t.style.line_height_px();
    if let (Some(width), Some(height)) = (known.width, known.height) {
        return Size { width, height };
    }
    let ellipsis = ellipsis_run(t, backend, shapes, frame);
    let run = t.run.as_ref().unwrap();
    let limit = match (known.width, available.width) {
        (Some(w), _) => w,
        (None, AvailableSpace::Definite(w)) => w,
        (None, AvailableSpace::MinContent) => min_content_limit(&t.style, &t.text, run, ellipsis.as_deref()),
        _ => f32::INFINITY,
    };
    if limit == f32::INFINITY && !t.text.contains('\n') {
        // One whole line. The lines of the last width stay, with the memory of their cut.
        return Size { width: run.width, height: known.height.unwrap_or(line_height) };
    }
    ensure_lines(t, limit, ellipsis.as_ref());
    let widest = widest_line(&t.lines, t.cut.is_some(), limit);
    Size { width: known.width.unwrap_or(widest), height: known.height.unwrap_or(t.lines.len() as f32 * line_height) }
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
    let one_whole_line =
        t.lines.len() == 1 && t.lines[0] == LineSpan::whole(old_run) && t.cut.is_none() && !t.lines_width.is_nan();
    let breaks_with_width = t.style.wrap || t.style.max_lines > 0;
    one_whole_line
        && new_run.width == old_run.width
        && !new_text.contains('\n')
        && (!breaks_with_width || breaks_alike(old_run, &t.text, new_run, new_text))
}

/// Whether the layout of a node with this style reads the height of its parent:
/// a percent in its height, its least height or its greatest height. Nothing else
/// in a style needs the parent's height.
fn reads_parent_height(style: &Style) -> bool {
    matches!(style.size.height, Dimension::Percent(_))
        || matches!(style.min_size.height, LengthPercentageAuto::Percent(_))
        || matches!(style.max_size.height, LengthPercentageAuto::Percent(_))
}

/// Whether the layout of a node reads the height it is offered. A text is as high as its lines, and a block as its
/// children, which it offers any height.
fn reads_offered_height(node: &Node) -> bool {
    node.text.is_none() && (node.style.display == Display::Flex || node.rare.grid.as_ref().is_some_and(|g| g.container))
}

/// The question as the cache keeps it: without what the node does not read. Questions that can only have the same
/// answer are then one question.
pub(crate) fn keyed(node: &Node, input: &LayoutInput) -> LayoutInput {
    let mut keyed = *input;
    if keyed.parent_size.height.is_some() && !reads_parent_height(&node.style) {
        keyed.parent_size.height = None;
    }
    // A final layout is asked with its size, so it offers no room.
    if keyed.run_mode == RunMode::ComputeSize {
        if !reads_offered_height(node) {
            keyed.available_space.height = AvailableSpace::MaxContent;
        }
        if node.one_line {
            leave_out_of_line(&mut keyed, &node.style);
        }
    }
    keyed
}

/// Leaves out of the size question to a text that is one line at any width what makes no difference on the axis that
/// is asked. The text is as wide and as high as its line in any room.
fn leave_out_of_line(question: &mut LayoutInput, style: &Style) {
    question.available_space.width = AvailableSpace::MaxContent;
    match question.axis {
        RequestedAxis::Horizontal => question.known_dimensions.height = None,
        // An aspect ratio makes the height follow the width.
        RequestedAxis::Vertical if style.aspect_ratio.is_none() => question.known_dimensions.width = None,
        RequestedAxis::Vertical | RequestedAxis::Both => {}
    }
    if question.parent_size.width.is_some() && !leaf_reads_parent_width(style) {
        question.parent_size.width = None;
    }
}

/// Whether the layout of a box without children reads the width of its parent: a percent on any side of the box, in
/// its padding or border, or in its widths.
fn leaf_reads_parent_width(style: &Style) -> bool {
    let sides = |r: &Rect<LengthPercentage>| {
        [r.left, r.right, r.top, r.bottom].iter().any(|v| matches!(v, LengthPercentage::Percent(_)))
    };
    sides(&style.padding)
        || sides(&style.border)
        || matches!(style.size.width, Dimension::Percent(_))
        || matches!(style.min_size.width, LengthPercentageAuto::Percent(_))
        || matches!(style.max_size.width, LengthPercentageAuto::Percent(_))
}

/// Most layout passes one call of [`Ui::layout`] runs. Opening an anchored
/// overlay under another anchored overlay takes five: measure both, place the
/// outer one, find the inner one placed from the outer one's old place,
/// measure it again and place it, then check it. Five covers one level of
/// nesting in one call, and a move needs no more than that.
const LAYOUT_ROUNDS: usize = 5;

impl Ui {
    /// Lays out what changed since the last call, and places the anchored
    /// overlays. A still page runs no pass. The views whose state changed are
    /// drawn first.
    pub fn layout(&mut self) {
        self.redraw_views();
        self.lay_out();
    }

    /// [`Ui::layout`] without the views, for the middle of an event: a node it is about stays.
    pub(crate) fn lay_out(&mut self) {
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
        self.queue_changes();
        let (root_reached, host_reached) = self.run_queue();
        if root_reached {
            self.lay_out_top(self.root);
        }
        if host_reached {
            self.lay_out_top(self.overlay_host);
        }
        self.clamp_scrolls();
        self.give_layout_room_back();
    }

    /// Gives back the working memory that the last passes did not need.
    fn give_layout_room_back(&mut self) {
        self.layout_scratch.settle();
        self.layout_changes.settle();
        let (used, room) = (std::mem::take(&mut self.layout_queue_peak), self.layout_queue.capacity());
        if let Some(keep) = self.layout_queue_keeper.settle(used, room, size_of::<(u32, u32)>()) {
            self.layout_queue.shrink_to(keep);
        }
    }

    /// Queues the nodes marked since the last pass, each once. A marked node
    /// whose parent is marked too is not queued: the parent lays it out again,
    /// so only its cache goes. A pass over a chain of marked nodes is then one
    /// walk down the chain.
    fn queue_changes(&mut self) {
        let mut siblings = (NONE, 0);
        for at in 0..self.layout_changes.len() {
            let n = self.layout_changes[at];
            let parent = self.nodes[n as usize].parent;
            if parent != NONE && self.nodes[parent as usize].layout_marked && !self.placed_by_ancestor(n) {
                self.nodes[n as usize].cache.clear();
            } else if !std::mem::replace(&mut self.nodes[n as usize].layout_queued, true) {
                if parent != siblings.0 {
                    siblings = (parent, self.depth_of(n));
                }
                self.layout_queue.push((siblings.1, n));
            }
        }
        let Ui { nodes, layout_changes, .. } = self;
        for &n in layout_changes.iter() {
            nodes[n as usize].layout_marked = false;
        }
        layout_changes.cut(0);
        self.layout_queue_peak = self.layout_queue.len();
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
        let parent = self.nodes[i].parent;
        // A parent that waits in the queue is asked again, and lays this node out with its own questions.
        let parent_waits = self.nodes[parent as usize].layout_queued;
        if self.nodes[i].cache.forgot() || !self.nodes[i].cache.has_final() || parent_waits {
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
    pub(crate) fn depth_of(&self, mut n: u32) -> u32 {
        let mut depth = 0;
        while self.nodes[n as usize].parent != NONE {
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
    /// that differs. A measurement is kept as its size, so one that now has margins to
    /// collapse differs too, as does an answer that no longer holds for both open heights. A final layout whose scrollable overflow differs, but
    /// reaches the parent the same way, is not a difference: the node keeps its
    /// new overflow for itself, if it is the last question.
    fn ask_again(&mut self, n: u32) -> bool {
        let mut asked = std::mem::take(&mut self.layout_asked);
        self.nodes[n as usize].cache.take(&mut asked, &mut self.layout_scratch.asked);
        let last = asked.len().wrapping_sub(1);
        let mut differs = false;
        let mut at = 0;
        for (k, question) in asked.iter().enumerate() {
            self.layout_scratch.tells_open = false;
            let fresh = self.layout_child(n, &question.input);
            // The parent took the kept answer for both open heights, and may need two now.
            if question.any_open && self.layout_scratch.tells_open {
                self.drop_candidates(&fresh);
                differs = true;
                break;
            }
            match &question.answer {
                Answer::Size(size) => {
                    if fresh.has_margins() || !same_size(fresh.size, *size, question.input.axis) {
                        differs = true;
                        break;
                    }
                }
                Answer::Output(kept) => {
                    let kept_candidates = at..at + kept.candidates as usize;
                    at = kept_candidates.end;
                    let from = self.layout_scratch.candidates.len() - fresh.candidates as usize;
                    let same_candidates =
                        self.layout_scratch.candidates[from..] == self.layout_scratch.asked[kept_candidates];
                    self.drop_candidates(&fresh);
                    if same_candidates && fresh == *kept {
                        continue;
                    }
                    if !same_candidates
                        || !same_but_overflow(&fresh, kept)
                        || !self.reaches_parent_alike(n, &fresh, kept)
                    {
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
        self.layout_scratch.asked.cut(0);
        differs
    }

    /// Whether the two outputs give their parent the same scrollable overflow
    /// contribution: the same extents, on the axes the node's overflow lets reach
    /// the parent. See [`overflow_reaching_parent`]. A grid, and whatever places a box out of
    /// the flow, may give it another size than it answered, and the overflow counts from that
    /// size. A grid takes the overflow of its children whatever `contain` says.
    fn reaches_parent_alike(&self, n: u32, fresh: &LayoutOutput, kept: &LayoutOutput) -> bool {
        let node = &self.nodes[n as usize];
        let in_grid =
            node.parent != NONE && self.nodes[node.parent as usize].rare.grid.as_ref().is_some_and(|g| g.container);
        let contained = !in_grid && node.style.contain.contains_scrollable_overflow();
        let sized_outside = in_grid || node.style.position.is_out_of_flow();
        let reach = |o: &LayoutOutput| {
            let size = if sized_outside { node.layout.size } else { o.size };
            overflow_reaching_parent(node.style.overflow, contained, size, o.scrollable_overflow_rect)
        };
        reach(fresh) == reach(kept)
    }

    /// Sets the scrollable overflow of `n` as its own layout, through
    /// `set_layout`, so that touching and counting stay in one place.
    fn set_own_overflow(&mut self, n: u32, rect: Rect<f32>) {
        let layout = Layout { scrollable_overflow_rect: rect, ..self.nodes[n as usize].layout };
        self.set_layout(n, &layout);
    }

    /// Lays out a node that has no parent: the page's root or the overlay host.
    fn lay_out_top(&mut self, n: u32) {
        self.nodes[n as usize].cache.clear();
        compute_root(self, n, Size { width: self.viewport.w, height: self.viewport.h });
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
        self.mark_layout(self.root);
        self.mark_layout(self.overlay_host);
    }
}

/// Whether a measured size gives the same answer on the axes asked. Only the
/// axis asked is promised, so the other one may differ.
fn same_size(fresh: Size<f32>, kept: Size<f32>, axis: RequestedAxis) -> bool {
    match axis {
        RequestedAxis::Horizontal => fresh.width == kept.width,
        RequestedAxis::Vertical => fresh.height == kept.height,
        RequestedAxis::Both => fresh == kept,
    }
}

/// Whether two outputs are the same in everything but their scrollable overflow rectangle.
fn same_but_overflow(fresh: &LayoutOutput, kept: &LayoutOutput) -> bool {
    LayoutOutput { scrollable_overflow_rect: kept.scrollable_overflow_rect, ..*fresh } == *kept
}
