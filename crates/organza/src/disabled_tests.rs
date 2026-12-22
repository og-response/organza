//! What a disabled node takes, and what the node above it gets in its place.

use std::cell::RefCell;
use std::rc::Rc;

use crate::text::FakeText;
use crate::*;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// A row of 200 by 50 that can be clicked, with a button of 50 by 50 at its left end.
fn row(log: &Log, off: bool) -> (Ui, NodeId, NodeId) {
    let says = |word: &'static str| {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId| log.borrow_mut().push(word)
    };
    let (row, button) = (Slot::default(), Slot::default());
    let el = div().slot(&row).w(200.).h(50.).flex_row().focusable().hover_bg(rgb(1)).on_click(says("row")).child(
        div()
            .slot(&button)
            .w(50.)
            .h(50.)
            .focusable()
            .role(Role::Button)
            .hover_bg(rgb(2))
            .on_click(says("button"))
            .child(text("Go"))
            .disabled(off),
    );
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().child(el));
    ui.prepare();
    (ui, row.get().expect("mounted"), button.get().expect("mounted"))
}

fn click(ui: &mut Ui) {
    let pos = point(5., 5.);
    ui.dispatch(Event::MouseMove { pos });
    ui.dispatch(Event::MouseDown { pos });
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

fn listed(ui: &Ui, id: NodeId) -> AccessNode {
    ui.access_tree().into_iter().find(|n| n.id == id).expect("listed")
}

#[test]
fn a_disabled_button_leaves_the_pointer_to_the_node_above_it() {
    let log = Log::default();
    let (mut ui, row, button) = row(&log, true);
    click(&mut ui);
    assert_eq!(*log.borrow(), ["row"]);
    assert_eq!((ui.hovered(), ui.focused()), (Some(row), Some(row)));
    ui.set_disabled(button, false);
    ui.prepare();
    assert_eq!(ui.hovered(), Some(button), "under a pointer that did not move");
    click(&mut ui);
    assert_eq!(*log.borrow(), ["row", "button"]);
}

#[test]
fn a_disabled_button_loses_the_focus_and_cannot_take_it() {
    let (mut ui, row, button) = row(&Log::default(), false);
    ui.focus(button);
    ui.set_disabled(button, true);
    assert_eq!(ui.focused(), None);
    ui.focus(button);
    ui.focus_visible(button);
    assert_eq!(ui.focused(), None);
    ui.focus_next();
    ui.focus_next();
    assert_eq!(ui.focused(), Some(row), "Tab passes it by");
}

#[test]
fn a_press_that_has_begun_does_not_click_what_was_disabled_meanwhile() {
    let log = Log::default();
    let (mut ui, _, button) = row(&log, false);
    let pos = point(5., 5.);
    ui.dispatch(Event::MouseDown { pos });
    ui.set_disabled(button, true);
    ui.dispatch(Event::MouseUp { pos });
    assert!(log.borrow().is_empty());
}

#[test]
fn a_drag_goes_no_further_in_a_node_that_was_disabled_meanwhile() {
    let (log, node) = (Rc::new(RefCell::new(Vec::new())), Slot::default());
    let says = log.clone();
    let el = div().slot(&node).w(200.).h(50.).on_drag(move |_, _, e| says.borrow_mut().push(e.phase));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().child(el));
    ui.prepare();
    ui.dispatch(Event::MouseDown { pos: point(5., 5.) });
    ui.dispatch(Event::MouseMove { pos: point(20., 5.) });
    ui.set_disabled(node.get().expect("mounted"), true);
    ui.dispatch(Event::MouseMove { pos: point(40., 5.) });
    ui.dispatch(Event::MouseUp { pos: point(60., 5.) });
    assert_eq!(*log.borrow(), [DragPhase::Start, DragPhase::Move, DragPhase::End]);
}

#[test]
fn a_screen_reader_pointed_at_a_disabled_button_finds_it() {
    let (ui, row, button) = row(&Log::default(), true);
    assert_eq!((ui.hit_test(point(5., 5.)), ui.access_at(point(5., 5.))), (Some(row), Some(button)));
    assert!(listed(&ui, button).disabled);
}

#[test]
fn a_disabled_node_turns_off_all_it_holds() {
    let log = Log::default();
    let (mut ui, row, button) = row(&log, false);
    ui.set_disabled(row, true);
    ui.prepare();
    click(&mut ui);
    assert!(log.borrow().is_empty() && ui.hovered().is_none());
    let node = listed(&ui, button);
    assert!(node.disabled && !node.can_press && !node.focusable);
    assert!(!ui.access_press(button));
    ui.set_disabled(row, false);
    assert!(ui.access_press(button) && !listed(&ui, button).disabled);
}
