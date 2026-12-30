use organza::{View, size};

use super::*;
use crate::test_support::*;

const PAGE: &str = r#"row(0.25 tabs("files"* "search") 0.75 tabs("code"* "terminal"))"#;

fn panels(theme: &Theme) -> Vec<DockPanel> {
    let panel = |id: &str, title| DockPanel::new(id, title, theme.text_field(id).w(50.));
    vec![
        panel("files", "Files"),
        panel("search", "Search"),
        panel("code", "Code"),
        panel("terminal", "Terminal").closable(),
    ]
}

/// A dock of 800 by 400 with the panels above.
fn dock(layout: impl Into<Value<DockLayout>>, log: &Log<DockLayout>) -> Ui {
    let theme = Theme::light();
    in_window(theme.dock(panels(&theme), layout, &DockOptions::default(), logging(log)).size_full())
}

fn in_window(el: El) -> Ui {
    let mut ui = ui_with(el);
    ui.set_viewport(size(800., 400.), 1.);
    ui.prepare();
    ui.prepare();
    ui
}

fn page() -> DockLayout {
    PAGE.parse().unwrap()
}

fn found(ui: &Ui, role: Role, label: &str) -> Option<NodeId> {
    ui.access_tree().into_iter().find(|n| n.role == role && n.label == label).map(|n| n.id)
}

fn tab_named(ui: &Ui, title: &str) -> NodeId {
    found(ui, Role::Tab, title).expect(title)
}

/// The panel with its box, when it shows.
fn panel(ui: &Ui, title: &str) -> Option<Rect> {
    ui.bounds(found(ui, Role::Group, title)?)
}

/// Drags the tab `title` to `to`.
fn drag(ui: &mut Ui, title: &str, to: Point) {
    let from = centre(ui, tab_named(ui, title));
    press(ui, from);
    move_to(ui, point(from.x + 10., from.y));
    move_to(ui, to);
    release(ui, to);
}

fn last(log: &Log<DockLayout>) -> String {
    log.borrow().last().map(DockLayout::to_string).unwrap_or_default()
}

fn shift(ui: &mut Ui, name: &str) -> bool {
    let used = ui.key(&Key { name: name.into(), shift: true, ..Key::default() });
    ui.prepare();
    used
}

#[test]
fn the_panels_that_show_fill_their_places_under_their_tabs() {
    let mut ui = dock(page(), &Log::default());
    assert_eq!(panel(&ui, "Files"), Some(Rect::new(0., BAR, 200., 400. - BAR)));
    assert_eq!(panel(&ui, "Code"), Some(Rect::new(201., BAR, 599., 400. - BAR)));
    assert_eq!((panel(&ui, "Search"), panel(&ui, "Terminal")), (None, None));
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    ui.set_viewport(size(401., 300.), 1.);
    ui.prepare();
    assert_eq!(panel(&ui, "Code"), Some(Rect::new(101., BAR, 300., 300. - BAR)));
}

