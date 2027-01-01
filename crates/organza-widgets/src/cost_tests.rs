//! What each widget costs, counted: the nodes and instances that it is made of,
//! and what a use of it does over again. The counts are the same on every
//! computer, so a change that makes a widget dearer fails here. When a dearer
//! widget is worth it, change its line of the table in the same commit.

use std::time::{Duration, Instant};

use organza::{El, Menu, MenuItem, NodeId, Rect, Slot, Ui, div, point, size};

use crate::test_support::*;
use crate::{
    ActivityOptions, BoardCard, BoardOptions, CalendarOptions, Chat, ChatMessage, ColorOptions, Column, Confirm,
    CropOptions, Date, DockLayout, DockOptions, DockPanel, DrawerSide, FileDropOptions, FileRowOptions, FileState,
    FlowItem, FlowLink, Globe, GlobePlace, GraphLayout, GraphLink, GraphNode, Notice, PaceOptions, Picture,
    PictureOptions, PlanSpan, PlanTask, RangeOptions, RoutePlan, ScheduleEvent, ScheduleOptions, SearchOptions, Series,
    Setting, SettingsOptions, SettingsPage, ShortcutOptions, SidebarItem, StripOptions, Theme, Tile, TileOptions,
    TilePlace, Time, TimeOptions, TimelineItem, Tone, TourOptions, TourStep, TreeItem, Value, Voice, WindowBarOptions,
    Work,
};

/// The counts of a widget.
#[derive(Debug, PartialEq, Eq)]
struct Cost {
    /// The nodes that it is made of, or that it opens.
    nodes: usize,
    /// The instances that the graphics processor gets for it.
    instances: u32,
    /// The nodes that a use lays out again, over all of its frames.
    laid_out: u32,
    /// The instances that a use writes again, over all of its frames.
    written: u32,
    /// The frames that a use asks for, at 60 a second.
    frames: u32,
}

/// Runs frames at 60 a second until the page rests, and adds up their work.
fn work(ui: &mut Ui, start: Instant) -> (u32, u32, u32) {
    let (mut laid_out, mut written, mut frames) = (0, 0, 0);
    while ui.wants_frame() {
        frames += 1;
        assert!(frames < 200, "it does not come to rest");
        ui.start_frame(start + Duration::from_micros(16_667) * frames);
        ui.prepare();
        let stats = ui.stats();
        laid_out += stats.nodes_laid_out;
        written += stats.instances_encoded + stats.patches;
    }
    (laid_out, written, frames)
}

/// A bar with the buttons of a window, on every system.
fn window_bar(theme: &Theme) -> El {
    theme.window_bar(div(), &WindowBarOptions { buttons: true, ..Default::default() })
}

fn tab_strip(theme: &Theme) -> El {
    theme.tab_strip(WORDS, 0, &StripOptions::default(), |_, _| {})
}

fn tools() -> [MenuItem; 3] {
    WORDS.map(|word| MenuItem::new(word, |_| {}))
}

/// A globe that does not turn.
fn a_globe(theme: &Theme) -> Globe {
    theme.globe([GlobePlace::new("One", 0., 0.)]).spin(0.)
}

/// The cost of `el`, and of what `act` does with it.
fn cost(el: El, act: impl FnOnce(&mut Ui, NodeId)) -> Cost {
    cost_with(el, false, act)
}

/// The same for one that comes in with a movement, once it is there.
fn cost_after(el: El, act: impl FnOnce(&mut Ui, NodeId)) -> Cost {
    cost_with(el, true, act)
}

fn cost_with(el: El, comes: bool, act: impl FnOnce(&mut Ui, NodeId)) -> Cost {
    let mut start = Instant::now();
    let empty = ui_with(div()).node_count();
    let mut ui = ui_with(div().w(300.).flex_col().items_start().child(el));
    ui.start_frame(start);
    let (nodes, instances) = (ui.node_count() - empty, ui.stats().instances_encoded);
    // One that fills its rows in its first frame asks for one more.
    ui.prepare();
    if comes {
        let (_, _, frames) = work(&mut ui, start);
        start += Duration::from_micros(16_667) * frames;
    }
    assert!(!ui.wants_frame(), "it rests from its second frame on");
    let id = child(&ui, widget(&ui), 0);
    act(&mut ui, id);
    let (laid_out, written, frames) = work(&mut ui, start);
    Cost { nodes, instances, laid_out, written, frames }
}

/// The cost of `el`, which takes a while to come, and of what `act` does with it once it is there.
fn cost_once_there(el: El, act: impl FnOnce(&mut Ui, NodeId)) -> Cost {
    let start = Instant::now();
    let empty = ui_with(div()).node_count();
    let mut ui = ui_with(div().w(300.).flex_col().child(el));
    work(&mut ui, start);
    let (nodes, instances) = (ui.node_count() - empty, drawn(&ui));
    let id = child(&ui, widget(&ui), 0);
    act(&mut ui, id);
    let (laid_out, written, frames) = work(&mut ui, start + Duration::from_secs(2));
    Cost { nodes, instances, laid_out, written, frames }
}

/// How many instances there are.
fn drawn(ui: &Ui) -> u32 {
    let layers = (0..ui.layer_slots() as u32).filter(|&layer| ui.layer_live(layer));
    layers.map(|layer| ui.layer_instances(layer).0.len() as u32).sum()
}

/// The cost of what `open` puts over the page.
fn cost_over(open: impl FnOnce(&mut Ui, NodeId)) -> Cost {
    let start = Instant::now();
    let mut ui = ui_with(div().w(80.).h(30.));
    ui.start_frame(start);
    let before = ui.node_count();
    let id = widget(&ui);
    open(&mut ui, id);
    let nodes = ui.node_count() - before;
    let (laid_out, written, frames) = work(&mut ui, start);
    Cost { nodes, instances: drawn(&ui), laid_out, written, frames }
}

/// A press at the centre of the node that the path `at` leads to from the widget.
fn press_on(at: &'static [usize]) -> impl FnOnce(&mut Ui, NodeId) {
    move |ui, id| {
        let to = at.iter().fold(id, |id, &index| child(ui, id, index));
        let pos = centre(ui, to);
        ui.dispatch(organza::Event::MouseDown { pos });
        ui.dispatch(organza::Event::MouseUp { pos });
    }
}

