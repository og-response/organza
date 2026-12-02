//! Text inputs: focus, the commands applied to the focused input, caret
//! placement on the wrapped lines, the blink, and the paint of the selection,
//! the marked text and the caret.
//!
//! An input is two nodes. The outer node keeps the state and the box, and
//! roots its own layer. Its one child, the field, holds the text and is as
//! wide as the box. The field is painted in the outer node's layer, so an
//! edit encodes only that layer.

use std::time::{Duration, Instant};

use crate::color::{Color, rgb};
use crate::edit::{self, Clipboard, EditCommand, Motion, TextEdit};
use crate::el::{El, Handler, text};
use crate::geom::{Point, Rect};
use crate::layout::{ensure_lines, ensure_run};
use crate::scene::{Instance, quad};
use crate::text::{LineSpan, ShapedRun};
use crate::tree::{NONE, NodeId, TextNode, Ui};

/// How long the caret is shown, and then hidden, in turn.
const BLINK: Duration = Duration::from_millis(500);
/// The width of the caret, in logical pixels.
const CARET_WIDTH: f32 = 1.5;
/// The fill of a selection: #3b82f6 at 30 %.
const SELECTION: u32 = 0x3b82f6;
const SELECTION_OPACITY: f32 = 0.3;
/// Presses this close in time and place are one double or triple click.
const CLICK_TIME: Duration = Duration::from_millis(500);
const CLICK_DISTANCE: f32 = 4.;

/// What `text_input` gives the outer node: the initial text and the settings.
pub(crate) struct InputSpec {
    pub initial: String,
    pub placeholder: Option<String>,
    pub multiline: bool,
    pub on_change: Option<Handler>,
    pub on_submit: Option<Handler>,
}

/// The state of a text input, kept by its outer node.
pub(crate) struct Input {
    pub edit: TextEdit,
    pub placeholder: Option<String>,
    pub multiline: bool,
    pub on_change: Option<Handler>,
    pub on_submit: Option<Handler>,
    /// How far a single-line text is scrolled left, in logical pixels.
    pub scroll_x: f32,
    /// The column up and down keep, while they follow each other.
    pub goal_x: Option<f32>,
    /// When the blink started. The caret is shown in the even half-periods.
    pub blink_from: Instant,
    pub caret_on: bool,
}

/// Splits a spec into the field to mount under the outer node and the state
/// the outer node keeps. A single-line field does not wrap.
pub(crate) fn input_parts(spec: InputSpec, now: Instant) -> (El, Box<Input>) {
    let initial = one_line(&spec.initial, spec.multiline);
    let field = if spec.multiline { text(initial.clone()).w_full() } else { text(initial.clone()).w_full().whitespace_nowrap() };
    let input = Input {
        edit: TextEdit::new(&initial),
        placeholder: spec.placeholder,
        multiline: spec.multiline,
        on_change: spec.on_change,
        on_submit: spec.on_submit,
        scroll_x: 0.,
        goal_x: None,
        blink_from: now,
        caret_on: true,
    };
    (field, Box::new(input))
}

/// The text with its newlines as spaces, unless it is multi-line.
fn one_line(text: &str, multiline: bool) -> String {
    if multiline { text.to_string() } else { text.replace('\n', " ") }
}

/// Where the caret can stand in a laid-out field: the byte and x of every
/// glyph, and the lines.
pub(crate) struct CaretMap {
    glyphs: Vec<(usize, f32)>,
    lines: Vec<LineSpan>,
    /// The width of the whole run, on however many lines.
    width: f32,
    len: usize,
    line_height: f32,
}

impl CaretMap {
    fn of(t: &TextNode) -> Option<CaretMap> {
        let run: &ShapedRun = t.run.as_deref()?;
        Some(CaretMap {
            glyphs: run.glyphs.iter().map(|g| (g.cluster as usize, g.x)).collect(),
            lines: t.lines.clone(),
            width: run.width,
            len: t.text.len(),
            line_height: t.style.line_height_px(),
        })
    }

