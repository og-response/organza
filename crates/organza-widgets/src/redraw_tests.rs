//! Widgets in a [`View`]: a page that is drawn again from its state looks as one made anew, and what the user is doing
//! goes on.

use std::time::{Duration, Instant};

use organza::text::FakeText;
use organza::{
    Color, El, Event, Key, Menu, MenuItem, NodeId, Rect, Slot, Ui, View, div, point, rgb, size, text, text_input,
};

use crate::test_support::*;
use crate::{
    ActivityOptions, BoardCard, BoardColumn, BoardOptions, CalendarOptions, ColorOptions, Column, CropOptions, Date,
    DiffOptions, DockLayout, DockOptions, DockPanel, FileDropOptions, FileRowOptions, FileState, FlowItem, FlowLink,
    GlobePlace, GraphLayout, GraphLink, GraphNode, GraphOptions, PaceOptions, Picture, PictureOptions, PlanSpan,
    PlanTask, RangeOptions, Rolyn, RoutePlan, ScheduleAct, ScheduleEvent, ScheduleOptions, SearchOptions, Series,
    Setting, SettingsOptions, SettingsPage, ShortcutOptions, SidebarItem, StripOptions, StripTab, TabAct, Theme, Tile,
    TileOptions, TilePlace, Time, TimeOptions, TimelineItem, TreeItem, Value, Voice, WindowBarOptions, Work,
};

/// A generator of numbers for the random test.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// What the random page is drawn from.
#[derive(Clone, Debug, Default)]
struct State {
    dark: bool,
    on: bool,
    chosen: usize,
    options: usize,
    share: f32,
    number: f64,
    most: f64,
    open: Option<usize>,
    cents: bool,
    tip: bool,
    several: Vec<usize>,
    code: String,
    time: Option<Time>,
    error: Option<String>,
    color: Color,
    keys: Option<Key>,
    layout: Option<DockLayout>,
    range: (f32, f32),
    days: Option<(Date, Date)>,
    board: Vec<Vec<usize>>,
    tiles: Vec<TilePlace>,
    part: Option<Rect>,
    events: Vec<ScheduleEvent>,
}

const NAMES: [&str; 5] = ["Ant", "Bee", "Cat", "Dog", "Eel"];

