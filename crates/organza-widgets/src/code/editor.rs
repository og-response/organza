//! The code editor. The text is a list of lines, and only those in view are
//! nodes. A text input of one line lies over the line of the caret: it draws the
//! caret, and gives the keys, the input methods and the clipboard to the editor.

use std::cell::{Cell, OnceCell, RefCell, RefMut};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::text::{FontSpec, TextStyle, columns};
use organza::{
    Color, Cursor, DragEvent, DragPhase, EditCommand, El, GridShape, Key, Lasting, Local, Motion, Point, PointerButton,
    PressEvent, Slot, Span, Ui, VirtualGrid, div, rich_text, span, text, text_input,
};

use super::CODE_FONT;
use super::buffer::{Buffer, CodePlace, Habits, Kind, Selection, column_at};
use super::highlight::{CodeColors, Part, Syntax};
use crate::Theme;
use crate::callback::Callback;
use crate::kept::{Handle, Kept, OnPage};
use crate::theme::DISABLED;
use crate::value::Given;

/// The space at the left of the code, and on both sides of the line numbers.
pub(super) const PAD: f32 = 10.;
/// The space above the first line and below the last one.
pub(super) const EDGE: f32 = 6.;
/// The height of a line, in text sizes.
pub(super) const LINE: f32 = 1.6;
/// How near to an edge of the view the caret comes before the code scrolls sideways.
const MARGIN: f32 = 24.;
/// How much of a line is drawn. A longer one is most often not written by hand.
pub(super) const SHOWN: usize = 10_000;
/// How often the code scrolls while the pointer drags a selection past an edge.
const SCROLLS: Duration = Duration::from_millis(40);

/// How a [`CodeEditor`] looks and what its keys do.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeOptions {
    /// Whether the lines have numbers.
    pub line_numbers: bool,
    /// Whether the code can only be read, selected and copied.
    pub read_only: bool,
    /// How many columns a tab is wide, and how many spaces the Tab key types.
    pub tab: usize,
    /// Whether the Tab key types a tab, and not spaces.
    pub tabs: bool,
    /// The size of the letters, in logical pixels.
    pub text_size: f32,
    /// The font. It has one width for all letters.
    pub font: Rc<str>,
    /// The colours of the code. Without them they follow the theme.
    pub colors: Option<CodeColors>,
}

impl Default for CodeOptions {
    fn default() -> CodeOptions {
        CodeOptions {
            line_numbers: true,
            read_only: false,
            tab: 4,
            tabs: false,
            text_size: 13.,
            font: CODE_FONT.into(),
            colors: None,
        }
    }
}

/// What is shown in a line apart from its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Selected,
    Pair,
    Composing,
    /// Words that a diff removes, or adds.
    Removed,
    Added,
}

/// What a row shows, so that a row whose line did not change is left alone.
#[derive(Default, PartialEq)]
pub(super) struct Shown {
    pub line: String,
    pub parts: Vec<(Range<usize>, Part)>,
    pub marks: Vec<(Range<usize>, Mark)>,
}

/// What a drag selects: letters, words or lines, starting with these.
#[derive(Clone)]
struct Drag {
    from: Range<CodePlace>,
    count: u32,
    /// Where the pointer is.
    pos: Point,
}

/// The nodes of the lines and of their numbers.
struct Rows {
    lines: VirtualGrid<RefCell<Option<Shown>>>,
    numbers: Option<VirtualGrid<()>>,
    /// The width of a letter.
    letter: f32,
}

/// What the app gave to an editor, and what the user did with it. It outlives the nodes, which are made anew for each
/// page that the editor comes to.
struct Source {
    theme: Given<Theme>,
    options: Given<CodeOptions>,
    lang: Given<String>,
    /// The code that the app gave at first.
    first: Given<String>,
    buffer: OnceCell<RefCell<Buffer>>,
    /// How far the code is scrolled. None when it goes to the caret as soon as there are nodes.
    scroll: Cell<Option<Point>>,
    /// The nodes in which an input method composes text, or did last.
    composer: RefCell<Weak<State>>,
    on_change: RefCell<Option<Callback<CodeEditor>>>,
}

struct State {
    source: Rc<Kept<Source, State>>,
    /// The theme of these nodes, and the colours of the code on it. Another place may show the editor in others.
    theme: Given<Theme>,
    colors: Given<CodeColors>,
    rows: RefCell<Option<Rows>>,
    root: Slot,
    view: Slot,
    body: Slot,
    /// The box behind the line of the caret.
    current: Slot,
    input: Slot,
    gutter: Slot,
    numbers: Slot,
    drag: RefCell<Option<Drag>>,
}

/// An editor for code. Make one with [`Theme::code_editor`], keep it in the state
/// of the app, and put its [`CodeEditor::el`] on the page, with a height. A clone
/// is the same editor.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{CodePlace, Theme};
///
/// let editor = Theme::light().code_editor("rust", "fn main() {}\n");
/// let page = div().size_full().flex_col().child(editor.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
/// ui.prepare();
/// let place = CodePlace::new(0, 11);
/// editor.select(&mut ui, place..place);
/// editor.insert(&mut ui, " todo!() ");
/// assert_eq!(editor.text(), "fn main() { todo!() }\n");
/// ```
#[derive(Clone)]
pub struct CodeEditor(Handle<Source, State>);

