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
fn a_node_in_one_that_is_turned_off_is_disabled_too() {
    let (mut ui, row, button) = row(&Log::default(), false);
    assert!(!ui.disabled(row) && !ui.disabled(button));
    ui.set_disabled(row, true);
    assert!(ui.disabled(row) && ui.disabled(button));
    ui.set_disabled(row, false);
    ui.set_disabled(button, true);
    assert!(!ui.disabled(row) && ui.disabled(button));
    ui.remove(button);
    assert!(!ui.disabled(button), "nor is one that is gone");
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

/// The fills and the borders that are drawn, each with its opacity in it.
fn drawn(ui: &mut Ui) -> Vec<(u32, u32)> {
    ui.prepare();
    let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
    layers.flat_map(|l| ui.layer_instances(l).0.iter().map(|i| (i.color, i.border_color))).collect()
}

fn filled(ui: &mut Ui, color: Color) -> bool {
    drawn(ui).iter().any(|(fill, _)| *fill == color.pack_premul())
}

fn edged(ui: &mut Ui, color: Color) -> bool {
    drawn(ui).iter().any(|(_, edge)| *edge == color.pack_premul())
}

fn page(el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().child(el));
    ui.prepare();
    ui
}

#[test]
fn a_disabled_node_is_drawn_with_its_disabled_opacity_until_it_is_on_again() {
    let (outer, inner, blue) = (Slot::default(), Slot::default(), rgb(0x0000ff));
    let button = div().slot(&inner).size(20.).bg(blue).disabled_opacity(0.5);
    let mut ui = page(div().slot(&outer).child(button));
    let (outer, inner) = (outer.get().unwrap(), inner.get().unwrap());
    assert!(filled(&mut ui, blue));
    ui.set_disabled(inner, true);
    assert!(filled(&mut ui, blue.opacity(0.5)));
    ui.set_opacity(inner, 0.25);
    assert!(filled(&mut ui, blue.opacity(0.25)), "a lower opacity of its own stays");
    ui.set_opacity(inner, 1.);
    ui.set_disabled(inner, false);
    assert!(filled(&mut ui, blue));
    ui.set_disabled(outer, true);
    assert!(filled(&mut ui, blue), "the look of what holds it is up to that");
}

#[test]
fn a_wrong_field_shows_its_border_over_a_hover_and_under_the_focus() {
    let (row, field) = (Slot::default(), Slot::default());
    let (grey, dark, blue, red) = (rgb(0xcccccc), rgb(0x666666), rgb(0x0000ff), rgb(0xff0000));
    let input = div().slot(&field).size(20.).focusable().border(1.).border_color(grey);
    let input = input.hover_border_color(dark).focus_border_color(blue).invalid_border_color(red);
    let mut ui = page(div().slot(&row).child(input));
    let (row, field) = (row.get().unwrap(), field.get().unwrap());
    assert!(edged(&mut ui, grey));
    ui.set_invalid(row, true);
    assert!(edged(&mut ui, red), "it is in a row that is wrong");
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert!(edged(&mut ui, red) && !edged(&mut ui, dark));
    ui.focus_visible(field);
    assert!(edged(&mut ui, blue) && !edged(&mut ui, red));
    ui.blur();
    assert!(edged(&mut ui, red));
    ui.set_invalid(row, false);
    assert!(edged(&mut ui, dark), "the pointer is still over it");
}

#[test]
fn the_looks_of_a_disabled_and_a_wrong_node_ease_with_its_transition() {
    let (node, white) = (Slot::default(), Color::WHITE);
    let el = div().slot(&node).size(20.).bg(white).border(1.).border_color(white);
    let el = el.disabled_opacity(0.5).invalid_border_color(Color::BLACK);
    let mut ui = page(el.transition(std::time::Duration::from_millis(100)));
    let (id, start) = (node.get().unwrap(), ui.now);
    ui.set_disabled(id, true);
    ui.advance_to(start + std::time::Duration::from_millis(50));
    assert!(!filled(&mut ui, white) && !filled(&mut ui, white.opacity(0.5)), "it is on its way");
    ui.advance_to(start + std::time::Duration::from_millis(200));
    assert!(filled(&mut ui, white.opacity(0.5)));
    ui.set_disabled(id, false);
    ui.advance_to(start + std::time::Duration::from_millis(400));
    ui.prepare();
    ui.set_invalid(id, true);
    ui.advance_to(start + std::time::Duration::from_millis(450));
    assert!(!edged(&mut ui, white) && !edged(&mut ui, Color::BLACK));
    ui.advance_to(start + std::time::Duration::from_millis(600));
    assert!(edged(&mut ui, Color::BLACK));
    ui.prepare();
    assert!(!ui.wants_frame(), "and it rests");
}

#[test]
fn a_view_turns_a_field_off_and_says_that_it_is_wrong() {
    let red = rgb(0xff0000);
    let view = View::new((false, false, red), |&(off, wrong, red): &(bool, bool, Color), _| {
        let field = div().size(20.).bg(Color::WHITE).border(1.).border_color(Color::BLACK).invalid_border_color(red);
        div().child(field.disabled_opacity(0.5).disabled(off).invalid(wrong))
    });
    let mut ui = page(view.el());
    view.update(&mut ui, |s| s.1 = true);
    assert!(edged(&mut ui, red));
    view.update(&mut ui, |s| s.2 = rgb(0xaa0000));
    assert!(edged(&mut ui, rgb(0xaa0000)), "another colour is shown at once");
    view.update(&mut ui, |s| (s.0, s.1) = (true, false));
    assert!(edged(&mut ui, Color::BLACK.opacity(0.5)) && filled(&mut ui, Color::WHITE.opacity(0.5)));
    view.update(&mut ui, |s| s.0 = false);
    assert!(edged(&mut ui, Color::BLACK) && filled(&mut ui, Color::WHITE));
}
