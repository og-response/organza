//! The days of a year in weeks side by side, each as strong as there was much on it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::Dimension;
use organza::{
    Canvas, Color, Corners, Cursor, El, Lasting, Local, NodeId, Point, Rect, Slot, Ui, canvas, div, point, text,
};

use super::{Keyboard, LINE, Marks, Tip, marks, on_size, small, tell};
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring};
use crate::effects::{ease_out, part};
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::Given;
use crate::{CalendarOptions, Date, Theme};

/// The days of a week.
const WEEK: usize = 7;
/// The space from one week to the next: before the first layout, and its ends.
const PITCH: f32 = 16.;
const PITCHES: (f32, f32) = (10., 22.);
/// The space between two days as a share of that, and the radius of their corners as a share of their side.
const GAP: f32 = 0.19;
const ROUND: f32 = 0.26;
/// The height of the names of the months, and the space between the names of the days and the days.
const HEAD: f32 = 22.;
const ASIDE: f32 = 8.;
/// The strengths of a day: the last one is the colour itself.
const STEPS: [f32; 5] = [0., 0.27, 0.5, 0.75, 1.];
/// How long a day takes to change, and how much later that of the next week and the next day of the week begins.
const CHANGE: f32 = 0.42;
const LATER: (f32, f32) = (0.013, 0.024);
/// How far around the pointer the days swell, in weeks, and by how much.
const NEAR: f32 = 2.6;
const SWELL: f32 = 0.22;

/// How a day and its value are written.
type Format = Box<dyn Fn(Date, f64) -> String>;

/// What the app gave to the days. It outlives the nodes, which are made anew for each page that they come to.
struct Source {
    theme: Given<Theme>,
    first: Cell<Date>,
    values: Given<Vec<f64>>,
    options: Given<CalendarOptions>,
    format: Given<Option<Format>>,
    legend: Given<Option<[String; 2]>>,
    color: Cell<Option<Color>>,
    most: Cell<Option<f64>>,
    on_pick: RefCell<Option<Callback<Date>>>,
    /// The nodes that show it.
    shown_by: RefCell<Weak<State>>,
}

/// Where the days are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    /// The space from one week to the next.
    pitch: f32,
    /// How many places of the first week are before the first day.
    before: usize,
    /// The first week that there is room for.
    skipped: usize,
    count: usize,
}

impl Grid {
    fn weeks(&self) -> usize {
        (self.before + self.count).div_ceil(WEEK)
    }

    /// The days in as many weeks as fit in `width`: the last ones, when it is too narrow for all.
    fn fit(self, width: f32) -> Grid {
        let weeks = self.weeks().max(1);
        let pitch = (width / weeks as f32).clamp(PITCHES.0, PITCHES.1);
        let room = ((width / pitch + 0.01) as usize).max(1);
        Grid { pitch, skipped: weeks.saturating_sub(room), ..self }
    }

    /// The week and the day of the week of the day `at`, from the first week that shows. None for one before that.
    fn place(&self, at: usize) -> Option<(usize, usize)> {
        let place = self.before + at;
        Some((place / WEEK).checked_sub(self.skipped)?).map(|week| (week, place % WEEK))
    }

    /// The day at a point of the grid.
    fn at(&self, p: Point) -> Option<usize> {
        if p.x < 0. || p.y < 0. {
            return None;
        }
        let (week, day) = ((p.x / self.pitch) as usize, (p.y / self.pitch) as usize);
        let at = ((week + self.skipped) * WEEK + day).checked_sub(self.before)?;
        (day < WEEK && at < self.count).then_some(at)
    }

    /// The middle of the day `at`.
    fn middle(&self, at: usize) -> Option<Point> {
        let half = self.pitch * (1. - GAP) / 2.;
        self.place(at).map(|(week, day)| point(week as f32 * self.pitch + half, day as f32 * self.pitch + half))
    }
}