fn draw(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let pages = |of: &str| names.iter().map(|&name| (name, text(format!("{of} {name}")))).collect::<Vec<_>>();
    let cents = state.cents;
    let words = move |v: f64| if cents { format!("{v:.2} c") } else { format!("${v:.0}") };
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let share = || view.on_value(|s: &mut State, v| s.share = v);
    let turn = || view.on_value(|s: &mut State, on| s.on = on);
    let number = view.on_value(|s: &mut State, v| s.number = v);
    let several = view.on_value(|s: &mut State, v| s.several = v);
    let code = view.on_value(|s: &mut State, v| s.code = v);
    let time = view.on_value(|s: &mut State, v| s.time = v);
    let clock = TimeOptions { twelve_hours: cents, last: Time::new(18, 0, 0), ..Default::default() };
    let several = theme.multi_select(names, &state.several, several);
    let color = view.on_value(|s: &mut State, color| s.color = color);
    let options = ColorOptions { opacity: true, ready: vec![rgb(0xff0000), rgb(0x00ff00)], ..Default::default() };
    let button = theme.button("Dark").on_click(view.on(|s: &mut State| s.dark = !s.dark));
    let button = if state.tip { theme.tooltip(button, "What it does") } else { button };
    let rows = [
        theme.checkbox("Mail", state.on, turn()),
        theme.switch(state.on, turn()),
        theme.slider(state.share, share()),
        theme.progress(state.share),
        theme.meter(state.share * 100., 0. ..=100., 10. ..=60.),
        theme.segmented(names, state.chosen, chosen()),
        theme.radio_group(names, state.chosen, chosen()),
        theme.select(names, state.chosen, chosen()),
        theme.combobox(names, state.chosen, chosen()),
        theme.number_field(state.number, 0. ..=state.most, 0.5, number),
        theme.rolling_number(state.number, words),
        theme.field("Several", several).hint("Any of them").error(&state.error).into(),
        theme.code_field(if state.tip { "000-000" } else { "AAAA" }, &state.code, code),
        theme.time_field(state.time, &clock, time),
        theme.disclosure("More", text("Less"), state.on, turn()),
        theme.accordion(pages("Part"), state.open, view.on_value(|s: &mut State, i| s.open = i)),
        theme.tabs(pages("Page"), state.chosen, chosen()),
        theme.color_picker(state.color, &options, color),
        button,
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Three to five places, of which the third starts a part.
fn places(names: &[&str], badge: &str) -> Vec<SidebarItem> {
    let item = |(i, &name): (usize, &&str)| match i {
        1 => SidebarItem::new(name).badge(badge),
        2 => SidebarItem::new(name).section("More"),
        _ => name.into(),
    };
    names.iter().enumerate().map(item).collect()
}

/// A menu with an item for each of `names`.
fn menu(names: &[&str]) -> Menu {
    names.iter().fold(Menu::new("Names"), |menu, &name| menu.item(MenuItem::new(name, |_| {})))
}

/// The bars, the ways through an app and the other widgets that [`draw`] has no room for.
fn draw_ways(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let keys = view.on_value(|s: &mut State, keys| s.keys = keys);
    let badge = if state.tip { "12" } else { "" };
    let bar = theme
        .toolbar()
        .child(theme.toggle_button("On", state.on, view.on_value(|s: &mut State, on| s.on = on)))
        .child(theme.menu_button("Names", menu(names)))
        .child(theme.split_button("Dark", menu(names), view.on(|s: &mut State| s.dark = !s.dark)));
    let name = theme.button("Ada");
    // One that folds in a narrow window.
    let folds = if state.cents {
        theme.sidebar_rail(places(names, badge), state.chosen, chosen())
    } else {
        theme.sidebar(places(names, badge), state.chosen, chosen())
    };
    let act = view.on_value(|s: &mut State, act| {
        if let TabAct::Open(i) = act {
            s.chosen = i;
        }
    });
    // As many as have room: how far they are scrolled depends on what the user did before.
    let tabs = names[1..].iter().map(|&name| StripTab::new(name).changed(state.tip && name == NAMES[1]));
    let tabs = theme.tab_strip(tabs, state.chosen, &StripOptions::default(), act);
    let tools = names.iter().map(|&name| MenuItem::new(name, |_| {}));
    let search = SearchOptions { placeholder: badge.into(), ..Default::default() };
    let rows = [
        bar,
        folds,
        tabs,
        theme.window_bar(theme.button("One"), &WindowBarOptions { buttons: true, ..Default::default() }),
        theme.tool_row(tools, "More"),
        theme.search_field(&state.code, &search, view.on_value(|s: &mut State, words| s.code = words)),
        theme.rating(state.chosen, state.options, chosen()),
        theme.shortcut_field(state.keys.clone(), &ShortcutOptions::default(), keys),
        theme.sidebar(places(names, badge), state.chosen, chosen()),
        theme.sidebar_rail(places(names, badge), state.chosen, chosen()),
        theme.breadcrumb(names, chosen()),
        theme.pagination(state.chosen, if state.cents { 40 } else { state.options }, chosen()),
        theme.stepper(names, state.chosen, chosen()),
        if state.tip { theme.hover_card(name, || text("Ada Lovelace")) } else { name },
        theme.description_list(names.iter().map(|&name| (name, text(state.number.to_string())))),
        theme.status_bar().child(text(format!("{} names", names.len()))),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// A panel with a `content` for each of `names`, of which the first does not close.
fn panels(names: &[&str], content: impl Fn(&str) -> El) -> Vec<DockPanel> {
    let panel = |(i, &name): (usize, &&str)| {
        let panel = DockPanel::new(name, name, content(name));
        if i == 0 { panel } else { panel.closable() }
    };
    names.iter().enumerate().map(panel).collect()
}

/// All panels in two places.
fn two_places() -> DockLayout {
    let [a, b, rest @ ..] = NAMES;
    DockLayout::row([(0.5, DockLayout::tabs([a, b])), (0.5, DockLayout::tabs(rest))])
}

/// Two rows of values for a chart with the names `names`.
fn series(names: &[&str], share: f32) -> [Series; 2] {
    let values =
        |by: f64| names.iter().enumerate().map(|(i, _)| (i as f64 + f64::from(share)) * by).collect::<Vec<_>>();
    [Series::bars("One", values(1.)), Series::line("Two", values(2.5))]
}

/// Those that fill a part of a window. A search in the settings and what is unfolded in a diff are in no state, so
/// these are in [`unheard_large`] alone.
fn draw_large(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let cents = state.cents;
    let words = move |v: f64| if cents { format!("{v:.2} c") } else { format!("${v:.0}") };
    let mut chart = theme.chart(names.iter().copied(), series(names, state.share)).format(words);
    if state.tip {
        chart = chart.stacked().range(0. ..=state.most);
    }
    let parts = names.iter().enumerate().map(|(i, &name)| (name, i as f64 + 1.));
    let pages = names.iter().map(|&name| (name, div().h(60.).child(text(name))));
    let layout = state.layout.clone().unwrap_or_else(two_places);
    let layout_to = view.on_value(|s: &mut State, layout| s.layout = Some(layout));
    let rows = [
        chart.el().h(200.),
        theme.pie_chart(parts, words).h(200.),
        theme.carousel(pages, state.chosen, chosen()),
        theme.dock(panels(names, |name| text(name)), layout, &DockOptions::default(), layout_to).h(400.),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those for the cards of a dashboard.
fn draw_glance(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let share = || view.on_value(|s: &mut State, v| s.share = v);
    let turn = || view.on_value(|s: &mut State, on| s.on = on);
    let bars: Vec<(&str, f32)> = names.iter().enumerate().map(|(i, &name)| (name, i as f32 + state.share)).collect();
    let values: Vec<f32> = bars.iter().map(|bar| bar.1).collect();
    let people: Vec<_> = names.iter().map(|&name| (name, None)).collect();
    let most = if state.tip { 1. } else { 2. };
    let route = vec![point(0., 0.), point(0., -90.), point(state.most as f32, -90.)];
    let today = Date::new(2026, 12, 30);
    let rows = [
        theme.progress_ring(state.share).child(text("Done")),
        theme.dial(state.share, 0. ..=most, 0.1, share()),
        theme.level(an_icon(), state.share, share()),
        theme.waveform(values.iter().copied(), state.share, share()),
        theme.sparkline(values.clone()),
        theme.dot_columns(values, 0..1),
        theme.pick_bars(&bars, state.chosen, chosen()),
        theme.day_strip(
            Date::new(2026, 12, 29).unwrap(),
            state.options,
            state.chosen,
            &CalendarOptions { today: today.filter(|_| state.tip), ..Default::default() },
            chosen(),
        ),
        theme.play_button("Play", state.on, turn()),
        theme.round_toggle(an_icon(), "Bell", state.on, turn()),
        theme.avatar_group(&people, 2),
        theme.journey(state.share, text(">")),
        theme.route_map(RoutePlan { route, ..Default::default() }, state.share),
        theme.countdown(Duration::ZERO, |_| {}),
        theme.pulse_line(20, 0. ..=1.).el(),
        theme.soft_card().child(theme.eyes().el()),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// The look of Rolyn, on controls that it draws in another way, with the parts that came with it.
fn draw_rolyn(state: &State, view: &View<State>) -> El {
    let color = Rolyn::ALL[state.options % Rolyn::ALL.len()];
    let theme = if state.dark { color.dark() } else { color.light() };
    let names = &NAMES[..state.options];
    let pace = PaceOptions { pace: state.tip.then_some(0.5), planned: 0.1, color: None };
    let values: Vec<f32> = names.iter().enumerate().map(|(i, _)| i as f32 * state.share).collect();
    let rows = [
        theme.ambient_light(theme.accent),
        theme.pace_bar(state.share * 1.5, pace),
        theme.pace_ring(state.share * 1.5, pace).child(text("Left")),
        theme.forecast_line(values, 1),
        theme.gloss_tile(an_icon(), theme.accent, 44.),
        theme.quiet_tile(an_icon(), theme.accent, 44.),
        theme.floating_bar().child(theme.icon_button(an_icon(), "Add")),
        theme.card().child(theme.primary_button("Save")).child(theme.button("Cancel")),
        theme.segmented(names, state.chosen, view.on_value(|s: &mut State, i| s.chosen = i)),
        theme.toggle_button("Repeat", state.on, view.on_value(|s: &mut State, on| s.on = on)),
        theme.checkbox("Repeat", state.on, view.on_value(|s: &mut State, on| s.on = on)),
        theme.switch(state.on, view.on_value(|s: &mut State, on| s.on = on)),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// The same with a state that does not follow them.
fn unheard_glance(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let bars = NAMES.map(|name| (name, name.len() as f32));
    let first = Date::new(2026, 12, 29).unwrap();
    let rows = [
        theme.dial(5., 0. ..=9., 0.5, |_, _| {}),
        theme.level(an_icon(), 0.3, |_, _| {}),
        theme.waveform([0.3, 0.8, 0.1], 0.2, |_, _| {}),
        theme.pick_bars(&bars, 1, |_, _| {}),
        theme.day_strip(first, 5, 1, &CalendarOptions::default(), |_, _| {}),
        theme.play_button("Play", false, |_, _| {}),
        theme.round_toggle(an_icon(), "Bell", true, |_, _| {}),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// What stands in depth.
fn draw_depth(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let cards = || NAMES[..state.options].iter().map(|&name| (name, text(name)));
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let card = size(90., 70.);
    let rows = [
        theme.card_ring(cards(), card, state.chosen, chosen()),
        theme.card_flow(cards(), card, state.chosen, chosen()),
        theme.card_pile(cards(), card, state.chosen, chosen()),
        theme
            .flip_card(text("One"), theme.button("Two"), state.on, view.on_value(|s: &mut State, on| s.on = on))
            .h(80.),
        theme.tilt_card(theme.button("Dark").on_click(view.on(|s: &mut State| s.dark = !s.dark))).h(80.),
        theme.raised_button("On").on_click(view.on(|s: &mut State| s.on = !s.on)),
        div().relative().h(200.).child(theme.loading_screen("Files", state.share, |_| {})),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those that move for a reason. A card that opens is not here: the page of this test closes what is open by itself, and
/// the card stays hidden for as long as it is not told.
fn draw_show(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let chosen = || view.on_value(|s: &mut State, i| s.chosen = i);
    let work = [Work::Idle, Work::Busy, Work::Done, Work::Failed][state.chosen % 4];
    let voice = [Voice::Idle, Voice::Listening, Voice::Thinking, Voice::Speaking][state.chosen % 4];
    let next = view.on(|s: &mut State| s.chosen += 1);
    let turn = view.on_value(|s: &mut State, on| s.on = on);
    let cover = |name: &str| div().h(60.).child(text(name));
    let page = div().flex_col().gap(4.).items_start().children([
        theme
            .before_after(cover("Old"), cover("New"), state.share, view.on_value(|s: &mut State, v| s.share = v))
            .w(200.),
        theme.hold_button(if state.tip { "Delete" } else { "Delete all" }, view.on(|s: &mut State| s.dark = !s.dark)),
        theme.island(text(names[0]), theme.button("Pause").on_click(|_, _| {}), state.on, turn),
        // One icon, as Tab stops at the one that had the focus last, which is not in the state either.
        theme.launch_bar([(names[state.chosen % names.len()], div())], view.on_value(|s: &mut State, _| s.chosen = 0)),
        theme.wheel_picker(names, state.chosen, chosen()),
        theme.work_button(["Save", "Saving", "Saved", if state.tip { "Again" } else { "Try again" }], work, next),
        // All of its items are in view. Where the user has moved one that is longer is not in the state.
        theme.endless_row(names.iter().map(|&name| theme.button(name)), if state.cents { 0. } else { 30. }).w(420.),
        theme.busy_card(text("Three"), state.on).w(200.),
        theme.voice_bead(["Rest", "Hear", "Think", "Speak"], voice, state.share).size(60.),
    ]);
    div().bg(theme.background).child(theme.confetti(page, state.chosen))
}

/// Those for data that lives.
fn draw_live(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let chosen = view.on_value(|s: &mut State, i| s.chosen = i);
    let places = names.iter().enumerate().map(|(i, &name)| {
        let place = GlobePlace::new(name, 20. * i as f64, 30. * i as f64);
        if state.tip { place.note("Here") } else { place }
    });
    let flows = names.iter().enumerate().map(|(i, &name)| ("All", name, i as f64 + f64::from(state.share)));
    let cents = state.cents;
    let ribbons =
        theme.flow_ribbons(flows).format(move |v| if cents { format!("{v:.2} c") } else { format!("${v:.0}") });
    let globe = theme.globe(places).ways([(0, 1), (state.chosen, 0)]).facing(0., 0.).on_pick(chosen);
    let rows = [globe.el(), if state.on { ribbons.color("All", state.color).el() } else { ribbons.el() }];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// The same with a state that does not follow them.
fn unheard_live(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let rows = [
        theme.globe([GlobePlace::new("Ant", 0., 0.), GlobePlace::new("Bee", 30., 40.)]).ways([(0, 1)]).el(),
        theme.flow_ribbons([("Ant", "Bee", 2.), ("Ant", "Cat", 3.), ("Cat", "Dog", 1.)]).el(),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those for days, files, cards and pictures. A calendar on the page is not here, as the month that it shows is in no
/// state, and the boards and the grid have one card and one picture, as Tab stops at the one that had the focus last.
fn draw_everyday(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let turn = view.on_value(|s: &mut State, on| s.on = on);
    let days = CalendarOptions { today: Date::new(2026, 12, 30).filter(|_| state.tip), ..Default::default() };
    let range = RangeOptions {
        bars: names.iter().map(|name| name.len() as f32 + state.share).collect(),
        step: if state.cents { 0.25 } else { 0.01 },
        ..Default::default()
    };
    let counts = (0..40).map(|day| day * state.chosen as u32);
    let file = [FileState::Waiting, FileState::Sending(state.share), FileState::Done, FileState::Failed("No".into())];
    let drop = FileDropOptions { words: names.join(", "), ..Default::default() };
    let card = || BoardCard::new(names[state.chosen % names.len()], text("One"));
    let columns = names.iter().map(|&name| if state.tip { BoardColumn::new(name) } else { name.into() });
    let words = if state.cents { |at: f32| format!("{at:.2} c") } else { |at: f32| format!("{at:.0}") };
    let image = an_image();
    let rows = [
        theme.date_range_picker(state.days, &days, view.on_value(|s: &mut State, days| s.days = Some(days))),
        theme.range_slider(state.range, &range, words, view.on_value(|s: &mut State, range| s.range = range)).w(300.),
        theme.activity_grid(Date::MIN, counts, &ActivityOptions::default(), |day, n| format!("{n} on {}", day.day())),
        theme.timeline(names.iter().map(|&name| TimelineItem::new(name).words("Two")), state.chosen),
        theme.file_drop(&drop, |_, _| {}),
        theme.file_row(names[0], state.number as u64, file[state.chosen % 4].clone(), &FileRowOptions::default(), {
            view.on_value(|s: &mut State, _| s.chosen = 0)
        }),
        theme
            .board(columns, [card()], &state.board, &BoardOptions::default(), {
                view.on_value(|s: &mut State, board| s.board = board)
            })
            .h(160.),
        theme.sortable([card()], vec![0], &BoardOptions::default(), |_, _| {}),
        theme.dark_switch("Dark", state.on, turn),
        theme.picture_grid([Picture::new(image, names[state.chosen % names.len()])], &PictureOptions::default()),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Tiles, a week and a frame around a part of a picture. The menu is not here, as its panel closes a while after the
/// pointer has left. Of tiles and events there is one, as there is one card, and the week shows all of its hours.
fn draw_larger(state: &State, view: &View<State>) -> El {
    let theme = if state.dark { Theme::dark() } else { Theme::light() };
    let names = &NAMES[..state.options];
    let name = names[state.chosen % names.len()];
    let tile = Tile::new(name, text("One"));
    let tile = if state.tip { tile.beside(text("Two")) } else { tile };
    let grid = TileOptions { columns: if state.cents { 4 } else { 6 }, ..Default::default() };
    let hours = ScheduleOptions { days: state.options, hour: 16., halves: None, ..Default::default() };
    let crop = CropOptions { aspect: state.on.then_some(1.), round: state.tip, ..Default::default() };
    let rows = [
        theme.tiles([tile], state.tiles.clone(), &grid, view.on_value(|s: &mut State, tiles| s.tiles = tiles)),
        theme
            .picture_crop(an_image(), state.part.unwrap_or(Rect::new(0., 0., 1., 1.)), &crop, {
                view.on_value(|s: &mut State, part| s.part = Some(part))
            })
            .h(200.),
        theme
            .week_schedule(monday(), state.events.clone(), &hours, {
                view.on_value(|s: &mut State, act| match act {
                    ScheduleAct::Change(i, event) => s.events[i] = event,
                    ScheduleAct::Remove(i) => _ = s.events.remove(i),
                    _ => {}
                })
            })
            .h(480.),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

fn monday() -> Date {
    Date::new(2027, 1, 4).expect("a day")
}

/// Something that takes two hours.
fn event(name: &str, day: i64, hour: u8) -> ScheduleEvent {
    let at = |hour| Time::new(hour, 0, 0).expect("a time");
    ScheduleEvent::new(name, monday().plus_days(day), at(hour), at(hour + 2))
}

fn seeds() -> u64 {
    std::env::var("ORGANZA_FUZZ_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(40)
}

fn window<S: 'static>(view: &View<S>) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(420., 1400.), 1., div().size_full().child(view.el()));
    ui.set_reduced_motion(true);
    add_image(&mut ui);
    ui.prepare();
    ui
}

/// The nodes under `id` in their order.
fn nodes(ui: &Ui, id: NodeId, into: &mut Vec<NodeId>) {
    into.push(id);
    ui.children(id).into_iter().for_each(|child| nodes(ui, child, into));
}

/// All that a page says of its nodes, and of what is open over it.
fn told(ui: &Ui) -> Vec<String> {
    let mut all = Vec::new();
    nodes(ui, ui.root(), &mut all);
    ui.overlays().into_iter().for_each(|id| nodes(ui, id, &mut all));
    let of = |&id: &NodeId| {
        let words = (ui.text(id), ui.input_text(id));
        let told = format!("{words:?} {:?} {:?} {:?} {:?}", ui.bounds(id), ui.access(id), ui.paint(id), ui.style(id));
        told.replace("-0.0,", "0.0,")
    };
    all.iter().map(of).collect()
}

/// The nodes that Tab stops at, by their places in the page.
fn stops(ui: &mut Ui) -> String {
    let mut all = Vec::new();
    nodes(ui, ui.root(), &mut all);
    ui.overlays().into_iter().for_each(|id| nodes(ui, id, &mut all));
    let mut stops = Vec::new();
    // Tab goes on from where the focus was last.
    while stops.is_empty() || stops.first() != stops.last() || stops.len() == 1 {
        ui.focus_next();
        stops.push(all.iter().position(|&id| Some(id) == ui.focused()));
    }
    stops.pop();
    let first = stops.iter().enumerate().min_by_key(|(_, stop)| **stop).map_or(0, |(i, _)| i);
    stops.rotate_left(first);
    ui.blur();
    format!("{stops:?}")
}

fn same(seen: &[String], wanted: &[String], when: &str) {
    for (i, (seen, wanted)) in seen.iter().zip(wanted).enumerate() {
        assert_eq!(seen, wanted, "{when}, line {i}");
    }
    assert_eq!(seen.len(), wanted.len(), "{when}");
}

fn change(s: &mut State, rng: &mut Rng) {
    match rng.below(22) {
        0 => s.dark = !s.dark,
        1 => s.on = !s.on,
        2 => s.chosen = rng.below(6),
        3 => s.options = 2 + rng.below(4),
        4 => s.share = rng.below(11) as f32 / 10.,
        5 => s.number = rng.below(2000) as f64 / 2.,
        6 => s.most = 10f64.powi(1 + rng.below(3) as i32),
        7 => s.open = Some(rng.below(6)).filter(|&i| i < 5),
        8 => s.several = (0..rng.below(4)).map(|_| rng.below(6)).collect(),
        9 => s.code = ["", "12", "1234", "12-34-56", "abc"][rng.below(5)].to_string(),
        10 => s.time = Time::new(rng.below(25) as u8, rng.below(60) as u8, 0),
        11 => s.error = [None, Some("Wrong"), Some("")][rng.below(3)].map(str::to_string),
        12 => s.color = organza::rgba([0xff0000ff, 0x808080ff, 0x00000000, 0x12ab56cd][rng.below(4)]),
        14 => s.layout = [None, Some(DockLayout::tabs(NAMES[1..].iter().copied()))][rng.below(2)].clone(),
        15 => s.range = [(0.2, 0.8), (0.5, 0.5), (0., 0.25)][rng.below(3)],
        16 => {
            let day = |day| Date::new(2026, 12, day).expect("a day");
            s.days = [None, Some((day(3), day(9))), Some((day(30), day(30)))][rng.below(3)];
        }
        17 => s.board = [vec![vec![0]], vec![vec![], vec![0]], vec![]][rng.below(3)].clone(),
        18 => {
            s.tiles = [vec![], vec![TilePlace::new(1, 0, 2, 2)], vec![TilePlace::new(9, 3, 9, 1)]][rng.below(3)].clone()
        }
        19 => s.part = [None, Some(Rect::new(0.5, 0.5, 0.25, 0.5)), Some(Rect::new(0.9, 0., 0.5, 1.))][rng.below(3)],
        20 => s.events = [vec![], vec![event("One", 0, 9)], vec![event("Two", 1, 21)]][rng.below(3)].clone(),
        13 => s.keys = [None, Some("f5"), Some("cmd-s")][rng.below(3)].map(|keys| keys.parse().expect("a key")),
        _ => (s.cents, s.tip) = (rng.below(2) == 0, rng.below(2) == 0),
    }
    s.number = s.number.min(s.most);
}

/// Does what a user may.
fn act(ui: &mut Ui, rng: &mut Rng) {
    let at = point(rng.below(420) as f32, rng.below(1400) as f32);
    let what = rng.below(8);
    if what < 5 {
        // No hand is so quick that a key and what takes the focus after it are in one frame.
        ui.prepare();
    }
    match what {
        0..3 => {
            ui.dispatch(Event::MouseDown { pos: at });
            if rng.below(3) == 0 {
                ui.dispatch(Event::MouseMove { pos: point(at.x + 30., at.y + 20.) });
            }
            ui.dispatch(Event::MouseUp { pos: at });
        }
        3 => {
            ui.dispatch(Event::MouseMove { pos: at });
        }
        4 => ui.focus_next(),
        5 => _ = ui.edit(organza::EditCommand::Insert(["1", "a", "20", ":"][rng.below(4)].into())),
        _ => {
            let keys =
                ["down", "up", "right", "left", "home", "end", "enter", "space", "escape", "pageup", "backspace"];
            let _ = ui.key(&organza::Key { name: keys[rng.below(keys.len())].into(), ..Default::default() });
        }
    }
    if rng.below(3) == 0 {
        ui.prepare();
    }
}

#[test]
fn a_page_drawn_again_from_its_state_is_the_page_made_anew() {
    is_as_made_anew(draw);
}

#[test]
fn a_page_of_bars_and_ways_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_ways);
}

#[test]
fn a_page_of_large_widgets_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_large);
}

#[test]
fn a_page_of_data_that_lives_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_live);
}

#[test]
fn a_page_of_data_that_lives_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_live);
}

#[test]
fn a_page_of_cards_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_glance);
    is_as_made_anew(draw_rolyn);
}

#[test]
fn a_page_in_depth_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_depth);
}

#[test]
fn a_page_of_everyday_widgets_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_everyday);
}

#[test]
fn a_page_of_tiles_and_events_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_larger);
}

#[test]
fn a_page_of_what_moves_drawn_again_is_the_page_made_anew() {
    is_as_made_anew(draw_show);
}

fn is_as_made_anew(draw: fn(&State, &View<State>) -> El) {
    for seed in 1..=seeds() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(seed));
        let start = State { options: 3, most: 100., ..Default::default() };
        let view = View::new(start, draw);
        let mut ui = window(&view);
        for step in 0..30 {
            match rng.below(5) {
                0..2 => (0..1 + rng.below(3)).for_each(|_| view.update(&mut ui, |s| change(s, &mut rng))),
                _ => act(&mut ui, &mut rng),
            }
            if rng.below(4) != 0 {
                continue;
            }
            // Nothing is open, pointed at or focused in a page that is new. A widget hears of a focus in the next frame, and
            // only then that it ends.
            ui.prepare();
            ui.dispatch(Event::MouseMove { pos: point(419., 1399.) });
            ui.blur();
            ui.prepare();
            ui.overlays().into_iter().for_each(|id| ui.close_overlay(id));
            // A time that is half typed is in no state yet. It gives way to one that is.
            view.update(&mut ui, |s| s.time = s.time.or(Time::new(12, 0, 0)));
            ui.prepare();
            let state = view.read(State::clone);
            // Nor is an empty cell of a code before a filled one.
            view.update(&mut ui, |s| s.code.clear());
            ui.prepare();
            view.update(&mut ui, |s| s.code.clone_from(&state.code));
            ui.prepare();
            let mut anew = window(&View::new(state.clone(), draw));
            let when = format!("seed {seed}, step {step}, {state:?}");
            same(&told(&ui), &told(&anew), &when);
            assert_eq!(stops(&mut ui), stops(&mut anew), "{when}");
        }
    }
}

/// A page whose state does not follow its widgets: only the colours are drawn from it.
fn unheard(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let pages = |of: &str| NAMES.iter().map(|&name| (name, text(format!("{of} {name}")))).collect::<Vec<_>>();
    let march = Date::new(2024, 3, 14).expect("a day");
    let options = CalendarOptions::default();
    let table = theme.table([Column::new("Name", 90.), Column::new("Size", 60.).right()], 300, |row, column| {
        format!("{row} {column}")
    });
    let table = table.on_sort(|_, _, _| {}).on_select_rows(|_, _| {}).on_move(|_, _, _| {});
    let leaves = |of: usize| (0..8).map(move |i| TreeItem::new(of * 10 + i, format!("Leaf {i}")));
    let tree = theme.tree((1..6).map(|i| TreeItem::new(i, format!("Branch {i}")).children(leaves(i))));
    let tree = tree.on_select_items(|_, _| {}).on_move(|_, _, _| {});
    let left = [
        theme.checkbox("Mail", false, |_, _| {}),
        theme.switch(true, |_, _| {}),
        theme.slider(0.3, |_, _| {}),
        theme.segmented(&NAMES, 1, |_, _| {}),
        theme.radio_group(&NAMES, 2, |_, _| {}),
        theme.select(&NAMES, 3, |_, _| {}),
        theme.combobox(&NAMES, 0, |_, _| {}),
        theme.number_field(5., 0. ..=20., 0.5, |_, _| {}),
        theme.text_field("words"),
        theme.disclosure("More", text("Less"), false, |_, _| {}),
        theme.accordion(pages("Part"), Some(1), |_, _| {}),
        theme.date_picker(Some(march), &options, |_, _| {}),
        theme.field("Several", theme.multi_select(&NAMES, vec![1, 2], |_, _| {})).hint("Any").into(),
        theme.code_field("0000", "12", |_, _| {}),
        theme.time_field(None, &TimeOptions::default(), |_, _| {}),
        theme.tabs(pages("Page"), 0, |_, _| {}),
    ];
    let panes = [div().size_full().bg(theme.hover), div().size_full().bg(theme.pressed)];
    let [first, second] = panes;
    let right = [
        theme.calendar(Some(march), &options, |_, _| {}),
        theme.color_panel(rgb(0x336699), &ColorOptions::default(), |_, _| {}),
        theme.color_picker(rgb(0x336699), &ColorOptions::default(), |_, _| {}),
        table.el().h(200.),
        tree.el().h(200.),
        theme.code_editor("rust", "fn one() {\n    two();\n}\n".repeat(9)).el().h(100.),
        theme.split_row(first, second, 60., 20. ..=150., |_, _| {}).h(60.),
        theme.scroll_area(div().h(500.).bg(theme.hover)).h(100.),
    ];
    let column = |rows: Vec<El>| div().w(210.).flex_col().gap(4.).children(rows);
    div().bg(theme.background).flex_row().child(column(left.into())).child(column(right.into()))
}

/// Those that [`unheard`] has no room for, in the same way.
fn unheard_ways(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let bar = theme
        .toolbar()
        .child(theme.toggle_button("On", false, |_, _| {}))
        .child(theme.toggle_group(&NAMES[..3], vec![1], |_, _| {}))
        .child(theme.menu_button("Names", menu(&NAMES)))
        .child(theme.split_button("One", menu(&NAMES), |_, _| {}));
    let rows = [
        bar,
        theme.rating(2, 5, |_, _| {}),
        theme.shortcut_field(None, &ShortcutOptions::default(), |_, _| {}),
        theme.sidebar(places(&NAMES, "3"), 1, |_, _| {}),
        theme.sidebar_rail(places(&NAMES, "3"), 1, |_, _| {}),
        theme.breadcrumb(&["A", "B", "C", "D", "E", "F"], |_, _| {}),
        theme.pagination(0, 40, |_, _| {}),
        theme.stepper(&NAMES, 4, |_, _| {}),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// The large ones, in the same way.
fn unheard_large(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let before = "fn one() {\n    two();\n}\n".repeat(12);
    let after = before.replacen("two", "three", 2);
    let page = |name: &'static str| {
        let settings =
            [Setting::new("Mail", theme.switch(true, |_, _| {})), Setting::new(name, theme.text_field(name))];
        SettingsPage::new(name).group("All", settings)
    };
    let diff = theme.diff("rust", before, after).options(DiffOptions { context: 1, ..DiffOptions::default() });
    let rows = [
        theme.chart(NAMES, series(&NAMES, 0.5)).el().h(180.),
        theme.pie_chart([("One", 1.), ("Two", 2.)], |v| v.to_string()).h(150.),
        theme.carousel(NAMES.map(|name| (name, div().h(60.).child(text(name)))), 1, |_, _| {}),
        theme.settings(NAMES[..3].iter().map(|&name| page(name)), 0, &SettingsOptions::default(), |_, _| {}).h(300.),
        diff.el().h(200.),
        theme
            .dock(
                panels(&NAMES, |name| theme.text_field(name).w(60.)),
                two_places(),
                &DockOptions::default(),
                |_, _| {},
            )
            .h(300.),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those that stand in depth, in the same way.
fn unheard_depth(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let cards = || NAMES.map(|name| (name, text(name)));
    let card = size(90., 70.);
    let rows = [
        theme.card_ring(cards(), card, 1, |_, _| {}),
        theme.card_flow(cards(), card, 2, |_, _| {}),
        theme.card_pile(cards(), card, 3, |_, _| {}),
        theme.flip_card(text("One"), theme.button("Two"), false, |_, _| {}).h(80.),
        theme.tilt_card(theme.button("Three")).h(80.),
        theme.raised_button("Four"),
        div().relative().h(200.).child(theme.loading_screen("Files", 0.4, |_| {})),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those that move for a reason, in the same way.
fn unheard_show(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let page = div().flex_col().gap(4.).items_start().children([
        theme.before_after(div().h(60.), div().h(60.), 0.4, |_, _| {}).w(200.),
        theme.hold_button("Delete", |_, _| {}),
        theme.island(text("One"), theme.button("Pause").on_click(|_, _| {}), false, |_, _| {}),
        theme.launch_bar(NAMES.map(|name| (name, div())), |_, _| {}),
        theme.wheel_picker(&NAMES, 2, |_, _| {}),
        theme.work_button(["Save", "Saving", "Saved", "Try again"], Work::Done, |_, _| {}),
        theme.endless_row(NAMES.map(|name| theme.button(name).w(90.)), 30.).w(200.),
        theme.busy_card(text("Three"), true).w(200.),
        theme.voice_bead(["Rest", "Hear", "Think", "Speak"], Voice::Speaking, 0.5).size(60.),
        theme.opening_card("Four", || text("Five"), story, false, |_, _| {}).w(90.).h(60.),
    ]);
    div().bg(theme.background).child(theme.confetti(page, 0))
}

/// Nodes with links and a plan by days, in the same way.
fn unheard_planning(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let named = || NAMES.into_iter().zip(0..);
    let nodes = named().map(|(name, id)| GraphNode::new(id, name, text(name)).removable());
    let places = named().map(|(_, id)| (id, point(id as f32 * 90., (id % 2) as f32 * 80.)));
    let layout = GraphLayout::new(places).links([GraphLink::new(0, 1), GraphLink::new(1, 2)]);
    let tasks =
        named().map(|(name, id)| if id == 0 { PlanTask::new(id, name) } else { PlanTask::new(id, name).after(id - 1) });
    let day = Date::new(2026, 12, 29).unwrap();
    let spans: Vec<_> = (0..3).map(|id| PlanSpan::new(id, day.plus_days(id as i64 * 2), 2)).collect();
    let rows = [
        theme.node_graph(nodes, layout, &GraphOptions::default(), |_, _| {}).h(400.),
        theme.day_plan(day, 20, tasks, spans, &CalendarOptions::default(), |_, _| {}).h(300.),
    ];
    div().bg(theme.background).flex_col().gap(4.).children(rows)
}

/// Those for days, files, cards and pictures, in the same way.
fn unheard_everyday(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let cards = || NAMES.map(|name| BoardCard::new(name, text(name)));
    let options = CalendarOptions::default();
    let image = an_image();
    let page = div().flex_col().gap(4.).items_start().children([
        theme.range_calendar(None, &options, |_, _| {}),
        theme.date_range_picker(None, &options, |_, _| {}),
        theme.range_slider((0.2, 0.8), &RangeOptions::default(), |at| at.to_string(), |_, _| {}).w(300.),
        theme.activity_grid(Date::MIN, 0..90, &ActivityOptions::default(), |_, n| n.to_string()),
        theme.board(NAMES, cards(), vec![vec![0, 1], vec![2]], &BoardOptions::default(), |_, _| {}).w(400.).h(220.),
        theme.sortable(cards(), vec![4, 3, 2, 1, 0], &BoardOptions::default(), |_, _| {}).w(200.),
        theme.dark_switch("Dark", false, |_, _| {}),
        theme.picture_grid(NAMES.map(|name| Picture::new(image, name)), &PictureOptions::default()).w(400.),
    ]);
    div().bg(theme.background).child(page)
}

/// Those that take the most room, in the same way.
fn unheard_larger(dark: &bool, _: &View<bool>) -> El {
    let theme = if *dark { Theme::dark() } else { Theme::light() };
    let events = vec![event("One", 0, 9), event("Two", 0, 10), event("Three", 2, 14)];
    let links = [FlowLink::new("Six", |_| {}).words("Seven"), FlowLink::new("Eight", |_| {})];
    let menu = [FlowItem::links("One", links), FlowItem::new("Two", || text("Two")), FlowItem::link("Three", |_| {})];
    let part = Rect::new(0.2, 0.2, 0.5, 0.5);
    let page = div().flex_col().gap(4.).children([
        theme.flow_menu(menu, None),
        theme.tiles(NAMES.map(|name| Tile::new(name, text(name))), vec![], &TileOptions::default(), |_, _| {}),
        theme.week_schedule(monday(), events, &ScheduleOptions::default(), |_, _| {}).h(260.),
        theme.picture_crop(an_image(), part, &CropOptions::default(), |_, _| {}).h(160.),
    ]);
    div().bg(theme.background).child(page)
}

fn story() -> El {
    div().flex_col().child(div().h(300.)).child(Theme::light().button("Six"))
}

#[test]
fn a_page_of_everyday_widgets_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_everyday);
}

#[test]
fn a_page_of_the_largest_widgets_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_larger);
}

#[test]
fn a_page_of_what_moves_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_show);
}

#[test]
fn a_page_to_plan_on_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_planning);
}