    /// The line the byte is on, and the caret's x on it.
    fn caret_at(&self, at: usize) -> (usize, f32) {
        let i = self.glyphs.partition_point(|g| g.0 < at);
        let x = self.glyphs.get(i).map_or(self.width, |g| g.1);
        let line = self.lines.partition_point(|l| l.start as usize <= i).max(1) - 1;
        (line, x - self.lines[line].x0)
    }

    fn line_of(&self, at: usize) -> usize {
        self.caret_at(at).0
    }

    /// The byte of the caret stop on `line` nearest to `x`.
    fn byte_on_line(&self, line: usize, x: f32) -> usize {
        let first = self.lines[line].start as usize;
        let next = self.lines.get(line + 1).map_or(self.glyphs.len(), |l| l.start as usize);
        let x0 = self.lines[line].x0;
        let inside = (first..next).map(|i| (self.glyphs[i].0, self.glyphs[i].1 - x0));
        let end = (line + 1 == self.lines.len()).then_some((self.len, self.width - x0));
        inside.chain(end).min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(self.line_start(line), |c| c.0)
    }

    fn line_start(&self, line: usize) -> usize {
        let s = self.lines[line].start as usize;
        self.glyphs.get(s).map_or(self.len, |g| g.0)
    }

    /// The end of the visual line: the last line ends at the text's end.
    fn line_end(&self, line: usize) -> usize {
        if line + 1 == self.lines.len() {
            return self.len;
        }
        let e = self.lines[line].end as usize;
        self.glyphs.get(e).map_or(self.len, |g| g.0)
    }

    /// The parts of `range` on each line it crosses: the line, and the x
    /// where the part starts and ends on it.
    fn spans(&self, range: std::ops::Range<usize>) -> Vec<(usize, f32, f32)> {
        let (first, last) = (self.line_of(range.start), self.line_of(range.end));
        (first..=last)
            .filter_map(|line| {
                let from = if line == first { self.caret_at(range.start).1 } else { 0. };
                let to = if line == last { self.caret_at(range.end).1 } else { self.lines[line].width };
                (to > from).then_some((line, from, to))
            })
            .collect()
    }

    /// Every caret stop: 0, the start of each glyph's cluster and the end.
    fn stops(&self) -> Vec<usize> {
        let mut stops: Vec<usize> = std::iter::once(0).chain(self.glyphs.iter().map(|g| g.0)).chain(std::iter::once(self.len)).collect();
        stops.sort_unstable();
        stops.dedup();
        stops
    }

    /// Where a motion takes the caret from `head`, with the goal column
    /// `goal` (for up and down) and the goal it leaves.
    fn target(&self, text: &str, edit: &TextEdit, motion: Motion, goal: Option<f32>) -> (usize, Option<f32>) {
        let head = edit.head;
        let line = self.line_of(head);
        let last = self.lines.len() - 1;
        match motion {
            Motion::Up | Motion::Down => {
                let column = goal.unwrap_or_else(|| self.caret_at(head).1);
                let target = match (motion, line) {
                    (Motion::Up, 0) => 0,
                    (Motion::Down, l) if l == last => self.len,
                    (Motion::Up, l) => self.byte_on_line(l - 1, column),
                    _ => self.byte_on_line(line + 1, column),
                };
                (target, Some(column))
            }
            Motion::LineStart => (self.line_start(line), None),
            Motion::LineEnd => (self.line_end(line), None),
            _ => (edit::text_target(text, &self.stops(), head, motion).unwrap_or(head), None),
        }
    }
}

impl Ui {
    /// The text of the input `id`.
    pub fn input_text(&self, id: NodeId) -> Option<&str> {
        let host = self.resolve(id)?;
        self.nodes[host as usize].input.as_deref().map(|i| i.edit.text.as_str())
    }

