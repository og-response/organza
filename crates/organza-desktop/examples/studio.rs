//! The desk of a small film crew, on tiles that the user arranges: `cargo run -p organza-desktop --example studio`.
//! Turn the globe, pull an event over the week, press Render, and go along the names at the top.

use std::time::Duration;

use organza::{El, FONT_SEMIBOLD, Image, ImageId, NodeId, Rect, Slot, Ui, View, WeakView, div, point, rgb, text};
use organza_desktop::{WindowOptions, run};
use organza_widgets::{
    CalendarOptions, CropOptions, Date, FlowItem, FlowLink, Globe, GlobePlace, GraphLayout, GraphLink, GraphNode,
    GraphOptions, ScheduleAct, ScheduleEvent, ScheduleOptions, Theme, Tile, TileOptions, TilePlace, Time, Toast,
    Toasts, Tone, Work,
};

/// Where the crew films: the name, how far north and east, and what for.
const PLACES: [(&str, f64, f64, &str); 6] = [
    ("Lisbon", 38.7, -9.1, "Where the film begins"),
    ("Dakar", 14.7, -17.4, "Boats at five in the morning"),
    ("Tbilisi", 41.7, 44.8, "Two days in the baths"),
    ("Mumbai", 19.1, 72.9, "The night train"),
    ("Osaka", 34.7, 135.5, "A kitchen behind the station"),
    ("Hobart", -42.9, 147.3, "The last light"),
];

const ROUTES: [(usize, usize); 6] = [(0, 1), (0, 2), (2, 3), (3, 4), (4, 5), (3, 5)];

/// The parts of the week, and their colours.
const KINDS: [u32; 4] = [0x3f7fd8, 0xd08a1e, 0x2f9a72, 0x9a62d2];

/// How the picture for the poster can be cut.
const FORMS: [&str; 3] = ["Wide", "Square", "Round"];

/// The work of the nodes, step by step: footage and voice are there, colour and mix take a while, and then the film.
const STEPS: [[Work; 5]; 4] = [
    [Work::Done, Work::Done, Work::Busy, Work::Busy, Work::Idle],
    [Work::Done, Work::Done, Work::Done, Work::Busy, Work::Idle],
    [Work::Done, Work::Done, Work::Done, Work::Done, Work::Busy],
    [Work::Done; 5],
];

/// The theme of the page: near white with a little rose by day, near black by night, and raspberry in both.
pub fn colours(is_dark: bool) -> Theme {
    if is_dark {
        return Theme {
            background: rgb(0x121013),
            surface: rgb(0x1c191d),
            border: rgb(0x332d34),
            hover: rgb(0x282329),
            pressed: rgb(0x332d34),
            text: rgb(0xf5f0f4),
            muted: rgb(0xa1949e),
            accent: rgb(0xff6f9f),
            on_accent: rgb(0x34000f),
            focus: rgb(0xff85ae),
            text_size: 14.,
            ..Theme::dark()
        };
    }
    Theme {
        background: rgb(0xf4f1f3),
        surface: rgb(0xffffff),
        border: rgb(0xe4dde2),
        hover: rgb(0xf0ebee),
        pressed: rgb(0xe4dde2),
        text: rgb(0x231b20),
        muted: rgb(0x71646c),
        accent: rgb(0xc2185b),
        on_accent: rgb(0xffffff),
        focus: rgb(0xc2185b),
        text_size: 14.,
        ..Theme::light()
    }
}

/// Paints a road through dunes at night, pixel by pixel, so that the example needs no files.
fn paint(w: u32, h: u32) -> Image {
    let (high, low) = (rgb(0x15132e), rgb(0xf0866a));
    let (far, near) = (rgb(0x8b4660), rgb(0x1a1020));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut color = high.lerp(low, (v / 0.62).clamp(0., 1.).powf(1.7));
            let moon = ((u - 0.66) * w as f32 / h as f32).hypot(v - 0.27);
            color = color.lerp(rgb(0xffe9d2), 0.35 * (-moon * 7.).exp());
            color = color.lerp(rgb(0xfff4e6), ((0.075 - moon) * h as f32).clamp(0., 1.));
            for dune in 0..4 {
                let k = dune as f32;
                let edge = 0.56 + 0.1 * k + 0.05 * (u * (3.2 + k) + k * 1.9).sin() + 0.02 * (u * 9. - k * 2.7).sin();
                let shade = far.lerp(near, k / 3.);
                color = color.lerp(shade, ((v - edge) * h as f32).clamp(0., 1.));
            }
            // The road narrows toward the horizon.
            let deep = ((v - 0.66) / 0.34).max(0.);
            let middle = 0.42 + 0.1 * (deep * 3.1).sin() * (1. - deep);
            let aside = (u - middle).abs() * w as f32 / h as f32;
            let road = ((0.012 + 0.2 * deep * deep - aside) * h as f32).clamp(0., 1.) * f32::from(v > 0.66);
            color = color.lerp(rgb(0x3a2a3c), road);
            let line =
                ((0.002 + 0.008 * deep - aside) * h as f32).clamp(0., 1.) * f32::from((deep * 14.).fract() < 0.55);
            color = color.lerp(rgb(0xf2c9a8), line * road);
            // A grain finer than the steps of the colours, or the sky would show bands.
            let grain = ((x * 7919 + y * 104_729) % 97) as f32 / 97. - 0.5;
            pixels.extend([color.r, color.g, color.b].map(|c| (c * 255. + grain).round().clamp(0., 255.) as u8));
            pixels.push(255);
        }
    }
    Image::new(w, h, pixels).expect("as many pixels as the size says")
}