#[test]
fn a_page_in_depth_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_depth);
}

#[test]
fn a_page_drawn_again_with_no_other_state_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard);
}

#[test]
fn a_page_of_bars_and_ways_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_ways);
}

#[test]
fn a_page_of_large_widgets_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_large);
}

#[test]
fn a_page_of_cards_drawn_again_keeps_what_the_user_did() {
    keeps_what_the_user_did(unheard_glance);
}

fn keeps_what_the_user_did(unheard: fn(&bool, &View<bool>) -> El) {
    for seed in 1..=seeds() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(seed));
        let view = View::new(false, unheard);
        let mut ui = window(&view);
        for step in 0..12 {
            (0..4).for_each(|_| act(&mut ui, &mut rng));
            ui.prepare();
            let before = told(&ui);
            view.update(&mut ui, |_| {});
            ui.prepare();
            same(&told(&ui), &before, &format!("seed {seed}, step {step}, no change"));
            for _ in 0..2 {
                view.update(&mut ui, |dark| *dark = !*dark);
                ui.prepare();
            }
            same(&told(&ui), &before, &format!("seed {seed}, step {step}, dark and light again"));
        }
        // What shows for the focus, such as the values of a chart, goes in the frame after it.
        ui.blur();
        ui.prepare();
        let before = stops(&mut ui);
        view.update(&mut ui, |dark| *dark = !*dark);
        ui.prepare();
        assert_eq!(stops(&mut ui), before, "seed {seed}");
    }
}