    /// Replaces the whole text, puts the caret at its end and clears the
    /// selection. Does not call `on_change`.
    pub fn set_input_text(&mut self, id: NodeId, text: &str) {
        let Some(host) = self.resolve(id).filter(|&n| self.nodes[n as usize].input.is_some()) else { return };
        let input = self.input_mut(host);
        input.edit = TextEdit::new(&one_line(text, input.multiline));
        input.goal_x = None;
        self.restart_blink(host);
        self.sync_field(host);
    }

    /// Makes the input `id` the focused one. Only inputs take focus, and a
    /// removed node does nothing.
    pub fn focus(&mut self, id: NodeId) {
        let Some(host) = self.resolve(id).filter(|&n| self.nodes[n as usize].input.is_some()) else { return };
        if self.focused == host {
            return;
        }
        self.blur();
        self.focused = host;
        self.restart_blink(host);
        self.sync_field(host);
    }

    /// Removes the focus from the focused input.
    pub fn blur(&mut self) {
        let host = std::mem::replace(&mut self.focused, NONE);
        self.drag_input = NONE;
        if host != NONE {
            let field = self.field_of(host);
            self.queue_paint(field);
        }
    }

    /// The focused input, if any.
    pub fn focused(&self) -> Option<NodeId> {
        (self.focused != NONE).then(|| self.id(self.focused))
    }

    /// Replaces the clipboard that copy, cut and paste use. The default is in memory.
    pub fn set_clipboard(&mut self, clipboard: Box<dyn Clipboard>) {
        self.clipboard = clipboard;
    }

    /// Applies `command` to the focused input. Returns whether its text,
    /// caret or selection changed. A change of text calls `on_change` once.
    pub fn edit(&mut self, command: EditCommand) -> bool {
        if self.focused == NONE {
            return false;
        }
        let host = self.focused;
        match command {
            EditCommand::Copy => {
                self.copy_selection(host);
                false
            }
            EditCommand::Cut => self.copy_selection(host) && self.change(host, EditCommand::Insert(String::new())),
            EditCommand::Paste => match self.clipboard.read() {
                Some(text) => self.change(host, EditCommand::Insert(text)),
                None => false,
            },
            EditCommand::Newline if !self.input_of(host).multiline => {
                self.fire(host, |i| &mut i.on_submit);
                true
            }
            command => self.change(host, command),
        }
    }

    /// The caret rectangle of the focused input `id`, in window coordinates,
    /// for the IME's candidate window. `None` unless `id` is the focused input.
    pub fn caret_rect(&self, id: NodeId) -> Option<Rect> {
        let host = self.resolve(id)?;
        if self.focused != host {
            return None;
        }
        let field = self.field_of(host);
        let map = CaretMap::of(self.nodes[field as usize].text.as_deref()?)?;
        let bounds = self.bounds(self.id(field))?;
        let scroll = self.input_of(host).scroll_x;
        let (line, x) = map.caret_at(self.input_of(host).edit.head);
        let top = bounds.y + line as f32 * map.line_height;
        Some(self.caret_box(bounds.x - scroll + x, top, map.line_height))
    }

    /// Counts a press: 1 for a single press, 2 for a double and 3 for a triple
    /// click. Presses within the click time and distance of the last one count on.
    pub(crate) fn count_press(&mut self, pos: Point) -> u32 {
        let now = self.now;
        let count = match self.last_press {
            Some((at, last, count))
                if now.saturating_duration_since(at) <= CLICK_TIME && (last.x - pos.x).hypot(last.y - pos.y) <= CLICK_DISTANCE =>
            {
                (count + 1).min(3)
            }
            _ => 1,
        };
        self.last_press = Some((now, pos, count));
        count
    }

