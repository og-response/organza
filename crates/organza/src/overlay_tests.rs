//! Overlays, modal focus and the hover handler, on the headless `FakeText` backend.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::style;
use crate::text::FakeText;
use crate::*;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn dismiss(f: impl FnMut(&mut Ui, NodeId) + 'static) -> Option<Handler> {
    Some(Box::new(f))
}

fn modal() -> Overlay {
    Overlay { modal: true, ..Default::default() }
}

fn press_at(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseDown { pos });
    ui.prepare();
}

fn click_at(ui: &mut Ui, pos: Point) {
    press_at(ui, pos);
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

fn move_to(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseMove { pos });
    ui.prepare();
}

fn key(ui: &mut Ui, name: &str) -> bool {
    ui.key(&Key { name: name.into(), ..Default::default() })
}

// Placement.

#[test]
fn an_overlay_is_placed_against_the_window_whatever_the_page_root_does() {
    let page = Slot::default();
    let mut ui = ui_of(div().size_full().p(30.).gap(10.).flex_col().child(div().w(200.).h(200.).slot(&page)));
    let o = ui.open_overlay(div().absolute().left(10.).top(20.).w(50.).h(30.), Overlay::default());
    ui.prepare();
    assert_eq!(ui.bounds(o), Some(Rect::new(10., 20., 50., 30.)));
    assert_eq!(ui.hit_test(point(35., 35.)), Some(o), "the overlay is hit before the page child under it");
    let late = ui.append(ui.root(), div().size_full().bg(rgb(0x0000ff))).unwrap();
    ui.prepare();
    assert_eq!(ui.hit_test(point(35., 35.)), Some(o), "a page node added later does not cover it");
    assert!(ui.is_live(late));
}

#[test]
fn right_and_bottom_count_from_the_window_edges_and_size_full_covers_it_after_a_resize() {
    let mut ui = ui_of(div().size_full());
    let corner = ui.open_overlay(div().absolute().right(10.).bottom(20.).w(50.).h(30.), Overlay::default());
    let full = ui.open_overlay(div().size_full(), Overlay::default());
    ui.prepare();
    assert_eq!(ui.bounds(corner), Some(Rect::new(740., 550., 50., 30.)));
    assert_eq!(ui.bounds(full), Some(Rect::new(0., 0., 800., 600.)));
    ui.set_viewport(size(400., 300.), 1.);
    ui.prepare();
    assert_eq!(ui.bounds(full), Some(Rect::new(0., 0., 400., 300.)));
    assert_eq!(ui.bounds(corner), Some(Rect::new(340., 250., 50., 30.)));
}

#[test]
fn later_overlays_stack_above_earlier_ones() {
    let mut ui = ui_of(div().size_full());
    let under = ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), Overlay::default());
    let over = ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), Overlay::default());
    ui.prepare();
    assert_eq!(ui.hit_test(point(10., 10.)), Some(over));
    ui.close_overlay(over);
    assert_eq!(ui.hit_test(point(10., 10.)), Some(under));
}

// Lists and closing.

#[test]
fn overlays_list_bottom_first_and_close_or_remove_takes_one_away() {
    let mut ui = ui_of(div().size_full().child(div().w(100.).h(100.)));
    let a = ui.open_overlay(div().size_full(), Overlay::default());
    let b = ui.open_overlay(div().size_full(), Overlay::default());
    assert_eq!(ui.overlays(), vec![a, b]);
    ui.close_overlay(b);
    assert_eq!(ui.overlays(), vec![a]);
    assert!(!ui.is_live(b));
    ui.remove(a);
    assert!(ui.overlays().is_empty());
    assert!(!ui.is_live(a));
}

#[test]
fn page_edits_never_list_or_touch_overlays() {
    let mut ui = ui_of(div().size_full().child(div().w(100.).h(100.)));
    let a = ui.open_overlay(div().size_full(), Overlay::default());
    ui.prepare();
    assert!(!ui.children(ui.root()).contains(&a));
    ui.insert(ui.root(), 0, div().w(10.).h(10.));
    ui.append(ui.root(), div().w(10.).h(10.));
    ui.clear_children(ui.root());
    ui.prepare();
    assert_eq!(ui.overlays(), vec![a]);
    assert!(ui.is_live(a));
    assert_eq!(ui.hit_test(point(5., 5.)), Some(a));
}

