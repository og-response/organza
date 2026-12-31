use organza::{Event, KeyModifiers, NodeId, Point, View, point};

use super::*;
use crate::test_support::*;

/// Twenty lines, of which the third and the last differ.
fn texts() -> [String; 2] {
    let line = |i: usize| format!("let line_{i} = {i};\n");
    let before: String = (1..=20).map(line).collect();
    let after =
        before.replace("let line_3 = 3;\n", "let line_3 = 33;\nnew();\n").replace("line_20 = 20", "line_20 = 0");
    [before, after]
}

fn options() -> DiffOptions {
    DiffOptions { context: 1, ..DiffOptions::default() }
}

fn window(options: DiffOptions, [before, after]: [String; 2]) -> (Ui, Diff) {
    let diff = Theme::light().diff("rust", before, after).options(options);
    let mut ui = ui_with(diff.el().w(390.).h(280.));
    // The rows come with the first layout, and are laid out themselves in the next frame.
    ui.prepare();
    (ui, diff)
}

/// The numbers with the sign, and the text, of each row in view at `side`.
fn seen(ui: &Ui, diff: &Diff, side: usize) -> Vec<String> {
    let page = diff.page();
    let grids = page.sides[side].grids.borrow();
    let grids = grids.as_ref().expect("on the page");
    let count = diff.0.with_plan(|plan| plan.rows.len());
    let text = |id: NodeId| ui.text(id).unwrap_or_default().to_string();
    let row = |row| Some((grids.numbers.cell(row)?.node, grids.lines.cell(row)?.node));
    (0..count).filter_map(row).map(|(numbers, line)| format!("{}|{}", text(numbers), text(line))).collect()
}

fn node(diff: &Diff, side: usize, row: usize) -> NodeId {
    diff.page().sides[side].grids.borrow().as_ref().unwrap().lines.cell(row).expect("in view").node
}

fn number(diff: &Diff, side: usize, row: usize) -> NodeId {
    diff.page().sides[side].grids.borrow().as_ref().unwrap().numbers.cell(row).expect("in view").node
}

fn rows_of(diff: &Diff) -> usize {
    diff.0.with_plan(|plan| plan.rows.len())
}

fn chosen(diff: &Diff) -> Option<(usize, usize)> {
    diff.0.selection.get().map(|selection| (selection.anchor, selection.head))
}

fn hold(ui: &mut Ui, name: &str, change: impl FnOnce(&mut Key)) -> bool {
    let mut key = Key { name: name.into(), ..Key::default() };
    change(&mut key);
    let used = ui.key(&key);
    ui.prepare();
    used
}

#[test]
fn removed_lines_are_above_the_added_ones_with_a_part_of_what_is_around_them() {
    let (ui, diff) = window(options(), texts());
    let want = [
        " 1  1  |let line_1 = 1;",
        " 2  2  |let line_2 = 2;",
        " 3    -|let line_3 = 3;",
        "    3 +|let line_3 = 33;",
        "    4 +|new();",
        " 4  5  |let line_4 = 4;",
        "|… 14 unchanged lines",
        "19 20  |let line_19 = 19;",
        "20    -|let line_20 = 20;",
        "   21 +|let line_20 = 0;",
    ];
    assert_eq!(seen(&ui, &diff, 0), want);
    assert_eq!(diff.changed_lines(), (2, 3));
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
}

#[test]
fn two_texts_side_by_side_leave_room_where_the_other_has_a_line() {
    let (ui, diff) = window(DiffOptions { side_by_side: true, ..options() }, texts());
    let (left, right) = (seen(&ui, &diff, 0), seen(&ui, &diff, 1));
    assert_eq!(left[2..6], [" 3 -|let line_3 = 3;", "    |", " 4  |let line_4 = 4;", "|… 14 unchanged lines"]);
    assert_eq!(right[2..6], [" 3 +|let line_3 = 33;", " 4 +|new();", " 5  |let line_4 = 4;", "|"]);
    let tops = |side| (0..8).map(|row| ui.bounds(node(&diff, side, row)).unwrap().y).collect::<Vec<_>>();
    assert_eq!((rows_of(&diff), tops(0)), (8, tops(1)));
}

