//! Ribbons that show how much goes from where to where.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{
    Canvas, Color, Corners, El, FONT_MEDIUM, Lasting, Local, NodeId, Point, Rect, Size, Slot, Ui, canvas, div, point,
    text,
};

use super::{Keyboard, LINE, Marks, Tip, along, marks, on_size, tell};
use crate::Theme;
use crate::effects::follow::{Moves, Spring};
use crate::effects::{chance, ease_out, part};
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::Given;

/// The height of ribbons that the app does not size.
const HEIGHT: f32 = 240.;
/// The width of the bar of a place, and the space between it and its name.
const BAR: f32 = 9.;
const ASIDE: f32 = 12.;
/// The space between two places over each other, and the largest share of the height that all of it takes.
const APART: f32 = 22.;
const MOST_APART: f32 = 0.45;
/// How long a piece of a ribbon is, how many it has, and the least height of one.
const PIECE: f32 = 2.5;
const PIECES: (f32, f32) = (24., 200.);
const THIN: f32 = 1.5;
/// How strong a ribbon is at rest, by a light and by a mark, on a light theme and on a dark one.
const REST: [f32; 2] = [0.27, 0.34];
const LIGHT: f32 = 0.5;
const MARKED: f32 = 0.24;
/// How much of its strength another ribbon keeps while one is marked.
const DIM: f32 = 0.4;
/// The space between two lights on a ribbon, the length of their tails, and how fast they go, in pixels and seconds.
const NEXT: f32 = 210.;
const TAIL: f32 = 58.;
const HEAD: f32 = 26.;
const SPEED: f32 = 84.;
/// How long the ribbons take to come in from the left, and to go to other amounts.
const COMES: f32 = 1.1;
const CHANGE: f32 = 0.7;

/// How an amount is written.
type Format = Box<dyn Fn(f64) -> String>;

/// What the app gave to the ribbons. It outlives the nodes, which are made anew for each page that they come to.
struct Source {
    theme: Given<Theme>,
    flows: Given<Vec<(String, String, f64)>>,
    colors: Given<Vec<(String, Color)>>,
    format: Given<Option<Format>>,
    is_still: Cell<bool>,
    /// The nodes that show it.
    shown_by: RefCell<Weak<State>>,
}

/// An amount that goes from one place to another, both by their numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flow {
    from: usize,
    to: usize,
    amount: f64,
}

/// What the user can mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Place(usize),
    Flow(usize),
}

/// What the flows come to.
#[derive(Clone, Debug, Default, PartialEq)]
struct Plan {
    names: Vec<String>,
    flows: Vec<Flow>,
    /// The places of each column from the top, from the left column to the right one.
    columns: Vec<Vec<usize>>,
    /// The column of each place.
    column: Vec<usize>,
    /// Each place, followed by what goes out from it.
    parts: Vec<Part>,
}

impl Plan {
    fn new(given: &[(String, String, f64)]) -> Plan {
        let mut plan = Plan::default();
        for (from, to, amount) in given {
            if !(amount.is_finite() && *amount > 0.) || from == to {
                continue;
            }
            let mut place = |name: &String| {
                plan.names.iter().position(|other| other == name).unwrap_or_else(|| {
                    plan.names.push(name.clone());
                    plan.names.len() - 1
                })
            };
            let (from, to) = (place(from), place(to));
            if let Some(flow) = plan.flows.iter_mut().find(|flow| (flow.from, flow.to) == (from, to)) {
                flow.amount += amount;
            } else if !plan.leads(to, from) {
                plan.flows.push(Flow { from, to, amount: *amount });
            }
        }
        plan.stand();
        plan.sort();
        for place in plan.columns.iter().flatten() {
            plan.parts.push(Part::Place(*place));
            let goes_out = |(i, flow): (usize, &Flow)| (flow.from == *place).then_some(Part::Flow(i));
            plan.parts.extend(plan.flows.iter().enumerate().filter_map(goes_out));
        }
        plan
    }

    /// Whether something gets from `from` to `to`.
    fn leads(&self, from: usize, to: usize) -> bool {
        let (mut seen, mut next) = (vec![false; self.names.len()], vec![from]);
        while let Some(at) = next.pop() {
            if at == to {
                return true;
            }
            if !std::mem::replace(&mut seen[at], true) {
                next.extend(self.flows.iter().filter(|flow| flow.from == at).map(|flow| flow.to));
            }
        }
        false
    }

