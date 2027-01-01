//! What changed between two texts, line by line. Only the lines in view are nodes.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::text::{FontSpec, TextStyle};
use organza::{
    Color, DragEvent, DragPhase, El, GridShape, Key, Lasting, Local, PointerButton, PressEvent, Role, Slot, Ui,
    VirtualGrid, div, rich_text, span, text,
};

use super::CODE_FONT;
use super::buffer::{Buffer, Habits};
use super::compare::{Common, changed_words, common};
use super::editor::{EDGE, LINE, Mark, PAD, SHOWN, Shown};
use super::highlight::{CodeColors, Syntax};
use crate::Theme;
use crate::kept::Made;
use crate::theme::DISABLED;
use crate::value::Given;

/// How strong the colour behind a changed line is, and how much of the selection's colour is over it.
const TINT: f32 = 0.12;
const CHOSEN: f32 = 0.25;
/// How often the lines scroll while the pointer drags a selection past an edge.
const SCROLLS: Duration = Duration::from_millis(40);

/// How a [`Diff`] looks.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffOptions {
    /// Whether the two texts are side by side, and not in one column with the removed lines above the added ones.
    pub side_by_side: bool,
    /// Whether the lines have numbers.
    pub line_numbers: bool,
    /// How many lines that did not change are shown around each change. The others are behind a line that opens. With
    /// [`usize::MAX`] all of them are shown.
    pub context: usize,
    /// What the line in the place of the hidden ones says after their number.
    pub folded: String,
    /// What a screen reader says before a removed line, and before an added one.
    pub changed: [String; 2],
    /// How many columns a tab is wide.
    pub tab: usize,
    /// The size of the letters, in logical pixels.
    pub text_size: f32,
    /// The font. It has one width for all letters.
    pub font: Rc<str>,
    /// The colours of the code and of the changes. Without them they follow the theme.
    pub colors: Option<CodeColors>,
}

impl Default for DiffOptions {
    fn default() -> DiffOptions {
        DiffOptions {
            side_by_side: false,
            line_numbers: true,
            context: 3,
            folded: "unchanged lines".into(),
            changed: ["Removed:".into(), "Added:".into()],
            tab: 4,
            text_size: 13.,
            font: CODE_FONT.into(),
            colors: None,
        }
    }
}

/// Lines of both texts that belong together: the same ones, or those that took the place of others.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    lines: [Range<usize>; 2],
    is_same: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Same,
    Changed,
    /// It stands for this many lines that are the same, of which `lines` are the first.
    Fold(usize),
}

/// What is in one row: a line of the first text, one of the second, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    block: usize,
    lines: [Option<usize>; 2],
    kind: Kind,
}

/// What the two texts come to.
struct Plan {
    texts: [Buffer; 2],
    blocks: Vec<Block>,
    rows: Vec<Row>,
    /// The blocks of which every line is shown.
    open: BTreeSet<usize>,
}

/// The selected rows, from `anchor` to `head`, in the text at `side`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    anchor: usize,
    head: usize,
    side: usize,
}

impl Selection {
    fn holds(&self, row: usize) -> bool {
        (self.anchor.min(self.head)..=self.anchor.max(self.head)).contains(&row)
    }
}

/// The row that a node shows.
type At = Rc<Cell<usize>>;

struct Grids {
    lines: VirtualGrid<(At, Option<Shown>)>,
    numbers: VirtualGrid<()>,
}

/// One text, or both in one column.
#[derive(Default)]
struct Side {
    gutter: Slot,
    numbers: Slot,
    view: Slot,
    body: Slot,
    grids: RefCell<Option<Grids>>,
}

/// What the app gave to a diff, and what the user did with it. It outlives the nodes, which are made anew for each page
/// that the diff comes to.
struct Source {
    theme: Given<Theme>,
    options: Given<DiffOptions>,
    lang: Given<String>,
    texts: Given<[String; 2]>,
    /// Made when it is first needed.
    plan: RefCell<Option<Plan>>,
    selection: Cell<Option<Selection>>,
    made: Made,
    /// The nodes that show it.
    shown_by: RefCell<Weak<State>>,
}

