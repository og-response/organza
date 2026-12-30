//! The access tree, rule by rule, on the headless `FakeText` backend.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::text::FakeText;
use crate::*;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn labelled(label: &str) -> El {
    div().role(Role::Group).access_label(label)
}

fn listed(ui: &Ui, id: NodeId) -> Option<AccessNode> {
    ui.access_tree().into_iter().find(|a| a.id == id)
}

fn labels(ui: &Ui) -> Vec<String> {
    ui.access_tree().into_iter().map(|a| a.label).collect()
}

fn roles(ui: &Ui) -> Vec<Role> {
    ui.access_tree().into_iter().map(|a| a.role).collect()
}

fn kid(ui: &Ui, id: NodeId, index: usize) -> NodeId {
    ui.children(id)[index]
}

#[test]
fn the_page_is_listed_first_and_then_the_overlays_from_the_bottom_up() {
    let mut ui = ui_of(labelled("page"));
    let a = ui.open_overlay(labelled("a"), Overlay::default());
    let b = ui.open_overlay(labelled("b"), Overlay::default());
    let ids: Vec<NodeId> = ui.access_tree().iter().map(|n| n.id).collect();
    assert_eq!(ids, vec![ui.root(), a, b]);
    assert_eq!(listed(&ui, a).and_then(|n| n.parent), None);
}

#[test]
fn with_a_modal_open_only_the_modal_and_the_overlays_above_it_are_listed() {
    let mut ui = ui_of(labelled("page"));
    let _under = ui.open_overlay(labelled("under"), Overlay::default());
    let modal = ui.open_overlay(labelled("modal"), Overlay { modal: true, ..Default::default() });
    let above = ui.open_overlay(labelled("above"), Overlay::default());
    let ids: Vec<NodeId> = ui.access_tree().iter().map(|n| n.id).collect();
    assert_eq!(ids, vec![modal, above]);
}

#[test]
fn a_parent_is_the_nearest_listed_ancestor() {
    let ui_root = div().child(div().child(labelled("outer").child(div().child(labelled("inner")))));
    let ui = ui_of(ui_root);
    let outer = kid(&ui, kid(&ui, ui.root(), 0), 0);
    let inner = kid(&ui, kid(&ui, outer, 0), 0);
    assert_eq!(listed(&ui, inner).and_then(|n| n.parent), Some(outer));
    assert_eq!(listed(&ui, outer).and_then(|n| n.parent), None);
    assert_eq!(labels(&ui), vec!["outer", "inner"]);
}

#[test]
fn a_hidden_node_takes_its_subtree_with_it() {
    let ui = ui_of(div().child(div().hidden().child(labelled("gone"))).child(labelled("here")));
    assert_eq!(labels(&ui), vec!["here"]);
}

#[test]
fn an_access_hidden_node_takes_its_subtree_with_it() {
    let ui = ui_of(div().child(div().access_hidden().child(labelled("gone"))).child(labelled("here")));
    assert_eq!(labels(&ui), vec!["here"]);
}

#[test]
fn a_node_scaled_to_zero_or_to_a_bad_number_is_skipped_and_a_positive_scale_is_not() {
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        let ui = ui_of(div().child(labelled("gone").scale(scale)));
        assert!(labels(&ui).is_empty(), "scale {scale} is skipped");
    }
    let ui = ui_of(div().child(labelled("half").scale(0.5)));
    assert_eq!(labels(&ui), vec!["half"]);
}

#[test]
fn content_cut_off_by_its_clip_is_still_listed() {
    let ui = ui_of(div().w(10.).h(10.).overflow_hidden().child(labelled("cut").w(100.).h(100.)));
    assert_eq!(labels(&ui), vec!["cut"]);
}

#[test]
fn a_labelled_node_is_a_group_and_a_node_with_a_role_keeps_it() {
    let ui = ui_of(div().child(div().access_label("plain")).child(div().role(Role::Heading).access_label("title")));
    assert_eq!(roles(&ui), vec![Role::Group, Role::Heading]);
}

#[test]
fn a_focusable_node_is_a_group_and_a_plain_node_is_not_listed() {
    let ui = ui_of(div().child(div().focusable()).child(div()));
    assert_eq!(roles(&ui), vec![Role::Group]);
    assert!(ui.access_tree()[0].focusable);
}