    /// Puts each place in the column after the last one that something comes from, and those from which nothing goes on in
    /// the last column.
    fn stand(&mut self) {
        let mut column = vec![0; self.names.len()];
        // No way is longer than there are places, and none leads back.
        for _ in 0..self.names.len() {
            for flow in &self.flows {
                column[flow.to] = column[flow.to].max(column[flow.from] + 1);
            }
        }
        let last = column.iter().copied().max().unwrap_or(0);
        for (place, column) in column.iter_mut().enumerate() {
            if !self.flows.iter().any(|flow| flow.from == place) {
                *column = last;
            }
        }
        // One of which no flow was taken is nowhere.
        let is_used = |place: usize| self.flows.iter().any(|flow| flow.from == place || flow.to == place);
        self.columns = if self.flows.is_empty() { Vec::new() } else { vec![Vec::new(); last + 1] };
        for (place, &column) in column.iter().enumerate().filter(|&(place, _)| is_used(place)) {
            self.columns[column].push(place);
        }
        self.column = column;
    }

    /// Orders the places of each column so that fewer ribbons cross. Those for which it does not matter keep the order in
    /// which the app named them.
    fn sort(&mut self) {
        let count = self.columns.len();
        for round in 0..4 {
            let from_left = round % 2 == 0;
            let order: Vec<usize> =
                if from_left { (1..count).collect() } else { (0..count.max(1) - 1).rev().collect() };
            for at in order {
                let mut height = vec![0.; self.names.len()];
                for column in &self.columns {
                    for (i, &place) in column.iter().enumerate() {
                        height[place] = (i as f64 + 0.5) / column.len() as f64;
                    }
                }
                let middle = |place: usize| {
                    let beside = self.flows.iter().filter_map(|flow| match from_left {
                        true if flow.to == place => Some((height[flow.from], flow.amount)),
                        false if flow.from == place => Some((height[flow.to], flow.amount)),
                        _ => None,
                    });
                    let (sum, all) = beside.fold((0., 0.), |(sum, all), (y, by)| (sum + y * by, all + by));
                    if all > 0. { sum / all } else { height[place] }
                };
                let mut column = self.columns[at].clone();
                let near = |place: &usize| (middle(*place) * 1e6).round() as i64;
                column.sort_by_key(near);
                self.columns[at] = column;
            }
        }
    }

    /// The amounts that come in and go out of a place.
    fn sums(&self, amounts: &[f64], place: usize) -> [f64; 2] {
        let mut sums = [0.; 2];
        for (flow, amount) in self.flows.iter().zip(amounts) {
            sums[0] += if flow.to == place { *amount } else { 0. };
            sums[1] += if flow.from == place { *amount } else { 0. };
        }
        sums
    }

    /// Whether the names of a column stand over its bars, and not beside them.
    fn is_between(&self, column: usize) -> bool {
        column > 0 && column + 1 < self.columns.len()
    }

    /// Where all of it is drawn in a box of `size`, for amounts on their way.
    fn places(&self, amounts: &[f64], size: Size) -> Places {
        let mut places =
            Places { bars: vec![Rect::default(); self.names.len()], ends: vec![[0.; 3]; self.flows.len()] };
        let count = self.columns.len();
        let high: Vec<f64> =
            (0..self.names.len()).map(|at| self.sums(amounts, at).into_iter().fold(0., f64::max)).collect();
        // The names between the ends need a line over the first bar.
        let top = if count > 2 { LINE + 4. } else { 0. };
        let room = (size.h - top).max(1.);
        let apart = |column: &[usize]| {
            let spaces = (column.len().max(1) - 1) as f32;
            APART.min(room * MOST_APART / spaces.max(1.)) * spaces
        };
        let scale = self.columns.iter().filter_map(|column| {
            let sum: f64 = column.iter().map(|&place| high[place]).sum();
            (sum > 0.).then(|| f64::from(room - apart(column)) / sum)
        });
        let scale = scale.fold(f64::INFINITY, f64::min);
        if !scale.is_finite() {
            return places;
        }
        for (at, column) in self.columns.iter().enumerate() {
            let sum: f64 = column.iter().map(|&place| high[place]).sum();
            let space = apart(column) / (column.len().max(2) - 1) as f32;
            let mut y = top + (room - apart(column) - (sum * scale) as f32) / 2.;
            let x = (size.w - BAR) * at as f32 / (count.max(2) - 1) as f32;
            for &place in column {
                let h = (high[place] * scale) as f32;
                places.bars[place] = Rect::new(x, y, BAR, h);
                y += h + space;
            }
        }
        // The ribbons leave and enter a bar in the order in which they lie at their other ends.
        for place in 0..self.names.len() {
            for (side, other) in [(0, 1), (1, 0)] {
                let ends = |flow: &Flow| [flow.from, flow.to];
                let mut own: Vec<usize> =
                    (0..self.flows.len()).filter(|&i| ends(&self.flows[i])[side] == place).collect();
                own.sort_by(|&a, &b| {
                    let y = |i: usize| places.bars[ends(&self.flows[i])[other]].y;
                    y(a).total_cmp(&y(b))
                });
                let mut y = places.bars[place].y;
                for i in own {
                    let h = (amounts[i] * scale) as f32;
                    places.ends[i][side] = y;
                    places.ends[i][2] = h;
                    y += h;
                }
            }
        }
        places
    }
}

