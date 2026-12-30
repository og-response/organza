//! Loom, an editor for weaving drafts. The threading stands above the cloth,
//! the treadling beside it and the tie-up in the corner, as in a printed
//! draft, and the cloth is worked out from the three of them. Press or drag
//! over their cells to change them.
//!
//! `cargo run -p organza-macos --example loom` opens the window.
//! `cargo run --release -p organza-macos --example loom -- DIR` writes the
//! pictures of the website into DIR and opens no window. A second folder gets
//! the window with each draft of the list open, where the list is pressed, and
//! which parts of the window a draft changes.
//! `cargo test -p organza-macos --example loom` checks the weaving.

// The window is macOS only; elsewhere only the tests use the model.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::rc::Rc;

use organza::style::LengthPercentageAuto;
use organza::{
    App, Canvas, Color, Cursor, DragEvent, DragPhase, El, FONT_MEDIUM, FONT_SEMIBOLD, FileDialog, FrameInfo, Icon,
    IconId, Point, Rect, Role, Size, Slot, Ui, canvas, div, icon, point, rgb, text,
};
use organza_widgets::{Theme, Value};

/// The loom: four shafts that hold the warp, and six treadles that lift them.
const SHAFTS: usize = 4;
const TREADLES: usize = 6;

/// The usual tie-up of such a loom: four treadles for twills, two for plain weave.
/// Bit `s` of a treadle is set where it lifts shaft `s`.
const TIE_UP: [u8; TREADLES] = [0b0011, 0b0110, 0b1100, 0b1001, 0b0101, 0b1010];

/// Which of the two yarns each thread is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// The warp is one yarn and the weft the other.
    Shot,
    /// Both take turns, so many threads of each.
    Stripes(usize),
    /// The weft takes turns: a pick of the pattern, then one of the ground.
    Ground,
}

impl Order {
    const ALL: [Order; 6] =
        [Order::Shot, Order::Stripes(1), Order::Stripes(2), Order::Stripes(4), Order::Stripes(8), Order::Ground];
    const NAMES: [&str; 6] = ["Shot", "One and one", "Two and two", "Four and four", "Eight and eight", "On a ground"];

    /// Its place in the menu.
    fn index(self) -> usize {
        Order::ALL.iter().position(|&order| order == self).unwrap_or(0)
    }

    /// Whether the warp thread `end` is of the weft yarn.
    fn end_is_weft(self, end: usize) -> bool {
        matches!(self, Order::Stripes(n) if (end / n) % 2 == 1)
    }

    /// Whether the weft thread `pick` is of the weft yarn.
    fn pick_is_weft(self, pick: usize) -> bool {
        match self {
            Order::Shot => true,
            Order::Stripes(n) => (pick / n) % 2 == 1,
            Order::Ground => pick.is_multiple_of(2),
        }
    }
}

/// How a cloth is woven: one repeat of the threads, and what lifts them.
#[derive(Clone, Debug, PartialEq)]
struct Draft {
    name: &'static str,
    about: &'static str,
    /// The shaft that holds each warp thread, from 0.
    threading: Vec<usize>,
    /// The treadle that is pressed for each weft thread, from 0.
    treadling: Vec<usize>,
    tie_up: [u8; TREADLES],
    order: Order,
}

impl Draft {
    /// A draft from its shafts and treadles, written from 1 as weavers do.
    fn new(name: &'static str, about: &'static str, threading: &str, treadling: &str, order: Order) -> Draft {
        let numbers = |s: &str| s.bytes().filter(u8::is_ascii_digit).map(|b| usize::from(b - b'1')).collect();
        Draft { name, about, threading: numbers(threading), treadling: numbers(treadling), tie_up: TIE_UP, order }
    }

    fn library() -> Vec<Draft> {
        // On a ground, treadles 5 and 6 take turns under the pattern and weave it plain.
        let monks_belt = ("121212 34 12 34 121212 343434", "353635 16 35 16 353635 161516");
        let wheels =
            ("3434 3232 12 14 34 32 121212 32 34 14 12 3232 34", "1516 4546 35 26 15 46 353635 46 15 26 35 4645 16");
        vec![
            Draft::new("Plain weave", "Over one, under one", "1234", "56", Order::Shot),
            Draft::new("Basket weave", "Plain, two by two", "1324", "5566", Order::Shot),
            Draft::new("Twill", "Over two, under two", "1234", "1234", Order::Shot),
            Draft::new("Herringbone", "Twill that turns back", "12341234 21432143", "1234", Order::Shot),
            Draft::new("Goose eye", "Twill in diamonds", "123412341 4321432", "123412341 4321432", Order::Shot),
            Draft::new("Houndstooth", "Twill in two colours", "1234", "1234", Order::Stripes(4)),
            Draft::new("Rosepath", "Small roses in rows", "12341432", "12341432", Order::Shot),
            Draft::new("Monk’s belt", "Blocks on a ground", monks_belt.0, monks_belt.1, Order::Ground),
            Draft::new("Wheels", "Overshot in rings", wheels.0, wheels.1, Order::Ground),
        ]
    }

    /// The drawdown: whether warp thread `end` is on top of weft thread `pick`.
    /// It is where the treadle of the pick lifts the shaft of the thread.
    fn warp_on_top(&self, end: usize, pick: usize) -> bool {
        let shaft = self.threading[end % self.threading.len()];
        let treadle = self.treadling[pick % self.treadling.len()];
        self.tie_up[treadle] >> shaft & 1 == 1
    }

    /// How many ends and picks there are before the weave and its colours start over.
    fn repeat(&self) -> (usize, usize) {
        let (ends, picks) = match self.order {
            Order::Shot => (1, 1),
            Order::Stripes(n) => (2 * n, 2 * n),
            Order::Ground => (1, 2),
        };
        let both = |n: usize, m: usize| (n..).step_by(n).find(|k| k % m == 0).unwrap_or(n);
        (both(self.threading.len(), ends), both(self.treadling.len(), picks))
    }

    /// The most threads that one thread passes over or under at once, or None
    /// when some thread is never bound and would fall out of the cloth.
    fn longest_float(&self) -> Option<usize> {
        let (ends, picks) = (self.threading.len(), self.treadling.len());
        let warps = (0..ends).map(|e| longest_run((0..picks).map(|p| self.warp_on_top(e, p)).collect()));
        let wefts = (0..picks).map(|p| longest_run((0..ends).map(|e| self.warp_on_top(e, p)).collect()));
        warps.chain(wefts).try_fold(0, |most, run| run.map(|n| most.max(n)))
    }

