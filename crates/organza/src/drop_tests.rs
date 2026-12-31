//! Drag and drop of values between nodes, and of files from the system, on the
//! headless `FakeText` backend. The page is a column: the source is the first
//! 100 by 40 box and the target the second, under it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::text::FakeText;
use crate::*;

type Log = Rc<RefCell<Vec<String>>>;

fn log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

/// A page with `source` above `target`, both 100 by 40, and their ids.
fn lanes(source: El, target: El) -> (Ui, NodeId, NodeId) {
    let (s, t) = (Slot::default(), Slot::default());
    let ui =
        ui_of(div().size_full().flex_col().child(source.w(100.).h(40.).slot(&s)).child(target.w(100.).h(40.).slot(&t)));
    (ui, s.get().expect("source"), t.get().expect("target"))
}

fn down(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseDown { pos });
    ui.prepare();
}

fn move_to(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseMove { pos });
    ui.prepare();
}

fn up(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

fn key(ui: &mut Ui, name: &str) -> bool {
    ui.key(&Key { name: name.into(), ..Default::default() })
}

/// A press on the source, then a move to `to` as a drag: the value is carried.
fn carry(ui: &mut Ui, to: Point) {
    down(ui, Point { x: 10., y: 10. });
    move_to(ui, to);
}

fn over_target() -> Point {
    Point { x: 50., y: 60. }
}

fn counter() -> Rc<RefCell<u32>> {
    Rc::new(RefCell::new(0))
}

#[test]
fn a_move_of_four_pixels_is_still_a_click() {
    let clicks = counter();
    let c = clicks.clone();
    let (mut ui, _, _) = lanes(div().drag_value(1u32).on_click(move |_, _| *c.borrow_mut() += 1), div());
    down(&mut ui, Point { x: 10., y: 10. });
    move_to(&mut ui, Point { x: 14., y: 10. });
    assert_eq!(ui.dragged(), None, "a move of 4 pixels is not a drag");
    up(&mut ui, Point { x: 14., y: 10. });
    assert_eq!(*clicks.borrow(), 1);
}

#[test]
fn a_move_past_four_pixels_starts_a_drag_and_the_release_clicks_nothing() {
    let clicks = counter();
    let c = clicks.clone();
    let (mut ui, source, _) = lanes(div().drag_value(1u32).on_click(move |_, _| *c.borrow_mut() += 1), div());
    down(&mut ui, Point { x: 10., y: 10. });
    move_to(&mut ui, Point { x: 15., y: 10. });
    assert_eq!(ui.dragged(), Some(source));
    up(&mut ui, Point { x: 10., y: 10. });
    assert_eq!(*clicks.borrow(), 0, "back over the source, the release still clicks nothing");
    assert_eq!(ui.dragged(), None);
}

#[test]
fn a_release_over_a_target_runs_its_handler_with_the_value_and_both_points() {
    let got = log();
    let g = got.clone();
    let (mut ui, _, target) = lanes(
        div().drag_value(7u32),
        div().on_drop(move |_, _, v: &u32, e: DropEvent| {
            g.borrow_mut().push(format!("{v} {:?} {:?}", e.pos, e.local));
        }),
    );
    let local = Point { x: 20., y: 20. };
    let pos = Point { x: 20., y: 60. };
    let bounds = ui.bounds(target).unwrap();
    assert_eq!(bounds.y, 40., "the target is the second box");
    carry(&mut ui, pos);
    up(&mut ui, pos);
    assert_eq!(*got.borrow(), [format!("7 {pos:?} {local:?}")]);
}

#[test]
fn a_release_with_no_target_drops_nothing() {
    let got = log();
    let g = got.clone();
    let (mut ui, _, _) =
        lanes(div().drag_value(7u32), div().on_drop(move |_, _, _: &u32, _| g.borrow_mut().push("drop".into())));
    carry(&mut ui, Point { x: 300., y: 300. });
    up(&mut ui, Point { x: 300., y: 300. });
    assert!(got.borrow().is_empty());
    assert_eq!(ui.dragged(), None);
}

#[test]
fn the_target_is_the_nearest_node_with_a_handler_for_the_type() {
    let got = log();
    let (g1, g2) = (got.clone(), got.clone());
    let inner = div().w(50.).h(20.).on_drop(move |_, _, _: &String, _| g1.borrow_mut().push("inner string".into()));
    let target = div().on_drop(move |_, _, _: &u32, _| g2.borrow_mut().push("outer u32".into())).child(inner);
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, Point { x: 10., y: 50. });
    up(&mut ui, Point { x: 10., y: 50. });
    assert_eq!(*got.borrow(), ["outer u32"], "the inner node takes strings, so the u32 passes it over");
}

