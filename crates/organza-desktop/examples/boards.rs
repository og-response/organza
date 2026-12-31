//! Three boards to work on: cards in columns, nodes with links, and a plan by days. Everything on them can be carried.
//! Run with `cargo run --release -p organza-desktop --example boards`.
//! With `-- OUT.rgb` it shows no window: it moves a pointer over the page by itself and writes the frames, 60 a second, as
//! raw RGB pictures of 1920 by 1080, which `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb boards.mp4`
//! makes a film of. `-- OUT.rgb dark` has the dark theme, as has the window with `dark` alone. With `--driven` it answers each
//! line that comes to its standard input with what the page shows, for `.github/live`.

use organza::{El, FONT_SEMIBOLD, Ui, View, WindowOptions, div, point, rgb, text};
use organza_widgets::{
    BoardCard, BoardColumn, BoardOptions, CalendarOptions, Date, GraphLayout, GraphLink, GraphNode, PlanSpan, PlanTask,
    Theme,
};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1280., 720.);

const ORANGE: u32 = 0xf6511d;
const PEACH: u32 = 0xffab85;
const GREEN: u32 = 0x7dbd9c;
const PLUM: u32 = 0xb5179e;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let theme = if words.iter().any(|word| word == "dark") { dark() } else { light() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if words.iter().any(|word| word == "--driven") {
        std::thread::spawn(|| {
            std::io::stdin().lines().map_while(Result::ok).for_each(|_| organza_desktop::on_main(tell))
        });
    }
    let options = WindowOptions { title: "Boards".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = words.iter().find(|word| *word != "dark" && *word != "--driven") {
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
        border: rgb(0xdedbd1),
        text: rgb(0x1b1a16),
        muted: rgb(0x7b776c),
        accent: rgb(0x1b1a16),
        hover: rgb(0xf4f2ec),
        pressed: rgb(0xe9e6de),
        focus: rgb(ORANGE),
        radius: 10.,
        text_size: 14.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x12110f),
        surface: rgb(0x23211d),
        border: rgb(0x3b382f),
        text: rgb(0xf5f2ea),
        muted: rgb(0xa19c8e),
        accent: rgb(0xf5f2ea),
        on_accent: rgb(0x1b1a16),
        hover: rgb(0x2d2a25),
        pressed: rgb(0x3a362f),
        focus: rgb(0xff6a38),
        radius: 10.,
        text_size: 14.,
        ..Theme::dark()
    }
}

/// The cards: a name, a kind with its colour, and who does it.
const CARDS: [(&str, &str, u32, &str); 8] = [
    ("Sketch the first page", "Design", GREEN, "Ada"),
    ("Ask ten people what they miss", "Research", PEACH, "Grace"),
    ("Film of the boards", "Video", ORANGE, "Alan"),
    ("Write the text for the launch", "Words", PLUM, "Ada"),
    ("Pick the typeface", "Design", GREEN, "Alan"),
    ("Buy the domain", "Setup", ORANGE, "Grace"),
    ("Name the colours", "Design", PEACH, "Ada"),
    ("Choose a date", "Setup", GREEN, "Alan"),
];

/// The nodes: a name, what it does now, its colour, its inputs and its outputs, and whether something flows out of it.
const NODES: [(&str, &str, u32, usize, usize, bool); 5] = [
    ("Orders", "412 today", GREEN, 0, 1, true),
    ("Reviews", "87 today", PEACH, 0, 1, true),
    ("Sort them", "Model", ORANGE, 2, 2, false),
    ("Report", "Each morning", PLUM, 1, 0, false),
    ("Tell the team", "When it is bad", GREEN, 1, 0, false),
];

/// The tasks: a name, its colour, how much is done, and which one it comes after.
const TASKS: [(&str, u32, f32, Option<u64>); 4] = [
    ("Draw the pages", GREEN, 0.75, None),
    ("Build them", ORANGE, 0.3, Some(0)),
    ("Shoot the film", PEACH, 0., Some(0)),
    ("Launch", PLUM, 0., Some(1)),
];

struct State {
    theme: Theme,
    cards: Vec<Vec<usize>>,
    graph: GraphLayout,
    spans: Vec<PlanSpan>,
}

/// What stands on a card.
fn card(theme: &Theme, (name, kind, color, who): (&str, &str, u32, &str)) -> El {
    let kind = div()
        .flex_row()
        .items_center()
        .gap(6.)
        .child(div().w(22.).h(6.).rounded_full().bg(rgb(color)))
        .child(text(kind).text_size(12.).text_color(theme.muted))
        .child(div().flex_1())
        .child(theme.avatar(who, None).size(20.).text_size(9.));
    div().flex_col().gap(8.).child(kind).child(text(name).line_height(19.))
}

/// A node with a mark in its colour.
fn node(
    theme: &Theme,
    id: u64,
    (name, words, color, inputs, outputs, flows): (&str, &str, u32, usize, usize, bool),
) -> GraphNode {
    let mark = div().size(30.).rounded(9.).bg(rgb(color).opacity(0.18)).items_center().justify_center();
    let mark = mark.child(div().size(10.).rounded_full().bg(rgb(color)));
    let words = text(words).text_size(12.).text_color(theme.muted);
    let words = div().flex_col().child(text(name).font_weight(FONT_SEMIBOLD)).child(words);
    let content = div().flex_row().items_center().gap(10.).child(mark).child(words);
    GraphNode::new(id, name, content).inputs(inputs).outputs(outputs).flows(flows).removable()
}

