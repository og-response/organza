//! Selecting the text of a page that is not in an input. A node made
//! [`crate::El::selectable`] is a region: a press and a drag in it select over all
//! the texts below it, in tree order. The page has one selection at a time.
//!
//! The ends of a selection are places in text nodes, so it holds while the
//! texts change and while nodes come and go between the ends. It is dropped
//! when a node that holds an end is removed.

use std::ops::Range;
use std::time::{Duration, Instant};

use crate::edit;
use crate::geom::{Point, Rect};
use crate::hash::FastMap;
use crate::input::Cursor;
use crate::layout::{ellipsis_run, ensure_lines, ensure_run};
use crate::text::line_shift;
use crate::text_input::CaretMap;
use crate::tree::{LayerKind, NONE, Node, NodeId, TextNode, Ui};

/// How fast a drag past the edge scrolls, in logical pixels a second for each
/// pixel past it, and its least and most.
const SCROLL_GAIN: f32 = 12.;
const SCROLL_SPEED: (f32, f32) = (80., 2400.);
/// The longest time one frame scrolls for, so a pause does not jump.
const SCROLL_STEP: Duration = Duration::from_millis(50);

/// A place in a text: its node and a byte offset on a character boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    node: NodeId,
    at: usize,
}

/// The page's text selection.
pub(crate) struct TextSelection {
    region: NodeId,
    /// Where the press was. It stays while the head follows the pointer.
    anchor: Place,
    head: Place,
    /// Whether the press that made it is still held.
    dragging: bool,
    /// Where the pointer was last, in window coordinates.
    pointer: Point,
    /// When the drag last scrolled, while the pointer is past an edge.
    scrolled: Option<Instant>,
    /// The selected bytes of each text node between the ends, by node index.
    parts: FastMap<u32, Range<usize>>,
}

/// A part of a selected line: the line, and the x where it starts and ends, from the line's left.
pub(crate) type SelectedRow = (usize, f32, f32);

/// A text and where a point is from it.
struct Near {
    n: u32,
    /// The point in the border box of the text.
    local: Point,
    /// How far the point is from the text up or down and sideways, along the text's own axes, as drawn.
    up: f32,
    side: f32,
    /// The angle of the text in its region, in degrees.
    turn: f32,
}

impl Near {
    /// How far the text is from being the one that says which way up is: the distance to it as drawn, but
    /// less than any other when the point is on it, and then when it is beside it and the text is not turned.
    fn lead(&self) -> f32 {
        if (self.up, self.side) == (0., 0.) {
            -2.
        } else if self.up == 0. && same_turn(self.turn, 0.) {
            -1.
        } else {
            self.up.hypot(self.side)
        }
    }
}

/// Whether two angles in degrees are the same but for rounding and whole turns.
fn same_turn(a: f32, b: f32) -> bool {
    let apart = (a - b).rem_euclid(360.);
    apart.min(360. - apart) < 0.01
}

/// How far `v` is outside `from..to`.
fn outside(v: f32, from: f32, to: f32) -> f32 {
    (from - v).max(v - to).max(0.)
}

/// Whether the node is left out, or a press on it is its own, so that it selects no text of the region around it.
fn takes_press(node: &Node) -> bool {
    node.rare.input.is_some()
        || node.rare.handlers.as_ref().is_some_and(|h| {
            h.unselectable
                || h.window_drag
                || h.on_click.is_some()
                || h.on_drag.is_some()
                || h.drops.as_ref().is_some_and(|d| d.value.is_some())
        })
}