impl Theme {
    /// An editor for code in the language named `lang` as after a code fence,
    /// such as `rust`, `js` or `python`, with `code` in it. See [`CodeEditor`].
    pub fn code_editor(&self, lang: &str, code: impl Into<String>) -> CodeEditor {
        CodeEditor(Handle::new(Source {
            theme: Given::new(self.clone()),
            options: Given::new(CodeOptions::default()),
            lang: Given::new(lang.to_string()),
            first: Given::new(code.into()),
            buffer: OnceCell::new(),
            scroll: Cell::new(Some(Point::default())),
            composer: RefCell::default(),
            on_change: RefCell::new(None),
        }))
    }

    /// The colours for code on this theme: those for a dark page when its surface is dark.
    pub fn code_colors(&self) -> CodeColors {
        let Color { r, g, b, .. } = self.surface;
        if r + g + b < 1.5 { CodeColors::dark() } else { CodeColors::light() }
    }
}

impl CodeEditor {
    /// Changes how the editor looks and what its keys do. Call it before the editor is on the page.
    pub fn options(self, options: CodeOptions) -> CodeEditor {
        self.0.get().options.take(&Given::new(CodeOptions { tab: options.tab.clamp(1, 16), ..options }));
        self
    }

    /// Calls `f` with the editor after each change of the code that the user makes. [`CodeEditor::text`] puts the whole
    /// code together, so with long code call it when the text is needed, and not at each letter.
    pub fn on_change(self, f: impl FnMut(&mut Ui, CodeEditor) + 'static) -> CodeEditor {
        *self.0.get().on_change.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// The editor for the page. It has one place there, and the app gives it a height. An editor that leaves the page and
    /// comes back is as the user left it.
    pub fn el(&self) -> El {
        let state = self.0.draw(State::new);
        let shared = Local::of(&state);
        let theme = state.theme.get();
        let (rows, scroll) = (shared.clone(), shared.clone());
        let (press, drag) = (shared.clone(), shared.clone());
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .cursor(Cursor::Text)
            .on_scroll_metrics(move |ui, _, _| rows.get().update(ui))
            .on_scroll(move |ui, _| scroll.get().scrolled(ui))
            .on_press(move |ui, _, e| press.get().press(ui, e))
            .on_drag(move |ui, _, e| drag.get().drag(ui, e))
            .child(div().slot(&state.body).relative().flex_shrink_0().w_full().keep_children());
        div()
            .local(&shared)
            .slot(&state.root)
            .flex_row()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.surface)
            .border(1.)
            .border_color(theme.edge())
            .invalid_border_color(theme.danger)
            .disabled_opacity(DISABLED)
            .rounded(theme.frame_radius())
            .children(self.0.get().options.get().line_numbers.then(|| state.gutter(&shared)))
            .child(theme.thumbed(&state.view, view).flex_1().min_w_0().min_h_0())
    }

    /// The code, with a newline between the lines.
    pub fn text(&self) -> String {
        self.0.get().buffer().text()
    }

    /// Replaces the code. The caret goes to the start, and the steps that could be undone are gone. It does not call
    /// `on_change`, and changes nothing when the code is the same.
    pub fn set_text(&self, ui: &mut Ui, code: &str) {
        let same = self.0.get().buffer().is(code);
        if !same {
            let new = Buffer::new(code, self.0.get().habits());
            *self.0.get().buffer() = new;
            self.page(ui).refresh(ui, true);
        }
    }

    /// How many lines the code has: at least one.
    pub fn line_count(&self) -> usize {
        self.0.get().buffer().len()
    }

    /// The line `line`, counted from 0, without its newline. It is empty past the last line.
    pub fn line(&self, line: usize) -> String {
        self.0.get().buffer().line(line).to_string()
    }

    /// The selected part of the code. When it is empty, the caret stands there.
    pub fn selection(&self) -> Range<CodePlace> {
        self.0.get().buffer().selection.range()
    }

    /// The selected code.
    pub fn selected_text(&self) -> String {
        let buffer = self.0.get().buffer();
        buffer.slice(buffer.selection.range())
    }

    /// Selects the code in `range`, with the caret at its end, and scrolls there. An empty range moves the caret.
    pub fn select(&self, ui: &mut Ui, range: Range<CodePlace>) {
        self.page(ui).with(ui, |buffer| {
            let (start, end) = (buffer.clamp(range.start), buffer.clamp(range.end));
            buffer.go(start, false);
            buffer.go(end, true);
        });
    }

    /// Puts `code` in the place of the selection, as one step that can be undone. It calls `on_change`.
    pub fn insert(&self, ui: &mut Ui, code: &str) {
        self.page(ui).change(ui, |buffer| {
            // Not a part of what was typed before.
            buffer.go(buffer.selection.head, true);
            buffer.insert(code, Kind::Other);
        });
    }

    /// Takes the last step of the user or of [`CodeEditor::insert`] back.
    pub fn undo(&self, ui: &mut Ui) {
        self.page(ui).change(ui, |buffer| {
            buffer.undo();
        });
    }

    /// Makes the last undone step again.
    pub fn redo(&self, ui: &mut Ui) {
        self.page(ui).change(ui, |buffer| {
            buffer.redo();
        });
    }

    /// Gives the editor the keyboard.
    pub fn focus(&self, ui: &mut Ui) {
        // This may put it on the page.
        ui.layout();
        let page = self.page(ui);
        page.update(ui);
        if let Some(input) = page.input.get() {
            ui.focus(input);
        }
    }

    /// The nodes that show it, or some that are on no page.
    fn page(&self, ui: &Ui) -> Rc<State> {
        self.0.page(ui, State::new)
    }
}