/// Moves the first thing on a graph or a plan to the right with the keys.
fn move_first(ui: &mut Ui, _: NodeId) {
    ui.focus_next();
    assert!(ui.key(&"alt-right".parse().expect("a key")));
}

/// Three cards in two columns.
/// Three nodes with two links.
fn node_graph(t: &Theme) -> El {
    let nodes = WORDS.iter().zip(0..).map(|(word, id)| GraphNode::new(id, *word, div().size(20.)));
    let places = [(0, point(0., 0.)), (1, point(90., 40.)), (2, point(180., 0.))];
    let layout = GraphLayout::new(places).links([GraphLink::new(0, 1), GraphLink::new(1, 2)]);
    t.node_graph(nodes, layout, &Default::default(), |_, _| {}).size(300.)
}

/// Three tasks in a week, one after the other.
fn day_plan(t: &Theme) -> El {
    let tasks = [PlanTask::new(0, "One"), PlanTask::new(1, "Two").after(0), PlanTask::new(2, "Six").after(1)];
    let spans: Vec<_> = (0..3).map(|id| PlanSpan::new(id, Date::MIN.plus_days(id as i64 * 2), 2)).collect();
    t.day_plan(Date::MIN, 7, tasks, spans, &CalendarOptions::default(), |_, _| {}).size(300.)
}

/// A table of a thousand rows, of which six are in view.
fn table(t: &Theme) -> crate::Table {
    t.table([Column::new("One", 100.), Column::new("Two", 100.)], 1000, |row, _| row.to_string())
}

/// A tree of a thousand rows, of which seven are in view.
fn tree(t: &Theme) -> crate::Tree {
    t.tree((0..1000).map(|id| TreeItem::new(id, "One")))
}

/// An editor for code of a thousand lines, of which nine are in view.
fn code(t: &Theme) -> El {
    t.code_editor("rust", "let one = 1;\n".repeat(1000)).el().w(300.).h(200.)
}

fn date() -> Option<Date> {
    Date::new(2026, 12, 29)
}

/// A meter, and a change of its value that takes it past a limit.
fn cost_of_meter(t: &Theme) -> Cost {
    let value = Value::new(0.5);
    cost(t.meter(&value, 0. ..=1., 0. ..=0.8), move |ui, _| value.set(ui, 0.9))
}

/// A field with a hint, and an error in its place.
fn cost_of_field(t: &Theme) -> Cost {
    let wrong = Value::new(None);
    let field = t.field("One", t.text_field("")).hint("Two").error(&wrong);
    cost(field.into(), move |ui, _| wrong.set(ui, Some("Six".into())))
}

/// A press on the field, and a digit.
fn type_in(ui: &mut Ui, id: NodeId) {
    press_on(&[])(ui, id);
    ui.edit(organza::EditCommand::Insert("2".into()));
}

/// A rolling number, and a change of both of its digits.
fn cost_of_rolling_number(t: &Theme) -> Cost {
    let value = Value::new(18.);
    cost(t.rolling_number(&value, |v| format!("{v}")), move |ui, _| value.set(ui, 29.))
}

/// A field for a shortcut, and a press that has it wait for the keys.
fn shortcut(t: &Theme) -> El {
    t.shortcut_field(Some("f5".parse().unwrap()), &ShortcutOptions::default(), |_, _| {})
}

/// Three places, of which one has an icon and a badge and one starts a part.
fn places() -> [SidebarItem; 3] {
    [SidebarItem::new("One").icon(an_icon()).badge("2"), "Two".into(), SidebarItem::new("Six").section("More")]
}

/// The steps of an order, and the next one.
fn cost_of_stepper(t: &Theme) -> Cost {
    let at = Value::new(0);
    cost(t.stepper(&WORDS, &at, |_, _| {}), move |ui, _| at.set(ui, 1))
}

/// An element with a card, and the pointer on it until the card is there.
fn cost_of_hover_card(t: &Theme) -> Cost {
    cost(t.hover_card(div().w(80.).h(20.), || div().h(20.)), |ui, id| {
        let pos = centre(ui, id);
        ui.dispatch(organza::Event::MouseMove { pos });
    })
}

/// A chart of two series, and the pointer on one of its places.
fn cost_of_chart(t: &Theme) -> Cost {
    cost(chart(t), |ui, id| {
        let pos = centre(ui, id);
        ui.dispatch(organza::Event::MouseMove { pos });
    })
}

fn chart(t: &Theme) -> El {
    t.chart(WORDS, [Series::bars("One", [1., 2., 3.]), Series::line("Two", [3., 1., 2.])]).el().w(300.).h(200.)
}

/// Two texts of a thousand lines with another line in the middle, and a press on a line.
fn diff(t: &Theme) -> El {
    let before = "let one = 1;\n".repeat(1000);
    let mut after = before.clone();
    after.insert_str(13 * 500, "let two = 2;\n");
    t.diff("rust", before, after).el().w(300.).h(200.)
}

/// The settings, and another page of them.
fn cost_of_settings(t: &Theme) -> Cost {
    let at = Value::new(0);
    cost(settings(t, &at), move |ui, _| at.set(ui, 1))
}

/// Three pages of settings with one in each.
fn settings(t: &Theme, at: impl Into<Value<usize>>) -> El {
    let page = |word: &str| SettingsPage::new(word).group("Two", [Setting::new("Six", div().w(20.).h(20.))]);
    t.settings(WORDS.map(page), at, &SettingsOptions::default(), |_, _| {}).w(400.).h(200.)
}

/// A chat of twenty messages, and one more.
fn cost_of_chat(t: &Theme) -> Cost {
    let chat = chat(t);
    let more = chat.clone();
    cost(chat.el().w(300.).h(200.), move |ui, _| more.push(ui, ChatMessage::own("Six")))
}

fn chat(t: &Theme) -> Chat {
    t.chat((0..20).map(|_| ChatMessage::by("One", "Two")))
}

/// Three panels in two places.
fn dock(t: &Theme) -> El {
    let layout = DockLayout::row([(0.5, DockLayout::tabs(["One", "Two"])), (0.5, DockLayout::tabs(["Six"]))]);
    let panels = WORDS.map(|word| DockPanel::new(word, word, div()));
    t.dock(panels, layout, &DockOptions::default(), |_, _| {}).w(300.).h(200.)
}