#[test]
fn a_press_on_a_tab_shows_its_panel_and_the_app_gets_the_layout() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    let search = tab_named(&ui, "Search");
    click_on(&mut ui, search);
    assert!(panel(&ui, "Search").is_some() && panel(&ui, "Files").is_none());
    assert_eq!(last(&log), PAGE.replace(r#""files"* "search""#, r#""files" "search"*"#));
    click_on(&mut ui, search);
    assert_eq!(log.borrow().len(), 1);
}

#[test]
fn a_tab_that_is_dragged_goes_among_others_or_to_a_side() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    // Into the middle of the other place.
    drag(&mut ui, "Search", point(500., 200.));
    assert_eq!(last(&log), r#"row(0.25 tabs("files"*) 0.75 tabs("code" "terminal" "search"*))"#);
    // Before the first tab there.
    drag(&mut ui, "Search", point(203., 10.));
    assert_eq!(last(&log), r#"row(0.25 tabs("files"*) 0.75 tabs("search"* "code" "terminal"))"#);
    // Along the whole of the top, from its rim.
    drag(&mut ui, "Search", point(500., 1.));
    assert!(last(&log).starts_with(r#"column(0.25 tabs("search"*) 0.75 row("#), "{}", last(&log));
    // Under the others.
    drag(&mut ui, "Search", point(500., 370.));
    assert_eq!(last(&log), r#"row(0.25 tabs("files"*) 0.75 column(0.5 tabs("code"* "terminal") 0.5 tabs("search"*)))"#);
    // Along the whole right side.
    drag(&mut ui, "Search", point(795., 200.));
    assert_eq!(last(&log), r#"row(0.1875 tabs("files"*) 0.5625 tabs("code"* "terminal") 0.25 tabs("search"*))"#);
    let changes = log.borrow().len();
    // At its own place and outside of the dock it stays.
    for to in [point(700., 200.), point(900., 200.)] {
        drag(&mut ui, "Search", to);
    }
    assert_eq!((log.borrow().len(), ui.next_wake()), (changes, None));
}

#[test]
fn the_part_that_a_panel_gets_is_shown_on_the_way_and_escape_leaves_it() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    let hint = |ui: &Ui| ui.bounds(*ui.children(widget(ui)).last().unwrap()).filter(|r| r.w > 0.);
    let from = centre(&ui, tab_named(&ui, "Search"));
    press(&mut ui, from);
    move_to(&mut ui, point(from.x + 2., from.y));
    assert_eq!(hint(&ui), None, "a press that is not quite still is no drag");
    move_to(&mut ui, point(750., 200.));
    assert_eq!(hint(&ui), Some(Rect::new(500.5, 0., 299.5, 400.)));
    move_to(&mut ui, point(100., 200.));
    assert_eq!(hint(&ui), None, "it is there already");
    move_to(&mut ui, point(500., 200.));
    assert!(hint(&ui).is_some() && key(&mut ui, "escape"));
    assert_eq!(hint(&ui), None);
    move_to(&mut ui, point(400., 200.));
    release(&mut ui, point(400., 200.));
    assert!(log.borrow().is_empty() && hint(&ui).is_none());
}

#[test]
fn a_panel_keeps_its_state_wherever_it_goes() {
    let mut ui = dock(page(), &Log::default());
    let search = tab_named(&ui, "Search");
    click_on(&mut ui, search);
    let body = found(&ui, Role::Group, "Search").unwrap();
    let field = child(&ui, body, 0);
    ui.focus(field);
    ui.edit(organza::EditCommand::Insert("kept ".into()));
    drag(&mut ui, "Search", point(500., 370.));
    assert_eq!(found(&ui, Role::Group, "Search"), Some(body), "it is the same node");
    assert!(ui.input_text(field).unwrap().contains("kept"));
    assert!(panel(&ui, "Search").unwrap().y > 200.);
}

#[test]
fn the_line_between_two_places_moves_by_the_pointer_and_by_keys() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    press(&mut ui, point(201., 200.));
    move_to(&mut ui, point(301., 200.));
    move_to(&mut ui, point(401., 200.));
    assert!(log.borrow().is_empty(), "the app hears of it at the end");
    release(&mut ui, point(401., 200.));
    assert_eq!((panel(&ui, "Files").unwrap().w, log.borrow().len()), (400., 1));
    press(&mut ui, point(401., 200.));
    move_to(&mut ui, point(-100., 200.));
    release(&mut ui, point(-100., 200.));
    assert_eq!(panel(&ui, "Files").unwrap().w, LEAST);
    let line = ui.access_tree().into_iter().find(|n| n.role == Role::Slider).unwrap();
    ui.focus(line.id);
    assert!(key(&mut ui, "right"));
    assert_eq!(panel(&ui, "Files").unwrap().w, LEAST + STEP);
    let at = centre(&ui, line.id);
    click(&mut ui, at);
    click(&mut ui, at);
    let widths = ["Files", "Code"].map(|title| panel(&ui, title).unwrap().w);
    assert!((widths[0] - widths[1]).abs() <= 1., "{widths:?}");
}

#[test]
fn the_keys_choose_a_tab_and_with_shift_they_move_its_panel() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    let files = tab_named(&ui, "Files");
    ui.focus_visible(files);
    assert!(key(&mut ui, "right"));
    assert_eq!(ui.focused(), Some(tab_named(&ui, "Search")));
    assert!(key(&mut ui, "right"));
    assert_eq!(ui.focused(), Some(tab_named(&ui, "Files")), "it goes round");
    assert!(shift(&mut ui, "right"));
    assert!(last(&log).starts_with(r#"row(0.125 tabs("search"*) 0.125 tabs("files"*)"#), "{}", last(&log));
    assert!(shift(&mut ui, "right"));
    assert_eq!(last(&log), r#"row(0.14285715 tabs("search"*) 0.85714287 tabs("code" "terminal" "files"*))"#);
    assert_eq!(ui.focused(), Some(tab_named(&ui, "Files")), "the focus goes with it");
    assert!(shift(&mut ui, "up"));
    assert!(!shift(&mut ui, "up"), "there is nothing over it");
}

#[test]
fn a_panel_closes_by_its_cross_and_opens_again_from_outside() {
    let (log, layout) = (Log::default(), Value::new(page()));
    let mut ui = dock(&layout, &log);
    let terminal = tab_named(&ui, "Terminal");
    click_on(&mut ui, terminal);
    let cross = found(&ui, Role::Button, "Close").unwrap();
    click_on(&mut ui, cross);
    assert_eq!(last(&log), r#"row(0.25 tabs("files"* "search") 0.75 tabs("code"*))"#);
    assert!(found(&ui, Role::Tab, "Terminal").is_none() && panel(&ui, "Code").is_some());
    assert_eq!(ui.focused(), Some(tab_named(&ui, "Code")));
    let mut next = layout.get();
    next.open("terminal");
    layout.set(&mut ui, next);
    ui.prepare();
    assert!(panel(&ui, "Terminal").is_some() && panel(&ui, "Files").is_none());
    assert_eq!(log.borrow().len(), 2, "the app knows what it set");
}

#[test]
fn the_menu_of_a_tab_moves_and_closes_its_panel() {
    let log = Log::default();
    let mut ui = dock(r#"row(0.5 tabs("files"*) 0.5 tabs("terminal"*))"#.parse::<DockLayout>().unwrap(), &log);
    let open = |ui: &mut Ui, title: &str| {
        let tab = tab_named(ui, title);
        let pos = centre(ui, tab);
        ui.dispatch(organza::Event::ButtonDown { pos, button: PointerButton::Secondary });
        ui.prepare();
        let tree = ui.access_tree().into_iter().filter(|n| n.role == Role::MenuItem);
        tree.map(|n| (n.label, n.disabled, n.id)).collect::<Vec<_>>()
    };
    let items = open(&mut ui, "Terminal");
    let words: Vec<(&str, bool)> = items.iter().map(|(label, off, _)| (label.as_str(), *off)).collect();
    let want = [("Move left", false), ("Move right", true), ("Move up", true), ("Move down", true), ("Close", false)];
    assert_eq!(words, want);
    click_on(&mut ui, items[0].2);
    assert_eq!(last(&log), r#"tabs("files" "terminal"*)"#);
    let items = open(&mut ui, "Terminal");
    click_on(&mut ui, items[4].2);
    assert_eq!(last(&log), r#"tabs("files"*)"#);
    assert_eq!(open(&mut ui, "Files").len(), 4, "this one does not close");
}

#[test]
fn it_goes_on_when_the_page_is_drawn_again() {
    let draw = |(dark, count): &(bool, usize), _: &View<(bool, usize)>| {
        let theme = if *dark { Theme::dark() } else { Theme::light() };
        let panels: Vec<DockPanel> = panels(&theme).into_iter().take(*count).collect();
        theme.dock(panels, page(), &DockOptions::default(), |_, _| {}).size_full()
    };
    let view = View::new((false, 4), draw);
    let mut ui = in_window(view.el());
    drag(&mut ui, "Search", point(500., 370.));
    let place = panel(&ui, "Search");
    view.update(&mut ui, |state| state.0 = true);
    ui.prepare();
    assert_eq!(panel(&ui, "Search"), place);
    let body = found(&ui, Role::Group, "Search").unwrap();
    assert_eq!(ui.paint(body).unwrap().bg, Theme::dark().surface);
    // A panel that is there no more leaves its room to the others.
    view.update(&mut ui, |state| state.1 = 1);
    ui.prepare();
    assert_eq!(panel(&ui, "Files"), Some(Rect::new(0., BAR, 800., 400. - BAR)));
    view.update(&mut ui, |state| state.1 = 4);
    ui.prepare();
    assert_eq!(panel(&ui, "Search"), place);
}

#[test]
fn tabs_that_have_no_room_scroll_and_the_one_that_shows_is_in_view() {
    let theme = Theme::light();
    let ids: Vec<String> = (0..20).map(|i| format!("Panel {i}")).collect();
    let panels: Vec<DockPanel> = ids.iter().map(|id| DockPanel::new(id, id, div())).collect();
    let layout = Value::new(DockLayout::tabs(ids));
    let mut ui = in_window(theme.dock(panels, &layout, &DockOptions::default(), |_, _| {}).size_full());
    let tab = |ui: &Ui, i: usize| ui.bounds(tab_named(ui, &format!("Panel {i}"))).unwrap();
    assert!(tab(&ui, 19).x > 800.);
    ui.dispatch(organza::Event::Scroll { pos: point(100., 10.), delta: point(0., 40.) });
    ui.prepare();
    assert_eq!(tab(&ui, 0).x, -40.);
    for (id, side) in [("Panel 19", 800.), ("Panel 0", 0.)] {
        let mut next = layout.get();
        next.open(id);
        layout.set(&mut ui, next);
        ui.prepare();
        let r = ui.bounds(tab_named(&ui, id)).unwrap();
        assert!((r.x - side).abs() < 0.1 || (r.right() - side).abs() < 0.1, "{id} {r:?}");
    }
}

/// Twelve panels, whose tabs have no room, in a view that names the first one. The app keeps `layout`.
fn many_tabs(layout: &Value<DockLayout>) -> (Ui, View<(String, usize)>) {
    let layout = layout.clone();
    let view = View::new(("Panel 0".to_string(), 0), move |(first, _): &(String, usize), _: &View<(String, usize)>| {
        let title = |i: usize| if i == 0 { first.clone() } else { format!("Panel {i}") };
        let panels = (0..12).map(|i| DockPanel::new(format!("{i}"), title(i), div()));
        Theme::light().dock(panels, &layout, &DockOptions::default(), |_, _| {}).size_full()
    });
    let mut ui = in_window(view.el());
    ui.set_viewport(size(400., 300.), 1.);
    ui.prepare();
    (ui, view)
}

#[test]
fn tabs_that_the_user_scrolled_stay_there_when_the_page_is_drawn_again() {
    let layout = Value::new(DockLayout::tabs((0..12).map(|i| i.to_string())));
    let (mut ui, view) = many_tabs(&layout);
    let at = |ui: &Ui| ui.bounds(tab_named(ui, "Panel 11")).unwrap().x;
    let start = at(&ui);
    ui.dispatch(organza::Event::Scroll { pos: point(100., 10.), delta: point(0., 200.) });
    ui.prepare();
    let there = at(&ui);
    assert_eq!(there, start - 200.);
    view.update(&mut ui, |(_, count)| *count += 1);
    ui.prepare();
    assert_eq!(at(&ui), there, "nothing is another");
    let gone = tab_named(&ui, "Panel 11");
    view.update(&mut ui, |(first, _)| *first = "Panel O".into());
    ui.prepare();
    assert!(at(&ui) == there && tab_named(&ui, "Panel 11") != gone, "a title is another");
    // A layout that the app sets shows its panel.
    let mut next = layout.get();
    next.open("11");
    layout.set(&mut ui, next);
    ui.prepare();
    assert!((ui.bounds(tab_named(&ui, "Panel 11")).unwrap().right() - 400.).abs() < 0.1);
}

#[test]
fn a_drag_ends_when_the_tabs_and_the_lines_are_made_again() {
    let log = Log::default();
    let told = Rc::new(RefCell::new(logging(&log)));
    let draw = move |title: &&'static str, _: &View<&'static str>| {
        let (theme, told) = (Theme::light(), told.clone());
        let mut panels = panels(&theme);
        panels[2].title = title.to_string();
        let on_change = move |ui: &mut Ui, layout| told.borrow_mut()(ui, layout);
        theme.dock(panels, page(), &DockOptions::default(), on_change).size_full()
    };
    let view = View::new("Code", draw);
    let mut ui = in_window(view.el());
    let hint = |ui: &Ui| ui.bounds(*ui.children(widget(ui)).last().unwrap()).filter(|r| r.w > 0.);
    let from = centre(&ui, tab_named(&ui, "Search"));
    press(&mut ui, from);
    move_to(&mut ui, point(500., 100.));
    move_to(&mut ui, point(500., 200.));
    assert!(hint(&ui).is_some());
    view.update(&mut ui, |title| *title = "Code *");
    ui.prepare();
    assert_eq!(hint(&ui), None);
    move_to(&mut ui, point(500., 300.));
    release(&mut ui, point(500., 300.));
    assert!(hint(&ui).is_none() && log.borrow().is_empty());
    // The app still hears of where a line was moved to.
    press(&mut ui, point(201., 200.));
    move_to(&mut ui, point(301., 200.));
    move_to(&mut ui, point(401., 200.));
    view.update(&mut ui, |title| *title = "Code");
    ui.prepare();
    ui.prepare();
    release(&mut ui, point(401., 200.));
    assert_eq!((log.borrow().len(), panel(&ui, "Files").unwrap().w, ui.next_wake()), (1, 400., None));
    assert!(last(&log).starts_with("row(0.5"), "{}", last(&log));
}

#[test]
fn the_delete_key_and_the_cross_close_a_panel_without_a_mouse() {
    let log = Log::default();
    let mut ui = dock(page(), &log);
    let code = tab_named(&ui, "Code");
    ui.focus_visible(code);
    assert!(!key(&mut ui, "delete") && !key(&mut ui, "backspace"), "this one does not close");
    assert!(key(&mut ui, "right") && key(&mut ui, "delete"));
    assert_eq!(last(&log), r#"row(0.25 tabs("files"* "search") 0.75 tabs("code"*))"#);
    assert_eq!(ui.focused(), Some(tab_named(&ui, "Code")));
    let ui = dock(page(), &log);
    let bars = ui.access_tree().into_iter().filter(|n| matches!(n.role, Role::Tab | Role::Button));
    let words: Vec<(Role, String)> = bars.map(|n| (n.role, n.label)).collect();
    let tab = |title: &str| (Role::Tab, title.to_string());
    let want = [tab("Files"), tab("Search"), tab("Code"), tab("Terminal"), (Role::Button, "Close".to_string())];
    assert_eq!(words, want);
}

#[test]
fn a_double_press_on_a_line_halves_its_parts_also_by_a_hand_that_shakes() {
    for shakes in [false, true] {
        let log = Log::default();
        let mut ui = dock(page(), &log);
        let at = point(201., 200.);
        click(&mut ui, at);
        press(&mut ui, at);
        if shakes {
            move_to(&mut ui, point(at.x + 1., at.y));
        }
        release(&mut ui, at);
        let widths = ["Files", "Code"].map(|title| panel(&ui, title).unwrap().w);
        assert!((widths[0] - widths[1]).abs() <= 1., "{widths:?}");
        assert_eq!(log.borrow().len(), 1);
    }
}

#[test]
fn a_dock_with_no_panels_shows_nothing() {
    let ui = dock(DockLayout::tabs(["gone"]), &Log::default());
    assert!(ui.access_tree().iter().all(|n| n.role != Role::Tab));
}