#[test]
fn a_node_with_an_on_click_handler_is_a_button() {
    let ui = ui_of(div().child(div().on_click(|_, _| {}).child(text("Save"))));
    assert_eq!(roles(&ui), vec![Role::Button]);
}

#[test]
fn a_text_node_with_text_is_text_and_an_empty_one_is_not_listed() {
    let ui = ui_of(div().child(text("Hi")).child(text("")));
    assert_eq!(roles(&ui), vec![Role::Text]);
    assert_eq!(labels(&ui), vec!["Hi"]);
}

#[test]
fn a_text_input_is_a_text_field_and_a_multi_line_one_a_text_area() {
    let ui = ui_of(div().child(text_input("a")).child(text_input("b").multiline()));
    assert_eq!(roles(&ui), vec![Role::TextField, Role::TextArea]);
}

#[test]
fn a_text_inputs_own_field_is_not_listed() {
    let ui = ui_of(div().child(text_input("abc")));
    assert_eq!(roles(&ui), vec![Role::TextField]);
}

#[test]
fn a_set_role_wins_over_the_automatic_one() {
    let ui = ui_of(div().child(div().on_click(|_, _| {}).role(Role::Heading).access_label("h").child(text("h"))));
    assert_eq!(roles(&ui), vec![Role::Heading]);
}

#[test]
fn a_plain_page_root_is_not_listed() {
    let ui = ui_of(div().child(labelled("x")));
    assert_eq!(labels(&ui), vec!["x"]);
    assert_eq!(ui.access_tree().len(), 1);
}

#[test]
fn a_leaf_role_lists_nothing_under_it() {
    let ui = ui_of(div().role(Role::Button).access_label("b").child(div().role(Role::Link).access_label("l")));
    assert_eq!(roles(&ui), vec![Role::Button]);
}

#[test]
fn a_button_from_an_on_click_that_holds_a_focusable_node_is_a_group_with_it() {
    let ui = ui_of(div().child(div().on_click(|_, _| {}).child(div().focusable().access_label("inner"))));
    assert_eq!(roles(&ui), vec![Role::Group, Role::Group]);
}

#[test]
fn a_button_from_an_on_click_that_holds_a_handler_or_a_role_is_a_group() {
    let by_click = ui_of(div().child(div().on_click(|_, _| {}).child(div().on_click(|_, _| {}))));
    assert_eq!(roles(&by_click), vec![Role::Group, Role::Button]);
    let by_role = ui_of(div().child(div().on_click(|_, _| {}).child(div().role(Role::Link).access_label("l"))));
    assert_eq!(roles(&by_role), vec![Role::Group, Role::Link]);
}

#[test]
fn a_hidden_node_inside_an_on_click_button_does_not_make_it_a_group() {
    let ui = ui_of(div().child(div().on_click(|_, _| {}).child(div().hidden().role(Role::Link)).child(text("Save"))));
    assert_eq!(roles(&ui), vec![Role::Button]);
}

#[test]
fn a_set_label_wins_even_when_empty() {
    let ui = ui_of(div().role(Role::Button).access_label("").child(text("Save")));
    assert_eq!(labels(&ui), vec![""]);
}

#[test]
fn a_field_with_no_name_of_its_own_takes_that_of_its_box() {
    let page = div()
        .child(div().access_label("Width").child(text_input("4")))
        .child(div().access_label("Address").child(text_input("").placeholder("Street")))
        .child(text_input(""));
    let ui = ui_of(page);
    let fields: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::TextField).map(|n| n.label).collect();
    assert_eq!(fields, ["Width", "Street", ""]);
    let ui = ui_of(text_input("").role(Role::TextField).access_help("alone"));
    assert!(ui.access_tree().iter().all(|n| n.label.is_empty()), "a page that is a field has no box");
}

#[test]
fn a_text_is_labelled_by_its_text_and_a_field_by_its_placeholder() {
    let ui = ui_of(
        div()
            .child(text("Hi"))
            .child(text_input("").placeholder("Name"))
            .child(text_input("").multiline().placeholder("Notes")),
    );
    assert_eq!(labels(&ui), vec!["Hi", "Name", "Notes"]);
}

#[test]
fn a_button_is_labelled_by_its_shown_texts_joined_by_a_space() {
    let ui = ui_of(
        div()
            .child(div().on_click(|_, _| {}).child(text("Save")).child(text("now").access_hidden()).child(text("all"))),
    );
    assert_eq!(labels(&ui), vec!["Save all"]);
}

