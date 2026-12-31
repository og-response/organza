//! Text inputs: the commands applied to the focused input, caret placement on
//! the wrapped lines, the blink, and the paint of the selection, the marked
//! text and the caret. Which node has the focus is in `focus.rs`.
//!
//! An input is two nodes. The outer node keeps the state and the box, and
//! roots its own layer. Its one child, the field, holds the text and is as
//! wide as the box. The field is painted in the outer node's layer, so an
//! edit encodes only that layer.
//!
//! The field of a password that is hidden holds a dot for each `char` of the
//! text, and never the text. [`Input::map_of`] turns places in the dots into
//! places in the text, so all else counts in bytes of the text, as for any input.

use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::color::{Color, rgb};
use crate::edit::{self, Clipboard, EditCommand, Motion, TextEdit};
use crate::el::{EditHandler, El, Handler, text};
use crate::geom::{Point, Rect, Size};
use crate::history::{History, Kind};
use crate::input::PointerButton;
use crate::layout::{ensure_lines, ensure_run};
use crate::order::sort_by_key;
use crate::rich::shape_text;
use crate::scene::{Instance, Placement, TextDraw, intersect, quad};
use crate::text::{LineSpan, ShapedRun, TextStyle};
use crate::tree::{NONE, NodeId, TextNode, Ui};

/// How long the caret is shown, and then hidden, in turn.
const BLINK: Duration = Duration::from_millis(500);
/// How long the caret blinks after the last edit or move. Then it stays shown
/// and the page rests: each blink is a frame, and on macOS a frame every half
/// second keeps 137 MB of the GPU driver's memory from being given back.
const BLINK_FOR: Duration = Duration::from_secs(10);
/// The width of the caret, in logical pixels.
const CARET_WIDTH: f32 = 1.5;
/// How wide a selected blank line is shown, in logical pixels.
const BLANK_ROW_WIDTH: f32 = 4.;
/// The fill of a selection where no node sets one: #3b82f6 at 30 %. See [`El::selection_color`].
pub(crate) const SELECTION: u32 = 0x3b82f6;
pub(crate) const SELECTION_OPACITY: f32 = 0.3;
/// Presses this close in time and place are one double or triple click.
pub(crate) const CLICK_TIME: Duration = Duration::from_millis(500);
pub(crate) const CLICK_DISTANCE: f32 = 4.;

/// What a hidden password shows for each `char`.
const DOT: &str = "\u{2022}";

/// What `text_input` gives the outer node: the initial text and the settings.
pub(crate) struct InputSpec {
    pub initial: String,
    pub placeholder: Option<String>,
    pub multiline: bool,
    pub password: bool,
    /// Whether Enter submits although the input is multi-line.
    pub enter_submits: bool,
    pub on_change: Option<Handler>,
    pub on_submit: Option<Handler>,
    pub on_edit: Option<EditHandler>,
    /// Whether the key handlers get a key before it is typed.
    pub keys_first: bool,
    /// The caret's colour, if it is not that of the text.
    pub caret: Option<Color>,
}

impl InputSpec {
    /// Whether the input holds several lines. A password never does.
    pub fn has_lines(&self) -> bool {
        self.multiline && !self.password
    }
}

/// The state of a text input, kept by its outer node.
pub(crate) struct Input {
    pub edit: TextEdit,
    pub placeholder: Option<String>,
    pub multiline: bool,
    pub password: bool,
    /// Whether the text of a password is drawn, and not dots.
    pub password_shown: bool,
    /// Whether Enter submits although the input is multi-line.
    pub enter_submits: bool,
    pub on_change: Option<Handler>,
    pub on_submit: Option<Handler>,
    pub on_edit: Option<EditHandler>,
    pub keys_first: bool,
    pub caret: Option<Color>,
    /// Whether the app can undo and redo, for an input whose edits it makes.
    pub steps: Option<(bool, bool)>,
    /// Whether `on_change` changed the state of a view. The text that the view describes next is the app's answer.
    pub heard: bool,
    /// How far the text is scrolled, in logical pixels: left for a single
    /// line, up for several lines. It stays within [`max_scroll`].
    pub scroll: Point,
    /// The view the caret was last revealed in. A focused input that gets a
    /// different view reveals its caret again, when it is painted.
    pub revealed_for: Size,
    /// The column up and down keep, while they follow each other.
    pub goal_x: Option<f32>,
    /// When the blink started. The caret is shown in the even half-periods.
    pub blink_from: Instant,
    pub caret_on: bool,
    /// The steps that undo and redo take back and make again.
    pub history: History,
}

impl Input {
    /// Whether `command`, which is Enter or a line break, submits instead of inserting a newline.
    fn submits_on(&self, command: &EditCommand) -> bool {
        !self.multiline || (self.enter_submits && *command == EditCommand::Enter)
    }

    /// Whether dots are drawn in place of the text.
    fn is_hidden(&self) -> bool {
        self.password && !self.password_shown
    }

    /// The text of the field: that of the input, or its dots.
    pub(crate) fn field_text(&self) -> String {
        if self.is_hidden() { DOT.repeat(self.edit.text.chars().count()) } else { self.edit.text.clone() }
    }