struct State {
    source: RefCell<Rc<Source>>,
    sides: [Side; 2],
    /// Where the pointer is that drags over the numbers of a side.
    drag: Cell<Option<(usize, f32)>>,
}

/// What changed between two texts. Make one with [`Theme::diff`], keep it in the state of the app, and put its
/// [`Diff::el`] on the page, with a height. A clone is the same one.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{DiffOptions, Theme};
///
/// let diff = Theme::light().diff("rust", "let a = 1;\nrun(a);\n", "let a = 2;\nrun(a);\nstop();\n");
/// let diff = diff.options(DiffOptions { side_by_side: true, ..Default::default() });
/// let page = div().size_full().flex_col().child(diff.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(600., 300.), 1., page);
/// ui.prepare();
/// assert_eq!(diff.changed_lines(), (1, 2));
/// assert!(diff.next_change(&mut ui));
/// ```
#[derive(Clone)]
pub struct Diff(Rc<Source>);

impl Theme {
    /// What changed from `before` to `after`, two texts in the language named `lang` as after a code fence, such as
    /// `rust`, or an empty name for plain text. Removed and added lines have a sign and a colour, and of two lines that
    /// are alike the words that differ stand out. Lines far from any change are folded, and a press unfolds them.
    ///
    /// A press selects a line, with Shift all up to there, and so does a drag over the numbers. The arrow keys, Page Up,
    /// Page Down, Home and End move the selection, Enter unfolds, Option with Up or Down goes to the change before or
    /// after, and Command-C copies. How lines end, and whether the last one does, makes no difference. See [`Diff`].
    pub fn diff(&self, lang: &str, before: impl Into<String>, after: impl Into<String>) -> Diff {
        Diff(Rc::new(Source {
            theme: Given::new(self.clone()),
            options: Given::new(DiffOptions::default()),
            lang: Given::new(lang.to_string()),
            texts: Given::new([before.into(), after.into()]),
            plan: RefCell::new(None),
            selection: Cell::new(None),
            made: Made::now(),
            shown_by: RefCell::default(),
        }))
    }
}

impl Diff {
    /// Changes how it looks. Call it before it is on the page.
    pub fn options(self, options: DiffOptions) -> Diff {
        self.0.options.take(&Given::new(DiffOptions { tab: options.tab.clamp(1, 16), ..options }));
        self
    }

    /// It for the page. It has one place there, and the app gives it a height.
    pub fn el(&self) -> El {
        self.0.made.note_drawn();
        let state = Rc::new(State::new(self.0.clone()));
        self.0.shown_by.replace(Rc::downgrade(&state));
        let shared = Local::of(&state);
        let theme = state.theme();
        let keys = shared.clone();
        let line = || div().flex_shrink_0().w(1.).bg(theme.border);
        let root = div()
            .local(&shared)
            .role(Role::Group)
            .focusable()
            .focus_ring(theme.focus, 2., -2.)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .flex_row()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.surface)
            .border(1.)
            .border_color(theme.edge())
            .rounded(theme.frame_radius())
            .disabled_opacity(DISABLED)
            .child(state.side(&shared, 0));
        if self.0.is_split() { root.child(line()).child(state.side(&shared, 1)) } else { root }
    }

    /// Compares two other texts. It changes nothing when they are the same as before.
    pub fn set(&self, ui: &mut Ui, before: impl Into<String>, after: impl Into<String>) {
        if self.0.texts.go_on(&Given::new([before.into(), after.into()])) {
            self.0.plan.replace(None);
            self.0.selection.set(None);
            self.page().fit_again(ui);
        }
    }

    /// The nodes that show it, or some that are on no page.
    fn page(&self) -> Rc<State> {
        // Another diff may have come in its place, or a later version of this one.
        let is_shown = |now: Rc<Source>| Rc::ptr_eq(&now, &self.0) || self.0.made.is_before(&now.made);
        let page = self.0.shown_by.borrow().upgrade().filter(|page| is_shown(page.source()));
        page.unwrap_or_else(|| Rc::new(State::new(self.0.clone())))
    }

    /// How many lines were removed, and how many were added. A line that changed counts as both.
    pub fn changed_lines(&self) -> (usize, usize) {
        self.0.with_plan(|plan| {
            let changed = plan.blocks.iter().filter(|block| !block.is_same);
            changed.fold((0, 0), |(a, b), block| (a + block.lines[0].len(), b + block.lines[1].len()))
        })
    }

    /// Selects the first line of the next change after the selection and scrolls there. Returns whether there is one.
    pub fn next_change(&self, ui: &mut Ui) -> bool {
        self.page().go_to_change(ui, true)
    }

    /// Selects the first line of the change before the selection and scrolls there. Returns whether there is one.
    pub fn previous_change(&self, ui: &mut Ui) -> bool {
        self.page().go_to_change(ui, false)
    }

    /// The selected lines, with a newline between them. Lines that are folded within the selection are a part of it.
    pub fn selected_text(&self) -> String {
        self.0.selected_text()
    }
}