/// What the page is drawn from.
struct State {
    is_dark: bool,
    tiles: Vec<TilePlace>,
    /// The place that was chosen on the globe or in the menu.
    at: Option<usize>,
    /// How many weeks after the first one it is, and whether one day alone shows.
    week: i64,
    events: Vec<ScheduleEvent>,
    graph: GraphLayout,
    works: [Work; 5],
    is_rendering: bool,
    picture: ImageId,
    form: usize,
    part: Rect,
    toasts: Toasts,
    /// The node that keeps the time of the work.
    clock: Slot,
}

fn monday() -> Date {
    Date::new(2027, 3, 1).expect("a day of the calendar")
}

fn event(name: &str, words: &str, day: i64, from: (u8, u8), to: (u8, u8), kind: usize) -> ScheduleEvent {
    let time = |(hour, minute)| Time::new(hour, minute, 0).expect("a time of the day");
    ScheduleEvent::new(name, monday().plus_days(day), time(from), time(to)).words(words).tint(rgb(KINDS[kind]))
}

fn toast(ui: &mut Ui, view: &View<State>, toast: Toast) {
    let toasts = view.read(|state| state.toasts.clone());
    toasts.add(ui, toast);
}

/// Lets the nodes work, step by step.
fn render(ui: &mut Ui, view: &View<State>) {
    let clock = view.update(ui, |state| {
        state.is_rendering = true;
        state.works = STEPS[0];
        state.clock.get()
    });
    clock.into_iter().for_each(|clock| go_on(ui, view.downgrade(), clock, 1));
}

fn go_on(ui: &mut Ui, view: WeakView<State>, clock: NodeId, step: usize) {
    ui.after(clock, Duration::from_millis(1900), move |ui, clock| {
        let Some(page) = view.upgrade() else { return };
        let is_last = step + 1 == STEPS.len();
        page.update(ui, |state| {
            state.works = STEPS[step];
            state.is_rendering = !is_last;
        });
        if is_last {
            toast(ui, &page, Toast::new("The film is ready").words("Night road, 11 minutes").tone(Tone::Success));
        } else {
            go_on(ui, view, clock, step + 1);
        }
    });
}

fn menu(theme: &Theme, view: &View<State>, globe: &Globe) -> El {
    let says = |name: &'static str, words: &'static str| {
        let view = view.downgrade();
        FlowLink::new(name, move |ui| {
            view.upgrade().into_iter().for_each(|view| toast(ui, &view, Toast::new(name).words(words)));
        })
        .words(words)
    };
    let films = [
        says("Night road", "In the edit, 11 minutes"),
        says("Salt and tin", "At four festivals"),
        says("The ferryman", "Finished last spring"),
    ];
    let places = PLACES.iter().enumerate().map(|(i, (name, _, _, words))| {
        let (view, globe) = (view.downgrade(), globe.clone());
        FlowLink::new(*name, move |ui| {
            globe.turn_to(ui, i);
            view.upgrade().into_iter().for_each(|view| view.update(ui, |state| state.at = Some(i)));
        })
        .words(*words)
    });
    let colours = theme.clone();
    let crew = move || {
        let people = [("Ines Prado", "Camera"), ("Tomas Lind", "Sound"), ("Ada Okoro", "Colour and edit")];
        div().p(14.).flex_col().gap(12.).children(people.map(|(name, work)| {
            let words = div()
                .flex_col()
                .child(text(name).font_weight(FONT_SEMIBOLD))
                .child(text(work).text_size(12.5).text_color(colours.muted));
            div().flex_row().items_center().gap(12.).w(210.).child(colours.avatar(name, None)).child(words)
        }))
    };
    let writes = view.downgrade();
    let write = FlowItem::link("Write to us", move |ui| {
        let Some(view) = writes.upgrade() else { return };
        toast(ui, &view, Toast::new("hello@example.com").words("We answer from wherever we are").tone(Tone::Note));
    });
    let items =
        [FlowItem::links("Films", films), FlowItem::links("Places", places), FlowItem::new("Crew", crew), write];
    theme.flow_menu(items, None).access_label("Main")
}