    /// The share of the face of the cloth that is warp.
    fn warp_share(&self) -> f32 {
        let (ends, picks) = (self.threading.len(), self.treadling.len());
        let up = (0..ends * picks).filter(|i| self.warp_on_top(i % ends, i / ends)).count();
        up as f32 / (ends * picks) as f32
    }

    /// The draft as a WIF file, the format that weaving programs share.
    fn wif(&self, warp: &Yarn, weft: &Yarn) -> String {
        let (ends, picks) = self.repeat();
        let mut out = String::from("[WIF]\nVersion=1.1\nDevelopers=organza\nSource Program=Loom\n\n[CONTENTS]\n");
        for part in
            ["COLOR PALETTE", "COLOR TABLE", "TEXT", "WEAVING", "WARP", "WEFT", "THREADING", "TIEUP", "TREADLING"]
        {
            let _ = writeln!(out, "{part}=true");
        }
        out.push_str("WARP COLORS=true\nWEFT COLORS=true\n");
        let _ = writeln!(out, "\n[TEXT]\nTitle={}", self.name);
        let _ = writeln!(out, "\n[WEAVING]\nShafts={SHAFTS}\nTreadles={TREADLES}\nRising Shed=true");
        let _ = writeln!(out, "\n[WARP]\nThreads={ends}\nColor=1\n\n[WEFT]\nThreads={picks}\nColor=2");
        out.push_str("\n[COLOR PALETTE]\nEntries=2\nRange=0,255\n\n[COLOR TABLE]\n");
        for (i, yarn) in [warp, weft].into_iter().enumerate() {
            let [r, g, b] = [yarn.color.r, yarn.color.g, yarn.color.b].map(|v| (v * 255.).round() as u8);
            let _ = writeln!(out, "{}={r},{g},{b}", i + 1);
        }
        let mut section = |name: &str, count: usize, value: &dyn Fn(usize) -> String| {
            let _ = writeln!(out, "\n[{name}]");
            for i in 0..count {
                let _ = writeln!(out, "{}={}", i + 1, value(i));
            }
        };
        section("THREADING", ends, &|i| (self.threading[i % self.threading.len()] + 1).to_string());
        section("TIEUP", TREADLES, &|t| {
            let lifted = (0..SHAFTS).filter(|s| self.tie_up[t] >> s & 1 == 1).map(|s| (s + 1).to_string());
            lifted.collect::<Vec<_>>().join(",")
        });
        section("TREADLING", picks, &|i| (self.treadling[i % self.treadling.len()] + 1).to_string());
        section("WARP COLORS", ends, &|i| (1 + usize::from(self.order.end_is_weft(i))).to_string());
        section("WEFT COLORS", picks, &|i| (1 + usize::from(self.order.pick_is_weft(i))).to_string());
        out
    }
}

/// The longest run of equal values in a row that repeats, or None when all are equal.
fn longest_run(row: Vec<bool>) -> Option<usize> {
    let n = row.len();
    let start = (0..n).find(|&i| row[i] != row[(i + n - 1) % n])?;
    let (mut most, mut run) = (0, 0);
    for i in 0..n {
        let same = i > 0 && row[(start + i) % n] == row[(start + i - 1) % n];
        run = if same { run + 1 } else { 1 };
        most = most.max(run);
    }
    Some(most)
}

struct Yarn {
    name: &'static str,
    color: Color,
}

fn yarns() -> [Yarn; 6] {
    [
        Yarn { name: "Indigo", color: rgb(0x1d2c86) },
        Yarn { name: "Cobalt", color: rgb(0x2743d6) },
        Yarn { name: "Sky", color: rgb(0x8fa2ff) },
        Yarn { name: "Linen", color: rgb(0xf4ead2) },
        Yarn { name: "Honey", color: rgb(0xf5ae0a) },
        Yarn { name: "Ochre", color: rgb(0xb8700a) },
    ]
}

/// The draft that is open at the start, as its place in the library.
const HOUNDSTOOTH: usize = 5;

/// What the page shows. It knows nothing about widgets.
struct State {
    library: Vec<Draft>,
    yarns: [Yarn; 6],
    /// The row of the library the draft came from.
    chosen: usize,
    draft: Draft,
    /// Threads in a centimetre.
    density: f32,
    warp: usize,
    weft: usize,
    /// Whether the threads are drawn round, with light on them, or as the squares of a draft.
    lit: bool,
    /// Whether the back of the cloth is shown.
    back: bool,
}

/// The fewest threads in a centimetre, the most, and the step between.
const DENSITY: (f32, f32, f32) = (6., 24., 2.);

impl State {
    fn new() -> State {
        let library = Draft::library();
        let chosen = HOUNDSTOOTH;
        let draft = library[chosen].clone();
        State { library, yarns: yarns(), chosen, draft, density: 20., warp: 1, weft: 4, lit: true, back: false }
    }

    fn choose(&mut self, index: usize) {
        self.chosen = index;
        self.draft = self.library[index].clone();
    }

    fn edited(&self) -> bool {
        self.draft != self.library[self.chosen]
    }

    /// The width of one thread, in half points, so that every thread starts on a pixel.
    fn pitch(&self) -> f32 {
        (240. / self.density).round() / 2.
    }

    /// The warp thread in column `col` of `cols`. The first one is at the right,
    /// beside the tie-up, and the back of the cloth shows them the other way round.
    fn end_at(&self, col: usize, cols: usize) -> usize {
        if self.back { col } else { cols - 1 - col }
    }

    /// The part of `draft` that is `cols` by `rows` threads, in the yarns of this page.
    fn weave(&self, draft: &Draft, cols: usize, rows: usize) -> Cloth {
        let yarn = |is_weft: bool| self.yarns[if is_weft { self.weft } else { self.warp }].color;
        let ends: Vec<usize> = (0..cols).map(|col| self.end_at(col, cols)).collect();
        Cloth {
            up: (0..rows).flat_map(|p| ends.iter().map(move |&e| draft.warp_on_top(e, p) != self.back)).collect(),
            warp: ends.iter().map(|&e| yarn(draft.order.end_is_weft(e))).collect(),
            weft: (0..rows).map(|p| yarn(draft.order.pick_is_weft(p))).collect(),
            ground: draft.order == Order::Ground,
            lit: self.lit,
        }
    }