/// The rows for `blocks`, of which those in `open` hide nothing.
fn rows(blocks: &[Block], options: &DiffOptions, open: &BTreeSet<usize>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let [a, b] = &block.lines;
        let mut add = |lines, kind| rows.push(Row { block: index, lines, kind });
        if !block.is_same {
            if options.side_by_side {
                for i in 0..a.len().max(b.len()) {
                    add([a, b].map(|lines| Some(lines.start + i).filter(|line| lines.contains(line))), Kind::Changed);
                }
            } else {
                a.clone().for_each(|line| add([Some(line), None], Kind::Changed));
                b.clone().for_each(|line| add([None, Some(line)], Kind::Changed));
            }
            continue;
        }
        // No change is above the first lines, or below the last ones.
        let head = if index == 0 { 0 } else { options.context };
        let tail = if index + 1 == blocks.len() { 0 } else { options.context };
        let shown = head.saturating_add(tail);
        // A row that says that one line is hidden takes the place of that line.
        let hidden = if open.contains(&index) { 0 } else { a.len().saturating_sub(shown) };
        let hidden = if hidden == 1 { 0 } else { hidden };
        let mut i = 0;
        while i < a.len() {
            let lines = [Some(a.start + i), Some(b.start + i)];
            if hidden > 0 && i == head {
                add(lines, Kind::Fold(hidden));
                i += hidden;
            } else {
                add(lines, Kind::Same);
                i += 1;
            }
        }
    }
    rows
}

impl Plan {
    fn new(texts: &[String; 2], habits: Habits, options: &DiffOptions) -> Plan {
        let texts = [0, 1].map(|side| Buffer::new(&texts[side], habits));
        let lines = [0, 1].map(|side| {
            let text: &Buffer = &texts[side];
            // The newline at the end starts no line.
            let count = text.len() - usize::from(text.line(text.len() - 1).is_empty());
            (0..count).map(|line| text.line(line)).collect::<Vec<&str>>()
        });
        let end = Common { before: lines[0].len(), after: lines[1].len(), len: 0 };
        let (mut blocks, mut at) = (Vec::new(), [0, 0]);
        for part in common(&lines[0], &lines[1]).into_iter().chain([end]) {
            let next = [part.before, part.after];
            if at != next {
                blocks.push(Block { lines: [at[0]..next[0], at[1]..next[1]], is_same: false });
            }
            at = next.map(|line| line + part.len);
            if part.len > 0 {
                blocks.push(Block { lines: [next[0]..at[0], next[1]..at[1]], is_same: true });
            }
        }
        let open = BTreeSet::new();
        Plan { rows: rows(&blocks, options, &open), texts, blocks, open }
    }

    /// The text and the line of it that `row` shows at `side`.
    fn face(&self, row: usize, side: usize, is_split: bool) -> Option<(usize, usize)> {
        let lines = self.rows.get(row)?.lines;
        if is_split {
            lines[side].map(|line| (side, line))
        } else {
            lines[1].map(|l| (1, l)).or(lines[0].map(|l| (0, l)))
        }
    }

    /// The line of the other text that took the place of this one.
    fn partner(&self, row: &Row, text: usize, line: usize) -> Option<usize> {
        let lines = &self.blocks[row.block].lines;
        let other = &lines[1 - text];
        Some(other.start + line - lines[text].start).filter(|line| other.contains(line))
    }
}