fn globe(state: &State, theme: &Theme, globe: &Globe) -> Tile {
    let words = state.at.map_or("Six places", |at| PLACES[at].3);
    let words = text(words).text_size(12.5).text_color(theme.muted);
    let globe = globe.el().w_full().flex_1().min_h_0().access_label("Where we film");
    Tile::new("Where we film", globe).beside(words).least(3, 4)
}

fn week(state: &State, theme: &Theme, view: &View<State>) -> Tile {
    let first = monday().plus_days(7 * state.week);
    let calendar = CalendarOptions { today: Some(monday().plus_days(2)), ..Default::default() };
    let options = ScheduleOptions { calendar, now: Time::new(11, 20, 0), hour: 44., ..Default::default() };
    let opens = view.downgrade();
    let week = theme.week_schedule(first, state.events.clone(), &options, move |ui, act| {
        let Some(view) = opens.upgrade() else { return };
        match act {
            ScheduleAct::Open(at) => {
                let (name, words) = view.read(|s| (s.events[at].name.clone(), s.events[at].words.clone()));
                toast(ui, &view, Toast::new(name).words(words).tone(Tone::Note));
            }
            ScheduleAct::Change(at, event) => view.update(ui, |state| state.events[at] = event),
            ScheduleAct::Add(event) => view.update(ui, |state| {
                state.events.push(ScheduleEvent { name: "New".into(), tint: Some(rgb(KINDS[3])), ..event });
            }),
            ScheduleAct::Remove(at) => view.update(ui, |state| _ = state.events.remove(at)),
        }
    });
    let turn = |name: &str, by: i64| theme.button(name).on_click(view.on(move |state: &mut State| state.week += by));
    let beside = div().flex_row().gap(6.).child(turn("Back", -1)).child(turn("Next", 1));
    let name = format!("{} March and the days after it", first.day());
    Tile::new("The plan", week.access_label(name).flex_1().min_h_0()).beside(beside).least(5, 4)
}

/// The steps from footage to film: a name, some words, and how many links come in and go out.
const NODES: [(&str, &str, usize, usize); 5] = [
    ("Footage", "214 clips", 0, 1),
    ("Voice", "Ines, 6 takes", 0, 1),
    ("Colour", "Warm night", 1, 1),
    ("Mix", "Stereo", 1, 1),
    ("Film", "11 minutes", 2, 0),
];

fn steps(state: &State, theme: &Theme, view: &View<State>) -> Tile {
    let is_busy = |id: u64| state.works[id as usize] == Work::Busy;
    let nodes = NODES.iter().enumerate().map(|(i, &(name, words, inputs, outputs))| {
        let sign = match state.works[i] {
            Work::Busy => theme.spinner().size(14.).access_label("At work"),
            Work::Done => div().size(8.).rounded_full().bg(theme.accent),
            _ => div().size(8.).rounded_full().bg(theme.border),
        };
        let words = text(words).text_size(12.).text_color(theme.muted);
        let words = div().flex_1().flex_col().child(text(name).font_weight(FONT_SEMIBOLD)).child(words);
        let sign = div().size(14.).flex_row().items_center().justify_center().child(sign);
        let content = div().w(124.).flex_row().items_center().gap(10.).child(words).child(sign);
        // Light runs from it to a step that is at work.
        let flows = state.graph.links.iter().any(|link| link.from == i as u64 && is_busy(link.to));
        GraphNode::new(i as u64, name, content).inputs(inputs).outputs(outputs).flows(flows)
    });
    let changed = view.on_value(|state: &mut State, graph| state.graph = graph);
    let graph = theme.node_graph(nodes, state.graph.clone(), &GraphOptions::default(), changed);
    let starts = view.downgrade();
    let button = theme.primary_button(if state.is_rendering { "Rendering" } else { "Render" });
    let button = button.disabled(state.is_rendering).on_click(move |ui, _| {
        starts.upgrade().into_iter().for_each(|view| render(ui, &view));
    });
    let graph = graph.access_label("Steps of the film").flex_1().min_h_0();
    Tile::new("From footage to film", graph).beside(button).least(4, 3)
}