impl OnPage for State {
    fn view(&self) -> &Slot {
        &self.view
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        let (this, new) = (&self.source, &next.source);
        this.fits(new) && this.options.get().line_numbers == new.options.get().line_numbers
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let (this, new) = (&self.source, &next.source);
        // The ground has the theme of `next` already. In other places the editor keeps its colours.
        let is_recolored = self.theme.go_on(&next.theme) | self.colors.go_on(&next.colors);
        if !this.go_on(self, new, next) {
            if is_recolored {
                self.renew(ui);
                self.show(ui, false);
            }
            return;
        }
        Callback::go_on_any(&this.on_change, &new.on_change);
        this.theme.take(&new.theme);
        let is_set_anew = this.options.go_on(&new.options);
        if this.lang.go_on(&new.lang) || is_set_anew {
            let habits = this.habits();
            this.buffer().set_habits(habits);
        }
        let first = this.first.go_on(&new.first).then(|| this.first.get());
        if let Some(code) = first.filter(|code| !this.buffer().is(code)) {
            let new = Buffer::new(&code, this.habits());
            *this.buffer() = new;
        }
        if is_recolored || is_set_anew {
            self.renew(ui);
        }
        if is_set_anew {
            this.elsewhere(ui, self, |other, ui| other.renew(ui));
        }
        self.refresh(ui, false);
    }
}

/// `line` as it is drawn: spaces up to the next stop in the place of a tab, and not more than [`SHOWN`] bytes.
fn drawn(line: &str, tab: usize) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        if out.len() >= SHOWN {
            break;
        }
        if c == '\t' {
            let wide = tab - column % tab;
            out.extend(std::iter::repeat_n(' ', wide));
            column += wide;
        } else {
            out.push(c);
            column += columns(c);
        }
    }
    out
}

/// The byte of the drawn line at which the byte `at` of `line` is.
fn to_drawn(line: &str, at: usize, tab: usize) -> usize {
    let head = &line[..at];
    let tabs = head.bytes().any(|b| b == b'\t');
    if tabs { drawn(head, tab).len() } else { at }.min(SHOWN)
}

/// The byte of `line` at which the byte `at` of the drawn line is: the nearer end of a tab, or with `right` its end.
fn from_drawn(line: &str, at: usize, tab: usize, right: bool) -> usize {
    let (mut out, mut column) = (0, 0);
    for (i, c) in line.char_indices() {
        let wide = if c == '\t' { tab - column % tab } else { c.len_utf8() };
        if at < out + wide {
            let past = at > out && (right || at - out > wide / 2);
            return if past && c == '\t' { i + 1 } else { i };
        }
        out += wide;
        column += if c == '\t' { wide } else { columns(c) };
    }
    line.len()
}

impl Shown {
    /// The spans of the row.
    pub fn spans(&self, theme: &Theme, colors: &CodeColors, tab: usize) -> Vec<Span> {
        let end = self.line.len();
        let mut cuts = vec![0, end];
        for range in self.parts.iter().map(|(r, _)| r).chain(self.marks.iter().map(|(r, _)| r)) {
            cuts.extend([range.start, range.end.min(end)]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let (mut out, mut column, mut drawn_len, mut parts) = (Vec::new(), 0, 0, self.parts.iter().peekable());
        let marked = |at: usize, mark: Mark| self.marks.iter().any(|(r, m)| *m == mark && r.contains(&at));
        let look = |piece: Span, at: usize| {
            let piece = if marked(at, Mark::Composing) { piece.underline() } else { piece };
            if marked(at, Mark::Selected) {
                piece.bg(theme.focus.opacity(0.3))
            } else if marked(at, Mark::Pair) {
                piece.bg(theme.muted.opacity(0.3))
            } else if marked(at, Mark::Removed) {
                piece.bg(colors.removed.opacity(0.28))
            } else if marked(at, Mark::Added) {
                piece.bg(colors.added.opacity(0.28))
            } else {
                piece
            }
        };
        for cut in cuts.windows(2) {
            if drawn_len >= SHOWN {
                break;
            }
            let mut words = String::with_capacity(cut[1] - cut[0]);
            for c in self.line[cut[0]..cut[1]].chars().take(SHOWN - drawn_len) {
                let wide = if c == '\t' { tab - column % tab } else { columns(c) };
                if c == '\t' {
                    words.extend(std::iter::repeat_n(' ', wide))
                } else {
                    words.push(c)
                }
                column += wide;
            }
            drawn_len += words.len();
            while parts.next_if(|(range, _)| range.end <= cut[0]).is_some() {}
            let part = parts.peek().filter(|(range, _)| range.contains(&cut[0]));
            let piece = span(words);
            out.push(look(if let Some((_, part)) = part { piece.text_color(colors.of(*part)) } else { piece }, cut[0]));
        }
        // The selected end of a line is as wide as a letter.
        if marked(end, Mark::Selected) {
            out.push(look(span(" "), end));
        }
        if out.is_empty() { vec![span("")] } else { out }
    }
}

impl Source {
    fn habits(&self) -> Habits {
        let options = self.options.get();
        Habits { syntax: Syntax::of(&self.lang.get()), tab: options.tab, tabs: options.tabs }
    }

    fn buffer(&self) -> RefMut<'_, Buffer> {
        self.buffer.get_or_init(|| RefCell::new(Buffer::new(&self.first.get(), self.habits()))).borrow_mut()
    }

    /// Whether the nodes in which an input method composed last are there still. Of another window it is not known here.
    fn has_composer(&self, ui: &Ui) -> bool {
        let composer = self.composer.borrow().upgrade();
        composer.is_some_and(|page| page.is_there(ui) || page.view.window() != Some(ui.window_id()))
    }
}

impl State {
    fn new(source: Rc<Kept<Source, State>>) -> State {
        let theme = source.theme.get();
        let colors = source.options.get().colors.unwrap_or_else(|| theme.code_colors());
        State {
            source,
            theme: Given::new(Theme::clone(&theme)),
            colors: Given::new(colors),
            rows: RefCell::new(None),
            root: Slot::default(),
            view: Slot::default(),
            body: Slot::default(),
            current: Slot::default(),
            input: Slot::default(),
            gutter: Slot::default(),
            numbers: Slot::default(),
            drag: RefCell::new(None),
        }
    }

