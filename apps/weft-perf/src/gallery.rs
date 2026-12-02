//! `--gallery`: a landing page drawn by Weft, with its cost measured.
//!
//! The page is a nav bar, a hero, three feature cards and a stats band. Its
//! hover states run on the 200 ms transition. `--plain` builds the same
//! layout with flat colours, so the cost of the effects shows as the gap
//! between the two reports.

use std::io::Write;
use std::time::Duration;

use weft::{Color, Cursor, El, Event, FONT_BOLD, FONT_MEDIUM, FONT_SEMIBOLD, Point, Slot, Ui, div, point, rgb, rgba, text};

use crate::clock::ClockHold;
use crate::metrics::{Cost, Sample, main_thread_cpu_time};

/// The hover targets, in the order `--auto` visits them.
pub const TARGETS: [&str; 6] = ["nav", "primary", "secondary", "card1", "card2", "card3"];

/// The index of the target called `name`, if there is one.
pub fn target_named(name: &str) -> Option<usize> {
    TARGETS.iter().position(|target| *target == name)
}

const HOLD_FRAMES: usize = 12;
const WARMUP_FRAMES: usize = 30;
const TRANSITION: Duration = Duration::from_millis(200);

const ACCENT: u32 = 0x6366f1;
const ACCENT_2: u32 = 0x8b5cf6;
const PINK: u32 = 0xec4899;
const BAR: u32 = 0xa5b4fc;
const STATS_FROM: u32 = 0x0f172a;
const STATS_TO: u32 = 0x312e81;
const STATS_LABEL: u32 = 0xc7d2fe;

/// The page's colours in one theme.
#[derive(Clone, Copy)]
struct Palette {
    page: u32,
    surface: u32,
    border: u32,
    text: u32,
    muted: u32,
    card_hover_border: u32,
    shadow: u32,
}

impl Palette {
    fn new(dark: bool) -> Palette {
        if dark {
            Palette {
                page: 0x0b1020,
                surface: 0x111827,
                border: 0x1f2937,
                text: 0xf8fafc,
                muted: 0x94a3b8,
                card_hover_border: 0x3730a3,
                shadow: 0x000000,
            }
        } else {
            Palette {
                page: 0xf8fafc,
                surface: 0xffffff,
                border: 0xe2e8f0,
                text: 0x0f172a,
                muted: 0x64748b,
                card_hover_border: 0xc7d2fe,
                shadow: 0x0f172a,
            }
        }
    }
}

/// Builds the effects of the page, or leaves them out when `plain`.
#[derive(Clone, Copy)]
struct Fx {
    plain: bool,
    dark: bool,
}

impl Fx {
    /// A shadow colour from `rgb` at `alpha` (0-255). Dark themes double the
    /// alpha, up to 0x99, so the shadows still show on dark pages.
    fn tint(self, rgb: u32, alpha: u32) -> Color {
        let alpha = if self.dark { (alpha * 2).min(0x99) } else { alpha };
        rgba((rgb << 8) | alpha)
    }

    fn shadow(self, el: El, palette: Palette, alpha: u32, offset: Point, blur: f32, spread: f32) -> El {
        if self.plain {
            return el;
        }
        el.shadow(self.tint(palette.shadow, alpha), offset, blur, spread)
    }

    fn accent_shadow(self, el: El, alpha: u32, offset: Point, blur: f32) -> El {
        if self.plain {
            return el;
        }
        el.shadow(self.tint(ACCENT, alpha), offset, blur, 0.)
    }

    fn hover_shadow(self, el: El, color: Color, offset: Point, blur: f32, spread: f32) -> El {
        if self.plain {
            return el;
        }
        el.hover_shadow(color, offset, blur, spread)
    }

    fn gradient(self, el: El, angle: f32, from: u32, to: u32) -> El {
        if self.plain {
            return el.bg(rgb(from));
        }
        el.bg_gradient(angle, rgb(from), rgb(to))
    }

    fn transition(self, el: El) -> El {
        if self.plain { el } else { el.transition(TRANSITION) }
    }