fn poster(state: &State, theme: &Theme, view: &View<State>) -> Tile {
    let options = CropOptions {
        aspect: [16. / 9., 1., 1.].get(state.form).copied(),
        round: state.form == 2,
        ..Default::default()
    };
    let crop = theme.picture_crop(
        state.picture,
        state.part,
        &options,
        view.on_value(|state: &mut State, part| state.part = part),
    );
    let forms = theme.segmented(&FORMS, state.form, view.on_value(|state: &mut State, form| state.form = form));
    let crop = div().flex_1().min_h_0().p(12.).pt(0.).flex_col().child(crop.access_label("Poster").flex_1().min_h_0());
    Tile::new("Poster", crop).beside(forms.access_label("Form")).least(3, 3)
}

fn draw(state: &State, view: &View<State>) -> El {
    let theme = &colours(state.is_dark);
    let turned = view.on_value(|state: &mut State, is_dark| {
        state.is_dark = is_dark;
        state.toasts.set_theme(&colours(is_dark));
    });
    let places = PLACES.map(|(name, lat, lon, _)| GlobePlace::new(name, lat, lon));
    let around = theme.globe(places).ways(ROUTES).color(theme.accent).facing(24., 20.);
    let around = around.on_pick(view.on_value(|state: &mut State, at| state.at = Some(at)));
    let title = text("Meridian").text_size(21.).font_weight(700);
    let head = div()
        .flex_row()
        .items_center()
        .gap(22.)
        .child(title)
        .child(menu(theme, view, &around))
        .child(div().flex_1())
        .child(theme.dark_switch("Dark colours", state.is_dark, turned));
    let tiles =
        [globe(state, theme, &around), week(state, theme, view), steps(state, theme, view), poster(state, theme, view)];
    let moved = view.on_value(|state: &mut State, tiles| state.tiles = tiles);
    let tiles = theme.tiles(tiles, state.tiles.clone(), &TileOptions::default(), moved).access_label("Desk");
    div()
        .size_full()
        .bg(theme.background)
        .text_color(theme.text)
        .flex_col()
        .child(head.px(24.).py(16.))
        .child(div().slot(&state.clock).flex_1().min_h_0().overflow_y_scroll().px(24.).pb(24.).child(tiles))
}

/// Puts the desk on the page.
pub fn page(ui: &mut Ui) {
    let links = vec![GraphLink::new(0, 2), GraphLink::new(1, 3), GraphLink::new(2, 4), GraphLink::new(3, 4).input(1)];
    let places = [(0., 0.), (0., 104.), (244., 0.), (244., 104.), (488., 40.)].map(|(x, y)| point(x, y));
    let events = vec![
        event("Boats", "Dakar, the old pier", 0, (8, 30), (11, 0), 0),
        event("Call with the lab", "Colour of reel 4", 0, (13, 0), (14, 0), 1),
        event("Flight", "Dakar to Tbilisi", 1, (9, 15), (13, 30), 1),
        event("Spa", "Bring the small light", 2, (8, 45), (12, 0), 0),
        event("Nino", "Interview, 40 minutes", 2, (10, 0), (11, 0), 2),
        event("Spa again", "In the evening light", 3, (12, 30), (14, 45), 0),
        event("Edit", "The first ten minutes", 3, (9, 0), (11, 30), 3),
        event("Voice", "Six takes", 4, (10, 0), (12, 15), 2),
        event("Everybody", "What next", 4, (13, 0), (14, 0), 1),
        event("Day off", "", 5, (9, 0), (14, 30), 3),
        event("Train", "To the coast", 7, (9, 0), (12, 0), 1),
    ];
    let state = State {
        is_dark: true,
        tiles: vec![
            TilePlace::new(0, 0, 4, 6),
            TilePlace::new(4, 0, 8, 6),
            TilePlace::new(0, 6, 8, 4),
            TilePlace::new(8, 6, 4, 4),
        ],
        at: None,
        week: 0,
        events,
        graph: GraphLayout::new((0..).zip(places)).links(links),
        works: [Work::Done, Work::Done, Work::Idle, Work::Idle, Work::Idle],
        is_rendering: false,
        picture: ui.add_image(paint(1200, 800)),
        form: 0,
        part: Rect::new(0.14, 0.12, 0.72, 0.6),
        toasts: colours(true).toasts(),
        clock: Slot::default(),
    };
    let view = View::new(state, draw);
    ui.append(ui.root(), view.el());
}

fn main() {
    let options = WindowOptions { title: "Studio".into(), width: 1000., height: 780., ..Default::default() };
    run(options, |ui| {
        page(ui);
        Box::new(())
    })
}