    fn options(&self) -> Rc<CodeOptions> {
        self.source.options.get()
    }

    fn buffer(&self) -> RefMut<'_, Buffer> {
        self.source.buffer()
    }

    /// The height of a line.
    fn line(&self) -> f32 {
        (self.options().text_size * LINE).round()
    }

    /// Sets the text of `el` as the code.
    fn set(&self, el: El) -> El {
        let options = self.options();
        el.text_size(options.text_size).font_family(&options.font).line_height(self.line())
    }

    /// The width of a letter.
    fn letter(&self, ui: &mut Ui) -> f32 {
        let options = self.options();
        let font = FontSpec { family: Some(options.font.clone()), ..FontSpec::default() };
        ui.text_width("0", &TextStyle { font, size: options.text_size, ..TextStyle::default() })
    }

    fn shape(&self) -> GridShape {
        GridShape::rows(self.line()).padding(0., EDGE, EDGE)
    }

    /// The column of the line numbers. It scrolls with the code, but not sideways.
    fn gutter(&self, shared: &Local<Rc<State>>) -> El {
        let theme = self.theme.get();
        let (scroll, press) = (shared.clone(), shared.clone());
        div()
            .slot(&self.gutter)
            .flex_shrink_0()
            .overflow_y_scroll()
            .on_scroll(move |ui, _| scroll.get().scroll_together(ui, false))
            .on_press(move |ui, _, e| press.get().press_number(ui, e))
            .text_color(theme.muted)
            .child(div().slot(&self.numbers).relative().flex_shrink_0().keep_children())
    }

    /// The code was scrolled.
    fn scrolled(&self, ui: &mut Ui) {
        self.note_scroll(ui);
        self.scroll_together(ui, true);
    }

    /// Notes how far the code is scrolled.
    fn note_scroll(&self, ui: &Ui) {
        let Some(view) = self.view.get() else { return };
        if let (Some(x), Some(y)) = (ui.scroll_x(view), ui.scroll_y(view)) {
            self.source.scroll.set(Some(Point { x, y }));
        }
    }

    /// Scrolls new nodes to where the code was on the page before, or to the caret when that went elsewhere since then.
    fn scroll_back(&self, ui: &mut Ui, rows: &mut Rows) {
        match (self.source.scroll.get(), self.view.get()) {
            (Some(to), Some(view)) if to != Point::default() => {
                rows.lines.scroll_to(ui, to.y);
                ui.scroll_to_x(view, to.x);
            }
            (None, _) => self.reveal(ui, rows),
            _ => {}
        }
        if let (Some(numbers), Some(view)) = (rows.numbers.as_mut(), self.view.get()) {
            let y = ui.scroll_y(view).unwrap_or(0.);
            if y != 0. {
                numbers.scroll_to(ui, y);
            }
        }
        self.note_scroll(ui);
    }

    /// Scrolls until the caret is in view.
    fn reveal(&self, ui: &mut Ui, rows: &mut Rows) {
        let line = self.buffer().selection.head.line;
        rows.lines.reveal(ui, line);
        self.reveal_column(ui, rows.letter);
    }

    /// Has the numbers follow the code, or the code the numbers.
    fn scroll_together(&self, ui: &mut Ui, code_moved: bool) {
        let (Some(view), Some(gutter)) = (self.view.get(), self.gutter.get()) else { return };
        let (from, to) = if code_moved { (view, gutter) } else { (gutter, view) };
        if let Some(y) = ui.scroll_y(from).filter(|&y| ui.scroll_y(to) != Some(y)) {
            ui.scroll_to(to, y);
        }
    }

    /// An input of which only the caret is seen: the rows draw the code.
    fn blank_input(&self) -> El {
        self.set(text_input("")).text_color(Color::TRANSPARENT).caret_color(self.theme.get().text)
    }

    /// Makes the nodes in the code: the box behind the line of the caret, and the input.
    fn furnish(self: &Rc<Self>, ui: &mut Ui) -> Option<Rows> {
        let (body, line) = (self.body.get()?, self.line());
        let current = div().slot(&self.current).absolute().left(0.).right(0.).h(line).ignore_pointer();
        let (edits, keys, leaves) = (self.clone(), self.clone(), self.clone());
        let input = self
            .blank_input()
            .slot(&self.input)
            .absolute()
            .left(PAD)
            .right(0.)
            .h(line)
            .ignore_pointer()
            .access_label("Code")
            .keys_first()
            .on_key(move |ui, _, key| keys.key(ui, key))
            .on_edit(move |ui, _, edit| edits.edit(ui, edit))
            .on_focus_visible(move |ui, _, on| leaves.focus_moved(ui, on));
        ui.append(body, current)?;
        ui.append(body, input)?;
        let numbers = self.numbers.get().map(|numbers| VirtualGrid::new(numbers, self.shape()));
        Some(Rows { lines: VirtualGrid::new(body, self.shape()), numbers, letter: self.letter(ui) })
    }

