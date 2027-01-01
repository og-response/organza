use std::cell::RefCell;
use std::rc::Rc;

use organza::{EditCommand, Event, Key, Motion, NodeId, Ui, View, div, point};

use super::*;
use crate::test_support::*;

/// An editor of 300 by 200 for Rust, on a page with a button after it.
fn page(editor: &CodeEditor) -> Ui {
    let mut ui = ui_with(div().flex_col().child(editor.el().w(300.).h(200.)).child(Theme::light().button("After")));
    // The rows come with the first layout, and are laid out themselves in the next frame.
    ui.prepare();
    ui
}

fn editor(code: &str) -> (Ui, CodeEditor) {
    let editor = Theme::light().code_editor("rust", code);
    let mut ui = page(&editor);
    editor.focus(&mut ui);
    ui.prepare();
    (ui, editor)
}

fn insert(ui: &mut Ui, text: &str) {
    ui.edit(EditCommand::Insert(text.into()));
    ui.prepare();
}

fn row(ui: &Ui, editor: &CodeEditor, line: usize) -> NodeId {
    editor.page(ui).rows.borrow().as_ref().and_then(|rows| rows.lines.cell(line)).expect("a row in view").node
}

/// The text that the row of the line `line` shows.
fn drawn_line(ui: &Ui, editor: &CodeEditor, line: usize) -> String {
    ui.text(row(ui, editor, line)).unwrap_or_default().to_string()
}

/// The point of the window just right of the left edge of the letter `column` of `line`.
fn at(ui: &Ui, editor: &CodeEditor, line: usize, column: usize) -> Point {
    let b = ui.bounds(row(ui, editor, line)).unwrap();
    point(b.x + PAD + column as f32 * 6.5 + 1., b.y + b.h / 2.)
}

fn caret(editor: &CodeEditor) -> (usize, usize) {
    let CodePlace { line, column } = editor.0.get().buffer().selection.head;
    (line, column)
}

fn hold(name: &str, change: impl FnOnce(&mut Key)) -> Key {
    let mut key = Key { name: name.into(), ..Key::default() };
    change(&mut key);
    key
}

/// A key press on a page whose window asks the input for it first. Returns whether something used it.
fn pressed(ui: &mut Ui, key: &Key) -> bool {
    let used = ui.key_first(key) || ui.key(key);
    ui.prepare();
    used
}

#[test]
fn typed_code_is_in_its_row_and_the_app_hears_of_it() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let h = heard.clone();
    let editor = Theme::light().code_editor("rust", "ab\ncd").on_change(move |_, e| h.borrow_mut().push(e.text()));
    let mut ui = page(&editor);
    editor.focus(&mut ui);
    insert(&mut ui, "x");
    ui.edit(EditCommand::Enter);
    ui.prepare();
    assert_eq!(*heard.borrow(), ["xab\ncd", "x\nab\ncd"]);
    assert_eq!([0, 1, 2].map(|line| drawn_line(&ui, &editor, line)), ["x", "ab", "cd"]);
    ui.edit(EditCommand::Delete(Motion::Left));
    ui.prepare();
    assert_eq!((editor.text().as_str(), caret(&editor)), ("xab\ncd", (0, 1)));
    ui.edit(EditCommand::Move(Motion::Down, false));
    assert_eq!(heard.borrow().len(), 3, "a move is no change");
}

#[test]
fn the_caret_is_where_the_letter_is_drawn_also_after_a_tab() {
    let (mut ui, editor) = editor("a\n\tb\n");
    let input = editor.page(&ui).input.get().unwrap();
    editor.select(&mut ui, CodePlace::new(1, 1)..CodePlace::new(1, 1));
    ui.prepare();
    let (caret, row) = (ui.caret_rect(input).unwrap(), ui.bounds(row(&ui, &editor, 1)).unwrap());
    assert!((caret.x - row.x - PAD - 4. * 6.5).abs() < 0.6, "four columns after the start: {caret:?} {row:?}");
    assert!(caret.y >= row.y && caret.bottom() <= row.bottom() + 0.5);
    assert_eq!(drawn_line(&ui, &editor, 1), "    b");
    for (motion, column) in [(Motion::Left, 0), (Motion::Right, 1), (Motion::Right, 2)] {
        ui.edit(EditCommand::Move(motion, false));
        assert_eq!(self::caret(&editor), (1, column), "{motion:?}");
    }
}

#[test]
fn a_press_puts_the_caret_there_and_more_take_the_word_and_the_line() {
    let (mut ui, editor) = editor("let abc = 1;\nx");
    let p = at(&ui, &editor, 0, 5);
    press(&mut ui, p);
    assert_eq!(caret(&editor), (0, 5));
    release(&mut ui, p);
    click(&mut ui, p);
    assert_eq!(editor.selected_text(), "abc");
    click(&mut ui, p);
    assert_eq!(editor.selected_text(), "let abc = 1;\n");
    let below = point(p.x, p.y + 120.);
    click(&mut ui, below);
    assert_eq!(caret(&editor), (1, 1), "below the last line it is the end");
    ui.set_modifiers(organza::KeyModifiers { shift: true, ..Default::default() });
    let p = at(&ui, &editor, 0, 4);
    click(&mut ui, p);
    assert_eq!(editor.selected_text(), "abc = 1;\nx");
}

#[test]
fn a_press_takes_the_keyboard_and_the_next_one_elsewhere_gives_it_back() {
    let editor = Theme::light().code_editor("rust", "ab");
    let mut ui = page(&editor);
    assert_eq!(ui.focused(), None);
    let p = at(&ui, &editor, 0, 1);
    click(&mut ui, p);
    assert_eq!(ui.focused(), editor.page(&ui).input.get());
}

#[test]
fn a_drag_selects_and_past_the_edge_it_scrolls() {
    let code: String = (0..100).map(|i| format!("line {i}\n")).collect();
    let (mut ui, editor) = editor(&code);
    let from = at(&ui, &editor, 1, 2);
    press(&mut ui, from);
    let to = at(&ui, &editor, 3, 4);
    move_to(&mut ui, to);
    assert_eq!(editor.selected_text(), "ne 1\nline 2\nline");
    let view = editor.page(&ui).view.get().unwrap();
    move_to(&mut ui, point(to.x, 260.));
    let first = ui.scroll_y(view).unwrap();
    assert!(first > 0.);
    let mut now = std::time::Instant::now();
    for _ in 0..10 {
        now += SCROLLS;
        ui.advance_to(now);
        ui.prepare();
    }
    assert!(
        ui.scroll_y(view).unwrap() > first + 5. * editor.page(&ui).line(),
        "it goes on while the pointer rests there"
    );
    let lines = editor.selection().end.line;
    release(&mut ui, point(to.x, 260.));
    ui.advance_to(now + SCROLLS * 3);
    ui.prepare();
    assert_eq!(editor.selection().end.line, lines, "and ends with the release");
}