/// Three cards with nothing on them.
fn cards() -> [(&'static str, El); 3] {
    WORDS.map(|word| (word, div()))
}

/// The pointer comes to a corner of the widget.
fn point_at(ui: &mut Ui, id: NodeId) {
    let b = ui.bounds(id).expect("laid out");
    ui.dispatch(organza::Event::MouseMove { pos: point(b.x + 2., b.y + 2.) });
}

/// The next card, by the keyboard.
fn key_right(ui: &mut Ui, _: NodeId) {
    ui.focus_next();
    ui.key(&organza::Key { name: "right".into(), ..Default::default() });
}

/// The next option, by the keyboard.
fn key_down(ui: &mut Ui, _: NodeId) {
    ui.focus_next();
    ui.key(&organza::Key { name: "down".into(), ..Default::default() });
}

/// A button for work, and the work done at once.
fn cost_of_work_button(t: &Theme) -> Cost {
    let work = Value::new(Work::Idle);
    cost(t.work_button(["One", "Two", "Six", "Ten"], &work, |_, _| {}), move |ui, _| work.set(ui, Work::Done))
}

/// Two photos on a wall, which come one after the other.
fn wall(t: &Theme) -> El {
    t.picture_grid(two_pictures(), &PictureOptions { wall: true, ..Default::default() })
}

/// Three notifications, and the pointer on them until they are a list.
fn cost_of_notice_pile(t: &Theme) -> Cost {
    let pile = t.notice_pile(|_, _, _| {});
    let mut ui = ui_with(div());
    (0..3).for_each(|key| pile.push(&mut ui, Notice::new(key, WORDS[key as usize]).time("now")));
    cost_once_there(pile.el(), point_at)
}

/// The first step of a tour, until the light is there and its waves are gone.
fn cost_of_tour(t: &Theme) -> Cost {
    cost_over(|ui, id| {
        let slot = Slot::default();
        ui.append(id, div().slot(&slot).size(20.));
        let steps = [TourStep::new("One").at(&slot), TourStep::new("Two"), TourStep::new("Six")];
        t.open_tour(ui, steps, &TourOptions::default(), |_, _| {});
    })
}

fn commands() -> Menu {
    WORDS.iter().fold(Menu::default(), |menu, word| menu.item(MenuItem::new(*word, |_| {})))
}

/// A ring, a line or a way, and another value.
fn cost_of_set<T: Clone + PartialEq + 'static>(from: T, to: T, make: impl FnOnce(&Value<T>) -> El) -> Cost {
    let value = Value::new(from);
    cost(make(&value).w(200.), move |ui, _| value.set(ui, to))
}

/// A way with one corner.
fn plan() -> RoutePlan {
    RoutePlan { route: vec![point(0., 0.), point(0., -90.), point(90., -90.)], ..Default::default() }
}

fn cost_of_pulse(t: &Theme) -> Cost {
    let line = t.pulse_line(20, 0. ..=1.);
    cost(line.el(), move |ui, _| (0..3).for_each(|_| line.push(ui, 0.5)))
}

fn cost_of_eyes(t: &Theme) -> Cost {
    let eyes = t.eyes();
    cost(eyes.el(), move |ui, _| eyes.blink(ui))
}

/// Two days with a night between them.
fn nights() -> Option<(Date, Date)> {
    date().zip(Date::new(2026, 12, 31))
}

fn range(t: &Theme) -> El {
    let options = RangeOptions { bars: vec![1., 3., 2.], ..Default::default() };
    t.range_slider((0.2, 0.8), &options, |v| v.to_string(), |_, _| {}).w(200.)
}

/// A year of days, of which one in three has none.
fn activity(t: &Theme) -> El {
    t.activity_grid(Date::MIN, (0..364).map(|day| day % 3), &ActivityOptions::default(), |_, n| n.to_string())
}

/// Three things that have been, one after the other, or that are still to come.
fn cost_of_timeline(t: &Theme) -> Cost {
    let now = Value::new(0);
    cost(t.timeline(WORDS.map(TimelineItem::new), &now), move |ui, _| now.set(ui, 1))
}

/// A file on its way, and a part more of it.
fn cost_of_file_row(t: &Theme) -> Cost {
    let state = Value::new(FileState::Sending(0.2));
    let row = t.file_row("One", 1, &state, &FileRowOptions::default(), |_, _| {});
    cost(row, move |ui, _| state.set(ui, FileState::Sending(0.7)))
}

/// Three cards in two columns.
fn board(t: &Theme) -> El {
    let layout = vec![vec![0, 1], vec![2]];
    t.board(["One", "Two"], board_cards(), layout, &BoardOptions::default(), |_, _| {}).w(500.).h(200.)
}

fn board_cards() -> [BoardCard; 3] {
    WORDS.map(|word| BoardCard::new(word, div().h(20.)))
}

fn sortable(t: &Theme) -> El {
    t.sortable(board_cards(), vec![0, 1, 2], &BoardOptions::default(), |_, _| {}).w(200.)
}

fn two_pictures() -> [Picture; 2] {
    let image = an_image();
    ["One", "Two"].map(|name| Picture::new(image, name).words("Six"))
}

/// Three tiles, of which the first is to go under the others.
fn tiles(t: &Theme) -> El {
    let places = vec![TilePlace::new(0, 0, 4, 1), TilePlace::new(4, 0, 4, 1), TilePlace::new(0, 1, 4, 1)];
    t.tiles(WORDS.map(|word| Tile::new(word, div())), places, &TileOptions::default(), |_, _| {}).w(300.)
}

/// A week with three events.
fn week(t: &Theme) -> El {
    let monday = Date::new(2027, 1, 4).expect("a day");
    let at = |hour| Time::new(hour, 0, 0).expect("a time");
    let events = [0, 0, 3].map(|day| ScheduleEvent::new("One", monday.plus_days(day), at(9), at(10)));
    t.week_schedule(monday, events.to_vec(), &ScheduleOptions::default(), |_, _| {}).h(300.)
}