    /// Gives the nodes in the code the look that the editor has here now. [`State::show`] has to follow. The input stays:
    /// with another one an input method would lose the text that it composes.
    fn renew(&self, ui: &mut Ui) {
        let Ok(mut rows) = self.rows.try_borrow_mut() else { return };
        let (Some(rows), Some(input), Some(current)) = (rows.as_mut(), self.input.get(), self.current.get()) else {
            return;
        };
        rows.lines.clear(ui);
        rows.lines.set_shape(self.shape());
        if let Some(numbers) = &mut rows.numbers {
            numbers.clear(ui);
            numbers.set_shape(self.shape());
        }
        rows.letter = self.letter(ui);
        let line = self.line();
        for node in [current, input] {
            ui.set_style(node, |s| s.size.height = Dimension::Length(line));
        }
        ui.restyle_input(input, self.blank_input());
        if ui.focused() == Some(input) {
            self.border(ui, true);
        }
    }

    /// Brings the rows in line with the scroll and the size of the view.
    fn update(self: &Rc<Self>, ui: &mut Ui) {
        // A view that waits to be drawn may show the editor again, and does so before the rows are borrowed.
        ui.layout();
        // While the rows change, the view tells of its new size once more.
        let Ok(mut rows) = self.rows.try_borrow_mut() else { return };
        if rows.is_none() {
            let is_new = self.input.get().is_none();
            if is_new && !self.source.has_composer(ui) {
                // What an input method composed on the page before stays as it is.
                self.buffer().composing = None;
            }
            *rows = self.furnish(ui);
            if let Some(rows) = rows.as_mut() {
                self.fit(ui, rows);
                self.place_input(ui);
                if is_new {
                    self.scroll_back(ui, rows);
                }
            }
        }
        let Some(rows) = rows.as_mut() else { return };
        // What changed the code in another window reaches these rows only when its event is over.
        if rows.lines.count() != self.source.buffer().len() {
            self.fit(ui, rows);
        }
        self.draw(ui, rows);
    }

    /// Gives the code and the column of numbers their widths, and tells the grids how many lines there are.
    fn fit(&self, ui: &mut Ui, rows: &mut Rows) {
        let (count, columns) = {
            let buffer = self.buffer();
            (buffer.len(), buffer.columns())
        };
        let length = |w: f32| LengthPercentageAuto::Length(w.ceil());
        // Room for the caret behind the longest line, and for the selected end of it.
        let wide = length((columns.min(SHOWN) + 2) as f32 * rows.letter + PAD);
        if let Some(body) = self.body.get() {
            ui.set_style(body, |s| s.min_size.width = wide);
        }
        rows.lines.set_count(count);
        if let (Some(numbers), Some(gutter)) = (rows.numbers.as_mut(), self.gutter.get()) {
            numbers.set_count(count);
            let digits = count.to_string().len().max(2);
            ui.set_style(gutter, |s| s.min_size.width = length(digits as f32 * rows.letter + 2. * PAD));
        }
    }

    fn draw(&self, ui: &mut Ui, rows: &mut Rows) {
        let (theme, colors, tab) = (self.theme.get(), self.colors.get(), self.options().tab);
        let (pair, selection) = {
            let mut buffer = self.buffer();
            (buffer.pair(), buffer.selection)
        };
        rows.lines.update(
            ui,
            &mut |_| {
                let row = self.set(rich_text([span("")])).pl(PAD).whitespace_nowrap().text_color(theme.text);
                (row, RefCell::new(None))
            },
            &mut |ui, cell| {
                let shown = self.shown(cell.index, &selection, pair);
                let before = cell.state.get_mut();
                if before.as_ref() != Some(&shown) {
                    ui.set_rich_text(cell.node, shown.spans(&theme, &colors, tab));
                    *before = Some(shown);
                }
            },
        );
        if let Some(numbers) = &mut rows.numbers {
            let here = selection.head.line;
            numbers.update(ui, &mut |_| (self.set(text("")).px(PAD).text_right(), ()), &mut |ui, cell| {
                ui.set_text(cell.node, &(cell.index + 1).to_string());
                ui.set_text_color(cell.node, if cell.index == here { theme.text } else { theme.muted });
            });
        }
    }

    /// What the line `line` shows.
    fn shown(&self, line: usize, selection: &Selection, pair: Option<[CodePlace; 2]>) -> Shown {
        let mut buffer = self.buffer();
        let mut shown = Shown { line: buffer.line(line).to_string(), ..Shown::default() };
        buffer.parts(line, &mut shown.parts);
        let end = shown.line.len();
        let mut mark = |range: &Range<CodePlace>, mark: Mark| {
            if range.start < range.end && range.start.line <= line && line <= range.end.line {
                let from = if range.start.line == line { range.start.column } else { 0 };
                // The end of the line is selected with it.
                let to = if range.end.line == line { range.end.column } else { end + 1 };
                shown.marks.push((from..to, mark));
            }
        };
        mark(&selection.range(), Mark::Selected);
        if let Some(composing) = &buffer.composing {
            mark(composing, Mark::Composing);
        }
        for at in pair.into_iter().flatten() {
            mark(&(at..CodePlace { column: at.column + 1, ..at }), Mark::Pair);
        }
        shown
    }

