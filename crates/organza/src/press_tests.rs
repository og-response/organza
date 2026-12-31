//! Presses of the pointer buttons: which button, how many times in a row, with
//! which modifier keys, where, and which node's `on_press` gets them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::text::FakeText;
use crate::*;

type Log<T> = Rc<RefCell<Vec<T>>>;

fn ui_with(el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().size_full().child(el));
    ui.prepare();
    ui
}

fn press(ui: &mut Ui, button: PointerButton, x: f32, y: f32) -> bool {
    let reacted = ui.dispatch(Event::ButtonDown { pos: point(x, y), button });
    ui.prepare();
    reacted
}

/// A handler that writes down each press and answers `used`.
fn recorder(log: &Log<PressEvent>, used: bool) -> impl FnMut(&mut Ui, NodeId, PressEvent) -> bool + 'static {
    let log = log.clone();
    move |_, _, press| {
        log.borrow_mut().push(press);
        used
    }
}

/// A box of 100 by 50 at (20, 10).
fn target() -> El {
    div().absolute().left(20.).top(10.).w(100.).h(50.)
}

#[test]
fn a_press_tells_the_button_the_modifiers_and_where_it_is() {
    let log = Log::default();
    let mut ui = ui_with(target().on_press(recorder(&log, true)));
    let shift = KeyModifiers { shift: true, ..Default::default() };
    ui.set_modifiers(shift);
    assert!(press(&mut ui, PointerButton::Secondary, 30., 25.));
    let want = PressEvent {
        button: PointerButton::Secondary,
        count: 1,
        modifiers: shift,
        pos: point(30., 25.),
        local: point(10., 15.),
    };
    assert_eq!(*log.borrow(), [want]);
}

#[test]
fn any_press_is_heard_first_and_also_when_a_handler_below_uses_it() {
    let log: Log<(&str, Point)> = Log::default();
    let note = |name: &'static str| {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId, press: PressEvent| log.borrow_mut().push((name, press.local))
    };
    let used = note("used");
    let child = div().w(40.).h(20.).on_press(move |ui, id, press| {
        used(ui, id, press);
        true
    });
    let mut ui = ui_with(target().on_any_press(note("first")).on_any_press(note("second")).child(child));
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        press(&mut ui, button, 30., 25.);
        let at = point(10., 15.);
        assert_eq!(log.take(), [("first", at), ("second", at), ("used", at)]);
    }
    press(&mut ui, PointerButton::Primary, 300., 200.);
    assert!(log.borrow().is_empty());
}

#[test]
fn a_handler_of_any_press_may_remove_what_was_pressed() {
    let log = Log::default();
    let child = div().w(40.).h(20.).on_any_press(|ui, id, _| ui.remove(id)).on_press(recorder(&log, true));
    let mut ui = ui_with(target().on_press(recorder(&log, true)).child(child));
    press(&mut ui, PointerButton::Primary, 30., 25.);
    assert!(log.borrow().is_empty(), "the press was on a node that is gone");
}

#[test]
fn mouse_down_is_a_press_of_the_primary_button() {
    let log = Log::default();
    let mut ui = ui_with(target().on_press(recorder(&log, true)));
    ui.dispatch(Event::MouseDown { pos: point(30., 25.) });
    assert_eq!(log.borrow()[0].button, PointerButton::Primary);
}

#[test]
fn presses_count_up_to_three_and_start_again_for_another_button_place_or_time() {
    use PointerButton::{Primary, Secondary};
    let log = Log::default();
    let mut ui = ui_with(target().on_press(recorder(&log, true)));
    let start = ui.now;
    for (button, x, ms) in [
        (Primary, 30., 0),
        (Primary, 31., 100),
        (Primary, 32., 200),
        (Primary, 33., 300),
        (Secondary, 33., 400),
        (Primary, 33., 500),
        (Primary, 60., 600),
        (Primary, 60., 1200),
    ] {
        ui.advance_to(start + Duration::from_millis(ms));
        press(&mut ui, button, x, 25.);
    }
    let counts: Vec<u32> = log.borrow().iter().map(|p| p.count).collect();
    assert_eq!(counts, [1, 2, 3, 3, 1, 1, 1, 1]);
}

#[test]
fn a_press_goes_up_the_tree_until_a_handler_uses_it() {
    for (used, outer_presses) in [(false, 1), (true, 0)] {
        let (inner, outer) = (Log::default(), Log::default());
        let child = div().w(40.).h(20.).on_press(recorder(&inner, used));
        let mut ui = ui_with(target().on_press(recorder(&outer, true)).child(child));
        press(&mut ui, PointerButton::Secondary, 25., 15.);
        assert_eq!((inner.borrow().len(), outer.borrow().len()), (1, outer_presses), "used: {used}");
        press(&mut ui, PointerButton::Secondary, 100., 50.);
        assert_eq!(inner.borrow().len(), 1, "a press beside the child is not the child's");
        assert_eq!(outer.borrow().len(), outer_presses + 1);
    }
}

#[test]
fn a_second_handler_runs_only_when_the_first_did_not_use_the_press() {
    for (used, second_presses) in [(false, 1), (true, 0)] {
        let (first, second) = (Log::default(), Log::default());
        let mut ui = ui_with(target().on_press(recorder(&first, used)).on_press(recorder(&second, true)));
        press(&mut ui, PointerButton::Primary, 30., 25.);
        assert_eq!((first.borrow().len(), second.borrow().len()), (1, second_presses));
    }
}