#[test]
fn an_open_tooltip_says_the_new_words_and_closes_with_its_widget() {
    let draw = |words: &Option<&'static str>, _: &View<Option<&'static str>>| {
        let el = div().w(100.).h(30.);
        words.map_or_else(|| div().w(100.).h(30.), |words| Theme::light().tooltip(el, words))
    };
    let view = View::new(Some("Play"), draw);
    let mut ui = window(&view);
    rest_at(&mut ui, point(50., 15.));
    let tip = ui.overlays()[0];
    view.update(&mut ui, |words| *words = Some("Pause"));
    ui.prepare();
    assert_eq!((ui.overlays(), ui.text(child(&ui, tip, 0))), (vec![tip], Some("Pause")));
    view.update(&mut ui, |words| *words = None);
    ui.prepare();
    assert!(ui.overlays().is_empty(), "the element has no tooltip any more");
}

#[test]
fn a_drag_of_a_slider_goes_on_while_the_page_is_drawn_again() {
    let draw = |share: &f32, view: &View<f32>| {
        let slider = Theme::light().slider(*share, view.on_value(|share: &mut f32, v| *share = v)).w(200.);
        div().w(200.).child(slider).child(text(format!("{share:.2}")))
    };
    let view = View::new(0., draw);
    let mut ui = window(&view);
    let node = child(&ui, widget(&ui), 0);
    let line = centre(&ui, node).y;
    press(&mut ui, point(20., line));
    for x in [60., 100., 140.] {
        move_to(&mut ui, point(x, line));
        let share = view.read(|share| *share);
        assert_eq!(ui.text(child(&ui, widget(&ui), 1)), Some(&*format!("{share:.2}")));
    }
    assert!(view.read(|share| *share) > 0.6);
    release(&mut ui, point(140., line));
    assert_eq!(child(&ui, widget(&ui), 0), node, "it is one node all the time");
}