    /// Shows the code, the selection and the caret as they are now, wherever the editor is. With `reveal` it scrolls to the
    /// caret here.
    fn refresh(self: &Rc<Self>, ui: &mut Ui, reveal: bool) {
        self.show(ui, reveal);
        self.source.elsewhere(ui, self, |other, ui| other.show(ui, false));
    }

    /// The same in these nodes alone.
    fn show(self: &Rc<Self>, ui: &mut Ui, reveal: bool) {
        // As in `update`.
        ui.layout();
        if let Ok(mut rows) = self.rows.try_borrow_mut() {
            if let Some(rows) = rows.as_mut() {
                self.fit(ui, rows);
                self.place_input(ui);
                if reveal {
                    self.reveal(ui, rows);
                }
                self.draw(ui, rows);
            } else if reveal {
                self.source.scroll.set(None);
            }
        }
        self.scroll_together(ui, true);
    }

    /// Puts the input over the line of the caret, with the text of that line. What is composed here is marked in it, so that
    /// the system knows where it is.
    fn place_input(&self, ui: &mut Ui) {
        let (Some(input), Some(current)) = (self.input.get(), self.current.get()) else { return };
        let (tab, is_composing) = (self.options().tab, self.is_composing());
        let (line, words, at, marked, alone, steps) = {
            let buffer = self.buffer();
            let CodePlace { line, column } = buffer.selection.head;
            let text = buffer.line(line);
            let composed = buffer.composing.as_ref().filter(|at| is_composing && at.start.line == at.end.line);
            let (words, at, marked) = if let Some(at) = composed {
                // It is whole there, also behind the last letter that is drawn.
                let (from, to) = (at.start.column, at.end.column);
                let rest = [&text[..from], &text[to..]].concat();
                let (mut words, start) = (drawn(&rest, tab), to_drawn(&rest, from, tab));
                let start = (0..=start).rev().find(|&at| words.is_char_boundary(at)).unwrap_or(0);
                words.insert_str(start, &text[from..to]);
                let place = |column: usize| start + column.clamp(from, to) - from;
                (words, place(buffer.selection.anchor.column)..place(column), start..start + to - from)
            } else {
                let at = to_drawn(text, column, tab);
                (drawn(text, tab), at..at, 0..0)
            };
            (line, words, at, marked, buffer.selection.is_empty(), (buffer.can_undo(), buffer.can_redo()))
        };
        let top = LengthPercentageAuto::Length(EDGE + line as f32 * self.line());
        ui.set_style(input, |s| s.inset.top = top);
        ui.set_style(current, |s| s.inset.top = top);
        let hover = if alone { self.theme.get().hover } else { Color::TRANSPARENT };
        ui.set_bg(current, hover);
        ui.set_input_steps(input, steps.0, steps.1);
        ui.set_input_text(input, &words);
        ui.set_input_selection(input, at);
        ui.set_input_marked(input, marked);
    }

    /// Scrolls sideways until the caret is in view.
    fn reveal_column(&self, ui: &mut Ui, letter: f32) {
        let (Some(view), Some(body)) = (self.view.get(), self.body.get()) else { return };
        let column = {
            let buffer = self.buffer();
            let CodePlace { line, column } = buffer.selection.head;
            column_at(buffer.line(line), column, self.options().tab).min(SHOWN)
        };
        ui.layout();
        // The caret itself says it exactly, also after letters of another width.
        let caret = self.input.get().and_then(|input| ui.caret_rect(input)).zip(ui.bounds(body));
        let x = caret.map_or(PAD + column as f32 * letter, |(caret, body)| caret.x - body.x);
        let Some(metrics) = ui.scroll_metrics(view) else { return };
        let (at, wide) = (metrics.offset.x, metrics.view.w);
        let margin = MARGIN.min(wide / 4.);
        let to = at.min((x - margin - PAD).max(0.)).max(x + margin - wide);
        if to != at {
            ui.scroll_to_x(view, to);
        }
    }

    /// Runs `f` on the code, and shows what became of it.
    fn with(self: &Rc<Self>, ui: &mut Ui, f: impl FnOnce(&mut Buffer)) {
        {
            let mut buffer = self.buffer();
            f(&mut buffer);
            buffer.composing = None;
        }
        self.refresh(ui, true);
    }

    /// The same for what changes the code: the app hears of it.
    fn change(self: &Rc<Self>, ui: &mut Ui, f: impl FnOnce(&mut Buffer)) {
        self.with(ui, f);
        self.tell(ui);
    }

    fn tell(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(on_change) = &*self.source.on_change.borrow() {
            on_change.call(ui, CodeEditor(Handle::to(&self.source)));
        }
    }

    /// Where the caret goes in its line with Left or Right. The input knows it: it has the letters as they are drawn.
    fn beside(&self, ui: &mut Ui, motion: Motion) -> usize {
        let tab = self.options().tab;
        let (text, column) = {
            let buffer = self.buffer();
            let CodePlace { line, column } = buffer.selection.head;
            (buffer.line(line).to_string(), column)
        };
        let right = matches!(motion, Motion::Right);
        let input = self.input.get().filter(|_| to_drawn(&text, column, tab) + 4 < SHOWN);
        if let Some(input) = input {
            // The input gives its edits to the editor, but not those that are made while it does.
            ui.edit(EditCommand::Move(motion, false));
            let to = ui.input_selection(input).map(|s| from_drawn(&text, s.end, tab, right));
            if let Some(to) = to.filter(|&to| if right { to > column } else { to < column }) {
                return to;
            }
        }
        if right {
            column + text[column..].chars().next().map_or(0, char::len_utf8)
        } else {
            text[..column].char_indices().next_back().map_or(0, |(i, _)| i)
        }
    }