#[test]
fn the_keys_of_an_editor_work_and_escape_lets_tab_leave() {
    let (mut ui, editor) = editor("ab\ncd");
    assert!(pressed(&mut ui, &hold("tab", |_| ())));
    assert_eq!(editor.text(), "    ab\ncd");
    assert!(pressed(&mut ui, &hold("tab", |k| k.shift = true)));
    assert!(pressed(&mut ui, &hold("/", |k| k.command = true)));
    assert_eq!(editor.text(), "// ab\ncd");
    assert!(pressed(&mut ui, &hold("down", |k| k.option = true)));
    assert_eq!(editor.text(), "cd\n// ab");
    assert!(pressed(&mut ui, &hold("]", |k| k.command = true)));
    assert_eq!(editor.text(), "cd\n    // ab");
    assert!(pressed(&mut ui, &hold("K", |k| (k.command, k.shift) = (true, true))));
    assert_eq!(editor.text(), "cd");
    assert!(!pressed(&mut ui, &hold("s", |k| k.command = true)), "the rest is the app's");
    ui.edit(EditCommand::SelectAll);
    pressed(&mut ui, &hold("escape", |_| ()));
    assert_eq!((editor.selected_text().as_str(), ui.focused()), ("", editor.page(&ui).input.get()));
    pressed(&mut ui, &hold("escape", |_| ()));
    pressed(&mut ui, &hold("tab", |_| ()));
    assert_eq!(editor.text(), "cd");
    assert_ne!(ui.focused(), editor.page(&ui).input.get());
}

#[test]
fn page_down_goes_by_what_is_in_view() {
    let code = "a\n".repeat(200);
    let (mut ui, editor) = editor(&code);
    pressed(&mut ui, &hold("pagedown", |_| ()));
    let page = caret(&editor).0;
    assert!((7..10).contains(&page), "200 px have about nine lines: {page}");
    pressed(&mut ui, &hold("pagedown", |k| k.shift = true));
    assert_eq!((editor.selection().start.line, editor.selection().end.line), (page, 2 * page));
    let view = editor.page(&ui).view.get().unwrap();
    assert!(ui.scroll_y(view).unwrap() > 0.);
}

#[test]
fn long_code_has_nodes_only_for_what_is_in_view_and_one_letter_changes_one_row() {
    let code = "let abc = 1; // x\n".repeat(100_000);
    let (mut ui, editor) = editor(&code);
    let rows = |ui: &Ui, editor: &CodeEditor| editor.page(ui).rows.borrow().as_ref().unwrap().lines.cells().len();
    assert!(rows(&ui, &editor) < 14);
    let end = CodePlace::new(99_000, 3);
    editor.select(&mut ui, end..end);
    ui.prepare();
    ui.prepare();
    assert!(rows(&ui, &editor) < 14);
    let before = ui.stats().shapes;
    insert(&mut ui, "x");
    assert_eq!(editor.line(99_000), "letx abc = 1; // x");
    assert_eq!(drawn_line(&ui, &editor, 99_000), "letx abc = 1; // x");
    assert!(ui.stats().shapes - before <= 6, "{}", ui.stats().shapes - before);
}

#[test]
fn a_long_line_scrolls_sideways_with_the_caret() {
    let (mut ui, editor) = editor(&"word ".repeat(60));
    let view = editor.page(&ui).view.get().unwrap();
    ui.edit(EditCommand::Move(Motion::LineEnd, false));
    ui.prepare();
    let input = editor.page(&ui).input.get().unwrap();
    let (caret, shown) = (ui.caret_rect(input).unwrap(), ui.bounds(view).unwrap());
    assert!(caret.x > shown.x && caret.right() < shown.right(), "{caret:?} {shown:?}");
    ui.edit(EditCommand::Move(Motion::LineStart, false));
    ui.prepare();
    assert_eq!(ui.scroll_x(view), Some(0.));
}

#[test]
fn the_numbers_scroll_with_the_code_and_select_lines() {
    let code: String = (0..150).map(|i| format!("line {i}\n")).collect();
    let (mut ui, editor) = editor(&code);
    let (view, gutter) = (editor.page(&ui).view.get().unwrap(), editor.page(&ui).gutter.get().unwrap());
    ui.scroll_to(view, 400.);
    ui.prepare();
    assert_eq!(ui.scroll_y(gutter), Some(400.));
    let g = ui.bounds(gutter).unwrap();
    ui.dispatch(Event::Scroll { pos: point(g.x + 5., g.y + 50.), delta: point(0., 100.) });
    ui.prepare();
    ui.prepare();
    assert_eq!((ui.scroll_y(gutter), ui.scroll_y(view)), (Some(500.), Some(500.)));
    let number = {
        let page = editor.page(&ui);
        let rows = page.rows.borrow();
        let cell = rows.as_ref().unwrap().numbers.as_ref().unwrap().cell(30).unwrap();
        cell.node
    };
    assert_eq!(ui.text(number), Some("31"));
    let p = centre(&ui, number);
    click(&mut ui, p);
    assert_eq!(editor.selected_text(), "line 30\n");
}

#[test]
fn an_input_method_composes_in_the_code() {
    let (mut ui, editor) = editor("ab");
    let input = editor.page(&ui).input.get().unwrap();
    ui.edit(EditCommand::Move(Motion::Right, false));
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    ui.prepare();
    assert_eq!(
        (editor.text().as_str(), ui.input_text(input), ui.input_marked(input)),
        ("anib", Some("anib"), Some(1..3))
    );
    ui.edit(EditCommand::Mark { text: "nih".into(), selected: 3..3 });
    ui.edit(EditCommand::Insert("\u{4f60}".into()));
    ui.prepare();
    assert_eq!((editor.text().as_str(), ui.input_marked(input)), ("a\u{4f60}b", None));
    ui.edit(EditCommand::Undo);
    assert_eq!(editor.text(), "ab");
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    tab(&mut ui);
    assert_eq!(editor.text(), "anib", "what is composed stays when the focus goes");
    assert!(editor.0.get().buffer().composing.is_none());
}