#[test]
fn the_state_answers_what_the_user_did() {
    // At most one of the boxes may be on, and the text has no small letters and five of them at most.
    type State = (Vec<bool>, String);
    let draw = |(on, words): &State, view: &View<State>| {
        let theme = Theme::light();
        let boxes = on.iter().enumerate().map(|(i, &on)| {
            let set = view.on_value(move |s: &mut State, on: bool| {
                if !on || !s.0.contains(&true) {
                    s.0[i] = on;
                }
            });
            theme.checkbox("Box", on, set)
        });
        let set = |s: &mut State, words: &str| {
            if words.len() <= 5 {
                s.1 = words.to_uppercase();
            }
        };
        div().flex_col().children(boxes).child(text_input(words.as_str()).w(200.).h(20.).on_change(view.on_text(set)))
    };
    let view = View::new((vec![false; 3], String::new()), draw);
    let mut ui = window(&view);
    for (i, on) in [(0, [true, false, false]), (1, [true, false, false]), (0, [false; 3]), (2, [false, false, true])] {
        let node = child(&ui, widget(&ui), i);
        let at = point(5., centre(&ui, node).y);
        click(&mut ui, at);
        assert_eq!(view.read(|s| s.0.clone()), on);
        let shown = [0, 1, 2].map(|i| ui.access(child(&ui, widget(&ui), i)).map(|a| a.value.clone()));
        assert_eq!(shown, on.map(|on| Some(organza::AccessValue::Toggled(on))));
    }
    let field = child(&ui, widget(&ui), 3);
    ui.focus(field);
    let insert = |ui: &mut Ui, words: &str| {
        ui.edit(organza::EditCommand::Insert(words.into()));
        ui.prepare();
        (ui.input_text(field).unwrap_or_default().to_string(), ui.input_selection(field).expect("an input").end)
    };
    assert_eq!(insert(&mut ui, "ad"), ("AD".into(), 2));
    ui.set_input_selection(field, 1..1);
    assert_eq!(insert(&mut ui, "b"), ("ABD".into(), 2), "the caret stays where it was");
    assert_eq!(insert(&mut ui, "cc"), ("ABCCD".into(), 4));
    assert_eq!(insert(&mut ui, "x"), ("ABCCD".into(), 4), "there is no room for more");
}

