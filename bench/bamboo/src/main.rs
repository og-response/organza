//! The two benchmark pages of BamboUI, `examples/random_bench` and `examples/deep_tree_bench`, written for Organza: the
//! same seed, texts, sizes, colours and window, and the same change 60 times a second.
//!
//! ```sh
//! cargo run --release -p bench-bamboo -- cards    # 25 cards, 32 bars and two counters
//! cargo run --release -p bench-bamboo -- tree     # 383 elements, 12 levels deep
//! ```
//!
//! It reads the variables that BamboUI's programs read: `BENCH_ANIM=0` holds the page still, and `BENCH_FPS=1` prints how
//! many changes a second it made. On a Mac `--shoot PATH` draws the page into a picture instead of a window.
//!
//! Derived from BamboUI (Apache-2.0) and changed. See NOTICE.

use std::time::{Duration, Instant};

use organza::style::Dimension;
use organza::{
    App, Color, El, FONT_BOLD, FONT_MEDIUM, FONT_SEMIBOLD, FrameInfo, Slot, Ui, WindowOptions, div, rgb, text,
};

const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);
const PALETTE: [u32; 8] = [0x60A5FA, 0xF472B6, 0x34D399, 0xFBBF24, 0xA78BFA, 0xFB7185, 0x22D3EE, 0xFB923C];
const BACKGROUND: u32 = 0x0B1018;
const SURFACE: u32 = 0x111A24;
const SURFACE_ALT: u32 = 0x1C2836;
const BORDER: u32 = 0x1E2C3B;
const FOREGROUND: u32 = 0xE8F1FA;
const MUTED: u32 = 0x8FA3B8;

const CARDS: usize = 25;
const BARS: usize = 32;

const DEPTH: usize = 12;
const SPLIT_LEVELS: usize = 5;
const LEAVES: usize = 1 << SPLIT_LEVELS;

struct Random(u32);

impl Random {
    fn next(&mut self, below: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % below
    }
}

fn accent(n: u32) -> Color {
    rgb(PALETTE[n as usize % PALETTE.len()])
}

fn label(value: impl Into<String>, size: f32, color: u32, weight: u16) -> El {
    text(value.into()).text_size(size).text_color(rgb(color)).font_weight(weight)
}

fn frame_text(frame: u64) -> String {
    format!("FRAME {frame:04}")
}

/// The header of both pages: a title over a line of facts, and the number of the frame.
fn header(title: El, facts: El, gap: f32, height: f32, pill: El) -> El {
    let titles = div().flex_col().gap(gap).child(title).child(facts);
    div().flex_row().items_center().justify_between().h(height).w_full().child(titles).child(pill)
}

fn pill(label: El, height: f32, padding: f32, radius: f32) -> El {
    div()
        .flex_row()
        .items_center()
        .h(height)
        .px(padding)
        .rounded(radius)
        .bg(rgb(0x121B26))
        .border(1.)
        .border_color(rgb(0x243446))
        .child(label)
}

/// `random_bench`: 25 cards that stay, and a footer whose 32 bars change with every frame.
struct Cards {
    pill: Slot,
    live: Slot,
    bars: Vec<Slot>,
}

fn bar_height(bar: usize, frame: u64) -> f32 {
    8. + ((bar as u64 * 17 + frame * 7) % 37) as f32
}

fn live_text(frame: u64) -> String {
    format!("frame {frame:04}")
}

impl Cards {
    fn new(ui: &mut Ui) -> Cards {
        let page = Cards { pill: Slot::default(), live: Slot::default(), bars: vec![Slot::default(); BARS] };
        let mut random = Random(0x5EED_1234);
        let mut cards: Vec<El> = (0..CARDS).map(|n| card(n, &mut random)).collect();
        let rows = (0..5).map(|_| div().flex_row().gap(12.).w_full().children(cards.drain(..5)));
        let grid = div().flex_col().gap(12.).w_full().children(rows.collect::<Vec<_>>());
        let bars = page
            .bars
            .iter()
            .enumerate()
            .map(|(n, slot)| div().flex_1().h(bar_height(n, 0)).rounded(3.).bg(accent(n as u32)).slot(slot));
        let live = div()
            .flex_col()
            .gap(2.)
            .w(118.)
            .child(label("LIVE SIGNAL", 9.5, MUTED, FONT_SEMIBOLD))
            .child(label(live_text(0), 11., 0xD7E3EF, 400).slot(&page.live));
        let footer = div()
            .flex_row()
            .items_center()
            .gap(14.)
            .h(78.)
            .p(14.)
            .rounded(14.)
            .bg(rgb(SURFACE))
            .border(1.)
            .border_color(rgb(BORDER))
            .child(live)
            .child(
                div()
                    .flex_row()
                    .items_end()
                    .gap(3.)
                    .flex_1()
                    .h(46.)
                    .overflow_hidden()
                    .children(bars.collect::<Vec<_>>()),
            );
        let title = label("Random UI Benchmark", 24., 0xF1F5F9, FONT_BOLD);
        let facts = label("seed 0x5EED1234 · 25 cards · 32 bars", 11., 0x7C8CA0, 400);
        let frame = label(frame_text(0), 12., 0x9FB3C8, FONT_SEMIBOLD).slot(&page.pill);
        let root = div()
            .flex_col()
            .size_full()
            .p(24.)
            .gap(14.)
            .bg(rgb(BACKGROUND))
            .child(header(title, facts, 2., 46., pill(frame, 30., 12., 9.)))
            .child(grid)
            .child(footer);
        ui.append(ui.root(), root);
        page
    }