    /// A press on the node `hit`: focuses the input under it and places the
    /// caret, or selects a word (double press) or a line (triple press). A
    /// press anywhere else blurs. Returns whether the press took the focus.
    pub(crate) fn press_text(&mut self, hit: u32, pos: Point, count: u32) -> bool {
        let host = self.nearest(hit, |n| n.input.is_some());
        if host == NONE {
            let had_focus = self.focused != NONE;
            self.blur();
            return had_focus;
        }
        self.focus(self.id(host));
        let at = self.caret_index_at(host, pos);
        let input = self.input_of(host);
        let range = match count {
            1 => at..at,
            2 => edit::word_around(&input.edit.text, at),
            _ if input.multiline => edit::paragraph_around(&input.edit.text, at),
            _ => 0..input.edit.text.len(),
        };
        let input = self.input_mut(host);
        input.edit.anchor = range.start;
        input.edit.head = range.end;
        input.goal_x = None;
        self.drag_input = if count == 1 { host } else { NONE };
        self.restart_blink(host);
        self.sync_field(host);
        true
    }

    /// Moves the head of the input being dragged to `pos`. Returns whether the selection changed.
    pub(crate) fn drag_to(&mut self, pos: Point) -> bool {
        let host = self.drag_input;
        if host == NONE {
            return false;
        }
        let at = self.caret_index_at(host, pos);
        if self.input_of(host).edit.head == at {
            return false;
        }
        let input = self.input_mut(host);
        input.edit.move_head(at, true);
        input.goal_x = None;
        self.restart_blink(host);
        self.sync_field(host);
        true
    }

    pub(crate) fn release_drag(&mut self) {
        self.drag_input = NONE;
    }

    /// Shows the caret for the current half-period of the blink: repaints it
    /// when it shows or hides, and asks for a frame at the next change.
    pub(crate) fn blink(&mut self) {
        if self.focused == NONE {
            return;
        }
        let host = self.focused;
        let now = self.now;
        let input = self.input_mut(host);
        let half = now.saturating_duration_since(input.blink_from).as_nanos() / BLINK.as_nanos();
        let on = half.is_multiple_of(2);
        let changed = on != input.caret_on;
        input.caret_on = on;
        let next = input.blink_from + BLINK * (half as u32 + 1);
        self.wake_at(next);
        if changed {
            let field = self.field_of(host);
            self.queue_paint(field);
        }
    }

    /// The field of the input at `host`: its only child.
    fn field_of(&self, host: u32) -> u32 {
        self.nodes[host as usize].children[0]
    }

    fn input_of(&self, host: u32) -> &Input {
        self.nodes[host as usize].input.as_deref().expect("an input")
    }

    fn input_mut(&mut self, host: u32) -> &mut Input {
        self.nodes[host as usize].input.as_deref_mut().expect("an input")
    }

    /// The input whose field `n` is, if `n` is one.
    pub(crate) fn host_of_field(&self, n: u32) -> Option<u32> {
        let parent = self.nodes[n as usize].parent;
        (parent != NONE && self.nodes[parent as usize].input.is_some()).then_some(parent)
    }

    fn restart_blink(&mut self, host: u32) {
        let now = self.now;
        let input = self.input_mut(host);
        input.blink_from = now;
        input.caret_on = true;
    }

    /// The laid-out field of the input at `host`, ready for caret queries.
    fn caret_map(&mut self, host: u32) -> CaretMap {
        self.layout();
        let Ui { nodes, text, shapes, frame, work, .. } = self;
        let field = nodes[host as usize].children[0];
        let node = &mut nodes[field as usize];
        let width = node.layout.size.width;
        let t = node.text.as_deref_mut().expect("a field has text");
        ensure_run(t, &mut **text, shapes, *frame, &mut work.shapes);
        ensure_lines(t, width);
        CaretMap::of(t).expect("shaped")
    }

