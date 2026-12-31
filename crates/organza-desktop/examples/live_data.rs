//! Data that lives: a globe on which light flies to whoever comes, the days of a year, and where the money goes. All of it is
//! made up here: a clock lets people come, and tasks get done.
//! Run with `cargo run --release -p organza-desktop --example live_data`. Turn and throw the globe, point at a day or a
//! ribbon, and choose another month.
//! With `-- OUT.rgb` it shows no window: it moves a pointer over the page by itself and writes the frames, 60 a second, as
//! raw RGB pictures of 1920 by 1080, which `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb live_data.mp4`
//! makes a film of. `-- OUT.rgb dark` has the dark theme, as has the window with `dark` alone.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{El, FONT_BOLD, FONT_SEMIBOLD, NodeId, Slot, Ui, WindowOptions, div, rgb, text};
use organza_widgets::{CalendarOptions, Date, DayHeatmap, FlowRibbons, Globe, GlobePlace, Theme, Value};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1280., 720.);
/// How often somebody comes.
const BEAT: Duration = Duration::from_millis(700);
const INK: u32 = 0xf6511d;

/// The places: their names, where they are, and how many are there.
const PLACES: [(&str, f64, f64, u32); 12] = [
    ("Baku", 40.4, 49.9, 412),
    ("London", 51.5, -0.1, 188),
    ("Singapore", 1.35, 103.8, 97),
    ("Johannesburg", -26.2, 28., 64),
    ("Tokyo", 35.7, 139.7, 141),
    ("New York", 40.7, -74., 203),
    ("São Paulo", -23.5, -46.6, 88),
    ("Sydney", -33.9, 151.2, 52),
    ("Berlin", 52.5, 13.4, 120),
    ("Delhi", 28.6, 77.2, 133),
    ("Nairobi", -1.3, 36.8, 41),
    ("San Francisco", 37.8, -122.4, 96),
];
const WAYS: [(usize, usize); 5] = [(0, 1), (2, 0), (0, 3), (4, 0), (5, 1)];

/// What came in and went out in two months.
const MONTHS: [[(&str, &str, f64); 9]; 2] = [
    [
        ("Salary", "Budget", 4200.),
        ("Orders", "Budget", 1300.),
        ("Rent", "Budget", 700.),
        ("Budget", "Home", 1900.),
        ("Budget", "Food", 1150.),
        ("Budget", "Travel", 620.),
        ("Budget", "Savings", 1880.),
        ("Budget", "Fun", 400.),
        ("Budget", "Taxes", 250.),
    ],
    [
        ("Salary", "Budget", 4200.),
        ("Orders", "Budget", 2600.),
        ("Rent", "Budget", 700.),
        ("Budget", "Home", 1950.),
        ("Budget", "Food", 1420.),
        ("Budget", "Travel", 2100.),
        ("Budget", "Savings", 900.),
        ("Budget", "Fun", 830.),
        ("Budget", "Taxes", 300.),
    ],
];

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let theme = if words.iter().any(|word| word == "dark") { dark() } else { light() };
    let options = WindowOptions { title: "Live data".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = words.iter().find(|word| *word != "dark") {
        return film::write(path, &options, &theme).expect("a film");
    }
    organza_desktop::run(options, move |ui| {
        page(ui, &theme);
        Box::new(())
    })
}

fn light() -> Theme {
    Theme {
        background: rgb(0xedece6),
        border: rgb(0xdcd8cc),
        text: rgb(0x1b1a16),
        muted: rgb(0x7b776c),
        accent: rgb(0x1b1a16),
        hover: rgb(0xf4f2ec),
        pressed: rgb(0xe9e6de),
        focus: rgb(INK),
        radius: 12.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x100f0d),
        surface: rgb(0x1c1a17),
        border: rgb(0x3a362f),
        text: rgb(0xf7f3ea),
        muted: rgb(0xa39c8d),
        accent: rgb(0xf7f3ea),
        on_accent: rgb(0x1c1a17),
        hover: rgb(0x28251f),
        pressed: rgb(0x35312a),
        focus: rgb(INK),
        radius: 12.,
        ..Theme::dark()
    }
}

/// How many tasks were done on a day of the year: more in some weeks, and few at a weekend.
fn tasks(day: usize) -> f64 {
    let (week, of_week) = ((day / 7) as f32, day % 7);
    let mood = 0.5 + 0.32 * (week * 0.55 + 1.).sin() + 0.24 * (week * 0.17).sin();
    // The year began with a Thursday.
    let rest = if matches!(of_week, 2 | 3) { 0.45 } else { 0. };
    let luck = ((day * 7919 + 13) % 101) as f32 / 101.;
    f64::from(((mood + 0.7 * (luck - 0.5) - rest) * 12.).max(0.).floor())
}