#[test]
fn a_node_with_a_handler_for_the_type_under_the_pointer_is_the_target() {
    let got = log();
    let g = got.clone();
    let inner = div().w(50.).h(20.).on_drop(move |_, _, _: &u32, _| g.borrow_mut().push("inner".into()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), div().child(inner));
    carry(&mut ui, Point { x: 10., y: 50. });
    up(&mut ui, Point { x: 10., y: 50. });
    assert_eq!(*got.borrow(), ["inner"]);
}

#[test]
fn the_source_can_be_its_own_target() {
    let got = log();
    let g = got.clone();
    let (mut ui, _, _) =
        lanes(div().drag_value(1u32).on_drop(move |_, _, _: &u32, _| g.borrow_mut().push("self".into())), div());
    carry(&mut ui, Point { x: 60., y: 30. });
    up(&mut ui, Point { x: 60., y: 30. });
    assert_eq!(*got.borrow(), ["self"]);
}

#[test]
fn several_handlers_for_one_type_run_in_order_and_each_type_takes_its_own() {
    let got = log();
    let (a, b, c) = (got.clone(), got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("first".into()))
        .on_drop(move |_, _, _: &String, _| c.borrow_mut().push("string".into()))
        .on_drop(move |_, _, _: &u32, _| b.borrow_mut().push("second".into()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["first", "second"]);
}

#[test]
fn on_drop_over_is_called_on_entering_and_on_leaving_only_on_changes() {
    let got = log();
    let g = got.clone();
    let target = div()
        .on_drop(|_, _, _: &u32, _| {})
        .on_drop_over(move |_, _, entered| g.borrow_mut().push(entered.to_string()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    move_to(&mut ui, Point { x: 60., y: 62. });
    move_to(&mut ui, Point { x: 70., y: 65. });
    assert_eq!(*got.borrow(), ["true"], "moves inside the target change nothing");
    move_to(&mut ui, Point { x: 10., y: 10. });
    assert_eq!(*got.borrow(), ["true", "false"]);
    move_to(&mut ui, Point { x: 11., y: 11. });
    assert_eq!(*got.borrow(), ["true", "false"], "still outside: no call");
}

#[test]
fn on_drop_over_false_runs_before_the_drop_handler() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target =
        div().on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into())).on_drop_over(move |_, _, entered| {
            b.borrow_mut().push(format!("over {entered}"));
        });
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["over true", "over false", "drop"]);
}

#[test]
fn a_node_with_only_on_drop_over_is_never_called() {
    let got = log();
    let g = got.clone();
    let (mut ui, _, _) =
        lanes(div().drag_value(1u32), div().on_drop_over(move |_, _, e| g.borrow_mut().push(e.to_string())));
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty());
}

#[test]
fn escape_cancels_the_drag_and_the_release_clicks_nothing() {
    let got = log();
    let (a, b, clicks) = (got.clone(), got.clone(), counter());
    let c = clicks.clone();
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div().drag_value(1u32).on_click(move |_, _| *c.borrow_mut() += 1), target);
    carry(&mut ui, over_target());
    assert!(key(&mut ui, "escape"), "Escape is used by the drag");
    assert_eq!(ui.dragged(), None);
    move_to(&mut ui, over_target());
    up(&mut ui, Point { x: 10., y: 10. });
    assert_eq!(*got.borrow(), ["over true", "over false"], "nothing is dropped after the cancel");
    assert_eq!(*clicks.borrow(), 0);
}

#[test]
fn escape_during_a_drag_does_not_close_an_overlay() {
    let dismissed = counter();
    let d = dismissed.clone();
    let (mut ui, _, _) = lanes(div().drag_value(1u32), div());
    carry(&mut ui, over_target());
    let overlay =
        Overlay { on_dismiss: Some(Box::new(move |_: &mut Ui, _| *d.borrow_mut() += 1)), ..Default::default() };
    let _ = ui.open_overlay(div().absolute().right(0.).top(0.).w(10.).h(10.), overlay);
    ui.prepare();
    assert!(key(&mut ui, "escape"));
    assert_eq!(*dismissed.borrow(), 0, "the drag took the Escape");
    up(&mut ui, over_target());
    assert!(key(&mut ui, "escape"));
    assert_eq!(*dismissed.borrow(), 1, "an Escape without a drag still dismisses");
}