#[test]
fn a_change_of_the_state_moves_a_widget_as_a_press_does() {
    let draw = |on: &bool, _: &View<bool>| {
        let theme = Theme::light();
        let (switch, tabs) = (theme.switch(*on, |_, _| {}), theme.segmented(&["A", "B"], usize::from(*on), |_, _| {}));
        div().w(200.).child(switch).child(tabs)
    };
    let view = View::new(false, draw);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(420., 200.), 1., div().size_full().child(view.el()));
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    let at = |ui: &Ui| {
        let (switch, tabs) = (child(ui, widget(ui), 0), child(ui, widget(ui), 1));
        let pill = child(ui, child(ui, tabs, 0), 0);
        (ui.paint(switch).expect("a node").bg, ui.paint(pill).expect("a node").transform.translate.x)
    };
    let theme = Theme::light();
    view.update(&mut ui, |on| *on = true);
    ui.start_frame(start + Duration::from_millis(16));
    ui.prepare();
    let (color, x) = at(&ui);
    assert_eq!(color, theme.border, "it starts where it was");
    assert!(x < -90., "the pill is still at the first one: {x}");
    ui.start_frame(start + Duration::from_millis(76));
    ui.prepare();
    let (color, x) = at(&ui);
    assert!(color != theme.border && color != theme.accent, "it is on its way: {color:?}");
    assert!((-60. ..0.).contains(&x), "it is on its way: {x}");
    ui.start_frame(start + Duration::from_secs(1));
    ui.prepare();
    assert_eq!(at(&ui), (theme.accent, 0.));
}