    /// Changes the cell at `cell`. A tie is switched, a thread moves to another shaft or treadle.
    fn press(&mut self, cell: PartCell, cols: usize) {
        match cell {
            PartCell::Threading { col, shaft } => {
                let end = self.end_at(col, cols) % self.draft.threading.len();
                self.draft.threading[end] = shaft;
            }
            PartCell::TieUp { treadle, shaft } => self.draft.tie_up[treadle] ^= 1 << shaft,
            PartCell::Treadling { pick, treadle } => {
                let pick = pick % self.draft.treadling.len();
                self.draft.treadling[pick] = treadle;
            }
        }
    }
}

/// A piece of cloth, ready to be drawn.
struct Cloth {
    /// Whether the warp is on top, row by row.
    up: Vec<bool>,
    warp: Vec<Color>,
    weft: Vec<Color>,
    /// Whether every second weft thread is a thick one that spreads over its neighbours.
    ground: bool,
    lit: bool,
}

impl Cloth {
    fn draw(&self, c: &mut Canvas, at: Point, pitch: f32) {
        let (cols, rows) = (self.warp.len(), self.weft.len());
        if !self.lit {
            for (i, &up) in self.up.iter().enumerate() {
                let (col, row) = (i % cols, i / cols);
                let cell = Rect::new(at.x + col as f32 * pitch, at.y + row as f32 * pitch, pitch, pitch);
                c.rect(cell, if up { self.warp[col] } else { self.weft[row] });
            }
            return;
        }
        // Between the threads one sees the warp in the shade.
        for (col, &color) in self.warp.iter().enumerate() {
            c.rect(Rect::new(at.x + col as f32 * pitch, at.y, pitch, rows as f32 * pitch), shade(color, 0.5));
        }
        for (col, &color) in self.warp.iter().enumerate() {
            let x = at.x + (col as f32 + 0.5) * pitch;
            for (from, to) in runs((0..rows).map(|row| self.up[row * cols + col])) {
                strand(c, point(x, at.y + from as f32 * pitch), point(x, at.y + to as f32 * pitch), pitch, color);
            }
        }
        let thick = |row: usize| self.ground && row.is_multiple_of(2);
        let (over, under): (Vec<usize>, Vec<usize>) = (0..rows).partition(|&row| thick(row));
        for row in under.into_iter().chain(over) {
            let y = at.y + (row as f32 + 0.5) * pitch;
            for (from, to) in runs((0..cols).map(|col| !self.up[row * cols + col])) {
                // A thick thread spreads where it lies loose, but not over the edge of the cloth.
                let loose = thick(row) && row > 0 && row + 1 < rows;
                let spread = if loose { [1.2, 1.6, 1.9][(to - from).min(3) - 1] } else { 1. };
                let (a, b) = (at.x + from as f32 * pitch, at.x + to as f32 * pitch);
                strand(c, point(a, y), point(b, y), pitch * spread, self.weft[row]);
            }
        }
    }
}

/// Where the values are true: the start and the end of each run.
fn runs(values: impl Iterator<Item = bool>) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, on) in values.enumerate() {
        match out.last_mut() {
            Some(run) if on && run.1 == i => run.1 = i + 1,
            _ if on => out.push((i, i + 1)),
            _ => {}
        }
    }
    out
}

/// `color` with `light` of its brightness left.
fn shade(color: Color, light: f32) -> Color {
    Color { r: color.r * light, g: color.g * light, b: color.b * light, a: color.a }
}

/// One thread from `a` to `b` where it lies on top: round, bent down at both
/// ends, with the light from the upper left. Straight down or straight across.
fn strand(c: &mut Canvas, a: Point, b: Point, pitch: f32, color: Color) {
    let long = (b.x - a.x).max(b.y - a.y);
    let (ux, uy) = ((b.x - a.x) / long, (b.y - a.y) / long);
    // A stroke along the thread, `inset` from its ends and `aside` from its middle, in pitches.
    let mut stroke = |inset: f32, aside: f32, width: f32, color: Color| {
        let (i, s) = ((inset * pitch).min(long / 2. - 0.01), aside * pitch);
        let from = point(a.x + ux * i + uy * s, a.y + uy * i + ux * s);
        let to = point(b.x - ux * i + uy * s, b.y - uy * i + ux * s);
        c.line(from, to, width * pitch, color);
    };
    stroke(0.48, 0., 0.98, shade(color, 0.74));
    stroke(0.48, -0.06, 0.80, color);
    stroke(0.56, -0.12, 0.42, color.lerp(Color::WHITE, 0.10));
    stroke(0.62, -0.17, 0.16, color.lerp(Color::WHITE, 0.26));
    if pitch < 4. {
        return;
    }
    // The twist of the yarn.
    let turns = (long / pitch * 2.).round().max(2.);
    for k in 0..turns as usize {
        let at = (k as f32 + 0.5) / turns * long;
        let (x, y) = (a.x + ux * at, a.y + uy * at);
        let (dx, dy) = if ux > 0. { (0.16, 0.30) } else { (0.30, 0.16) };
        let (dx, dy) = (dx * pitch, dy * pitch);
        c.line(point(x - dx, y + dy), point(x + dx, y - dy), 0.07 * pitch, shade(color, 0.5).opacity(0.38));
    }
}

/// The side of a cell of the tie-up, and the height and width of the rows
/// of the threading and the columns of the treadling.
const CELL: f32 = 14.;
/// Between the cloth and the parts around it.
const GAP: f32 = 14.;

/// Where the parts of a draft lie on its canvas.
struct Parts {
    pitch: f32,
    cols: usize,
    rows: usize,
    /// The upper left corner of the cloth.
    cloth: Point,
    /// The left edge of the tie-up and the treadling.
    side: f32,
}

/// A cell of one of the parts that can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartCell {
    Threading { col: usize, shaft: usize },
    TieUp { treadle: usize, shaft: usize },
    Treadling { pick: usize, treadle: usize },
}

impl PartCell {
    fn same_part(self, other: PartCell) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

impl Parts {
    fn new(size: Size, pitch: f32) -> Parts {
        let cloth = point(0., SHAFTS as f32 * CELL + GAP);
        let cols = ((size.w - TREADLES as f32 * CELL - GAP) / pitch).max(1.) as usize;
        let rows = ((size.h - cloth.y) / pitch).max(1.) as usize;
        Parts { pitch, cols, rows, cloth, side: cols as f32 * pitch + GAP }
    }

    /// The top of the row of `shaft`. The first shaft is the lowest row.
    fn shaft_top(shaft: usize) -> f32 {
        (SHAFTS - 1 - shaft) as f32 * CELL
    }