/// Where bars and ribbons are drawn.
struct Places {
    bars: Vec<Rect>,
    /// The top of each ribbon at its start and at its end, and its height.
    ends: Vec<[f32; 3]>,
}

impl Places {
    /// The point of the upper edge of a ribbon at the share `t` of its way.
    fn along(&self, flow: &Flow, i: usize, t: f32) -> Point {
        // It begins and ends a little under the bars, so that no line shows between them.
        let (from, to) = (self.bars[flow.from].x + BAR - 1., self.bars[flow.to].x + 1.);
        let [y0, y1, _] = self.ends[i];
        // A curve whose ends are level.
        let (u, soft) = (1. - t, t * t * (3. - 2. * t));
        let x = from + (to - from) * (1.5 * t * u + t * t * t);
        point(x, y0 + (y1 - y0) * soft)
    }

    /// The part of `plan` at a point.
    fn at(&self, plan: &Plan, p: Point) -> Option<Part> {
        const NEAR: f32 = 3.;
        let bar = |&place: &usize| {
            let r = self.bars[place];
            p.x >= r.x - NEAR && p.x <= r.x + r.w + NEAR && p.y >= r.y - NEAR && p.y <= r.y + r.h + NEAR
        };
        if let Some(place) = plan.columns.iter().flatten().copied().find(|place| bar(place)) {
            return Some(Part::Place(place));
        }
        // How far the point is from the middle of a ribbon that it is on.
        let off = |(i, flow): (usize, &Flow)| {
            let (mut low, mut high) = (0., 1.);
            if !(p.x >= self.along(flow, i, low).x && p.x <= self.along(flow, i, high).x) {
                return None;
            }
            for _ in 0..12 {
                let middle = (low + high) / 2.;
                if self.along(flow, i, middle).x < p.x { low = middle } else { high = middle }
            }
            let half = self.ends[i][2] / 2.;
            let off = (self.along(flow, i, low).y + half - p.y).abs();
            (off <= half.max(NEAR)).then_some((i, off))
        };
        let on = plan.flows.iter().enumerate().filter_map(off).min_by(|a, b| a.1.total_cmp(&b.1));
        on.map(|(i, _)| Part::Flow(i))
    }
}

struct State {
    source: RefCell<Rc<Source>>,
    plan: Given<Plan>,
    /// The amounts before the last change, and the seconds since it, while it goes on.
    before: RefCell<Vec<f64>>,
    since: Cell<Option<f32>>,
    /// The seconds since the ribbons began to come in, until they are there.
    comes: Cell<Option<f32>>,
    /// How far the lights have gone, in pixels.
    gone: Cell<f32>,
    marked: Cell<Option<usize>>,
    keyboard: Keyboard,
    /// How much each part is marked, how much any is, and how much the words are seen.
    lit: RefCell<Vec<f32>>,
    any: Cell<Spring>,
    /// Where the pointer is in the root. None while the keys mark a part.
    pointer: Cell<Option<Point>>,
    size: Cell<Size>,
    root: Slot,
    plot: Slot,
    face: Slot,
    /// The words of each place, and those for its amount.
    names: RefCell<Vec<[Slot; 2]>>,
    tip: Tip,
    moves: RefCell<Moves>,
    me: Weak<State>,
}

/// Ribbons between places, each as wide as the amount that goes there. Make them with [`Theme::flow_ribbons`], say how they
/// look with [`FlowRibbons::color`] and [`FlowRibbons::format`], and put [`FlowRibbons::el`] on the page. A clone is the
/// same ribbons.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::Theme;
///
/// let flows = [("Salary", "Home", 1200.), ("Salary", "Food", 640.), ("Salary", "Savings", 400.)];
/// let money = Theme::light().flow_ribbons(flows).format(|amount| format!("${amount:.0}"));
/// let page = div().size_full().child(money.el().access_label("Where the money goes"));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(500., 300.), 1., page);
/// ui.prepare();
/// money.set(&mut ui, [("Salary", "Home", 1200.), ("Salary", "Food", 500.), ("Salary", "Savings", 540.)]);
/// ```
#[derive(Clone)]
pub struct FlowRibbons(Rc<Source>);