#[test]
fn escape_before_a_drag_starts_is_not_used_by_the_drag() {
    let (mut ui, _, _) = lanes(div().drag_value(1u32), div());
    down(&mut ui, Point { x: 10., y: 10. });
    assert!(!key(&mut ui, "escape"));
    up(&mut ui, Point { x: 10., y: 10. });
}

#[test]
fn leaving_the_window_cancels_the_drag() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    ui.dispatch(Event::MouseExit);
    assert_eq!(ui.dragged(), None);
    assert_eq!(*got.borrow(), ["over true", "over false"]);
    move_to(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["over true", "over false"], "no drop after the pointer left");
}

#[test]
fn removing_the_source_cancels_the_drag() {
    let got = log();
    let a = got.clone();
    let target = div().on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()));
    let (mut ui, source, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    ui.remove(source);
    assert_eq!(ui.dragged(), None);
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty());
}

#[test]
fn removing_the_target_makes_it_no_target_any_more() {
    let got = log();
    let a = got.clone();
    let target = div().on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()));
    let (mut ui, _, target_id) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    ui.remove(target_id);
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty());
}

#[test]
fn a_drop_handler_that_removes_its_node_stops_the_rest_for_that_node() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target = div()
        .on_drop(move |ui, id, _: &u32, _| {
            a.borrow_mut().push("first".into());
            ui.remove(id);
        })
        .on_drop(move |_, _, _: &u32, _| b.borrow_mut().push("second".into()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["first"]);
}

#[test]
fn a_drop_handler_can_remove_the_source() {
    let got = log();
    let (src, a) = (Slot::default(), got.clone());
    let target = div().on_drop({
        let src = src.clone();
        move |ui, _, _: &u32, _| {
            a.borrow_mut().push("drop".into());
            if let Some(id) = src.get() {
                ui.remove(id);
            }
        }
    });
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().drag_value(1u32).w(100.).h(40.).slot(&src))
            .child(target.w(100.).h(40.)),
    );
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["drop"]);
    assert_eq!(ui.dragged(), None);
}

#[test]
fn a_text_selection_inside_a_drag_node_does_not_start_a_drag() {
    let (src, field) = (Slot::default(), Slot::default());
    let source = div().drag_value(1u32).w(100.).h(40.).slot(&src).child(text_input("abc").w(60.).h(30.).slot(&field));
    let mut ui = ui_of(div().size_full().flex_col().child(source));
    let inside = ui.bounds(field.get().unwrap()).unwrap().center();
    down(&mut ui, inside);
    move_to(&mut ui, Point { x: inside.x + 30., y: inside.y });
    assert_eq!(ui.dragged(), None, "the press selects text");
    up(&mut ui, Point { x: inside.x + 30., y: inside.y });
    let outside = Point { x: 90., y: 35. };
    down(&mut ui, outside);
    move_to(&mut ui, Point { x: 95., y: 35. });
    assert_eq!(ui.dragged(), src.get(), "a press outside the input carries the value");
    up(&mut ui, Point { x: 95., y: 35. });
}

#[test]
fn on_drag_and_drag_value_on_one_node_both_work() {
    let steps = log();
    let s = steps.clone();
    let got = log();
    let g = got.clone();
    let source = div().drag_value(1u32).on_drag(move |_, _, e| s.borrow_mut().push(format!("{:?}", e.phase)));
    let target = div().on_drop(move |_, _, _: &u32, _| g.borrow_mut().push("drop".into()));
    let (mut ui, _, _) = lanes(source, target);
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*steps.borrow(), ["Start", "Move", "End"]);
    assert_eq!(*got.borrow(), ["drop"]);
}

#[test]
fn a_drag_runs_no_layout_and_no_encode_by_itself() {
    let (mut ui, _, _) = lanes(div().drag_value(1u32), div().on_drop(|_, _, _: &u32, _| {}).on_drop_over(|_, _, _| {}));
    down(&mut ui, Point { x: 10., y: 10. });
    move_to(&mut ui, Point { x: 10., y: 60. });
    move_to(&mut ui, Point { x: 12., y: 65. });
    assert_eq!(ui.stats().layout_runs, 0);
    assert_eq!(ui.stats().layers_encoded, 0);
    up(&mut ui, Point { x: 12., y: 65. });
}