#[test]
fn an_overlay_default_is_not_modal_and_has_no_dismiss_handler() {
    let o = Overlay::default();
    assert!(!o.modal);
    assert!(o.on_dismiss.is_none());
}

// Dismiss and Escape.

#[test]
fn a_press_outside_a_dismissable_overlay_only_calls_its_handler() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let button = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(100.)
                .h(100.)
                .focusable()
                .slot(&button)
                .on_click(move |_, _| c.set(c.get() + 1)),
        ),
    );
    let btn = button.get().unwrap();
    ui.focus(btn);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let o = ui.open_overlay(
        div().absolute().left(0.).top(0.).w(50.).h(50.),
        Overlay { modal: false, on_dismiss: dismiss(move |_, id| s.borrow_mut().push(id)), ..Default::default() },
    );
    ui.prepare();
    click_at(&mut ui, point(150., 150.));
    assert_eq!(*seen.borrow(), vec![o]);
    assert_eq!(clicks.get(), 0, "the press does not click the page");
    assert_eq!(ui.focused(), Some(btn), "the press does not blur or focus the page");
}

#[test]
fn a_dismiss_handler_may_close_its_overlay() {
    let mut ui = ui_of(div().size_full());
    let o = ui.open_overlay(
        div().absolute().left(0.).top(0.).w(50.).h(50.),
        Overlay { modal: false, on_dismiss: dismiss(|ui, id| ui.close_overlay(id)), ..Default::default() },
    );
    ui.prepare();
    click_at(&mut ui, point(150., 150.));
    assert!(ui.overlays().is_empty());
    assert!(!ui.is_live(o));
}

#[test]
fn a_press_outside_a_modal_overlay_without_a_handler_does_nothing() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let button = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(100.)
                .h(100.)
                .focusable()
                .slot(&button)
                .on_click(move |_, _| c.set(c.get() + 1)),
        ),
    );
    let inside = Slot::default();
    ui.open_overlay(
        div().absolute().left(0.).top(0.).w(50.).h(50.).child(div().w(20.).h(20.).focusable().slot(&inside)),
        modal(),
    );
    ui.prepare();
    ui.focus(inside.get().unwrap());
    click_at(&mut ui, point(150., 150.));
    assert_eq!(clicks.get(), 0);
    assert_eq!(ui.focused(), inside.get(), "the press does not blur what the modal holds");
}

#[test]
fn a_press_outside_a_tooltip_goes_to_what_is_under_it() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().absolute().left(100.).top(100.).w(100.).h(100.).on_click(move |_, _| c.set(c.get() + 1))),
    );
    ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), Overlay::default());
    ui.prepare();
    click_at(&mut ui, point(150., 150.));
    assert_eq!(clicks.get(), 1);
}

#[test]
fn escape_calls_the_topmost_dismissable_overlay_and_does_not_blur() {
    let button = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(50.).focusable().slot(&button)));
    let btn = button.get().unwrap();
    ui.focus(btn);
    let hits = Rc::new(Cell::new(0));
    let h = hits.clone();
    ui.open_overlay(
        div().absolute().left(0.).top(0.).w(50.).h(50.),
        Overlay { modal: false, on_dismiss: dismiss(move |_, _| h.set(h.get() + 1)), ..Default::default() },
    );
    ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), Overlay::default());
    assert!(key(&mut ui, "escape"));
    assert_eq!(hits.get(), 1, "the topmost overlay with a handler gets the key");
    assert_eq!(ui.focused(), Some(btn), "the focus stays");
}

#[test]
fn escape_blurs_when_no_overlay_can_be_dismissed() {
    let button = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(50.).focusable().slot(&button)));
    ui.focus(button.get().unwrap());
    assert!(key(&mut ui, "escape"));
    assert_eq!(ui.focused(), None);
}

// Modal focus.

