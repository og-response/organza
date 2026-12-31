//! Charts: bars, lines and areas over one axis, and a ring cut into shares.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::ops::RangeInclusive;
use std::rc::{Rc, Weak};

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Corners, El, FONT_SEMIBOLD, Key, Lasting, Local, Point, Rect, Role, Slot, Ui, canvas,
    div, point, rgb, text,
};

use crate::Theme;
use crate::theme::DISABLED;
use crate::value::Given;

/// The height of a chart that the app does not size.
const HEIGHT: f32 = 240.;
/// The size of the words around the plot, as a share of the theme's, and the height of a line of them.
const SMALL: f32 = 0.8;
const LINE: f32 = 16.;
/// The space between the plot and the words around it.
const GAP: f32 = 8.;
/// About how many steps the axis has.
const STEPS: f64 = 5.;
/// The most places of a number at the axis after its point.
const PLACES: f64 = 12.;
/// The most names that are made for the places under the plot, and the least space between two that show.
const NAMES: usize = 30;
const APART: f32 = 8.;
/// The largest width of a bar, the space between two that touch, and the radius of its end.
const BAR: f32 = 24.;
const CUT: f32 = 2.;
const ROUND: f32 = 4.;
/// The share of its place that a group of bars takes at most.
const GROUP: f32 = 0.8;
/// The width of a line, the opacity of the fill under it, and the radius of the dot at the marked place.
const STROKE: f32 = 2.;
const WASH: f32 = 0.14;
const DOT: f32 = 4.;
/// How far the values at the marked place are from it.
const AWAY: f32 = 12.;
/// The side of a ring of shares, the width of its band, and the space between two shares.
const RING: f32 = 160.;
const BAND: f32 = 30.;

/// What a [`Series`] is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Bars,
    Line,
    Area,
}

/// A row of values in a [`Chart`], with its name. A value that is not finite, such as [`f64::NAN`], is a gap, and so is
/// one past the end.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    name: String,
    values: Vec<f64>,
    mark: Mark,
    color: Option<Color>,
}

impl Series {
    fn new(name: impl Into<String>, values: impl IntoIterator<Item = f64>, mark: Mark) -> Series {
        Series { name: name.into(), values: values.into_iter().collect(), mark, color: None }
    }

    /// A series of bars, for amounts to compare.
    pub fn bars(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series {
        Series::new(name, values, Mark::Bars)
    }

    /// A line through the values, for what changes over time.
    pub fn line(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series {
        Series::new(name, values, Mark::Line)
    }

    /// A line with a light fill under it.
    pub fn area(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series {
        Series::new(name, values, Mark::Area)
    }

    /// Draws the series in `color`, and not in that of its place among the others.
    pub fn color(mut self, color: Color) -> Series {
        self.color = Some(color);
        self
    }
}

/// The part of the axis that a value is drawn over.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    from: f64,
    to: f64,
    /// Whether nothing lies on it, so that its end is round.
    is_last: bool,
}

/// The values at the ends of the axis, and those that get a line.
#[derive(Clone, Debug, Default, PartialEq)]
struct Axis {
    least: f64,
    most: f64,
    ticks: Vec<f64>,
    /// How many digits after its point a step has.
    places: usize,
}

impl Axis {
    /// An axis for values from `least` to `most`. It ends at round numbers, or right at those when `is_fixed`.
    fn new(least: f64, most: f64, is_fixed: bool) -> Axis {
        let (least, most) = if least < most { (least, most) } else { (least.min(0.), most.max(0.)) };
        let (least, most) = if least < most { (least, most) } else { (0., 1.) };
        let rough = (most - least) / STEPS;
        let unit = 10f64.powf(rough.log10().floor());
        let step = [1., 2., 5.].map(|n| n * unit).into_iter().find(|&step| step >= rough * 0.999).unwrap_or(10. * unit);
        // One that is a round number but for the last bits of its division stays that number.
        let (low, high) = (least / step, most / step);
        let (first, last) = if is_fixed {
            ((low - 1e-9).ceil(), (high + 1e-9).floor())
        } else {
            ((low + 1e-9).floor(), (high - 1e-9).ceil())
        };
        if !(step.is_normal() && (first * step).is_finite() && (last * step).is_finite()) {
            return Axis { least, most, ticks: vec![least, most], places: 0 };
        }
        let places = (-step.log10().floor()).clamp(0., PLACES) as usize;
        let count = (last - first).clamp(0., 4. * STEPS) as usize;
        let ticks = (0..=count).map(|i| rounded((first + i as f64) * step, places)).collect();
        if is_fixed {
            return Axis { least, most, ticks, places };
        }
        Axis { least: least.min(first * step), most: most.max(last * step), ticks, places }
    }

    /// How far up `value` is, from 0 to 1. One past an end is at that end.
    fn share(&self, value: f64) -> f32 {
        let room = self.most - self.least;
        // The room between two very large ends is no number, and half of it is.
        let share = if room.is_finite() {
            (value - self.least) / room
        } else {
            (value / 2. - self.least / 2.) / (self.most / 2. - self.least / 2.)
        };
        share.clamp(0., 1.) as f32
    }
}

/// `value` with at most `places` digits after its point, and never a zero below zero.
fn rounded(value: f64, places: usize) -> f64 {
    format!("{value:.places$}").parse().unwrap_or(value) + 0.
}

/// How a value is written.
type Format = Box<dyn Fn(f64) -> String>;

/// What the data of a chart comes to.
#[derive(Clone, Debug, Default, PartialEq)]
struct Plan {
    /// How many places there are side by side.
    count: usize,
    axis: Axis,
    /// Where each value is drawn, by its series and its place.
    spans: Vec<Vec<Option<Span>>>,
    colors: Vec<Color>,
}

/// What the nodes around the plot were made from. A part of which this did not change stays.
#[derive(Clone, Debug, Default, PartialEq)]
struct Words {
    inks: Option<[Color; 2]>,
    size: f32,
    legend: Vec<(String, Color, bool)>,
    ticks: Vec<(f32, String)>,
    names: Vec<String>,
    /// How many places there are, which says where a name is.
    count: usize,
}

/// What the app gave to a chart. It outlives the nodes, which are made anew for each page that the chart comes to.
struct Source {
    theme: Given<Theme>,
    names: Given<Vec<String>>,
    series: Given<Vec<Series>>,
    format: Given<Option<Format>>,
    is_stacked: Cell<bool>,
    range: Cell<Option<(f64, f64)>>,
    /// The nodes that show it.
    shown_by: RefCell<Weak<State>>,
}

struct State {
    source: RefCell<Rc<Source>>,
    plan: Given<Plan>,
    words: RefCell<Words>,
    /// The place whose values show.
    at: Cell<Option<usize>>,
    /// Whether it shows that it has the focus.
    is_focused: Cell<bool>,
    /// The place that a key asked for before that.
    wanted: Cell<Option<usize>>,
    root: Slot,
    legend: Slot,
    ticks: Slot,
    plot: Slot,
    /// What is drawn under the values, the values, and what is drawn over them.
    layers: [Slot; 3],
    /// The values at the marked place.
    tip: Slot,
    under: Slot,
    /// The names that were made, with their places.
    labels: RefCell<Vec<(usize, Slot)>>,
}

/// Bars, lines and areas over one axis. Make one with [`Theme::chart`], say how it looks with [`Chart::stacked`],
/// [`Chart::range`] and [`Chart::format`], and put its [`Chart::el`] on the page. A clone is the same chart.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Series, Theme};
///
/// let sales = [Series::bars("2025", [12., 18., 9.]), Series::line("2026", [14., 17., 21.])];
/// let chart = Theme::light().chart(["Jan", "Feb", "Mar"], sales).format(|v| format!("${v}k"));
/// let page = div().size_full().flex_col().child(chart.el().h(180.).access_label("Sales by month"));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// ui.prepare();
/// chart.set(&mut ui, ["Jan", "Feb"], [Series::bars("2026", [14., 17.])]);
/// ```
#[derive(Clone)]
pub struct Chart(Rc<Source>);

impl Theme {
    /// A chart of `series` over one axis, with `names` under their places from left to right, such as months. The axis
    /// ends at round numbers, and at zero when there are bars or areas. Several series get a legend. The pointer over a
    /// place shows all values there, and so do Left, Right, Home and End while the chart has the focus: a screen reader
    /// says them. It is as wide as its parent and 240 px high unless the app sets a size. Give it an `access_label` with
    /// what it shows. The first eight series have a colour of their own, and later ones share a grey. See [`Chart`].
    pub fn chart(
        &self,
        names: impl IntoIterator<Item = impl Into<String>>,
        series: impl IntoIterator<Item = Series>,
    ) -> Chart {
        Chart(Rc::new(Source {
            theme: Given::new(self.clone()),
            names: Given::new(names.into_iter().map(Into::into).collect()),
            series: Given::new(series.into_iter().collect()),
            format: Given::new(None),
            is_stacked: Cell::new(false),
            range: Cell::new(None),
            shown_by: RefCell::default(),
        }))
    }

    /// A ring cut into `parts`, which are names with their amounts, and beside it a list of them with the share of each.
    /// `format` says how an amount is written. For a few parts of one whole: when they are about as large as each other,
    /// or many, bars in a [`Theme::chart`] say more. An amount that is no positive number takes no part.
    ///
    /// ```
    /// use organza_widgets::Theme;
    ///
    /// let disk = Theme::light().pie_chart([("Photos", 120.), ("Apps", 64.), ("Free", 72.)], |gb| format!("{gb} GB"));
    /// # let _ = disk;
    /// ```
    pub fn pie_chart<'a>(&self, parts: impl IntoIterator<Item = (&'a str, f64)>, format: impl Fn(f64) -> String) -> El {
        let parts: Vec<(&str, f64)> = parts.into_iter().collect();
        let real = |amount: f64| if amount.is_finite() { amount.max(0.) } else { 0. };
        let all: f64 = parts.iter().map(|&(_, amount)| real(amount)).sum();
        let share = |amount: f64| if all > 0. { (real(amount) / all) as f32 } else { 0. };
        let arcs: Vec<(f32, Color)> =
            parts.iter().enumerate().map(|(i, &(_, amount))| (share(amount), self.series_color(i))).collect();
        let small = self.text_size * SMALL;
        let row = |(&(name, amount), &(share, color)): (&(&str, f64), &(f32, Color))| {
            let (amount, percent) = (format(amount), format!("{:.0}%", share * 100.));
            div()
                .role(Role::ListItem)
                .access_label(format!("{name}: {amount}, {percent}"))
                .flex_row()
                .items_center()
                .gap(GAP)
                .child(swatch(color, false))
                .child(text(name).flex_1().min_w_0().truncate().text_size(small).text_color(self.text))
                .child(value(&amount, small, self.muted).pl(GAP))
                .child(value(&percent, small, self.text).font_weight(FONT_SEMIBOLD).min_w(3. * small).text_right())
        };
        let list = div().role(Role::List).flex_col().flex_1().min_w(140.).gap(GAP);
        let list = list.children(parts.iter().zip(&arcs).map(row));
        let empty = self.border;
        let ring = canvas(move |c: &mut Canvas| paint_ring(c, &arcs, empty)).access_hidden().flex_shrink_0().size(RING);
        div().flex_row().flex_wrap().items_center().gap(3. * GAP).disabled_opacity(DISABLED).child(ring).child(list)
    }