impl Source {
    fn is_split(&self) -> bool {
        self.options.get().side_by_side
    }

    fn with_plan<R>(&self, f: impl FnOnce(&mut Plan) -> R) -> R {
        let mut plan = self.plan.borrow_mut();
        f(plan.get_or_insert_with(|| {
            let options = self.options.get();
            let habits = Habits { syntax: Syntax::of(&self.lang.get()), tab: options.tab, tabs: false };
            Plan::new(&self.texts.get(), habits, &options)
        }))
    }

    /// Whether `next` compares the same as this one does.
    fn is_same(&self, next: &Source) -> bool {
        let context = |source: &Source| source.options.get().context;
        self.texts.get() == next.texts.get() && self.lang.get() == next.lang.get() && context(self) == context(next)
    }

    /// Whether the user has selected and unfolded nothing yet.
    fn is_untouched(&self) -> bool {
        self.selection.get().is_none() && self.plan.borrow().as_ref().is_none_or(|plan| plan.open.is_empty())
    }

    fn selected_text(&self) -> String {
        let Some(Selection { anchor, head, side }) = self.selection.get() else { return String::new() };
        let is_split = self.is_split();
        self.with_plan(|plan| {
            let mut lines = Vec::new();
            for row in anchor.min(head)..=anchor.max(head) {
                let Some((text, line)) = plan.face(row, side, is_split) else { continue };
                let count = if let Kind::Fold(count) = plan.rows[row].kind { count } else { 1 };
                lines.extend((line..line + count).map(|line| plan.texts[text].line(line)));
            }
            lines.join("\n")
        })
    }
}

impl State {
    fn new(source: Rc<Source>) -> State {
        State { source: RefCell::new(source), sides: Default::default(), drag: Cell::new(None) }
    }

    fn source(&self) -> Rc<Source> {
        self.source.borrow().clone()
    }

    fn theme(&self) -> Rc<Theme> {
        self.source().theme.get()
    }

    fn options(&self) -> Rc<DiffOptions> {
        self.source().options.get()
    }

    fn is_split(&self) -> bool {
        self.source().is_split()
    }

    fn selection(&self) -> Option<Selection> {
        self.source().selection.get()
    }

    fn with_plan<R>(&self, f: impl FnOnce(&mut Plan) -> R) -> R {
        self.source().with_plan(f)
    }

    /// The height of a line.
    fn line(&self) -> f32 {
        (self.options().text_size * LINE).round()
    }

    /// The signs and the numbers of a side, and its lines.
    fn side(&self, shared: &Local<Rc<State>>, index: usize) -> El {
        let (theme, side) = (self.theme(), &self.sides[index]);
        let (moved, drag, rows, scroll) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let gutter = div()
            .slot(&side.gutter)
            .access_hidden()
            .flex_shrink_0()
            .overflow_y_scroll()
            .on_scroll(move |ui, _| moved.get().scroll_together(ui, &moved.get().sides[index].gutter))
            // Not over the lines, where a finger scrolls.
            .on_drag(move |ui, _, e| drag.get().drag(ui, index, e))
            .child(div().slot(&side.numbers).relative().flex_shrink_0().keep_children());
        let view = div()
            .slot(&side.view)
            .overflow_scroll()
            .on_scroll_metrics(move |ui, _, _| rows.get().update(ui))
            .on_scroll(move |ui, _| scroll.get().scroll_together(ui, &scroll.get().sides[index].view))
            .child(div().slot(&side.body).role(Role::List).relative().flex_shrink_0().w_full().keep_children());
        let view = theme.thumbed(&side.view, view.flex_1().min_w_0().min_h_0()).flex_1().min_w_0().min_h_0();
        div().flex_1().min_w_0().min_h_0().flex_row().child(gutter).child(view)
    }