#[test]
fn a_value_of_the_app_belongs_to_one_widget() {
    let values = [Value::new(0.2f32), Value::new(0.9)];
    let shown = values.clone();
    let view = View::new(0, move |&which: &usize, _| div().child(Theme::light().progress(&shown[which])));
    let mut ui = window(&view);
    let bar = |ui: &Ui| child(ui, widget(ui), 0);
    let first = bar(&ui);
    values[0].set(&mut ui, 0.5);
    view.update(&mut ui, |_| {});
    ui.prepare();
    assert_eq!(bar(&ui), first);
    view.update(&mut ui, |which| *which = 1);
    ui.prepare();
    values[0].set(&mut ui, 0.1);
    let value = |ui: &Ui| ui.access(bar(ui)).expect("a node").value.clone();
    assert_eq!(value(&ui), organza::AccessValue::Number { now: 0.9, min: 0., max: 1. });
    values[1].set(&mut ui, 0.8);
    assert_eq!(value(&ui), organza::AccessValue::Number { now: 0.8, min: 0., max: 1. });
}

#[test]
fn a_table_made_in_a_view_keeps_its_place_and_shows_the_new_rows() {
    let head = Slot::default();
    let draw = move |rows: &Vec<String>, view: &View<Vec<String>>| {
        let (all, picked) = (rows.clone(), view.clone());
        let table = Theme::light().table([Column::new("Name", 90.)], rows.len(), move |row, _| all[row].clone());
        let table = table.on_open(move |ui, row| picked.update(ui, |rows| rows[row].push('!')));
        div().child(text(rows.len().to_string()).slot(&head)).child(table.el().w(200.).h(200.))
    };
    let view = View::new((0..100).map(|i| format!("Row {i}")).collect(), draw);
    let mut ui = window(&view);
    let words = |ui: &Ui| {
        let mut rows: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == organza::Role::ListItem).collect();
        rows.sort_by_key(|n| n.index);
        rows.into_iter().map(|n| (n.label, n.selected)).collect::<Vec<_>>()
    };
    tab(&mut ui);
    (0..3).for_each(|_| _ = key(&mut ui, "down"));
    key(&mut ui, "enter");
    assert_eq!(words(&ui)[1..4], [("Row 1", false), ("Row 2!", true), ("Row 3", false)].map(|(s, on)| (s.into(), on)));
    let count = ui.node_count();
    view.update(&mut ui, |rows| rows.truncate(2));
    ui.prepare();
    assert_eq!(words(&ui), [("Row 0", false), ("Row 1", false)].map(|(s, on)| (s.into(), on)));
    view.update(&mut ui, |rows| rows.extend((2..100).map(|i| format!("New {i}"))));
    ui.prepare();
    assert_eq!(words(&ui)[2].0, "New 2");
    assert_eq!(ui.node_count(), count, "no row is there twice");
}