#[test]
fn lines_without_numbers_keep_their_signs() {
    let (ui, diff) = window(DiffOptions { line_numbers: false, ..options() }, ["a\nb\n".into(), "a\nc\n".into()]);
    assert_eq!(seen(&ui, &diff, 0), [" |a", "-|b", "+|c"]);
}

#[test]
fn a_screen_reader_hears_what_became_of_a_line() {
    let said = |options| {
        let (ui, _diff) = window(options, texts());
        let rows = ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem);
        rows.map(|n| n.label).collect::<Vec<String>>()
    };
    let one = said(options());
    assert_eq!(one[1..5], ["let line_2 = 2;", "Removed: let line_3 = 3;", "Added: let line_3 = 33;", "Added: new();"]);
    let two = said(DiffOptions { side_by_side: true, ..options() });
    // The room beside a line is not told, and the hidden lines are told once.
    assert_eq!(two.iter().filter(|line| line.is_empty()).count(), 0);
    assert_eq!(two.iter().filter(|line| line.contains("unchanged")).count(), 1);
}

#[test]
fn a_press_on_hidden_lines_shows_them() {
    let (mut ui, diff) = window(options(), texts());
    click_on(&mut ui, node(&diff, 0, 6));
    assert_eq!(rows_of(&diff), 23);
    assert_eq!(seen(&ui, &diff, 0)[5..7], [" 4  5  |let line_4 = 4;", " 5  6  |let line_5 = 5;"]);
    assert_eq!(chosen(&diff), None);
    // The same with the keyboard, which goes on from the first of them.
    let (mut ui, diff) = window(options(), texts());
    tab(&mut ui);
    (0..7).for_each(|_| assert!(key(&mut ui, "down")));
    assert!(key(&mut ui, "enter"));
    assert_eq!((rows_of(&diff), chosen(&diff)), (23, Some((6, 6))));
    assert!(!key(&mut ui, "enter"), "a line has nothing to show");
}

#[test]
fn a_part_that_did_not_change_is_folded_when_that_hides_two_lines_at_least() {
    let blocks = |len: usize| {
        vec![
            Block { lines: [0..1, 0..0], is_same: false },
            Block { lines: [1..1 + len, 0..len], is_same: true },
            Block { lines: [1 + len..2 + len, len..len], is_same: false },
        ]
    };
    let folds = |len, context| {
        let rows = rows(&blocks(len), &DiffOptions { context, ..DiffOptions::default() }, &BTreeSet::new());
        let fold = rows.iter().find_map(|row| if let Kind::Fold(count) = row.kind { Some(count) } else { None });
        assert_eq!(rows.len(), 2 + len - fold.map_or(0, |count| count - 1));
        fold
    };
    assert_eq!([folds(7, 3), folds(8, 3), folds(2, 0), folds(1, 0)], [None, Some(2), Some(2), None]);
    assert_eq!(folds(1000, usize::MAX), None);
}

#[test]
fn the_keys_move_the_selection_and_copy_it() {
    let (mut ui, diff) = window(options(), texts());
    tab(&mut ui);
    assert!(!hold(&mut ui, "c", |key| key.command = true), "nothing is selected");
    assert!(key(&mut ui, "down") && key(&mut ui, "down"));
    assert!(hold(&mut ui, "down", |key| key.shift = true) && hold(&mut ui, "down", |key| key.shift = true));
    assert_eq!(chosen(&diff), Some((1, 3)));
    assert_eq!(diff.selected_text(), "let line_2 = 2;\nlet line_3 = 3;\nlet line_3 = 33;");
    assert!(hold(&mut ui, "c", |key| key.command = true));
    assert!(key(&mut ui, "end"));
    assert_eq!(chosen(&diff), Some((9, 9)));
    // Hidden lines within the selection are copied too.
    assert!(hold(&mut ui, "a", |key| key.command = true));
    assert_eq!(diff.selected_text().lines().count(), 23);
    assert!(key(&mut ui, "escape"));
    assert_eq!((chosen(&diff), diff.selected_text().as_str()), (None, ""));
}

