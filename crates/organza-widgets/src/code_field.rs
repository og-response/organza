//! A field for a one-time code, with a cell for each character of it.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use organza::{Cursor, El, Key, Lasting, Local, NodeId, PointerButton, Slot, Ui, div, text, text_input};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The size of a cell, and the space between two of them.
const CELL: (f32, f32) = (40., 48.);
const GAP: f32 = 8.;
/// The width of what stands between two groups of cells.
const BETWEEN: f32 = 12.;
/// How much larger than a label a character is.
const LARGER: f32 = 5.;
/// The caret in an empty cell.
const CARET: (f32, f32) = (1.5, 22.);

/// What a cell takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Digit,
    /// A Latin letter or a digit, made a capital.
    Capital,
    /// A Latin letter or a digit.
    Any,
}

impl Kind {
    fn of(c: char) -> Option<Kind> {
        match c {
            '0' => Some(Kind::Digit),
            'A' => Some(Kind::Capital),
            'a' => Some(Kind::Any),
            _ => None,
        }
    }

    /// What the cell shows for a typed `c`. None when it does not take it.
    fn take(self, c: char) -> Option<char> {
        // An East Asian keyboard may type the wide forms.
        let c = match u32::from(c) {
            wide @ 0xFF01..=0xFF5E => char::from_u32(wide - 0xFEE0)?,
            _ => c,
        };
        match self {
            Kind::Digit => c.is_ascii_digit().then_some(c),
            Kind::Capital => c.is_ascii_alphanumeric().then_some(c.to_ascii_uppercase()),
            Kind::Any => c.is_ascii_alphanumeric().then_some(c),
        }
    }
}

/// The part of `words` that the cells of `kinds` take from the first one on, without what is between groups.
fn fit(kinds: &[Kind], words: &str) -> String {
    let mut code = String::new();
    for c in words.chars() {
        let Some(kind) = kinds.get(code.len()) else { break };
        code.extend(kind.take(c));
    }
    code
}

/// The cells of the code that the app gives. One that lost a character in the middle may not fit from the first cell on:
/// when each of its characters has a cell in their order, those between them are empty, and none is lost.
fn placed(kinds: &[Kind], words: &str) -> String {
    let mut cells = String::new();
    let mut free = kinds.iter();
    for c in words.chars() {
        loop {
            let Some(kind) = free.next() else { return fit(kinds, words) };
            cells.push(kind.take(c).unwrap_or(' '));
            if !cells.ends_with(' ') {
                break;
            }
        }
    }
    cells
}

/// `words` typed over `code` from the cell `at` on: the code now and the cell after the last one that was filled.
/// A whole code takes the place of the old one wherever it is pasted.
fn over(kinds: &[Kind], code: &str, at: usize, words: &str) -> (String, usize) {
    let whole = fit(kinds, words);
    if whole.len() == kinds.len() {
        return (whole, kinds.len());
    }
    let (mut cells, mut at) = (code.chars().collect::<Vec<_>>(), at.min(code.len()));
    for c in words.chars() {
        let Some(kind) = kinds.get(at) else { break };
        let Some(c) = kind.take(c) else { continue };
        if at < cells.len() {
            cells[at] = c;
        } else {
            cells.push(c);
        }
        at += 1;
    }
    (cells.into_iter().collect(), at)
}

/// `code` without what is in the cells of `range`. An empty cell before a filled one is a space, which no cell takes.
fn emptied(code: &str, range: Range<usize>) -> String {
    let cells: String = code.char_indices().map(|(at, c)| if range.contains(&at) { ' ' } else { c }).collect();
    cells.trim_end().to_string()
}

/// What the pattern and the theme make of the field.
struct Cells {
    kinds: Vec<Kind>,
    /// The left edges of the cells.
    lefts: Vec<f32>,
    /// The characters in the cells.
    letters: Vec<Slot>,
}

impl Cells {
    /// The cell that is marked while `at` is the next one: the last one when the code is whole.
    fn marked(&self, at: usize) -> usize {
        at.min(self.kinds.len().saturating_sub(1))
    }

    fn left(&self, index: usize) -> f32 {
        self.lefts.get(index).copied().unwrap_or(0.)
    }
}