    fn show(&self, ui: &mut Ui, frame: u64) {
        set_text(ui, &self.pill, &frame_text(frame));
        set_text(ui, &self.live, &live_text(frame));
        for (n, slot) in self.bars.iter().enumerate() {
            if let Some(bar) = slot.get() {
                ui.set_style(bar, |s| s.size.height = Dimension::Length(bar_height(n, frame)));
            }
        }
    }
}

fn card(n: usize, random: &mut Random) -> El {
    let (value, progress, color) = (random.next(1000), random.next(101), accent(random.next(8)));
    // The number that BamboUI's page makes for each card and does not show.
    random.next(9000);
    let top = div()
        .flex_row()
        .items_center()
        .justify_between()
        .child(label(format!("Item {:02}", n + 1), 11., MUTED, FONT_MEDIUM))
        .child(div().w(8.).h(8.).rounded_full().bg(color));
    let track = div()
        .flex_row()
        .items_center()
        .flex_1()
        .h(5.)
        .rounded_full()
        .bg(rgb(SURFACE_ALT))
        .overflow_hidden()
        .child(div().h(5.).w_frac(progress as f32 / 100.).rounded_full().bg(color));
    let bottom = div().flex_row().items_center().gap(8.).w_full().child(track).child(label(
        format!("{progress:03}%"),
        10.,
        MUTED,
        400,
    ));
    div()
        .flex_col()
        .justify_between()
        .flex_1()
        .h(100.)
        .p(12.)
        .rounded(12.)
        .bg(rgb(SURFACE))
        .border(1.)
        .border_color(rgb(BORDER))
        .child(top)
        .child(label(format!("{value:03}"), 24., FOREGROUND, FONT_BOLD))
        .child(bottom)
}

/// `deep_tree_bench`: 32 leaves at the ends of a tree of 12 levels. Every frame moves each leaf's bar and counts up the
/// numbers of four.
struct Tree {
    pill: Slot,
    leaves: Vec<Leaf>,
}

struct Leaf {
    value: u32,
    progress: u32,
    accent: u32,
    text: Slot,
    fill: Slot,
}

impl Leaf {
    fn text(&self, n: usize) -> String {
        format!("L{n:03} {:03}", self.value)
    }

    fn part(&self, n: usize, frame: u64) -> f32 {
        ((u64::from(self.progress) + frame * (1 + n as u64 % 5)) % 101) as f32 / 100.
    }
}

impl Tree {
    fn new(ui: &mut Ui) -> Tree {
        let mut random = Random(0x5EED_1234);
        let leaves = (0..LEAVES).map(|_| {
            let (value, progress, accent) = (random.next(1000), random.next(101), random.next(8));
            Leaf { value, progress, accent, text: Slot::default(), fill: Slot::default() }
        });
        let page = Tree { pill: Slot::default(), leaves: leaves.collect() };
        let title = label("Deep Tree Benchmark", 20., 0xF1F5F9, FONT_BOLD);
        let facts = label("seed 0x5EED1234 · depth 12 · 383 nodes · 32 leaves", 10., 0x7C8CA0, 400);
        let frame = label(frame_text(0), 11., 0x9FB3C8, FONT_SEMIBOLD).slot(&page.pill);
        let root = div()
            .flex_col()
            .size_full()
            .p(16.)
            .gap(10.)
            .bg(rgb(BACKGROUND))
            .child(header(title, facts, 1., 38., pill(frame, 26., 10., 8.)))
            .child(page.node(0, &mut 0, 1.));
        ui.append(ui.root(), root);
        page
    }

    fn node(&self, depth: usize, next: &mut usize, grow: f32) -> El {
        let node = if depth == DEPTH {
            *next += 1;
            self.leaf(*next - 1)
        } else {
            let node = div().p(1.).gap(2. + (depth % 3) as f32);
            let node =
                if depth.is_multiple_of(6) { node.rounded(4.).border(1.).border_color(rgb(BORDER)) } else { node };
            let node = if depth.is_multiple_of(2) { node.flex_row() } else { node.flex_col() };
            if depth < SPLIT_LEVELS {
                let weight = |n: usize| (5 + (depth + n) % 2) as f32;
                node.child(self.node(depth + 1, next, weight(0))).child(self.node(depth + 1, next, weight(1)))
            } else {
                node.child(self.node(depth + 1, next, 1.))
            }
        };
        node.flex_1().style(|s| s.flex_grow = grow)
    }