#[test]
fn a_press_selects_a_line_and_with_shift_all_up_to_there() {
    let (mut ui, diff) = window(DiffOptions { side_by_side: true, ..options() }, texts());
    click_on(&mut ui, node(&diff, 1, 1));
    ui.set_modifiers(KeyModifiers { shift: true, ..KeyModifiers::default() });
    click_on(&mut ui, node(&diff, 1, 3));
    ui.set_modifiers(KeyModifiers::default());
    assert_eq!((chosen(&diff), ui.focused()), (Some((1, 3)), Some(widget(&ui))));
    assert_eq!(diff.selected_text(), "let line_2 = 2;\nlet line_3 = 33;\nnew();");
    // Left is the other text, in which one of these rows is empty.
    assert!(key(&mut ui, "left"));
    assert_eq!(diff.selected_text(), "let line_2 = 2;\nlet line_3 = 3;");
}

#[test]
fn a_drag_over_the_numbers_selects_and_scrolls_past_the_edge() {
    let (before, after) = ((0..200).map(|i| format!("{i}\n")).collect::<String>(), String::new());
    let (mut ui, diff) = window(options(), [before, after]);
    let (from, to) = (centre(&ui, number(&diff, 0, 2)), centre(&ui, number(&diff, 0, 5)));
    press(&mut ui, from);
    move_to(&mut ui, to);
    assert_eq!(chosen(&diff), Some((2, 5)));
    move_to(&mut ui, point(to.x, 295.));
    let last = chosen(&diff).unwrap().1;
    let mut now = std::time::Instant::now();
    for _ in 0..5 {
        now += SCROLLS;
        ui.advance_to(now);
        ui.prepare();
    }
    assert!(chosen(&diff).unwrap().1 > last, "it goes on while the pointer rests there");
    release(&mut ui, Point { x: to.x, y: 295. });
    assert_eq!(ui.next_wake(), None);
}

#[test]
fn the_changes_are_gone_through_in_both_directions() {
    let (mut ui, diff) = window(options(), texts());
    let mut go = |forward: bool| {
        let went = if forward { diff.next_change(&mut ui) } else { diff.previous_change(&mut ui) };
        ui.prepare();
        (went, chosen(&diff).unwrap().1)
    };
    assert_eq!([go(true), go(true), go(true)], [(true, 2), (true, 8), (false, 8)]);
    assert_eq!([go(false), go(false)], [(true, 2), (false, 2)]);
    tab(&mut ui);
    assert!(hold(&mut ui, "down", |key| key.option = true));
    assert_eq!(chosen(&diff), Some((8, 8)));
}

#[test]
fn all_parts_scroll_together() {
    let long = |word: &str| (0..100).map(|i| format!("{word} {i} {}\n", "x".repeat(80))).collect::<String>();
    let (mut ui, diff) = window(DiffOptions { side_by_side: true, ..options() }, [long("a"), long("b")]);
    let page = diff.page();
    let [left, right] = &page.sides;
    let views = [&left.view, &right.view].map(|slot| slot.get().unwrap());
    let gutters = [&left.gutter, &right.gutter].map(|slot| slot.get().unwrap());
    let at = centre(&ui, views[1]);
    ui.dispatch(Event::Scroll { pos: at, delta: point(60., 200.) });
    ui.prepare();
    ui.prepare();
    for view in views {
        assert_eq!((ui.scroll_x(view), ui.scroll_y(view)), (Some(60.), Some(200.)));
    }
    assert_eq!(gutters.map(|gutter| ui.scroll_y(gutter)), [Some(200.); 2]);
    assert_eq!(seen(&ui, &diff, 0)[0].split('|').next(), Some(" 10 -"), "the numbers are those of the lines");
}