#[test]
fn a_heading_and_an_image_are_labelled_by_their_texts() {
    let ui = ui_of(
        div().child(div().role(Role::Heading).child(text("Title"))).child(div().role(Role::Image).child(text("alt"))),
    );
    assert_eq!(labels(&ui), vec!["Title", "alt"]);
}

#[test]
fn a_group_has_no_label_from_its_texts() {
    let ui = ui_of(div().role(Role::Group).child(text("x")));
    assert_eq!(labels(&ui), vec!["", "x"]);
}

#[test]
fn a_text_field_has_its_text_as_value_and_it_follows_the_text() {
    let mut ui = ui_of(div().child(text_input("abc")));
    let field = kid(&ui, ui.root(), 0);
    assert_eq!(listed(&ui, field).map(|n| n.value), Some(AccessValue::Text("abc".into())));
    ui.set_input_text(field, "xyz");
    assert_eq!(listed(&ui, field).map(|n| n.value), Some(AccessValue::Text("xyz".into())));
}

#[test]
fn a_pop_up_button_has_its_shown_texts_as_value_and_none_when_empty() {
    let ui = ui_of(
        div()
            .child(div().role(Role::PopUpButton).focusable().on_click(|_, _| {}).child(text("Medium")))
            .child(div().role(Role::PopUpButton).focusable().child(text(""))),
    );
    let values: Vec<AccessValue> = ui.access_tree().into_iter().map(|n| n.value).collect();
    assert_eq!(values, vec![AccessValue::Text("Medium".into()), AccessValue::None]);
}

#[test]
fn a_set_value_wins_and_other_roles_have_none() {
    let ui = ui_of(
        div()
            .child(div().role(Role::Group).access_value(AccessValue::Text("x".into())))
            .child(div().role(Role::Button).on_click(|_, _| {}).child(text("b"))),
    );
    let values: Vec<AccessValue> = ui.access_tree().into_iter().map(|n| n.value).collect();
    assert_eq!(values, vec![AccessValue::Text("x".into()), AccessValue::None]);
}

#[test]
fn the_help_is_the_set_help_or_empty() {
    let ui = ui_of(div().child(labelled("a").access_help("tip")).child(labelled("b")));
    let helps: Vec<String> = ui.access_tree().into_iter().map(|n| n.help).collect();
    assert_eq!(helps, vec!["tip", ""]);
}

#[test]
fn access_setters_add_up_and_the_later_one_wins() {
    let ui = ui_of(div().role(Role::Group).access_label("first").access_help("tip").access_label("second"));
    let a = ui.access(ui.root()).expect("set");
    assert_eq!((a.role, a.label.as_deref(), a.help.as_deref()), (Some(Role::Group), Some("second"), Some("tip")));
}

#[test]
fn an_access_set_to_its_defaults_is_no_access() {
    let ui = ui_of(div().access_value(AccessValue::None));
    assert!(ui.access(ui.root()).is_none());
}

#[test]
fn the_bounds_are_where_the_node_is_drawn() {
    let ui = ui_of(div().child(labelled("half").w(100.).h(50.).scale(0.5)));
    let n = listed(&ui, kid(&ui, ui.root(), 0)).expect("listed");
    assert_eq!(n.bounds, Rect::new(25., 12.5, 50., 25.));
}

#[test]
fn focusable_and_focused_follow_the_core() {
    let mut ui = ui_of(div().child(div().focusable().access_label("f")));
    let f = kid(&ui, ui.root(), 0);
    assert_eq!(listed(&ui, f).map(|n| (n.focusable, n.focused)), Some((true, false)));
    ui.focus(f);
    assert_eq!(listed(&ui, f).map(|n| n.focused), Some(true));
}

#[test]
fn can_press_is_true_for_a_node_with_an_on_click_handler() {
    let ui = ui_of(div().child(div().on_click(|_, _| {})).child(labelled("g")));
    let presses: Vec<bool> = ui.access_tree().into_iter().map(|n| n.can_press).collect();
    assert_eq!(presses, vec![true, false]);
}

#[test]
fn can_adjust_is_true_for_a_slider_with_a_key_handler() {
    let ui = ui_of(
        div()
            .child(div().role(Role::Slider).on_key(|_, _, _| true))
            .child(div().role(Role::Slider))
            .child(div().role(Role::Group).on_key(|_, _, _| true)),
    );
    let adjust: Vec<bool> = ui.access_tree().into_iter().map(|n| n.can_adjust).collect();
    assert_eq!(adjust, vec![true, false, false]);
}