#[test]
fn tab_stays_inside_a_modal_overlay_and_focus_outside_it_does_nothing() {
    let (p1, p2, q1, q2) = (Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().w(50.).h(20.).focusable().slot(&p1))
            .child(div().w(50.).h(20.).focusable().slot(&p2)),
    );
    ui.focus(p1.get().unwrap());
    ui.open_overlay(
        div()
            .size_full()
            .flex_col()
            .child(div().w(50.).h(20.).focusable().slot(&q1))
            .child(div().w(50.).h(20.).focusable().slot(&q2)),
        modal(),
    );
    ui.prepare();
    assert_eq!(ui.focused(), None, "the focus that was outside is removed");
    ui.focus_next();
    assert_eq!(ui.focused(), q1.get());
    ui.focus_next();
    assert_eq!(ui.focused(), q2.get());
    ui.focus_next();
    assert_eq!(ui.focused(), q1.get(), "Tab wraps inside the modal");
    ui.focus_previous();
    assert_eq!(ui.focused(), q2.get(), "Shift-Tab also stays inside");
    ui.focus(p2.get().unwrap());
    assert_eq!(ui.focused(), q2.get(), "a node outside the modal cannot take the focus");
}

#[test]
fn closing_a_modal_gives_the_focus_back_if_the_node_is_still_live() {
    let (p1, q1) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(20.).focusable().slot(&p1)));
    ui.focus(p1.get().unwrap());
    let m = ui.open_overlay(div().size_full().child(div().w(50.).h(20.).focusable().slot(&q1)), modal());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), p1.get());

    let m = ui.open_overlay(div().size_full(), modal());
    ui.remove(p1.get().unwrap());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), None, "a removed node is not given the focus back");
}

#[test]
fn modal_overlays_nest_and_each_gives_back_its_focus() {
    let (p1, q1, r1) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(20.).focusable().slot(&p1)));
    ui.focus(p1.get().unwrap());
    let m1 = ui.open_overlay(div().size_full().child(div().w(50.).h(20.).focusable().slot(&q1)), modal());
    ui.focus(q1.get().unwrap());
    assert_eq!(ui.focused(), q1.get());
    let m2 = ui.open_overlay(div().size_full().child(div().w(50.).h(20.).focusable().slot(&r1)), modal());
    assert_eq!(ui.focused(), None);
    ui.focus(q1.get().unwrap());
    assert_eq!(ui.focused(), None, "the lower modal is outside the top one");
    ui.focus(r1.get().unwrap());
    assert_eq!(ui.focused(), r1.get());
    ui.close_overlay(m2);
    assert_eq!(ui.focused(), q1.get());
    ui.close_overlay(m1);
    assert_eq!(ui.focused(), p1.get());
}

/// Page node P focused, modal A opened over it with q_a focused, modal B opened over A with q_b focused.
fn two_modals() -> (Ui, NodeId, NodeId, NodeId, NodeId, NodeId) {
    let (p, qa, qb) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(20.).focusable().slot(&p)));
    let page = p.get().unwrap();
    ui.focus(page);
    let a = ui.open_overlay(div().size_full().child(div().w(50.).h(20.).focusable().slot(&qa)), modal());
    ui.focus(qa.get().unwrap());
    let b = ui.open_overlay(div().size_full().child(div().w(50.).h(20.).focusable().slot(&qb)), modal());
    ui.focus(qb.get().unwrap());
    (ui, page, a, b, qa.get().unwrap(), qb.get().unwrap())
}

#[test]
fn closing_a_lower_modal_keeps_the_focus_in_the_modal_above() {
    let (mut ui, _page, a, _b, _qa, qb) = two_modals();
    ui.close_overlay(a);
    assert_eq!(ui.focused(), Some(qb), "the focus stays in the modal above");
}

#[test]
fn the_modal_above_gives_the_focus_back_to_the_page_when_it_closes() {
    let (mut ui, page, a, b, _qa, _qb) = two_modals();
    ui.close_overlay(a);
    ui.close_overlay(b);
    assert_eq!(ui.focused(), Some(page), "the node the lower modal remembered is handed up");
}