#[test]
fn how_lines_end_makes_no_difference_and_an_empty_text_has_no_line() {
    let changed = |before: &str, after: &str| Theme::light().diff("", before, after).changed_lines();
    assert_eq!(changed("a\r\nb\r\n", "a\nb"), (0, 0));
    assert_eq!([changed("", ""), changed("", "a\n"), changed("\n", "")], [(0, 0), (0, 1), (1, 0)]);
    let (mut ui, diff) = window(options(), [String::new(), String::new()]);
    tab(&mut ui);
    assert!(!key(&mut ui, "down") && !diff.next_change(&mut ui));
    assert!(seen(&ui, &diff, 0).is_empty());
}

#[test]
fn other_texts_are_compared_and_the_same_ones_change_nothing() {
    let (mut ui, diff) = window(options(), texts());
    click_on(&mut ui, node(&diff, 0, 6));
    let [before, after] = texts();
    diff.set(&mut ui, before, after);
    ui.prepare();
    assert_eq!(rows_of(&diff), 23, "what was opened stays open");
    diff.set(&mut ui, "a\nb", "a\nc");
    ui.prepare();
    ui.prepare();
    assert_eq!(seen(&ui, &diff, 0), [" 1  1  |a", " 2    -|b", "    2 +|c"]);
}

#[test]
fn of_two_diffs_that_take_turns_in_one_place_each_keeps_its_lines_and_its_selection() {
    let [ada, bob] = [("a", "b"), ("c", "d")].map(|(before, after)| Theme::light().diff("", before, after));
    let shown = [ada.clone(), bob.clone()];
    let view = View::new(0, move |at: &usize, _: &View<usize>| div().size_full().child(shown[*at].el().h(200.)));
    let mut ui = ui_with(div().size_full().child(view.el()));
    let turn = |ui: &mut Ui, at: usize| {
        view.update(ui, |now| *now = at);
        ui.prepare();
        ui.prepare();
    };
    assert!(ada.next_change(&mut ui));
    turn(&mut ui, 1);
    assert_eq!((seen(&ui, &bob, 0), chosen(&bob)), (vec![" 1    -|c".to_string(), "    1 +|d".to_string()], None));
    assert!(!ada.previous_change(&mut ui));
    assert_eq!(chosen(&bob), None, "one that does not show leaves the other alone");
    turn(&mut ui, 0);
    assert_eq!((seen(&ui, &ada, 0)[0].as_str(), chosen(&ada)), (" 1    -|a", Some((0, 0))));
    bob.set(&mut ui, "e", "f");
    turn(&mut ui, 1);
    assert_eq!(seen(&ui, &bob, 0)[0], " 1    -|e");
}

#[test]
fn it_may_leave_the_page_and_come_back() {
    let (mut ui, diff) = window(options(), texts());
    click_on(&mut ui, node(&diff, 0, 6));
    let (before, root) = (seen(&ui, &diff, 0), ui.root());
    ui.clear_children(root);
    ui.prepare();
    ui.append(root, diff.el().w(390.).h(280.));
    ui.prepare();
    ui.prepare();
    assert_eq!((seen(&ui, &diff, 0), rows_of(&diff)), (before, 23));
}

#[test]
fn one_that_a_view_makes_anew_goes_on_with_what_the_user_did_and_answers_to_the_new_handle() {
    let last = Rc::new(RefCell::new(None));
    let held = last.clone();
    let view = View::new(0, move |_: &i32, _: &View<i32>| {
        let [before, after] = texts();
        let diff = Theme::light().diff("rust", before, after).options(options());
        held.replace(Some(diff.clone()));
        div().size_full().child(diff.el().w(390.).h(280.))
    });
    let mut ui = ui_with(view.el());
    ui.prepare();
    let diff = || last.borrow().clone().unwrap();
    click_on(&mut ui, node(&diff(), 0, 6));
    assert!(diff().next_change(&mut ui));
    let now = (rows_of(&diff()), chosen(&diff()));
    view.update(&mut ui, |n| *n += 1);
    ui.prepare();
    assert_eq!((rows_of(&diff()), chosen(&diff())), now);
    assert!(diff().next_change(&mut ui));
    ui.prepare();
    assert!(ui.access(node(&diff(), 0, chosen(&diff()).unwrap().0)).unwrap().selected);
}