#[test]
fn access_press_clicks_without_moving_the_focus() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let mut ui = ui_of(
        div()
            .child(div().role(Role::Button).focusable().on_click(move |_, _| c.set(c.get() + 1)))
            .child(div().focusable().access_label("other")),
    );
    let (button, other) = (kid(&ui, ui.root(), 0), kid(&ui, ui.root(), 1));
    ui.focus(other);
    assert!(ui.access_press(button));
    assert_eq!(clicks.get(), 1);
    assert_eq!(ui.focused(), Some(other));
}

#[test]
fn access_press_is_false_for_a_node_that_is_not_listed_or_cannot_be_pressed() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let mut ui = ui_of(
        div()
            .child(div().hidden().on_click(move |_, _| c.set(c.get() + 1)))
            .child(labelled("g"))
            .child(div().role(Role::Button).child(div().on_click(|_, _| {}))),
    );
    let hidden = kid(&ui, ui.root(), 0);
    let group = kid(&ui, ui.root(), 1);
    assert!(!ui.access_press(hidden));
    assert!(!ui.access_press(group));
    assert_eq!(clicks.get(), 0);
    ui.remove(group);
    assert!(!ui.access_press(group), "a stale id does nothing");
}

#[test]
fn access_press_does_not_fail_when_the_handler_removes_its_node() {
    let mut ui = ui_of(div().child(div().role(Role::Button).on_click(|ui, id| ui.remove(id))));
    let b = kid(&ui, ui.root(), 0);
    assert!(ui.access_press(b));
    assert!(!ui.is_live(b));
}

#[test]
fn access_adjust_sends_right_for_up_and_left_for_down_to_the_own_handler_only() {
    let keys = Rc::new(RefCell::new(Vec::new()));
    let parent_calls = Rc::new(Cell::new(0));
    let (k, p) = (keys.clone(), parent_calls.clone());
    let mut ui = ui_of(
        div()
            .on_key(move |_, _, _| {
                p.set(p.get() + 1);
                true
            })
            .child(div().role(Role::Slider).on_key(move |_, _, key| {
                k.borrow_mut().push(key.name.clone());
                true
            })),
    );
    let slider = kid(&ui, ui.root(), 0);
    assert!(ui.access_adjust(slider, true));
    assert!(ui.access_adjust(slider, false));
    assert_eq!(*keys.borrow(), vec!["right".to_string(), "left".to_string()]);
    assert_eq!(parent_calls.get(), 0);
}

#[test]
fn access_adjust_is_false_when_the_handler_does_not_use_the_key_or_the_node_cannot_adjust() {
    let mut ui = ui_of(
        div()
            .child(div().role(Role::Slider).on_key(|_, _, _| false))
            .child(div().role(Role::Group).on_key(|_, _, _| true)),
    );
    let (slider, group) = (kid(&ui, ui.root(), 0), kid(&ui, ui.root(), 1));
    assert!(!ui.access_adjust(slider, true));
    assert!(!ui.access_adjust(group, true));
}

#[test]
fn access_set_text_replaces_the_text_with_the_caret_at_the_end_and_calls_on_change_once() {
    let changes = Rc::new(Cell::new(0));
    let c = changes.clone();
    let mut ui = ui_of(div().child(text_input("a").on_change(move |_, _| c.set(c.get() + 1))));
    let field = kid(&ui, ui.root(), 0);
    assert!(ui.access_set_text(field, "bc"));
    assert_eq!(ui.input_text(field), Some("bc"));
    assert_eq!(ui.input_selection(field), Some(2..2));
    assert_eq!(changes.get(), 1);
}

#[test]
fn access_set_text_with_the_same_text_is_true_and_calls_nothing() {
    let changes = Rc::new(Cell::new(0));
    let c = changes.clone();
    let mut ui = ui_of(div().child(text_input("a").on_change(move |_, _| c.set(c.get() + 1))));
    let field = kid(&ui, ui.root(), 0);
    assert!(ui.access_set_text(field, "a"));
    assert_eq!(changes.get(), 0);
}