    fn cell_at(&self, p: Point) -> Option<PartCell> {
        let step = |v: f32, side: f32, count: usize| {
            let i = (v / side).floor();
            (i >= 0. && i < count as f32).then_some(i as usize)
        };
        let shaft = step(p.y, CELL, SHAFTS).map(|row| SHAFTS - 1 - row);
        let treadle = step(p.x - self.side, CELL, TREADLES);
        let col = step(p.x, self.pitch, self.cols);
        let pick = step(p.y - self.cloth.y, self.pitch, self.rows);
        match (shaft, treadle, col, pick) {
            (Some(shaft), Some(treadle), _, _) => Some(PartCell::TieUp { treadle, shaft }),
            (Some(shaft), None, Some(col), _) => Some(PartCell::Threading { col, shaft }),
            (None, Some(treadle), _, Some(pick)) => Some(PartCell::Treadling { pick, treadle }),
            _ => None,
        }
    }
}

/// Draws the cloth and the draft around it.
fn draw_draft(c: &mut Canvas, state: &State, theme: &Theme) {
    let parts = Parts::new(c.size, state.pitch());
    let (pitch, draft) = (parts.pitch, &state.draft);
    let cloth = state.weave(draft, parts.cols, parts.rows);
    let inset = |r: Rect| Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1., r.h - 1.);
    for (col, &color) in cloth.warp.iter().enumerate() {
        let x = col as f32 * pitch;
        let held = draft.threading[state.end_at(col, parts.cols) % draft.threading.len()];
        for shaft in 0..SHAFTS {
            c.rect(inset(Rect::new(x, Parts::shaft_top(shaft), pitch, CELL)), theme.hover);
        }
        // The thread comes through its shaft and runs down into the cloth.
        let top = Parts::shaft_top(held);
        let mid = x + pitch / 2.;
        c.rect(Rect::new(mid - 0.5, top + CELL, 1., parts.cloth.y - top - CELL), color);
        c.rect(inset(Rect::new(x, top, pitch, CELL)), color);
    }
    for (row, &color) in cloth.weft.iter().enumerate() {
        let y = parts.cloth.y + row as f32 * pitch;
        let pressed = draft.treadling[row % draft.treadling.len()];
        for treadle in 0..TREADLES {
            c.rect(inset(Rect::new(parts.side + treadle as f32 * CELL, y, CELL, pitch)), theme.hover);
        }
        let left = parts.side + pressed as f32 * CELL;
        c.rect(Rect::new(parts.side - GAP, y + pitch / 2. - 0.5, left - parts.side + GAP, 1.), color);
        c.rect(inset(Rect::new(left, y, CELL, pitch)), color);
    }
    for (treadle, tie) in draft.tie_up.iter().enumerate() {
        for shaft in 0..SHAFTS {
            let cell = Rect::new(parts.side + treadle as f32 * CELL, Parts::shaft_top(shaft), CELL, CELL);
            c.rect(inset(cell), if tie >> shaft & 1 == 1 { theme.text } else { theme.hover });
        }
    }
    cloth.draw(c, parts.cloth, pitch);
}

/// A running stitch in gold, which marks what is chosen.
fn seam(c: &mut Canvas, a: Point, b: Point, gold: Color) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let count = (dx.hypot(dy) / 7.).round();
    for k in 0..count as usize {
        let at = |share: f32| point(a.x + dx * (k as f32 + share) / count, a.y + dy * (k as f32 + share) / count);
        c.line(at(0.24), at(0.76), 1.5, gold);
    }
}

/// A square sewn on along its four edges.
fn patch(c: &mut Canvas, gold: Color) {
    let (w, h) = (c.size.w, c.size.h);
    let corners = [point(0., 0.), point(w, 0.), point(w, h), point(0., h)];
    for i in 0..4 {
        seam(c, corners[i], corners[(i + 1) % 4], gold);
    }
}

/// The side of a swatch in the list of drafts.
const SWATCH: f32 = 48.;
/// The least width with the list and the settings beside the cloth.
const WIDE: f32 = 900.;
/// The height of the title bar.
const BAR: f32 = 56.;

/// The page: the state, the theme, and the nodes the handlers update.
#[derive(Clone)]
struct Page {
    state: Rc<RefCell<State>>,
    theme: Theme,
    gold: Color,
    settings_icon: IconId,
    order: Value<usize>,
    nodes: Rc<Nodes>,
}

#[derive(Default)]
struct Nodes {
    title: Slot,
    about: Slot,
    draft: Slot,
    /// For each draft of the list: its row, its swatch and its stitch.
    rows: Vec<[Slot; 3]>,
    density: Slot,
    yarn_names: [Slot; 2],
    yarn_marks: [[Slot; 6]; 2],
    facts: [Slot; 3],
    reset: Slot,
}

/// Two sliders, one above the other.
const SETTINGS: &str = r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" d="M4 7h9M19 7h1M4 17h1M11 17h9"/><circle cx="16" cy="7" r="2.6" fill="none" stroke="black" stroke-width="1.8"/><circle cx="8" cy="17" r="2.6" fill="none" stroke="black" stroke-width="1.8"/></svg>"#;

impl Page {
    fn new(ui: &mut Ui, theme: Theme, gold: Color) -> Page {
        let state = State::new();
        let nodes = Nodes { rows: state.library.iter().map(|_| Default::default()).collect(), ..Default::default() };
        let settings_icon = ui.add_icon(Icon::from_svg(SETTINGS).expect("a valid icon"));
        let order = Value::new(state.draft.order.index());
        Page { state: Rc::new(RefCell::new(state)), theme, gold, settings_icon, order, nodes: Rc::new(nodes) }
    }

    fn label(&self, s: &str) -> El {
        text(s).text_size(13.).font_weight(FONT_MEDIUM).text_color(self.theme.text).whitespace_nowrap()
    }

    fn quiet(&self, s: &str) -> El {
        text(s).text_size(13.).text_color(self.theme.muted).whitespace_nowrap().tabular_numbers()
    }

    /// Builds the page for the width of the window and shows the state in it.
    fn mount(&self, ui: &mut Ui) {
        // The settings of a small window are a dialog.
        for overlay in ui.overlays() {
            ui.close_overlay(overlay);
        }
        ui.clear_children(ui.root());
        let page = if ui.viewport().w >= WIDE { self.wide() } else { self.narrow() };
        ui.append(ui.root(), page);
        self.sync(ui);
    }