    /// Where the caret can stand in the laid-out field `t` of this input, in bytes of the input's text.
    fn map_of(&self, t: &TextNode) -> Option<CaretMap> {
        let mut map = CaretMap::of(t)?;
        if self.is_hidden() {
            let text = &self.edit.text;
            let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
            for (at, _) in &mut map.glyphs {
                *at = starts.get(*at / DOT.len()).copied().unwrap_or(text.len());
            }
            map.len = text.len();
        }
        Some(map)
    }
}

/// Splits a spec into the field to mount under the outer node and the state
/// the outer node keeps. A single-line field does not wrap.
pub(crate) fn input_parts(spec: InputSpec, now: Instant) -> (El, Box<Input>) {
    let multiline = spec.has_lines();
    let input = Input {
        edit: TextEdit::new(&one_line(&spec.initial, multiline)),
        placeholder: spec.placeholder,
        multiline,
        password: spec.password,
        password_shown: false,
        enter_submits: spec.enter_submits,
        on_change: spec.on_change,
        on_submit: spec.on_submit,
        on_edit: spec.on_edit,
        keys_first: spec.keys_first,
        caret: spec.caret,
        steps: None,
        heard: false,
        scroll: Point::default(),
        revealed_for: Size::default(),
        goal_x: None,
        blink_from: now,
        caret_on: true,
        history: History::new(spec.password),
    };
    // A multi-line field is as tall as its box, so its box is its clip. Its
    // text can run past it and scroll.
    // The field and its placeholder ignore the line limit of the text around them.
    let field = text(input.field_text()).w_full();
    let field = if multiline { field.h_full() } else { field.whitespace_nowrap() }.line_clamp(0);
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
    pub(crate) fn of(t: &TextNode) -> Option<CaretMap> {
        let run: &ShapedRun = t.drawn().0?;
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
        inside
            .chain(end)
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map_or(self.line_start(line), |c| c.0)
    }

    /// The byte nearest to `x` on `line`, where a point past the line's end is its end.
    pub(crate) fn byte_or_end(&self, line: usize, x: f32) -> usize {
        if x >= self.lines[line].width { self.line_end(line) } else { self.byte_on_line(line, x) }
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
    pub(crate) fn spans(&self, range: std::ops::Range<usize>) -> Vec<(usize, f32, f32)> {
        let (first, last) = (self.line_of(range.start), self.line_of(range.end));
        (first..=last)
            .filter_map(|line| {
                let from = if line == first { self.caret_at(range.start).1 } else { 0. };
                let to = if line == last {
                    self.caret_at(range.end).1
                } else {
                    self.lines[line].width.max(from + BLANK_ROW_WIDTH)
                };
                (to > from).then_some((line, from, to))
            })
            .collect()
    }

    /// Every caret stop: 0, the start of each glyph's cluster and the end.
    fn stops(&self) -> Vec<usize> {
        let mut stops: Vec<usize> =
            std::iter::once(0).chain(self.glyphs.iter().map(|g| g.0)).chain(std::iter::once(self.len)).collect();
        sort_by_key(&mut stops, |&stop| stop as u64);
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
        self.input_at(id).map(|i| i.edit.text.as_str())
    }

    /// The selected bytes of the input `id`: empty when only the caret is shown.
    pub fn input_selection(&self, id: NodeId) -> Option<Range<usize>> {
        self.input_at(id).map(|i| i.edit.selection())
    }

    /// The bytes of the composing text of the input `id`, if it has any.
    pub fn input_marked(&self, id: NodeId) -> Option<Range<usize>> {
        self.input_at(id).and_then(|i| i.edit.marked.clone())
    }

    fn input_at(&self, id: NodeId) -> Option<&Input> {
        let host = self.resolve(id)?;
        self.nodes[host as usize].rare.input.as_deref()
    }

    /// The node of the input `id`.
    fn input_host(&self, id: NodeId) -> Option<u32> {
        self.resolve(id).filter(|&host| self.nodes[host as usize].rare.input.is_some())
    }

    /// Replaces the whole text, puts the caret at its end and clears the
    /// selection. Does not call `on_change`.
    pub fn set_input_text(&mut self, id: NodeId, text: &str) {
        let Some(host) = self.input_host(id) else { return };
        let input = self.input_mut(host);
        input.history.clear();
        input.edit = TextEdit::new(&one_line(text, input.multiline));
        input.goal_x = None;
        self.restart_blink(host);
        self.sync_field(host);
    }

    /// Replaces the text of the input at `host` as `access_set_text` does: the
    /// caret goes to the end, and a change of the text is one step of its own.
    /// Returns whether the text changed.
    pub(crate) fn replace_input_text_as_step(&mut self, host: u32, text: &str) -> bool {
        let input = self.input_mut(host);
        let before = input.edit.clone();
        input.edit = TextEdit::new(&one_line(text, input.multiline));
        input.goal_x = None;
        let changed = input.edit.text != before.text;
        input.history.record(&before, &input.edit, Some(0..before.text.len()), Kind::Other);
        self.restart_blink(host);
        self.sync_field(host);
        changed
    }

    /// Changes the placeholder of the input `id`. Its text, caret and history
    /// stay. Does nothing for a node that is not an input.
    pub fn set_placeholder(&mut self, id: NodeId, placeholder: &str) {
        let Some(host) = self.resolve(id).filter(|&n| self.nodes[n as usize].rare.input.is_some()) else { return };
        let input = self.input_mut(host);
        if input.placeholder.as_deref() != Some(placeholder) {
            input.placeholder = Some(placeholder.to_string());
            self.queue_paint(self.field_of(host));
        }
    }

    /// Whether the input `id` is one for a password: see [`El::password`]. False for a node that is not an input.
    pub fn is_password(&self, id: NodeId) -> bool {
        self.input_at(id).is_some_and(|i| i.password)
    }

    /// Shows the text of the password input `id`, or dots in its place again, as a button with an eye does. Only what
    /// is drawn changes: the text still cannot be copied, and a screen reader does not get it. It stays shown until
    /// this hides it, also when the input loses the focus. Does nothing for a node that is not a password input.
    pub fn set_password_shown(&mut self, id: NodeId, shown: bool) {
        let Some(host) = self.input_host(id) else { return };
        let input = self.input_mut(host);
        if input.password && input.password_shown != shown {
            input.password_shown = shown;
            self.sync_field(host);
        }
    }

    /// Selects the bytes `range` of the input `id`, with the caret at its end.
    /// The ends are clamped to the text and moved back to character
    /// boundaries. The selection ends a composition but keeps the text. Does
    /// not call `on_change`, and does nothing for a node that is not an input.
    pub fn set_input_selection(&mut self, id: NodeId, range: Range<usize>) {
        let Some(host) = self.input_host(id) else { return };
        self.move_selection(host, |e| {
            (e.anchor, e.head) = (edit::snap(&e.text, range.start), edit::snap(&e.text, range.end));
            e.marked = None;
        });
    }

    /// Marks the bytes `range` of the input `id` as text that an input method composes, for a widget that makes the edits
    /// of its input itself in [`El::on_edit`]. Does nothing for a node that is not an input.
    #[doc(hidden)]
    pub fn set_input_marked(&mut self, id: NodeId, range: Range<usize>) {
        let Some(host) = self.input_host(id) else { return };
        let edit = &mut self.input_mut(host).edit;
        let range = edit::snap(&edit.text, range.start)..edit::snap(&edit.text, range.end);
        edit.marked = (!range.is_empty()).then_some(range);
        self.sync_field(host);
    }

    /// The focused node if it is a text input, or NONE.
    pub(crate) fn focused_host(&self) -> u32 {
        if self.focused != NONE && self.nodes[self.focused as usize].rare.input.is_some() { self.focused } else { NONE }
    }

    /// The fill of the text selected in `n`: that of the nearest node that sets one.
    pub(crate) fn selection_fill(&self, mut n: u32) -> Color {
        while n != NONE {
            let node = &self.nodes[n as usize];
            if let Some(color) = node.rare.handlers.as_ref().and_then(|h| h.selection_color) {
                return color;
            }
            n = node.parent;
        }
        rgb(SELECTION).opacity(SELECTION_OPACITY)
    }

    /// Whether the focused node is a multi-line text input.
    pub(crate) fn focused_multiline(&self) -> bool {
        let host = self.focused_host();
        host != NONE && self.input_of(host).multiline
    }

    /// Called when the focus moves from `old` to `new` (either may be NONE).
    /// An input that loses the focus ends its composition and keeps its
    /// text. One that gets it restarts its blink and shows its caret.
    pub(crate) fn input_focus_moved(&mut self, old: u32, new: u32) {
        if old != NONE && self.nodes[old as usize].rare.input.is_some() {
            if let Some(input) = self.nodes[old as usize].rare.input.as_deref_mut() {
                let before = input.edit.clone();
                input.edit.unmark();
                input.history.record(&before, &input.edit, None, Kind::Other);
                input.history.end_step();
            }
            let field = self.field_of(old);
            self.queue_paint(field);
        }
        if new != NONE && self.nodes[new as usize].rare.input.is_some() {
            self.restart_blink(new);
            self.sync_field(new);
        }
    }

    /// Replaces the clipboard that copy, cut and paste use. The default is in memory.
    pub fn set_clipboard(&mut self, clipboard: Box<dyn Clipboard>) {
        self.clipboard = clipboard;
    }

    /// Puts `text` on the clipboard that copy, cut and paste use.
    pub fn copy_text(&mut self, text: &str) {
        self.clipboard.write(text);
    }

    /// Puts `files` on the clipboard that copy, cut and paste use, so that they
    /// can be pasted in another program such as the Finder, the Explorer or the
    /// file manager of a Linux desktop. Give their whole paths, without `..`.
    pub fn copy_files(&mut self, files: &[PathBuf]) {
        self.clipboard.write_files(files);
    }

    /// The files on the clipboard, copied here or in another program. Empty when
    /// it holds something else.
    pub fn copied_files(&mut self) -> Vec<PathBuf> {
        self.clipboard.read_files()
    }

    /// Puts a picture on the clipboard, so that it can be pasted in another program. Give the bytes of a PNG file.
    pub fn copy_picture(&mut self, png: &[u8]) {
        self.clipboard.write_picture(png);
    }

    /// The picture on the clipboard as the bytes of a file, copied here or in another program. None when it holds
    /// something else. It is a PNG when the clipboard has one, else what the system has: a BMP on Windows, a TIFF on
    /// macOS, a JPEG or a BMP on Linux.
    pub fn copied_picture(&mut self) -> Option<Vec<u8>> {
        self.clipboard.read_picture()
    }

    /// The text on the clipboard that copy, cut and paste use, copied here or in another program.
    pub fn copied_text(&mut self) -> Option<String> {
        self.clipboard.read()
    }

    /// Gives `command` to the handler of the input at `host`. Returns whether that used it.
    fn edit_taken(&mut self, host: u32, command: &EditCommand) -> bool {
        let id = self.id(host);
        let Some(mut call) = self.input_mut(host).on_edit.take() else { return false };
        let taken = call(self, id, command);
        if let Some(input) = self.resolve(id).and_then(|n| self.nodes[n as usize].rare.input.as_deref_mut()) {
            input.on_edit.get_or_insert(call);
            return taken;
        }
        // The input is gone.
        true
    }

    /// Applies `command` to the focused input. Returns whether its text,
    /// caret or selection changed. A change of text calls `on_change` once.
    ///
    /// Copy takes the text selected on the page (see [`El::selectable`]) when
    /// the input has no selection or none is focused. Select all without a
    /// focused input selects the whole region that has a selection.
    pub fn edit(&mut self, command: EditCommand) -> bool {
        self.catch_up();
        self.key_last = true;
        let host = self.focused_host();
        if host != NONE && self.edit_taken(host, &command) {
            return true;
        }
        let selecting = host != NONE && self.input_of(host).edit.is_selecting();
        if command == EditCommand::Copy && !selecting && self.copy_page_text() {
            return false;
        }
        if host == NONE {
            return command == EditCommand::SelectAll && self.select_whole_region();
        }
        match command {
            EditCommand::Copy => {
                self.copy_selection(host);
                false
            }
            EditCommand::Cut => {
                self.copy_selection(host) && self.change(host, EditCommand::Insert(String::new()), Kind::Other)
            }
            EditCommand::Paste => match self.clipboard.read() {
                Some(text) => self.change(host, EditCommand::Insert(text), Kind::Other),
                None => false,
            },
            EditCommand::Enter | EditCommand::LineBreak if self.input_of(host).submits_on(&command) => {
                self.fire(host, |i| &mut i.on_submit);
                true
            }
            EditCommand::Undo => self.replay(host, History::undo),
            EditCommand::Redo => self.replay(host, History::redo),
            command => {
                let kind = kind_of(&command, self.input_of(host).edit.is_selecting());
                self.change(host, command, kind)
            }
        }
    }

    /// Whether the input `id` has a step to undo. False for a node that is
    /// not an input, and while text is marked.
    pub fn can_undo(&self, id: NodeId) -> bool {
        self.input_at(id)
            .is_some_and(|i| i.edit.marked.is_none() && i.steps.map_or_else(|| i.history.can_undo(), |steps| steps.0))
    }

    /// Whether the input `id` has an undone step to make again. False for a
    /// node that is not an input, and while text is marked.
    pub fn can_redo(&self, id: NodeId) -> bool {
        self.input_at(id)
            .is_some_and(|i| i.edit.marked.is_none() && i.steps.map_or_else(|| i.history.can_redo(), |steps| steps.1))
    }

    /// Says whether there is a step to undo and one to redo, for an input whose edits the app makes itself in
    /// [`El::on_edit`]. The items of the Edit menu follow it.
    pub fn set_input_steps(&mut self, id: NodeId, undo: bool, redo: bool) {
        if let Some(host) = self.input_host(id) {
            self.input_mut(host).steps = Some((undo, redo));
        }
    }

    /// The caret rectangle of the focused input `id`, where the caret is drawn in
    /// window coordinates, with the base transforms applied. For the IME's
    /// candidate window. `None` unless `id` is the focused input.
    pub fn caret_rect(&self, id: NodeId) -> Option<Rect> {
        let host = self.resolve(id)?;
        if self.focused != host {
            return None;
        }
        let (field, map) = self.shown_field(host)?;
        let bounds = self.bounds(self.id(field))?;
        let scroll = self.input_of(host).scroll;
        let (line, x) = map.caret_at(self.input_of(host).edit.head);
        let top = bounds.y + line as f32 * map.line_height - scroll.y;
        let caret = self.caret_box(bounds.x - scroll.x + self.caret_x(host, x), top, map.line_height);
        self.map_drawn(field, caret)
    }

    /// Where the bytes `range` of the input `id` are drawn, in window coordinates with the base
    /// transforms applied: a rectangle for each line that they are on, without what the input's box
    /// cuts off. For a screen reader, which marks what it reads. Empty for a node that is not an input.
    pub fn input_rects(&self, id: NodeId, range: Range<usize>) -> Vec<Rect> {
        let place = |host: u32| {
            let (field, map) = self.shown_field(host)?;
            Some((field, map, self.bounds(self.id(field))?, self.input_of(host).scroll))
        };
        let Some((field, map, bounds, scroll)) = self.input_host(id).and_then(place) else { return Vec::new() };
        if range.is_empty() {
            return Vec::new();
        }
        let on_line = |(line, from, to): (usize, f32, f32)| {
            let top = bounds.y - scroll.y + line as f32 * map.line_height;
            let part = Rect::new(bounds.x - scroll.x + from, top, to - from, map.line_height).intersect(&bounds);
            (part.w > 0. && part.h > 0.).then(|| self.map_drawn(field, part)).flatten()
        };
        map.spans(range).into_iter().filter_map(on_line).collect()
    }

    /// The byte of the input `id` where a press at `pos` of the window puts the caret. `None` for a node that is
    /// not an input.
    pub fn input_offset_at(&self, id: NodeId, pos: Point) -> Option<usize> {
        let host = self.input_host(id)?;
        self.byte_under(host, &self.shown_field(host)?.1, pos)
    }

    /// The bytes on each line of the input `id`, as its box wraps them. Empty for a node that is not an input.
    pub fn input_lines(&self, id: NodeId) -> Vec<Range<usize>> {
        let map = self.input_host(id).and_then(|host| self.shown_field(host));
        let Some((_, map)) = map else { return Vec::new() };
        let start = |line: usize| if line < map.lines.len() { map.line_start(line) } else { map.len };
        (0..map.lines.len()).map(|line| start(line)..start(line + 1)).collect()
    }

    /// The bytes of the input `id` that are not scrolled out of its box: the letters of its one line, or whole
    /// lines. `None` for a node that is not an input.
    pub fn input_seen(&self, id: NodeId) -> Option<Range<usize>> {
        let Rect { x, y, w, h } = self.drawn_bounds(id)?;
        let first = self.input_offset_at(id, Point { x, y })?;
        let last = self.input_offset_at(id, Point { x: x + w, y: y + h })?;
        let lines = self.input_lines(id);
        if lines.len() < 2 {
            return Some(first..last);
        }
        let line_of = |at: usize| &lines[lines.partition_point(|line| line.start <= at) - 1];
        Some(line_of(first).start..line_of(last).end)
    }

    /// The bytes of the input `id` where the caret can stand, from 0 to the end of the text. One visible character is
    /// between two of them, however many bytes it has. Empty for a node that is not an input.
    pub fn input_stops(&self, id: NodeId) -> Vec<usize> {
        self.input_host(id).and_then(|host| self.shown_field(host)).map_or(Vec::new(), |(_, map)| map.stops())
    }

    /// Counts a press: 1 for a single press, 2 for a double and 3 for a triple
    /// click. Presses of one button within the click time and distance of the last one count on.
    pub(crate) fn count_press(&mut self, pos: Point, button: PointerButton) -> u32 {
        let now = self.now;
        let count = match self.last_press {
            Some((at, last, with, count))
                if with == button
                    && now.saturating_duration_since(at) <= CLICK_TIME
                    && (last.x - pos.x).hypot(last.y - pos.y) <= CLICK_DISTANCE =>
            {
                (count + 1).min(3)
            }
            _ => 1,
        };
        self.last_press = Some((now, pos, button, count));
        count
    }

    /// A press on the node `hit`, already focused by [`Ui::press_focus`] when
    /// it is an input: places the caret, or selects a word (double press) or a
    /// line (triple press). Returns whether it placed a caret.
    pub(crate) fn press_text(&mut self, hit: u32, pos: Point, count: u32) -> bool {
        let host = self.nearest(hit, |n| n.rare.input.is_some());
        if host == NONE || host != self.focused {
            return false;
        }
        let at = self.caret_index_at(host, pos);
        let input = self.input_of(host);
        let range = match count {
            1 => at..at,
            // A word of a password would tell where it ends.
            2 if !input.password => edit::word_around(&input.edit.text, at),
            _ if input.multiline => edit::paragraph_around(&input.edit.text, at),
            _ => 0..input.edit.text.len(),
        };
        self.drag_input = if count == 1 { host } else { NONE };
        self.move_selection(host, |e| (e.anchor, e.head) = (range.start, range.end));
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
        self.move_selection(host, |e| e.move_head(at, true));
        true
    }

    pub(crate) fn release_drag(&mut self) {
        self.drag_input = NONE;
    }

    /// Shows the caret for the current half-period of the blink: repaints it
    /// when it shows or hides, and asks for a frame at the next change.
    pub(crate) fn blink(&mut self) {
        let host = self.focused_host();
        if host == NONE {
            return;
        }
        let now = self.now;
        let input = self.input_mut(host);
        let since = now.saturating_duration_since(input.blink_from);
        let rests = since >= BLINK_FOR;
        let half = since.as_nanos() / BLINK.as_nanos();
        let on = rests || half.is_multiple_of(2);
        let changed = on != input.caret_on;
        input.caret_on = on;
        let next = (!rests).then(|| input.blink_from + BLINK * (half as u32 + 1));
        if let Some(next) = next {
            self.redraw_at(next);
        }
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
        self.nodes[host as usize].rare.input.as_deref().expect("an input")
    }

    fn input_mut(&mut self, host: u32) -> &mut Input {
        self.nodes[host as usize].rare.get_mut().and_then(|r| r.input.as_deref_mut()).expect("an input")
    }

    /// The input whose field `n` is, if `n` is one.
    pub(crate) fn host_of_field(&self, n: u32) -> Option<u32> {
        let parent = self.nodes[n as usize].parent;
        (parent != NONE && self.nodes[parent as usize].rare.input.is_some()).then_some(parent)
    }

    /// Changes the selection of `host` with `f`, records it in the history, shows the caret and redraws the field.
    fn move_selection(&mut self, host: u32, f: impl FnOnce(&mut TextEdit)) {
        let input = self.input_mut(host);
        let before = input.edit.clone();
        f(&mut input.edit);
        input.goal_x = None;
        input.history.record(&before, &input.edit, None, Kind::Other);
        self.restart_blink(host);
        self.sync_field(host);
    }

    fn restart_blink(&mut self, host: u32) {
        let now = self.now;
        let input = self.input_mut(host);
        input.blink_from = now;
        input.caret_on = true;
    }

    /// The laid-out field of the input at `host`, ready for caret queries.
    fn caret_map(&mut self, host: u32) -> CaretMap {
        self.lay_out();
        let Ui { nodes, text, shapes, frame, work, .. } = self;
        let field = nodes[host as usize].children[0];
        let node = &mut nodes[field as usize];
        let width = node.layout.size.width;
        let t = node.text.as_deref_mut().expect("a field has text");
        ensure_run(t, &mut **text, shapes, *frame, &mut work.shapes);
        ensure_lines(t, width, None);
        let [host, field] = [host, field].map(|n| &nodes[n as usize]);
        let (input, t) =
            (host.rare.input.as_deref().expect("an input"), field.text.as_deref().expect("a field has text"));
        input.map_of(t).expect("shaped")
    }

    /// The caret index under `pos`: the stop nearest to it on the line it is on.
    fn caret_index_at(&mut self, host: u32, pos: Point) -> usize {
        let map = self.caret_map(host);
        self.byte_under(host, &map, pos).unwrap_or(0)
    }

    /// [`Self::caret_index_at`] with the laid-out text at hand.
    fn byte_under(&self, host: u32, map: &CaretMap, pos: Point) -> Option<usize> {
        let local = self.local_point(self.field_of(host), pos)?;
        let scroll = self.input_of(host).scroll;
        let x = local.x + scroll.x;
        let y = local.y + scroll.y;
        let last = map.lines.len() - 1;
        let line = (y / map.line_height).floor().clamp(0., last as f32) as usize;
        Some(map.byte_on_line(line, x))
    }

    /// The field of the input at `host` and its text as the last layout left it. `None` before the first.
    fn shown_field(&self, host: u32) -> Option<(u32, CaretMap)> {
        let field = self.field_of(host);
        let map = self.input_of(host).map_of(self.nodes[field as usize].text.as_deref()?)?;
        (!map.lines.is_empty()).then_some((field, map))
    }

    /// Makes the field show the edit: sets its text, scrolls the caret into
    /// view and repaints it.
    fn sync_field(&mut self, host: u32) {
        let field = self.field_of(host);
        let text = self.input_of(host).field_text();
        self.set_text_node(field, &text, Box::default());
        self.reveal_caret(host);
        self.queue_paint(field);
    }

    /// Scrolls the input so the caret is in view, and not further than the
    /// text needs: sideways for a single line, up and down for several.
    fn reveal_caret(&mut self, host: u32) {
        let map = self.caret_map(host);
        self.reveal_in(host, &map);
    }

    /// [`Self::reveal_caret`] with the laid-out text at hand.
    fn reveal_in(&mut self, host: u32, map: &CaretMap) {
        let view = self.view_size(host);
        let multiline = self.input_of(host).multiline;
        let (line, x) = map.caret_at(self.input_of(host).edit.head);
        let top = line as f32 * map.line_height;
        let lh = map.line_height;
        let limit = max_scroll(text_size(map), view, multiline);
        let input = self.input_mut(host);
        let s = input.scroll;
        let scroll = Point { x: follow(s.x, x, x + CARET_WIDTH, view.w), y: follow(s.y, top, top + lh, view.h) };
        input.scroll = clamp_scroll(scroll, limit);
        input.revealed_for = view;
    }

    /// The size of the box an input shows its text in: its content box,
    /// inside the border and the padding.
    fn view_size(&self, host: u32) -> Size {
        let content = self.nodes[host as usize].content_box(Point::default());
        Size { w: content.w, h: content.h }
    }

    /// Scrolls a multi-line input with its wheel, if its text does not fit.
    /// Returns whether it took the wheel, so no ancestor scrolls then.
    pub(crate) fn wheel_input(&mut self, host: u32, dy: f32) -> bool {
        if !self.nodes[host as usize].rare.input.as_deref().is_some_and(|i| i.multiline) {
            return false;
        }
        let field = self.field_of(host);
        let text = text_size(&self.caret_map(host));
        let limit = max_scroll(text, self.view_size(host), true).y;
        let current = self.input_of(host).scroll.y;
        if limit <= 0. || (current + dy).clamp(0., limit) == current {
            // At an end the wheel goes on to the ancestors, as it does for a scroll box.
            return false;
        }
        self.input_mut(host).scroll.y = (current + dy).clamp(0., limit);
        self.queue_paint(field);
        true
    }

    /// Applies a text command to the input at `host`, and records the change
    /// as a step of `kind`. Returns whether the edit changed.
    fn change(&mut self, host: u32, command: EditCommand, kind: Kind) -> bool {
        let map = self.caret_map(host);
        let input = self.input_mut(host);
        let before = input.edit.clone();
        let replaced = apply(input, &map, command);
        input.history.record(&before, &input.edit, replaced, kind);
        self.after_edit(host, &before)
    }

    /// Undoes or redoes one step of the input at `host`, with `step`. The
    /// caret is shown where the step leaves it, and on_change is called once
    /// when the text changed. Returns whether the edit changed.
    fn replay(&mut self, host: u32, step: fn(&mut History, &mut TextEdit) -> bool) -> bool {
        let input = self.input_mut(host);
        if input.edit.marked.is_some() {
            return false;
        }
        let before = input.edit.clone();
        if !step(&mut input.history, &mut input.edit) {
            return false;
        }
        input.goal_x = None;
        self.after_edit(host, &before)
    }

    /// The end of every change of the input at `host` from `before`: the caret
    /// blinks from now, the field shows the edit, and on_change is called once
    /// when the text changed. Returns whether the edit changed.
    fn after_edit(&mut self, host: u32, before: &TextEdit) -> bool {
        let input = self.input_of(host);
        if input.edit == *before {
            return false;
        }
        let text_changed = input.edit.text != before.text;
        self.restart_blink(host);
        self.sync_field(host);
        if text_changed {
            self.tell_change(host);
        }
        true
    }

    /// Copies what is selected in the input at `host`. Returns whether it did: nobody copies a password.
    fn copy_selection(&mut self, host: u32) -> bool {
        let text = {
            let Input { edit, password, .. } = self.input_of(host);
            if *password || !edit.is_selecting() {
                return false;
            }
            edit.text[edit.selection()].to_string()
        };
        self.clipboard.write(&text);
        true
    }

    /// Calls `on_change` of the input at `host`, and notes whether that changed the state of a view.
    fn tell_change(&mut self, host: u32) {
        let id = self.id(host);
        let heard = self.changes_view(|ui| ui.fire(host, |i| &mut i.on_change));
        if heard && let Some(input) = self.resolve(id).and_then(|n| self.nodes[n as usize].rare.input.as_deref_mut()) {
            input.heard = true;
        }
    }

    /// Puts the text of a description in the input `id`, when it has another one. The caret stays before what it was
    /// before, or else at its place in the text.
    pub(crate) fn answer_input(&mut self, id: NodeId, text: &str) {
        let Some(input) = self.input_host(id).map(|host| self.input_of(host)) else { return };
        let text = one_line(text, input.multiline);
        let (was, caret) = (&input.edit.text, input.edit.head);
        if *was == *text {
            return;
        }
        let caret = if text.len() != was.len() && text.ends_with(&was[caret..]) {
            text.len() - (was.len() - caret)
        } else {
            (0..=caret.min(text.len())).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0)
        };
        let all = caret == text.len();
        self.set_input_text(id, &text);
        if !all {
            self.set_input_selection(id, caret..caret);
        }
    }

    /// Calls the handler that `which` picks out of the input at `host`, if it
    /// has one. The handler is taken out while it runs, so it may use the Ui.
    pub(crate) fn fire(&mut self, host: u32, which: impl Fn(&mut Input) -> &mut Option<Handler>) {
        let Some(mut handler) = self.nodes[host as usize].rare.input.as_deref_mut().and_then(|i| which(i).take())
        else {
            return;
        };
        let id = self.id(host);
        handler(self, id);
        if self.is_live(id)
            && let Some(input) = self.nodes[host as usize].rare.input.as_deref_mut()
        {
            which(input).get_or_insert(handler);
        }
    }

    /// After layout: a focused input whose box changed since its caret was
    /// revealed reveals the caret again, and repaints its field.
    pub(crate) fn reveal_resized_focus(&mut self) {
        let host = self.focused_host();
        if host == NONE || self.input_of(host).revealed_for == self.view_size(host) {
            return;
        }
        self.reveal_caret(host);
        let field = self.field_of(host);
        self.queue_paint(field);
    }

    /// Where a caret at `x` of its line is shown. The spaces that end a
    /// wrapped line hang past the box, and the caret stays inside it.
    fn caret_x(&self, host: u32, x: f32) -> f32 {
        if self.input_of(host).multiline { x.min((self.view_size(host).w - CARET_WIDTH).max(0.)) } else { x }
    }

    /// A caret box at `x`, from `top` for `height`. Its left edge is moved
    /// down to a device pixel, so the box stays where the caret is.
    fn caret_box(&self, x: f32, top: f32, height: f32) -> Rect {
        let s = self.scale;
        Rect::new((x * s).floor() / s, top, CARET_WIDTH, height)
    }

    /// The clip of a field: its box, within the clip it is given.
    pub(crate) fn box_clip(&self, n: u32, origin: Point, clip: [f32; 4]) -> [f32; 4] {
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
        ensure_lines(&mut t, size.width, None);
        let map = self.input_of(host).map_of(&t).expect("shaped");
        // The text can only have shrunk since the last paint, so the scroll is kept in range.
        let limit = max_scroll(text_size(&map), self.view_size(host), self.input_of(host).multiline);
        let scroll = clamp_scroll(self.input_of(host).scroll, limit);
        self.input_mut(host).scroll = scroll;
        let input = self.input_of(host);
        let edit = input.edit.clone();
        let (caret_on, placeholder) = (input.caret_on, input.placeholder.clone());
        let focused = self.focused == host;
        let lh = map.line_height;
        let at = Point { x: origin.x - scroll.x, y: origin.y - scroll.y };
        let tinted = self.tinted(n).map(|color| TextStyle { color, ..(*t.style).clone() });
        let style = tinted.as_ref().unwrap_or(&t.style);
        let color = style.color;
        if edit.is_selecting() {
            let fill = self.selection_fill(host).opacity(alpha);
            for (line, from, to) in map.spans(edit.selection()) {
                // Rows share their edges: a row ends where the next one starts, on a device pixel.
                let top = self.snap_to_device(at.y + line as f32 * lh);
                let bottom = self.snap_to_device(at.y + (line + 1) as f32 * lh);
                let rect = Rect::new(at.x + from, top, to - from, bottom - top);
                out.push(quad(rect, [0.; 4], clip, fill, Color::TRANSPARENT, 0.));
            }
        }
        match placeholder.filter(|p| t.text.is_empty() && !p.is_empty()) {
            Some(p) => {
                let run = shape_text(t.font, &t.style, &p, &[], &mut *self.text, &mut self.shapes, self.frame);
                let lines = [LineSpan::whole(&run)];
                let draw = TextDraw::new(self.scale, style, &[], at, Placement::plain(), alpha * 0.5, clip);
                self.push_glyphs(&run, &lines, &draw, out);
            }
            None => {
                let run = t.run.clone().expect("shaped");
                let draw = TextDraw::new(self.scale, style, &[], at, Placement::plain(), alpha, clip);
                self.push_glyphs(&run, &t.lines, &draw, out);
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
            let color = self.input_of(host).caret.unwrap_or(color);
            let shown = if caret_on { color.opacity(alpha) } else { Color::TRANSPARENT };
            let rect = self.caret_box(at.x + self.caret_x(host, x), at.y + line as f32 * lh, lh);
            out.push(quad(rect, [0.; 4], clip, shown, Color::TRANSPARENT, 0.));
        }
        self.nodes[n as usize].text = Some(t);
    }
}

/// Applies one text command to the input's edit state. Goal columns are kept
/// across up and down, and dropped by every other command. Returns the range
/// of the old text the command replaced, or `None` when it replaced none.
fn apply(input: &mut Input, map: &CaretMap, command: EditCommand) -> Option<Range<usize>> {
    let goal = input.goal_x.take();
    let multiline = input.multiline;
    let password = input.password;
    // Going by words would tell where the words of a password end.
    let whole = |motion| match motion {
        Motion::WordLeft if password => Motion::Start,
        Motion::WordRight if password => Motion::End,
        motion => motion,
    };
    let edit = &mut input.edit;
    match command {
        EditCommand::Insert(text) => Some(edit.insert(&one_line(&text, multiline))),
        EditCommand::Enter | EditCommand::LineBreak => multiline.then(|| edit.insert("\n")),
        EditCommand::Move(motion, extend) => {
            if !extend && matches!(motion, Motion::Left | Motion::Right) && edit.is_selecting() {
                let range = edit.selection();
                edit.move_head(if motion == Motion::Left { range.start } else { range.end }, false);
            } else {
                let (to, next_goal) = map.target(&edit.text, edit, whole(motion), goal);
                input.goal_x = next_goal;
                input.edit.move_head(to, extend);
            }
            None
        }
        EditCommand::Delete(motion) => {
            let (to, next_goal) = map.target(&edit.text, edit, whole(motion), goal);
            input.goal_x = next_goal;
            Some(input.edit.delete_to(to))
        }
        EditCommand::SelectAll => {
            edit.select_all();
            None
        }
        EditCommand::Mark { text, selected } => Some(edit.mark(&one_line(&text, multiline), selected)),
        EditCommand::Unmark => {
            edit.unmark();
            None
        }
        EditCommand::Copy | EditCommand::Cut | EditCommand::Paste | EditCommand::Undo | EditCommand::Redo => None,
    }
}

/// The history kind of a command that types or deletes. A delete of a
/// selection, and every other command, is a step of its own.
fn kind_of(command: &EditCommand, selecting: bool) -> Kind {
    match command {
        EditCommand::Insert(_) => Kind::Typing,
        EditCommand::Delete(Motion::Left) if !selecting => Kind::Backspace,
        EditCommand::Delete(Motion::Right) if !selecting => Kind::Forward,
        _ => Kind::Other,
    }
}

/// The size of the text as it is laid out: its width, and the height of its lines.
fn text_size(map: &CaretMap) -> Size {
    Size { w: map.width, h: map.lines.len() as f32 * map.line_height }
}

/// How far a text of size `text` can scroll in a box of size `view`. A single
/// line scrolls sideways past the caret's width, several lines up and down.
fn max_scroll(text: Size, view: Size, multiline: bool) -> Point {
    if multiline {
        Point { x: 0., y: (text.h - view.h).max(0.) }
    } else {
        Point { x: (text.w + CARET_WIDTH - view.w).max(0.), y: 0. }
    }
}

fn clamp_scroll(scroll: Point, limit: Point) -> Point {
    Point { x: scroll.x.clamp(0., limit.x), y: scroll.y.clamp(0., limit.y) }
}

/// The scroll that keeps the span `start..end` inside a view of `size`, from
/// `scroll`: it moves the least that shows the span's start and its end.
fn follow(scroll: f32, start: f32, end: f32, size: f32) -> f32 {
    if start < scroll {
        start
    } else if end > scroll + size {
        end - size
    } else {
        scroll
    }
}