#[test]
fn access_set_text_keeps_one_line_in_a_single_line_input_and_newlines_in_a_multi_line_one() {
    let mut ui = ui_of(div().child(text_input("")).child(text_input("").multiline()));
    let (single, multi) = (kid(&ui, ui.root(), 0), kid(&ui, ui.root(), 1));
    ui.access_set_text(single, "x\ny");
    ui.access_set_text(multi, "x\ny");
    assert_eq!(ui.input_text(single), Some("x y"));
    assert_eq!(ui.input_text(multi), Some("x\ny"));
}

#[test]
fn access_set_text_is_false_for_a_node_that_is_not_a_text_input_or_not_listed() {
    let mut ui = ui_of(div().child(div().role(Role::Button).child(text_input("keep"))).child(div().role(Role::Group)));
    let inside = kid(&ui, kid(&ui, ui.root(), 0), 0);
    let group = kid(&ui, ui.root(), 1);
    assert!(!ui.access_set_text(inside, "x"));
    assert!(!ui.access_set_text(group, "x"));
    assert_eq!(ui.input_text(inside), Some("keep"));
}

#[test]
fn access_tree_does_not_ask_for_a_frame() {
    let ui = ui_of(labelled("page"));
    assert!(!ui.wants_frame());
    let _ = ui.access_tree();
    assert!(!ui.wants_frame());
}

#[test]
fn set_access_asks_for_a_frame_and_stale_ids_do_nothing() {
    let mut ui = ui_of(div().child(labelled("x")));
    let x = kid(&ui, ui.root(), 0);
    assert!(!ui.wants_frame());
    ui.set_access(x, |a| a.label = Some("y".into()));
    assert!(ui.wants_frame());
    ui.prepare();
    ui.set_access(x, |a| a.label = Some("y".into()));
    assert!(!ui.wants_frame(), "nothing changed");
    ui.remove(x);
    ui.set_access(x, |a| a.label = Some("z".into()));
    assert!(ui.access(x).is_none());
}

#[test]
fn access_returns_what_was_set_on_the_node() {
    let mut ui = ui_of(div().child(div().access_label("a")));
    let n = kid(&ui, ui.root(), 0);
    assert_eq!(ui.access(n).and_then(|a| a.label.clone()), Some("a".into()));
    ui.set_access(n, |a| a.help = Some("tip".into()));
    assert_eq!(ui.access(n).and_then(|a| a.help.clone()), Some("tip".into()));
    assert_eq!(ui.access(kid(&ui, ui.root(), 0)).map(|a| a.hidden), Some(false));
}

#[test]
fn a_handler_that_removes_a_sibling_during_a_press_does_not_panic() {
    let mut ui = ui_of(
        div()
            .child(div().role(Role::Button).on_click(|ui, _| {
                let sibling = ui.children(ui.root())[1];
                ui.remove(sibling);
            }))
            .child(labelled("sibling")),
    );
    let b = kid(&ui, ui.root(), 0);
    assert!(ui.access_press(b));
    assert_eq!(ui.children(ui.root()).len(), 1);
}

#[test]
fn role_is_copy_and_eq() {
    fn copy_eq<T: Copy + Eq>() {}
    copy_eq::<Role>();
}

#[test]
fn a_page_root_with_a_click_or_focus_but_no_role_or_label_is_not_listed() {
    let clicky = ui_of(div().on_click(|_, _| {}).child(labelled("a")));
    assert_eq!(labels(&clicky), vec!["a"]);
    assert_eq!(listed(&clicky, kid(&clicky, clicky.root(), 0)).and_then(|n| n.parent), None);
    let focusable = ui_of(div().focusable().child(labelled("b")));
    assert_eq!(labels(&focusable), vec!["b"]);
    let input = ui_of(text_input("x").child(labelled("c")));
    assert_eq!(labels(&input), vec!["c"]);
}

#[test]
fn a_page_root_with_a_label_is_a_group_and_with_a_role_keeps_it() {
    let labelled_root = ui_of(div().on_click(|_, _| {}).access_label("page").child(labelled("a")));
    assert_eq!(roles(&labelled_root), vec![Role::Group, Role::Group]);
    let role_root = ui_of(div().on_click(|_, _| {}).role(Role::Heading).child(labelled("a")));
    assert_eq!(roles(&role_root), vec![Role::Heading]);
}