    /// Whether these are the nodes in which an input method composed last.
    fn is_composer(&self) -> bool {
        std::ptr::eq(self.source.composer.borrow().as_ptr(), self)
    }

    /// Whether an input method composes text in these nodes.
    fn is_composing(&self) -> bool {
        self.is_composer() && self.buffer().composing.is_some()
    }

    /// Makes an edit of the keyboard. Returns whether the input leaves it.
    fn edit(self: &Rc<Self>, ui: &mut Ui, edit: &EditCommand) -> bool {
        if !self.is_composer() {
            // What is composed in another place stays as it is.
            self.buffer().composing = None;
        }
        let read_only = self.options().read_only;
        match edit {
            EditCommand::Move(motion, extend) => {
                let at = self.stop(ui, *motion);
                self.with(ui, |buffer| buffer.go_by(*motion, *extend, || at));
                return true;
            }
            EditCommand::SelectAll => {
                self.with(ui, |buffer| {
                    let end = buffer.end();
                    buffer.selection = Selection { anchor: CodePlace::default(), head: end };
                });
                return true;
            }
            EditCommand::Copy | EditCommand::Cut => {
                self.copy(ui, *edit == EditCommand::Cut && !read_only);
                return true;
            }
            _ if read_only => return true,
            _ => {}
        }
        match edit {
            EditCommand::Mark { text, selected } => self.compose(ui, text, selected.clone()),
            EditCommand::Unmark => self.with(ui, |_| ()),
            EditCommand::Insert(text) => self.change(ui, |buffer| {
                if buffer.composing.is_some() {
                    buffer.compose("", 0..0);
                    buffer.insert(text, Kind::Other);
                } else {
                    buffer.type_text(text);
                }
            }),
            EditCommand::Enter | EditCommand::LineBreak => self.change(ui, Buffer::new_line),
            EditCommand::Delete(motion) => {
                let at = self.stop(ui, *motion);
                self.change(ui, |buffer| {
                    let back = if *motion == Motion::Left { buffer.step_back() } else { None };
                    let to = back.unwrap_or_else(|| match motion {
                        // Command-Backspace takes the indent too.
                        Motion::LineStart | Motion::ParagraphStart if buffer.selection.head.column > 0 => {
                            CodePlace { column: 0, ..buffer.selection.head }
                        }
                        _ => buffer.target(*motion, || at),
                    });
                    buffer.delete_to(to);
                });
            }
            EditCommand::Paste => {
                if let Some(text) = ui.copied_text() {
                    self.change(ui, |buffer| {
                        buffer.go(buffer.selection.head, true);
                        buffer.insert(&text, Kind::Other);
                    });
                }
            }
            EditCommand::Undo => self.step(ui, Buffer::undo),
            EditCommand::Redo => self.step(ui, Buffer::redo),
            _ => {}
        }
        true
    }

    fn step(self: &Rc<Self>, ui: &mut Ui, step: fn(&mut Buffer) -> bool) {
        let composing = self.buffer().composing.is_some();
        let done = !composing && step(&mut self.buffer());
        if done {
            self.change(ui, |_| ());
        }
    }

    /// The next stop beside the caret, for the motions by one letter.
    fn stop(&self, ui: &mut Ui, motion: Motion) -> usize {
        if matches!(motion, Motion::Left | Motion::Right) { self.beside(ui, motion) } else { 0 }
    }

    /// Copies the selected code, or the whole line without a selection.
    fn copy(self: &Rc<Self>, ui: &mut Ui, cut: bool) {
        let (text, range) = {
            let buffer = self.buffer();
            let selected = buffer.selection.range();
            let range = if selected.is_empty() { buffer.whole_line(selected.start.line) } else { selected };
            let text = buffer.slice(range.clone());
            (text, range)
        };
        if text.is_empty() {
            return;
        }
        ui.copy_text(&text);
        if cut {
            self.change(ui, |buffer| {
                buffer.selection = Selection { anchor: range.start, head: range.end };
                buffer.insert("", Kind::Other);
            });
        }
    }

    /// Shows what an input method composes.
    fn compose(self: &Rc<Self>, ui: &mut Ui, text: &str, selected: Range<usize>) {
        self.source.composer.replace(Rc::downgrade(self));
        self.buffer().compose(text, selected);
        self.refresh(ui, true);
        self.tell(ui);
    }