struct State {
    source: RefCell<Rc<Source>>,
    width: Cell<f32>,
    /// How strong each day was before the last change, and how strong it is to be. None for one without a value.
    from: RefCell<Vec<f32>>,
    to: RefCell<Vec<Option<f32>>>,
    /// The seconds since the change, while it goes on.
    since: Cell<Option<f32>>,
    /// Whether that change is their first one, in which they grow in.
    comes: Cell<bool>,
    marked: Cell<Option<usize>>,
    keyboard: Keyboard,
    /// Where the days swell, and how much.
    spot: Cell<[Spring; 2]>,
    near: Cell<Spring>,
    root: Slot,
    grid: Slot,
    face: Slot,
    /// The names of the days of the week, and those of the months with the day that each begins with.
    days: [Slot; WEEK],
    months: RefCell<Vec<(usize, Slot)>>,
    tip: Tip,
    moves: RefCell<Moves>,
    me: Weak<State>,
}

/// Days in weeks side by side, each with a colour that is the stronger the more there was on it. Make them with
/// [`Theme::day_heatmap`], say how they look with [`DayHeatmap::format`], [`DayHeatmap::legend`] and
/// [`DayHeatmap::options`], and put [`DayHeatmap::el`] on the page. A clone is the same days.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Date, Theme};
///
/// let first = Date::new(2026, 1, 1).unwrap();
/// let done = |day: u32| f64::from(day * 7 % 10);
/// let year = Theme::light().day_heatmap(first, (0..365).map(done)).format(|day, tasks| format!("{day}: {tasks} tasks"));
/// let page = div().size_full().child(year.el().access_label("Tasks in 2026"));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(900., 300.), 1., page);
/// ui.prepare();
/// year.set(&mut ui, first, (0..365).map(|day| done(day + 3)));
/// ```
#[derive(Clone)]
pub struct DayHeatmap(Rc<Source>);

impl Theme {
    /// The days from `first` on in weeks side by side, such as those of a year, with the names of the months over them.
    /// `values` has a number for each day: the larger it is, the stronger the day's colour, in five steps. One that is not
    /// finite, such as [`f64::NAN`], is a day that has none yet, and leaves its place free. The days grow in one after the
    /// other, and swell under the pointer, which shows the day and its value. The arrow keys, Home and End do so too while
    /// it has the focus, and a screen reader says them. It is as wide as its parent. In a narrow one the days are smaller,
    /// and then the first weeks are left out. Give it an `access_label` with what it shows. See [`DayHeatmap`].
    pub fn day_heatmap(&self, first: Date, values: impl IntoIterator<Item = f64>) -> DayHeatmap {
        DayHeatmap(Rc::new(Source {
            theme: Given::new(self.clone()),
            first: Cell::new(first),
            values: Given::new(values.into_iter().collect()),
            options: Given::new(CalendarOptions::default()),
            format: Given::new(None),
            legend: Given::new(Some(["Less", "More"].map(String::from))),
            color: Cell::new(None),
            most: Cell::new(None),
            on_pick: RefCell::default(),
            shown_by: RefCell::default(),
        }))
    }
}

impl DayHeatmap {
    /// The names of the months and days, whether a week starts with Sunday, and today, which gets a ring.
    pub fn options(self, options: &CalendarOptions) -> DayHeatmap {
        self.0.options.take(&Given::new(options.clone()));
        self
    }

    /// Writes a day and its value as `format` says, where the pointer is and for a screen reader. Without it that is such
    /// as "14 May 2026: 9".
    pub fn format(self, format: impl Fn(Date, f64) -> String + 'static) -> DayHeatmap {
        self.0.format.take(&Given::new(Some(Box::new(format))));
        self
    }

    /// The words at the ends of the row of colours under the days, "Less" and "More" at first. With two empty ones there is
    /// no such row.
    pub fn legend(self, less: &str, more: &str) -> DayHeatmap {
        let words = [less, more].map(String::from);
        self.0.legend.take(&Given::new(Some(words).filter(|words| words.iter().any(|word| !word.is_empty()))));
        self
    }