    /// Lifts a card 4 px while the pointer is over it.
    fn lift(self, el: El) -> El {
        if self.plain { el } else { el.hover_translate(0., -4.) }
    }

    /// Presses a button to 0.97 while the mouse is down on it.
    fn press(self, el: El) -> El {
        if self.plain { el } else { el.active_scale(0.97) }
    }
}

/// The page, mounted under the root, and a slot per hover target.
pub struct Gallery {
    targets: [Slot; 6],
}

impl Gallery {
    pub fn new(ui: &mut Ui, dark: bool, plain: bool) -> Gallery {
        let palette = Palette::new(dark);
        let fx = Fx { plain, dark };
        let targets: [Slot; 6] = Default::default();
        let root = ui.root();
        ui.append(root, page(palette, fx, &targets));
        Gallery { targets }
    }

    /// Moves the pointer over the centre of a target. Does nothing before
    /// the first layout, or for an index past the last target.
    pub fn point_at(&self, ui: &mut Ui, target: usize) {
        let Some(id) = self.targets.get(target).and_then(Slot::get) else { return };
        let Some(b) = ui.bounds(id) else { return };
        ui.dispatch(Event::MouseMove { pos: point(b.x + b.w / 2., b.y + b.h / 2.) });
    }
}

fn page(palette: Palette, fx: Fx, targets: &[Slot; 6]) -> El {
    let column = div()
        .w(1120.)
        .pt(20.)
        .flex_col()
        .gap(40.)
        .child(nav(palette, fx, &targets[0]))
        .child(hero(palette, fx, &targets[1], &targets[2]))
        .child(cards(palette, fx, [&targets[3], &targets[4], &targets[5]]))
        .child(stats(fx));
    div().size_full().flex_col().items_center().bg(rgb(palette.page)).child(column)
}

fn nav(palette: Palette, fx: Fx, cta: &Slot) -> El {
    let logo = fx.gradient(div().size(28.).rounded(8.), 135., ACCENT, PINK);
    let brand = div()
        .flex()
        .items_center()
        .gap(10.)
        .child(logo)
        .child(text("Weft").text_size(18.).font_weight(FONT_SEMIBOLD).text_color(rgb(palette.text)));
    let links = div().flex().items_center().gap(28.).children(
        ["Docs", "Components", "Benchmarks", "Blog"].map(|link| text(link).text_sm().text_color(rgb(palette.muted))),
    );
    let button = div()
        .h(36.)
        .px(16.)
        .rounded(10.)
        .flex()
        .items_center()
        .child(text("Get started").text_sm().font_weight(FONT_SEMIBOLD).text_color(Color::WHITE));
    let button = fx.gradient(button, 90., ACCENT, ACCENT_2);
    let button = ring(button);
    let button = fx.accent_shadow(button, 0x59, point(0., 4.), 14.);
    let button = fx.hover_shadow(button, fx.tint(ACCENT, 0x80), point(0., 8.), 22., 0.);
    let button = fx.press(button);
    let button = fx.transition(button).slot(cta).cursor(Cursor::Pointer);
    div().h(48.).flex().items_center().justify_between().child(brand).child(links).child(button)
}

/// A 1 px ring that is see-through at rest and soft white on hover. It is
/// the hover colour change in both modes: plain applies it at once.
fn ring(el: El) -> El {
    el.border(1.).border_color(rgba(0xffffff00)).hover_border_color(rgba(0xffffff73))
}