#[test]
fn copy_and_cut_take_the_line_when_nothing_is_selected() {
    let (mut ui, editor) = editor("ab\ncd\n");
    ui.edit(EditCommand::Cut);
    assert_eq!((ui.copied_text().as_deref(), editor.text().as_str()), (Some("ab\n"), "cd\n"));
    ui.edit(EditCommand::Paste);
    ui.edit(EditCommand::Paste);
    assert_eq!(editor.text(), "ab\nab\ncd\n");
    ui.edit(EditCommand::Undo);
    assert_eq!(editor.text(), "ab\ncd\n");
    let input = editor.page(&ui).input.get().unwrap();
    assert!(ui.can_undo(input) && ui.can_redo(input), "the Edit menu knows");
}

#[test]
fn the_key_handler_leaves_insert_whatever_is_held() {
    let (mut ui, editor) = editor("ab\ncd");
    for key in [hold("insert", |_| ()), hold("insert", |k| k.shift = true), hold("insert", |k| k.command = true)] {
        assert!(!pressed(&mut ui, &key), "{key}");
    }
    insert(&mut ui, "x");
    assert_eq!(editor.text(), "xab\ncd", "there is no mode that writes over");
}

#[test]
fn code_that_is_read_only_can_be_selected_and_copied_alone() {
    let editor = Theme::light().code_editor("rust", "ab cd");
    let editor = editor.options(CodeOptions { read_only: true, line_numbers: false, ..CodeOptions::default() });
    let mut ui = page(&editor);
    editor.focus(&mut ui);
    insert(&mut ui, "x");
    ui.edit(EditCommand::Delete(Motion::Right));
    ui.edit(EditCommand::Mark { text: "n".into(), selected: 1..1 });
    ui.edit(EditCommand::Enter);
    assert_eq!(editor.text(), "ab cd");
    ui.edit(EditCommand::Move(Motion::WordRight, true));
    ui.edit(EditCommand::Cut);
    assert_eq!((ui.copied_text().as_deref(), editor.text().as_str()), (Some("ab"), "ab cd"));
    pressed(&mut ui, &hold("tab", |_| ()));
    assert_ne!(ui.focused(), editor.page(&ui).input.get(), "Tab goes on at once");
}

#[test]
fn the_app_can_change_the_code_before_and_after_it_is_on_the_page() {
    let editor = Theme::light().code_editor("rust", "ab");
    let mut early = ui_with(div());
    editor.set_text(&mut early, "one\ntwo\nthree");
    editor.select(&mut early, CodePlace::new(1, 0)..CodePlace::new(1, 99));
    assert_eq!((editor.selected_text().as_str(), editor.line_count()), ("two", 3));
    let mut ui = page(&editor);
    editor.insert(&mut ui, "2");
    ui.prepare();
    assert_eq!(drawn_line(&ui, &editor, 1), "2");
    editor.undo(&mut ui);
    editor.redo(&mut ui);
    assert_eq!(editor.text(), "one\n2\nthree");
    editor.set_text(&mut ui, "x");
    ui.prepare();
    assert_eq!((drawn_line(&ui, &editor, 0).as_str(), editor.line(7).as_str()), ("x", ""));
    assert!(!editor.0.get().buffer().can_undo());
}

#[test]
fn a_place_in_a_drawn_line_and_in_the_code_are_the_same() {
    let line = "\ta\t\u{4f60}b";
    assert_eq!(drawn(line, 4), "    a   \u{4f60}b");
    for at in line.char_indices().map(|(i, _)| i).chain([line.len()]) {
        assert_eq!(from_drawn(line, to_drawn(line, at, 4), 4, false), at);
    }
    assert_eq!((from_drawn(line, 1, 4, false), from_drawn(line, 3, 4, false), from_drawn(line, 1, 4, true)), (0, 1, 1));
}

#[test]
fn a_view_that_draws_the_editor_again_keeps_the_code_and_the_caret() {
    // The language, the code that the app gives, and whether the theme is dark.
    type State = (&'static str, &'static str, bool);
    let draw = |(lang, code, dark): &State, _: &View<State>| {
        let theme = if *dark { Theme::dark() } else { Theme::light() };
        theme.code_editor(lang, *code).el().w(300.).h(200.)
    };
    let view = View::new(("rust", "ab // c", false), draw);
    let mut ui = ui_with(view.el());
    ui.prepare();
    ui.focus_next();
    let input = ui.focused().expect("the editor");
    ui.edit(EditCommand::Move(Motion::Right, false));
    insert(&mut ui, "x");
    let line = |ui: &Ui| ui.focused().and_then(|id| ui.input_text(id).map(str::to_string));
    view.update(&mut ui, |_| ());
    ui.prepare();
    assert_eq!((ui.focused(), line(&ui).as_deref()), (Some(input), Some("axb // c")));
    view.update(&mut ui, |s| s.2 = true);
    ui.prepare();
    assert_eq!(line(&ui).as_deref(), Some("axb // c"), "another theme keeps the code and the focus");
    insert(&mut ui, "y");
    assert_eq!(line(&ui).as_deref(), Some("axyb // c"), "and the caret");
    view.update(&mut ui, |s| s.0 = "python");
    ui.prepare();
    assert_eq!(line(&ui).as_deref(), Some("axyb // c"));
    view.update(&mut ui, |s| s.1 = "new");
    ui.prepare();
    assert_eq!(line(&ui).as_deref(), Some("new"), "other code from the app takes its place");
}

/// The lines in view, how far the code and its numbers are scrolled, and the caret.
fn look(ui: &Ui, editor: &CodeEditor) -> impl PartialEq + std::fmt::Debug + use<> {
    let page = editor.page(ui);
    let rows = page.rows.borrow();
    let rows = rows.as_ref().expect("rows");
    let words = |id: NodeId| ui.text(id).expect("a live row").to_string();
    let mut lines: Vec<_> = rows.lines.cells().iter().map(|cell| (cell.index, words(cell.node))).collect();
    let numbers = rows.numbers.as_ref().expect("numbers");
    let mut numbers: Vec<_> = numbers.cells().iter().map(|cell| (cell.index, words(cell.node))).collect();
    lines.sort();
    numbers.sort();
    let [view, gutter] = [&page.view, &page.gutter].map(|slot| slot.get().expect("a node"));
    (lines, numbers, ui.scroll_x(view), ui.scroll_y(view), ui.scroll_y(gutter), editor.selection())
}