#[test]
fn removing_a_lower_modal_behaves_like_closing_it() {
    let (mut ui, _page, a, _b, _qa, qb) = two_modals();
    ui.remove(a);
    assert_eq!(ui.focused(), Some(qb));
}

#[test]
fn closing_a_non_modal_overlay_does_not_change_what_a_modal_remembers() {
    let mut ui = ui_of(div().size_full().child(div().w(50.).h(20.).focusable().slot(&Slot::default())));
    let page = ui.children(ui.root())[0];
    ui.focus(page);
    let m = ui.open_overlay(div().size_full(), modal());
    let n = ui.open_overlay(div().absolute().left(0.).top(0.).w(10.).h(10.), Overlay::default());
    ui.close_overlay(n);
    ui.close_overlay(m);
    assert_eq!(ui.focused(), Some(page));
}

#[test]
fn a_non_modal_overlay_leaves_the_focus_alone() {
    let (p1, p2) = (Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().w(50.).h(20.).focusable().slot(&p1))
            .child(div().w(50.).h(20.).focusable().slot(&p2)),
    );
    ui.focus(p1.get().unwrap());
    ui.open_overlay(div().absolute().left(300.).top(300.).w(10.).h(10.), Overlay::default());
    ui.prepare();
    assert_eq!(ui.focused(), p1.get());
    ui.focus_next();
    assert_eq!(ui.focused(), p2.get());
}

// Pointer and wheel.

#[test]
fn a_modal_overlay_takes_the_pointer_and_the_wheel() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let button = Slot::default();
    let scroll = Slot::default();
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .left(100.)
                    .top(100.)
                    .w(100.)
                    .h(100.)
                    .slot(&button)
                    .on_click(move |_, _| c.set(c.get() + 1)),
            )
            .child(div().h(300.))
            .child(div().h(100.).overflow_y_scroll().slot(&scroll).child(div().h(400.))),
    );
    let s = scroll.get().unwrap();
    ui.dispatch(Event::Scroll { pos: point(50., 350.), delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(s), Some(30.), "without an overlay the wheel scrolls");
    ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), modal());
    ui.prepare();
    assert_eq!(ui.hit_test(point(150., 150.)), None, "nothing under a modal is hit");
    click_at(&mut ui, point(150., 150.));
    assert_eq!(clicks.get(), 0);
    ui.dispatch(Event::Scroll { pos: point(50., 350.), delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(s), Some(30.), "the wheel does not scroll under a modal");
}

// Hover handler.

type Log = Rc<RefCell<Vec<(&'static str, bool)>>>;

fn hover_logger(log: &Log, name: &'static str) -> impl FnMut(&mut Ui, NodeId, bool) + 'static {
    let log = log.clone();
    move |_, _, on| log.borrow_mut().push((name, on))
}

#[test]
fn on_hover_reports_each_enter_and_leave_once_and_in_order() {
    let log: Log = Default::default();
    let a = Slot::default();
    let mut ui = ui_of(
        div()
            .size_full()
            .flex_col()
            .child(div().w(100.).h(50.).slot(&a).on_hover(hover_logger(&log, "a")))
            .child(div().w(100.).h(50.).on_hover(hover_logger(&log, "b"))),
    );
    move_to(&mut ui, point(10., 10.));
    move_to(&mut ui, point(10., 20.));
    move_to(&mut ui, point(10., 80.));
    ui.dispatch(Event::MouseExit);
    assert_eq!(*log.borrow(), vec![("a", true), ("a", false), ("b", true), ("b", false)]);
}

#[test]
fn what_a_hover_handler_adds_is_laid_out_in_the_same_frame() {
    let added = Slot::default();
    let slot = added.clone();
    let mut ui = ui_of(div().size_full());
    move_to(&mut ui, point(10., 10.));
    ui.append(ui.root(), div().size(100.).on_hover(move |ui, id, _| _ = ui.append(id, div().size(6.).slot(&slot))));
    ui.prepare();
    assert_eq!(ui.bounds(added.get().unwrap()), Some(Rect::new(0., 0., 6., 6.)));
}

#[test]
fn an_inner_hover_node_keeps_the_outer_one_entered() {
    let log: Log = Default::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .w(100.)
                .h(100.)
                .on_hover(hover_logger(&log, "outer"))
                .child(div().w(20.).h(20.).on_hover(hover_logger(&log, "inner"))),
        ),
    );
    move_to(&mut ui, point(5., 5.));
    move_to(&mut ui, point(50., 50.));
    move_to(&mut ui, point(60., 60.));
    ui.dispatch(Event::MouseExit);
    assert_eq!(
        *log.borrow(),
        vec![("outer", true), ("inner", true), ("inner", false), ("outer", false)],
        "the outer node enters first, leaves last, and stays entered while the inner one is"
    );
}