    /// The colour of the strongest days. Without it that is the colour of the first series of a chart.
    pub fn color(self, color: Color) -> DayHeatmap {
        self.0.color.set(Some(color));
        self
    }

    /// The value from which on a day has the strongest colour. Without it that is the largest value there is, so a single
    /// very busy day makes the others pale.
    pub fn most(self, most: f64) -> DayHeatmap {
        self.0.most.set(Some(most).filter(|most| most.is_finite() && *most > 0.));
        self
    }

    /// Calls `f` with a day that the user presses, or that is marked when they press Enter.
    pub fn on_pick(self, f: impl FnMut(&mut Ui, Date) + 'static) -> DayHeatmap {
        self.0.on_pick.replace(Some(Callback::new(f)));
        self
    }

    /// The days for the page. They have one place there.
    pub fn el(&self) -> El {
        let source = self.0.clone();
        let theme = source.theme.get();
        let picks = source.on_pick.borrow().is_some();
        let state = Rc::new_cyclic(|me| State {
            source: RefCell::new(source),
            width: Cell::new(0.),
            from: RefCell::default(),
            to: RefCell::default(),
            since: Cell::new(Some(0.)),
            comes: Cell::new(true),
            marked: Cell::new(None),
            keyboard: Keyboard::default(),
            spot: Cell::default(),
            near: Cell::default(),
            root: Slot::default(),
            grid: Slot::default(),
            face: Slot::default(),
            days: Default::default(),
            months: RefCell::default(),
            tip: Tip::default(),
            moves: RefCell::default(),
            me: me.clone(),
        });
        state.to.replace(state.strengths());
        state.from.replace(vec![0.; state.to.borrow().len()]);
        self.0.shown_by.replace(Rc::downgrade(&state));
        let shared = Local::of(&state);
        let clicked = shared.clone();
        marks(div(), &shared, &theme)
            .slot(&state.root)
            .relative()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .flex_col()
            .rounded(theme.radius)
            .cursor(if picks { Cursor::Pointer } else { Cursor::Default })
            .disabled_opacity(DISABLED)
            .on_click(move |ui, _| clicked.get().pick(ui))
            .children(state.parts())
    }

    /// Shows other values, and days from another `first` one. Each day goes from the colour that it has to its new one.
    pub fn set(&self, ui: &mut Ui, first: Date, values: impl IntoIterator<Item = f64>) {
        let before = self.0.first.replace(first);
        self.0.values.take(&Given::new(values.into_iter().collect()));
        let page = self.0.shown_by.borrow().upgrade();
        if let Some(page) = page {
            page.renew(ui, before, false);
        }
    }
}

impl State {
    fn source(&self) -> Rc<Source> {
        self.source.borrow().clone()
    }

    fn color(&self) -> Color {
        let source = self.source();
        source.color.get().unwrap_or_else(|| source.theme.get().series_color(0))
    }

    /// How strong each day is, from 0 to 1.
    fn strengths(&self) -> Vec<Option<f32>> {
        let source = self.source();
        let values = source.values.get();
        let most = source
            .most
            .get()
            .unwrap_or_else(|| values.iter().copied().filter(|value| value.is_finite()).fold(0., f64::max));
        let strength = |&value: &f64| {
            let step = if value <= 0. || most <= 0. { 0. } else { (value / most * 4.).ceil().min(4.) };
            value.is_finite().then(|| STEPS[step as usize])
        };
        values.iter().map(strength).collect()
    }

    fn grid(&self) -> Grid {
        let source = self.source();
        let first = source.first.get();
        let before = (first.days() - source.options.get().week_start(first).days()).max(0) as usize;
        let grid = Grid { pitch: PITCH, before, skipped: 0, count: source.values.get().len() };
        if self.width.get() > 0. { grid.fit(self.width.get()) } else { grid }
    }