fn hero(palette: Palette, fx: Fx, primary: &Slot, secondary: &Slot) -> El {
    let headline = div()
        .flex_col()
        .child(text("Native UI that feels").text_size(54.).line_height(60.).font_weight(FONT_BOLD).whitespace_nowrap().text_color(rgb(palette.text)))
        .child(text("as smooth as the web").text_size(54.).line_height(60.).font_weight(FONT_BOLD).whitespace_nowrap().text_color(rgb(ACCENT)));
    let badge = div()
        .h(26.)
        .px(12.)
        .rounded_full()
        .flex()
        .items_center()
        .bg(fx.tint(ACCENT, 0x1a))
        .border(1.)
        .border_color(fx.tint(ACCENT, 0x40))
        .child(text("New · shadows, gradients, transitions").text_xs().font_weight(FONT_MEDIUM).text_color(rgb(ACCENT)));
    let subtitle = text("Soft shadows, gradients and eased hover, drawn on the GPU by a Rust UI framework that keeps the main thread quiet.")
        .text_lg()
        .line_height(28.)
        .max_w(520.)
        .text_color(rgb(palette.muted));
    let left = div()
        .flex_1()
        .flex_col()
        .items_start()
        .gap(20.)
        .child(badge)
        .child(headline)
        .child(subtitle)
        .child(buttons(palette, fx, primary, secondary));
    div().flex().items_center().gap(48.).child(left).child(preview(palette, fx))
}

fn buttons(palette: Palette, fx: Fx, primary: &Slot, secondary: &Slot) -> El {
    let start = div()
        .h(44.)
        .px(22.)
        .rounded(12.)
        .flex()
        .items_center()
        .child(text("Start building").text_base().font_weight(FONT_SEMIBOLD).text_color(Color::WHITE));
    let start = fx.gradient(start, 90., ACCENT, ACCENT_2);
    let start = ring(start);
    let start = fx.accent_shadow(start, 0x59, point(0., 6.), 18.);
    let start = fx.hover_shadow(start, fx.tint(ACCENT, 0x80), point(0., 12.), 28., 0.);
    let start = fx.press(start);
    let start = fx.transition(start).slot(primary).cursor(Cursor::Pointer);

    let benchmarks = div()
        .h(44.)
        .px(22.)
        .rounded(12.)
        .flex()
        .items_center()
        .bg(rgb(palette.surface))
        .border(1.)
        .border_color(rgb(palette.border))
        .child(text("View benchmarks").text_base().font_weight(FONT_SEMIBOLD).text_color(rgb(palette.text)));
    let benchmarks = fx.shadow(benchmarks, palette, 0x0f, point(0., 1.), 2., 0.);
    let benchmarks = benchmarks.hover_border_color(rgb(ACCENT)).hover_bg(rgb(palette.page));
    let benchmarks = fx.transition(benchmarks).slot(secondary).cursor(Cursor::Pointer);

    div().flex().items_center().gap(12.).child(start).child(benchmarks)
}

fn preview(palette: Palette, fx: Fx) -> El {
    let dot = |c: u32| div().size(10.).rounded_full().bg(rgb(c));
    let dots = div().flex().gap(6.).child(dot(0xef4444)).child(dot(0xf59e0b)).child(dot(0x22c55e));
    let heights = [60., 90., 75., 120., 100., 135., 110.];
    let bars = heights.into_iter().fold(div().h(140.).flex().items_end().gap(10.), |row, height| {
        row.child(fx.gradient(div().flex_1().h(height).rounded(6.), 0., ACCENT, BAR))
    });
    let card = div()
        .w(460.)
        .h(300.)
        .rounded(16.)
        .border(1.)
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .p(20.)
        .flex_col()
        .gap(16.)
        .child(dots)
        .child(text("Weekly active users").text_sm().text_color(rgb(palette.muted)))
        .child(text("12,480").text_size(32.).font_weight(FONT_BOLD).text_color(rgb(palette.text)))
        .child(bars);
    fx.shadow(card, palette, 0x1f, point(0., 24.), 48., -12.)
}