#[test]
fn the_cursor_is_grabbing_over_the_window_during_a_value_drag() {
    let (mut ui, _, _) = lanes(div().drag_value(1u32), div().cursor(Cursor::Pointer).on_drop(|_, _, _: &u32, _| {}));
    move_to(&mut ui, over_target());
    assert_eq!(ui.cursor(), Cursor::Pointer, "over the target before the drag");
    down(&mut ui, Point { x: 10., y: 10. });
    move_to(&mut ui, over_target());
    assert_eq!(ui.cursor(), Cursor::Grabbing);
    up(&mut ui, over_target());
    assert_eq!(ui.cursor(), Cursor::Pointer);
}

#[test]
fn a_target_under_an_overlay_is_not_a_target() {
    let got = log();
    let g = got.clone();
    let target = div().on_drop(move |_, _, _: &u32, _| g.borrow_mut().push("drop".into()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    let _ = ui.open_overlay(div().absolute().left(0.).top(40.).w(100.).h(40.), Overlay::default());
    ui.prepare();
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty(), "the overlay hides the target");
}

#[test]
fn files_over_and_files_drop_give_the_paths_in_order() {
    let got = log();
    let g = got.clone();
    let target = div().on_drop(move |_, _, files: &Files, e: DropEvent| {
        g.borrow_mut().push(format!("{:?} {:?}", files.0, e.pos));
    });
    let (mut ui, _, _) = lanes(div(), target);
    let paths = [PathBuf::from("/a/one.txt"), PathBuf::from("/a/two.txt")];
    assert!(ui.files_over(over_target(), &paths[..1]));
    assert!(ui.files_drop(over_target(), paths.to_vec()));
    assert_eq!(*got.borrow(), [format!("{:?} {:?}", paths.to_vec(), over_target())]);
}

#[test]
fn files_over_reports_each_change_of_target_and_files_exit_ends_the_hold() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let first =
        div().on_drop(|_, _, _: &Files, _| {}).on_drop_over(move |_, _, e| a.borrow_mut().push(format!("a {e}")));
    let second =
        div().on_drop(|_, _, _: &Files, _| {}).on_drop_over(move |_, _, e| b.borrow_mut().push(format!("b {e}")));
    let (mut ui, _, _) = lanes(first, second);
    let paths = [PathBuf::from("/x")];
    assert!(ui.files_over(Point { x: 10., y: 10. }, &paths));
    assert!(ui.files_over(Point { x: 10., y: 60. }, &paths));
    ui.files_exit();
    assert_eq!(*got.borrow(), ["a true", "a false", "b true", "b false"]);
}

#[test]
fn files_over_a_place_with_no_taker_is_false_and_the_drop_takes_nothing() {
    let (mut ui, _, _) = lanes(div(), div());
    let paths = [PathBuf::from("/x")];
    assert!(!ui.files_over(over_target(), &paths));
    assert!(!ui.files_drop(over_target(), paths.to_vec()));
}

#[test]
fn an_empty_file_list_is_no_files() {
    let got = log();
    let g = got.clone();
    let (mut ui, _, _) = lanes(div(), div().on_drop(move |_, _, _: &Files, _| g.borrow_mut().push("drop".into())));
    assert!(!ui.files_over(over_target(), &[]));
    assert!(!ui.files_drop(over_target(), Vec::new()));
    assert!(got.borrow().is_empty());
}

#[test]
fn files_over_while_a_value_is_dragged_cancels_the_value_drag_first() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let over = got.clone();
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("value drop".into()))
        .on_drop(move |_, _, _: &Files, _| b.borrow_mut().push("files drop".into()))
        .on_drop_over(move |_, _, e| over.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    assert!(ui.files_over(over_target(), &[PathBuf::from("/x")]));
    assert_eq!(ui.dragged(), None, "only files are over the window now");
    up(&mut ui, over_target());
    assert_eq!(
        *got.borrow(),
        ["over true", "over false", "over true"],
        "the value's drag ends, the files take the target"
    );
}

#[test]
fn a_value_is_not_dropped_by_a_release_after_files_took_the_drag() {
    let got = log();
    let a = got.clone();
    let target = div().on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("value drop".into()));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    let _ = ui.files_over(over_target(), &[PathBuf::from("/x")]);
    ui.files_exit();
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty());
}

#[test]
fn a_press_carries_the_nearest_value_above_the_hit() {
    let got = log();
    let g = got.clone();
    let target = div().on_drop(move |_, _, v: &u32, _| g.borrow_mut().push(v.to_string()));
    let inner = div().w(20.).h(20.).drag_value(2u32);
    let (mut ui, _, _) = lanes(div().drag_value(1u32).child(inner), target);
    carry(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["2"], "the press is on the inner value's node");
    down(&mut ui, Point { x: 50., y: 30. });
    move_to(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["2", "1"], "outside the inner node, the outer value is carried");
}