struct Code {
    cells: Given<Cells>,
    /// What is in the cells, with a space for an empty one before a filled one. The value has no such spaces.
    code: RefCell<String>,
    value: Value<String>,
    /// The cell that the next character goes to. The caret of the input is before that character, so what is typed
    /// is an insertion there, also when it is the same character again.
    at: Cell<usize>,
    /// Whether it was told of the focus, which may come and go between two frames without a word.
    focused: Cell<bool>,
    /// Whether the user has done nothing since the focus came. What is typed over a whole code is a new one then.
    fresh: Cell<bool>,
    input: Slot,
    /// The border around the cell that is typed into, and the caret in it.
    mark: Slot,
    caret: Slot,
    on_change: Callback<String>,
}

impl Code {
    /// Moves to the cell `at`, or to the one after the last that is filled, or to the last one of a whole code.
    fn go(&self, ui: &mut Ui, at: usize) {
        self.fresh.set(false);
        self.at.set(self.cells.get().marked(at.min(self.code.borrow().len())));
        self.place(ui);
        self.draw_mark(ui);
    }

    /// Puts the caret of the input before the character of the cell.
    fn place(&self, ui: &mut Ui) {
        if let Some(input) = self.input.get() {
            ui.set_input_selection(input, self.at.get()..self.at.get());
        }
    }

    /// The focus has left: the next one starts at the first empty cell.
    fn leave(&self, ui: &mut Ui) {
        let empty = self.code.borrow().find(' ');
        self.go(ui, empty.unwrap_or(usize::MAX));
        self.fresh.set(true);
    }

    /// Takes `code` for the user and goes to the cell `at`.
    fn set(&self, ui: &mut Ui, code: String, at: usize) {
        self.fresh.set(false);
        self.at.set(at.min(code.len()));
        let value = code.replace(' ', "");
        let other = self.value.put(value.clone());
        self.code.replace(code);
        self.draw(ui);
        if other {
            self.value.tell(ui, &self.on_change, value);
        }
    }

    /// The text of the input is another one: the user typed, pasted, or deleted something.
    fn typed(&self, ui: &mut Ui, input: NodeId) {
        // Text that is still composed is taken when it is done.
        if ui.input_marked(input).is_some() {
            return;
        }
        let code = self.code.borrow().clone();
        let at = self.at.get().min(code.len());
        let Some(text) = ui.input_text(input) else { return };
        let caret = ui.input_selection(input).map_or(text.len(), |s| s.end);
        let kinds = &self.cells.get().kinds;
        let inserted = text.strip_prefix(&code[..at]).and_then(|rest| rest.strip_suffix(&code[at..]));
        let whole = code.len() == kinds.len() && !code.contains(' ');
        let (code, at) = match (inserted, code.strip_suffix(&text[caret..])) {
            (Some(words), _) if whole && self.fresh.get() && !fit(kinds, words).is_empty() => over(kinds, "", 0, words),
            (Some(words), _) => over(kinds, &code, at, words),
            // Something was deleted or selected first, and the words before the caret are in its place.
            (None, Some(before)) => {
                let same = before.bytes().zip(text.bytes()).take_while(|(a, b)| a == b).count().min(caret);
                over(kinds, &emptied(&code, same..before.len()), same, &text[same..caret])
            }
            (None, None) => (fit(kinds, text), fit(kinds, &text[..caret]).len()),
        };
        self.set(ui, code, at);
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if (Key { shift: false, ..key.clone() }).modifiers() != Default::default() {
            return false;
        }
        let code = self.code.borrow().clone();
        let at = self.cells.get().marked(self.at.get());
        match key.name.as_str() {
            "left" => self.go(ui, at.saturating_sub(1)),
            "right" => self.go(ui, at + 1),
            "home" => self.go(ui, 0),
            "end" => self.go(ui, usize::MAX),
            "backspace" | "delete" if at < code.len() => {
                // From an empty cell Backspace goes on to the one before.
                let back = key.name == "backspace" && code[at..].starts_with(' ');
                let at = if back { at.saturating_sub(1) } else { at };
                self.set(ui, emptied(&code, at..at + 1), at);
            }
            _ => return false,
        }
        true
    }

    /// Shows the code in the cells and in the input.
    fn draw(&self, ui: &mut Ui) {
        let code = self.code.borrow().clone();
        if let Some(input) = self.input.get()
            && ui.input_text(input) != Some(&code)
        {
            ui.set_input_text(input, &code);
        }
        self.place(ui);
        for (index, letter) in self.cells.get().letters.iter().enumerate() {
            if let Some(letter) = letter.get() {
                ui.set_text(letter, code.get(index..index + 1).unwrap_or("").trim());
            }
        }
        self.draw_mark(ui);
    }