    /// Has all that shows the same rows follow `from`, which scrolled. Both texts go sideways together too.
    fn scroll_together(&self, ui: &mut Ui, from: &Slot) {
        let Some(from) = from.get() else { return };
        let (x, y) = (ui.scroll_x(from), ui.scroll_y(from));
        let is_view = self.sides.iter().any(|side| side.view.get() == Some(from));
        for side in &self.sides {
            for (slot, goes_sideways) in [(&side.gutter, false), (&side.view, is_view)] {
                let Some(to) = slot.get().filter(|&to| to != from) else { continue };
                if let Some(y) = y.filter(|&y| ui.scroll_y(to) != Some(y)) {
                    ui.scroll_to(to, y);
                }
                if let Some(x) = x.filter(|&x| goes_sideways && ui.scroll_x(to) != Some(x)) {
                    ui.scroll_to_x(to, x);
                }
            }
        }
    }

    /// Brings the rows in line with the scroll and the size of the views.
    fn update(self: &Rc<Self>, ui: &mut Ui) {
        for (index, side) in self.sides.iter().enumerate() {
            // While the rows change, a view tells of its new size once more.
            let Ok(mut grids) = side.grids.try_borrow_mut() else { continue };
            if grids.is_none() {
                *grids = self.furnish(ui, side);
            }
            if let Some(grids) = grids.as_mut() {
                self.draw(ui, index, grids);
            }
        }
    }

    fn furnish(&self, ui: &mut Ui, side: &Side) -> Option<Grids> {
        let (body, numbers) = (side.body.get()?, side.numbers.get()?);
        let shape = GridShape::rows(self.line()).padding(0., EDGE, EDGE);
        let mut grids = Grids { lines: VirtualGrid::new(body, shape), numbers: VirtualGrid::new(numbers, shape) };
        self.fit(ui, side, &mut grids);
        Some(grids)
    }

    /// How many digits the largest number of a line has.
    fn digits(&self) -> usize {
        self.with_plan(|plan| plan.texts.iter().map(Buffer::len).max()).unwrap_or(1).to_string().len().max(2)
    }

    /// Gives the lines and the numbers their widths, and tells the grids how many rows there are.
    fn fit(&self, ui: &mut Ui, side: &Side, grids: &mut Grids) {
        let options = self.options();
        let font = FontSpec { family: Some(options.font.clone()), ..FontSpec::default() };
        let letter = ui.text_width("0", &TextStyle { font, size: options.text_size, ..TextStyle::default() });
        // As many for both texts, so that they scroll as far.
        let (count, columns) =
            self.with_plan(|plan| (plan.rows.len(), plan.texts.iter().map(Buffer::columns).max().unwrap_or(0)));
        let length = |w: f32| LengthPercentageAuto::Length(w.ceil());
        let numbers = if !options.line_numbers { 0 } else { (self.digits() + 1) * if self.is_split() { 1 } else { 2 } };
        let wide = length((columns.min(SHOWN) + 1) as f32 * letter + PAD);
        if let Some(body) = side.body.get() {
            ui.set_style(body, |s| s.min_size.width = wide);
        }
        if let Some(gutter) = side.gutter.get() {
            ui.set_style(gutter, |s| s.min_size.width = length((numbers + 1) as f32 * letter + 2. * PAD));
        }
        grids.lines.set_count(count);
        grids.numbers.set_count(count);
    }

    fn draw(self: &Rc<Self>, ui: &mut Ui, side: usize, grids: &mut Grids) {
        let (theme, options) = (self.theme(), self.options());
        let colors = options.colors.unwrap_or_else(|| theme.code_colors());
        let line = self.line();
        let label = |el: El| el.text_size(options.text_size).font_family(&options.font).line_height(line);
        let mut make = |_: &mut Ui| {
            let at = At::default();
            let (state, pressed) = (self.clone(), at.clone());
            let row = label(rich_text([span("")])).pl(PAD).whitespace_nowrap().text_color(theme.text);
            let row = row.role(Role::ListItem).on_press(move |ui, _, e| state.press(ui, side, pressed.get(), e));
            (row, (at, None))
        };
        grids.lines.update(ui, &mut make, &mut |ui, cell| {
            let row = cell.index;
            let (at, before) = &mut cell.state;
            at.set(row);
            let (shown, ink, said) = self.shown(row, side, &theme);
            if before.as_ref() != Some(&shown) {
                ui.set_rich_text(cell.node, shown.spans(&theme, &colors, options.tab));
                ui.set_text_color(cell.node, ink);
                *before = Some(shown);
            }
            let is_chosen = self.selection().is_some_and(|selection| selection.holds(row));
            ui.set_bg(cell.node, self.back(row, side, &theme, &colors));
            let is_fold = self.with_plan(|plan| matches!(plan.rows.get(row), Some(Row { kind: Kind::Fold(_), .. })));
            ui.set_hover(cell.node, |look| look.bg = is_fold.then_some(theme.pressed));
            ui.set_access(cell.node, |a| (a.label, a.hidden, a.selected) = (said.clone(), said.is_none(), is_chosen));
        });
        let mut make = |_: &mut Ui| (label(text("")).px(PAD).text_right().whitespace_nowrap(), ());
        grids.numbers.update(ui, &mut make, &mut |ui, cell| {
            let (numbers, ink) = self.numbers(cell.index, side, &theme, &colors);
            ui.set_text(cell.node, &numbers);
            ui.set_text_color(cell.node, ink);
            ui.set_bg(cell.node, self.back(cell.index, side, &theme, &colors));
        });
    }