impl Ui {
    /// The selected text of the page, or None when none is selected. It is
    /// the text of a [`crate::El::selectable`] region, not of an input. Texts one
    /// below the other are joined with a newline, and texts side by side with a tab.
    /// While the region or a node around it is hidden, nothing is selected.
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.selection.as_ref().filter(|s| self.is_shown(s.region.idx))?;
        let leaves = self.texts_of(selection.region.idx);
        let mut parts: Vec<(u32, Range<usize>)> =
            leaves.into_iter().filter_map(|n| Some((n, selection.parts.get(&n)?.clone()))).collect();
        // An end that only touches a text takes nothing of it, so it adds no newline either.
        if parts.last().is_some_and(|p| p.1.is_empty()) {
            parts.pop();
        }
        if parts.first().is_some_and(|p| p.1.is_empty()) {
            parts.remove(0);
        }
        let mut out = String::new();
        let mut last: Option<Rect> = None;
        for (n, range) in parts {
            let bounds = self.bounds(self.id(n))?;
            if let Some(last) = last {
                let beside = bounds.y < last.y + last.h - 0.5 && last.y < bounds.y + bounds.h - 0.5;
                out.push(if beside { '\t' } else { '\n' });
            }
            last = Some(bounds);
            out.push_str(self.nodes[n as usize].text.as_deref()?.text.get(range)?);
        }
        (!out.is_empty()).then_some(out)
    }

    /// Selects all the text of the [`crate::El::selectable`] node `id`. Does nothing for any other node.
    pub fn select_text(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id).filter(|&n| self.nodes[n as usize].selectable()) else { return };
        let leaves = self.texts_of(n);
        let (Some(&first), Some(&last)) = (leaves.first(), leaves.last()) else { return };
        let end = self.text_len(last);
        let (anchor, head) = (Place { node: self.id(first), at: 0 }, Place { node: self.id(last), at: end });
        self.start_selection(id, anchor, head, false, Point::default());
    }

    /// Drops the text selection of the page. The selection of an input stays.
    pub fn clear_text_selection(&mut self) {
        let Some(selection) = self.selection.take() else { return };
        self.repaint_parts(selection.parts.keys().copied());
    }

    /// Whether [`Ui::edit`] has something to do for `command` now: any command
    /// while a text input has the focus, and without one, copying and
    /// selecting all while text of the page is selected and no modal overlay
    /// is open above it.
    pub fn takes_edit(&self, command: &crate::EditCommand) -> bool {
        use crate::EditCommand::{Copy, SelectAll};
        self.focused_host() != NONE || (matches!(command, Copy | SelectAll) && self.has_selected_text())
    }

    /// Whether text of the page is selected, in a part of it that has the keyboard: not behind an open menu.
    fn has_selected_text(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| {
            let region = s.region.idx;
            self.is_shown(region) && self.in_focus_scope(region) && s.parts.values().any(|r| !r.is_empty())
        })
    }

    /// Copies the selected text of the page. Returns whether there was any.
    pub(crate) fn copy_page_text(&mut self) -> bool {
        let Some(text) = self.selected_text() else { return false };
        self.clipboard.write(&text);
        true
    }

    /// Selects the whole region that text is selected in. Returns whether there was one.
    pub(crate) fn select_whole_region(&mut self) -> bool {
        if !self.has_selected_text() {
            return false;
        }
        let Some(region) = self.selection.as_ref().map(|s| s.region) else { return false };
        self.select_text(region);
        true
    }

    /// The region a press on `hit` selects in, or NONE: the nearest selectable
    /// node, unless a node below it takes the press itself.
    fn region_of(&self, hit: u32) -> u32 {
        let mut n = hit;
        while n != NONE {
            let node = &self.nodes[n as usize];
            if node.selectable() {
                return n;
            }
            if takes_press(node) {
                return NONE;
            }
            n = node.parent;
        }
        NONE
    }

    /// The shown text nodes below `region` in tree order. The labels of
    /// clickable nodes and the text of inputs are not part of its text.
    fn texts_of(&self, region: u32) -> Vec<u32> {
        fn walk(ui: &Ui, n: u32, out: &mut Vec<u32>) {
            let node = &ui.nodes[n as usize];
            if node.style.display == crate::style::Display::None {
                return;
            }
            if node.text.is_some() {
                out.push(n);
            }
            for &c in &node.children {
                if !takes_press(&ui.nodes[c as usize]) {
                    walk(ui, c, out);
                }
            }
        }
        let mut out = Vec::new();
        if self.nodes[region as usize].rare.input.is_none() {
            walk(self, region, &mut out);
        }
        out
    }

    fn text_len(&self, n: u32) -> usize {
        self.nodes[n as usize].text.as_deref().map_or(0, |t| t.text.len())
    }

    /// The place in the text of `region` nearest to the window point `pos`: in the text
    /// nearest to it up and down, and then sideways. A page may have texts at several angles,
    /// so one of them says which way up is, and only those at its angle count: the text drawn
    /// under `pos`, or else one that stands as the region does and has `pos` beside it, or else
    /// the text drawn nearest to `pos`. So a point just past the end of a turned row, in the
    /// band of an upright text however far away, lands in that upright text.
    fn place_at(&mut self, region: u32, pos: Point) -> Option<Place> {
        self.lay_out();
        let mut texts = Vec::new();
        for n in self.texts_of(region) {
            // A text that is not drawn has no place.
            let Some(local) = self.local_point(n, pos) else { continue };
            let (size, zoom) = (self.nodes[n as usize].layout.size, self.zoom_of(n));
            let up = outside(local.y, 0., size.height) * zoom;
            let side = outside(local.x, 0., size.width) * zoom;
            texts.push(Near { n, local, up, side, turn: self.turn_in(n, region) });
        }
        let nearest = texts.iter().min_by(|a, b| a.lead().total_cmp(&b.lead()))?;
        let turn = nearest.turn;
        let alike = texts.iter().filter(|t| same_turn(t.turn, turn));
        let best = alike.min_by(|a, b| a.up.total_cmp(&b.up).then(a.side.total_cmp(&b.side)))?;
        let (n, local) = (best.n, best.local);
        Some(Place { node: self.id(n), at: self.byte_at(n, local)? })
    }

    /// The angle `n` is turned by in the frame of its ancestor `region`, in degrees.
    fn turn_in(&self, n: u32, region: u32) -> f32 {
        let (mut turn, mut a) = (0., n);
        while a != region {
            let node = &self.nodes[a as usize];
            turn += node.paint.transform.rotate;
            a = node.parent;
        }
        turn
    }

    /// How many times larger `n` is drawn than laid out, by its base transforms and those of its ancestors.
    fn zoom_of(&self, n: u32) -> f32 {
        let (mut zoom, mut a) = (1., n);
        while a != NONE {
            let node = &self.nodes[a as usize];
            zoom *= node.paint.transform.scale;
            a = node.parent;
        }
        zoom
    }

    /// The byte of the text node `id` nearest to `pos`, a point of the window: where a press would put a caret. `None`
    /// for a node without a text. For an input there is [`Ui::input_offset_at`].
    pub fn text_offset_at(&mut self, id: NodeId, pos: Point) -> Option<usize> {
        self.lay_out();
        let n = self.resolve(id)?;
        let local = self.local_point(n, pos)?;
        self.byte_at(n, local)
    }

    /// The byte of the text `n` nearest to `local`, a point in its border box.
    fn byte_at(&mut self, n: u32, local: Point) -> Option<usize> {
        let Ui { nodes, text, shapes, frame, work, .. } = self;
        let node = &mut nodes[n as usize];
        let content = node.content_box(Point::default());
        let t = node.text.as_deref_mut()?;
        let width = t.wrap_width(content.w);
        ensure_run(t, &mut **text, shapes, *frame, &mut work.shapes);
        let ellipsis = ellipsis_run(t, &mut **text, shapes, *frame);
        ensure_lines(t, width, ellipsis.as_ref());
        let map = CaretMap::of(t)?;
        let row = ((local.y - content.y) / t.style.line_height_px()).floor();
        let line = row.clamp(0., (t.lines.len() - 1) as f32) as usize;
        let x = local.x - content.x - line_shift(t.style.align, content.w, t.lines[line].width);
        Some(map.byte_or_end(line, x))
    }

    /// A press on `hit` (or NONE), the `count`th in its place. In a region it
    /// puts down the end of a selection, or selects a word (double) or a
    /// paragraph (triple). Anywhere else it drops the selection, but a press
    /// on a clickable node keeps it, so that a button can use it. Returns
    /// whether a selection was started or dropped.
    pub(crate) fn press_selection(&mut self, hit: u32, pos: Point, count: u32) -> bool {
        let region = self.region_of(hit);
        if region == NONE {
            let clicks = self.nearest(hit, |n| n.rare.handlers.as_ref().is_some_and(|h| h.on_click.is_some())) != NONE;
            let had = self.selection.is_some();
            if !clicks {
                self.clear_text_selection();
            }
            return had && !clicks;
        }
        let Some(place) = self.place_at(region, pos) else {
            self.clear_text_selection();
            return false;
        };
        let Some(t) = self.nodes[place.node.idx as usize].text.as_deref() else { return false };
        let range = match count {
            1 => place.at..place.at,
            2 => edit::word_around(&t.text, place.at),
            _ => edit::paragraph_around(&t.text, place.at),
        };
        let end = |at| Place { at, ..place };
        self.start_selection(self.id(region), end(range.start), end(range.end), count == 1, pos);
        true
    }

    fn start_selection(&mut self, region: NodeId, anchor: Place, head: Place, dragging: bool, pointer: Point) {
        self.clear_text_selection();
        let parts = FastMap::default();
        self.selection = Some(TextSelection { region, anchor, head, dragging, pointer, scrolled: None, parts });
        self.refresh_selection();
    }

    /// Moves the head of a held selection to `pos`. Returns whether one is held.
    pub(crate) fn drag_selection(&mut self, pos: Point) -> bool {
        let Some(s) = self.selection.as_mut().filter(|s| s.dragging) else { return false };
        s.pointer = pos;
        let region = s.region.idx;
        self.wants_frame = true;
        self.selection_head_to(region, pos);
        true
    }

    fn selection_head_to(&mut self, region: u32, pos: Point) {
        let Some(place) = self.place_at(region, pos) else { return };
        let Some(s) = self.selection.as_mut() else { return };
        if s.head != place {
            s.head = place;
            self.refresh_selection();
        }
    }

    /// Ends the drag of a selection. One that holds no text is dropped.
    /// Returns whether the drag selected text, so that its release clicks nothing.
    pub(crate) fn release_selection(&mut self) -> bool {
        let Some(s) = self.selection.as_mut() else { return false };
        let held = std::mem::replace(&mut s.dragging, false);
        s.scrolled = None;
        if !self.has_selected_text() {
            self.clear_text_selection();
            return false;
        }
        held
    }

    /// Repaints the selected texts, after a change of their fill.
    pub(crate) fn repaint_selection(&mut self) {
        let texts: Vec<u32> = self.selection.iter().flat_map(|s| s.parts.keys().copied()).collect();
        texts.into_iter().for_each(|n| self.queue_paint(n));
    }

    /// Works out which bytes of which texts lie between the ends, and repaints
    /// the texts where that changed. Drops the selection when an end is no
    /// longer in the text of its region.
    pub(crate) fn refresh_selection(&mut self) {
        let Some(s) = self.selection.as_ref() else { return };
        let leaves = self.texts_of(s.region.idx);
        let index = |place: Place| leaves.iter().position(|&n| n == place.node.idx);
        let (Some(a), Some(h)) = (index(s.anchor), index(s.head)) else { return self.clear_text_selection() };
        let (from, to) = if (a, s.anchor.at) <= (h, s.head.at) { (s.anchor, s.head) } else { (s.head, s.anchor) };
        let mut parts = FastMap::default();
        for &n in &leaves[a.min(h)..=a.max(h)] {
            let start = if n == from.node.idx { from.at } else { 0 };
            let end = if n == to.node.idx { to.at } else { self.text_len(n) };
            parts.insert(n, start..end);
        }
        let old = std::mem::replace(&mut self.selection.as_mut().expect("checked").parts, parts);
        let now = &self.selection.as_ref().expect("checked").parts;
        let left = old.iter().filter(|(n, _)| !now.contains_key(n)).map(|(&n, _)| n);
        let changed: Vec<u32> =
            now.iter().filter(|(n, r)| old.get(n) != Some(r)).map(|(&n, _)| n).chain(left).collect();
        self.repaint_parts(changed.into_iter());
    }

    fn repaint_parts(&mut self, nodes: impl Iterator<Item = u32>) {
        for n in nodes {
            if self.nodes[n as usize].live {
                self.queue_paint(n);
            }
        }
    }

    /// The text of node `n` changed: an end in it stays at its byte, or at the end of a shorter text.
    pub(crate) fn selection_text_changed(&mut self, n: u32) {
        let Some(s) = self.selection.as_mut() else { return };
        if !s.parts.contains_key(&n) {
            return;
        }
        if let Some(t) = self.nodes[n as usize].text.as_deref() {
            for end in [&mut s.anchor, &mut s.head] {
                if end.node.idx == n {
                    end.at = edit::snap(&t.text, end.at);
                }
            }
        }
        self.refresh_selection();
    }

    /// Nodes were added below `parent`: those between the ends are selected too.
    pub(crate) fn selection_grew(&mut self, parent: u32) {
        if self.selection.as_ref().is_some_and(|s| self.is_under(parent, s.region.idx)) {
            self.refresh_selection();
        }
    }

    /// Node `n` is being freed. A selection that ends in it, or is of it, goes with it.
    pub(crate) fn selection_node_gone(&mut self, n: u32) {
        let Some(s) = self.selection.as_mut() else { return };
        s.parts.remove(&n);
        if [s.region, s.anchor.node, s.head.node].iter().any(|id| id.idx == n) {
            self.clear_text_selection();
        }
    }

    /// The rows to fill behind the text `t` of node `n`. Its lines must be laid out.
    pub(crate) fn selected_rows(&self, n: u32, t: &TextNode) -> Vec<SelectedRow> {
        let Some(range) = self.selection.as_ref().and_then(|s| s.parts.get(&n)).filter(|r| !r.is_empty()) else {
            return Vec::new();
        };
        let Some(map) = CaretMap::of(t) else { return Vec::new() };
        let mut rows = map.spans(range.clone());
        if let Some(last) = rows.last_mut() {
            // The text a line limit cuts off has a place after the last line, and is not drawn.
            last.2 = last.2.min(t.lines[last.0].width.max(last.1));
        }
        rows.retain(|r| r.2 > r.1);
        rows
    }

    /// The text cursor, where a press would start a selection in the text of node `hit`.
    pub(crate) fn selection_cursor(&self, hit: u32) -> Option<Cursor> {
        (self.nodes[hit as usize].text.is_some() && self.region_of(hit) != NONE).then_some(Cursor::Text)
    }

    /// Scrolls the box around a held selection while the pointer is past its
    /// top or bottom edge, faster the further it is, and takes the head along.
    pub(crate) fn scroll_for_selection(&mut self) {
        let now = self.now;
        let Some(s) = self.selection.as_ref().filter(|s| s.dragging) else { return };
        let (region, pos, last) = (s.region.idx, s.pointer, s.scrolled);
        let scroller =
            self.nearest(region, |n| n.own_layer != NONE && n.style.overflow.y == crate::style::Overflow::Scroll);
        let step = self.edge_distance(scroller, pos);
        let s = self.selection.as_mut().expect("checked");
        if step == 0. {
            s.scrolled = None;
            return;
        }
        s.scrolled = Some(now);
        self.requested = true;
        let Some(last) = last else { return };
        let speed = (step.abs() * SCROLL_GAIN).clamp(SCROLL_SPEED.0, SCROLL_SPEED.1);
        let time = now.saturating_duration_since(last).min(SCROLL_STEP).as_secs_f32();
        let id = self.id(scroller);
        let y = self.scroll_y(id).unwrap_or(0.);
        self.scroll_to(id, y + speed * time * step.signum());
        self.selection_head_to(region, pos);
    }

    /// How far `pos` is past the top (negative) or the bottom of the view of
    /// the scroll box `n`, along the sides of the box when it is turned. 0 inside it, for NONE, and where it cannot scroll further.
    fn edge_distance(&self, n: u32, pos: Point) -> f32 {
        if n == NONE || self.layers[self.nodes[n as usize].own_layer as usize].kind != LayerKind::Scroll {
            return 0.;
        }
        let id = self.id(n);
        let (Some(p), Some(y)) = (self.local_point(n, pos), self.scroll_y(id)) else { return 0. };
        let height = self.nodes[n as usize].layout.size.height;
        if p.y < 0. && y > 0. {
            p.y * self.zoom_of(n)
        } else if p.y > height && y < self.max_scroll_of(n).y {
            (p.y - height) * self.zoom_of(n)
        } else {
            0.
        }
    }
}