    fn wide(&self) -> El {
        let name =
            text("").text_size(17.).font_weight(FONT_SEMIBOLD).text_color(self.theme.text).slot(&self.nodes.title);
        let title = div().h(BAR).flex_shrink_0().flex_row().items_center().child(
            div().flex_row().items_baseline().gap(10.).child(name).child(self.quiet("").slot(&self.nodes.about)),
        );
        let middle = div().flex_1().min_w_0().h_full().flex_col().pl(32.).pb(24.).child(title).child(self.draft());
        let settings =
            div().w(270.).h_full().flex_shrink_0().pt(BAR).pl(28.).pr(24.).pb(24.).child(self.settings().h_full());
        div().size_full().flex_row().bg(self.theme.surface).child(self.list()).child(middle).child(settings)
    }

    /// The page of a small window: the list is a row of swatches, and a button opens the settings.
    fn narrow(&self) -> El {
        let page = self.clone();
        let settings = div()
            .role(Role::Button)
            .access_label("Settings")
            .absolute()
            .right(-8.)
            .top(10.)
            .size(36.)
            .rounded(self.theme.radius)
            .flex_row()
            .items_center()
            .justify_center()
            .focusable()
            .cursor(Cursor::Pointer)
            .hover_bg(self.theme.hover)
            .active_bg(self.theme.pressed)
            .focus_ring(self.theme.focus, 2., 0.)
            .child(icon(self.settings_icon).size(20.).text_color(self.theme.text))
            .on_click(move |ui, _| {
                page.theme.open_dialog(ui, page.settings().w(240.).gap(18.));
                page.sync(ui);
            });
        let title = div()
            .h(BAR)
            .flex_row()
            .items_center()
            .justify_center()
            .child(
                text("").text_size(16.).font_weight(FONT_SEMIBOLD).text_color(self.theme.text).slot(&self.nodes.title),
            )
            .child(settings);
        let strip = div()
            .flex_row()
            .justify_between()
            .flex_shrink_0()
            .children((0..self.nodes.rows.len()).map(|i| self.strip_swatch(i)));
        div()
            .size_full()
            .bg(self.theme.surface)
            .flex_col()
            .px(21.)
            .pb(18.)
            .child(title)
            .child(self.draft())
            .child(div().h(18.).flex_shrink_0())
            .child(strip)
    }

    /// The cloth with the threading, the tie-up and the treadling, which take presses and drags.
    fn draft(&self) -> El {
        let (page, painted) = (self.clone(), self.clone());
        let last: Cell<Option<PartCell>> = Cell::new(None);
        canvas(move |c: &mut Canvas| draw_draft(c, &painted.state.borrow(), &painted.theme))
            .role(Role::Image)
            .access_label("The cloth, with its threading, tie-up and treadling")
            .flex_1()
            .min_h_0()
            .w_full()
            .layer()
            .slot(&self.nodes.draft)
            .on_drag(move |ui, id, e: DragEvent| {
                let Some(size) = ui.layout_size(id) else { return };
                let pitch = page.state.borrow().pitch();
                let parts = Parts::new(size, pitch);
                let cell = parts.cell_at(e.local);
                // A drag stays in the part it started in, and changes each tie once.
                let goes_on = |cell: PartCell| {
                    let ties = matches!(cell, PartCell::TieUp { .. });
                    last.get().is_some_and(|from| from.same_part(cell) && from != cell && !ties)
                };
                match (e.phase, cell) {
                    (DragPhase::End, _) => return last.set(None),
                    (DragPhase::Start, Some(cell)) => last.set(Some(cell)),
                    (DragPhase::Move, Some(cell)) if goes_on(cell) => last.set(Some(cell)),
                    _ => return,
                }
                if let Some(cell) = cell {
                    page.change(ui, |state| state.press(cell, parts.cols));
                }
            })
    }

    fn list(&self) -> El {
        let rows = (0..self.nodes.rows.len()).map(|i| self.row(i));
        let list = div().role(Role::List).flex_col().px(12.).children(rows);
        let area = self.theme.scroll_area(list).flex_1().min_h_0();
        // The scroll track takes 8 px at the right.
        div().w(240.).h_full().flex_shrink_0().flex_col().bg(self.theme.background).pt(BAR).child(area)
    }

    /// A small piece of the cloth of a draft, sewn on when it is the chosen one.
    fn swatch(&self, index: usize, side: f32, margin: f32) -> El {
        let (painted, gold) = (self.clone(), self.gold);
        let cloth = canvas(move |c: &mut Canvas| {
            let state = painted.state.borrow();
            let draft = &state.library[index];
            let threads = draft.threading.len().max(16);
            state.weave(draft, threads, threads).draw(c, point(0., 0.), c.size.w / threads as f32);
        });
        let sewn = canvas(move |c: &mut Canvas| patch(c, gold));
        div()
            .relative()
            .size(side)
            .flex_shrink_0()
            .child(cloth.size(side).slot(&self.nodes.rows[index][1]))
            .child(sewn.absolute().left(-margin).top(-margin).size(side + 2. * margin).slot(&self.nodes.rows[index][2]))
    }

    fn row(&self, index: usize) -> El {
        let page = self.clone();
        let (name, about) = {
            let draft = &self.state.borrow().library[index];
            (draft.name, draft.about)
        };
        div()
            .role(Role::ListItem)
            .slot(&self.nodes.rows[index][0])
            .h(72.)
            .pl(12.)
            .flex_row()
            .items_center()
            .gap(16.)
            .rounded(self.theme.radius)
            .focusable()
            .cursor(Cursor::Pointer)
            .hover_bg(self.theme.hover)
            .focus_ring(self.theme.focus, 2., 0.)
            .child(self.swatch(index, SWATCH, 5.))
            .child(div().flex_col().gap(2.).flex_1().child(self.label(name)).child(self.quiet(about).text_size(12.)))
            .on_click(move |ui, _| page.choose(ui, index))
    }

    fn strip_swatch(&self, index: usize) -> El {
        let page = self.clone();
        div()
            .role(Role::Button)
            .access_label(self.state.borrow().library[index].name)
            .slot(&self.nodes.rows[index][0])
            .focusable()
            .cursor(Cursor::Pointer)
            .focus_ring(self.theme.focus, 2., 2.)
            .child(self.swatch(index, 34., 4.))
            .on_click(move |ui, _| page.choose(ui, index))
    }