/// The editor on its page of 300 by 200 once more.
fn come_back(ui: &mut Ui, editor: &CodeEditor) {
    let root = ui.root();
    ui.append(root, editor.el().w(300.).h(200.));
    settle(ui);
}

#[test]
fn an_editor_that_comes_back_to_the_page_is_as_the_user_left_it() {
    let long = |i| format!("line {i} {}", "x".repeat(90));
    let code = (0..200).map(long).collect::<Vec<_>>().join("\n");
    let (mut ui, editor) = editor(&code);
    editor.select(&mut ui, CodePlace::new(120, 70)..CodePlace::new(120, 70));
    insert(&mut ui, "new");
    let (before, root) = (look(&ui, &editor), ui.root());
    assert!(ui.scroll_x(editor.page(&ui).view.get().unwrap()) > Some(0.));
    ui.clear_children(root);
    settle(&mut ui);
    come_back(&mut ui, &editor);
    assert_eq!(look(&ui, &editor), before);
    editor.focus(&mut ui);
    insert(&mut ui, "er");
    assert!(editor.line(120).contains("newer"));
    ui.edit(EditCommand::Undo);
    ui.edit(EditCommand::Undo);
    assert_eq!(editor.text(), code, "the steps are there still");
    assert!(ui.is_live(row(&ui, &editor, 120)), "the caret is in view");
}

#[test]
fn what_the_app_does_to_an_editor_that_is_on_no_page_is_there_when_it_comes_back() {
    let code = (0..200).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    let (mut ui, editor) = editor(&code);
    ui.edit(EditCommand::Mark { text: "\u{4f60}".into(), selected: 3..3 });
    let root = ui.root();
    ui.clear_children(root);
    come_back(&mut ui, &editor);
    assert!(editor.0.get().buffer().composing.is_none(), "what was composed is a part of the code now");
    assert_eq!(drawn_line(&ui, &editor, 0), "\u{4f60}line 0");
    ui.clear_children(root);
    editor.select(&mut ui, CodePlace::new(150, 0)..CodePlace::new(150, 4));
    come_back(&mut ui, &editor);
    assert_eq!(drawn_line(&ui, &editor, 150), "line 150");
    ui.clear_children(root);
    editor.set_text(&mut ui, "a\nb");
    come_back(&mut ui, &editor);
    assert_eq!((drawn_line(&ui, &editor, 0).as_str(), caret(&editor)), ("a", (0, 0)));
    ui.clear_children(root);
    ui.append(root, editor.el().w(300.).h(200.));
    editor.focus(&mut ui);
    insert(&mut ui, "c");
    assert_eq!(drawn_line(&ui, &editor, 0), "ca", "it takes the keyboard before the first frame too");
}

#[test]
fn of_two_editors_that_take_turns_in_one_place_each_keeps_its_code_and_its_steps() {
    // Two new files: nothing but the handles tells them apart.
    let editors = ["", ""].map(|code| Theme::light().code_editor("rust", code));
    let shown = editors.clone();
    let view = View::new(0, move |&at: &usize, _: &View<usize>| div().child(shown[at].el().w(300.).h(200.)));
    let mut ui = ui_with(view.el());
    let turn = |ui: &mut Ui, to: usize| {
        view.update(ui, |at| *at = to);
        settle(ui);
        editors[to].focus(ui);
    };
    turn(&mut ui, 0);
    insert(&mut ui, "one");
    turn(&mut ui, 1);
    assert_eq!((drawn_line(&ui, &editors[1], 0), editors[1].text()), (String::new(), String::new()));
    insert(&mut ui, "two");
    editors[0].insert(&mut ui, "!");
    assert_eq!(drawn_line(&ui, &editors[1], 0), "two");
    turn(&mut ui, 0);
    assert_eq!((drawn_line(&ui, &editors[0], 0).as_str(), editors[1].text().as_str()), ("one!", "two"));
    ui.edit(EditCommand::Undo);
    ui.edit(EditCommand::Undo);
    assert_eq!((editors[0].text(), editors[1].text()), (String::new(), "two".to_string()));
}

#[test]
fn an_editor_that_a_view_makes_anew_while_the_user_types_goes_on_and_answers_to_the_new_handle() {
    let last = Rc::new(RefCell::new(None));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (held, hear) = (last.clone(), heard.clone());
    let view = View::new(0, move |_: &usize, view: &View<usize>| {
        let (view, hear) = (view.clone(), hear.clone());
        let editor = Theme::light().code_editor("rust", "ab").on_change(move |ui, editor| {
            view.update(ui, |changes| *changes += 1);
            // This draws the view while the call runs.
            ui.layout();
            hear.borrow_mut().push(editor.text());
        });
        held.replace(Some(editor.clone()));
        div().child(editor.el().w(300.).h(200.))
    });
    let mut ui = ui_with(view.el());
    let editor = || last.borrow().clone().expect("an editor");
    editor().focus(&mut ui);
    for letter in ["x", "y", "z"] {
        insert(&mut ui, letter);
    }
    assert_eq!((drawn_line(&ui, &editor(), 0).as_str(), editor().text().as_str()), ("xyzab", "xyzab"));
    assert_eq!(*heard.borrow(), ["xab", "xyab", "xyzab"]);
    editor().undo(&mut ui);
    ui.prepare();
    assert_eq!((drawn_line(&ui, &editor(), 0).as_str(), view.read(|&n| n)), ("ab", 4));
}

#[test]
fn an_editor_that_a_view_makes_anew_keeps_what_is_typed_also_when_a_button_uses_it() {
    let saved = Rc::new(RefCell::new(String::new()));
    let save = saved.clone();
    let view = View::new(0, move |_: &usize, _: &View<usize>| {
        let editor = Theme::light().code_editor("rust", "ab");
        let (used, save) = (editor.clone(), save.clone());
        let button = div().w(40.).h(20.).on_press(move |_, _, _| {
            save.replace(used.text());
            true
        });
        div().flex_col().child(editor.el().w(300.).h(200.)).child(button)
    });
    let mut ui = ui_with(view.el());
    click(&mut ui, point(60., 12.));
    for letter in ["x", "y", "z"] {
        insert(&mut ui, letter);
        view.update(&mut ui, |n| *n += 1);
        settle(&mut ui);
    }
    click(&mut ui, point(20., 210.));
    assert_eq!(saved.borrow().len(), 5, "{:?}", saved.borrow());
    assert!(saved.borrow().contains("xyz"), "{:?}", saved.borrow());
}