    /// How strong a day is drawn now.
    fn now(&self, at: usize) -> Option<f32> {
        let to = self.to.borrow().get(at).copied().flatten()?;
        let from = self.from.borrow().get(at).copied().unwrap_or(0.);
        Some(from + (to - from) * self.done(at))
    }

    /// How much of the change of a day is done, from 0 to 1.
    fn done(&self, at: usize) -> f32 {
        let Some(since) = self.since.get() else { return 1. };
        let (week, day) = self.grid().place(at).unwrap_or_default();
        let begins = week as f32 * LATER.0 + day as f32 * LATER.1;
        ease_out(part(since, begins, begins + CHANGE))
    }

    /// The nodes in the root.
    fn parts(&self) -> Vec<El> {
        let source = self.source();
        let (theme, options, grid) = (source.theme.get(), source.options.get(), self.grid());
        let size = small(&theme);
        let word =
            |words: String| text(words).whitespace_nowrap().text_size(size).line_height(LINE).text_color(theme.muted);
        let (paints, wakes, sized) = (self.me.clone(), self.me.clone(), self.me.clone());
        let face = canvas(move |c: &mut Canvas| {
            if let Some(state) = paints.upgrade() {
                state.paint(c);
            }
        });
        let face = face.slot(&self.face).ignore_pointer().absolute().left(0.).right(0.).top(HEAD).bottom(0.);
        let face = face.animate_own(Duration::ZERO, move |ui, _, _| {
            if let Some(state) = wakes.upgrade() {
                state.wake(ui);
            }
        });

        // The first days of the months that begin here, and the first one of all.
        let first = source.first.get();
        let begins = (0..grid.count).filter(|&at| at == 0 || first.plus_days(at as i64).day() == 1);
        let months: Vec<(usize, Slot)> = begins.map(|at| (at, Slot::default())).collect();
        let names = months.iter().map(|(at, slot)| {
            let month = usize::from(first.plus_days(*at as i64).month()) - 1;
            word(options.months[month].clone()).slot(slot).absolute().left(0.).top(0.).opacity(0.)
        });
        let names: Vec<El> = names.collect();
        self.months.replace(months);
        let area = div()
            .slot(&self.grid)
            .relative()
            .flex_1()
            .min_w_0()
            .h(HEAD + WEEK as f32 * grid.pitch)
            .children(names)
            .child(face)
            .child(on_size(move |ui, size| {
                if let Some(state) = sized.upgrade()
                    && state.width.replace(size.w) != size.w
                {
                    state.fit(ui);
                }
            }));

        // Every second day has its name, as there is no room for all.
        let days = self.days.iter().enumerate().step_by(2).map(|(row, slot)| {
            let day = if options.sunday_first { (row + 6) % WEEK } else { row };
            let name = word(options.weekdays[day].clone()).slot(slot);
            div().relative().h(0.).flex_row().items_center().child(name)
        });
        let days = div().flex_col().flex_shrink_0().children(days.collect::<Vec<_>>());
        let main = div().access_hidden().flex_row().gap(ASIDE).child(days).child(area);

        let legend = source.legend.get().as_ref().clone().map(|[less, more]| {
            let side = 12.;
            let colors = STEPS.map(|step| div().size(side).rounded(side * ROUND).bg(self.ink(&theme, step)));
            let row = div().access_hidden().flex_row().items_center().gap(4.).pt(12.);
            row.child(word(less).pr(4.)).children(colors).child(word(more).pl(4.))
        });
        [Some(main), legend, Some(self.tip.el(&theme))].into_iter().flatten().collect()
    }

    /// The colour of a day that is so strong.
    fn ink(&self, theme: &Theme, strong: f32) -> Color {
        let empty = theme.surface.lerp(theme.muted, 0.15);
        let color = self.color();
        let pale = theme.surface.lerp(color, STEPS[1]);
        // From none to the first step it goes from grey to the colour.
        if strong < STEPS[1] { empty.lerp(pale, strong / STEPS[1]) } else { theme.surface.lerp(color, strong) }
    }