    /// The colour of the series at `index`. Next ones are told apart by people who see fewer colours too.
    pub(crate) fn series_color(&self, index: usize) -> Color {
        const LIGHT: [u32; 8] = [0x2563eb, 0xe8590c, 0x0d9488, 0xc08304, 0xc026d3, 0x4d7c0f, 0x7c3aed, 0xdc2626];
        const DARK: [u32; 8] = [0x4a8df8, 0xea6d1f, 0x12a594, 0xc79310, 0xd052e0, 0x6f9f1c, 0x9d7bf5, 0xef5f5f];
        let Color { r, g, b, .. } = self.surface;
        let colors = if r + g + b < 1.5 { DARK } else { LIGHT };
        colors.get(index).map_or(self.muted, |&color| rgb(color))
    }
}

/// The sign of a series in a legend: a stroke for a line, and a small box for what is filled.
fn swatch(color: Color, is_line: bool) -> El {
    let (w, h) = if is_line { (14., 3.) } else { (10., 10.) };
    div().flex_shrink_0().w(w).h(h).rounded(h / 4.).bg(color)
}

fn value(words: &str, size: f32, ink: Color) -> El {
    text(words).flex_shrink_0().whitespace_nowrap().tabular_numbers().text_size(size).text_color(ink)
}

fn paint_ring(c: &mut Canvas, arcs: &[(f32, Color)], empty: Color) {
    let side = c.size.w.min(c.size.h);
    let (band, middle) = (BAND * side / RING, point(c.size.w / 2., c.size.h / 2.));
    let radius = (side - band) / 2.;
    if arcs.iter().all(|&(share, _)| share <= 0.) {
        return c.arc(middle, radius, 0., TAU, band, empty);
    }
    let cut = if arcs.iter().any(|&(share, _)| share >= 1.) { 0. } else { CUT / radius.max(1.) };
    let mut from = 0.;
    for &(share, color) in arcs {
        let sweep = share * TAU;
        // A share that is thinner than the space between two keeps a trace.
        let shown = (sweep - cut).max(sweep / 2.);
        if shown > 0. {
            c.arc(middle, radius, from + (sweep - shown) / 2., shown, band, color);
        }
        from += sweep;
    }
}

impl Chart {
    /// Puts the bars on each other, and the areas on each other, for parts of a whole. Lines stay as they are.
    pub fn stacked(self) -> Chart {
        self.0.is_stacked.set(true);
        self
    }

    /// The values at the ends of the axis, in place of round ones around the data. A value past an end is drawn at it.
    pub fn range(self, range: RangeInclusive<f64>) -> Chart {
        let (least, most) = (*range.start(), *range.end());
        self.0.range.set((least.is_finite() && most.is_finite() && least < most).then_some((least, most)));
        self
    }