#[test]
fn it_goes_on_when_the_page_is_drawn_again() {
    let draw = |state: &(bool, &'static str), _: &View<(bool, &'static str)>| {
        let theme = if state.0 { Theme::dark() } else { Theme::light() };
        div().size_full().child(theme.diff("", "a\nb\nc", state.1).el().h(200.))
    };
    let view = View::new((false, "a\nx\nc"), draw);
    let mut ui = ui_with(view.el());
    ui.prepare();
    tab(&mut ui);
    let root = ui.focused().unwrap();
    key(&mut ui, "down");
    view.update(&mut ui, |state| state.0 = true);
    ui.prepare();
    assert_eq!(ui.focused(), Some(root));
    let chosen = |ui: &Ui| ui.access_tree().iter().filter(|n| n.selected).map(|n| n.label.clone()).collect::<Vec<_>>();
    assert_eq!(ui.paint(root).unwrap().bg, Theme::dark().surface);
    view.update(&mut ui, |state| state.1 = "a\nb\nc");
    ui.prepare();
    ui.prepare();
    let rows: Vec<String> =
        ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).map(|n| n.label).collect();
    assert_eq!(rows, ["… 3 unchanged lines"]);
    assert!(chosen(&ui).is_empty());
}

#[test]
fn one_that_a_view_makes_anew_answers_to_the_handle_of_an_earlier_draw() {
    let made = Rc::new(RefCell::new(Vec::new()));
    let held = made.clone();
    let view = View::new(0, move |_: &i32, _: &View<i32>| {
        let [before, after] = texts();
        let diff = Theme::light().diff("rust", before, after).options(options());
        held.borrow_mut().push(diff.clone());
        div().size_full().child(diff.el().w(390.).h(280.))
    });
    let mut ui = ui_with(view.el());
    ui.prepare();
    let first = made.borrow()[0].clone();
    let mut seen = Vec::new();
    for _ in 0..3 {
        first.next_change(&mut ui);
        ui.prepare();
        seen.push(ui.access_tree().iter().find(|n| n.selected).map(|n| n.label.clone()));
        view.update(&mut ui, |n| *n += 1);
        ui.prepare();
    }
    assert!(seen.iter().all(Option::is_some) && seen[0] != seen[1], "{seen:?}");
    let last = made.borrow().last().unwrap().clone();
    assert!(chosen(&last).is_some() && first.previous_change(&mut ui));
    assert_eq!(chosen(&first), None, "it is the last one that is shown");
}

#[test]
fn one_that_a_view_makes_once_and_draws_again_leaves_the_one_in_its_place_alone() {
    let diffs: Rc<[std::cell::OnceCell<Diff>; 2]> = Rc::default();
    let made = diffs.clone();
    let view = View::new(0, move |&at: &usize, _: &View<usize>| {
        let [before, after] = texts();
        let diff = made[at].get_or_init(|| Theme::light().diff("rust", before, after).options(options()));
        div().size_full().child(diff.el().w(390.).h(280.))
    });
    let mut ui = ui_with(view.el());
    for at in [0, 1, 1] {
        view.update(&mut ui, |now| *now = at);
        ui.prepare();
    }
    let [first, second] = [0, 1].map(|at| diffs[at].get().expect("a diff").clone());
    first.next_change(&mut ui);
    assert!(chosen(&first).is_some() && chosen(&second).is_none());
}