    fn settings(&self) -> El {
        let t = &self.theme;
        let line = |label: &str, value: El| {
            div().flex_row().items_center().justify_between().child(self.label(label)).child(value)
        };
        let page = self.clone();
        let (from, to, step) = DENSITY;
        let (density, lit, back) = {
            let state = self.state.borrow();
            (state.density, state.lit, state.back)
        };
        let slider = t
            .slider((density - from) / (to - from), move |ui, v| {
                page.change(ui, |state| state.density = from + (v * (to - from) / step).round() * step);
            })
            .access_label("Density")
            .w_full();
        let density =
            div().flex_col().gap(8.).child(line("Density", self.quiet("").slot(&self.nodes.density))).child(slider);
        let (lights, turns) = (self.clone(), self.clone());
        let switches = div()
            .flex_col()
            .gap(12.)
            .child(line(
                "Light on the threads",
                t.switch(lit, move |ui, on| lights.change(ui, |state| state.lit = on))
                    .access_label("Light on the threads"),
            ))
            .child(line(
                "Back of the cloth",
                t.switch(back, move |ui, on| turns.change(ui, |state| state.back = on))
                    .access_label("Back of the cloth"),
            ));
        let orders = self.clone();
        let order = t
            .select(&Order::NAMES, &self.order, move |ui, i| {
                orders.change(ui, |state| state.draft.order = Order::ALL[i]);
            })
            .access_label("Colour order")
            .w_full();
        let order = div().flex_col().gap(8.).child(self.label("Colour order")).child(order);
        let facts =
            ["Repeat", "Longest float", "Warp on top"].into_iter().zip(&self.nodes.facts).map(|(name, slot)| {
                let value = self.quiet("").text_color(t.text).slot(slot);
                div().flex_row().justify_between().child(self.quiet(name)).child(value)
            });
        let (reset, export) = (self.clone(), self.clone());
        let again = t.button("Reset").on_click(move |ui, _| {
            let index = reset.state.borrow().chosen;
            reset.choose(ui, index);
        });
        let buttons = div()
            .flex_row()
            .gap(8.)
            .child(again.flex_1().slot(&self.nodes.reset))
            .child(t.primary_button("Export").flex_1().on_click(move |ui, _| export.export(ui)));
        div()
            .flex_col()
            .gap(28.)
            .child(density)
            .child(self.yarn_picker(0))
            .child(self.yarn_picker(1))
            .child(order)
            .child(switches)
            // With room to spare, the facts and the buttons stand at the bottom.
            .child(div().flex_col().gap(8.).style(|s| s.margin.top = LengthPercentageAuto::Auto).children(facts))
            .child(buttons)
    }

    /// The yarns to choose from, for the warp (0) or the weft (1), as threads that run its way.
    fn yarn_picker(&self, which: usize) -> El {
        let name = ["Warp", "Weft"][which];
        let gold = self.gold;
        let choices = self.state.borrow().yarns.each_ref().map(|y| (y.name, y.color));
        let choices = choices.into_iter().enumerate().map(|(i, (yarn, color))| {
            let page = self.clone();
            let bundle = canvas(move |c: &mut Canvas| {
                let step = c.size.w / 4.;
                for k in 0..4 {
                    let at = (k as f32 + 0.5) * step;
                    let (a, b) = [(point(at, 0.), point(at, c.size.h)), (point(0., at), point(c.size.w, at))][which];
                    strand(c, a, b, step, color);
                }
            });
            let mark = canvas(move |c: &mut Canvas| seam(c, point(0., 1.), point(c.size.w, 1.), gold));
            div()
                .role(Role::Button)
                .access_label(format!("{name}: {yarn}"))
                .relative()
                .focusable()
                .cursor(Cursor::Pointer)
                .rounded(4.)
                .focus_ring(self.theme.focus, 2., 2.)
                .child(bundle.size(28.))
                .child(mark.absolute().left(0.).top(34.).w(28.).h(2.).slot(&self.nodes.yarn_marks[which][i]))
                .on_click(move |ui, _| {
                    page.change(ui, |state| if which == 0 { state.warp = i } else { state.weft = i });
                })
        });
        let head = div()
            .flex_row()
            .justify_between()
            .child(self.label(name))
            .child(self.quiet("").slot(&self.nodes.yarn_names[which]));
        div().flex_col().gap(10.).child(head).child(div().flex_row().justify_between().children(choices))
    }

    /// Changes the state and shows it.
    fn change(&self, ui: &mut Ui, f: impl FnOnce(&mut State)) {
        f(&mut self.state.borrow_mut());
        self.sync(ui);
    }

    /// Opens a draft of the library as it was at first.
    fn choose(&self, ui: &mut Ui, index: usize) {
        self.change(ui, |state| state.choose(index));
    }

    /// Makes the page show the state.
    fn sync(&self, ui: &mut Ui) {
        let state = self.state.borrow();
        let (n, draft) = (&self.nodes, &state.draft);
        let set = |ui: &mut Ui, slot: &Slot, s: &str| {
            if let Some(id) = slot.get() {
                ui.set_text(id, s);
            }
        };
        let show = |ui: &mut Ui, slot: &Slot, on: bool| {
            if let Some(id) = slot.get() {
                ui.set_opacity(id, if on { 1. } else { 0. });
            }
        };
        self.order.set(ui, draft.order.index());
        set(ui, &n.title, draft.name);
        set(ui, &n.about, if state.edited() { "Edited" } else { draft.about });
        for (i, [row, swatch, mark]) in n.rows.iter().enumerate() {
            let chosen = i == state.chosen;
            if let Some(id) = row.get() {
                ui.set_access(id, |a| a.selected = chosen);
            }
            show(ui, mark, chosen);
            if let Some(id) = swatch.get() {
                ui.repaint(id);
            }
        }
        for (which, chosen) in [state.warp, state.weft].into_iter().enumerate() {
            set(ui, &n.yarn_names[which], state.yarns[chosen].name);
            for (i, mark) in n.yarn_marks[which].iter().enumerate() {
                show(ui, mark, i == chosen);
            }
        }
        set(ui, &n.density, &format!("{} per cm", state.density));
        let (ends, picks) = draft.repeat();
        set(ui, &n.facts[0], &format!("{ends} × {picks}"));
        let float = match draft.longest_float() {
            None => "Loose threads".into(),
            Some(1) => "1 thread".into(),
            Some(n) => format!("{n} threads"),
        };
        set(ui, &n.facts[1], &float);
        set(ui, &n.facts[2], &format!("{:.0}%", 100. * draft.warp_share()));
        if let Some(id) = n.reset.get() {
            ui.set_disabled(id, !state.edited());
            ui.set_opacity(id, if state.edited() { 1. } else { 0.45 });
        }
        if let Some(id) = n.draft.get() {
            ui.repaint(id);
        }
    }