    fn leaf(&self, n: usize) -> El {
        let leaf = &self.leaves[n];
        let color = accent(leaf.accent);
        let fill = div().h_full().w_frac(leaf.part(n, 0)).bg(color).slot(&leaf.fill);
        div()
            .flex_col()
            .gap(1.)
            .p(1.)
            .rounded(4.)
            .bg(rgb(SURFACE))
            .border(1.)
            .border_color(color)
            .child(label(leaf.text(n), 8.5, FOREGROUND, FONT_BOLD).slot(&leaf.text))
            .child(div().w_full().h(3.).bg(rgb(SURFACE_ALT)).child(fill))
    }

    fn show(&mut self, ui: &mut Ui, frame: u64) {
        set_text(ui, &self.pill, &frame_text(frame));
        for (n, leaf) in self.leaves.iter_mut().enumerate() {
            if n as u64 % 8 == frame % 8 {
                leaf.value = (leaf.value + 1 + n as u32 % 7) % 1000;
                set_text(ui, &leaf.text, &leaf.text(n));
            }
            if let Some(fill) = leaf.fill.get() {
                let part = leaf.part(n, frame);
                ui.set_style(fill, |s| s.size.width = Dimension::Percent(part));
            }
        }
    }
}

fn set_text(ui: &mut Ui, slot: &Slot, value: &str) {
    if let Some(id) = slot.get() {
        ui.set_text(id, value);
    }
}

enum Page {
    Cards(Cards),
    Tree(Tree),
}

struct Bench {
    page: Page,
    frame: u64,
    /// When the next change is due, unless the page holds still.
    next: Option<Instant>,
    /// Since when the changes are counted, and how many there were.
    counted: Option<(Instant, u32)>,
}

impl App for Bench {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        let Some(next) = self.next else { return };
        if info.time >= next {
            self.frame += 1;
            match &mut self.page {
                Page::Cards(page) => page.show(ui, self.frame),
                Page::Tree(page) => page.show(ui, self.frame),
            }
            self.count(info.time);
            // As in BamboUI's programs: the wait starts anew with each change.
            self.next = Some(info.time + TICK);
        }
        ui.wake_at(self.next.unwrap_or(next));
    }
}

impl Bench {
    fn count(&mut self, now: Instant) {
        let Some((since, changes)) = &mut self.counted else { return };
        *changes += 1;
        let seconds = now.duration_since(*since).as_secs_f64();
        if seconds >= 1. {
            println!("BENCH_FPS {:.1}", f64::from(*changes) / seconds);
            (*since, *changes) = (now, 0);
        }
    }
}

fn is_on(variable: &str) -> Option<bool> {
    std::env::var(variable).ok().map(|value| value != "0")
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let page = arguments.next().unwrap_or_default();
    if page != "cards" && page != "tree" {
        eprintln!("bench-bamboo: say `cards` or `tree`");
        std::process::exit(2);
    }
    let picture = arguments.next().filter(|flag| flag == "--shoot").and_then(|_| arguments.next());
    let still = is_on("BENCH_ANIM") == Some(false);
    let counts = is_on("BENCH_FPS") == Some(true);
    let options = WindowOptions {
        title: format!("Organza {page} benchmark"),
        width: 1080.,
        height: 760.,
        clear: rgb(BACKGROUND),
        ..Default::default()
    };
    let build = move |ui: &mut Ui| -> Box<dyn App> {
        let page = if page == "cards" { Page::Cards(Cards::new(ui)) } else { Page::Tree(Tree::new(ui)) };
        let now = Instant::now();
        Box::new(Bench { page, frame: 0, next: (!still).then(|| now + TICK), counted: counts.then_some((now, 0)) })
    };
    match picture {
        Some(path) => shoot(options, &path, build),
        None => organza_desktop::run(options, build),
    }
}

/// Draws the page after ten changes into a picture at `path`, without a window.
#[cfg(target_os = "macos")]
fn shoot(options: WindowOptions, path: &str, build: impl FnOnce(&mut Ui) -> Box<dyn App>) {
    let drawn = organza_desktop::Headless::new(&options, 1., build).and_then(|mut page| {
        for _ in 0..10 {
            page.frame();
        }
        page.save(std::path::Path::new(path))
    });
    if let Err(err) = drawn {
        eprintln!("bench-bamboo: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn shoot(_: WindowOptions, _: &str, _: impl FnOnce(&mut Ui) -> Box<dyn App>) {
    eprintln!("bench-bamboo: --shoot works on a Mac only");
    std::process::exit(2);
}