impl Theme {
    /// Ribbons that show how much goes from where to where, as in a Sankey diagram: money, people or energy. Each of `flows`
    /// has the names of two places and the amount that goes from the first to the second. A place that something comes to
    /// and goes on from stands between the others, so there can be several steps. Light runs along the ribbons to where they
    /// go. The pointer on a ribbon or on the bar of a place shows its amount, and so do the arrow keys, Home and End while
    /// it has the focus: a screen reader says them. It is as wide as its parent and 240 px high unless the app sets a size.
    /// Give it an `access_label` with what it shows. A place with an empty name has no words. An amount that is no positive
    /// number is left out, and so is a flow that would lead back to where it came from. See [`FlowRibbons`].
    pub fn flow_ribbons<A: Into<String>, B: Into<String>>(
        &self,
        flows: impl IntoIterator<Item = (A, B, f64)>,
    ) -> FlowRibbons {
        FlowRibbons(Rc::new(Source {
            theme: Given::new(self.clone()),
            flows: Given::new(owned(flows)),
            colors: Given::new(Vec::new()),
            format: Given::new(None),
            is_still: Cell::new(false),
            shown_by: RefCell::default(),
        }))
    }
}

fn owned<A: Into<String>, B: Into<String>>(flows: impl IntoIterator<Item = (A, B, f64)>) -> Vec<(String, String, f64)> {
    flows.into_iter().map(|(from, to, amount)| (from.into(), to.into(), amount)).collect()
}

impl FlowRibbons {
    /// Draws the place `name` in `color`. The others have the colours of the series of a chart, in the order in which the
    /// flows name them. A ribbon goes from the colour of its start to that of its end.
    pub fn color(self, name: impl Into<String>, color: Color) -> FlowRibbons {
        let mut colors = (*self.0.colors.get()).clone();
        colors.push((name.into(), color));
        self.0.colors.take(&Given::new(colors));
        self
    }

    /// Writes an amount as `format` says, such as with a currency.
    pub fn format(self, format: impl Fn(f64) -> String + 'static) -> FlowRibbons {
        self.0.format.take(&Given::new(Some(Box::new(format))));
        self
    }

    /// Has no light run along the ribbons, so that they ask for no frame once they are there.
    pub fn still(self) -> FlowRibbons {
        self.0.is_still.set(true);
        self
    }

    /// The ribbons for the page. They have one place there.
    pub fn el(&self) -> El {
        let source = self.0.clone();
        let theme = source.theme.get();
        let plan = Plan::new(&source.flows.get());
        let state = Rc::new_cyclic(|me| State {
            source: RefCell::new(source),
            before: RefCell::new(plan.flows.iter().map(|flow| flow.amount).collect()),
            lit: RefCell::new(vec![0.; plan.parts.len()]),
            plan: Given::new(plan),
            since: Cell::new(None),
            comes: Cell::new(Some(0.)),
            gone: Cell::new(0.),
            marked: Cell::new(None),
            keyboard: Keyboard::default(),
            any: Cell::default(),
            pointer: Cell::new(None),
            size: Cell::default(),
            root: Slot::default(),
            plot: Slot::default(),
            face: Slot::default(),
            names: RefCell::default(),
            tip: Tip::default(),
            moves: RefCell::default(),
            me: me.clone(),
        });
        self.0.shown_by.replace(Rc::downgrade(&state));
        let shared = Local::of(&state);
        marks(div(), &shared, &theme)
            .slot(&state.root)
            .relative()
            .w_full()
            .min_w_0()
            .h(HEIGHT)
            .flex_row()
            .rounded(theme.radius)
            .disabled_opacity(DISABLED)
            .children(state.parts())
    }

    /// Shows other flows. Ribbons between the same places grow or shrink to their new amounts.
    pub fn set<A: Into<String>, B: Into<String>>(&self, ui: &mut Ui, flows: impl IntoIterator<Item = (A, B, f64)>) {
        self.0.flows.take(&Given::new(owned(flows)));
        let page = self.0.shown_by.borrow().upgrade();
        if let Some(page) = page {
            page.renew(ui, false);
        }
    }
}

impl State {
    fn source(&self) -> Rc<Source> {
        self.source.borrow().clone()
    }

    fn say(&self, amount: f64) -> String {
        match &*self.source().format.get() {
            Some(format) => format(amount),
            None => ((amount * 100.).round() / 100.).to_string(),
        }
    }

    fn color(&self, theme: &Theme, place: usize) -> Color {
        let (plan, colors) = (self.plan.get(), self.source().colors.get());
        let own = colors.iter().rev().find(|(name, _)| *name == plan.names[place]);
        own.map_or_else(|| theme.series_color(place), |(_, color)| *color)
    }

    /// The amount that is shown at a place.
    fn amount(&self, place: usize) -> f64 {
        let plan = self.plan.get();
        let amounts: Vec<f64> = plan.flows.iter().map(|flow| flow.amount).collect();
        plan.sums(&amounts, place).into_iter().fold(0., f64::max)
    }

    /// The amounts as they are drawn now.
    fn amounts(&self) -> Vec<f64> {
        let (plan, before) = (self.plan.get(), self.before.borrow());
        let done = self.since.get().map_or(1., |since| f64::from(ease_out(part(since, 0., CHANGE))));
        let now = |(flow, before): (&Flow, &f64)| before + (flow.amount - before) * done;
        plan.flows.iter().zip(&*before).map(now).collect()
    }