#[test]
fn an_editor_in_the_place_of_one_that_the_app_dropped_has_nothing_of_it() {
    let new = || Theme::light().code_editor("rust", "");
    let view = View::new(vec![new(), new()], |tabs: &Vec<CodeEditor>, _: &View<Vec<CodeEditor>>| {
        div().child(tabs[0].el().w(300.).h(200.))
    });
    let mut ui = ui_with(view.el());
    let open = || view.read(|tabs| tabs[0].clone());
    // The second one was never open, and the third one is made when the user closes the second.
    for _ in 0..3 {
        assert_eq!((open().text(), drawn_line(&ui, &open(), 0)), Default::default());
        open().insert(&mut ui, "secret");
        assert_eq!(drawn_line(&ui, &open(), 0), "secret");
        view.update(&mut ui, |tabs| {
            tabs.remove(0);
            tabs.push(new());
        });
        settle(&mut ui);
    }
}

#[test]
fn an_editor_takes_the_keyboard_from_the_handler_that_shows_it() {
    let editor = Theme::light().code_editor("rust", "ab");
    let shown = editor.clone();
    let view =
        View::new(false, move |&open: &bool, _: &View<bool>| div().children(open.then(|| shown.el().w(300.).h(200.))));
    let mut ui = ui_with(view.el());
    for _ in 0..2 {
        view.update(&mut ui, |open| *open = true);
        editor.focus(&mut ui);
        insert(&mut ui, "x");
        view.update(&mut ui, |open| *open = false);
        settle(&mut ui);
    }
    assert_eq!(editor.text(), "xxab");
}

#[test]
fn what_an_input_method_composes_goes_on_in_another_theme() {
    let last = Rc::new(RefCell::new(None));
    let held = last.clone();
    let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
        let editor = theme.code_editor("rust", "ab");
        held.replace(Some(editor.clone()));
        div().child(editor.el().w(300.).h(200.))
    });
    let mut ui = ui_with(view.el());
    let editor = || last.borrow().clone().expect("an editor");
    editor().focus(&mut ui);
    ui.edit(EditCommand::Mark { text: "n".into(), selected: 1..1 });
    view.update(&mut ui, |theme| *theme = Theme::dark());
    settle(&mut ui);
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    ui.prepare();
    assert_eq!((editor().text().as_str(), drawn_line(&ui, &editor(), 0).as_str()), ("niab", "niab"));
}

type Last = Rc<RefCell<Option<CodeEditor>>>;

/// A view that makes its editor anew at each draw, and the last one that it made. The state says whether the view shows
/// the editor in a dialog too.
fn anew() -> (View<bool>, Last) {
    let last = Rc::new(RefCell::new(None));
    let held = last.clone();
    let view = View::new(false, move |&in_dialog: &bool, _: &View<bool>| {
        let editor = Theme::light().code_editor("rust", "ab");
        held.replace(Some(editor.clone()));
        let place = || editor.el().w(300.).h(100.);
        div().flex_col().child(place()).children(in_dialog.then(place))
    });
    (view, last)
}

#[test]
fn an_editor_that_a_view_makes_anew_keeps_what_is_typed_when_a_dialog_shows_it_too() {
    // The dialog is made by a handler, or is a view of its own that is drawn once or more often.
    for draws in 0..3 {
        let (view, last) = anew();
        let mut ui = ui_with(view.el());
        let editor = || last.borrow().clone().expect("an editor");
        let (page, dialog, root) = (editor().page(&ui), Slot::default(), ui.root());
        let on_page = |ui: &Ui| {
            let row = page.rows.borrow().as_ref().and_then(|rows| rows.lines.cell(0)).expect("a row in view").node;
            ui.text(row).map(str::to_owned)
        };
        for (typed, code) in [("x", "xab"), ("y", "yxab")] {
            let shown = editor();
            let own = View::new((), move |_: &(), _: &View<()>| div().child(shown.el().w(300.).h(100.)));
            let el = if draws == 0 { editor().el().w(300.).h(100.) } else { own.el() };
            ui.append(root, div().slot(&dialog).child(el));
            settle(&mut ui);
            for _ in 1..draws {
                own.update(&mut ui, |_| ());
                settle(&mut ui);
            }
            editor().insert(&mut ui, typed);
            ui.remove(dialog.get().expect("a dialog"));
            view.update(&mut ui, |_| ());
            settle(&mut ui);
            assert_eq!((editor().text().as_str(), on_page(&ui).as_deref()), (code, Some(code)), "{draws} draws");
            editor().select(&mut ui, CodePlace::new(0, 0)..CodePlace::new(0, 0));
        }
    }
}

#[test]
fn an_editor_that_a_view_makes_anew_keeps_what_is_typed_when_the_same_draw_shows_it_twice() {
    let (view, last) = anew();
    let mut ui = ui_with(view.el());
    let editor = || last.borrow().clone().expect("an editor");
    editor().insert(&mut ui, "x");
    for in_dialog in [true, true, false, false] {
        view.update(&mut ui, |now| *now = in_dialog);
        settle(&mut ui);
        assert_eq!((editor().text().as_str(), drawn_line(&ui, &editor(), 0).as_str()), ("xab", "xab"));
    }
}

#[test]
fn editors_that_a_view_makes_for_another_view_each_keep_their_code() {
    let made = Rc::new(OnceCell::new());
    let kept = made.clone();
    let page = View::new((), move |_: &(), _: &View<()>| {
        let (inner, _): &(View<usize>, [CodeEditor; 2]) = kept.get_or_init(|| {
            let editors = ["", ""].map(|code| Theme::light().code_editor("rust", code));
            let shown = editors.clone();
            let inner = View::new(0, move |&at: &usize, _: &View<usize>| div().child(shown[at].el().w(300.).h(200.)));
            (inner, editors)
        });
        div().child(inner.el())
    });
    let mut ui = ui_with(page.el());
    let (inner, editors) = made.get().expect("drawn");
    editors[0].insert(&mut ui, "one");
    inner.update(&mut ui, |at| *at = 1);
    settle(&mut ui);
    assert_eq!((drawn_line(&ui, &editors[1], 0), editors[1].text()), Default::default());
    assert_eq!(editors[0].text(), "one");
}

