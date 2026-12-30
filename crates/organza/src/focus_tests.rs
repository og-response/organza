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
fn after_escape_tab_goes_on_from_the_input_that_had_the_focus() {
    let slots = [Slot::default(), Slot::default()];
    let inputs = div().child(text_input("a").multiline().slot(&slots[0])).child(text_input("b").slot(&slots[1]));
    let mut ui = ui_of(inputs.child(text_input("c")));
    let [first, second] = slots.each_ref().map(|slot| slot.get());
    let escape = Key { name: "escape".into(), ..Key::default() };
    ui.focus(first.unwrap());
    assert!(ui.key(&escape));
    assert_eq!(ui.focused(), None);
    assert_eq!(tab(&mut ui), second, "an input that uses Tab itself holds no one");
    ui.key(&escape);
    assert_eq!(shift_tab(&mut ui), first);
    ui.focus(second.unwrap());
    ui.blur();
    ui.remove(second.unwrap());
    assert_eq!(tab(&mut ui), first, "from the start when that node is gone");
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

type Told = std::rc::Rc<std::cell::RefCell<Vec<(&'static str, bool)>>>;

fn hears(el: El, name: &'static str, told: &Told) -> El {
    let told = told.clone();
    el.on_focus_visible(move |_, _, on| told.borrow_mut().push((name, on)))
}

#[test]
fn on_focus_visible_tells_of_a_focus_that_shows_in_the_node_or_below_it() {
    let (told, a, b) = (Told::default(), Slot::default(), Slot::default());
    let node = |slot: &Slot| div().w(50.).h(20.).focusable().slot(slot);
    let row = div().child(hears(node(&a), "a", &told)).child(hears(node(&b), "b", &told));
    let mut ui = ui_of(div().size_full().child(hears(row, "row", &told)).child(node(&Slot::default())));
    let (a, b) = (a.get().unwrap(), b.get().unwrap());
    let after = |ui: &mut Ui| {
        ui.prepare();
        std::mem::take(&mut *told.borrow_mut())
    };
    tab(&mut ui);
    assert!(ui.wants_frame(), "the handlers run in a frame, though nothing is painted anew");
    assert_eq!(after(&mut ui), [("row", true), ("a", true)], "from the outside in");
    assert_eq!(after(&mut ui), [], "once");
    tab(&mut ui);
    assert_eq!(after(&mut ui), [("a", false), ("b", true)], "the row still holds it");
    tab(&mut ui);
    assert_eq!(after(&mut ui), [("b", false), ("row", false)], "from the inside out");
    press_at(&mut ui, a);
    assert_eq!((ui.focused(), after(&mut ui)), (Some(a), vec![]), "a click shows no focus");
    ui.focus_visible(a);
    ui.focus_visible(b);
    assert_eq!(after(&mut ui), [("row", true), ("b", true)], "what is gone by the frame is not told");
    press_at(&mut ui, b);
    assert_eq!(after(&mut ui), [("b", false), ("row", false)], "a click ends it");
    ui.focus_visible(b);
    ui.prepare();
    ui.remove(b);
    assert_eq!(after(&mut ui)[2..], [("row", false)], "removed with the focus in it");
}

#[test]
fn a_focus_handler_may_move_the_focus_and_remove_its_node() {
    let (a, b) = (Slot::default(), Slot::default());
    let next = b.clone();
    let node = || div().w(50.).h(20.).focusable();
    let mut ui = ui_of(
        div()
            .size_full()
            .child(node().slot(&a).on_focus_visible(move |ui, _, on| {
                if on {
                    ui.focus_visible(next.get().unwrap());
                }
            }))
            .child(node().slot(&b).on_focus_visible(|ui, id, _| ui.remove(id))),
    );
    let b = b.get().unwrap();
    tab(&mut ui);
    ui.prepare();
    assert!(!ui.is_live(b));
    assert_eq!(ui.focused(), None);
    ui.prepare();
    assert!(!ui.wants_frame());
}

#[test]
fn the_last_press_says_whether_the_keyboard_is_used() {
    let slot = Slot::default();
    let mut ui = ui_of(div().size_full().child(text_input("").w(50.).h(20.).slot(&slot)));
    assert!(!ui.used_keyboard());
    tab(&mut ui);
    assert!(ui.used_keyboard());
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert!(ui.used_keyboard(), "a move presses nothing");
    press_at(&mut ui, slot.get().unwrap());
    assert!(!ui.used_keyboard());
    ui.edit(EditCommand::Insert("a".into()));
    assert!(ui.used_keyboard());
}