    fn places(&self) -> Places {
        self.plan.get().places(&self.amounts(), self.size.get())
    }

    /// The nodes in the root.
    fn parts(&self) -> Vec<El> {
        let (theme, plan) = (self.source().theme.get(), self.plan.get());
        let size = theme.text_size * 0.9;
        let slots: Vec<[Slot; 2]> = plan.names.iter().map(|_| Default::default()).collect();
        let name = |place: usize| {
            let [root, amount] = &slots[place];
            let word = |words: &str| text(words).whitespace_nowrap().text_size(size).line_height(LINE);
            div()
                .slot(root)
                .flex_row()
                .flex_shrink_0()
                .gap(7.)
                .opacity(0.)
                .child(word(&plan.names[place]).font_weight(FONT_MEDIUM).text_color(theme.text))
                .child(word(&self.say(self.amount(place))).slot(amount).tabular_numbers().text_color(theme.muted))
        };
        // Names have no height of their own, and go to their bars by a transform.
        let row = || div().relative().h(0.).flex_row().items_center();
        let beside = |column: usize| {
            let named = plan.columns.get(column).into_iter().flatten().filter(|&&place| !plan.names[place].is_empty());
            named.copied().collect::<Vec<usize>>()
        };
        let ends = |places: Vec<usize>| {
            div()
                .access_hidden()
                .ignore_pointer()
                .flex_col()
                .flex_shrink_0()
                .children(places.into_iter().map(|place| row().child(name(place))).collect::<Vec<_>>())
        };
        let (first, last) = (beside(0), if plan.columns.len() > 1 { beside(plan.columns.len() - 1) } else { vec![] });
        let left = if first.is_empty() { None } else { Some(ends(first).items_end().pr(ASIDE)) };
        let right = if last.is_empty() { None } else { Some(ends(last).pl(ASIDE)) };
        let between = (0..plan.columns.len()).filter(|&column| plan.is_between(column)).flat_map(beside);
        let between = between.map(|place| {
            div()
                .absolute()
                .left(0.)
                .top(0.)
                .w(0.)
                .h(0.)
                .ignore_pointer()
                .flex_row()
                .justify_center()
                .child(name(place))
        });
        let between: Vec<El> = between.collect();
        self.names.replace(slots.clone());

        let (paints, wakes, sized) = (self.me.clone(), self.me.clone(), self.me.clone());
        let face = canvas(move |c: &mut Canvas| {
            if let Some(state) = paints.upgrade() {
                state.paint(c);
            }
        });
        let face = face.slot(&self.face).ignore_pointer().absolute().left(0.).top(0.).size_full();
        let face = face.animate_own(Duration::ZERO, move |ui, _, _| {
            if let Some(state) = wakes.upgrade() {
                state.wake(ui);
            }
        });
        let plot = div()
            .slot(&self.plot)
            .access_hidden()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            // The light runs without the page being drawn again.
            .child(div().absolute().left(0.).top(0.).size_full().layer().child(face))
            .children(between)
            .child(on_size(move |ui, size| {
                if let Some(state) = sized.upgrade()
                    && state.size.replace(size) != size
                {
                    state.draw(ui);
                }
            }));
        [left, Some(plot), right, Some(self.tip.el(&theme))].into_iter().flatten().collect()
    }

    /// Moves on until nothing does.
    fn wake(&self, ui: &mut Ui) {
        let (Some(face), Some(state)) = (self.face.get(), self.me.upgrade()) else { return };
        let moves = self.moves.borrow().clone();
        roll(ui, face, &moves, Rc::new(move |ui, _: NodeId, secs| state.step(ui, secs)));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut any = self.any.get();
        let mut lit = self.lit.borrow_mut();
        let mut moves = false;
        for (at, lit) in lit.iter_mut().enumerate() {
            let aim = f32::from(u8::from(self.marked.get() == Some(at)));
            *lit += (aim - *lit) * secs.map_or(1., |secs| 1. - (-secs * 16.).exp());
            if (aim - *lit).abs() < 0.004 {
                *lit = aim;
            }
            moves |= *lit != aim;
        }
        drop(lit);
        match secs {
            Some(secs) => {
                any.step(secs, 20., 1.);
                // The place of the light comes back after so many pixels, and nothing jumps.
                self.gone.set((self.gone.get() + SPEED * secs) % NEXT);
                self.since.set(self.since.get().map(|since| since + secs).filter(|&since| since < CHANGE));
                self.comes.set(self.comes.get().map(|since| since + secs).filter(|&since| since < COMES));
            }
            None => {
                any.jump();
                self.since.set(None);
                self.comes.set(None);
            }
        }
        moves |= !any.rests(0.004);
        self.any.set(any);
        self.draw(ui);
        let runs = secs.is_some() && !self.source().is_still.get() && !self.plan.get().flows.is_empty();
        moves || runs || self.since.get().is_some() || self.comes.get().is_some()
    }