#[test]
fn files_drop_at_the_place_of_files_over_is_false_then_the_drop() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, files: &Files, _| a.borrow_mut().push(format!("drop {}", files.0.len())))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div(), target);
    let paths = [PathBuf::from("/x"), PathBuf::from("/y")];
    assert!(ui.files_over(over_target(), &paths));
    assert!(ui.files_drop(over_target(), paths.to_vec()));
    assert_eq!(*got.borrow(), ["over true", "over false", "drop 2"]);
}

#[test]
fn files_drop_at_another_place_moves_the_target_first() {
    let got = log();
    let (a, b, c) = (got.clone(), got.clone(), got.clone());
    let first =
        div().on_drop(|_, _, _: &Files, _| {}).on_drop_over(move |_, _, e| a.borrow_mut().push(format!("first {e}")));
    let second = div()
        .on_drop(move |_, _, files: &Files, _| c.borrow_mut().push(format!("drop {}", files.0.len())))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("second {e}")));
    let (mut ui, _, _) = lanes(first, second);
    let paths = [PathBuf::from("/x")];
    assert!(ui.files_over(Point { x: 10., y: 10. }, &paths));
    assert!(ui.files_drop(over_target(), paths.to_vec()));
    assert_eq!(*got.borrow(), ["first true", "first false", "second true", "second false", "drop 1"]);
}

#[test]
fn files_drop_while_a_value_is_dragged_cancels_the_value_drag_first() {
    let got = log();
    let (a, b, c) = (got.clone(), got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("value drop".into()))
        .on_drop(move |_, _, files: &Files, _| c.borrow_mut().push(format!("files {}", files.0.len())))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    assert!(ui.files_drop(over_target(), vec![PathBuf::from("/x")]));
    assert_eq!(*got.borrow(), ["over true", "over false", "over true", "over false", "files 1"]);
    up(&mut ui, over_target());
    assert_eq!(got.borrow().len(), 5, "the release drops nothing more");
}

#[test]
fn an_empty_files_drop_ends_the_hold_as_files_exit_does() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, _: &Files, _| a.borrow_mut().push("drop".into()))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div(), target);
    assert!(ui.files_over(over_target(), &[PathBuf::from("/x")]));
    assert!(!ui.files_drop(over_target(), Vec::new()));
    assert_eq!(*got.borrow(), ["over true", "over false"], "the target is left, and nothing is dropped");
    assert!(ui.files_drop(over_target(), vec![PathBuf::from("/x")]));
    assert_eq!(
        *got.borrow(),
        ["over true", "over false", "over true", "over false", "drop"],
        "a later drop starts from no target, so it enters the target again"
    );
}

#[test]
fn closing_an_overlay_that_holds_the_source_cancels_the_drag() {
    let got = log();
    let (a, b) = (got.clone(), got.clone());
    let target = div()
        .on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()))
        .on_drop_over(move |_, _, e| b.borrow_mut().push(format!("over {e}")));
    let (mut ui, _, _) = lanes(div(), target);
    let overlay =
        ui.open_overlay(div().absolute().left(0.).top(0.).w(100.).h(40.).drag_value(1u32), Overlay::default());
    ui.prepare();
    carry(&mut ui, over_target());
    assert_eq!(ui.dragged(), Some(overlay));
    ui.close_overlay(overlay);
    ui.prepare();
    assert_eq!(ui.dragged(), None);
    up(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["over true", "over false"]);
}

#[test]
fn clearing_the_children_that_hold_the_source_cancels_the_drag() {
    let got = log();
    let (parent, src, tgt) = (Slot::default(), Slot::default(), Slot::default());
    let a = got.clone();
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().w(100.).h(40.).slot(&parent).child(div().w(100.).h(40.).drag_value(1u32).slot(&src)))
            .child(div().w(100.).h(40.).slot(&tgt).on_drop(move |_, _, _: &u32, _| a.borrow_mut().push("drop".into()))),
    );
    carry(&mut ui, over_target());
    ui.clear_children(parent.get().unwrap());
    assert_eq!(ui.dragged(), None);
    assert!(!ui.is_live(src.get().unwrap()));
    up(&mut ui, over_target());
    assert!(got.borrow().is_empty());
}