    /// The text of a row, its colour, and what a screen reader says, which is nothing when no line is there.
    fn shown(&self, row: usize, side: usize, theme: &Theme) -> (Shown, Color, Option<String>) {
        let (options, is_split) = (self.options(), self.is_split());
        self.with_plan(|plan| {
            let mut shown = Shown::default();
            let Some(at) = plan.rows.get(row).copied() else { return (shown, theme.text, None) };
            if let Kind::Fold(count) = at.kind {
                // Said once for the two texts.
                let said = (side == 0).then(|| format!("… {count} {}", options.folded));
                shown.line = said.clone().unwrap_or_default();
                return (shown, theme.muted, said);
            }
            let Some((text, line)) = plan.face(row, side, is_split) else { return (shown, theme.text, None) };
            shown.line = plan.texts[text].line(line).to_string();
            plan.texts[text].parts(line, &mut shown.parts);
            if at.kind == Kind::Same {
                let said = shown.line.clone();
                return (shown, theme.text, Some(said));
            }
            if let Some(other) = plan.partner(&at, text, line) {
                let [before, after] = if text == 0 { [line, other] } else { [other, line] };
                let mark = [Mark::Removed, Mark::Added][text];
                if let Some(words) = changed_words(plan.texts[0].line(before), plan.texts[1].line(after)) {
                    shown.marks.extend(words[text].iter().map(|range| (range.clone(), mark)));
                }
            }
            let said = format!("{} {}", options.changed[text], shown.line);
            (shown, theme.text, Some(said))
        })
    }

    /// The numbers and the sign of a row, and their colour.
    fn numbers(&self, row: usize, side: usize, theme: &Theme, colors: &CodeColors) -> (String, Color) {
        let is_split = self.is_split();
        let wide = if self.options().line_numbers { self.digits() } else { 0 };
        self.with_plan(|plan| {
            let Some(&at) = plan.rows.get(row) else { return (String::new(), theme.muted) };
            if let Kind::Fold(_) = at.kind {
                return (String::new(), theme.muted);
            }
            let mut out = String::new();
            for line in if is_split { &at.lines[side..=side] } else { &at.lines[..] } {
                if wide > 0 {
                    let number = line.map(|line| (line + 1).to_string()).unwrap_or_default();
                    out.push_str(&format!("{number:>wide$} "));
                }
            }
            let text = plan.face(row, side, is_split).map(|(text, _)| text);
            let (sign, ink) = match text.filter(|_| at.kind == Kind::Changed) {
                None => (' ', theme.muted),
                Some(0) => ('-', colors.removed),
                Some(_) => ('+', colors.added),
            };
            out.push(sign);
            (out, ink)
        })
    }