#[test]
fn an_overlay_host_with_a_click_but_no_role_or_label_is_not_listed() {
    let mut ui = ui_of(labelled("page"));
    let host = ui.id(ui.overlay_host);
    ui.nodes[ui.overlay_host as usize].rare.handlers =
        Some(Box::new(crate::tree::Handlers { on_click: Some(Box::new(|_, _| {})), ..Default::default() }));
    let o = ui.open_overlay(labelled("o"), Overlay::default());
    let found: Vec<(NodeId, Option<NodeId>)> = ui.access_tree().iter().map(|n| (n.id, n.parent)).collect();
    assert!(!found.iter().any(|(id, _)| *id == host), "the host is not listed");
    assert_eq!(found, vec![(ui.root(), None), (o, None)]);
}

#[test]
fn an_overlay_host_with_a_role_is_listed_and_parents_its_overlays() {
    let mut ui = ui_of(labelled("page"));
    let host = ui.id(ui.overlay_host);
    ui.set_access(host, |a| a.role = Some(Role::Group));
    let o = ui.open_overlay(labelled("o"), Overlay::default());
    assert_eq!(listed(&ui, host).and_then(|n| n.parent), None);
    assert_eq!(listed(&ui, o).and_then(|n| n.parent), Some(host));
}

#[test]
fn access_at_is_the_listed_node_under_the_point_or_its_nearest_listed_ancestor() {
    let ui = ui_of(div().size_full().child(labelled("group").w(100.).h(100.).child(div().w(50.).h(50.))));
    let group = kid(&ui, ui.root(), 0);
    let before = ui.access_tree();
    assert_eq!(
        ui.access_at(point(10., 10.)),
        Some(group),
        "the plain node under the point is not listed, so its group is"
    );
    assert_eq!(ui.access_at(point(70., 70.)), Some(group), "the group itself");
    assert_eq!(ui.access_at(point(150., 150.)), None, "the page root under the point is not listed and has no parent");
    assert_eq!(ui.access_tree(), before, "changes nothing");
}

#[test]
fn access_at_skips_an_access_hidden_node_to_the_listed_ancestor() {
    let ui = ui_of(
        div()
            .size_full()
            .child(labelled("group").w(100.).h(100.).child(div().w(50.).h(50.).role(Role::Button).access_hidden())),
    );
    assert_eq!(ui.access_at(point(10., 10.)), Some(kid(&ui, ui.root(), 0)));
}

#[test]
fn access_at_of_a_stale_or_unhit_point_is_none() {
    let ui = ui_of(div().w(10.).h(10.));
    assert_eq!(ui.access_at(point(500., 500.)), None);
}

#[test]
fn a_press_and_an_adjustment_by_a_screen_reader_hold_no_modifiers() {
    let seen: Rc<RefCell<Vec<KeyModifiers>>> = Rc::default();
    let (press, slide) = (Slot::default(), Slot::default());
    let (clicks, keys) = (seen.clone(), seen.clone());
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().size(20.).on_click(move |ui, _| clicks.borrow_mut().push(ui.modifiers())).slot(&press))
            .child(
                div()
                    .size(20.)
                    .role(Role::Slider)
                    .focusable()
                    .on_key(move |ui, _, _| {
                        keys.borrow_mut().push(ui.modifiers());
                        true
                    })
                    .slot(&slide),
            ),
    );
    let held = KeyModifiers { shift: true, option: true, ..Default::default() };
    ui.set_modifiers(held);
    assert!(ui.access_press(press.get().unwrap()));
    assert!(ui.access_adjust(slide.get().unwrap(), true));
    assert_eq!(*seen.borrow(), [KeyModifiers::default(); 2]);
    assert_eq!(ui.modifiers(), held, "the keys are still held for the next click");
}

#[test]
fn a_disabled_node_is_listed_and_takes_no_press() {
    let pressed = Rc::new(Cell::new(false));
    let press = pressed.clone();
    let slot = Slot::default();
    let save = div().role(Role::Button).access_label("Save").on_click(move |_, _| press.set(true)).slot(&slot);
    let mut ui = ui_of(div().child(save.access_disabled()));
    let id = slot.get().unwrap();
    let node = listed(&ui, id).unwrap();
    assert!(node.disabled && !node.can_press);
    assert!(!ui.access_press(id) && !pressed.get());
    ui.set_access(id, |a| a.disabled = false);
    assert!(ui.access_press(id) && pressed.get());
}