fn cards(palette: Palette, fx: Fx, slots: [&Slot; 3]) -> El {
    let specs = [
        ("GPU shadows", "Gaussian blur with offset and spread, in one instance per shadow.", (ACCENT, ACCENT_2)),
        ("Gradients", "Linear fills at any angle, with borders and rounded corners.", (0x0ea5e9, 0x22d3ee)),
        ("Eased transitions", "Hover and paint changes ease out; frames stop when they end.", (PINK, 0xf97316)),
    ];
    div().flex().gap(24.).children(specs.into_iter().zip(slots).map(|((title, body, (from, to)), slot)| {
        let icon = fx.gradient(div().size(40.).rounded(10.), 135., from, to);
        let card = div()
            .flex_1()
            .h(172.)
            .rounded(16.)
            .border(1.)
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .p(22.)
            .flex_col()
            .gap(12.)
            .child(icon)
            .child(text(title).text_size(16.).font_weight(FONT_SEMIBOLD).text_color(rgb(palette.text)))
            .child(text(body).text_sm().line_height(20.).text_color(rgb(palette.muted)))
            .hover_border_color(rgb(palette.card_hover_border))
            .slot(slot);
        let card = fx.shadow(card, palette, 0x0f, point(0., 2.), 6., 0.);
        let card = fx.hover_shadow(card, fx.tint(palette.shadow, 0x24), point(0., 16.), 32., -8.);
        let card = fx.lift(card).cursor(Cursor::Pointer);
        fx.transition(card)
    }))
}

fn stats(fx: Fx) -> El {
    let stat = |value: &str, label: &str| {
        div()
            .flex_col()
            .gap(4.)
            .child(text(value).text_size(30.).font_weight(FONT_BOLD).text_color(Color::WHITE))
            .child(text(label).text_sm().text_color(rgb(STATS_LABEL)))
    };
    let band = div()
        .w_full()
        .h(104.)
        .rounded(20.)
        .px(40.)
        .flex()
        .items_center()
        .justify_between()
        .child(stat("5–17×", "less CPU per frame than GPUI Fast when every frame draws"))
        .child(stat("17×", "smaller binary than GPUI Fast"))
        .child(stat("0", "unsafe lines in the core crate"));
    fx.gradient(band, 90., STATS_FROM, STATS_TO)
}

/// The value at rank `p` (0 to 1) of an ascending list, as `--auto` picks it.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted.get(((sorted.len() as f64 - 1.) * p).round() as usize).copied().unwrap_or(0.)
}

/// Measures the page as `--auto` measures a scenario: warm-up, then one
/// report. Each target is held for `HOLD_FRAMES` ticks.
pub struct Auto {
    plain: bool,
    frames: usize,
    tick: usize,
    last_drawn: u64,
    drawn: u64,
    started: Option<Sample>,
    last_cpu: Option<Duration>,
    frame_cpu: Vec<f64>,
    laid_out: u64,
    encoded: u64,
    patched: u64,
    measured_drawn: u64,
    clock: ClockHold,
}

impl Auto {
    pub fn new(plain: bool, frames: usize) -> Auto {
        Auto {
            plain,
            frames,
            tick: 0,
            last_drawn: 0,
            drawn: 0,
            started: None,
            last_cpu: None,
            frame_cpu: Vec::new(),
            laid_out: 0,
            encoded: 0,
            patched: 0,
            measured_drawn: 0,
            clock: ClockHold::start(),
        }
    }

    /// Runs before each display tick. Returns false once the report is out.
    pub fn step(&mut self, gallery: &Gallery, ui: &mut Ui) -> bool {
        let target = (self.tick / HOLD_FRAMES) % TARGETS.len();
        gallery.point_at(ui, target);
        // As in `--auto`: step on every tick, drawn or not.
        ui.request_tick();
        let drawn = ui.frame_number() != self.last_drawn;
        self.last_drawn = ui.frame_number();
        if drawn {
            self.drawn += 1;
        }
        let cpu = main_thread_cpu_time();
        let stats = ui.stats();
        if self.tick == WARMUP_FRAMES {
            self.started = Some(Sample::take(self.drawn));
            self.frame_cpu.clear();
            self.laid_out = 0;
            self.encoded = 0;
            self.patched = 0;
            self.measured_drawn = 0;
        } else if self.tick > WARMUP_FRAMES {
            if let Some(last) = self.last_cpu {
                self.frame_cpu.push((cpu - last).as_secs_f64() * 1e3);
            }
            if drawn {
                self.laid_out += stats.nodes_laid_out as u64;
                self.encoded += stats.instances_encoded as u64;
                self.patched += stats.patches as u64;
                self.measured_drawn += 1;
            }
        }
        self.last_cpu = Some(cpu);
        self.tick += 1;
        if self.tick <= WARMUP_FRAMES + self.frames {
            return true;
        }
        self.report(ui);
        false
    }