/// What happens on the page.
struct Data {
    globe: Globe,
    year: DayHeatmap,
    first: Date,
    online: Value<f64>,
    done: Cell<f64>,
    beat: Cell<usize>,
    clock: Slot,
}

/// The days until the last one of the year, on which `done` tasks are done by now.
fn days(done: f64) -> impl Iterator<Item = f64> {
    (0..364).map(tasks).chain([done])
}

impl Data {
    /// Lets somebody come, again and again.
    fn go_on(self: Rc<Self>, ui: &mut Ui) {
        let beat = self.beat.replace(self.beat.get() + 1);
        let (from, to) = ((beat * 5 + 6) % PLACES.len(), if beat % 3 == 0 { 8 } else { 0 });
        self.globe.send(ui, from, to);
        self.online.set(ui, self.online.get() + [2., 1., 4., 3.][beat % 4]);
        if beat % 4 == 3 {
            self.done.set(self.done.get() + 1.);
            self.year.set(ui, self.first, days(self.done.get()));
        }
        let Some(clock) = self.clock.get() else { return };
        ui.after(clock, BEAT, move |ui, _| self.go_on(ui));
    }
}

fn money(amount: f64) -> String {
    let whole = amount.round() as i64;
    if whole >= 1000 { format!("${},{:03}", whole / 1000, whole % 1000) } else { format!("${whole}") }
}

/// Puts the cards on the page.
fn page(ui: &mut Ui, theme: &Theme) {
    let ink = rgb(INK);
    let title = |words: &str| text(words).text_size(18.).font_weight(FONT_SEMIBOLD).text_color(theme.text);
    let card = |el: El| theme.soft_card().rounded(28.).p(24.).gap(0.).child(el);

    let places = PLACES.iter().map(|&(name, latitude, longitude, here)| {
        let place = GlobePlace::new(name, latitude, longitude).note(format!("{here} online"));
        if name == "Baku" { place.size(1.6) } else { place }
    });
    let globe = theme.globe(places).ways(WAYS).color(ink).facing(20., 28.);
    let online = Value::new(1240.);
    let number = theme.rolling_number(&online, |n| format!("{}", n as u64)).text_size(38.).font_weight(FONT_BOLD);
    let head = div()
        .absolute()
        .left(0.)
        .top(0.)
        .flex_col()
        .gap(2.)
        .child(text("Online now").text_size(16.).text_color(theme.muted))
        .child(number.text_color(theme.text));
    let world = div()
        .relative()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_end()
        .child(globe.el().size(512.).access_label("Who is online, on a globe"))
        .child(head);

    let first = Date::new(2026, 1, 1).expect("a day");
    let options = CalendarOptions { today: Date::new(2026, 12, 31), ..Default::default() };
    let year = theme.day_heatmap(first, days(3.)).options(&options).most(12.).color(ink).format(move |day, tasks| {
        let months = CalendarOptions::default().months;
        format!("{} {} · {tasks} tasks", day.day(), months[usize::from(day.month()) - 1])
    });
    let calendar = div().flex_col().gap(12.).child(title("A year of tasks"));
    let calendar = calendar.child(year.el().access_label("Tasks done on each day of 2026"));

    let flows: FlowRibbons = theme
        .flow_ribbons(MONTHS[0])
        .color("Budget", ink)
        .color("Salary", rgb(0x4f9d7e))
        .color("Orders", rgb(0x8fc3a8))
        .color("Rent", rgb(0xc2b280))
        .color("Home", rgb(0xf2b134))
        .color("Food", rgb(0xff8a5c))
        .color("Travel", rgb(0xb5179e))
        .color("Savings", rgb(0x4f9d7e))
        .color("Fun", rgb(0x7f88d6))
        .color("Taxes", theme.muted)
        .format(money);
    let shown = flows.clone();
    let month = theme.segmented(&["November", "December"], 0, move |ui, month| shown.set(ui, MONTHS[month]));
    let head = div().flex_row().items_center().child(title("Where the money goes")).child(div().flex_1()).child(month);
    let flow = div().flex_1().min_h_0().flex_col().gap(14.).child(head);
    let flow = flow.child(flows.el().h(0.).flex_1().access_label("Where the money goes"));

    let data =
        Rc::new(Data { globe, year, first, online, done: Cell::new(3.), beat: Cell::new(0), clock: Slot::default() });
    let clock = div().slot(&data.clock).absolute().size(0.);
    let right = div().flex_1().min_w_0().flex_col().gap(20.).child(card(calendar)).child(card(flow).flex_1().min_h_0());
    let page = div()
        .size_full()
        .bg(theme.background)
        .text_size(theme.text_size)
        .flex_row()
        .gap(20.)
        .p(28.)
        .child(card(world).w(560.).flex_shrink_0())
        .child(right)
        .child(clock);
    ui.append(ui.root(), page);
    if let Some(clock) = data.clock.get() {
        ui.after(clock, BEAT * 2, move |ui, _: NodeId| data.go_on(ui));
    }
}