#[test]
fn only_the_primary_button_clicks_drags_and_moves_the_focus() {
    for (button, does) in [
        (PointerButton::Primary, true),
        (PointerButton::Secondary, false),
        (PointerButton::Middle, false),
        (PointerButton::Back, false),
        (PointerButton::Forward, false),
    ] {
        let (clicks, drags) = (Log::default(), Log::default());
        let (clicked, dragged, slot) = (clicks.clone(), drags.clone(), Slot::default());
        let el = target()
            .slot(&slot)
            .focusable()
            .on_press(|_, _, _| true)
            .on_click(move |_, _| clicked.borrow_mut().push(()))
            .on_drag(move |_, _, e| dragged.borrow_mut().push(e.phase));
        let mut ui = ui_with(el);
        press(&mut ui, button, 30., 25.);
        assert_eq!(ui.focused(), slot.get().filter(|_| does), "{button:?}");
        ui.dispatch(Event::MouseUp { pos: point(30., 25.) });
        assert_eq!(!clicks.borrow().is_empty(), does, "{button:?}");
        assert_eq!(!drags.borrow().is_empty(), does, "{button:?}");
    }
}

#[test]
fn a_focus_that_a_handler_sets_stays() {
    let list = Slot::default();
    let to = list.clone();
    let row = div().w(40.).h(20.).focusable().on_press(move |ui, _, _| {
        ui.focus(to.get().expect("mounted"));
        true
    });
    let mut ui = ui_with(target().slot(&list).focusable().child(row));
    press(&mut ui, PointerButton::Primary, 25., 15.);
    assert_eq!(ui.focused(), list.get());
}

#[test]
fn a_press_outside_an_overlay_dismisses_it_with_any_button_and_does_not_reach_the_page() {
    let log = Log::default();
    let mut ui = ui_with(target().on_press(recorder(&log, true)));
    let menu = div().absolute().left(200.).top(200.).w(50.).h(50.);
    let options = Overlay { on_dismiss: Some(Box::new(|ui, id| ui.close_overlay(id))), ..Default::default() };
    let menu = ui.open_overlay(menu, options);
    ui.prepare();
    assert!(press(&mut ui, PointerButton::Secondary, 30., 25.));
    assert!(!ui.is_live(menu));
    assert!(log.borrow().is_empty());
}

#[test]
fn a_handler_may_remove_its_own_node_or_the_one_around_it() {
    for levels in 0..2 {
        let log = Log::default();
        let row = div().w(40.).h(20.).on_press(move |ui, id, _| {
            let gone = (0..levels).fold(id, |id, _| ui.parent(id).expect("a parent"));
            ui.remove(gone);
            false
        });
        let list = target().on_press(recorder(&log, true)).child(row);
        let mut ui = ui_with(div().size_full().child(list));
        press(&mut ui, PointerButton::Primary, 25., 15.);
        assert_eq!(log.borrow().len(), 1 - levels, "a removed list gets no press");
        press(&mut ui, PointerButton::Primary, 25., 15.);
    }
}

#[test]
fn a_click_that_a_drag_cancels_is_none_and_the_drag_goes_on() {
    for cancels in [false, true] {
        let (clicks, moves) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (clicked, moved) = (clicks.clone(), moves.clone());
        let el = target().on_click(move |_, _| clicked.set(clicked.get() + 1)).on_drag(move |ui, _, e| {
            if e.phase == DragPhase::Move {
                moved.set(moved.get() + 1);
                if cancels {
                    ui.cancel_click();
                }
            }
        });
        let mut ui = ui_with(el);
        for _ in 0..2 {
            ui.dispatch(Event::MouseDown { pos: point(25., 15.) });
            ui.dispatch(Event::MouseMove { pos: point(28., 15.) });
            ui.dispatch(Event::MouseMove { pos: point(25., 15.) });
            ui.dispatch(Event::MouseUp { pos: point(25., 15.) });
        }
        assert_eq!((clicks.get(), moves.get()), (if cancels { 0 } else { 2 }, 4));
    }
}

#[test]
fn the_primary_button_is_down_from_its_press_to_its_release() {
    let log = Log::<(&str, bool)>::default();
    let says = |name: &'static str| {
        let log = log.clone();
        move |ui: &mut Ui| log.borrow_mut().push((name, ui.is_button_down()))
    };
    let (pressed, clicked) = (says("press"), says("click"));
    let button = target().on_any_press(move |ui, _, _| pressed(ui)).on_click(move |ui, _| clicked(ui));
    let mut ui = ui_with(button);
    press(&mut ui, PointerButton::Secondary, 30., 20.);
    assert!(!ui.is_button_down(), "nobody hears of the release of another button");
    press(&mut ui, PointerButton::Primary, 30., 20.);
    ui.dispatch(Event::MouseMove { pos: point(300., 200.) });
    assert!(ui.is_button_down());
    ui.dispatch(Event::MouseMove { pos: point(30., 20.) });
    ui.dispatch(Event::MouseUp { pos: point(30., 20.) });
    assert_eq!(*log.borrow(), [("press", false), ("press", true), ("click", false)]);
    press(&mut ui, PointerButton::Primary, 30., 20.);
    ui.dispatch(Event::MouseExit);
    assert!(!ui.is_button_down());
}