#[test]
fn on_hover_fires_on_the_frame_that_shows_an_overlay_above() {
    let log: Log = Default::default();
    let mut ui = ui_of(div().size_full().child(div().w(100.).h(100.).on_hover(hover_logger(&log, "a"))));
    move_to(&mut ui, point(10., 10.));
    ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.), Overlay::default());
    assert_eq!(*log.borrow(), vec![("a", true)], "the overlay is not laid out yet");
    ui.prepare();
    assert_eq!(*log.borrow(), vec![("a", true), ("a", false)]);
    move_to(&mut ui, point(10., 10.));
    assert_eq!(log.borrow().len(), 2, "one leave call");
}

#[test]
fn a_hover_handler_may_use_the_ui_and_remove_its_node_without_a_leave_call() {
    let log: Log = Default::default();
    let a = Slot::default();
    let l = log.clone();
    let mut ui =
        ui_of(div().size_full().flex_col().child(div().w(100.).h(50.).slot(&a).on_hover(move |ui, id, on| {
            l.borrow_mut().push(("a", on));
            ui.set_bg(id, if on { rgb(0xff0000) } else { rgb(0xffffff) });
            if on {
                ui.remove(id);
            }
        })));
    let id = a.get().unwrap();
    move_to(&mut ui, point(10., 10.));
    move_to(&mut ui, point(10., 80.));
    ui.dispatch(Event::MouseExit);
    assert_eq!(*log.borrow(), vec![("a", true)]);
    assert!(!ui.is_live(id));
}

// Layers.

#[test]
fn opening_an_overlay_does_not_encode_the_page_layers() {
    let mut ui = ui_of(div().size_full().child(div().w(100.).h(100.).layer().bg(rgb(0x123456))));
    let page_version = ui.layer_instances(0).1;
    ui.open_overlay(div().absolute().left(0.).top(0.).w(50.).h(50.).bg(rgb(0xff0000)), Overlay::default());
    ui.prepare();
    assert_eq!(ui.layer_instances(0).1, page_version, "the page layer is untouched");
    assert!(ui.stats().layers_encoded <= 2, "only the overlay's own layers are encoded");
}

// Owners.

#[test]
fn an_overlay_closes_with_its_owner_and_its_dismiss_is_not_called() {
    let owner = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().h(20.).slot(&owner)));
    let called = Rc::new(Cell::new(false));
    let c = called.clone();
    let o = ui.open_overlay(
        div().absolute().w(10.).h(10.),
        Overlay { owner: owner.get(), on_dismiss: dismiss(move |_, _| c.set(true)), ..Default::default() },
    );
    ui.remove(owner.get().unwrap());
    assert!(!ui.is_live(o));
    assert!(ui.overlays().is_empty());
    assert!(!called.get());
}

#[test]
fn an_overlay_closes_when_an_ancestor_of_its_owner_loses_its_children() {
    let (wrap, owner) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().slot(&wrap).child(div().slot(&owner))));
    ui.open_overlay(div().absolute().w(10.).h(10.), Overlay { owner: owner.get(), ..Default::default() });
    ui.clear_children(wrap.get().unwrap());
    assert!(ui.overlays().is_empty());
}