fn crop(t: &Theme) -> El {
    let part = Rect::new(0.2, 0.2, 0.4, 0.4);
    t.picture_crop(an_image(), part, &CropOptions::default(), |_, _| {}).h(200.)
}

fn flow(t: &Theme) -> El {
    let links = || WORDS.map(|word| FlowLink::new(word, |_| {}).words("Six"));
    t.flow_menu([FlowItem::links("One", links()), FlowItem::links("Two", links())], None)
}

/// The first card is lifted and put down one place further.
fn put_on(ui: &mut Ui, _: NodeId) {
    ui.focus_next();
    for name in ["space", "down", "space"] {
        ui.key(&organza::Key { name: name.into(), ..Default::default() });
    }
}

const BARS: [(&str, f32); 3] = [("One", 1.), ("Two", 2.), ("Six", 6.)];

const WORDS: [&str; 3] = ["One", "Two", "Six"];

fn all() -> Vec<(&'static str, Cost)> {
    let t = Theme::light();
    let pages = || WORDS.map(|word| (word, div().h(20.)));
    vec![
        ("button", cost(t.button("Save"), press_on(&[]))),
        ("icon button", cost(t.icon_button(an_icon(), "Close"), press_on(&[]))),
        ("text area", cost(t.text_area("One"), press_on(&[]))),
        ("checkbox", cost(t.checkbox("One", false, |_, _| {}), press_on(&[]))),
        ("switch", cost(t.switch(false, |_, _| {}), press_on(&[]))),
        ("slider", cost(t.slider(0., |_, _| {}), press_on(&[]))),
        ("select", cost(t.select(&WORDS, 0, |_, _| {}), press_on(&[]))),
        ("tabs", cost(t.tabs(pages(), 0, |_, _| {}), press_on(&[0, 2]))),
        ("segmented", cost(t.segmented(&WORDS, 0, |_, _| {}), press_on(&[0, 3]))),
        ("radio group", cost(t.radio_group(&WORDS, 0, |_, _| {}), press_on(&[2]))),
        ("progress", cost(t.progress(0.5), |_, _| {})),
        ("spinner", cost(t.spinner(), |_, _| {})),
        ("disclosure", cost(t.disclosure("One", div().h(20.), false, |_, _| {}), press_on(&[0]))),
        ("accordion", cost(t.accordion(pages(), Some(0), |_, _| {}), press_on(&[2, 0]))),
        ("number field", cost(t.number_field(1., 0. ..=9., 1., |_, _| {}), press_on(&[1, 0]))),
        ("combobox", cost(t.combobox(&WORDS, 0, |_, _| {}), press_on(&[0]))),
        ("multi select", cost(t.multi_select(&WORDS, vec![0], |_, _| {}), press_on(&[1]))),
        ("field", cost_of_field(&t)),
        ("code field", cost(t.code_field("000-000", "1", |_, _| {}), type_in)),
        ("time field", cost(t.time_field(None, &TimeOptions::default(), |_, _| {}), type_in)),
        ("table", cost(table(&t).el().w(300.).h(200.), press_on(&[1, 0, 0, 2]))),
        ("tree", cost(tree(&t).el().w(300.).h(200.), press_on(&[0, 0, 2]))),
        ("code editor", cost(code(&t), press_on(&[1, 0]))),
        ("split pane", cost(t.split_row(div(), div(), 90., 50. ..=200., |_, _| {}).w(300.).h(50.), press_on(&[2]))),
        ("calendar", cost(t.calendar(date(), &CalendarOptions::default(), |_, _| {}), press_on(&[2, 9]))),
        ("date picker", cost(t.date_picker(date(), &CalendarOptions::default(), |_, _| {}), press_on(&[]))),
        ("colour panel", cost(t.color_panel(t.accent, &ColorOptions::default(), |_, _| {}), press_on(&[0]))),
        ("colour picker", cost(t.color_picker(t.accent, &ColorOptions::default(), |_, _| {}), press_on(&[]))),
        ("card", cost(t.card(), |_, _| {})),
        ("group box", cost(t.group_box("One"), |_, _| {})),
        ("divider", cost(t.divider(), |_, _| {})),
        ("avatar", cost(t.avatar("Ada Lovelace", None), |_, _| {})),
        ("badge", cost(t.badge("One", Tone::Note), |_, _| {})),
        ("key cap", cost(t.key_cap(&"n".parse().unwrap()), |_, _| {})),
        ("meter", cost_of_meter(&t)),
        ("rolling number", cost_of_rolling_number(&t)),
        ("skeleton", cost(t.skeleton(), |_, _| {})),
        ("callout", cost(t.callout(Tone::Warning, "One", "Two"), |_, _| {})),
        ("empty state", cost(t.empty_state("One", "Two"), |_, _| {})),
        ("toggle button", cost(t.toggle_button("One", false, |_, _| {}), press_on(&[]))),
        ("icon toggle", cost(t.icon_toggle(an_icon(), "One", false, |_, _| {}), press_on(&[]))),
        ("toggle group", cost(t.toggle_group(&WORDS, vec![0], |_, _| {}), press_on(&[1]))),
        ("menu button", cost(t.menu_button("One", commands()), press_on(&[]))),
        ("split button", cost(t.split_button("One", commands(), |_, _| {}), press_on(&[0]))),
        ("rating", cost(t.rating(1, 5, |_, _| {}), press_on(&[2]))),
        ("shortcut field", cost(shortcut(&t), press_on(&[]))),
        ("sidebar", cost(t.sidebar(places(), 0, |_, _| {}), press_on(&[1]))),
        ("sidebar rail", cost(t.sidebar_rail(places(), 0, |_, _| {}), press_on(&[1]))),
        ("toolbar", cost(t.toolbar(), |_, _| {})),
        ("status bar", cost(t.status_bar(), |_, _| {})),
        ("window bar", cost(window_bar(&t), press_on(&[2, 1]))),
        ("tab strip", cost(tab_strip(&t), press_on(&[0, 1, 0]))),
        ("search field", cost(t.search_field("One", &SearchOptions::default(), |_, _| {}), press_on(&[2, 0]))),
        ("tool row", cost(t.tool_row(tools(), "More").w(300.), press_on(&[1, 0]))),
        ("breadcrumb", cost(t.breadcrumb(&WORDS, |_, _| {}), press_on(&[0]))),
        ("pagination", cost(t.pagination(0, 20, |_, _| {}), press_on(&[3]))),
        ("stepper", cost_of_stepper(&t)),
        ("hover card", cost_of_hover_card(&t)),
        ("description list", cost(t.description_list([("One", div().h(20.))]), |_, _| {})),
        ("chart", cost_of_chart(&t)),
        ("pie chart", cost(t.pie_chart([("One", 1.), ("Two", 2.)], |v| v.to_string()), |_, _| {})),
        ("diff", cost(diff(&t), press_on(&[]))),
        ("carousel", cost(t.carousel(pages(), 0, |_, _| {}).w(300.), press_on(&[1, 2]))),
        ("settings page", cost_of_settings(&t)),
        ("chat", cost_of_chat(&t)),
        ("dock", cost(dock(&t), press_on(&[0, 0, 1]))),
        ("soft card", cost(t.soft_card(), |_, _| {})),
        ("progress ring", cost_of_set(0.2, 0.7, |v| t.progress_ring(v))),
        ("pace bar", cost_of_set(0.2, 1.3, |v| t.pace_bar(v, PaceOptions::default()))),
        ("pace ring", cost_of_set(0.2, 1.3, |v| t.pace_ring(v, PaceOptions::default()))),
        ("forecast line", cost_of_set(vec![1., 2., 3.], vec![3., 1., 2.], |v| t.forecast_line(v, 1))),
        ("dial", cost(t.dial(0., 0. ..=1., 0.1, |_, _| {}), |ui, _| press(ui, point(84., 8.)))),
        ("level", cost(t.level(an_icon(), 0., |_, _| {}), press_on(&[]))),
        ("waveform", cost(t.waveform([0.5; 60], 0., |_, _| {}), press_on(&[]))),
        ("sparkline", cost_of_set(vec![1., 2., 3.], vec![3., 1., 2.], |v| t.sparkline(v))),
        ("dot columns", cost_of_set(vec![1., 2., 3.], vec![3., 1., 2.], |v| t.dot_columns(v, 0..1))),
        ("pick bars", cost(t.pick_bars(&BARS, 0, |_, _| {}), press_on(&[0, 2]))),
        ("day strip", cost(t.day_strip(Date::MIN, 5, 0, &CalendarOptions::default(), |_, _| {}), press_on(&[0, 3]))),
        ("play button", cost(t.play_button("One", false, |_, _| {}), press_on(&[]))),
        ("round toggle", cost(t.round_toggle(an_icon(), "One", false, |_, _| {}), press_on(&[]))),
        ("avatar group", cost(t.avatar_group(&WORDS.map(|word| (word, None)), 2), |_, _| {})),
        ("journey", cost_of_set(0.2, 0.7, |v| t.journey(v, div()))),
        ("route map", cost_of_set(0.2, 0.7, |v| t.route_map(plan(), v))),
        ("countdown", cost(t.countdown(Duration::ZERO, |_| {}), |_, _| {})),
        ("pulse line", cost_of_pulse(&t)),
        ("eyes", cost_of_eyes(&t)),
        ("raised button", cost(t.raised_button("One"), press_on(&[]))),
        ("tilt card", cost(t.tilt_card(div()).size(80.), point_at)),
        ("flip card", cost(t.flip_card(div(), div(), false, |_, _| {}).size(80.), press_on(&[]))),
        ("card ring", cost(t.card_ring(cards(), size(80., 60.), 0, |_, _| {}), key_right)),
        ("card flow", cost(t.card_flow(cards(), size(80., 60.), 0, |_, _| {}), key_right)),
        ("card pile", cost(t.card_pile(cards(), size(80., 60.), 0, |_, _| {}), key_right)),
        ("morph text", cost(t.morph_text("One"), |_, _| {})),
        ("lens text", cost(t.lens_text("One"), |_, _| {})),
        ("lit card", cost(t.lit_card(div().h(20.)), |_, _| {})),
        ("leaning", cost(t.leaning(t.button("One")), |_, _| {})),
        ("before and after", cost(t.before_after(div(), div(), 0.5, |_, _| {}).size(80.), press_on(&[]))),
        ("hold button", cost(t.hold_button("One", |_, _| {}), press_on(&[]))),
        ("island", cost(t.island(div().h(20.), div().h(40.), false, |_, _| {}), press_on(&[]))),
        ("launch bar", cost(t.launch_bar(cards(), |_, _| {}), point_at)),
        ("opening card", cost(t.opening_card("One", div, || div().h(20.), false, |_, _| {}).size(80.), press_on(&[]))),
        ("wheel picker", cost(t.wheel_picker(&WORDS, 0, |_, _| {}), key_down)),
        ("work button", cost_of_work_button(&t)),
        ("endless row", cost(t.endless_row(cards().map(|(_, card)| card.w(40.).h(20.)), 0.), |_, _| {})),
        ("busy card", cost(t.busy_card(div().h(20.), false), |_, _| {})),
        ("confetti", cost(t.confetti(div().h(20.), 0), |_, _| {})),
        ("range calendar", cost(t.range_calendar(nights(), &CalendarOptions::default(), |_, _| {}), press_on(&[2, 9]))),
        ("range picker", cost(t.date_range_picker(nights(), &CalendarOptions::default(), |_, _| {}), press_on(&[]))),
        ("range slider", cost(range(&t), key_right)),
        ("activity grid", cost_after(activity(&t), key_right)),
        ("timeline", cost_of_timeline(&t)),
        ("file drop", cost(t.file_drop(&FileDropOptions::default(), |_, _| {}).w(300.), |_, _| {})),
        ("file row", cost_of_file_row(&t)),
        ("board", cost(board(&t), put_on)),
        ("sortable", cost(sortable(&t), put_on)),
        ("dark switch", cost(t.dark_switch("One", false, |_, _| {}), press_on(&[]))),
        ("photo wall", cost_once_there(wall(&t), press_on(&[2]))),
        ("picture grid", cost(t.picture_grid(two_pictures(), &PictureOptions::default()), |_, _| {})),
        ("tiles", cost(tiles(&t), put_on)),
        ("week schedule", cost(week(&t), put_on)),
        ("picture crop", cost(crop(&t), key_right)),
        ("flow menu", cost(flow(&t), press_on(&[1]))),
        ("pictures", cost_over(|ui, _| _ = t.open_pictures(ui, two_pictures(), 0, &PictureOptions::default()))),
        ("tour", cost_of_tour(&t)),
        ("voice bead", cost(t.voice_bead(["One", "Two", "Six", "Ten"], Voice::Idle, 0.), |_, _| {})),
        ("prompt box", cost(t.prompt_box("One", |_, _, _| {}).el(), |_, _| {})),
        ("thinking steps", cost(t.thinking_steps("One").el(), press_on(&[]))),
        ("node graph", cost(node_graph(&t), move_first)),
        ("day plan", cost(day_plan(&t), move_first)),
        ("globe", cost(a_globe(&t).el().size(100.), point_at)),
        ("flow ribbons", cost_after(t.flow_ribbons([("One", "Two", 1.), ("One", "Six", 2.)]).still().el(), key_right)),
        ("notice pile", cost_of_notice_pile(&t)),
        ("command palette", cost_over(|ui, _| _ = t.open_palette(ui, commands(), "Find"))),
        ("popover", cost_over(|ui, id| _ = t.open_popover(ui, id, div().h(20.)))),
        ("dialog", cost_over(|ui, _| _ = t.open_dialog(ui, div().h(20.)))),
        ("question", cost_over(|ui, _| _ = t.open_confirm(ui, Confirm::new("One", "Two", |_| {})))),
        ("drawer", cost_over(|ui, _| _ = t.open_drawer(ui, DrawerSide::Left, div().h(20.)))),
        ("toast", cost_over(|ui, _| t.toasts().show(ui, "Saved"))),
    ]
}