#[test]
fn an_editor_that_a_view_makes_anew_for_one_that_stays_keeps_what_is_typed() {
    let last: Last = Rc::default();
    let (shown, held) = (last.clone(), last.clone());
    let inner = View::new((), move |_: &(), _: &View<()>| {
        div().children(shown.borrow().as_ref().map(|editor| editor.el().w(300.).h(200.)))
    });
    let within = inner.clone();
    // The state says whether the page shows the editor itself too.
    let page = View::new(false, move |&here: &bool, _: &View<bool>| {
        let editor = Theme::light().code_editor("rust", "ab");
        held.replace(Some(editor.clone()));
        div().child(within.el()).children(here.then(|| editor.el().w(300.).h(50.)))
    });
    let mut ui = ui_with(page.el());
    let editor = || last.borrow().clone().expect("an editor");
    for (typed, code) in [("x", "xab"), ("y", "xyab")] {
        editor().insert(&mut ui, typed);
        for here in [false, true, true, false] {
            page.update(&mut ui, |now| *now = here);
            settle(&mut ui);
            inner.update(&mut ui, |_| ());
            settle(&mut ui);
            assert_eq!(editor().text(), code);
        }
        assert_eq!(drawn_line(&ui, &editor(), 0), code);
    }
}

#[test]
fn editors_that_are_made_while_a_page_is_drawn_and_outlive_it_each_keep_their_code() {
    let made: Rc<[OnceCell<CodeEditor>; 2]> = Rc::default();
    let page = || {
        let made = made.clone();
        View::new(Some(0), move |at: &Option<usize>, _: &View<Option<usize>>| {
            let editor = |at: usize| made[at].get_or_init(|| Theme::light().code_editor("rust", ""));
            div().children(at.map(|at| editor(at).el().w(300.).h(200.)))
        })
    };
    let first = page();
    let mut ui = ui_with(first.el());
    let show = |ui: &mut Ui, page: &View<Option<usize>>, at: Option<usize>| {
        page.update(ui, |now| *now = at);
        settle(ui);
    };
    show(&mut ui, &first, None);
    show(&mut ui, &first, Some(1));
    let editors = [0, 1].map(|at| made[at].get().expect("an editor").clone());
    editors[0].insert(&mut ui, "one");
    editors[1].insert(&mut ui, "two");
    let root = ui.root();
    ui.clear_children(root);
    drop(first);
    let second = page();
    ui.append(root, second.el());
    settle(&mut ui);
    show(&mut ui, &second, Some(1));
    assert_eq!((editors[0].text().as_str(), editors[1].text().as_str()), ("one", "two"));
    assert_eq!(drawn_line(&ui, &editors[1], 0), "two");
}

#[test]
fn an_editor_hears_its_handle_after_another_element_of_it_is_gone() {
    let editor = Theme::light().code_editor("rust", "ab");
    let mut ui = ui_with(editor.el().w(300.).h(100.));
    let input = editor.page(&ui).input.get();
    drop(editor.el());
    editor.set_text(&mut ui, "cd");
    settle(&mut ui);
    assert_eq!(drawn_line(&ui, &editor, 0), "cd", "after one that was thrown away");
    // This one is on no page yet.
    let waits = editor.el();
    editor.focus(&mut ui);
    assert!(input.is_some() && ui.focused() == input);
    drop(waits);
    let (dialog, root) = (Slot::default(), ui.root());
    ui.append(root, div().slot(&dialog).child(editor.el().w(300.).h(100.)));
    settle(&mut ui);
    // What a handler of the dialog holds is still there when it closes the dialog.
    let _held = editor.page(&ui);
    assert_ne!(editor.page(&ui).input.get(), input, "the latest one");
    ui.remove(dialog.get().expect("a dialog"));
    editor.set_text(&mut ui, "ef");
    settle(&mut ui);
    assert_eq!(drawn_line(&ui, &editor, 0), "ef", "after a dialog that is closed");
}

#[test]
fn an_editor_on_the_page_and_in_a_dialog_shows_each_change_in_both() {
    let code: Vec<String> = (0..100).map(|line| format!("line {line}")).collect();
    let last: Last = Rc::default();
    let held = last.clone();
    let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
        let editor = theme.code_editor("rust", code.join("\n"));
        held.replace(Some(editor.clone()));
        div().child(editor.el().w(300.).h(150.))
    });
    let mut ui = ui_with(view.el());
    settle(&mut ui);
    let editor = || last.borrow().clone().expect("an editor");
    let (page, root) = (editor().page(&ui), ui.root());
    ui.append(root, div().child(editor().el().w(300.).h(140.)));
    settle(&mut ui);
    let pages = [page, editor().page(&ui)];
    let views = pages.each_ref().map(|page| page.view.get().unwrap());
    assert_ne!(views[0], views[1]);
    let line = |ui: &Ui, at: usize, line: usize| {
        let rows = pages[at].rows.borrow();
        let rows = rows.as_ref().unwrap();
        let words = rows.lines.cell(line).map(|cell| ui.text(cell.node).unwrap_or_default().to_string());
        (rows.lines.count(), words.unwrap_or_default())
    };
    for (view, y) in views.iter().zip([900., 300.]) {
        ui.scroll_to(*view, y);
    }
    settle(&mut ui);
    // The rows on the page are made anew in other colours. Each place stays where it is.
    view.update(&mut ui, |now| *now = Theme::dark());
    settle(&mut ui);
    assert_eq!(views.map(|view| ui.scroll_y(view).unwrap()), [900., 300.]);
    // Another look and other code before the next frame.
    view.update(&mut ui, |now| *now = Theme::light());
    editor().select(&mut ui, CodePlace::new(99, 0)..CodePlace::new(99, 7));
    editor().insert(&mut ui, "last");
    settle(&mut ui);
    assert_eq!((line(&ui, 0, 99), line(&ui, 1, 99).0), ((100, "last".into()), 100));
    // The window gets another size too, which the editor hears of only when it is laid out.
    ui.set_viewport(organza::size(300., 280.), 1.);
    editor().select(&mut ui, CodePlace::new(0, 0)..CodePlace::new(99, 7));
    editor().insert(&mut ui, "ab\ncd");
    settle(&mut ui);
    for at in [0, 1] {
        assert_eq!((line(&ui, at, 0), line(&ui, at, 1)), ((2, "ab".into()), (2, "cd".into())));
        // What the user types in either of them is seen in the other one.
        ui.focus(pages[at].input.get().unwrap());
        insert(&mut ui, "x");
        assert_eq!(line(&ui, 0, 1), line(&ui, 1, 1));
        ui.edit(EditCommand::Undo);
        ui.prepare();
        let input = pages[1 - at].input.get().unwrap();
        assert_eq!(ui.input_text(input), Some("cd"), "the input is over that line, with what it says");
    }
}