    /// Puts the names where the days are, for the width that there is.
    fn fit(&self, ui: &mut Ui) {
        let grid = self.grid();
        if let Some(area) = self.grid.get() {
            ui.set_style(area, |s| s.size.height = Dimension::Length(HEAD + WEEK as f32 * grid.pitch));
        }
        let source = self.source();
        let (options, first) = (source.options.get(), source.first.get());
        let size = small(&source.theme.get());
        for (row, slot) in self.days.iter().enumerate() {
            if let Some(id) = slot.get() {
                let y = HEAD + grid.pitch * (row as f32 + (1. - GAP) / 2.);
                ui.set_paint(id, |p| p.transform.translate = point(0., y));
            }
        }
        let months = self.months.borrow();
        let name = |at: usize| &options.months[usize::from(first.plus_days(at as i64).month()) - 1];
        // About as wide as the words are. Where a month is narrower than its name, all have three letters.
        let wide = |letters: usize| letters as f32 * size * 0.6 + 6.;
        let longest = months.iter().map(|&(at, _)| name(at).chars().count()).max().unwrap_or(0);
        let letters = if wide(longest) > 4. * grid.pitch { 3 } else { longest };
        let mut free = 0.;
        for (at, slot) in &*months {
            let Some(id) = slot.get() else { continue };
            let words: String = name(*at).chars().take(letters).collect();
            // A month has its name over the first week that it begins in.
            let place = grid.place(*at).filter(|_| *at > 0 || grid.before < WEEK);
            let x = place.map(|(week, _)| week as f32 * grid.pitch);
            let width = wide(words.chars().count());
            // The first month goes when the next one begins before its name ends.
            let next = months.iter().filter(|(other, _)| other > at).find_map(|&(other, _)| grid.place(other));
            let is_cut = *at == 0 && next.is_some_and(|(week, _)| (week as f32 * grid.pitch) < width);
            let fits = x.filter(|&x| x >= free && x + width - 6. <= self.width.get() && !is_cut);
            ui.set_text(id, &words);
            ui.set_paint(id, |p| {
                p.opacity = f32::from(u8::from(fits.is_some()));
                p.transform.translate = point(x.unwrap_or(0.), 0.);
            });
            if let Some(x) = fits {
                free = x + width;
            }
        }
        self.draw(ui);
    }