    /// The keys that are no edit in other inputs, or another one. The rest comes as an edit.
    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let write = !self.options().read_only;
        let name = key.name.to_lowercase();
        match (name.as_str(), key.command, key.option, key.control) {
            ("tab", false, false, false) if write => {
                self.change(ui, if key.shift { Buffer::outdent } else { Buffer::indent });
            }
            // With nothing selected, Escape leaves the editor as it does any input, and Tab then goes on from there.
            ("escape", false, false, false) if !self.buffer().selection.is_empty() => {
                self.with(ui, |buffer| buffer.go(buffer.selection.head, false));
            }
            ("up" | "down", false, true, false) if write => self.change(ui, |buffer| buffer.move_lines(name == "down")),
            ("pageup" | "pagedown", false, false, false) => {
                let page = self.rows.borrow().as_ref().map_or(1, |rows| rows.lines.rows_in_view()) as isize;
                let by = if name == "pageup" { -page } else { page };
                self.with(ui, |buffer| buffer.go_lines(by, key.shift));
            }
            ("/", true, false, false) if write => self.change(ui, Buffer::comment),
            ("]", true, false, false) if write => self.change(ui, Buffer::shift),
            ("[", true, false, false) if write => self.change(ui, Buffer::outdent),
            ("k", true, false, false) if write && key.shift => self.change(ui, Buffer::delete_lines),
            _ => return false,
        }
        true
    }

    /// Draws the border as it is with the focus, or without.
    fn border(&self, ui: &mut Ui, on: bool) {
        let theme = self.theme.get();
        let color = if on { theme.focus } else { theme.edge() };
        if let Some(root) = self.root.get() {
            ui.set_paint(root, |p| p.border_color = color);
        }
    }

    /// The input got the focus, or lost it. What an input method composed then stays as it is.
    fn focus_moved(self: &Rc<Self>, ui: &mut Ui, on: bool) {
        self.border(ui, on);
        let ends = !on && (self.is_composer() || !self.source.has_composer(ui));
        let composed = ends && self.buffer().composing.take().is_some();
        if composed {
            self.refresh(ui, false);
        }
    }

    /// The place in the code at `pos`, a point of the window.
    fn place_at(&self, ui: &mut Ui, pos: Point) -> Option<CodePlace> {
        let body = ui.bounds(self.body.get()?)?;
        let y = ((pos.y - body.y - EDGE) / self.line()).floor();
        let buffer = self.buffer();
        if y < 0. {
            return Some(CodePlace::default());
        }
        if y >= buffer.len() as f32 {
            return Some(buffer.end());
        }
        let (line, tab) = (y as usize, self.options().tab);
        let text = buffer.line(line).to_string();
        drop(buffer);
        let rows = self.rows.try_borrow().ok()?;
        let rows = rows.as_ref()?;
        let row = rows.lines.cell(line).map(|cell| cell.node);
        let column = match row.and_then(|row| ui.text_offset_at(row, pos)) {
            Some(at) => from_drawn(&text, at, tab, false),
            None => {
                let columns = ((pos.x - body.x - PAD) / rows.letter).round().max(0.) as usize;
                from_drawn(&text, columns.min(text.len()), tab, false)
            }
        };
        Some(CodePlace { line, column })
    }

    /// A press in the code puts the caret there. A second one takes the word, and a third one the line.
    fn press(self: &Rc<Self>, ui: &mut Ui, e: PressEvent) -> bool {
        if e.button != PointerButton::Primary {
            return false;
        }
        if let Some(input) = self.input.get() {
            ui.focus(input);
        }
        let Some(at) = self.place_at(ui, e.pos) else { return false };
        let from = self.unit(at, e.count);
        let extend = e.modifiers.shift && e.count == 1;
        self.with(ui, |buffer| {
            if !extend {
                buffer.go(from.start, false);
            }
            buffer.go(from.end, true);
        });
        let anchor = self.buffer().selection.anchor;
        let from = if extend { anchor..anchor } else { from };
        self.drag.replace(Some(Drag { from, count: e.count, pos: e.pos }));
        true
    }

    /// What a press takes: a place, a word or a line.
    fn unit(&self, at: CodePlace, count: u32) -> Range<CodePlace> {
        let buffer = self.buffer();
        match count {
            0 | 1 => at..at,
            2 => buffer.word_at(at),
            _ => buffer.whole_line(at.line),
        }
    }

    /// A press on a number selects the line, and with Shift all from the caret to there.
    fn press_number(self: &Rc<Self>, ui: &mut Ui, e: PressEvent) -> bool {
        if e.button != PointerButton::Primary {
            return false;
        }
        if let Some(input) = self.input.get() {
            ui.focus(input);
        }
        let Some(at) = self.place_at(ui, e.pos) else { return false };
        self.with(ui, |buffer| {
            let line = buffer.whole_line(at.line);
            if !e.modifiers.shift {
                buffer.go(line.start, false);
            }
            let back = line.start < buffer.selection.anchor;
            buffer.go(if back { line.start } else { line.end }, true);
        });
        true
    }

    fn drag(self: &Rc<Self>, ui: &mut Ui, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {}
            DragPhase::Move => {
                if let Some(drag) = &mut *self.drag.borrow_mut() {
                    drag.pos = e.pos;
                }
                self.drag_on(ui);
            }
            DragPhase::End => {
                self.drag.replace(None);
                if let Some(view) = self.view.get() {
                    ui.stop_timer(view);
                }
            }
        }
    }

    /// Selects up to the pointer. While it is past an edge of the view, the code scrolls there.
    fn drag_on(self: &Rc<Self>, ui: &mut Ui) {
        let Some(Drag { from, count, pos }) = self.drag.borrow().clone() else { return };
        let (Some(to), Some(view)) = (self.place_at(ui, pos), self.view.get()) else { return };
        let to = self.unit(to, count);
        let selection = if to.start < from.start {
            Selection { anchor: from.end, head: to.start }
        } else {
            Selection { anchor: from.start, head: to.end.max(from.end) }
        };
        if self.buffer().selection != selection {
            self.with(ui, |buffer| buffer.selection = selection);
        }
        let past =
            ui.bounds(view).is_some_and(|v| pos.y < v.y || pos.y > v.bottom() || pos.x < v.x || pos.x > v.right());
        if past {
            let state = self.clone();
            ui.after(view, SCROLLS, move |ui, _| state.drag_on(ui));
        } else {
            ui.stop_timer(view);
        }
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