#[test]
fn an_editor_in_two_windows_draws_no_line_that_is_gone() {
    let code: Vec<String> = (0..100).map(|line| format!("line {line}")).collect();
    let editor = Theme::light().code_editor("rust", code.join("\n"));
    let mut windows = [page(&editor), page(&editor)];
    editor.set_text(&mut windows[0], &code[..30].join("\n"));
    for ui in &mut windows {
        settle(ui);
        let view = editor.page(ui).view.get().unwrap();
        ui.scroll_to(view, 2000.);
        settle(ui);
    }
}

/// What the numbers and the lines in view say, from the top.
fn numbered(ui: &Ui, editor: &CodeEditor) -> Vec<(String, String)> {
    let page = editor.page(ui);
    let rows = page.rows.borrow();
    let rows = rows.as_ref().expect("rows");
    let words = |id: NodeId| ui.text(id).expect("a live row").to_string();
    let mut cells: Vec<_> = rows.lines.cells().iter().collect();
    cells.sort_by_key(|cell| cell.index);
    let number = |index: usize| words(rows.numbers.as_ref().unwrap().cell(index).expect("a number").node);
    cells.into_iter().map(|cell| (number(cell.index).trim().to_string(), words(cell.node))).collect()
}

#[test]
fn an_editor_in_two_windows_shows_each_change_in_both() {
    let last: Last = Rc::default();
    let held = last.clone();
    let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
        let editor = theme.code_editor("rust", "a\nb\nc\nd\ne\nf\ng\nh");
        held.replace(Some(editor.clone()));
        div().child(editor.el().w(300.).h(200.))
    });
    let editor = || last.borrow().clone().expect("an editor");
    let mut windows = [ui_with(view.el()), ui_with(div())];
    let (root, others) = (windows[1].root(), (0..5).map(|_| div().h(1.)));
    windows[1].append(root, div().flex_col().children(others).child(editor().el().w(300.).h(200.)));
    hear(&mut windows);
    let both = |windows: &[Ui; 2], lines: &str| {
        let lines: Vec<_> = lines.split(' ').enumerate().map(|(i, line)| ((i + 1).to_string(), line.into())).collect();
        for ui in windows {
            assert_eq!(numbered(ui, &editor()), lines);
        }
    };
    both(&windows, "a b c d e f g h");
    for (at, lines) in [(0, "x a b c d e f g h"), (1, "x x a b c d e f g h")] {
        editor().focus(&mut windows[at]);
        editor().select(&mut windows[at], CodePlace::new(0, 0)..CodePlace::new(0, 0));
        insert(&mut windows[at], "x\n");
        assert_eq!(numbered(&windows[at], &editor()).len(), lines.split(' ').count(), "at once where the user is");
        hear(&mut windows);
        both(&windows, lines);
    }
    view.update(&mut windows[0], |now| *now = Theme::dark());
    windows[0].prepare();
    hear(&mut windows);
    both(&windows, "x x a b c d e f g h");
}

#[test]
fn an_editor_in_a_new_look_is_drawn_as_one_that_is_made_in_it() {
    type Look = (Theme, CodeOptions);
    let code = "a\n\tb 1\n".repeat(20);
    let options = CodeOptions::default;
    let looks = [
        (Theme::light(), options()),
        (Theme::dark(), options()),
        (Theme::dark(), CodeOptions { text_size: 20., ..options() }),
        (Theme::light(), CodeOptions { tab: 8, text_size: 9., ..options() }),
        (Theme::light(), CodeOptions { tab: 2, colors: Some(CodeColors::dark()), ..options() }),
        (Theme::dark(), options()),
    ];
    for composed in [None, Some("n")] {
        // The view makes the editor anew in one window, and the app has put it into another one.
        let open = |look: &Look| {
            let last: Last = Rc::default();
            let (held, code) = (last.clone(), code.clone());
            let view = View::new(look.clone(), move |(theme, options): &Look, _: &View<Look>| {
                let editor = theme.code_editor("rust", code.as_str()).options(options.clone());
                held.replace(Some(editor.clone()));
                div().child(editor.el().w(300.).h(200.))
            });
            let mut windows = [ui_with(view.el()), ui_with(div())];
            let (root, editor) = (windows[1].root(), last.borrow().clone().expect("an editor"));
            windows[1].append(root, div().child(editor.el().w(300.).h(200.)));
            editor.focus(&mut windows[0]);
            editor.select(&mut windows[0], CodePlace::new(1, 2)..CodePlace::new(1, 2));
            composed.into_iter().for_each(|text| mark(&mut windows[0], text));
            hear(&mut windows);
            for ui in &mut windows {
                let code = editor.page(ui).view.get().expect("a view");
                ui.scroll_to(code, 30.);
                settle(ui);
            }
            (windows, view)
        };
        // The input itself is not drawn, but a system asks where it is.
        let seen = |ui: &Ui| (all_drawn(ui), ui.focused_input().and_then(|input| ui.bounds(input)));
        let (mut windows, view) = open(&looks[0]);
        let input = windows[0].focused_input();
        for look in &looks {
            view.update(&mut windows[0], |now| *now = look.clone());
            windows[0].prepare();
            hear(&mut windows);
            // Another input would have the input method drop what it composes.
            assert_eq!((windows[0].focused_input(), marked(&windows[0]).as_deref()), (input, composed));
            assert_eq!(seen(&windows[0]), seen(&open(look).0[0]), "{look:?}");
            // The ground there has the first theme still, and so have the letters on it.
            let there = (Theme::light(), CodeOptions { colors: None, ..look.1.clone() });
            assert_eq!(seen(&windows[1]), seen(&open(&there).0[1]), "{look:?}");
        }
    }
}