    /// Moves on until nothing does.
    fn wake(&self, ui: &mut Ui) {
        let (Some(face), Some(state)) = (self.face.get(), self.me.upgrade()) else { return };
        let moves = self.moves.borrow().clone();
        roll(ui, face, &moves, Rc::new(move |ui, _: NodeId, secs| state.step(ui, secs)));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut spot, mut near) = (self.spot.get(), self.near.get());
        match secs {
            Some(secs) => {
                spot.iter_mut().for_each(|spot| spot.step(secs, 30., 1.));
                near.step(secs, 20., 1.);
                let last = self.grid().weeks() as f32 * LATER.0 + WEEK as f32 * LATER.1 + CHANGE;
                self.since.set(self.since.get().map(|since| since + secs).filter(|&since| since < last));
            }
            None => {
                spot.iter_mut().for_each(Spring::jump);
                near.jump();
                self.since.set(None);
            }
        }
        let rests = [spot[0].rests(0.1), spot[1].rests(0.1), near.rests(0.004)];
        self.spot.set(spot);
        self.near.set(near);
        self.draw(ui);
        rests.contains(&false) || self.since.get().is_some()
    }

    /// Draws the days as they are, with the words over the marked one.
    fn draw(&self, ui: &mut Ui) {
        if let Some(face) = self.face.get() {
            ui.repaint(face);
        }
        let (Some(root), Some(area)) = (self.root.get(), self.offset(ui)) else { return };
        let (room, [x, y]) = (ui.layout_size(root).unwrap_or_default(), self.spot.get());
        let grid = self.grid();
        let at = point(area.x + x.now, area.y + HEAD + y.now);
        self.tip.put(ui, at, grid.pitch * 0.5 + 7., room, self.near.get().now);
    }

    /// Where the grid with its names is in the root.
    fn offset(&self, ui: &Ui) -> Option<Point> {
        let (root, area) = (ui.bounds(self.root.get()?)?, ui.bounds(self.grid.get()?)?);
        Some(point(area.x - root.x, area.y - root.y))
    }

    fn date(&self, at: usize) -> Date {
        self.source().first.get().plus_days(at as i64)
    }

    /// Says what was on the day `at`, and marks it.
    fn show(&self, ui: &mut Ui, at: Option<usize>) {
        self.marked.set(at);
        let source = self.source();
        let value = at.and_then(|at| source.values.get().get(at).copied());
        let words = at.zip(value).map(|(at, value)| match &*source.format.get() {
            Some(format) => format(self.date(at), value),
            None => format!("{}: {value}", source.options.get().words(self.date(at))),
        });
        tell(ui, &self.root, words.as_deref().unwrap_or(""), "");
        let mut near = self.near.get();
        near.aim = f32::from(u8::from(words.is_some()));
        if let (Some(words), Some(to)) = (&words, at.and_then(|at| self.grid().middle(at))) {
            self.tip.say(ui, words, "");
            // From nowhere it comes up in its place, and does not fly in.
            let is_new = near.now < 0.05;
            let mut spot = self.spot.get();
            for (spot, to) in spot.iter_mut().zip([to.x, to.y]) {
                spot.aim = to;
                if is_new {
                    spot.jump();
                }
            }
            self.spot.set(spot);
        }
        self.near.set(near);
    }

    fn pick(&self, ui: &mut Ui) {
        let source = self.source();
        if let (Some(at), Some(on_pick)) = (self.marked.get(), &*source.on_pick.borrow()) {
            on_pick.call(ui, self.date(at));
        }
    }

    /// Shows what the app has given it now. The days began with `before` until now. With `anew` it also looks another way.
    fn renew(&self, ui: &mut Ui, before: Date, anew: bool) {
        let first = self.source().first.get();
        let (to, count) = (self.strengths(), self.to.borrow().len());
        let by = first.days() - before.days();
        let kept = |at: usize| usize::try_from(at as i64 + by).ok().filter(|&at| at < count);
        let from: Vec<f32> = (0..to.len()).map(|at| kept(at).and_then(|at| self.now(at)).unwrap_or(0.)).collect();
        let is_same = by == 0 && to == *self.to.borrow() && self.since.get().is_none();
        let marked = self.marked.get().and_then(|at| usize::try_from(at as i64 - by).ok()).filter(|&at| at < to.len());
        if anew || by != 0 || to.len() != count {
            self.from.replace(from);
            self.to.replace(to);
            self.remake(ui);
        } else {
            self.from.replace(from);
            self.to.replace(to);
        }
        if !is_same {
            self.since.set(Some(0.));
            self.comes.set(false);
        }
        self.show(ui, marked);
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
        self.fit(ui);
    }

    fn paint(&self, c: &mut Canvas) {
        let source = self.source();
        let (theme, grid) = (source.theme.get(), self.grid());
        let cell = grid.pitch * (1. - GAP);
        let ([x, y], near) = (self.spot.get(), self.near.get().now);
        // A day is drawn over those beside it when it is larger, so the marked one comes last.
        let marked = self.marked.get();
        let order = (0..grid.count).filter(|&at| Some(at) != marked).chain(marked);
        let today = source.options.get().today.map(|today| today.days() - source.first.get().days());
        let mut ring = (Rect::default(), Color::TRANSPARENT);
        for at in order {
            let (Some(middle), Some(strong)) = (grid.middle(at), self.now(at)) else { continue };
            let far = (middle.x - x.now).hypot(middle.y - y.now) / (grid.pitch * NEAR);
            let close = (1. - far * far).max(0.) * near;
            let grown = if self.comes.get() { self.done(at) } else { 1. };
            let side = cell * (1. + SWELL * close * close) * grown;
            let place = Rect::new(middle.x - side / 2., middle.y - side / 2., side, side);
            c.rounded_rect(place, Corners::all(side * ROUND), self.ink(&theme, strong));
            if Some(at) == marked {
                ring = (place, theme.text.opacity(near));
            } else if today == Some(at as i64) && ring.1.a == 0. {
                ring = (place, theme.muted);
            }
        }
        let (place, ink) = ring;
        c.outline(place, Corners::all(place.w * ROUND), 1.5, ink);
    }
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
        let area = self.offset(ui)?;
        let at = self.grid().at(point(p.x - area.x, p.y - area.y - HEAD))?;
        self.to.borrow().get(at).copied().flatten().map(|_| at)
    }

    /// The last day that has a value: today, most of the time.
    fn first(&self) -> Option<usize> {
        self.to.borrow().iter().rposition(Option::is_some)
    }

    fn walk(&self, key: &str, at: usize) -> Option<usize> {
        let (to, grid) = (self.to.borrow(), self.grid());
        let has = |at: usize| to.get(at).copied().flatten().is_some() && grid.place(at).is_some();
        let step = |by: isize| at.checked_add_signed(by).filter(|&at| has(at)).unwrap_or(at);
        match key {
            "left" => Some(step(-(WEEK as isize))),
            "right" => Some(step(WEEK as isize)),
            "up" => Some(step(-1)),
            "down" => Some(step(1)),
            "home" => (0..to.len()).find(|&at| has(at)),
            "end" => (0..to.len()).rfind(|&at| has(at)),
            _ => None,
        }
    }
}