#[test]
fn every_widget_costs_what_the_table_says() {
    let budget = |nodes, instances, laid_out, written, frames| Cost { nodes, instances, laid_out, written, frames };
    let table = [
        ("button", budget(2, 6, 0, 1, 1)),
        ("icon button", budget(2, 3, 0, 1, 1)),
        ("text area", budget(2, 4, 0, 5, 1)),
        ("checkbox", budget(4, 5, 2, 4, 1)),
        ("switch", budget(2, 3, 0, 16, 9)),
        ("slider", budget(5, 3, 3, 3, 1)),
        ("select", budget(3, 7, 35, 17, 1)),
        ("tabs", budget(17, 17, 7, 11, 1)),
        ("segmented", budget(9, 14, 4, 24, 11)),
        ("radio group", budget(13, 16, 0, 6, 1)),
        ("progress", budget(2, 2, 0, 0, 0)),
        ("spinner", budget(1, 12, 0, 0, 0)),
        ("disclosure", budget(6, 7, 6, 11, 8)),
        ("accordion", budget(19, 24, 10, 35, 8)),
        ("number field", budget(8, 8, 0, 4, 1)),
        ("combobox", budget(5, 6, 44, 21, 1)),
        ("multi select", budget(11, 10, 44, 21, 1)),
        ("field", budget(5, 7, 0, 2, 1)),
        ("code field", budget(20, 10, 9, 13, 1)),
        ("time field", budget(9, 13, 2, 9, 1)),
        ("table", budget(35, 39, 0, 1, 1)),
        ("tree", budget(41, 38, 0, 1, 1)),
        ("code editor", budget(33, 124, 28, 14, 1)),
        ("split pane", budget(7, 2, 0, 1, 1)),
        ("calendar", budget(58, 184, 0, 42, 1)),
        ("date picker", budget(3, 23, 66, 194, 9)),
        ("colour panel", budget(22, 24, 2, 4, 1)),
        ("colour picker", budget(6, 10, 30, 34, 9)),
        ("card", budget(1, 1, 0, 0, 0)),
        ("group box", budget(2, 4, 0, 0, 0)),
        ("divider", budget(1, 1, 0, 0, 0)),
        ("avatar", budget(2, 3, 0, 0, 0)),
        ("badge", budget(1, 4, 0, 0, 0)),
        ("key cap", budget(1, 2, 0, 0, 0)),
        ("meter", budget(3, 3, 3, 3, 1)),
        ("rolling number", budget(7, 24, 6, 96, 28)),
        ("skeleton", budget(1, 1, 0, 0, 0)),
        ("callout", budget(6, 13, 0, 0, 0)),
        ("empty state", budget(3, 6, 0, 0, 0)),
        ("toggle button", budget(2, 5, 0, 1, 1)),
        ("icon toggle", budget(2, 3, 0, 1, 1)),
        ("toggle group", budget(7, 14, 0, 3, 1)),
        ("menu button", budget(3, 7, 18, 15, 1)),
        ("split button", budget(5, 9, 0, 1, 1)),
        ("rating", budget(11, 41, 0, 5, 1)),
        ("shortcut field", budget(4, 7, 4, 18, 1)),
        ("sidebar", budget(10, 22, 0, 3, 1)),
        ("sidebar rail", budget(10, 12, 1, 4, 1)),
        ("toolbar", budget(1, 2, 0, 0, 0)),
        ("status bar", budget(1, 2, 0, 0, 0)),
        ("window bar", budget(14, 7, 0, 1, 1)),
        ("tab strip", budget(19, 28, 0, 4, 1)),
        ("search field", budget(8, 9, 7, 8, 1)),
        ("tool row", budget(14, 15, 0, 1, 1)),
        ("breadcrumb", budget(8, 17, 0, 1, 1)),
        ("pagination", budget(19, 28, 0, 8, 1)),
        ("stepper", budget(18, 20, 12, 11, 1)),
        ("hover card", budget(1, 0, 3, 0, 1)),
        ("description list", budget(4, 3, 0, 0, 0)),
        ("chart", budget(33, 31, 13, 23, 1)),
        ("pie chart", budget(13, 18, 0, 0, 0)),
        ("diff", budget(27, 148, 0, 10, 1)),
        ("carousel", budget(20, 15, 5, 12, 18)),
        ("settings page", budget(56, 38, 40, 13, 1)),
        ("chat", budget(172, 86, 30, 5, 1)),
        ("dock", budget(23, 24, 9, 14, 1)),
        ("soft card", budget(1, 4, 0, 0, 0)),
        ("progress ring", budget(2, 4, 0, 40, 40)),
        ("pace bar", budget(2, 2, 0, 41, 41)),
        ("pace ring", budget(2, 4, 0, 41, 41)),
        ("forecast line", budget(1, 123, 0, 45, 45)),
        ("dial", budget(2, 62, 0, 11, 11)),
        ("level", budget(3, 4, 0, 12, 12)),
        ("waveform", budget(2, 61, 0, 12, 12)),
        ("sparkline", budget(1, 115, 0, 45, 45)),
        ("dot columns", budget(1, 21, 0, 222, 42)),
        ("pick bars", budget(9, 15, 0, 47, 45)),
        ("day strip", budget(23, 21, 6, 31, 11)),
        ("play button", budget(2, 4, 0, 24, 23)),
        ("round toggle", budget(2, 3, 0, 110, 70)),
        ("avatar group", budget(10, 10, 0, 0, 0)),
        ("journey", budget(6, 69, 120, 2351, 40)),
        ("route map", budget(2, 78, 0, 40, 40)),
        ("countdown", budget(31, 77, 0, 0, 0)),
        ("pulse line", budget(1, 0, 0, 5, 1)),
        ("eyes", budget(1, 6, 0, 27, 27)),
        ("raised button", budget(3, 8, 0, 8, 1)),
        ("tilt card", budget(4, 3, 0, 109, 54)),
        ("flip card", budget(5, 1, 5, 81, 82)),
        ("card ring", budget(10, 5, 0, 362, 64)),
        ("card flow", budget(10, 5, 0, 377, 64)),
        ("card pile", budget(10, 5, 0, 375, 64)),
        ("morph text", budget(3, 3, 0, 0, 0)),
        ("lens text", budget(1, 3, 0, 0, 0)),
        ("lit card", budget(6, 2, 0, 0, 0)),
        ("leaning", budget(4, 5, 0, 0, 0)),
        ("before and after", budget(8, 9, 0, 9, 1)),
        ("hold button", budget(6, 5, 0, 1, 17)),
        ("island", budget(6, 3, 390, 180, 60)),
        ("launch bar", budget(11, 5, 10, 175, 35)),
        ("opening card", budget(3, 1, 373, 150, 57)),
        ("wheel picker", budget(9, 11, 0, 127, 44)),
        ("work button", budget(11, 18, 0, 173, 35)),
        ("endless row", budget(11, 0, 0, 0, 0)),
        ("busy card", budget(6, 2, 0, 0, 0)),
        ("confetti", budget(3, 0, 0, 0, 0)),
        ("range calendar", budget(58, 184, 0, 42, 1)),
        ("range picker", budget(3, 26, 66, 194, 9)),
        ("range slider", budget(12, 9, 5, 48, 9)),
        ("activity grid", budget(46, 427, 8, 32, 28)),
        ("timeline", budget(22, 25, 0, 85, 28)),
        ("file drop", budget(5, 254, 0, 0, 0)),
        ("file row", budget(13, 18, 0, 48, 47)),
        ("board", budget(20, 19, 18, 84, 30)),
        ("sortable", budget(18, 27, 16, 92, 30)),
        ("dark switch", budget(2, 11, 0, 1, 1)),
        ("photo wall", budget(11, 6, 131, 698, 35)),
        ("picture grid", budget(11, 6, 0, 0, 0)),
        ("tiles", budget(21, 21, 16, 91, 34)),
        ("week schedule", budget(97, 188, 18, 235, 21)),
        ("picture crop", budget(19, 12, 15, 343, 35)),
        ("flow menu", budget(9, 14, 39, 128, 26)),
        ("pictures", budget(28, 39, 29, 615, 35)),
        ("tour", budget(19, 23, 23, 464, 111)),
        ("voice bead", budget(2, 2, 0, 0, 0)),
        ("prompt box", budget(14, 10, 0, 0, 0)),
        ("thinking steps", budget(11, 11, 138, 64, 16)),
        ("node graph", budget(29, 273, 0, 76, 20)),
        ("day plan", budget(66, 69, 557, 738, 24)),
        ("globe", budget(7, 546, 0, 42, 42)),
        ("flow ribbons", budget(22, 170, 6, 64, 29)),
        ("notice pile", budget(29, 34, 473, 1140, 44)),
        ("command palette", budget(17, 20, 28, 20, 1)),
        ("popover", budget(2, 2, 9, 9, 9)),
        ("dialog", budget(8, 3, 12, 27, 14)),
        ("question", budget(14, 19, 18, 43, 14)),
        ("drawer", budget(9, 3, 13, 31, 15)),
        ("toast", budget(6, 8, 12, 45, 39)),
    ];
    let all = all();
    assert_eq!(all.iter().map(|(name, _)| *name).collect::<Vec<_>>(), table.each_ref().map(|(name, _)| *name));
    for ((name, found), (_, wanted)) in all.into_iter().zip(table) {
        assert_eq!(found, wanted, "{name}");
    }
}