fn over_logger(got: &Log, name: &'static str) -> impl FnMut(&mut Ui, NodeId, bool) + 'static {
    let g = got.clone();
    move |_, _, e| g.borrow_mut().push(format!("{name} {e}"))
}

/// A source above a 100 by 40 scroll view that shows row `a`, with row `b` under it.
fn scrolled_rows(got: &Log) -> Ui {
    let row = |name| {
        div()
            .w(100.)
            .h(40.)
            .on_drop(|_, _, _: &u32, _| {})
            .on_drop(|_, _, _: &Files, _| {})
            .on_drop_over(over_logger(got, name))
    };
    ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().w(100.).h(40.).drag_value(1u32))
            .child(div().w(100.).h(40.).overflow_y_scroll().child(row("a")).child(row("b"))),
    )
}

#[test]
fn a_scroll_during_a_value_drag_moves_the_target_to_what_is_under_the_pointer() {
    let got = log();
    let mut ui = scrolled_rows(&got);
    carry(&mut ui, over_target());
    ui.dispatch(Event::Scroll { pos: over_target(), delta: Point { x: 0., y: 40. } });
    assert_eq!(*got.borrow(), ["a true", "a false", "b true"]);
}

#[test]
fn a_scroll_while_files_are_held_moves_the_target_to_what_is_under_the_pointer() {
    let got = log();
    let mut ui = scrolled_rows(&got);
    assert!(ui.files_over(over_target(), &[PathBuf::from("/x")]));
    ui.dispatch(Event::Scroll { pos: over_target(), delta: Point { x: 0., y: 40. } });
    assert_eq!(*got.borrow(), ["a true", "a false", "b true"]);
}

#[test]
fn a_modal_overlay_opened_during_a_drag_takes_the_target_away_by_the_next_frame() {
    let got = log();
    let target = div().on_drop(|_, _, _: &u32, _| {}).on_drop_over(over_logger(&got, "over"));
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    let _ = ui
        .open_overlay(div().absolute().left(0.).top(40.).w(100.).h(40.), Overlay { modal: true, ..Overlay::default() });
    ui.prepare();
    assert_eq!(*got.borrow(), ["over true", "over false"]);
}

#[test]
fn a_target_rebuilt_under_a_still_pointer_gets_true_by_the_next_frame() {
    let got = log();
    let (page, old) = (Slot::default(), Slot::default());
    let target = |name| div().w(100.).h(40.).on_drop(|_, _, _: &u32, _| {}).on_drop_over(over_logger(&got, name));
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .slot(&page)
            .child(div().w(100.).h(40.).drag_value(1u32))
            .child(target("old").slot(&old)),
    );
    carry(&mut ui, over_target());
    ui.remove(old.get().unwrap());
    ui.insert(page.get().unwrap(), 1, target("new"));
    ui.prepare();
    assert_eq!(*got.borrow(), ["old true", "new true"]);
}

#[test]
fn a_handler_that_removes_the_source_on_entering_still_gets_false() {
    let got = log();
    let g = got.clone();
    let src = Slot::default();
    let target = div().on_drop(|_, _, _: &u32, _| {}).on_drop_over({
        let src = src.clone();
        move |ui, _, e| {
            g.borrow_mut().push(e.to_string());
            if e {
                ui.remove(src.get().unwrap());
            }
        }
    });
    let (mut ui, _, _) = lanes(div().drag_value(1u32).slot(&src), target);
    carry(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["true", "false"]);
}

#[test]
fn a_handler_that_presses_escape_on_entering_still_gets_false() {
    let got = log();
    let g = got.clone();
    let target = div().on_drop(|_, _, _: &u32, _| {}).on_drop_over(move |ui, _, e| {
        g.borrow_mut().push(e.to_string());
        if e {
            key(ui, "escape");
        }
    });
    let (mut ui, _, _) = lanes(div().drag_value(1u32), target);
    carry(&mut ui, over_target());
    assert_eq!(*got.borrow(), ["true", "false"]);
    assert_eq!(ui.dragged(), None);
}

#[test]
fn files_drop_is_true_only_when_a_handler_took_the_files() {
    let target = div().on_drop(|_, _, _: &Files, _| {}).on_drop_over(|ui, id, e| {
        if e {
            ui.remove(id);
        }
    });
    let (mut ui, _, target_id) = lanes(div(), target);
    let paths = vec![PathBuf::from("/x")];
    assert!(!ui.files_over(over_target(), &paths), "the target removed itself");
    assert!(!ui.is_live(target_id));
    assert!(!ui.files_drop(over_target(), paths));
}