#[test]
fn an_overlay_owned_by_another_overlay_closes_with_it() {
    let mut ui = ui_of(div().size_full());
    let a = ui.open_overlay(div().absolute().w(10.).h(10.), Overlay::default());
    let b = ui.open_overlay(div().absolute().w(10.).h(10.), Overlay { owner: Some(a), ..Default::default() });
    let other = ui.open_overlay(div().absolute().w(10.).h(10.), Overlay::default());
    ui.close_overlay(a);
    assert!(!ui.is_live(b));
    assert_eq!(ui.overlays(), vec![other]);
}

#[test]
fn an_overlay_whose_owner_is_already_gone_is_closed_at_once() {
    let owner = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().h(20.).slot(&owner)));
    let gone = owner.get().unwrap();
    ui.remove(gone);
    let o = ui.open_overlay(div().absolute().w(10.).h(10.), Overlay { owner: Some(gone), ..Default::default() });
    assert!(!ui.is_live(o));
    assert!(ui.overlays().is_empty());
}

#[test]
fn a_modal_closed_by_its_owner_gives_the_focus_back_to_the_page() {
    let (page, owner) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().h(20.).focusable().slot(&page)).child(div().h(20.).slot(&owner)));
    ui.focus(page.get().unwrap());
    let m = ui.open_overlay(
        div().absolute().w(10.).h(10.).focusable(),
        Overlay { modal: true, owner: owner.get(), ..Default::default() },
    );
    ui.remove(owner.get().unwrap());
    assert!(!ui.is_live(m));
    assert_eq!(ui.focused(), page.get());
}

// Pointer pass-through.

#[test]
fn an_ignored_pointer_node_and_its_children_are_never_hit() {
    let page_clicks = Rc::new(Cell::new(0));
    let inner_clicks = Rc::new(Cell::new(0));
    let (p, i) = (page_clicks.clone(), inner_clicks.clone());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().absolute().left(0.).top(0.).w(100.).h(100.).on_click(move |_, _| p.set(p.get() + 1))),
    );
    let page = ui.children(ui.root())[0];
    ui.open_overlay(
        box_at_origin().ignore_pointer().child(div().size_full().on_click(move |_, _| i.set(i.get() + 1))),
        Overlay::default(),
    );
    ui.prepare();
    assert_eq!(ui.hit_test(point(10., 10.)), Some(page));
    click_at(&mut ui, point(10., 10.));
    assert_eq!(page_clicks.get(), 1, "the press reaches the page under the overlay");
    assert_eq!(inner_clicks.get(), 0);
}

// Tab order and focus scope.

#[test]
fn with_no_modal_tab_goes_through_the_page_then_the_overlays_bottom_first() {
    let (p1, p2, a1, b1) = (Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().flex_col().child(focusable_box(&p1)).child(focusable_box(&p2)));
    ui.open_overlay(box_at_origin().child(focusable_box(&a1)), Overlay::default());
    ui.open_overlay(box_at_origin().child(focusable_box(&b1)), Overlay::default());
    ui.prepare();
    for want in [p1.get(), p2.get(), a1.get(), b1.get()] {
        ui.focus_next();
        assert_eq!(ui.focused(), want);
    }
    ui.focus_next();
    assert_eq!(ui.focused(), p1.get(), "Tab wraps around");
    ui.focus_previous();
    assert_eq!(ui.focused(), b1.get(), "Shift-Tab goes back, to the topmost overlay first");
    ui.focus_previous();
    assert_eq!(ui.focused(), a1.get());
    ui.focus_previous();
    assert_eq!(ui.focused(), p2.get());
}