fn draw(state: &State, view: &View<State>) -> El {
    let theme = &state.theme;
    let columns = [BoardColumn::new("Ideas"), BoardColumn::new("In work").most(3), BoardColumn::new("Done")];
    let cards = CARDS.iter().map(|&it| BoardCard::new(it.0, card(theme, it)));
    let moves = view.on_value(|state: &mut State, cards: Vec<Vec<usize>>| state.cards = cards);
    let options = BoardOptions { width: 150., ..Default::default() };
    let board = theme.board(columns, cards, state.cards.clone(), &options, moves).flex_1();
    let tasks = TASKS.iter().enumerate().map(|(id, &(name, color, done, after))| {
        let task = PlanTask::new(id as u64, name).color(rgb(color)).done(done);
        after.into_iter().fold(task, PlanTask::after)
    });
    let options = CalendarOptions { today: Some(day(3)), ..Default::default() };
    let changes = view.on_value(|state: &mut State, spans: Vec<PlanSpan>| state.spans = spans);
    let plan = theme.day_plan(day(0), 14, tasks, state.spans.clone(), &options, changes).flex_1();
    let panel = |el: El| div().flex_col().min_w_0().min_h_0().p(14.).rounded(26.).bg(theme.surface).child(el);
    let nodes = NODES.iter().enumerate().map(|(id, &it)| node(theme, id as u64, it));
    let links = view.on_value(|state: &mut State, graph: GraphLayout| state.graph = graph);
    let graph = theme.node_graph(nodes, state.graph.clone(), &Default::default(), links).flex_1().rounded(18.);
    div()
        .size_full()
        .bg(theme.background)
        .flex_row()
        .gap(20.)
        .p(24.)
        .text_size(theme.text_size)
        .text_color(theme.text)
        .child(panel(board).flex_1().style(|s| s.flex_grow = 1.12))
        .child(div().flex_1().min_w_0().flex_col().gap(20.).child(panel(graph).h(340.)).child(panel(plan).flex_1()))
}

/// The days of the plan, from a Monday on.
fn day(after: i64) -> Date {
    Date::new(2027, 1, 4).expect("a Monday").plus_days(after)
}

fn page(ui: &mut Ui, theme: &Theme) {
    let places = [point(0., 0.), point(0., 130.), point(200., 60.), point(420., 0.), point(420., 130.)];
    let links = [GraphLink::new(0, 2), GraphLink::new(1, 2).input(1), GraphLink::new(2, 3)];
    let state = State {
        theme: theme.clone(),
        cards: vec![vec![0, 1, 2], vec![3, 4], vec![5, 6, 7]],
        graph: GraphLayout::new((0..).zip(places)).links(links),
        spans: [(0, 0, 4), (1, 4, 5), (2, 5, 3), (3, 9, 2)]
            .map(|(id, first, days)| PlanSpan::new(id, day(first), days))
            .into(),
    };
    let view = View::new(state, draw);
    ui.append(ui.root(), view.el());
}

/// Writes down what a screen reader finds on the page.
#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
fn tell(ui: &mut Ui) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    for node in ui.access_tree() {
        let organza::Rect { x, y, w, h } = node.bounds;
        let selected = if node.selected { "yes" } else { "no" };
        _ = writeln!(out, "{:?}\t{}\t{selected}\t\t{:?}\t{x}\t{y}\t{w}\t{h}", node.role, node.label, node.value);
    }
    _ = writeln!(out, "end");
    _ = out.flush();
}

/// A film of the page, for those who only want to see it.
#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Canvas, Color, Event, Point, Slot, WindowOptions, canvas, point};
    use organza_desktop::Headless;
    use organza_widgets::Theme;

    /// What the pointer does at a stop.
    #[derive(Clone, Copy, PartialEq)]
    enum Hand {
        Goes,
        Takes,
        Lets,
    }
    use Hand::{Goes, Lets, Takes};

    /// Where the pointer goes: the second it gets there, the place, and what it does there.
    const STOPS: [(f32, f32, f32, Hand); 18] = [
        (0., 640., 640., Goes),
        (1.1, 140., 330., Takes),
        (2.3, 340., 120., Goes),
        (3.0, 345., 118., Lets),
        (4.1, 945., 190., Takes),
        (5.0, 960., 262., Lets),
        (5.7, 1025., 254., Takes),
        (6.4, 1060., 250., Goes),
        (6.9, 1096., 240., Lets),
        (7.7, 857., 488., Takes),
        (8.9, 935., 490., Goes),
        (9.3, 935., 490., Lets),
        (10.1, 990., 580., Takes),
        (11.1, 1096., 582., Goes),
        (11.4, 1096., 582., Lets),
        (12.2, 560., 275., Takes),
        (13.4, 140., 260., Lets),
        (15., 660., 700., Goes),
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
        let long = STOPS[STOPS.len() - 1].0;
        for frame in 0..(long * 60.) as u32 {
            let now = frame as f32 / 60.;
            let next = STOPS.iter().position(|stop| stop.0 > now).unwrap_or(STOPS.len() - 1).max(1);
            let (from, to) = (STOPS[next - 1], STOPS[next]);
            // It stays where it is, and goes just in time.
            let t = (1. - (to.0 - now) / (to.0 - from.0).min(1.1)).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let pos: Point = point(from.1 + (to.1 - from.1) * t, from.2 + (to.2 - from.2) * t);
            app.ui().dispatch(Event::MouseMove { pos });
            if let Some(hand) = hand.get() {
                app.ui().set_paint(hand, |p| p.transform.translate = pos);
            }
            // It takes and lets go in the last frame before it goes on.
            if frame + 1 == (to.0 * 60.).round() as u32 {
                match to.3 {
                    Goes => {}
                    Takes => _ = app.ui().dispatch(Event::MouseDown { pos }),
                    Lets => _ = app.ui().dispatch(Event::MouseUp { pos }),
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