#[test]
fn a_list_item_that_selects_at_the_press_can_be_pressed_without_a_pointer() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let slots = [Slot::default(), Slot::default()];
    let press = |slot: &Slot, role| {
        let seen = seen.clone();
        div().slot(slot).role(role).access_label("a").w(100.).h(20.).on_press(move |_, _, press| {
            seen.borrow_mut().push(press);
            true
        })
    };
    let item = press(&slots[1], Role::ListItem);
    let mut ui = ui_of(div().pt(40.).child(press(&slots[0], Role::List).child(item)));
    ui.set_modifiers(KeyModifiers { command: true, ..Default::default() });
    let [list, item] = slots.map(|slot| slot.get().unwrap());
    assert!(!listed(&ui, list).unwrap().can_press && !ui.access_press(list), "a list is not something to press");
    assert!(listed(&ui, item).unwrap().can_press && ui.access_press(item));
    let want = PressEvent {
        button: PointerButton::Primary,
        count: 1,
        modifiers: KeyModifiers::default(),
        pos: point(50., 50.),
        local: point(50., 10.),
    };
    assert_eq!(*seen.borrow(), [want]);
}

#[test]
fn an_item_that_only_hears_of_any_press_is_nothing_to_press() {
    let slot = Slot::default();
    let item = div().slot(&slot).role(Role::ListItem).on_any_press(|_, _, _| {}).child(text("a"));
    let mut ui = ui_of(div().child(div().role(Role::List).child(item)));
    let item = slot.get().unwrap();
    assert!(!listed(&ui, item).unwrap().can_press && !ui.access_press(item));
}

#[test]
fn a_list_says_which_of_its_items_are_selected() {
    let item = |name: &str, on: bool| div().role(Role::ListItem).access_selected(on).child(text(name));
    let mut ui = ui_of(div().child(div().role(Role::List).child(item("a", true)).child(item("b", false))));
    let list = kid(&ui, ui.root(), 0);
    let chosen = |ui: &Ui| ui.access_tree().iter().filter(|n| n.selected).map(|n| n.label.clone()).collect::<Vec<_>>();
    assert_eq!(roles(&ui), [Role::List, Role::ListItem, Role::ListItem]);
    assert_eq!(chosen(&ui), ["a"]);
    ui.set_access(kid(&ui, list, 1), |a| a.selected = true);
    assert_eq!(chosen(&ui), ["a", "b"]);
}

#[test]
fn a_list_item_lists_what_is_under_it_only_when_it_holds_a_control() {
    let plain = div().role(Role::ListItem).child(text("name")).child(text("size"));
    let busy = div().role(Role::ListItem).child(text("name")).child(div().on_click(|_, _| {}).child(text("Remove")));
    let ui = ui_of(div().role(Role::List).child(plain).child(busy));
    assert_eq!(labels(&ui), ["", "name size", "name Remove", "name", "Remove"]);
}

#[test]
fn tabs_and_radio_buttons_are_listed_under_their_group_with_their_words_and_state() {
    for (group, item) in [(Role::TabList, Role::Tab), (Role::RadioGroup, Role::RadioButton)] {
        let choice = |on| div().role(item).access_value(AccessValue::Toggled(on)).on_press(|_, _, _| true);
        let ui =
            ui_of(div().child(
                div().role(group).child(choice(true).child(text("One"))).child(choice(false).child(text("Two"))),
            ));
        let tree = ui.access_tree();
        assert_eq!(roles(&ui), [group, item, item]);
        assert_eq!((tree[1].label.as_str(), tree[2].label.as_str()), ("One", "Two"));
        assert!(tree[1].can_press && tree[1].parent == Some(tree[0].id));
    }
}

#[test]
fn a_status_says_its_words_and_lists_what_it_holds_to_press() {
    let plain = ui_of(div().child(div().role(Role::Status).child(text("Saved"))));
    assert_eq!((roles(&plain), labels(&plain)), (vec![Role::Status], vec!["Saved".to_string()]));
    let undo = text("Undo").focusable().on_click(|_, _| {}).role(Role::Button);
    let ui = ui_of(div().child(div().role(Role::Status).child(text("Deleted")).child(undo)));
    assert_eq!(roles(&ui), [Role::Status, Role::Text, Role::Button]);
}

#[test]
fn whether_a_node_is_open_is_none_until_the_app_says_so() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui_of(
        div().child(div().role(Role::Button).access_expanded(false).slot(&a)).child(div().role(Role::Button).slot(&b)),
    );
    let (a, b) = (a.get().unwrap(), b.get().unwrap());
    let open = |ui: &Ui, id| listed(ui, id).unwrap().expanded;
    assert_eq!((open(&ui, a), open(&ui, b)), (Some(false), None));
    ui.set_access(a, |access| access.expanded = Some(true));
    assert_eq!(open(&ui, a), Some(true));
}