fn outside() -> Point {
    Point { x: 900., y: 60. }
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

/// A page whose source goes out as `files`, and what its target heard. The platform drags files out.
fn outgoing(files: &'static [&'static str]) -> (Ui, NodeId, Log) {
    let got = log();
    let (asked, dropped, foreign, over, steps) = (got.clone(), got.clone(), got.clone(), got.clone(), got.clone());
    let source = div()
        .drag_value(7u32)
        .on_drag_out(move |ui, _| {
            asked.borrow_mut().push("asked".into());
            ui.drag_files_out(paths(files));
        })
        .on_drag(move |_, _, drag| {
            if drag.phase == DragPhase::End {
                steps.borrow_mut().push("end".into());
            }
        });
    let target = div()
        .on_drop(move |_, _, value: &u32, _| dropped.borrow_mut().push(format!("value {value}")))
        .on_drop(move |_, _, files: &Files, _| foreign.borrow_mut().push(format!("{} files", files.0.len())))
        .on_drop_over(move |_, _, is| over.borrow_mut().push(format!("over {is}")));
    let (mut ui, source, _) = lanes(source, target);
    ui.set_drags_out(true);
    (ui, source, got)
}

fn heard(got: &Log) -> Vec<String> {
    got.take()
}

#[test]
fn a_drag_that_leaves_the_window_goes_on_as_files() {
    for leaves_by_a_move in [true, false] {
        let (mut ui, source, got) = outgoing(&["/a", "/b"]);
        carry(&mut ui, over_target());
        assert_eq!(heard(&got), ["over true"]);
        assert!(ui.can_drag_out());
        assert_eq!(ui.take_files_out(), None);
        if leaves_by_a_move {
            move_to(&mut ui, outside());
            move_to(&mut ui, Point { x: 950., y: 60. });
        } else {
            ui.dispatch(Event::MouseExit);
        }
        assert_eq!(heard(&got), ["over false", "asked"], "it is asked once");
        assert!(!ui.can_drag_out());
        assert_eq!(ui.take_files_out(), Some(paths(&["/a", "/b"])));
        assert_eq!(ui.take_files_out(), None);
        assert_eq!(ui.dragged(), Some(source));
        ui.files_out_ended();
        assert_eq!((ui.dragged(), heard(&got)), (None, vec!["end".into()]));
        ui.files_out_ended();
        up(&mut ui, over_target());
        assert!(heard(&got).is_empty());
    }
}

#[test]
fn files_that_come_back_are_the_value_again() {
    let (mut ui, source, got) = outgoing(&["/a"]);
    carry(&mut ui, over_target());
    move_to(&mut ui, outside());
    ui.take_files_out();
    heard(&got);
    let files = paths(&["/a"]);
    assert!(!ui.files_over(Point { x: 10., y: 10. }, &files), "nothing there takes it");
    assert!(ui.files_over(over_target(), &files));
    assert_eq!(ui.pointer(), Some(over_target()));
    ui.files_exit();
    assert_eq!(ui.pointer(), None);
    ui.refresh_target();
    assert_eq!(heard(&got), ["over true", "over false"]);
    assert_eq!(ui.dragged(), Some(source));
    move_to(&mut ui, over_target());
    ui.dispatch(Event::MouseExit);
    assert!(heard(&got).is_empty(), "events from before the system had the pointer say nothing");
    assert!(ui.files_over(over_target(), &files));
    assert!(ui.files_drop(over_target(), files.clone()));
    assert_eq!(heard(&got), ["over true", "over false", "value 7", "end"]);
    ui.files_out_ended();
    assert!(heard(&got).is_empty());
    assert_eq!(ui.dragged(), None);
    assert!(ui.files_drop(over_target(), files));
    assert_eq!(heard(&got), ["over true", "over false", "1 files"], "later ones are of another application");
}

#[test]
fn a_drag_that_went_out_clicks_nothing_and_the_next_press_does() {
    let clicks = counter();
    let c = clicks.clone();
    let source = div().drag_value(1u32).on_click(move |_, _| *c.borrow_mut() += 1);
    let (mut ui, _, _) = lanes(
        source.on_drag_out(|ui, _| {
            ui.drag_files_out(paths(&["/a"]));
        }),
        div(),
    );
    ui.set_drags_out(true);
    let at = Point { x: 10., y: 10. };
    carry(&mut ui, outside());
    ui.take_files_out();
    assert!(!ui.files_drop(at, paths(&["/a"])));
    ui.files_out_ended();
    up(&mut ui, at);
    assert_eq!(*clicks.borrow(), 0);
    down(&mut ui, at);
    up(&mut ui, at);
    assert_eq!(*clicks.borrow(), 1);
}