    fn draw_mark(&self, ui: &mut Ui) {
        let (cells, code) = (self.cells.get(), self.code.borrow());
        let at = cells.marked(if self.focused.get() { self.at.get() } else { code.len() });
        let (left, empty) = (cells.left(at), code.get(at..at + 1).is_none_or(|c| c == " "));
        if let Some(mark) = self.mark.get() {
            ui.set_paint(mark, |p| {
                p.opacity = if self.focused.get() { 1. } else { 0. };
                p.transform.translate.x = left;
            });
        }
        if let Some(caret) = self.caret.get() {
            ui.set_opacity(caret, if empty { 1. } else { 0. });
        }
    }
}

impl Lasting for Code {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let (before, cells) = (self.cells.get(), next.cells.get());
        self.cells.take(&next.cells);
        if before.kinds != cells.kinds || before.lefts != cells.lefts {
            self.show(ui, self.value.get());
        }
        self.value.go_on(ui, self, &next.value, false);
        // The view has drawn the value alone, which says nothing of an empty cell before a filled one and of the
        // cell that is typed into.
        let drawn = |input| ui.input_marked(input).is_some() || ui.input_text(input) == Some(&*self.code.borrow());
        if self.input.get().is_none_or(drawn) { self.draw_mark(ui) } else { self.draw(ui) }
    }
}

impl Show<String> for Code {
    fn show(&self, ui: &mut Ui, code: String) {
        let code = placed(&self.cells.get().kinds, &code);
        self.value.put(code.replace(' ', ""));
        self.at.set(code.find(' ').unwrap_or(code.len()));
        self.fresh.set(true);
        self.code.replace(code);
        self.draw(ui);
    }
}