#[test]
fn a_changed_tab_index_changes_where_tab_stops() {
    let slots: [Slot; 3] = Default::default();
    let mut ui = ui_of(div().children(slots.iter().map(|s| div().focusable().tab_index(-1).slot(s))));
    let ids: Vec<NodeId> = slots.iter().map(|s| s.get().unwrap()).collect();
    ui.set_tab_index(ids[1], 0);
    ui.focus_next();
    assert_eq!(ui.focused(), Some(ids[1]));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(ids[1]), "it is the only stop");
}

#[test]
fn a_node_that_a_screen_reader_comes_to_is_scrolled_into_view_and_the_focus_stays() {
    let (area, last, button) = (Slot::default(), Slot::default(), Slot::default());
    let rows = (0..10).map(|i| div().h(20.).flex_shrink_0().child(text(format!("Row {i}"))));
    let rows = div().flex_col().children(rows).child(text("Last").slot(&last));
    let mut ui = ui_of(
        div()
            .flex_col()
            .child(div().focusable().role(Role::Button).slot(&button))
            .child(div().h(40.).w(100.).overflow_y_scroll().slot(&area).child(rows)),
    );
    let (area, last, button) = (area.get().unwrap(), last.get().unwrap(), button.get().unwrap());
    ui.focus(button);
    assert_eq!(ui.seen_bounds(last), None, "it is below what the area shows");
    assert!(ui.access_show(last));
    ui.prepare();
    assert_eq!(ui.seen_bounds(last), ui.drawn_bounds(last));
    let (seen, around) = (ui.bounds(last).unwrap(), ui.bounds(area).unwrap());
    assert!(ui.scroll_y(area).unwrap() > 0.);
    assert!(seen.y >= around.y && seen.y + seen.h <= around.y + around.h + 0.5, "{seen:?} in {around:?}");
    assert_eq!(ui.focused(), Some(button));
    ui.remove(last);
    assert!(!ui.access_show(last));
}

#[test]
fn a_password_is_a_password_field_without_its_text_whatever_the_app_says() {
    let field = || text_input("s3cret").password().placeholder("Password");
    let mut ui = ui_of(
        div()
            .child(field())
            .child(field().role(Role::TextField).access_value(AccessValue::Text("s3cret".into())))
            .child(div().role(Role::Button).child(field())),
    );
    let ids = [0, 1].map(|at| kid(&ui, ui.root(), at));
    let check = |ui: &Ui| {
        for id in ids {
            let node = listed(ui, id).unwrap();
            assert_eq!(
                (node.role, node.label.as_str(), node.value),
                (Role::PasswordField, "Password", AccessValue::None)
            );
        }
        assert!(!format!("{:?}", ui.access_tree()).contains("s3cret"));
    };
    check(&ui);
    ui.set_access(ids[0], |access| access.role = Some(Role::TextArea));
    ids.iter().for_each(|&id| ui.set_password_shown(id, true));
    ui.prepare();
    check(&ui);
    assert!(ui.access_set_text(ids[0], "other"), "a program that keeps passwords writes it");
    assert_eq!(ui.input_text(ids[0]), Some("other"));
}

#[test]
fn a_field_without_help_of_its_own_has_that_of_the_box_around_it() {
    let field = Slot::default();
    let page = |field: El| div().child(div().access_label("Amount").access_help("At most 9").child(field));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page(text_input("1").slot(&field)));
    ui.prepare();
    let listed = |ui: &Ui| ui.access_tree().into_iter().find(|n| Some(n.id) == field.get()).expect("listed");
    assert_eq!((listed(&ui).label.as_str(), listed(&ui).help.as_str()), ("Amount", "At most 9"));
    ui.set_access(field.get().unwrap(), |a| a.help = Some("Whole numbers".into()));
    assert_eq!(listed(&ui).help, "Whole numbers");
    let boxed = page(text_input("s3cret").password().slot(&field));
    let ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., boxed);
    let password = listed(&ui);
    assert_eq!(
        (password.role, password.label.as_str(), password.help.as_str()),
        (Role::PasswordField, "Amount", "At most 9")
    );
}