#[test]
fn rows_moved_in_a_view_stay_selected_in_their_new_place() {
    let draw = |rows: &Vec<&'static str>, view: &View<Vec<&'static str>>| {
        let (all, moved) = (rows.clone(), view.clone());
        let table = Theme::light()
            .table([Column::new("Name", 90.)], rows.len(), move |row, _| all[row].to_string())
            .on_select_rows(|_, _| {})
            .on_move(move |ui, rows, before| {
                moved.update(ui, |names| {
                    let at = before - rows.iter().filter(|&&row| row < before).count();
                    let taken: Vec<_> = rows.iter().rev().map(|&row| names.remove(row)).collect();
                    names.splice(at..at, taken.into_iter().rev());
                });
            });
        div().child(table.el().w(200.).h(200.))
    };
    let view = View::new(vec!["a", "b", "c", "d"], draw);
    let mut ui = window(&view);
    tab(&mut ui);
    key(&mut ui, "down");
    ui.key(&Key { name: "down".into(), shift: true, ..Default::default() });
    ui.key(&Key { name: "down".into(), option: true, ..Default::default() });
    ui.prepare();
    let mut rows: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == organza::Role::ListItem).collect();
    rows.sort_by_key(|n| n.index);
    let rows: Vec<_> = rows.iter().map(|n| (n.label.as_str(), n.selected)).collect();
    assert_eq!(rows, [("c", false), ("a", true), ("b", true), ("d", false)]);
}

#[test]
fn a_rolling_number_rolls_to_what_the_state_says() {
    let view =
        View::new(9., |&n: &f64, _: &View<f64>| div().child(Theme::light().rolling_number(n, |n| format!("{n}"))));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(420., 200.), 1., div().size_full().child(view.el()));
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    let number = child(&ui, widget(&ui), 0);
    let nodes = ui.node_count();
    view.update(&mut ui, |n| *n = 10.);
    ui.start_frame(start + Duration::from_millis(16));
    ui.prepare();
    assert_eq!(ui.children(number).len(), 2, "a digit came");
    assert!(ui.wants_frame(), "it rolls");
    assert_eq!(ui.access(number).expect("a node").label.as_deref(), Some("10"));
    view.update(&mut ui, |n| *n = 9.);
    ui.start_frame(start + Duration::from_secs(2));
    ui.prepare();
    ui.start_frame(start + Duration::from_secs(4));
    ui.prepare();
    assert_eq!((ui.children(number).len(), ui.node_count()), (1, nodes));
}