    /// The caret index under `pos`: the stop nearest to it on the line it is on.
    fn caret_index_at(&mut self, host: u32, pos: Point) -> usize {
        let map = self.caret_map(host);
        let field = self.field_of(host);
        let Some(bounds) = self.bounds(self.id(field)) else { return 0 };
        let x = pos.x - bounds.x + self.input_of(host).scroll_x;
        let last = map.lines.len() - 1;
        let line = ((pos.y - bounds.y) / map.line_height).floor().clamp(0., last as f32) as usize;
        map.byte_on_line(line, x)
    }

    /// Makes the field show the edit: sets its text, scrolls the caret into
    /// view and repaints it.
    fn sync_field(&mut self, host: u32) {
        let field = self.field_of(host);
        let text = self.input_of(host).edit.text.clone();
        self.set_text_node(field, &text);
        self.reveal_caret(host);
        self.queue_paint(field);
    }

    /// Scrolls a single-line input so the caret is in view, and not further
    /// than the text needs.
    fn reveal_caret(&mut self, host: u32) {
        let map = self.caret_map(host);
        let field = self.field_of(host);
        let width = self.nodes[field as usize].layout.size.width;
        let input = self.input_mut(host);
        if input.multiline {
            input.scroll_x = 0.;
            return;
        }
        let x = map.caret_at(input.edit.head).1;
        let mut scroll = input.scroll_x;
        if x < scroll {
            scroll = x;
        } else if x + CARET_WIDTH > scroll + width {
            scroll = x + CARET_WIDTH - width;
        }
        input.scroll_x = scroll.clamp(0., (map.width + CARET_WIDTH - width).max(0.));
    }

    /// Applies a text command to the input at `host`. Returns whether the
    /// edit changed.
    fn change(&mut self, host: u32, command: EditCommand) -> bool {
        let map = self.caret_map(host);
        let input = self.input_mut(host);
        let before = input.edit.clone();
        apply(input, &map, command);
        if input.edit == before {
            return false;
        }
        let text_changed = input.edit.text != before.text;
        self.restart_blink(host);
        self.sync_field(host);
        if text_changed {
            self.fire(host, |i| &mut i.on_change);
        }
        true
    }

    fn copy_selection(&mut self, host: u32) -> bool {
        let text = {
            let edit = &self.input_of(host).edit;
            if !edit.is_selecting() {
                return false;
            }
            edit.text[edit.selection()].to_string()
        };
        self.clipboard.write(&text);
        true
    }

    /// Calls the handler that `which` picks out of the input at `host`, if it
    /// has one. The handler is taken out while it runs, so it may use the Ui.
    fn fire(&mut self, host: u32, which: impl Fn(&mut Input) -> &mut Option<Handler>) {
        let Some(mut handler) = self.nodes[host as usize].input.as_deref_mut().and_then(|i| which(i).take()) else { return };
        let id = self.id(host);
        handler(self, id);
        if self.is_live(id)
            && let Some(input) = self.nodes[host as usize].input.as_deref_mut()
        {
            which(input).get_or_insert(handler);
        }
    }

    /// A caret box at `x`, from `top` for `height`. Its left edge is moved
    /// down to a device pixel, so the box stays where the caret is.
    fn caret_box(&self, x: f32, top: f32, height: f32) -> Rect {
        let s = self.scale;
        Rect::new((x * s).floor() / s, top, CARET_WIDTH, height)
    }

    /// The clip of a field: its box, within the clip it is given.
    pub(crate) fn field_clip(&self, n: u32, origin: Point, clip: [f32; 4]) -> [f32; 4] {
        let size = self.nodes[n as usize].layout.size;
        intersect(clip, [origin.x, origin.y, origin.x + size.width, origin.y + size.height])
    }