#[test]
fn with_a_modal_open_tab_goes_through_the_modal_and_the_overlays_above_it() {
    let (page, below, m1, a1, b1) =
        (Slot::default(), Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().flex_col().child(focusable_box(&page)));
    ui.open_overlay(box_at_origin().child(focusable_box(&below)), Overlay::default());
    ui.open_overlay(div().size_full().child(focusable_box(&m1)), modal());
    ui.open_overlay(box_at_origin().child(focusable_box(&a1)), Overlay::default());
    ui.open_overlay(box_at_origin().child(focusable_box(&b1)), Overlay::default());
    ui.prepare();
    for want in [m1.get(), a1.get(), b1.get(), m1.get()] {
        ui.focus_next();
        assert_eq!(ui.focused(), want);
    }
    ui.focus(page.get().unwrap());
    assert_eq!(ui.focused(), m1.get(), "the page cannot take the focus");
    ui.focus(below.get().unwrap());
    assert_eq!(ui.focused(), m1.get(), "an overlay under the modal cannot take it");
    ui.focus(a1.get().unwrap());
    assert_eq!(ui.focused(), a1.get(), "an overlay above the modal can");
    ui.focus(b1.get().unwrap());
    assert_eq!(ui.focused(), b1.get());
}

// Focus look and hand-back.

#[test]
fn closing_a_modal_gives_back_the_focus_paint_the_node_showed() {
    let (p1, p2) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().flex_col().child(focusable_box(&p1)).child(focusable_box(&p2)));
    ui.focus_next();
    let m = ui.open_overlay(div().size_full(), modal());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), p1.get());
    assert!(shows_focus(&ui, p1.get()));
}

#[test]
fn closing_a_modal_gives_back_a_focus_from_code_without_the_paint() {
    let p1 = Slot::default();
    let mut ui = ui_of(div().size_full().child(focusable_box(&p1)));
    ui.focus(p1.get().unwrap());
    let m = ui.open_overlay(div().size_full(), modal());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), p1.get());
    assert!(!shows_focus(&ui, p1.get()));
}

#[test]
fn a_modal_handing_its_node_to_the_modal_above_hands_the_look_too() {
    let p1 = Slot::default();
    let mut ui = ui_of(div().size_full().child(focusable_box(&p1)));
    ui.focus_next();
    let a = ui.open_overlay(div().size_full(), modal());
    let b = ui.open_overlay(div().size_full(), modal());
    ui.close_overlay(a);
    ui.close_overlay(b);
    assert_eq!(ui.focused(), p1.get());
    assert!(shows_focus(&ui, p1.get()));
}

#[test]
fn closing_a_modal_does_not_take_the_focus_from_a_node_in_an_overlay_still_open() {
    let (p1, n1) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(focusable_box(&p1)));
    ui.focus(p1.get().unwrap());
    let m = ui.open_overlay(div().size_full(), modal());
    ui.open_overlay(box_at_origin().child(focusable_box(&n1)), Overlay::default());
    ui.focus(n1.get().unwrap());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), n1.get());
}

// Escape under a modal.

#[test]
fn escape_does_not_reach_an_overlay_under_the_topmost_modal() {
    let (page, m1) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(focusable_box(&page)));
    let hits = Rc::new(Cell::new(0));
    let h = hits.clone();
    ui.open_overlay(
        box_at_origin(),
        Overlay { modal: false, on_dismiss: dismiss(move |_, _| h.set(h.get() + 1)), ..Default::default() },
    );
    ui.open_overlay(div().size_full().child(focusable_box(&m1)), modal());
    ui.focus(m1.get().unwrap());
    assert!(key(&mut ui, "escape"));
    assert_eq!(hits.get(), 0, "the overlay under the modal is not dismissed");
    assert_eq!(ui.focused(), None, "the focused node blurs instead");
}

fn box_at_origin() -> El {
    div().absolute().left(0.).top(0.).w(50.).h(50.)
}

fn focusable_box(slot: &Slot) -> El {
    div().w(50.).h(20.).focusable().slot(slot)
}

fn shows_focus(ui: &Ui, id: Option<NodeId>) -> bool {
    ui.focused() == id && ui.focus_keyboard
}

// A focus that a closed modal remembers.

#[test]
fn the_focus_a_modal_remembers_is_given_back_when_the_overlay_holding_the_focus_closes() {
    let (page, n1) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(focusable_box(&page)));
    ui.focus_next();
    let m = ui.open_overlay(div().size_full(), modal());
    let o = ui.open_overlay(box_at_origin().child(focusable_box(&n1)), Overlay::default());
    ui.focus(n1.get().unwrap());
    ui.close_overlay(m);
    assert_eq!(ui.focused(), n1.get(), "the node in the overlay still open keeps the focus");
    ui.close_overlay(o);
    assert_eq!(ui.focused(), page.get(), "the overlay that held the focus gives back what the modal remembered");
    assert!(shows_focus(&ui, page.get()), "with the look it showed");
}