    /// How far the ribbons have come in, as a share of the width.
    fn front(&self) -> f32 {
        self.comes.get().map_or(2., |since| {
            let t = part(since, 0., COMES);
            1.25 * t * (2. - t)
        })
    }

    /// Draws all as it is, with the names beside their bars.
    fn draw(&self, ui: &mut Ui) {
        if let Some(face) = self.face.get() {
            ui.repaint(face);
        }
        let (plan, places, size) = (self.plan.get(), self.places(), self.size.get());
        let names = self.names.borrow();
        for (at, column) in plan.columns.iter().enumerate() {
            let is_between = plan.is_between(at);
            let middles = column.iter().map(|&place| places.bars[place].y + places.bars[place].h / 2.).collect();
            let middles = if is_between { middles } else { spread(middles, LINE + 2., size.h) };
            for (&place, middle) in column.iter().zip(middles) {
                let bar = places.bars[place];
                let Some(id) = names[place][0].get() else { continue };
                let to = if is_between { point(bar.x + bar.w / 2., bar.y - LINE - 3.) } else { point(0., middle) };
                let shown = ((self.front() * size.w - bar.x) / 40.).clamp(0., 1.);
                ui.set_paint(id, |p| (p.opacity, p.transform.translate) = (shown, to));
            }
        }
        let Some(part) = self.marked.get().and_then(|at| plan.parts.get(at)) else { return self.tip.hide(ui) };
        let (Some(root), Some(plot)) = (self.bounds(ui, &self.root), self.bounds(ui, &self.plot)) else { return };
        let on_plot = match *part {
            Part::Place(place) => point(places.bars[place].x + BAR / 2., places.bars[place].y),
            Part::Flow(i) => places.along(&plan.flows[i], i, 0.5),
        };
        let own = point(on_plot.x + plot.x - root.x, on_plot.y + plot.y - root.y);
        let at = self.pointer.get().filter(|_| matches!(part, Part::Flow(_))).unwrap_or(own);
        self.tip.put(ui, at, 11., Size { w: root.w, h: root.h }, self.any.get().now);
    }

    fn bounds(&self, ui: &Ui, slot: &Slot) -> Option<Rect> {
        ui.bounds(slot.get()?)
    }

    /// Says what the part `at` is, and marks it.
    fn show(&self, ui: &mut Ui, at: Option<usize>) {
        self.marked.set(at);
        let plan = self.plan.get();
        let (strong, soft) = match at.and_then(|at| plan.parts.get(at)) {
            Some(&Part::Place(place)) => (plan.names[place].clone(), self.say(self.amount(place))),
            Some(&Part::Flow(i)) => {
                let Flow { from, to, amount } = plan.flows[i];
                let all: f64 = plan.flows.iter().filter(|flow| flow.from == from).map(|flow| flow.amount).sum();
                let ways = [&plan.names[from], &plan.names[to]].into_iter().filter(|name| !name.is_empty());
                let ways = ways.map(String::as_str).collect::<Vec<_>>().join(" → ");
                (ways, format!("{}, {:.0} %", self.say(amount), amount / all * 100.))
            }
            None => Default::default(),
        };
        tell(ui, &self.root, &strong, &soft);
        let is_said = !strong.is_empty() || !soft.is_empty();
        if is_said {
            self.tip.say(ui, &strong, &soft);
        }
        let mut any = self.any.get();
        any.aim = f32::from(u8::from(is_said));
        self.any.set(any);
    }

    /// Shows what the app has given it now. With `anew` it also looks another way.
    fn renew(&self, ui: &mut Ui, anew: bool) {
        let (old, now) = (self.plan.get(), self.amounts());
        let plan = Plan::new(&self.source().flows.get());
        let name = |plan: &Plan, flow: &Flow| [flow.from, flow.to].map(|place| plan.names[place].clone());
        let before = plan.flows.iter().map(|flow| {
            let ends = name(&plan, flow);
            old.flows.iter().position(|flow| name(&old, flow) == ends).map_or(0., |i| now[i])
        });
        self.before.replace(before.collect());
        let is_same = old.flows == plan.flows && old.names == plan.names;
        // The same places in the same order keep their nodes.
        let has_same = old.names == plan.names && old.columns == plan.columns && old.parts == plan.parts;
        self.plan.take(&Given::new(plan));
        if !is_same {
            self.since.set(Some(0.));
        }
        if !has_same {
            self.lit.replace(vec![0.; self.plan.get().parts.len()]);
            self.any.set(Spring::default());
        }
        if anew || !has_same {
            self.remake(ui);
        } else {
            for (place, [_, amount]) in self.names.borrow().iter().enumerate() {
                if let Some(id) = amount.get() {
                    ui.set_text(id, &self.say(self.amount(place)));
                }
            }
        }
        self.show(ui, self.marked.get().filter(|_| has_same));
        self.wake(ui);
    }