    fn report(&mut self, ui: &Ui) {
        let cost = self.started.as_ref().map(|from| Cost::between(from, &Sample::take(self.drawn))).unwrap_or_default();
        let mut cpu = std::mem::take(&mut self.frame_cpu);
        cpu.sort_by(f64::total_cmp);
        let mean = if cpu.is_empty() { 0. } else { cpu.iter().sum::<f64>() / cpu.len() as f64 };
        let drawn = self.measured_drawn.max(1) as f64;
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "gallery, {} mode", if self.plain { "plain" } else { "effects" });
        let _ = writeln!(out, "frames measured: {} ticks, {} drawn", self.frames, self.measured_drawn);
        let _ = writeln!(out, "fps (frames drawn a second): {:.1}", cost.fps);
        let _ = writeln!(out, "main thread CPU: {:.2}%", cost.main_cpu_percent);
        let _ = writeln!(
            out,
            "main thread CPU per frame: mean {mean:.3} ms, p50 {:.3}, p95 {:.3}, p99 {:.3}, max {:.3}",
            percentile(&cpu, 0.5),
            percentile(&cpu, 0.95),
            percentile(&cpu, 0.99),
            cpu.last().copied().unwrap_or(0.),
        );
        let _ = writeln!(out, "nodes: {}", ui.node_count());
        let _ = writeln!(
            out,
            "per drawn frame: {:.1} nodes laid out, {:.1} instances encoded, {:.1} patches",
            self.laid_out as f64 / drawn,
            self.encoded as f64 / drawn,
            self.patched as f64 / drawn,
        );
        if self.clock.is_holding() {
            let _ = writeln!(out, "Measured with a helper process holding the CPU's clock up; --no-hold-clock measures without it.");
        }
        let _ = out.flush();
        self.clock.stop();
    }
}

/// Frame 2 is the first with a layout, so the `--hover` pointer moves there.
/// The transition then settles well before frame 30.
pub struct Still {
    gallery: Gallery,
    hover: Option<usize>,
}

impl weft_macos::App for Still {
    fn frame(&mut self, ui: &mut Ui, info: &weft_macos::FrameInfo) {
        if info.frame == 2
            && let Some(target) = self.hover
        {
            self.gallery.point_at(ui, target);
        }
    }
}

pub struct Live {
    gallery: Gallery,
    auto: Option<Auto>,
}

impl weft_macos::App for Live {
    fn frame(&mut self, ui: &mut Ui, _info: &weft_macos::FrameInfo) {
        if let Some(auto) = &mut self.auto
            && !auto.step(&self.gallery, ui)
        {
            std::process::exit(0);
        }
    }
}

