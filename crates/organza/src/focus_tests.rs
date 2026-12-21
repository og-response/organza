//! Tab order by tab index, and how a node that Tab skips is left.

use crate::text::FakeText;
use crate::*;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn press_at(ui: &mut Ui, id: NodeId) {
    let centre = ui.bounds(id).unwrap().center();
    ui.dispatch(Event::MouseMove { pos: centre });
    ui.dispatch(Event::MouseDown { pos: centre });
    ui.dispatch(Event::MouseUp { pos: centre });
}

/// Presses Tab once and returns the node that now has the focus.
fn tab(ui: &mut Ui) -> Option<NodeId> {
    ui.key(&Key { name: "tab".into(), ..Default::default() });
    ui.focused()
}

fn shift_tab(ui: &mut Ui) -> Option<NodeId> {
    ui.key(&Key { name: "tab".into(), shift: true, ..Default::default() });
    ui.focused()
}

#[test]
fn tab_visits_nodes_by_index_then_in_tree_order() {
    let (a, b, c, d) = (Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().tab_index(0).slot(&a))
            .child(div().w(50.).h(20.).focusable().tab_index(2).slot(&b))
            .child(div().w(50.).h(20.).focusable().tab_index(1).slot(&c))
            .child(div().w(50.).h(20.).focusable().tab_index(1).slot(&d)),
    );
    let (a, b, c, d) = (a.get().unwrap(), b.get().unwrap(), c.get().unwrap(), d.get().unwrap());
    assert_eq!(tab(&mut ui), Some(a));
    assert_eq!(tab(&mut ui), Some(c), "index 1 comes first, and c precedes d in tree order");
    assert_eq!(tab(&mut ui), Some(d));
    assert_eq!(tab(&mut ui), Some(b));
    assert_eq!(tab(&mut ui), Some(a), "wraps around");
    assert_eq!(shift_tab(&mut ui), Some(b), "Shift-Tab goes back through the same order");
}

#[test]
fn a_negative_index_is_skipped_by_tab_but_takes_a_click_and_focus() {
    let (a, skipped, c) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().slot(&a))
            .child(div().w(50.).h(20.).focusable().tab_index(-1).slot(&skipped))
            .child(div().w(50.).h(20.).focusable().slot(&c)),
    );
    let (a, skipped, c) = (a.get().unwrap(), skipped.get().unwrap(), c.get().unwrap());
    assert_eq!(tab(&mut ui), Some(a));
    assert_eq!(tab(&mut ui), Some(c));
    press_at(&mut ui, skipped);
    assert_eq!(ui.focused(), Some(skipped), "a click focuses it");
    ui.blur();
    ui.focus(skipped);
    assert_eq!(ui.focused(), Some(skipped), "Ui::focus focuses it");
    ui.blur();
    ui.focus_visible(skipped);
    assert_eq!(ui.focused(), Some(skipped), "Ui::focus_visible focuses it");
}

#[test]
fn tab_from_a_skipped_node_goes_to_the_next_visited_node_in_tree_order() {
    let (a, skipped, c, d, last) =
        (Slot::default(), Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().slot(&a))
            .child(div().w(50.).h(20.).focusable().tab_index(-1).slot(&skipped))
            .child(div().w(50.).h(20.).focusable().tab_index(1).slot(&c))
            .child(div().w(50.).h(20.).focusable().slot(&d))
            .child(div().w(50.).h(20.).focusable().tab_index(-1).slot(&last)),
    );
    let (a, skipped, c, d, last) =
        (a.get().unwrap(), skipped.get().unwrap(), c.get().unwrap(), d.get().unwrap(), last.get().unwrap());
    ui.focus(skipped);
    assert_eq!(tab(&mut ui), Some(c), "the next node after it in tree order that Tab visits");
    ui.focus(skipped);
    assert_eq!(shift_tab(&mut ui), Some(a), "Shift-Tab goes to the node before it in tree order");
    ui.focus(last);
    assert_eq!(tab(&mut ui), Some(a), "with no node after it, Tab wraps to the first in order");
    ui.focus(last);
    assert_eq!(shift_tab(&mut ui), Some(d), "Shift-Tab from the last one goes to the nearest visited one before it");
}

#[test]
fn a_tab_index_on_a_node_that_is_not_focusable_does_nothing() {
    let (plain, a) = (Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).tab_index(5).slot(&plain))
            .child(div().w(50.).h(20.).focusable().slot(&a)),
    );
    let a = a.get().unwrap();
    assert_eq!(tab(&mut ui), Some(a));
    assert_eq!(tab(&mut ui), Some(a), "the only focusable node, so Tab stays on it");
    assert_ne!(ui.focused(), plain.get());
}

#[test]
fn the_index_sorts_within_one_focus_root_and_the_roots_keep_their_order() {
    let (page, page_late) = (Slot::default(), Slot::default());
    let (m1, m2) = (Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().tab_index(9).slot(&page))
            .child(div().w(50.).h(20.).focusable().slot(&page_late)),
    );
    let (page, page_late) = (page.get().unwrap(), page_late.get().unwrap());
    ui.open_overlay(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().tab_index(2).slot(&m1))
            .child(div().w(50.).h(20.).focusable().tab_index(1).slot(&m2)),
        Overlay { modal: true, ..Default::default() },
    );
    let (m1, m2) = (m1.get().unwrap(), m2.get().unwrap());
    assert_eq!(tab(&mut ui), Some(m2), "a modal root shuts out the page");
    assert_eq!(tab(&mut ui), Some(m1));
    assert_eq!(tab(&mut ui), Some(m2));
    assert_ne!(ui.focused(), Some(page));
    assert_ne!(ui.focused(), Some(page_late));
}

#[test]
fn a_page_keeps_its_own_index_order_before_a_non_modal_overlay() {
    let (page, page_late, overlay_node) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().w(50.).h(20.).focusable().tab_index(9).slot(&page))
            .child(div().w(50.).h(20.).focusable().slot(&page_late)),
    );
    let (page, page_late) = (page.get().unwrap(), page_late.get().unwrap());
    ui.open_overlay(div().w(50.).h(20.).focusable().slot(&overlay_node), Overlay::default());
    let overlay_node = overlay_node.get().unwrap();
    assert_eq!(tab(&mut ui), Some(page_late));
    assert_eq!(tab(&mut ui), Some(page));
    assert_eq!(tab(&mut ui), Some(overlay_node));
}

#[test]
fn a_click_by_the_keyboard_has_the_modifiers_of_its_key_and_leaves_the_held_ones() {
    let (seen, button) = (std::rc::Rc::new(std::cell::RefCell::new(Vec::new())), Slot::default());
    let log = seen.clone();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .w(50.)
                .h(20.)
                .focusable()
                .slot(&button)
                .on_click(move |ui: &mut Ui, _| log.borrow_mut().push(ui.modifiers())),
        ),
    );
    ui.focus(button.get().unwrap());
    let held = KeyModifiers { option: true, ..Default::default() };
    ui.set_modifiers(held);
    let shift = KeyModifiers { shift: true, ..Default::default() };
    for name in ["enter", "space"] {
        assert!(ui.key(&Key { name: name.into(), shift: true, ..Default::default() }));
        assert!(ui.key(&Key { name: name.into(), ..Default::default() }));
    }
    assert_eq!(*seen.borrow(), [shift, KeyModifiers::default(), shift, KeyModifiers::default()]);
    assert_eq!(ui.modifiers(), held);
}