/// A film of the page, for those who only want to see it.
#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Canvas, Color, Event, Point, Slot, WindowOptions, canvas, point};
    use organza_desktop::Headless;
    use organza_widgets::Theme;

    /// The seconds of the film.
    const LONG: f32 = 22.;

    /// What the pointer does when it gets somewhere.
    #[derive(Clone, Copy, PartialEq)]
    enum Hand {
        Rests,
        Clicks,
        /// Goes down, to be let go at the next stop.
        Pulls,
        LetsGo,
    }
    use Hand::{Clicks, LetsGo, Pulls, Rests};

    /// Where the pointer goes: the second it gets there, the place, how long the way takes, and what it does there.
    const STOPS: [(f32, f32, f32, f32, Hand); 17] = [
        (0., 620., 700., 1., Rests),
        (3., 329., 338., 1., Rests),
        (4.6, 200., 440., 0.8, Pulls),
        (5.1, 330., 450., 0.5, LetsGo),
        (6.6, 440., 400., 0.9, Pulls),
        (7.4, 250., 470., 0.6, LetsGo),
        (8.8, 700., 170., 1., Rests),
        (10.4, 1010., 190., 1.6, Rests),
        (11.6, 1175., 160., 1., Rests),
        (13., 960., 440., 1., Rests),
        (14.2, 1080., 470., 0.8, Rests),
        (15.4, 1187., 303., 0.9, Clicks),
        (17., 1060., 560., 0.9, Rests),
        (18.2, 878., 540., 0.8, Rests),
        (19.4, 800., 660., 0.9, Rests),
        (20.4, 620., 700., 0.9, Rests),
        (22., 620., 700., 1., Rests),
    ];

    /// Writes the frames to the file at `path`, with one and a half device pixels to a logical one.
    pub fn write(out: &str, options: &WindowOptions, theme: &Theme) -> io::Result<()> {
        let hand = Slot::default();
        let mut app = Headless::new(options, 1.5, |ui| {
            super::page(ui, theme);
            let arrow = [point(0., 0.), point(0., 17.), point(4.2, 13.2), point(12., 12.)];
            let arrow = move |c: &mut Canvas| {
                for (grown, ink) in [(1.5, Color::WHITE), (0., Color::BLACK)] {
                    let [tip, foot, notch, wing] = arrow;
                    c.quad([tip, foot, notch, wing], ink);
                    c.polyline(&[tip, foot, notch, wing, tip], 1. + 2. * grown, ink);
                }
            };
            let arrow = canvas(arrow).slot(&hand).absolute().left(0.).top(0.).size(20.).ignore_pointer();
            ui.append(ui.root(), arrow);
            Box::new(())
        })?;
        let mut out = BufWriter::new(File::create(out)?);
        for frame in 0..(LONG * 60.) as u32 {
            let now = frame as f32 / 60.;
            let next = STOPS.iter().position(|stop| stop.0 > now).unwrap_or(STOPS.len() - 1).max(1);
            let (from, to) = (STOPS[next - 1], STOPS[next]);
            // It stays where it is, and goes just in time.
            let t = (1. - (to.0 - now) / to.3.min(to.0 - from.0)).clamp(0., 1.);
            let t = if to.4 == LetsGo { t * t } else { t * t * (3. - 2. * t) };
            let pos: Point = point(from.1 + (to.1 - from.1) * t, from.2 + (to.2 - from.2) * t);
            app.ui().dispatch(Event::MouseMove { pos });
            if let Some(hand) = hand.get() {
                app.ui().set_paint(hand, |p| p.transform.translate = pos);
            }
            // It acts in the last frame before it goes on.
            if frame + 1 == (to.0 * 60.).round() as u32 {
                if matches!(to.4, Clicks | Pulls) {
                    app.ui().dispatch(Event::MouseDown { pos });
                }
                if matches!(to.4, Clicks | LetsGo) {
                    app.ui().dispatch(Event::MouseUp { pos });
                }
            }
            app.frame();
            for pixel in app.pixels()?.as_chunks::<4>().0 {
                out.write_all(&[pixel[2], pixel[1], pixel[0]])?;
            }
        }
        out.flush()
    }
}