    /// The colour behind a row.
    fn back(&self, row: usize, side: usize, theme: &Theme, colors: &CodeColors) -> Color {
        let is_split = self.is_split();
        let color = self.with_plan(|plan| match plan.rows.get(row).map(|row| row.kind) {
            None | Some(Kind::Same) => Color::TRANSPARENT,
            Some(Kind::Fold(_)) => theme.hover,
            Some(Kind::Changed) => match plan.face(row, side, is_split) {
                None => theme.hover.opacity(0.5),
                Some((0, _)) => colors.removed.opacity(TINT),
                Some(_) => colors.added.opacity(TINT),
            },
        });
        // Of two texts side by side, one is selected.
        let is_chosen = |s: &Selection| s.holds(row) && (!is_split || s.side == side);
        if self.selection().as_ref().is_some_and(is_chosen) { color.lerp(theme.focus, CHOSEN) } else { color }
    }

    /// Fills the rows in view again. Their number may be another one.
    fn refill(self: &Rc<Self>, ui: &mut Ui) {
        let count = self.with_plan(|plan| plan.rows.len());
        for side in &self.sides {
            if let Ok(mut grids) = side.grids.try_borrow_mut()
                && let Some(grids) = grids.as_mut()
            {
                grids.lines.set_count(count);
                grids.numbers.set_count(count);
            }
        }
        self.update(ui);
    }

    /// Shows other texts, or other parts of them.
    fn fit_again(self: &Rc<Self>, ui: &mut Ui) {
        for side in &self.sides {
            if let Ok(mut grids) = side.grids.try_borrow_mut()
                && let Some(grids) = grids.as_mut()
            {
                self.fit(ui, side, grids);
            }
        }
        self.update(ui);
    }

    /// Makes the rows anew, in another look.
    fn renew(self: &Rc<Self>, ui: &mut Ui) {
        for side in &self.sides {
            side.grids.replace(None);
            [side.body.get(), side.numbers.get()].into_iter().flatten().for_each(|body| ui.clear_children(body));
        }
        self.update(ui);
    }

    /// Selects up to `row`, or `row` alone, and scrolls there.
    fn select(self: &Rc<Self>, ui: &mut Ui, side: usize, row: usize, extend: bool) {
        let before = self.selection().filter(|before| extend && before.side == side);
        let anchor = before.map_or(row, |before| before.anchor);
        let now = Some(Selection { anchor, head: row, side });
        if self.source().selection.replace(now) != now {
            self.refill(ui);
        }
        self.reveal(ui, row);
    }

    fn reveal(&self, ui: &mut Ui, row: usize) {
        if let Ok(mut grids) = self.sides[0].grids.try_borrow_mut()
            && let Some(grids) = grids.as_mut()
        {
            grids.lines.reveal(ui, row);
        }
    }

    /// Shows the lines that `row` stands for. Returns whether it stands for some.
    fn unfold(self: &Rc<Self>, ui: &mut Ui, row: usize) -> bool {
        let options = self.options();
        let is_fold = self.with_plan(|plan| {
            let Some(&Row { block, kind: Kind::Fold(_), .. }) = plan.rows.get(row) else { return false };
            plan.open.insert(block);
            plan.rows = rows(&plan.blocks, &options, &plan.open);
            true
        });
        if is_fold {
            // The rows below have other numbers now.
            let now = self.selection().map(|before| Selection { anchor: row, head: row, ..before });
            self.source().selection.set(now);
            self.refill(ui);
        }
        is_fold
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, side: usize, row: usize, e: PressEvent) -> bool {
        if e.button == PointerButton::Primary && !self.unfold(ui, row) {
            self.select(ui, side, row, e.modifiers.shift);
        }
        // The press gives the keyboard too.
        false
    }

    /// Selects the rows that the pointer passes over the numbers.
    fn drag(self: &Rc<Self>, ui: &mut Ui, side: usize, e: DragEvent) {
        let (is_new, view) = (e.phase == DragPhase::Start, self.sides[side].view.get());
        if e.phase == DragPhase::End {
            self.drag.set(None);
            return view.into_iter().for_each(|view| ui.stop_timer(view));
        }
        self.drag.set(Some((side, e.pos.y)));
        self.drag_on(ui, is_new);
    }