    /// Asks for a file and writes the draft to it.
    fn export(&self, ui: &mut Ui) {
        let state = self.state.borrow();
        let wif = state.draft.wif(&state.yarns[state.warp], &state.yarns[state.weft]);
        let name = format!("{}.wif", state.draft.name.to_lowercase().replace(' ', "-"));
        ui.choose_files(
            FileDialog::save(name).title("Export the draft").filter("Weaving drafts", &["wif"]),
            move |_, files| {
                for path in files {
                    if let Err(e) = std::fs::write(&path, &wif) {
                        eprintln!("cannot write {}: {e}", path.display());
                    }
                }
            },
        );
    }
}

/// Lays the page out again when the window becomes wide or narrow.
struct Window {
    page: Page,
    wide: bool,
}

impl App for Window {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        let wide = ui.viewport().w >= WIDE;
        if wide != self.wide {
            self.wide = wide;
            self.page.mount(ui);
        }
    }
}

fn build(ui: &mut Ui, theme: Theme, gold: Color) -> Box<Window> {
    let page = Page::new(ui, theme, gold);
    page.mount(ui);
    Box::new(Window { page, wide: ui.viewport().w >= WIDE })
}

fn light() -> Theme {
    Theme {
        background: rgb(0xeef2fc),
        surface: rgb(0xffffff),
        border: rgb(0xc3cdee),
        text: rgb(0x16235f),
        muted: rgb(0x5561a0),
        accent: rgb(0x2743d6),
        hover: rgb(0xe6ebfb),
        pressed: rgb(0xd3dbf6),
        focus: rgb(0xf5ae0a),
        radius: 8.,
        text_size: 14.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x111a45),
        surface: rgb(0x151e4d),
        border: rgb(0x44519a),
        text: rgb(0xeaefff),
        muted: rgb(0xa3aedf),
        accent: rgb(0xffc23d),
        on_accent: rgb(0x16235f),
        hover: rgb(0x222d6a),
        pressed: rgb(0x3a478f),
        focus: rgb(0x8fa2ff),
        radius: 8.,
        text_size: 14.,
        ..Theme::dark()
    }
}