#[test]
fn a_non_modal_overlay_that_remembers_a_focus_hands_it_back_when_it_closes() {
    let (page, n1) = (Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(focusable_box(&page)));
    let m = ui.open_overlay(div().size_full(), modal());
    ui.close_overlay(m);
    ui.focus(page.get().unwrap());
    let o = ui.open_overlay(box_at_origin().child(focusable_box(&n1)), Overlay::default());
    ui.focus(n1.get().unwrap());
    ui.close_overlay(o);
    assert_eq!(ui.focused(), None, "nothing was remembered, so the page keeps no focus from the overlay");
}

#[test]
fn a_remembered_focus_is_not_given_to_a_node_that_is_hidden_now() {
    let page = Slot::default();
    let mut ui = ui_of(div().size_full().child(focusable_box(&page)));
    ui.focus_next();
    let m = ui.open_overlay(div().size_full(), modal());
    ui.set_style(page.get().unwrap(), |s| s.display = style::Display::None);
    ui.prepare();
    ui.close_overlay(m);
    assert_eq!(ui.focused(), None);
}

#[test]
fn an_overlay_that_asks_for_it_is_dismissed_when_the_window_changes_its_size() {
    let mut ui = ui_of(div().size_full());
    let open = |ui: &mut Ui| {
        let on_dismiss = dismiss(|ui, id| ui.close_overlay(id));
        ui.open_overlay(div().w(50.).h(30.), Overlay { on_dismiss, ..Default::default() })
    };
    let (dialog, menu, submenu) = (open(&mut ui), open(&mut ui), open(&mut ui));
    ui.dismiss_on_resize(menu);
    ui.dismiss_on_resize(submenu);
    ui.set_viewport(size(800., 600.), 2.);
    assert_eq!(ui.overlays(), [dialog, menu, submenu], "another scale is no other size");
    ui.set_viewport(size(700., 600.), 2.);
    assert_eq!(ui.overlays(), [dialog]);
}

#[test]
fn a_press_goes_on_past_an_overlay_that_lets_it_through() {
    let (pressed, closed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (heard, page) = (pressed.clone(), Slot::default());
    let mut ui = ui_of(div().slot(&page).size_full().on_click(move |_, _| heard.set(heard.get() + 1)));
    let open = |ui: &mut Ui, goes_on: bool| {
        let closed = closed.clone();
        let on_dismiss = dismiss(move |ui, id| {
            closed.set(closed.get() + 1);
            ui.close_overlay(id);
        });
        let id = ui.open_overlay(div().w(50.).h(30.), Overlay { on_dismiss, owner: page.get(), ..Default::default() });
        ui.let_press_through(id, goes_on);
        id
    };
    let at = point(300., 200.);
    let press = |ui: &mut Ui| {
        ui.dispatch(Event::MouseDown { pos: at });
        ui.dispatch(Event::MouseUp { pos: at });
    };
    let first = open(&mut ui, true);
    ui.prepare();
    assert_eq!(ui.overlay_owner(first), page.get());
    press(&mut ui);
    assert_eq!((closed.get(), pressed.get(), ui.overlays().len()), (1, 1, 0));
    assert_eq!(ui.overlay_owner(first), None, "it is closed");
    // One under it that keeps the press.
    open(&mut ui, false);
    open(&mut ui, true);
    ui.prepare();
    press(&mut ui);
    assert_eq!((closed.get(), pressed.get(), ui.overlays().len()), (3, 1, 0));
    let last = open(&mut ui, true);
    ui.let_press_through(last, false);
    ui.prepare();
    press(&mut ui);
    assert_eq!((closed.get(), pressed.get()), (4, 1));
    open(&mut ui, true);
    assert!(key(&mut ui, "escape"));
    assert_eq!((closed.get(), ui.overlays().len()), (5, 0));
}