/// Runs `--gallery` with its flags: a PNG with `--shoot`, else a window,
/// measured with `--auto`.
pub fn run() {
    use crate::{flag_value, has_flag};

    let dark = if has_flag("--light") {
        false
    } else if has_flag("--dark") {
        true
    } else {
        weft_macos::dark_appearance()
    };
    let plain = has_flag("--plain");
    let clear = rgb(Palette::new(dark).page);
    let title = "Weft gallery".to_string();

    if let Some(path) = flag_value("--shoot") {
        let hover = flag_value("--hover").map(|name| {
            target_named(&name).unwrap_or_else(|| {
                eprintln!("weft-perf: no hover target named \"{name}\" (one of {})", TARGETS.join(", "));
                std::process::exit(2)
            })
        });
        let scale = flag_value("--scale").and_then(|s| s.parse::<f64>().ok()).unwrap_or(2.);
        let options = weft_macos::WindowOptions { title, width: 1280., height: 820., clear, max_fps: None, activate: true, ..Default::default() };
        let result = weft_macos::snapshot(&options, scale, WARMUP_FRAMES as u64, std::path::Path::new(&path), move |ui| {
            Box::new(Still { gallery: Gallery::new(ui, dark, plain), hover })
        });
        if let Err(error) = result {
            eprintln!("weft-perf: could not write {path}: {error}");
            std::process::exit(1);
        }
        return;
    }

    let frames = has_flag("--auto").then(|| flag_value("--frames").and_then(|f| f.parse::<usize>().ok()).unwrap_or(600));
    let options = weft_macos::WindowOptions { title, width: 1280., height: 820., clear, max_fps: None, activate: true, ..Default::default() };
    weft_macos::run(options, move |ui| {
        let gallery = Gallery::new(ui, dark, plain);
        let auto = frames.map(|frames| Auto::new(plain, frames));
        Box::new(Live { gallery, auto })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use weft::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, ShapedGlyph, ShapedRun, TextBackend};
    use weft::scene::{KIND_GRADIENT, KIND_SHADOW};

    /// Advances of half the size, one glyph per character: enough for layout.
    struct StubText;

    impl TextBackend for StubText {
        fn font(&mut self, spec: &FontSpec) -> FontId {
            FontId(spec.weight as u32)
        }

        fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
            let advance = size * 0.5;
            let glyphs = text
                .char_indices()
                .enumerate()
                .map(|(i, (byte, ch))| ShapedGlyph { id: ch as u16, x: i as f32 * advance, y: 0., cluster: byte as u32, font })
                .collect::<Vec<_>>();
            let width = glyphs.len() as f32 * advance;
            ShapedRun { glyphs, width, metrics: FontMetrics { ascent: size * 0.8, descent: size * 0.2 } }
        }

        fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
            (key.glyph != b' ' as u16).then_some(AtlasGlyph { atlas: [0, 0, 4, 8], left: 0, top: 8, colored: false })
        }

        fn mask(&mut self, width: usize, height: usize, _coverage: &[u8]) -> Option<[u16; 4]> {
            Some([0, 0, width as u16, height as u16])
        }
    }

    fn laid_out(dark: bool, plain: bool) -> (Ui, Gallery) {
        let mut ui = Ui::new(Box::new(StubText), weft::size(1280., 820.), 1., div().size_full());
        let gallery = Gallery::new(&mut ui, dark, plain);
        ui.prepare();
        (ui, gallery)
    }

    fn count(ui: &Ui, kind: u32) -> usize {
        ui.layer_instances(0).0.iter().filter(|i| i.kind == kind).count()
    }

    #[test]
    fn each_target_has_its_name_and_unknown_names_have_none() {
        assert_eq!(target_named("nav"), Some(0));
        assert_eq!(target_named("card3"), Some(5));
        assert_eq!(target_named("card4"), None);
        assert_eq!(target_named("Nav"), None);
    }

    #[test]
    fn the_effects_page_draws_shadows_and_gradients() {
        let (ui, _) = laid_out(false, false);
        assert!(count(&ui, KIND_SHADOW) >= 4);
        assert!(count(&ui, KIND_GRADIENT) >= 4);
    }

    #[test]
    fn the_plain_page_draws_no_shadows_or_gradients() {
        let (ui, _) = laid_out(true, true);
        assert_eq!(count(&ui, KIND_SHADOW), 0);
        assert_eq!(count(&ui, KIND_GRADIENT), 0);
    }

    #[test]
    fn pointing_at_a_target_hovers_that_target() {
        let (mut ui, gallery) = laid_out(false, false);
        for (i, name) in TARGETS.iter().enumerate() {
            gallery.point_at(&mut ui, i);
            ui.prepare();
            assert_eq!(ui.hovered(), gallery.targets[i].get(), "target {name}");
        }
    }

    #[test]
    fn percentiles_pick_the_ranked_value() {
        let sorted = [1., 2., 3., 4., 5.];
        assert_eq!(percentile(&sorted, 0.), 1.);
        assert_eq!(percentile(&sorted, 0.5), 3.);
        assert_eq!(percentile(&sorted, 1.), 5.);
    }
}