    /// Makes the nodes in the root anew.
    fn remake(&self, ui: &mut Ui) {
        let Some(root) = self.root.get() else { return };
        ui.clear_children(root);
        self.moves.replace(Moves::default());
        for part in self.parts() {
            ui.append(root, part);
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let theme = self.source().theme.get();
        let (plan, places) = (self.plan.get(), self.places());
        let is_dark = theme.surface.r + theme.surface.g + theme.surface.b < 1.5;
        let rest = REST[usize::from(is_dark)];
        let (lit, any, front) = (self.lit.borrow(), self.any.get().now, self.front() * c.size.w);
        let mark = |part: Part| plan.parts.iter().position(|other| *other == part).map_or(0., |at| lit[at]);
        let runs = !self.source().is_still.get();
        for (i, flow) in plan.flows.iter().enumerate() {
            let inks = [flow.from, flow.to].map(|place| self.color(&theme, place));
            // One that a marked place has is marked too.
            let marked = mark(Part::Flow(i)).max(mark(Part::Place(flow.from))).max(mark(Part::Place(flow.to)));
            let dim = 1. - (1. - DIM) * any * (1. - marked);
            let (h, off) = (places.ends[i][2].max(THIN), chance(i) * NEXT);
            let mut before = places.along(flow, i, 0.);
            let long = places.along(flow, i, 1.).x - before.x;
            let pieces = (long / PIECE).clamp(PIECES.0, PIECES.1).round();
            for piece in 1..=pieces as usize {
                let now = places.along(flow, i, piece as f32 / pieces);
                let from = std::mem::replace(&mut before, now);
                let x = (from.x + now.x) / 2.;
                // How far the point is behind the head of a light.
                let behind = (self.gone.get() + off - x).rem_euclid(NEXT);
                let begins = part(behind, 0., HEAD);
                let shines = begins * begins * (3. - 2. * begins) * (-(behind - HEAD).max(0.) / TAIL).exp();
                let shines = if runs { shines } else { 0. };
                let strong = (rest + MARKED * marked + LIGHT * shines) * dim * ((front - x) / 60.).clamp(0., 1.);
                let ink = inks[0].lerp(inks[1], (piece as f32 - 0.5) / pieces).opacity(strong);
                c.quad([from, now, point(now.x, now.y + h), point(from.x, from.y + h)], ink);
            }
        }
        for &place in plan.columns.iter().flatten() {
            let bar = places.bars[place];
            let is_beside =
                |flow: &Flow, i: usize| (flow.from == place || flow.to == place) && mark(Part::Flow(i)) > 0.;
            let beside = plan.flows.iter().enumerate().filter(|(i, flow)| is_beside(flow, *i));
            let beside = beside.map(|(i, _)| mark(Part::Flow(i))).fold(0., f32::max);
            let dim = 1. - (1. - DIM) * any * (1. - beside.max(mark(Part::Place(place))));
            let grown = part(front - bar.x, 0., 50.);
            let h = bar.h.max(THIN) * ease_out(grown);
            let shape = Rect::new(bar.x, bar.y + (bar.h.max(THIN) - h) / 2., bar.w, h);
            // Not with an opacity, or the ends of the ribbons would show through it.
            c.rounded_rect(shape, Corners::all(3.5), theme.surface.lerp(self.color(&theme, place), dim));
        }
    }
}

/// `middles` from the top down, moved so that two are at least `apart`, and all are inside of `high` where there is room.
fn spread(mut middles: Vec<f32>, apart: f32, high: f32) -> Vec<f32> {
    let mut least = apart / 2.;
    for middle in &mut middles {
        *middle = middle.max(least);
        least = *middle + apart;
    }
    let mut most = high - apart / 2.;
    for middle in middles.iter_mut().rev() {
        *middle = middle.min(most);
        most = *middle - apart;
    }
    middles
}

impl Marks for State {
    fn marked(&self) -> Option<usize> {
        self.marked.get()
    }

    fn keyboard(&self) -> &Keyboard {
        &self.keyboard
    }

    fn mark(self: &Rc<Self>, ui: &mut Ui, at: Option<usize>) {
        if self.marked.get() != at {
            self.show(ui, at);
            self.wake(ui);
        }
    }

    fn at(&self, ui: &Ui, p: Point) -> Option<usize> {
        let (root, plot) = (self.bounds(ui, &self.root)?, self.bounds(ui, &self.plot)?);
        let plan = self.plan.get();
        let part = self.places().at(&plan, point(p.x + root.x - plot.x, p.y + root.y - plot.y))?;
        plan.parts.iter().position(|other| *other == part)
    }