#[test]
fn a_page_of_every_widget_rests() {
    let t = Theme::light();
    // These come in once they are in view.
    let live = div()
        .flex_row()
        .child(a_globe(&t).el().size(60.))
        .child(activity(&t).w(100.))
        .child(t.flow_ribbons([("One", "Two", 1.)]).still().el().size(100.));
    let page = div()
        .flex_col()
        .child(live)
        .child(t.tabs(WORDS.map(|word| (word, div())), 0, |_, _| {}))
        .child(t.segmented(&WORDS, 0, |_, _| {}))
        .child(t.radio_group(&WORDS, 0, |_, _| {}))
        .child(t.progress(0.5))
        .child(t.accordion(WORDS.map(|word| (word, div())), None, |_, _| {}))
        .child(t.number_field(1., 0. ..=9., 1., |_, _| {}))
        .child(t.combobox(&WORDS, 0, |_, _| {}))
        .child(t.multi_select(&WORDS, vec![0, 2], |_, _| {}))
        .child(t.field("One", t.text_field("")).error(Some("Two")))
        .child(t.code_field("00-00", "12", |_, _| {}))
        .child(t.time_field(None, &TimeOptions::default(), |_, _| {}))
        .child(t.date_picker(date(), &CalendarOptions::default(), |_, _| {}))
        .child(t.calendar(date(), &CalendarOptions::default(), |_, _| {}))
        .child(t.color_panel(t.accent, &ColorOptions::default(), |_, _| {}))
        .child(t.color_picker(t.accent, &ColorOptions::default(), |_, _| {}))
        .child(table(&t).el().h(100.))
        .child(tree(&t).el().h(100.))
        .child(code(&t))
        .child(t.split_row(div(), div(), 90., 50. ..=200., |_, _| {}).h(50.))
        .child(t.icon_button(an_icon(), "Close"))
        .child(t.text_area("One"))
        .child(t.group_box("One").child(t.divider()).child(t.skeleton()))
        .child(t.avatar("Ada", None))
        .child(t.badge("One", Tone::Note))
        .child(t.key_cap(&"n".parse().unwrap()))
        .child(t.meter(0.5, 0. ..=1., 0. ..=0.8))
        .child(t.rolling_number(18., |v| format!("{v}")))
        .child(t.callout(Tone::Note, "One", "Two"))
        .child(t.empty_state("One", "Two"))
        .child(t.toolbar().child(t.toggle_button("One", true, |_, _| {})).child(t.toggle_group(
            &WORDS,
            vec![0],
            |_, _| {},
        )))
        .child(window_bar(&t))
        .child(tab_strip(&t))
        .child(t.search_field("One", &SearchOptions::default(), |_, _| {}))
        .child(t.tool_row(tools(), "More"))
        .child(t.menu_button("One", commands()))
        .child(t.split_button("One", commands(), |_, _| {}))
        .child(t.rating(1, 5, |_, _| {}))
        .child(shortcut(&t))
        .child(t.sidebar(places(), 0, |_, _| {}))
        .child(t.sidebar_rail(places(), 0, |_, _| {}))
        .child(t.breadcrumb(&WORDS, |_, _| {}))
        .child(t.pagination(0, 20, |_, _| {}))
        .child(t.stepper(&WORDS, 1, |_, _| {}))
        .child(t.hover_card(div().w(80.).h(20.), || div().h(20.)))
        .child(t.description_list([("One", div().h(20.))]))
        .child(chart(&t))
        .child(t.pie_chart([("One", 1.), ("Two", 2.)], |v| v.to_string()))
        .child(diff(&t))
        .child(t.carousel(WORDS.map(|word| (word, div().h(20.))), 0, |_, _| {}))
        .child(settings(&t, 0))
        .child(chat(&t).el().h(100.))
        .child(dock(&t))
        .child(t.soft_card().child(t.progress_ring(0.5)))
        .child(t.dial(0., 0. ..=1., 0.1, |_, _| {}))
        .child(t.level(an_icon(), 0., |_, _| {}))
        .child(t.waveform([0.5; 60], 0.5, |_, _| {}))
        .child(t.sparkline(vec![1., 2.]))
        .child(t.dot_columns(vec![1., 2.], 0..1))
        .child(t.pick_bars(&BARS, 0, |_, _| {}))
        .child(t.day_strip(Date::MIN, 5, 0, &CalendarOptions::default(), |_, _| {}))
        .child(t.play_button("One", true, |_, _| {}))
        .child(t.round_toggle(an_icon(), "One", true, |_, _| {}))
        .child(t.avatar_group(&WORDS.map(|word| (word, None)), 2))
        .child(t.journey(0.5, div()))
        .child(t.route_map(plan(), 0.5))
        .child(t.countdown(Duration::ZERO, |_| {}))
        .child(t.pulse_line(20, 0. ..=1.).el())
        .child(t.eyes().el())
        .child(t.raised_button("One"))
        .child(t.tilt_card(div()).size(80.))
        .child(t.flip_card(div(), div(), true, |_, _| {}).size(80.))
        .child(t.card_ring(cards(), size(80., 60.), 1, |_, _| {}))
        .child(t.card_flow(cards(), size(80., 60.), 1, |_, _| {}))
        .child(t.card_pile(cards(), size(80., 60.), 1, |_, _| {}))
        .child(t.morph_text("One"))
        .child(t.lens_text("One"))
        .child(t.lit_card(t.leaning(t.button("One"))))
        .child(t.before_after(div(), div(), 0.5, |_, _| {}).h(40.))
        .child(t.hold_button("One", |_, _| {}))
        .child(t.island(div().h(20.), div(), false, |_, _| {}))
        .child(t.launch_bar(cards(), |_, _| {}))
        .child(t.opening_card("One", div, div, false, |_, _| {}).h(40.))
        .child(t.wheel_picker(&WORDS, 1, |_, _| {}))
        .child(t.work_button(["One", "Two", "Six", "Ten"], Work::Done, |_, _| {}))
        .child(t.endless_row(cards().map(|(_, card)| card.w(40.)), 0.))
        .child(t.busy_card(div(), false))
        .child(t.confetti(div(), 2))
        .child(t.range_calendar(nights(), &CalendarOptions::default(), |_, _| {}))
        .child(t.date_range_picker(nights(), &CalendarOptions::default(), |_, _| {}))
        .child(range(&t))
        .child(t.timeline(WORDS.map(TimelineItem::new), 1))
        .child(t.file_drop(&FileDropOptions::default(), |_, _| {}))
        .child(t.file_row("One", 1, FileState::Sending(0.5), &FileRowOptions::default(), |_, _| {}))
        .child(board(&t))
        .child(sortable(&t))
        .child(t.dark_switch("One", true, |_, _| {}))
        .child(t.picture_grid(two_pictures(), &PictureOptions::default()))
        .child(tiles(&t))
        .child(week(&t))
        .child(crop(&t))
        .child(flow(&t))
        .child(t.voice_bead(["One", "Two", "Six", "Ten"], Voice::Idle, 0.))
        .child(t.prompt_box("One", |_, _, _| {}).el())
        .child(node_graph(&t))
        .child(day_plan(&t))
        .child(wall(&t))
        .child(t.notice_pile(|_, _, _| {}).el())
        .child(t.status_bar());
    let mut ui = ui_with(page);
    move_to(&mut ui, point(5., 5.));
    settle(&mut ui);
    // The photos come one after the other.
    run_on(&mut ui, &mut (Instant::now() + Duration::from_secs(2)));
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
}
