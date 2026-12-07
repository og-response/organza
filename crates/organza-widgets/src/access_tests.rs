//! The access tree of the widgets: roles, labels, values and help.

use organza::{AccessNode, AccessValue, NodeId, Role, Ui, div, point};

use crate::Theme;
use crate::test_support::*;

fn node(ui: &Ui, id: NodeId) -> AccessNode {
    ui.access_tree().into_iter().find(|a| a.id == id).expect("listed")
}

fn now(ui: &Ui, id: NodeId) -> f32 {
    match node(ui, id).value {
        AccessValue::Number { now, .. } => now,
        other => panic!("not a number: {other:?}"),
    }
}

#[test]
fn a_button_and_a_primary_button_are_buttons_labelled_by_their_text() {
    for el in [Theme::light().button("Save"), Theme::light().primary_button("Save")] {
        let ui = ui_with(el);
        let b = node(&ui, widget(&ui));
        assert_eq!((b.role, b.label.as_str()), (Role::Button, "Save"));
    }
}

#[test]
fn a_checkbox_shows_its_state_and_a_press_flips_it() {
    let mut ui = ui_with(Theme::light().checkbox("Mail", false, |_, _| {}));
    let row = widget(&ui);
    assert_eq!((node(&ui, row).role, node(&ui, row).label.as_str()), (Role::CheckBox, "Mail"));
    assert_eq!(node(&ui, row).value, AccessValue::Toggled(false));
    click_on(&mut ui, row);
    assert_eq!(node(&ui, row).value, AccessValue::Toggled(true));
    click_on(&mut ui, row);
    assert_eq!(node(&ui, row).value, AccessValue::Toggled(false));
}

#[test]
fn a_switch_is_a_switch_whose_state_follows_a_press_and_takes_the_app_label() {
    let mut ui = ui_with(Theme::light().switch(true, |_, _| {}).access_label("Wi-Fi"));
    let s = widget(&ui);
    assert_eq!((node(&ui, s).role, node(&ui, s).label.as_str()), (Role::Switch, "Wi-Fi"));
    assert_eq!(node(&ui, s).value, AccessValue::Toggled(true));
    click_on(&mut ui, s);
    assert_eq!(node(&ui, s).value, AccessValue::Toggled(false));
}

#[test]
fn a_slider_is_a_slider_whose_number_follows_every_change() {
    let mut ui = ui_with(Theme::light().slider(0.5, |_, _| {}));
    let s = widget(&ui);
    assert_eq!(node(&ui, s).role, Role::Slider);
    assert!(node(&ui, s).can_adjust);
    assert_eq!(node(&ui, s).value, AccessValue::Number { now: 0.5, min: 0., max: 1. });
    assert!(ui.access_adjust(s, true));
    assert!((now(&ui, s) - 0.55).abs() < 1e-5, "up by a step: {}", now(&ui, s));
    assert!(ui.access_adjust(s, false));
    assert!((now(&ui, s) - 0.5).abs() < 1e-5, "down again: {}", now(&ui, s));
}

#[test]
fn a_select_is_a_pop_up_button_showing_its_option_and_its_menu_lists_the_options() {
    const OPTIONS: [&str; 3] = ["Small", "Medium", "Large"];
    let mut ui = ui_with(Theme::light().select(&OPTIONS, 1, |_, _| {}));
    let field = widget(&ui);
    assert_eq!(node(&ui, field).role, Role::PopUpButton);
    assert_eq!(node(&ui, field).value, AccessValue::Text("Medium".into()));
    click_on(&mut ui, field);
    let menu = ui.overlays()[0];
    assert_eq!(node(&ui, menu).role, Role::Menu);
    let items: Vec<AccessNode> = ui.children(menu).into_iter().map(|c| node(&ui, c)).collect();
    assert_eq!(items.iter().map(|i| i.role).collect::<Vec<_>>(), vec![Role::MenuItem; 3]);
    assert_eq!(items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), OPTIONS);
    assert_eq!(
        items.iter().map(|i| i.value.clone()).collect::<Vec<_>>(),
        vec![AccessValue::Toggled(false), AccessValue::Toggled(true), AccessValue::Toggled(false)]
    );
    click_on(&mut ui, items[2].id);
    assert_eq!(node(&ui, field).value, AccessValue::Text("Large".into()));
}

#[test]
fn a_dialog_panel_is_a_dialog_under_its_backdrop() {
    let mut ui = ui_with(div().size_full());
    let backdrop = Theme::light().open_dialog(&mut ui, div().w(200.).h(100.));
    let dialog = ui.access_tree().into_iter().find(|a| a.role == Role::Dialog).expect("a dialog is listed");
    assert_eq!(dialog.parent, Some(backdrop));
}

#[test]
fn a_tooltip_text_is_the_help_of_its_element_and_its_bubble_is_not_listed() {
    let mut ui = ui_with(Theme::light().tooltip(div().w(100.).h(30.).role(Role::Group).access_label("copy"), "Copy"));
    let el = widget(&ui);
    assert_eq!(node(&ui, el).help, "Copy");
    move_to(&mut ui, point(50., 15.));
    assert_eq!(ui.overlays().len(), 1, "the bubble is open");
    assert!(ui.access_tree().iter().all(|a| a.label != "Copy"), "the bubble is hidden");
}

#[test]
fn an_empty_tooltip_text_sets_no_help_and_an_app_help_set_afterwards_wins() {
    let ui = ui_with(Theme::light().tooltip(div().role(Role::Group).access_label("x"), ""));
    assert_eq!(node(&ui, widget(&ui)).help, "");
    let ui = ui_with(Theme::light().tooltip(div().role(Role::Group).access_label("x"), "Copy").access_help("Mine"));
    assert_eq!(node(&ui, widget(&ui)).help, "Mine");
}