    /// Writes a value as `format` says, at the axis and where the values show: with a unit, say, or `2.5M`. Without it a
    /// value has at most two digits more than the steps of the axis.
    pub fn format(self, format: impl Fn(f64) -> String + 'static) -> Chart {
        self.0.format.take(&Given::new(Some(Box::new(format))));
        self
    }

    /// The chart for the page. It has one place there.
    pub fn el(&self) -> El {
        let state = Rc::new(State::new(self.0.clone()));
        self.0.shown_by.replace(Rc::downgrade(&state));
        let shared = Local::of(&state);
        state.count();
        let words = state.words_now();
        let theme = state.theme();
        let of = |paint: fn(&State, &mut Canvas), slot: &Slot| {
            let shared = shared.clone();
            canvas(move |c: &mut Canvas| paint(&shared.get(), c)).slot(slot).absolute().left(0.).top(0.).size_full()
        };
        let [below, marks, above] = &state.layers;
        let tip = div()
            .slot(&state.tip)
            .hidden()
            .ignore_pointer()
            .absolute()
            .top(0.)
            .flex_col()
            .gap(4.)
            .px(10.)
            .py(8.)
            .border(1.)
            .border_color(theme.border)
            .bg(theme.surface)
            .rounded(theme.radius)
            .shadow(Color::BLACK.opacity(0.15), point(0., 2.), 8., 0.);
        let plot = div()
            .slot(&state.plot)
            .relative()
            .flex_1()
            .min_h_0()
            .child(of(State::paint_below, below))
            .child(of(State::paint_marks, marks))
            .child(of(State::paint_above, above))
            .child(tip);
        let ticks = div().slot(&state.ticks).flex_1().flex_col().items_end().children(state.ticks(&words));
        let ticks = div().flex_shrink_0().flex_col().child(ticks).child(div().flex_shrink_0().h(GAP + LINE));
        let sized = shared.clone();
        let under = div()
            .slot(&state.under)
            .relative()
            .flex_shrink_0()
            .h(GAP + LINE)
            // Nothing in it is higher than it is. It tells the names when their room changes.
            .overflow_y_scroll()
            .on_scroll_metrics(move |ui, _, _| sized.get().fit(ui))
            .children(state.labels(&words));
        let main = div().flex_1().min_w_0().flex_col().child(plot).child(under);
        let body = div().flex_1().min_h_0().flex_row().gap(GAP).pt(LINE / 2.).child(ticks).child(main);
        let legend = div().slot(&state.legend).flex_shrink_0().flex_row().flex_wrap().gap(2. * GAP);
        let legend = legend.when(words.legend.is_empty(), El::hidden).children(state.legend(&words));
        state.words.replace(words);
        let (moved, left, pressed, keys, focused) =
            (shared.clone(), shared.clone(), shared.clone(), shared.clone(), shared.clone());
        div()
            .local(&shared)
            .keep_children()
            .slot(&state.root)
            .role(Role::Image)
            .focusable()
            .focus_ring(theme.focus, 2., 2.)
            .flex_col()
            .w_full()
            .min_w_0()
            .h(HEIGHT)
            .disabled_opacity(DISABLED)
            .on_move(move |ui, _, _| {
                if !ui.pointer_is_finger() {
                    moved.get().point(ui);
                }
            })
            .on_hover(move |ui, _, on| {
                // A finger that is gone leaves the values that it asked for.
                if !on && !ui.pointer_is_finger() {
                    left.get().mark(ui, None);
                }
            })
            // A finger may only scroll the page from here. A tap shows the values, and a second one puts them away.
            .on_any_press(move |ui, _, _| {
                if ui.pointer_is_finger() {
                    let (chart, before) = (pressed.get(), pressed.get().at.get());
                    chart.point(ui);
                    if chart.at.get() == before {
                        chart.mark(ui, None);
                    }
                }
            })
            .on_focus_visible(move |ui, _, on| {
                let chart = focused.get();
                chart.is_focused.set(on);
                let last = chart.plan.get().count.checked_sub(1);
                let wanted = chart.wanted.take().map(|at| at.min(last.unwrap_or(0)));
                chart.mark(ui, wanted.or(chart.at.get()).or(last).filter(|_| on && last.is_some()));
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .child(legend.pb(GAP))
            .child(body)
    }

    /// Shows other data. What did not change stays, so a chart of values that come all the time costs little more than
    /// the drawing of its lines. The place whose values show stays by its number.
    pub fn set(
        &self,
        ui: &mut Ui,
        names: impl IntoIterator<Item = impl Into<String>>,
        series: impl IntoIterator<Item = Series>,
    ) {
        self.0.names.take(&Given::new(names.into_iter().map(Into::into).collect()));
        self.0.series.take(&Given::new(series.into_iter().collect()));
        let page = self.0.shown_by.borrow().upgrade();
        if let Some(page) = page {
            page.renew(ui);
        }
    }
}

/// How high the value with `share` is drawn in a plot `h` high, from its top.
fn y(share: f32, h: f32) -> f32 {
    (h - 1.) * (1. - share)
}

/// A dot of `radius` around `p`.
fn dot(c: &mut Canvas, p: Point, radius: f32, color: Color) {
    let square = Rect::new(p.x - radius, p.y - radius, 2. * radius, 2. * radius);
    c.rounded_rect(square, Corners::all(radius), color);
}

impl State {
    fn new(source: Rc<Source>) -> State {
        State {
            source: RefCell::new(source),
            plan: Given::new(Plan::default()),
            words: RefCell::default(),
            at: Cell::new(None),
            is_focused: Cell::new(false),
            wanted: Cell::new(None),
            root: Slot::default(),
            legend: Slot::default(),
            ticks: Slot::default(),
            plot: Slot::default(),
            layers: Default::default(),
            tip: Slot::default(),
            under: Slot::default(),
            labels: RefCell::default(),
        }
    }

    fn source(&self) -> Rc<Source> {
        self.source.borrow().clone()
    }

    fn theme(&self) -> Rc<Theme> {
        self.source().theme.get()
    }

    fn series(&self) -> Rc<Vec<Series>> {
        self.source().series.get()
    }

    /// Works out where the values are drawn.
    fn count(&self) {
        let (source, theme, series) = (self.source(), self.theme(), self.series());
        let count = series.iter().map(|series| series.values.len()).fold(source.names.get().len(), usize::max);
        // What the bars and the areas have come to, up and down.
        let mut sums = [vec![[0.; 2]; count], vec![[0.; 2]; count]];
        let mut spans: Vec<Vec<Option<Span>>> = Vec::with_capacity(series.len());
        for series in series.iter() {
            let is_stacked = source.is_stacked.get() && series.mark != Mark::Line;
            let span = |i: usize| {
                let to = series.values.get(i).copied().filter(|value| value.is_finite())?;
                if !is_stacked {
                    return Some(Span { from: 0., to, is_last: true });
                }
                let sum = &mut sums[usize::from(series.mark == Mark::Area)][i][usize::from(to < 0.)];
                let from = std::mem::replace(sum, *sum + to);
                Some(Span { from, to: *sum, is_last: true }).filter(|span| span.to.is_finite())
            };
            spans.push((0..count).map(span).collect());
        }
        let bars = |i: &usize| series[*i].mark == Mark::Bars;
        if source.is_stacked.get() {
            let mut is_covered = vec![[false; 2]; count];
            for i in (0..series.len()).rev().filter(bars) {
                for (span, is_covered) in spans[i].iter_mut().zip(&mut is_covered) {
                    if let Some(span) = span.as_mut().filter(|span| span.from != span.to) {
                        let side = &mut is_covered[usize::from(span.to < span.from)];
                        span.is_last = !std::mem::replace(side, true);
                    }
                }
            }
        }
        let axis = match source.range.get() {
            Some((least, most)) => Axis::new(least, most, true),
            None => {
                let has_base = series.iter().any(|series| series.mark != Mark::Line);
                let start = if has_base { (0., 0.) } else { (f64::INFINITY, f64::NEG_INFINITY) };
                let ends = spans.iter().flatten().flatten().map(|span| span.to);
                let (least, most) = ends.fold(start, |(least, most), to| (to.min(least), to.max(most)));
                if least <= most { Axis::new(least, most, false) } else { Axis::new(0., 1., false) }
            }
        };
        let color = |(i, series): (usize, &Series)| series.color.unwrap_or_else(|| theme.series_color(i));
        let colors = series.iter().enumerate().map(color).collect();
        self.plan.take(&Given::new(Plan { count, axis, spans, colors }));
    }

    /// How a value is written.
    fn say(&self, value: f64) -> String {
        match &*self.source().format.get() {
            Some(format) => format(value),
            None => rounded(value, self.plan.get().axis.places + 2).to_string(),
        }
    }

    /// The words around the plot, as the data asks for them.
    fn words_now(&self) -> Words {
        let (theme, plan, series) = (self.theme(), self.plan.get(), self.series());
        let entry = |(series, &color): (&Series, &Color)| (series.name.clone(), color, series.mark == Mark::Line);
        let is_needed = series.len() > 1;
        Words {
            inks: Some([theme.text, theme.muted]),
            size: theme.text_size * SMALL,
            legend: series.iter().zip(&plan.colors).filter(|_| is_needed).map(entry).collect(),
            ticks: plan.axis.ticks.iter().map(|&tick| (plan.axis.share(tick), self.say(tick))).collect(),
            names: (*self.source().names.get()).clone(),
            count: plan.count,
        }
    }

    fn legend(&self, words: &Words) -> Vec<El> {
        let ink = self.theme().muted;
        let entry = |(name, color, is_line): &(String, Color, bool)| {
            let name = text(&**name).truncate().min_w_0().text_size(words.size).line_height(LINE).text_color(ink);
            div().flex_row().items_center().min_w_0().gap(6.).child(swatch(*color, *is_line)).child(name)
        };
        words.legend.iter().map(entry).collect()
    }

    /// The values beside the plot, each in the middle of its line.
    fn ticks(&self, words: &Words) -> Vec<El> {
        let ink = self.theme().muted;
        let tick = |(share, tick): &(f32, String)| {
            let up = LengthPercentageAuto::Percent(1. - share);
            let words = value(tick, words.size, ink).line_height(LINE);
            div()
                .relative()
                .flex_shrink_0()
                .h(0.)
                .flex_row()
                .items_center()
                .style(move |s| s.inset.top = up)
                .child(words)
        };
        words.ticks.iter().map(tick).collect()
    }

    /// The names under the plot. When there are very many, only some are made.
    fn labels(&self, words: &Words) -> Vec<El> {
        let (ink, count) = (self.theme().muted, self.plan.get().count.max(1));
        let step = words.names.len().div_ceil(NAMES).max(1);
        let made = words.names.iter().enumerate().step_by(step).map(|(place, _)| (place, Slot::default()));
        let made: Vec<(usize, Slot)> = made.collect();
        let label = |(place, slot): &(usize, Slot)| {
            let left = LengthPercentageAuto::Percent((*place as f32 + 0.5) / count as f32);
            let name = value(&words.names[*place], words.size, ink).slot(slot).line_height(LINE).opacity(0.);
            div().absolute().top(GAP).w(0.).flex_row().justify_center().style(move |s| s.inset.left = left).child(name)
        };
        let labels = made.iter().map(label).collect();
        self.labels.replace(made);
        labels
    }

    /// Shows as many names as there is room for, and keeps the ones at the ends inside.
    fn fit(&self, ui: &mut Ui) {
        ui.layout();
        let labels = self.labels.borrow();
        let Some(room) = self.under.get().and_then(|id| ui.layout_size(id)).map(|size| size.w) else { return };
        let width = |slot: &Slot| slot.get().and_then(|id| ui.layout_size(id)).map_or(0., |size| size.w);
        let count = self.plan.get().count.max(1) as f32;
        // Where each would begin, where it begins, and where it ends.
        let spans = labels.iter().map(|(place, slot)| {
            let width = width(slot);
            let start = (*place as f32 + 0.5) / count * room - width / 2.;
            let inside = start.min(room - width).max(0.);
            [start, inside, inside + width]
        });
        let spans: Vec<[f32; 3]> = spans.collect();
        let fits = |every: usize| {
            let shown: Vec<_> = spans.iter().step_by(every).collect();
            shown.windows(2).all(|pair| pair[1][1] - pair[0][2] >= APART)
        };
        let every = (1..labels.len()).find(|&every| fits(every)).unwrap_or(NAMES);
        for (i, ((_, slot), [start, inside, _])) in labels.iter().zip(spans).enumerate() {
            let Some(id) = slot.get() else { continue };
            let shift = inside - start;
            ui.set_paint(id, |p| {
                p.opacity = if i % every == 0 { 1. } else { 0. };
                p.transform.translate = point(shift, 0.);
            });
        }
    }

    /// Shows the data as it is now.
    fn renew(&self, ui: &mut Ui) {
        self.count();
        let words = self.words_now();
        let before = self.words.replace(words.clone());
        let is_anew = before.inks != words.inks || before.size != words.size;
        let put = |ui: &mut Ui, slot: &Slot, els: Vec<El>| {
            if let Some(id) = slot.get() {
                ui.clear_children(id);
                els.into_iter().for_each(|el| _ = ui.append(id, el));
            }
        };
        if is_anew || before.legend != words.legend {
            put(ui, &self.legend, self.legend(&words));
            if let Some(id) = self.legend.get() {
                let display = if words.legend.is_empty() { Display::None } else { Display::Flex };
                ui.set_style(id, |s| s.display = display);
            }
        }
        if is_anew || before.ticks != words.ticks {
            put(ui, &self.ticks, self.ticks(&words));
        }
        if is_anew || before.names != words.names || before.count != words.count {
            put(ui, &self.under, self.labels(&words));
            self.fit(ui);
        }
        self.layers[1].get().into_iter().for_each(|id| ui.repaint(id));
        let count = self.plan.get().count;
        self.at.set(self.at.get().filter(|&at| at < count));
        self.show(ui);
    }

    /// Marks the place under the pointer.
    fn point(&self, ui: &mut Ui) {
        let Some(plot) = self.plot.get().and_then(|id| ui.drawn_bounds(id)) else { return };
        let count = self.plan.get().count;
        let at = ui.pointer().filter(|_| plot.w > 0. && count > 0).map(|p| {
            // To the left of the plot, over the values of the axis, is its first place.
            ((p.x - plot.x) / plot.w * count as f32).max(0.) as usize
        });
        self.mark(ui, at.map(|at| at.min(count - 1)));
    }

    /// Shows the values at the place `at`, or none.
    fn mark(&self, ui: &mut Ui, at: Option<usize>) {
        if self.at.replace(at) != at {
            self.show(ui);
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let Some(last) = self.plan.get().count.checked_sub(1) else { return false };
        if key.modifiers() != Default::default() {
            return false;
        }
        let at = self.at.get();
        let to = match key.name.as_str() {
            "right" => at.map_or(0, |at| (at + 1).min(last)),
            "left" => at.map_or(last, |at| at.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            "escape" if at.is_some() => {
                self.mark(ui, None);
                return true;
            }
            _ => return false,
        };
        if self.is_focused.get() {
            self.mark(ui, Some(to));
        } else if let Some(root) = self.root.get() {
            // After a press it has the focus and does not show it. The values go when the focus that shows goes.
            self.wanted.set(Some(to));
            ui.focus_visible(root);
        }
        true
    }

    /// The name of a place, and the values there with their series.
    fn values(&self, at: usize) -> (String, Vec<(usize, String)>) {
        let series = self.series();
        let value = |(i, series): (usize, &Series)| {
            series.values.get(at).filter(|value| value.is_finite()).map(|&value| (i, self.say(value)))
        };
        (
            self.source().names.get().get(at).cloned().unwrap_or_default(),
            series.iter().enumerate().filter_map(value).collect(),
        )
    }

    /// Shows the values at the marked place beside it, or puts them away.
    fn show(&self, ui: &mut Ui) {
        for layer in [&self.layers[0], &self.layers[2]] {
            layer.get().into_iter().for_each(|id| ui.repaint(id));
        }
        let (theme, plan, series) = (self.theme(), self.plan.get(), self.series());
        let shown = self.at.get().map(|at| (at, self.values(at)));
        if let Some(root) = self.root.get() {
            let words = shown.as_ref().map_or(AccessValue::None, |(_, (name, values))| {
                let value = |(i, value): &(usize, String)| match &*series[*i].name {
                    "" => value.clone(),
                    name => format!("{name} {value}"),
                };
                let values = values.iter().map(value).collect::<Vec<_>>().join(", ");
                AccessValue::Text(
                    [&**name, &*values].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(": "),
                )
            });
            ui.set_access(root, |a| a.value = words);
        }
        let Some(tip) = self.tip.get() else { return };
        ui.clear_children(tip);
        ui.set_paint(tip, |p| {
            (p.bg, p.border_color, p.radius) = (theme.surface, theme.border, Corners::all(theme.radius));
        });
        let (near, auto) = (LengthPercentageAuto::Length, LengthPercentageAuto::Auto);
        // Without a name and values there is nothing to say.
        let shown = shown.filter(|(_, (name, values))| !name.is_empty() || !values.is_empty());
        let Some((at, (name, values))) = shown else {
            return ui.set_style(tip, |s| (s.display, s.inset.left, s.inset.right) = (Display::None, auto, auto));
        };
        let small = theme.text_size * SMALL;
        if !name.is_empty() {
            ui.append(tip, value(&name, small, theme.text).font_weight(FONT_SEMIBOLD));
        }
        for (i, words) in values {
            let row = div()
                .flex_row()
                .items_center()
                .gap(6.)
                .child(swatch(plan.colors[i], true))
                .child(value(&series[i].name, small, theme.muted).flex_1().pr(GAP))
                .child(value(&words, small, theme.text));
            ui.append(tip, row);
        }
        let room = self.plot.get().and_then(|id| ui.layout_size(id)).map_or(0., |size| size.w);
        let x = (at as f32 + 0.5) / plan.count.max(1) as f32 * room;
        let [left, right] = if x > room / 2. { [auto, near(room - x + AWAY)] } else { [near(x + AWAY), auto] };
        ui.set_style(tip, |s| (s.display, s.inset.left, s.inset.right) = (Display::Flex, left, right));
    }

    /// The middle of a place, and the width of one.
    fn place(&self, at: usize, w: f32) -> (f32, f32) {
        let width = w / self.plan.get().count.max(1) as f32;
        ((at as f32 + 0.5) * width, width)
    }

    /// The lines of the axis, and the mark at a place.
    fn paint_below(&self, c: &mut Canvas) {
        let (theme, plan, size) = (self.theme(), self.plan.get(), c.size);
        if let Some(at) = self.at.get() {
            let (x, width) = self.place(at, size.w);
            if self.series().iter().any(|series| series.mark == Mark::Bars) {
                c.rect(Rect::new(x - width / 2., 0., width, size.h), theme.hover);
            } else {
                c.rect(Rect::new(x.round(), 0., 1., size.h), theme.muted.opacity(0.6));
            }
        }
        for &tick in &plan.axis.ticks {
            // What bars stand on is the strongest.
            let is_base = tick == 0. || tick == plan.axis.least && tick > 0.;
            let color = if is_base { theme.border } else { theme.border.opacity(0.45) };
            c.rect(Rect::new(0., y(plan.axis.share(tick), size.h).round(), size.w, 1.), color);
        }
    }

    fn paint_marks(&self, c: &mut Canvas) {
        let series = self.series();
        for (i, _) in series.iter().enumerate().filter(|(_, series)| series.mark == Mark::Area) {
            self.paint_area(c, i);
        }
        self.paint_bars(c);
        for (i, _) in series.iter().enumerate().filter(|(_, series)| series.mark != Mark::Bars) {
            self.paint_line(c, i);
        }
    }

    fn paint_bars(&self, c: &mut Canvas) {
        let (plan, series, size) = (self.plan.get(), self.series(), c.size);
        let is_stacked = self.source().is_stacked.get();
        let bars: Vec<usize> = (0..series.len()).filter(|&i| series[i].mark == Mark::Bars).collect();
        let beside = if is_stacked { 1 } else { bars.len() }.max(1) as f32;
        let room = size.w / plan.count.max(1) as f32 * GROUP;
        // Very thin ones touch, or there would be only the space between them.
        let cut = if room / beside > 2. * CUT { CUT } else { 0. };
        let width = ((room - cut * (beside - 1.)) / beside).min(BAR);
        let width = if width >= ROUND { width.floor() } else { width };
        for (n, &i) in bars.iter().enumerate() {
            let column = if is_stacked { 0. } else { n as f32 };
            for (at, span) in plan.spans[i].iter().enumerate() {
                let Some(span) = span.filter(|span| span.from != span.to) else { continue };
                let left = self.place(at, size.w).0 - (beside * (width + cut) - cut) / 2. + column * (width + cut);
                let left = if width >= ROUND { left.round() } else { left };
                let [from, to] = [span.from, span.to].map(|value| y(plan.axis.share(value), size.h));
                // One that lies on another leaves a line of the page between them.
                let from = if span.from == 0. { from } else { from + (to - from).clamp(-CUT, CUT) };
                let round = if span.is_last { ROUND.min(width / 2.).min((to - from).abs()) } else { 0. };
                let radii = if to < from {
                    Corners { tl: round, tr: round, ..Corners::default() }
                } else {
                    Corners { bl: round, br: round, ..Corners::default() }
                };
                c.rounded_rect(Rect::new(left, from.min(to), width, (to - from).abs()), radii, plan.colors[i]);
            }
        }
    }

    /// The point of a value, and the one that it stands on.
    fn ends(&self, series: usize, at: usize, size: organza::Size) -> Option<[Point; 2]> {
        let plan = self.plan.get();
        let span = plan.spans[series][at]?;
        let x = self.place(at, size.w).0;
        Some([span.to, span.from].map(|value| point(x, y(plan.axis.share(value), size.h))))
    }

    fn paint_area(&self, c: &mut Canvas, series: usize) {
        let plan = self.plan.get();
        let color = plan.colors[series].opacity(WASH);
        for at in 1..plan.count {
            let (Some([a, a0]), Some([b, b0])) = (self.ends(series, at - 1, c.size), self.ends(series, at, c.size))
            else {
                continue;
            };
            let (first, second) = (a0.y - a.y, b0.y - b.y);
            if first * second >= 0. {
                c.quad([a, b, b0, a0], color);
                continue;
            }
            // The line goes through what it stands on.
            let share = first / (first - second);
            let between = |from: f32, to: f32| from + (to - from) * share;
            let cross = point(between(a.x, b.x), between(a.y, b.y));
            c.triangle(a, cross, a0, color);
            c.triangle(cross, b, b0, color);
        }
    }

    fn paint_line(&self, c: &mut Canvas, series: usize) {
        let plan = self.plan.get();
        let mut before: Option<Point> = None;
        for at in 0..plan.count {
            let now = self.ends(series, at, c.size).map(|[end, _]| end);
            match (before, now) {
                (Some(from), Some(to)) => c.line(from, to, STROKE, plan.colors[series]),
                // A value with a gap on both sides has no line.
                (None, Some(p)) if at + 1 == plan.count || plan.spans[series][at + 1].is_none() => {
                    dot(c, p, DOT - 1., plan.colors[series]);
                }
                _ => {}
            }
            before = now;
        }
    }

    /// The dots on the lines at the marked place.
    fn paint_above(&self, c: &mut Canvas) {
        let Some(at) = self.at.get() else { return };
        let (theme, plan, series) = (self.theme(), self.plan.get(), self.series());
        for i in (0..series.len()).filter(|&i| series[i].mark != Mark::Bars) {
            if let Some([p, _]) = self.ends(i, at, c.size) {
                dot(c, p, DOT + CUT, theme.surface);
                dot(c, p, DOT, plan.colors[i]);
            }
        }
    }
}

impl Lasting for State {
    fn fits(&self, _: &Self) -> bool {
        true
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let source = next.source();
        source.shown_by.replace(Rc::downgrade(self));
        let before = self.source.replace(source.clone());
        // The same chart has shown its changes already.
        if !Rc::ptr_eq(&before, &source) {
            self.renew(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::{Event, NodeId, Size, View};

    use super::*;
    use crate::test_support::*;

    fn chart(series: impl IntoIterator<Item = Series>) -> Chart {
        Theme::light().chart(["Mon", "Tue", "Wed", "Thu"], series)
    }

    /// The nodes of `chart`.
    fn page(chart: &Chart) -> Rc<State> {
        chart.0.shown_by.borrow().upgrade().expect("on the page")
    }

    /// A window with `chart`, and its plot.
    fn shown(chart: &Chart) -> (Ui, NodeId) {
        let ui = ui_with(chart.el());
        let plot = page(chart).plot.get().expect("on the page");
        (ui, plot)
    }

    /// What a screen reader says of the chart.
    fn said(ui: &Ui) -> String {
        match &ui.access_tree()[0].value {
            AccessValue::Text(words) => words.clone(),
            other => format!("{other:?}"),
        }
    }

    /// Puts the pointer in the middle of a place.
    fn point_at(ui: &mut Ui, plot: NodeId, place: f32, of: f32) {
        let b = ui.bounds(plot).unwrap();
        move_to(ui, point(b.x + (place + 0.5) / of * b.w, b.center().y));
    }

    fn texts(ui: &Ui, id: NodeId, into: &mut Vec<String>) {
        into.extend(ui.text(id).map(|words| words.to_string()));
        ui.children(id).iter().for_each(|&child| texts(ui, child, into));
    }

    fn words_in(ui: &Ui, slot: &Slot) -> Vec<String> {
        let mut words = Vec::new();
        texts(ui, slot.get().unwrap(), &mut words);
        words
    }

    #[test]
    fn the_axis_ends_at_round_numbers_around_the_values() {
        let axis = |least, most| {
            let axis = Axis::new(least, most, false);
            (axis.least, axis.most, axis.ticks)
        };
        assert_eq!(axis(0., 34.), (0., 40., vec![0., 10., 20., 30., 40.]));
        assert_eq!(axis(-11., 14.), (-15., 15., vec![-15., -10., -5., 0., 5., 10., 15.]));
        assert_eq!(axis(0.1, 0.3).2, [0.1, 0.15, 0.2, 0.25, 0.3]);
        assert_eq!(axis(96., 104.).2, [96., 98., 100., 102., 104.]);
        // One value, and none but zero.
        assert_eq!(axis(7., 7.), (0., 8., vec![0., 2., 4., 6., 8.]));
        assert_eq!(axis(0., 0.), (0., 1., vec![0., 0.2, 0.4, 0.6, 0.8, 1.]));
    }

    #[test]
    fn an_axis_of_any_numbers_holds_them_and_has_few_steps() {
        let ends = [0., 1e-300, 5e-324, 1e-9, 1., 1. + 1e-15, 1e15, 1e15 + 1., 1e300, f64::MAX];
        let ends: Vec<f64> = ends.iter().flat_map(|&end| [end, -end]).collect();
        for &a in &ends {
            for &b in &ends {
                let (least, most) = (f64::min(a, b), f64::max(a, b));
                for is_fixed in [false, true] {
                    let axis = Axis::new(least, most, is_fixed);
                    let holds = axis.least <= least && axis.most >= most && axis.least < axis.most;
                    assert!(holds, "{least} to {most}: {axis:?}");
                    assert!((1..=21).contains(&axis.ticks.len()), "{least} to {most}: {axis:?}");
                    let shares = [axis.share(least), axis.share(most)];
                    assert!(shares.iter().all(|share| (0. ..=1.).contains(share)), "{least} to {most}: {shares:?}");
                }
            }
        }
    }

    #[test]
    fn bars_and_areas_stand_on_zero_and_lines_fill_the_room() {
        let ends = |series| {
            let chart = State::new(chart([series]).0);
            chart.count();
            let plan = chart.plan.get();
            (plan.axis.least, plan.axis.most)
        };
        assert_eq!(ends(Series::bars("", [96., 104.])), (0., 150.));
        assert_eq!(ends(Series::area("", [96., 104.])), (0., 150.));
        assert_eq!(ends(Series::line("", [96., 104.])), (96., 104.));
        assert_eq!(ends(Series::line("", [f64::NAN, f64::INFINITY])), (0., 1.));
    }

    #[test]
    fn stacked_values_go_up_and_down_from_zero_and_only_the_last_is_round() {
        let series = [
            Series::bars("a", [3., -1., 2.]),
            Series::line("b", [9., 9., 9.]),
            Series::bars("c", [2., -4., 0.]),
            Series::bars("d", [f64::NAN, 5.]),
        ];
        let chart = State::new(chart(series).stacked().0);
        chart.count();
        let span = |from, to, is_last| Some(Span { from, to, is_last });
        let plan = chart.plan.get();
        assert_eq!(plan.spans[0], [span(0., 3., false), span(0., -1., false), span(0., 2., true), None]);
        assert_eq!(plan.spans[1][0], span(0., 9., true));
        assert_eq!(plan.spans[2], [span(3., 5., true), span(-1., -5., true), span(2., 2., true), None]);
        assert_eq!(plan.spans[3], [None, span(0., 5., true), None, None]);
        assert_eq!((plan.axis.least, plan.axis.most), (-5., 10.));
    }

    #[test]
    fn the_pointer_shows_the_values_of_its_place_until_it_leaves() {
        let chart = chart([Series::bars("In", [1., 2., f64::NAN, 4.]), Series::line("Out", [5., 6.5, 7., 8.])]);
        let (mut ui, plot) = shown(&chart);
        let tip = page(&chart).tip.get().unwrap();
        assert_eq!((said(&ui).as_str(), ui.layout_size(tip).unwrap().h), ("None", 0.));
        point_at(&mut ui, plot, 1., 4.);
        assert_eq!(said(&ui), "Tue: In 2, Out 6.5");
        assert_eq!(words_in(&ui, &page(&chart).tip), ["Tue", "In", "2", "Out", "6.5"]);
        let (b, p) = (ui.bounds(tip).unwrap(), ui.bounds(plot).unwrap());
        assert_eq!(b.x, p.x + p.w * 1.5 / 4. + AWAY, "it is to the right of its place");
        // Its other side is the free one past the middle, and a gap is not told.
        point_at(&mut ui, plot, 2., 4.);
        assert_eq!(said(&ui), "Wed: Out 7");
        let b = ui.bounds(tip).unwrap();
        assert!((b.x + b.w - (p.x + p.w * 2.5 / 4. - AWAY)).abs() < 0.01, "it is to the left of its place");
        ui.dispatch(Event::MouseExit);
        ui.prepare();
        assert_eq!((said(&ui).as_str(), ui.layout_size(tip).unwrap().h), ("None", 0.));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_tap_shows_the_values_and_a_second_one_puts_them_away() {
        let chart = chart([Series::bars("In", [1., 2., 3., 4.])]);
        let (mut ui, plot) = shown(&chart);
        let at = centre(&ui, plot);
        ui.set_pointer_is_finger(true);
        for want in ["Wed: In 3", "None"] {
            // As the shell does: the finger comes, goes up, and is gone.
            ui.dispatch(Event::MouseMove { pos: at });
            click(&mut ui, at);
            ui.dispatch(Event::MouseExit);
            ui.prepare();
            assert_eq!(said(&ui), want);
        }
        ui.dispatch(Event::MouseMove { pos: at });
        ui.dispatch(Event::MouseExit);
        assert_eq!(said(&ui), "None", "a finger that scrolls shows nothing");
    }

    #[test]
    fn the_arrows_go_through_the_places_while_the_chart_has_the_focus() {
        let chart = chart([Series::line("", [1., 2., 3., 4.])]);
        let (mut ui, _) = shown(&chart);
        tab(&mut ui);
        assert_eq!(said(&ui), "Thu: 4", "it starts at the last one");
        for (name, want) in [("left", "Wed: 3"), ("home", "Mon: 1"), ("left", "Mon: 1"), ("right", "Tue: 2")] {
            assert!(key(&mut ui, name));
            assert_eq!(said(&ui), want, "{name}");
        }
        assert!(!key(&mut ui, "up"), "it is for the page");
        assert!(key(&mut ui, "end") && key(&mut ui, "escape"));
        assert_eq!((said(&ui).as_str(), ui.focused().is_some()), ("None", true));
        key(&mut ui, "left");
        ui.blur();
        ui.prepare();
        assert_eq!(said(&ui), "None", "the values go with the focus");
    }

    #[test]
    fn a_chart_of_no_values_draws_an_axis_and_takes_no_key() {
        for series in [vec![], vec![Series::bars("", [])], vec![Series::line("", [])]] {
            let chart = Theme::light().chart([""; 0], series);
            let (mut ui, plot) = shown(&chart);
            assert_eq!(words_in(&ui, &page(&chart).ticks).len(), 6);
            point_at(&mut ui, plot, 0., 1.);
            tab(&mut ui);
            assert!(!key(&mut ui, "right"));
            assert_eq!(said(&ui), "None");
        }
    }

    #[test]
    fn only_as_many_names_show_as_there_is_room_for_and_those_at_the_ends_stay_inside() {
        let names: Vec<String> = (0..100).map(|i| format!("Place {i}")).collect();
        let chart = Theme::light().chart(names, [Series::line("", (0..100).map(f64::from))]);
        let (mut ui, _) = shown(&chart);
        let look = |ui: &Ui| {
            let page = page(&chart);
            let labels = page.labels.borrow();
            let seen = labels.iter().filter(|(_, slot)| ui.paint(slot.get().unwrap()).unwrap().opacity > 0.);
            seen.map(|(_, slot)| ui.drawn_bounds(slot.get().unwrap()).unwrap()).collect::<Vec<Rect>>()
        };
        assert_eq!(page(&chart).labels.borrow().len(), 25);
        let (wide, room) = (look(&ui), ui.bounds(page(&chart).under.get().unwrap()).unwrap());
        assert!(wide.len() > 2 && wide.windows(2).all(|pair| pair[1].x - (pair[0].x + pair[0].w) >= APART));
        assert!(wide.iter().all(|b| b.x >= room.x && b.x + b.w <= room.x + room.w));
        ui.set_viewport(Size { w: 200., h: 300. }, 1.);
        ui.prepare();
        assert!(look(&ui).len() < wide.len(), "a narrow chart shows fewer");
    }

    #[test]
    fn other_data_keeps_the_nodes_of_what_did_not_change() {
        let chart = chart([Series::line("", [1., 2., 3., 4.])]);
        let (mut ui, plot) = shown(&chart);
        point_at(&mut ui, plot, 3., 4.);
        let page = page(&chart);
        let nodes = |ui: &Ui| [&page.ticks, &page.under].map(|slot| ui.children(slot.get().unwrap()).to_vec());
        let before = nodes(&ui);
        chart.set(&mut ui, ["Mon", "Tue", "Wed", "Thu"], [Series::line("", [1., 3., 2., 3.9])]);
        ui.prepare();
        assert_eq!((nodes(&ui), said(&ui).as_str()), (before.clone(), "Thu: 3.9"));
        chart.set(&mut ui, ["Mon"], [Series::bars("In", [50.]), Series::bars("Out", [70.])]);
        ui.prepare();
        assert_ne!(nodes(&ui), before);
        assert_eq!(said(&ui), "None", "its place is gone");
        assert_eq!(words_in(&ui, &page.legend), ["In", "Out"]);
        assert_eq!(words_in(&ui, &page.under), ["Mon"]);
    }

    #[test]
    fn a_name_stays_under_its_place_when_only_the_number_of_places_changes() {
        let chart = chart([Series::bars("", [1., 2., 3., 4.])]);
        let (mut ui, plot) = shown(&chart);
        chart.set(&mut ui, ["Mon", "Tue", "Wed", "Thu"], [Series::bars("", [1.; 8])]);
        ui.prepare();
        let label = page(&chart).labels.borrow()[3].1.get().unwrap();
        let p = ui.bounds(plot).unwrap();
        assert!((ui.drawn_bounds(label).unwrap().center().x - (p.x + p.w * 3.5 / 8.)).abs() < 0.01);
    }

    /// A page that shows one of `charts`, which the app keeps, and the view of its number.
    fn one_of(charts: [Chart; 2]) -> (Ui, View<usize>) {
        let view = View::new(0, move |at: &usize, _: &View<usize>| div().size_full().child(charts[*at].el()));
        (ui_with(div().size_full().child(view.el())), view)
    }

    #[test]
    fn of_two_charts_that_take_turns_in_one_place_each_shows_its_own_data() {
        let charts = ["Ada", "Bob"].map(|name| Theme::light().chart([name], [Series::bars("", [1.])]));
        let [ada, bob] = charts.clone();
        let (mut ui, view) = one_of(charts);
        let names = |ui: &Ui, chart: &Chart| words_in(ui, &page(chart).under);
        for (at, chart, name) in [(1, &bob, "Bob"), (0, &ada, "Ada"), (1, &bob, "Bob")] {
            view.update(&mut ui, |now| *now = at);
            ui.prepare();
            assert_eq!(names(&ui, chart), [name]);
        }
        // Each hears of its own changes alone, also the one that is not on the page.
        bob.set(&mut ui, ["Bea"], [Series::bars("", [2.])]);
        ada.set(&mut ui, ["Amy"], [Series::bars("", [3.])]);
        ui.prepare();
        assert_eq!(names(&ui, &bob), ["Bea"]);
        view.update(&mut ui, |now| *now = 0);
        ui.prepare();
        assert_eq!(names(&ui, &ada), ["Amy"]);
    }

    #[test]
    fn a_kept_chart_that_is_drawn_again_still_fits_its_names_and_may_leave_and_come_back() {
        let chart = Theme::light().chart((0..20).map(|i| format!("Place {i}")), [Series::bars("", [1.; 20])]);
        let count = |ui: &Ui| {
            let page = page(&chart);
            let labels = page.labels.borrow();
            labels.iter().filter(|(_, slot)| ui.paint(slot.get().unwrap()).unwrap().opacity > 0.).count()
        };
        let (mut ui, view) = one_of([chart.clone(), chart.clone()]);
        let wide = count(&ui);
        view.update(&mut ui, |now| *now = 1);
        ui.set_viewport(Size { w: 160., h: 300. }, 1.);
        ui.prepare();
        let narrow = count(&ui);
        assert!(narrow > 0 && narrow < wide, "{narrow} of {wide}");
        let root = widget(&ui);
        ui.clear_children(root);
        ui.append(root, chart.el());
        ui.prepare();
        assert_eq!(count(&ui), narrow);
    }

    #[test]
    fn a_value_is_written_as_the_app_says_or_with_few_digits() {
        let said_of = |chart: Chart| {
            let (mut ui, plot) = shown(&chart);
            point_at(&mut ui, plot, 0., 4.);
            (said(&ui), words_in(&ui, &page(&chart).ticks).pop().unwrap())
        };
        let series = || [Series::line("", [51.92800020149668, 0., 100., -0.0001])];
        assert_eq!(said_of(chart(series())), ("Mon: 51.93".into(), "100".into()));
        assert_eq!(said_of(chart(series()).format(|v| format!("${v:.0}"))), ("Mon: $52".into(), "$100".into()));
        let below = chart([Series::line("", [-0.0001, 9.])]);
        assert_eq!(said_of(below).0, "Mon: 0", "it is no zero below zero");
    }

    #[test]
    fn a_value_past_the_end_of_a_given_range_is_drawn_at_it() {
        let chart = chart([Series::bars("", [150., 50., -9., 0.])]).range(0. ..=100.);
        let (ui, plot) = shown(&chart);
        let size = ui.layout_size(plot).unwrap();
        let top = |at| page(&chart).ends(0, at, size).unwrap()[0].y;
        assert_eq!([top(0), top(1), top(2)], [0., (size.h - 1.) / 2., size.h - 1.]);
        assert_eq!(said(&ui), "None");
        // One that says nothing changes nothing.
        for range in [5. ..=5., 9. ..=1., f64::NAN..=1.] {
            assert_eq!(super::tests::chart([]).range(range).0.range.get(), None);
        }
    }

    #[test]
    fn a_ring_says_the_share_of_each_part() {
        let theme = Theme::light();
        let parts = [("Photos", 30.), ("Apps", 10.), ("Lost", -5.), ("Odd", f64::NAN)];
        let ui = ui_with(theme.pie_chart(parts, |gb| format!("{gb} GB")).access_label("Disk"));
        let rows: Vec<String> =
            ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).map(|n| n.label).collect();
        assert_eq!(rows, ["Photos: 30 GB, 75%", "Apps: 10 GB, 25%", "Lost: -5 GB, 0%", "Odd: NaN GB, 0%"]);
        for parts in [vec![], vec![("None", 0.)], vec![("All", 1.)]] {
            ui_with(theme.pie_chart(parts, |v| v.to_string()));
        }
    }

    #[test]
    fn the_colours_of_the_series_are_all_different_and_a_ninth_has_none_of_them() {
        for theme in [Theme::light(), Theme::dark()] {
            let colors: Vec<Color> = (0..9).map(|i| theme.series_color(i)).collect();
            assert!((0..9).all(|i| !colors[..i].contains(&colors[i])));
            assert_eq!(theme.series_color(30), colors[8]);
        }
    }
}