/// One step of an input method, and then a frame.
fn mark(ui: &mut Ui, text: &str) {
    ui.edit(EditCommand::Mark { text: text.into(), selected: text.len()..text.len() });
    settle(ui);
}

#[test]
fn what_an_input_method_composes_goes_on_while_the_editor_comes_to_other_places_and_leaves_them() {
    let (mut ui, editor) = editor("ab");
    let (dialog, root) = (Slot::default(), ui.root());
    mark(&mut ui, "n");
    ui.append(root, div().slot(&dialog).child(editor.el().w(300.).h(90.)));
    settle(&mut ui);
    mark(&mut ui, "ni");
    let mut window = page(&editor);
    mark(&mut ui, "nih");
    assert_eq!(editor.text(), "nihab");
    ui.remove(dialog.get().expect("a dialog"));
    // The other window gets the focus and loses it, which ends nothing here.
    editor.focus(&mut window);
    settle(&mut window);
    window.blur();
    settle(&mut window);
    mark(&mut ui, "niha");
    ui.edit(EditCommand::Insert("\u{4f60}".into()));
    assert_eq!(editor.text(), "\u{4f60}ab");
}

#[test]
fn what_is_composed_in_one_place_stays_when_the_user_types_in_another_one() {
    let (mut ui, editor) = editor("ab");
    let mut window = page(&editor);
    mark(&mut ui, "ni");
    editor.focus(&mut window);
    insert(&mut window, "x");
    assert_eq!(editor.text(), "nixab");
    mark(&mut window, "h");
    mark(&mut window, "ha");
    assert_eq!(editor.text(), "nixhaab");
    // The one that composed leaves the page, and another place is there still.
    let (dialog, root) = (Slot::default(), window.root());
    window.append(root, div().slot(&dialog).child(editor.el().w(300.).h(90.)));
    settle(&mut window);
    editor.focus(&mut window);
    mark(&mut window, "o");
    window.remove(dialog.get().expect("a dialog"));
    editor.focus(&mut window);
    insert(&mut window, "y");
    assert_eq!(editor.text(), "nixhaoyab");
}

#[test]
fn what_is_composed_stays_as_it_is_when_its_place_goes() {
    let is_composing = |editor: &CodeEditor| editor.0.get().buffer().composing.is_some();
    let (mut ui, editor) = editor("ab");
    let root = ui.root();
    mark(&mut ui, "n");
    // A handler may hold on to what it was called for.
    let held = editor.page(&ui);
    ui.clear_children(root);
    come_back(&mut ui, &editor);
    assert!(!is_composing(&editor));
    drop(held);
    let dialog = Slot::default();
    ui.append(root, div().slot(&dialog).child(editor.el().w(300.).h(90.)));
    settle(&mut ui);
    editor.focus(&mut ui);
    mark(&mut ui, "o");
    ui.remove(dialog.get().expect("a dialog"));
    settle(&mut ui);
    // The place that is there still loses the focus.
    editor.focus(&mut ui);
    settle(&mut ui);
    ui.blur();
    settle(&mut ui);
    assert!(!is_composing(&editor));
}

/// What is marked in the input that has the focus.
fn marked(ui: &Ui) -> Option<String> {
    let input = ui.focused_input()?;
    Some(ui.input_text(input)?[ui.input_marked(input)?].to_string())
}

#[test]
fn what_is_composed_goes_on_while_a_view_here_or_in_another_window_draws_again() {
    for at in [0, 1] {
        let last: Last = Rc::default();
        let held = last.clone();
        let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
            let editor = theme.code_editor("rust", "ab");
            held.replace(Some(editor.clone()));
            div().child(editor.el().w(300.).h(200.))
        });
        let editor = || last.borrow().clone().expect("an editor");
        let mut windows = [ui_with(view.el()), ui_with(div().child(editor().el().w(300.).h(200.)))];
        editor().focus(&mut windows[at]);
        hear(&mut windows);
        mark(&mut windows[at], "n");
        let input = windows[at].focused_input();
        // As after `on_change`, with another look, and back in the first one.
        for theme in [Theme::light(), Theme::dark(), Theme::light(), Theme::dark()] {
            view.update(&mut windows[0], |now| *now = theme);
            hear(&mut windows);
            assert_eq!(marked(&windows[at]).as_deref(), Some("n"), "window {at}");
            // A system drops what is composed when the focus goes to another node.
            assert_eq!(windows[at].focused_input(), input);
            let other = editor().page(&windows[1 - at]).input.get().expect("an input");
            assert_eq!(windows[1 - at].input_marked(other), None, "it is composed in one window alone");
        }
        mark(&mut windows[at], "ni");
        assert_eq!((editor().text().as_str(), marked(&windows[at]).as_deref()), ("niab", Some("ni")));
        windows[at].edit(EditCommand::Unmark);
        hear(&mut windows);
        assert_eq!(windows[at].focused_input(), input);
        mark(&mut windows[at], "x");
        assert_eq!((editor().text().as_str(), marked(&windows[at]).as_deref()), ("nixab", Some("x")));
    }
}

#[test]
fn what_is_composed_is_marked_whole_behind_a_tab_and_past_the_last_letter_that_is_drawn() {
    let long = "\u{e9}".repeat(SHOWN);
    let odd = format!("a{long}");
    for (code, column, place) in [("\tab", 2, 5), (&long, long.len(), SHOWN), (&odd, odd.len(), SHOWN - 1)] {
        let (mut ui, editor) = editor(code);
        editor.select(&mut ui, CodePlace::new(0, column)..CodePlace::new(0, column));
        ui.edit(EditCommand::Mark { text: "\u{4f60}\u{597d}".into(), selected: 0..3 });
        assert_eq!(marked(&ui).as_deref(), Some("\u{4f60}\u{597d}"));
        // The part that the input method works on is selected.
        let input = ui.focused_input().unwrap();
        assert_eq!(
            (ui.input_marked(input), ui.input_selection(input)),
            (Some(place..place + 6), Some(place..place + 3))
        );
        mark(&mut ui, "");
        assert_eq!((editor.text().as_str(), marked(&ui)), (code, None));
    }
}