impl Theme {
    /// A field for a one-time code, with a cell for each character of it.
    /// `pattern` has one character for each cell: `0` takes a digit, `a` a
    /// Latin letter or a digit, and `A` makes the letter a capital. Any other one
    /// is drawn between the cells: `"000000"` is six digits, `"000-000"` has a
    /// line in the middle, and `"AAAAA"` is five letters and digits.
    ///
    /// Each character goes on to the next cell, and what a cell does not take
    /// is passed over. A code pasted into any cell fills all of them. A press,
    /// Left, Right, Home and End go to a cell, where the next character takes
    /// the place of the old one, and Backspace and Delete empty it. What is
    /// typed over a whole code when the focus has just come starts a new one.
    /// `on_change` gets the code at each change, without empty cells and what
    /// is between them: it is whole when it has as many characters as there are cells.
    /// Give it a [`Value`] to read and set the code from outside, such as to
    /// empty it after a wrong one.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Theme, Value};
    ///
    /// let code = Value::from("");
    /// let field = Theme::light().code_field("000-000", &code, |_, code| {
    ///     if code.len() == 6 {
    ///         println!("ask the server about {code}");
    ///     }
    /// });
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 100.), 1., div().child(field));
    /// code.set(&mut ui, "123456".to_string());
    /// ```
    pub fn code_field(
        &self,
        pattern: &str,
        code: impl Into<Value<String>>,
        on_change: impl FnMut(&mut Ui, String) + 'static,
    ) -> El {
        let kinds: Vec<Kind> = pattern.chars().filter_map(Kind::of).collect();
        let value = code.into();
        let first = placed(&kinds, &value.get());
        value.put(first.replace(' ', ""));
        let letters: Vec<Slot> = kinds.iter().map(|_| Slot::default()).collect();
        let (mut row, mut lefts, mut left) = (Vec::new(), Vec::new(), 0.);
        for c in pattern.chars() {
            let (index, wide) = (lefts.len(), if Kind::of(c).is_some() { CELL.0 } else { BETWEEN });
            let boxed = div().flex_shrink_0().w(wide).h(CELL.1).flex_row().items_center().justify_center();
            row.push(if Kind::of(c).is_some() {
                lefts.push(left);
                let letter = text(first.get(index..index + 1).unwrap_or("").trim())
                    .slot(&letters[index])
                    .text_size(self.text_size + LARGER)
                    .tabular_numbers()
                    .text_color(self.text);
                boxed
                    .rounded(self.radius)
                    .bg(self.resting()[0])
                    .border(1.)
                    .border_color(self.edge())
                    .invalid_border_color(self.danger)
                    .child(letter)
            } else {
                boxed.child(text(c.to_string()).text_size(self.text_size + LARGER).text_color(self.muted))
            });
            left += wide + GAP;
        }
        let cells = Cells { kinds, lefts, letters };
        let marked = cells.marked(first.len());
        let (left, empty) = (cells.left(marked), marked >= first.len());
        let code = Rc::new(Code {
            cells: Given::new(cells),
            at: Cell::new(first.find(' ').unwrap_or(first.len())),
            code: RefCell::new(first.clone()),
            focused: Cell::new(false),
            fresh: Cell::new(true),
            value,
            input: Slot::default(),
            mark: Slot::default(),
            caret: Slot::default(),
            on_change: Callback::new(on_change),
        });
        code.value.shown_by(&code);
        let shared = Local::of(&code);
        let (typed, keys, seen, pressed) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        // It holds the text for the keyboard, the clipboard and a screen reader, and the cells show it.
        let input = text_input(&first)
            .slot(&code.input)
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .opacity(0.)
            .ignore_pointer()
            .on_change(move |ui, input| typed.get().typed(ui, input))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, on| {
                let code = seen.get();
                code.focused.set(on);
                if on {
                    // The caret of a new input is at the end, and not at an empty cell in the middle.
                    code.place(ui);
                    code.draw_mark(ui);
                } else {
                    code.leave(ui);
                }
            });
        let caret = div().slot(&code.caret).w(CARET.0).h(CARET.1).bg(self.text).opacity(if empty { 1. } else { 0. });
        let mark = div()
            .slot(&code.mark)
            .absolute()
            .left(0.)
            .top(0.)
            .w(CELL.0)
            .h(CELL.1)
            .flex_row()
            .items_center()
            .justify_center()
            .rounded(self.radius)
            .border(2.)
            .border_color(self.focus)
            .opacity(0.)
            .translate(left, 0.)
            .child(caret);
        let row = div().flex_row().gap(GAP).access_hidden().children(row);
        div()
            .local(&shared)
            .relative()
            .flex_row()
            .flex_shrink_0()
            .cursor(Cursor::Text)
            .disabled_opacity(DISABLED)
            .child(input)
            .child(row)
            .child(mark)
            .on_press(move |ui, _, press| {
                let code = pressed.get();
                if press.button == PointerButton::Primary
                    && let Some(input) = code.input.get()
                {
                    ui.focus(input);
                    let after = code.cells.get().lefts.iter().rposition(|&left| left - GAP / 2. <= press.local.x);
                    code.go(ui, after.unwrap_or(0));
                }
                true
            })
    }
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, NodeId, Ui, View, div, point};

    use super::{Kind, fit, over, placed};
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn page(pattern: &str, code: impl Into<Value<String>>, log: &Log<String>) -> Ui {
        let theme = Theme::light();
        let field = theme.code_field(pattern, code, logging(log));
        ui_with(div().flex_col().items_start().child(field).child(theme.button("Next")))
    }

    fn insert(ui: &mut Ui, words: &str) {
        ui.edit(EditCommand::Insert(words.into()));
        ui.prepare();
    }

    fn part(ui: &Ui, index: usize) -> NodeId {
        child(ui, child(ui, widget(ui), 0), index)
    }

    /// The characters in the cells and what is between them, with a `_` for an empty cell.
    fn cells(ui: &Ui) -> String {
        let cells = ui.children(part(ui, 1)).into_iter();
        cells.map(|cell| ui.text(child(ui, cell, 0)).filter(|t| !t.is_empty()).unwrap_or("_").to_string()).collect()
    }

    /// The left edge of the marked cell, and whether the caret is in it. None when no cell is marked.
    fn mark(ui: &Ui) -> Option<(f32, bool)> {
        let mark = part(ui, 2);
        let paint = ui.paint(mark).filter(|p| p.opacity > 0.)?;
        Some((paint.transform.translate.x, ui.paint(child(ui, mark, 0)).is_some_and(|p| p.opacity > 0.)))
    }

    #[test]
    fn a_cell_takes_the_characters_of_its_kind() {
        let took = |kind: Kind| "7aZ-é７".chars().filter_map(|c| kind.take(c)).collect::<String>();
        assert_eq!([Kind::Digit, Kind::Any, Kind::Capital].map(took), ["77", "7aZ7", "7AZ7"]);
        let kinds = [Kind::Capital, Kind::Digit, Kind::Digit];
        assert_eq!(fit(&kinds, "x-12 34"), "X12");
        assert_eq!(over(&kinds, "X12", 1, "9"), ("X92".into(), 2));
        assert_eq!(over(&kinds, "X12", 1, "?"), ("X12".into(), 1));
        assert_eq!(over(&kinds, "X12", 2, "b45"), ("B45".into(), 3));
        assert_eq!(over(&kinds, "X12", 3, "9"), ("X12".into(), 3), "there is no cell left");
    }

    #[test]
    fn each_digit_goes_on_to_the_next_cell_and_a_letter_is_passed_over() {
        let log = Log::default();
        let mut ui = page("000-000", "", &log);
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("___-___", None));
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!(mark(&ui), Some((0., true)));
        for words in ["1", "x", "1", "1", "4"] {
            insert(&mut ui, words);
        }
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("111-4__", Some((4. * 48. + 20., true))));
        assert_eq!(*log.borrow(), ["1", "11", "111", "1114"]);
        insert(&mut ui, "56");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("111-456", Some((5. * 48. + 20., false))), "the last one stays");
        insert(&mut ui, "9");
        assert_eq!(log.borrow().last().unwrap(), "111456");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((mark(&ui), ui.wants_frame()), (None, false));
    }

    #[test]
    fn a_code_pasted_into_any_cell_fills_all_of_them() {
        let log = Log::default();
        let mut ui = page("AAAAA", "", &log);
        tab(&mut ui);
        insert(&mut ui, "k7");
        ui.copy_text(" r2d2x ");
        ui.edit(EditCommand::Paste);
        assert_eq!(cells(&ui), "R2D2X");
        assert_eq!(*log.borrow(), ["K7", "R2D2X"]);
    }

    #[test]
    fn a_press_and_the_arrow_keys_go_to_a_cell_and_the_next_digit_takes_its_place() {
        let log = Log::default();
        let mut ui = page("0000", "1234", &log);
        let second = child(&ui, part(&ui, 1), 1);
        click_on(&mut ui, second);
        assert_eq!(mark(&ui), Some((48., false)));
        insert(&mut ui, "2");
        assert!(log.borrow().is_empty(), "the same digit is no change");
        assert_eq!(mark(&ui), Some((96., false)), "and goes on");
        key(&mut ui, "home");
        insert(&mut ui, "9");
        key(&mut ui, "end");
        key(&mut ui, "left");
        insert(&mut ui, "8");
        assert_eq!((cells(&ui).as_str(), log.borrow().last().unwrap().as_str()), ("9284", "9284"));
    }

    #[test]
    fn a_cell_that_is_emptied_leaves_the_other_ones_and_is_filled_again() {
        let log = Log::default();
        let mut ui = page("000AAA", "123ABC", &log);
        tab(&mut ui);
        settle(&mut ui);
        key(&mut ui, "backspace");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("123AB_", Some((5. * 48., true))));
        insert(&mut ui, "d");
        assert_eq!(cells(&ui), "123ABD", "the cell before it stays");
        key(&mut ui, "home");
        key(&mut ui, "delete");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("_23ABD", Some((0., true))));
        key(&mut ui, "right");
        key(&mut ui, "right");
        key(&mut ui, "backspace");
        key(&mut ui, "backspace");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("___ABD", Some((48., true))));
        // A platform that sends no key deletes what is before the caret.
        key(&mut ui, "end");
        ui.edit(EditCommand::Delete(organza::Motion::Left));
        assert_eq!(cells(&ui), "___A_D");
        assert_eq!(log.borrow().last().unwrap(), "AD", "the app gets what there is");
        key(&mut ui, "home");
        insert(&mut ui, "456");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("456A_D", Some((3. * 48., false))));
        tab(&mut ui);
        settle(&mut ui);
        ui.focus_previous();
        settle(&mut ui);
        assert_eq!(mark(&ui), Some((4. * 48., true)), "the focus comes to the empty cell");
        insert(&mut ui, "x");
        assert_eq!((cells(&ui).as_str(), log.borrow().last().unwrap().as_str()), ("456AXD", "456AXD"));
    }

    #[test]
    fn a_digit_starts_a_new_code_over_a_whole_one_when_the_focus_has_just_come() {
        let log = Log::default();
        let mut ui = page("0000", "1234", &log);
        tab(&mut ui);
        insert(&mut ui, "x");
        assert_eq!((cells(&ui).as_str(), log.borrow().len()), ("1234", 0), "a letter starts none");
        tab(&mut ui);
        settle(&mut ui);
        for _ in 0..2 {
            tab(&mut ui);
            settle(&mut ui);
            "5678".chars().for_each(|digit| insert(&mut ui, &digit.to_string()));
            assert_eq!(cells(&ui), "5678");
            insert(&mut ui, "9");
            assert_eq!(cells(&ui), "5678", "one too many is dropped");
            tab(&mut ui);
            settle(&mut ui);
        }
        assert_eq!(log.borrow()[..4], ["5", "56", "567", "5678"]);
        tab(&mut ui);
        settle(&mut ui);
        key(&mut ui, "home");
        key(&mut ui, "end");
        insert(&mut ui, "1");
        assert_eq!(cells(&ui), "5671", "End goes to the last cell, where a digit takes the place of the old one");
    }

    #[test]
    fn a_view_draws_the_mark_and_the_empty_cells_as_they_are() {
        let view = View::new("1234".to_string(), |code: &String, view: &View<String>| {
            let set = view.on_value(|code: &mut String, now: String| *code = now);
            div().flex_col().items_start().child(Theme::light().code_field("0000", code, set))
        });
        let mut ui = ui_with(view.el());
        tab(&mut ui);
        settle(&mut ui);
        key(&mut ui, "home");
        key(&mut ui, "delete");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("_234", Some((0., true))));
        key(&mut ui, "right");
        key(&mut ui, "delete");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("__34", Some((48., true))));
        assert_eq!(view.read(String::clone), "34");
        insert(&mut ui, "9");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("_934", Some((96., false))));
        view.update(&mut ui, |code| *code = "56".into());
        ui.prepare();
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("56__", Some((96., true))));
    }

    #[test]
    fn a_code_from_the_app_without_a_character_in_the_middle_keeps_the_others() {
        let kinds: Vec<Kind> = "000AAA".chars().filter_map(Kind::of).collect();
        let codes = ["123abc", "23ABC", "A", "12-3A", "1234", "1234567"].map(|code| placed(&kinds, code));
        assert_eq!(codes, ["123ABC", "23 ABC", "   A", "123A", "1234", "123456"]);
        let log = Log::default();
        let mut ui = page("000AAA", "23ABC", &log);
        assert_eq!(cells(&ui), "23_ABC");
        tab(&mut ui);
        settle(&mut ui);
        insert(&mut ui, "4");
        assert_eq!((cells(&ui).as_str(), log.borrow()[0].as_str()), ("234ABC", "234ABC"));
    }

    #[test]
    fn a_view_keeps_the_letters_when_a_digit_before_them_is_deleted() {
        let held = Value::new("123ABC".to_string());
        let (app, dark) = (held.clone(), |state: &(bool, String)| if state.0 { Theme::dark() } else { Theme::light() });
        let plain =
            View::new((false, "123ABC".to_string()), move |state: &(bool, String), view: &View<(bool, String)>| {
                let set = view.on_value(|state: &mut (bool, String), now: String| state.1 = now);
                div().flex_col().items_start().child(dark(state).code_field("000AAA", &state.1, set))
            });
        let by_value = View::new((false, String::new()), move |state: &(bool, String), _: &View<(bool, String)>| {
            div().flex_col().items_start().child(dark(state).code_field("000AAA", &app, |_, _| {}))
        });
        for view in [plain, by_value] {
            let mut ui = ui_with(view.el());
            tab(&mut ui);
            settle(&mut ui);
            key(&mut ui, "home");
            key(&mut ui, "delete");
            assert_eq!(cells(&ui), "_23ABC");
            view.update(&mut ui, |state| state.0 = true);
            ui.prepare();
            assert_eq!((cells(&ui).as_str(), mark(&ui)), ("_23ABC", Some((0., true))));
            insert(&mut ui, "9");
            assert_eq!(cells(&ui), "923ABC");
            key(&mut ui, "home");
            key(&mut ui, "delete");
        }
        assert_eq!(held.get(), "23ABC");
    }

    #[test]
    fn backspace_empties_the_marked_cell_and_goes_back() {
        let log = Log::default();
        let mut ui = page("0000", "123", &log);
        tab(&mut ui);
        let mut left = Vec::new();
        for _ in 0..4 {
            // The marked cell is empty at first, so the platform deletes what is before the caret.
            if !key(&mut ui, "backspace") {
                ui.edit(EditCommand::Delete(organza::Motion::Left));
            }
            left.push(cells(&ui));
        }
        assert_eq!(left, ["12__", "1___", "____", "____"]);
        insert(&mut ui, "123");
        key(&mut ui, "home");
        key(&mut ui, "delete");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("_23_", Some((0., true))));
    }

    #[test]
    fn a_code_that_is_selected_first_gives_way_to_what_is_typed() {
        let log = Log::default();
        let mut ui = page("0000", "1234", &log);
        tab(&mut ui);
        ui.edit(EditCommand::SelectAll);
        insert(&mut ui, "7");
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("7___", Some((48., true))));
    }

    #[test]
    fn a_code_set_from_outside_shows_and_calls_nothing() {
        let (log, code) = (Log::default(), Value::from("12-34 and more"));
        let mut ui = page("0000", &code, &log);
        assert_eq!((cells(&ui).as_str(), code.get().as_str()), ("1234", "1234"));
        tab(&mut ui);
        code.set(&mut ui, String::new());
        ui.prepare();
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("____", Some((0., true))));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_wrong_code_has_the_danger_colour_and_a_screen_reader_finds_one_field() {
        let theme = Theme::light();
        let mut ui =
            ui_with(div().child(theme.field("Code", theme.code_field("00", "1", |_, _| {})).error(Some("Wrong"))));
        assert!(focus_drawn(&ui, theme.danger));
        let tree = ui.access_tree();
        let field = tree.iter().find(|n| n.role == organza::Role::TextField).expect("listed");
        let value = organza::AccessValue::Text("1".into());
        assert_eq!((&*field.label, &*field.help, &field.value), ("Code", "Wrong", &value));
        let id = field.id;
        ui.access_set_text(id, "42");
        assert_eq!(ui.input_text(id), Some("42"));
        assert_eq!(tree.iter().filter(|n| n.role == organza::Role::Text).count(), 0, "the cells are not read");
    }

    #[test]
    fn a_view_answers_with_an_empty_code_and_keeps_the_focus() {
        let view = View::new(String::new(), |code: &String, view: &View<String>| {
            let set = view.on_value(|code: &mut String, now: String| {
                *code = if now == "13" { String::new() } else { now };
            });
            div().child(Theme::light().code_field("00", code, set))
        });
        let mut ui = ui_with(view.el());
        let input = child(&ui, child(&ui, widget(&ui), 0), 0);
        click(&mut ui, point(10., 10.));
        insert(&mut ui, "1");
        insert(&mut ui, "3");
        assert_eq!((ui.input_text(input), ui.focused()), (Some(""), Some(input)));
        insert(&mut ui, "4");
        assert_eq!(view.read(String::clone), "4");
    }

    #[test]
    fn a_view_may_change_the_pattern_and_what_fits_in_it_stays() {
        let view = View::new("0000", |pattern: &&str, _: &View<&str>| {
            div().child(Theme::light().code_field(pattern, "", |_, _| {}))
        });
        let mut ui = ui_with(view.el());
        tab(&mut ui);
        insert(&mut ui, "1234");
        view.update(&mut ui, |pattern| *pattern = "0-00");
        ui.prepare();
        assert_eq!((cells(&ui).as_str(), mark(&ui)), ("1-23", Some((48. + 20. + 48., false))));
        view.update(&mut ui, |pattern| *pattern = "AAAAA");
        ui.prepare();
        insert(&mut ui, "x");
        assert_eq!(cells(&ui), "123X_");
    }

    #[test]
    fn a_pattern_without_cells_takes_nothing() {
        let mut ui = page("-", "12", &Log::default());
        tab(&mut ui);
        insert(&mut ui, "1");
        key(&mut ui, "left");
        assert_eq!(ui.input_text(part(&ui, 0)), Some(""));
    }
}