#[test]
fn the_page_may_say_later_which_files_go_out() {
    let (mut ui, _, got) = outgoing(&[]);
    let files = || paths(&["/a"]);
    assert!(!ui.drag_files_out(files()), "nothing is dragged");
    carry(&mut ui, over_target());
    assert!(!ui.drag_files_out(files()), "it is over the window");
    move_to(&mut ui, outside());
    assert_eq!(ui.take_files_out(), None);
    assert!(ui.drag_files_out(files()));
    move_to(&mut ui, over_target());
    assert_eq!(ui.take_files_out(), None, "it came back before");
    assert!(ui.can_drag_out());
    move_to(&mut ui, outside());
    assert!(ui.drag_files_out(files()));
    up(&mut ui, outside());
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, None), "it was let go before");
    assert_eq!(heard(&got).iter().filter(|word| *word == "asked").count(), 2);
}

#[test]
fn a_drag_without_files_waits_outside_and_comes_back() {
    let (mut ui, source, got) = outgoing(&[]);
    carry(&mut ui, over_target());
    ui.dispatch(Event::MouseExit);
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, Some(source)));
    move_to(&mut ui, over_target());
    up(&mut ui, over_target());
    assert_eq!(heard(&got), ["over true", "over false", "asked", "over true", "end", "over false", "value 7"]);
}

#[test]
fn a_press_on_what_can_go_out_is_told_before() {
    let (mut ui, _, _) = outgoing(&["/a"]);
    assert!(ui.can_drag_out_from(Point { x: 10., y: 10. }));
    assert!(!ui.can_drag_out_from(over_target()));
    assert!(!ui.can_drag_out_from(outside()));
    ui.set_drags_out(false);
    assert!(!ui.can_drag_out_from(Point { x: 10., y: 10. }));
}

#[test]
fn a_fast_pointer_takes_files_out_with_its_first_move() {
    let (mut ui, source, got) = outgoing(&["/a"]);
    down(&mut ui, Point { x: 10., y: 10. });
    ui.dispatch(Event::MouseExit);
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, None), "nothing says how far it moved");
    move_to(&mut ui, outside());
    assert_eq!((ui.take_files_out(), ui.dragged()), (Some(paths(&["/a"])), Some(source)));
    ui.files_out_ended();
    assert_eq!(heard(&got), ["asked", "end"]);

    down(&mut ui, Point { x: 10., y: 10. });
    ui.dispatch(Event::MouseExit);
    up(&mut ui, outside());
    move_to(&mut ui, over_target());
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, None), "the button is up");
}

#[test]
fn escape_ends_a_drag_outside_until_the_system_has_it() {
    let (mut ui, source, _) = outgoing(&["/a"]);
    carry(&mut ui, outside());
    assert!(key(&mut ui, "escape"));
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, None));
    up(&mut ui, outside());
    carry(&mut ui, outside());
    ui.take_files_out();
    assert!(!key(&mut ui, "escape"), "the system hears it");
    assert_eq!(ui.dragged(), Some(source));
}

#[test]
fn what_the_system_drags_stays_the_value_when_its_source_is_gone() {
    let (mut ui, source, got) = outgoing(&["/a"]);
    carry(&mut ui, outside());
    ui.take_files_out();
    ui.remove(source);
    ui.prepare();
    heard(&got);
    assert_eq!(ui.dragged(), None);
    let top = Point { x: 50., y: 10. };
    assert!(ui.files_drop(top, paths(&["/a"])));
    assert_eq!(heard(&got), ["over true", "over false", "value 7"], "not files of another application");
}

#[test]
fn a_platform_that_drags_nothing_out_ends_the_drag_as_it_leaves() {
    let (mut ui, _, got) = outgoing(&["/a"]);
    ui.set_drags_out(false);
    carry(&mut ui, over_target());
    assert!(!ui.can_drag_out());
    ui.dispatch(Event::MouseExit);
    assert_eq!((ui.take_files_out(), ui.dragged()), (None, None));
    assert_eq!(heard(&got), ["over true", "over false", "end"]);
}

#[test]
fn a_source_that_goes_as_it_is_asked_ends_the_drag() {
    let (mut ui, source, _) = lanes(
        div().drag_value(1u32).on_drag_out(|ui, id| {
            ui.remove(id);
            assert!(!ui.drag_files_out(paths(&["/a"])));
        }),
        div(),
    );
    ui.set_drags_out(true);
    carry(&mut ui, outside());
    assert_eq!((ui.dragged(), ui.take_files_out(), ui.is_live(source)), (None, None, false));
}