impl Lasting for State {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let source = next.source();
        source.shown_by.replace(Rc::downgrade(self));
        let before = self.source.replace(source.clone());
        // The same days have shown their changes already.
        if Rc::ptr_eq(&before, &source) {
            return;
        }
        let anew = before.theme.get() != source.theme.get()
            || before.options.get() != source.options.get()
            || before.legend.get() != source.legend.get()
            || before.color.get() != source.color.get();
        self.renew(ui, before.first.get(), anew);
    }
}

#[cfg(test)]
mod tests {
    use organza::point;

    use super::{Grid, PITCHES};

    #[test]
    fn each_day_that_shows_is_found_where_it_is_drawn() {
        for before in 0..7 {
            for width in [40., 200., 531., 900., 4000.] {
                let grid = Grid { pitch: 16., before, skipped: 0, count: 365 }.fit(width);
                assert!((PITCHES.0..=PITCHES.1).contains(&grid.pitch));
                let mut shown = 0;
                for at in 0..365 {
                    let Some(middle) = grid.middle(at) else { continue };
                    shown += 1;
                    assert_eq!(grid.at(middle), Some(at));
                    assert!(middle.x < width.max(PITCHES.0), "{at} in {width}");
                }
                assert!(shown > 0 && grid.middle(364).is_some(), "the last days are there in {width}");
            }
        }
    }

    #[test]
    fn beside_the_days_there_is_none() {
        let grid = Grid { pitch: 10., before: 3, skipped: 0, count: 10 };
        let at = |x: f32, y: f32| grid.at(point(x, y));
        assert_eq!(
            [at(5., 5.), at(5., 35.), at(15., 55.), at(15., 65.), at(25., 5.)],
            [None, Some(0), Some(9), None, None]
        );
        assert_eq!([at(-1., 35.), at(5., -1.), at(5., 75.)], [None; 3]);
    }
}