    /// Selects up to the pointer. While it is past an edge of the view, the rows scroll there.
    fn drag_on(self: &Rc<Self>, ui: &mut Ui, is_new: bool) {
        let Some((side, y)) = self.drag.get() else { return };
        let (Some(view), Some(body)) = (self.sides[side].view.get(), self.sides[side].body.get()) else { return };
        let (Some(view_box), Some(body_box)) = (ui.bounds(view), ui.bounds(body)) else { return };
        let Some(last) = self.with_plan(|plan| plan.rows.len()).checked_sub(1) else { return };
        let row = ((y - body_box.y - EDGE) / self.line()).max(0.) as usize;
        self.select(ui, side, row.min(last), !is_new);
        if y < view_box.y || y > view_box.bottom() {
            let state = self.clone();
            ui.after(view, SCROLLS, move |ui, _| state.drag_on(ui, false));
        } else {
            ui.stop_timer(view);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let Some(last) = self.with_plan(|plan| plan.rows.len()).checked_sub(1) else { return false };
        let selection = self.selection();
        let (at, side) = (selection.map(|selection| selection.head), selection.map_or(0, |selection| selection.side));
        let name = key.name.to_lowercase();
        if key.command && !key.control && !key.option && !key.shift {
            match name.as_str() {
                "c" if selection.is_some() => ui.copy_text(&self.source().selected_text()),
                "a" => {
                    self.source().selection.set(Some(Selection { anchor: 0, head: last, side }));
                    self.refill(ui);
                }
                _ => return false,
            }
            return true;
        }
        if key.command || key.control {
            return false;
        }
        if key.option {
            return !key.shift && matches!(&*name, "up" | "down") && self.go_to_change(ui, name == "down");
        }
        let page = self.sides[0].grids.borrow().as_ref().map_or(1, |grids| grids.lines.rows_in_view());
        let to = match name.as_str() {
            "down" => at.map_or(0, |at| (at + 1).min(last)),
            "up" => at.map_or(last, |at| at.saturating_sub(1)),
            "pagedown" => at.map_or(0, |at| (at + page).min(last)),
            "pageup" => at.map_or(last, |at| at.saturating_sub(page)),
            "home" => 0,
            "end" => last,
            // The other text, when they are side by side.
            "left" | "right" if self.is_split() && at.is_some() => {
                let side = usize::from(name == "right");
                self.source().selection.set(selection.map(|selection| Selection { side, ..selection }));
                self.refill(ui);
                return true;
            }
            "enter" | "space" => return at.is_some_and(|at| self.unfold(ui, at)),
            "escape" if at.is_some() => {
                self.source().selection.set(None);
                self.refill(ui);
                return true;
            }
            _ => return false,
        };
        self.select(ui, side, to, key.shift);
        true
    }

    fn go_to_change(self: &Rc<Self>, ui: &mut Ui, forward: bool) -> bool {
        let at = self.selection().map(|selection| selection.head);
        let found = self.with_plan(|plan| {
            let starts = |row: usize| {
                let Row { block, kind, .. } = plan.rows[row];
                kind == Kind::Changed && (row == 0 || plan.rows[row - 1].block != block)
            };
            if forward {
                (at.map_or(0, |at| at + 1)..plan.rows.len()).find(|&row| starts(row))
            } else {
                (0..at.unwrap_or(plan.rows.len())).rev().find(|&row| starts(row))
            }
        });
        let Some(row) = found else { return false };
        // As much of it as there is room for, and its start at least.
        let end = self.with_plan(|plan| {
            let block = plan.rows[row].block;
            (row..plan.rows.len()).take_while(|&row| plan.rows[row].block == block).last()
        });
        self.reveal(ui, end.unwrap_or(row));
        let side = self.selection().map_or(usize::from(self.is_split()), |selection| selection.side);
        self.select(ui, side, row, false);
        true
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.is_split() == next.is_split()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let source = next.source();
        source.shown_by.replace(Rc::downgrade(self));
        let before = self.source.replace(source.clone());
        if Rc::ptr_eq(&before, &source) {
            return;
        }
        // A view that makes the same diff anew knows nothing of what the user selected and unfolded.
        let goes_on = before.is_same(&source) && source.is_untouched();
        if goes_on {
            source.plan.swap(&before.plan);
            source.selection.set(before.selection.take());
        }
        if before.theme.get() != source.theme.get() || before.options.get() != source.options.get() {
            self.renew(ui);
        } else if !goes_on {
            self.fit_again(ui);
        }
    }
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