    /// Paints a field: its selection behind the text, the text or the
    /// placeholder, the underline of the marked text, and the caret while
    /// the input is focused.
    pub(crate) fn emit_field(&mut self, n: u32, origin: Point, alpha: f32, clip: [f32; 4], out: &mut Vec<Instance>) {
        let host = self.nodes[n as usize].parent;
        let size = self.nodes[n as usize].layout.size;
        let mut t = self.nodes[n as usize].text.take().expect("a field has text");
        ensure_run(&mut t, &mut *self.text, &mut self.shapes, self.frame, &mut self.work.shapes);
        ensure_lines(&mut t, size.width);
        let map = CaretMap::of(&t).expect("shaped");
        let input = self.input_of(host);
        let edit = input.edit.clone();
        let (scroll, caret_on, placeholder) = (input.scroll_x, input.caret_on, input.placeholder.clone());
        let focused = self.focused == host;
        let lh = map.line_height;
        let at = Point { x: origin.x - scroll, y: origin.y };
        let color = t.style.color;
        if edit.is_selecting() {
            for (line, from, to) in map.spans(edit.selection()) {
                let rect = Rect::new(at.x + from, at.y + line as f32 * lh, to - from, lh);
                out.push(quad(rect, [0.; 4], clip, rgb(SELECTION).opacity(SELECTION_OPACITY * alpha), Color::TRANSPARENT, 0.));
            }
        }
        match placeholder.filter(|p| t.text.is_empty() && !p.is_empty()) {
            Some(p) => {
                let run = self.shapes.shape(&mut *self.text, t.font, t.style.size, &p, self.frame);
                let lines = [LineSpan { start: 0, end: run.glyphs.len() as u32, x0: 0., width: run.width }];
                self.push_glyphs(&run, &lines, &t.style, at, alpha * 0.5, clip, out);
            }
            None => {
                let run = t.run.clone().expect("shaped");
                self.push_glyphs(&run, &t.lines, &t.style, at, alpha, clip, out);
            }
        }
        if let Some(marked) = edit.marked.clone() {
            for (line, from, to) in map.spans(marked) {
                let rect = Rect::new(at.x + from, at.y + line as f32 * lh + lh - 1., to - from, 1.);
                out.push(quad(rect, [0.; 4], clip, color.opacity(alpha), Color::TRANSPARENT, 0.));
            }
        }
        if focused {
            let (line, x) = map.caret_at(edit.head);
            let shown = if caret_on { color.opacity(alpha) } else { Color::TRANSPARENT };
            let rect = self.caret_box(at.x + x, at.y + line as f32 * lh, lh);
            out.push(quad(rect, [0.; 4], clip, shown, Color::TRANSPARENT, 0.));
        }
        self.nodes[n as usize].text = Some(t);
    }
}

/// Applies one text command to the input's edit state. Goal columns are kept
/// across up and down, and dropped by every other command.
fn apply(input: &mut Input, map: &CaretMap, command: EditCommand) {
    let goal = input.goal_x.take();
    let multiline = input.multiline;
    let edit = &mut input.edit;
    match command {
        EditCommand::Insert(text) => edit.insert(&one_line(&text, multiline)),
        EditCommand::Newline => {
            if multiline {
                edit.insert("\n");
            }
        }
        EditCommand::Move(motion, extend) => {
            if !extend && matches!(motion, Motion::Left | Motion::Right) && edit.is_selecting() {
                let range = edit.selection();
                edit.move_head(if motion == Motion::Left { range.start } else { range.end }, false);
            } else {
                let (to, next_goal) = map.target(&edit.text, edit, motion, goal);
                input.goal_x = next_goal;
                input.edit.move_head(to, extend);
            }
        }
        EditCommand::Delete(motion) => {
            let (to, next_goal) = map.target(&edit.text, edit, motion, goal);
            input.goal_x = next_goal;
            input.edit.delete_to(to);
        }
        EditCommand::SelectAll => edit.select_all(),
        EditCommand::Mark { text, selected } => edit.mark(&one_line(&text, multiline), selected),
        EditCommand::Unmark => edit.unmark(),
        EditCommand::Copy | EditCommand::Cut | EditCommand::Paste => {}
    }
}

/// The overlap of two clip rectangles, as `[x0, y0, x1, y1]`.
fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}