#[cfg(target_os = "macos")]
fn main() {
    use organza_macos::{Headless, WindowOptions};

    let tones = [("light", light(), rgb(0xf5ae0a)), ("dark", dark(), rgb(0xffc23d))];
    let options = |theme: &Theme, width, height| WindowOptions {
        title: "Loom".into(),
        width,
        height,
        clear: theme.surface,
        min_size: Some((400., 480.)),
        ..Default::default()
    };
    let Some(dir) = std::env::args().nth(1).map(std::path::PathBuf::from) else {
        let [light, dark] = tones;
        let (_, theme, gold) = if organza_macos::dark_appearance() { dark } else { light };
        organza_macos::run(options(&theme, 1200., 750.), move |ui| build(ui, theme, gold));
    };
    std::fs::create_dir_all(&dir).expect("make the folder");
    for (tone, theme, gold) in tones {
        for (name, width, height) in [("loom", 1200., 750.), ("loom-small", 440., 620.)] {
            let options = options(&theme, width, height);
            let mut app = Headless::new(&options, 2., |ui| build(ui, theme.clone(), gold)).expect("a Metal device");
            app.frame();
            app.frame();
            app.save(&dir.join(format!("{name}-{tone}.png"))).expect("write the PNG");
        }
    }

    let Some(dir) = std::env::args().nth(2).map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).expect("make the folder");
    let mut places = Vec::new();
    for (tone, theme, gold) in [("light", light(), rgb(0xf5ae0a)), ("dark", dark(), rgb(0xffc23d))] {
        for (name, width, height) in [("wide", 1200., 750.), ("small", 440., 620.)] {
            let mut page = None;
            let mut app = Headless::new(&options(&theme, width, height), 2., |ui| {
                let app = build(ui, theme.clone(), gold);
                page = Some(app.page.clone());
                app
            })
            .expect("a Metal device");
            let page = page.expect("built");
            app.frame();
            // What a draft changes: the cloth, the parts around it, the title, and the marks of
            // the list with the order of the colours and the facts, or the strip of swatches.
            let b = app.ui().bounds(page.nodes.draft.get().expect("mounted")).expect("laid out");
            let at = Parts::new(Size { w: b.w, h: b.h }, page.state.borrow().pitch());
            let (w, h) = (at.cols as f32 * at.pitch, at.rows as f32 * at.pitch);
            let mut parts = vec![
                // Its threads are round at the ends and reach over the edge by a hair.
                [b.x - 1., b.y + at.cloth.y, w + 1., h + 1.],
                [b.x, b.y, b.w, at.cloth.y],
                [b.x + w, b.y + at.cloth.y, b.w - w, h],
            ];
            parts.extend(match name {
                "wide" => vec![
                    [240., 0., 690., b.y],
                    [0., 40., 100., 700.],
                    [940., 330., 260., 60.],
                    [940., 570., 260., 120.],
                ],
                _ => vec![[0., 0., 380., b.y], [0., 556., 440., 64.]],
            });
            let mut rows = Vec::new();
            for (index, [row, ..]) in page.nodes.rows.iter().enumerate() {
                let b = app.ui().bounds(row.get().expect("mounted")).expect("laid out");
                rows.push(format!(
                    "[{:?}, {}, {}, {}, {}]",
                    page.state.borrow().library[index].name,
                    b.x,
                    b.y,
                    b.w,
                    b.h
                ));
                // The first pictures show this one.
                if index == HOUNDSTOOTH {
                    continue;
                }
                page.choose(app.ui(), index);
                app.frame();
                app.frame();
                app.save(&dir.join(format!("{name}-{index}-{tone}.png"))).expect("write the PNG");
            }
            if tone == "light" {
                places.push(format!(
                    "  \"{name}\": {{ \"size\": [{width}, {height}], \"parts\": {parts:?}, \"rows\": [\n    {}\n  ] }}",
                    rows.join(",\n    ")
                ));
            }
        }
    }
    std::fs::write(dir.join("loom.json"), format!("{{\n{}\n}}\n", places.join(",\n"))).expect("write the places");
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Event, NodeId, size};

    use super::*;

    fn draft(name: &str) -> Draft {
        Draft::library().into_iter().find(|d| d.name == name).expect("in the library")
    }

    /// The first `side` threads each way, `#` where the warp is on top.
    fn drawdown(draft: &Draft, side: usize) -> Vec<String> {
        (0..side).map(|p| (0..side).map(|e| if draft.warp_on_top(e, p) { '#' } else { '.' }).collect()).collect()
    }

    #[test]
    fn plain_weave_is_a_chequerboard() {
        assert_eq!(drawdown(&draft("Plain weave"), 4), ["#.#.", ".#.#", "#.#.", ".#.#"]);
    }

    #[test]
    fn a_twill_steps_by_one_thread_and_starts_over_after_four() {
        assert_eq!(drawdown(&draft("Twill"), 5), ["##..#", ".##..", "..##.", "#..##", "##..#"]);
    }

    #[test]
    fn herringbone_changes_every_thread_over_where_it_turns() {
        let draft = draft("Herringbone");
        for turn in [7, 15] {
            assert!((0..4).all(|pick| draft.warp_on_top(turn, pick) != draft.warp_on_top(turn + 1, pick)));
        }
        assert_eq!(draft.longest_float(), Some(2));
    }

    #[test]
    fn the_ground_under_a_pattern_is_plain_weave() {
        for name in ["Monk’s belt", "Wheels"] {
            let draft = draft(name);
            let (ends, picks) = draft.repeat();
            for (i, pick) in (1..picks).step_by(2).enumerate() {
                assert!((0..ends).all(|end| draft.warp_on_top(end, pick) == ((end + i) % 2 == 0)), "{name}, {pick}");
            }
        }
    }

    #[test]
    fn floats_are_measured_over_the_repeat_and_a_thread_that_is_never_bound_is_found() {
        assert_eq!(draft("Plain weave").longest_float(), Some(1));
        assert_eq!(draft("Goose eye").longest_float(), Some(3));
        let mut loose = draft("Twill");
        loose.tie_up[3] = 0;
        assert_eq!(loose.longest_float(), None);
    }

    #[test]
    fn colours_make_the_repeat_longer() {
        assert_eq!(draft("Twill").repeat(), (4, 4));
        assert_eq!(draft("Houndstooth").repeat(), (8, 8));
        assert_eq!(draft("Wheels").repeat(), (36, 36));
    }

    #[test]
    fn the_back_shows_the_other_threads_the_other_way_round() {
        let mut state = State::new();
        let front = state.weave(&state.draft, 20, 12);
        state.back = true;
        let back = state.weave(&state.draft, 20, 12);
        for (front, back) in front.up.chunks(20).zip(back.up.chunks(20)) {
            assert!(front.iter().zip(back.iter().rev()).all(|(f, b)| f != b));
        }
    }

    #[test]
    fn a_wif_file_holds_one_repeat() {
        let [_, warp, _, _, weft, _] = yarns();
        let wif = draft("Houndstooth").wif(&warp, &weft);
        assert!(wif.contains("[THREADING]\n1=1\n2=2\n3=3\n4=4\n5=1\n"));
        assert!(wif.contains("[TIEUP]\n1=1,2\n2=2,3\n3=3,4\n4=1,4\n5=1,3\n6=2,4\n"));
        assert!(wif.contains("[COLOR TABLE]\n1=39,67,214\n2=245,174,10\n"));
        assert!(wif.contains("[WARP COLORS]\n1=1\n2=1\n3=1\n4=1\n5=2\n6=2\n7=2\n8=2\n"));
    }

    fn window(w: f32, h: f32) -> (Ui, Page) {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(w, h), 2., div().size_full());
        let page = Page::new(&mut ui, light(), rgb(0xf5ae0a));
        page.mount(&mut ui);
        ui.prepare();
        (ui, page)
    }

    /// The point `x`, `y` inside the node of `slot`.
    fn inside(ui: &Ui, slot: &Slot, x: f32, y: f32) -> Point {
        let b = ui.bounds(slot.get().expect("mounted")).expect("laid out");
        point(b.x + x, b.y + y)
    }

    fn drag(ui: &mut Ui, from: Point, to: Point) {
        ui.dispatch(Event::MouseDown { pos: from });
        ui.dispatch(Event::MouseMove { pos: to });
        ui.dispatch(Event::MouseUp { pos: to });
        ui.prepare();
    }

    fn click(ui: &mut Ui, id: NodeId) {
        let b = ui.bounds(id).expect("laid out");
        let at = point(b.x + b.w / 2., b.y + b.h / 2.);
        drag(ui, at, at);
    }

    #[test]
    fn a_press_ties_a_treadle_and_reset_takes_it_back() {
        let (mut ui, page) = window(1200., 750.);
        let parts = Parts::new(ui.layout_size(page.nodes.draft.get().unwrap()).unwrap(), page.state.borrow().pitch());
        // The first treadle, and the lowest row, which is the first shaft.
        let at = inside(&ui, &page.nodes.draft, parts.side + 3., 4. * CELL - 3.);
        drag(&mut ui, at, at);
        assert_eq!(page.state.borrow().draft.tie_up[0], 0b0010);
        assert_eq!(ui.text(page.nodes.about.get().unwrap()), Some("Edited"));
        click(&mut ui, page.nodes.reset.get().unwrap());
        assert!(!page.state.borrow().edited());
    }

    #[test]
    fn a_drag_over_the_threading_and_the_treadling_moves_the_threads() {
        let (mut ui, page) = window(1200., 750.);
        let parts = Parts::new(ui.layout_size(page.nodes.draft.get().unwrap()).unwrap(), page.state.borrow().pitch());
        // The first two threads are at the right, and the top row is the last shaft.
        let right = parts.cols as f32 * parts.pitch;
        let from = inside(&ui, &page.nodes.draft, right - 0.5 * parts.pitch, 3.);
        let to = inside(&ui, &page.nodes.draft, right - 1.5 * parts.pitch, 3.);
        drag(&mut ui, from, to);
        assert_eq!(page.state.borrow().draft.threading[..3], [3, 3, 2]);
        let last = parts.side + TREADLES as f32 * CELL - 3.;
        let at = inside(&ui, &page.nodes.draft, last, parts.cloth.y + 1.5 * parts.pitch);
        drag(&mut ui, at, at);
        assert_eq!(page.state.borrow().draft.treadling[..3], [0, 5, 2]);
    }

    #[test]
    fn a_press_on_the_list_opens_a_draft_in_both_layouts() {
        for (w, h) in [(1200., 750.), (440., 620.)] {
            let (mut ui, page) = window(w, h);
            click(&mut ui, page.nodes.rows[0][0].get().unwrap());
            assert_eq!(ui.text(page.nodes.title.get().unwrap()), Some("Plain weave"));
            assert_eq!(page.state.borrow().draft, draft("Plain weave"));
        }
    }

    #[test]
    fn the_layout_follows_the_width_of_the_window() {
        let (mut ui, page) = window(1200., 750.);
        assert!(ui.is_live(page.nodes.density.get().unwrap()));
        ui.set_viewport(size(440., 620.), 2.);
        page.mount(&mut ui);
        assert!(!ui.is_live(page.nodes.density.get().unwrap()));
    }
}