    fn first(&self) -> Option<usize> {
        (!self.plan.get().parts.is_empty()).then_some(0)
    }

    fn walk(&self, key: &str, at: usize) -> Option<usize> {
        along(key, at, self.plan.get().parts.len())
    }

    fn pointer(self: &Rc<Self>, ui: &mut Ui, at: Option<Point>) {
        if at.is_some() {
            self.pointer.set(at);
            self.wake(ui);
        }
    }

    fn reveal(self: &Rc<Self>, ui: &mut Ui, _: usize) {
        self.pointer.set(None);
        self.wake(ui);
    }
}

impl Lasting for State {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let source = next.source();
        source.shown_by.replace(Rc::downgrade(self));
        let before = self.source.replace(source.clone());
        // The same ribbons have shown their changes already.
        if Rc::ptr_eq(&before, &source) {
            return;
        }
        let anew = before.theme.get() != source.theme.get() || before.colors.get() != source.colors.get();
        self.renew(ui, anew);
    }
}

#[cfg(test)]
mod tests {
    use organza::size;

    use super::{Part, Plan, owned, spread};

    fn plan(flows: &[(&str, &str, f64)]) -> Plan {
        Plan::new(&owned(flows.iter().copied()))
    }

    fn columns(plan: &Plan) -> Vec<Vec<&str>> {
        plan.columns.iter().map(|column| column.iter().map(|&place| &*plan.names[place]).collect()).collect()
    }

    #[test]
    fn places_stand_after_those_that_something_comes_from() {
        let money = plan(&[
            ("Salary", "Budget", 5.),
            ("Gifts", "Budget", 1.),
            ("Budget", "Home", 3.),
            ("Budget", "Fund", 3.),
            ("Fund", "Trip", 3.),
        ]);
        assert_eq!(columns(&money), [vec!["Salary", "Gifts"], vec!["Budget"], vec!["Fund"], vec!["Home", "Trip"]]);
    }

    #[test]
    fn what_is_no_amount_and_what_leads_back_is_left_out() {
        let odd = plan(&[
            ("A", "B", 2.),
            ("B", "C", 1.),
            ("C", "A", 9.),
            ("A", "A", 9.),
            ("A", "D", f64::NAN),
            ("A", "D", -1.),
            ("A", "B", 3.),
        ]);
        assert_eq!(columns(&odd), [["A"], ["B"], ["C"]]);
        assert_eq!(odd.flows.iter().map(|flow| flow.amount).collect::<Vec<_>>(), [5., 1.]);
        assert!(plan(&[]).columns.is_empty() && plan(&[("A", "B", 0.)]).parts.is_empty());
    }

    #[test]
    fn ribbons_do_not_cross_where_they_need_not() {
        let plan = plan(&[("A", "X", 1.), ("B", "Y", 1.), ("C", "Z", 1.), ("A", "Z", 0.1), ("C", "X", 0.1)]);
        assert_eq!(columns(&plan), [["A", "B", "C"], ["X", "Y", "Z"]]);
        let turned = super::Plan::new(&owned([("A", "X", 1.), ("B", "Y", 1.), ("B", "X", 0.1), ("C", "Y", 2.)]));
        assert_eq!(columns(&turned)[1], ["X", "Y"]);
    }

    #[test]
    fn all_is_inside_and_each_part_is_found_where_it_is_drawn() {
        let plan = plan(&[
            ("Salary", "Budget", 50.),
            ("Gifts", "Budget", 4.),
            ("Budget", "Home", 30.),
            ("Budget", "Food", 14.),
            ("Budget", "Savings", 10.),
            ("Gifts", "Trip", 9.),
        ]);
        let amounts: Vec<f64> = plan.flows.iter().map(|flow| flow.amount).collect();
        for room in [size(600., 300.), size(200., 120.)] {
            let places = plan.places(&amounts, room);
            for (at, bar) in places.bars.iter().enumerate() {
                assert!(bar.x >= 0. && bar.x + bar.w <= room.w + 0.01, "{at}: {bar:?}");
                assert!(bar.y >= -0.01 && bar.y + bar.h <= room.h + 0.01, "{at}: {bar:?}");
            }
            for (i, flow) in plan.flows.iter().enumerate() {
                let mut p = places.along(flow, i, 0.02);
                p.y += places.ends[i][2] / 2.;
                p.x += 4.;
                assert_eq!(places.at(&plan, p), Some(Part::Flow(i)), "{flow:?} in {room:?}");
            }
        }
    }

    #[test]
    fn names_do_not_lie_on_each_other() {
        assert_eq!(spread(vec![50., 52., 53., 200.], 18., 300.), [50., 68., 86., 200.]);
        let low = spread(vec![90., 95., 99.], 18., 100.);
        assert_eq!(low, [55., 73., 91.]);
    }
}
