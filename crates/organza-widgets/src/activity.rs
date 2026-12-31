//! Activity grids: how much was done on each day of a year or a few months.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Corners, El, Key, Lasting, Local, NodeId, Point, Rect, Role, Slot, Ui, canvas, div,
    point, text,
};

use crate::effects::follow::{Moves, Spring};
use crate::effects::{ease_out, part};
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::Given;
use crate::{Date, Theme};

/// The way from one day to the next where there is room, and where the days are as small as they get.
const PITCH: f32 = 15.;
const LEAST: f32 = 10.;
/// The side of a day as a share of that way, and the rounding of its corners as a share of its side.
const DAY: f32 = 0.8;
const ROUND: f32 = 0.25;
/// The height of the row with the months, and the width of the column with the days of the week.
const MONTHS: f32 = 20.;
const NAMES: f32 = 32.;
/// The room around the ring of the marked day, so that it is not cut off at the edge.
const EDGE: f32 = 3.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.8;
/// How strong the four colours of a day are.
const STRONG: [f32; 4] = [0.28, 0.5, 0.75, 1.];
/// How many seconds a day takes to change, and how much later that of the next week and the next row begins.
const CHANGE: f32 = 0.42;
const LATER: (f32, f32) = (0.013, 0.024);
/// How many weeks around the pointer the days swell, and by how much.
const NEAR: f32 = 2.6;
const SWELL: f32 = 0.22;

type Words = Box<dyn Fn(Date, u32) -> String>;

/// The words around a [`Theme::activity_grid`], and which day its weeks start with.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityOptions {
    /// Whether the week starts on Sunday and not on Monday.
    pub sunday_first: bool,
    /// The names of the months from January on, which stand over the grid. By default short ones in English.
    pub months: [String; 12],
    /// The names of the days of the week from Monday on. Every second one stands beside the grid.
    pub weekdays: [String; 7],
    /// What stands at the two ends of the row that explains the colours.
    pub ends: [String; 2],
    /// The colour of the busiest days. The accent colour of the theme without it.
    pub color: Option<Color>,
    /// Today, which gets a ring.
    pub today: Option<Date>,
}

impl Default for ActivityOptions {
    fn default() -> ActivityOptions {
        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        ActivityOptions {
            sunday_first: false,
            months: months.map(String::from),
            weekdays: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(String::from),
            ends: ["Less", "More"].map(String::from),
            color: None,
            today: None,
        }
    }
}

/// The days that a grid shows.
#[derive(PartialEq)]
struct Days {
    first: Date,
    counts: Vec<u32>,
    /// How many places of the first week come before the first day.
    before: usize,
    /// From these counts on, not including them, a day has the next stronger colour.
    limits: [u32; 3],
}

impl Days {
    fn new(first: Date, counts: Vec<u32>, options: &ActivityOptions) -> Days {
        let weekday = usize::from(first.weekday());
        let before = if options.sunday_first { (weekday + 1) % 7 } else { weekday };
        let mut busy: Vec<u32> = counts.iter().copied().filter(|&count| count > 0).collect();
        busy.sort_unstable();
        // A quarter of the busy days has each colour, so that one day with very many does not make the others pale.
        let limits =
            [1, 2, 3].map(|quarter| busy.get((busy.len() * quarter / 4).saturating_sub(1)).copied().unwrap_or(0));
        Days { first, counts, before, limits }
    }

    fn weeks(&self) -> usize {
        (self.before + self.counts.len()).div_ceil(7)
    }

    fn date(&self, day: usize) -> Date {
        self.first.plus_days(day as i64)
    }

    /// The left top corner of a day, where the way from one to the next is `pitch`.
    fn place(&self, day: usize, pitch: f32) -> Point {
        let at = self.before + day;
        point(EDGE + (at / 7) as f32 * pitch, EDGE + (at % 7) as f32 * pitch)
    }

    /// The day under a point of the grid. The room between two belongs to them.
    fn under(&self, p: Point, pitch: f32) -> Option<usize> {
        let place = |v: f32| ((v - EDGE + pitch * (1. - DAY) / 2.) / pitch).floor();
        let (week, row) = (place(p.x), place(p.y));
        if week < 0. || !(0. ..7.).contains(&row) {
            return None;
        }
        (week as usize * 7 + row as usize).checked_sub(self.before).filter(|&day| day < self.counts.len())
    }

    /// Which of the colours a day has. None for one on which nothing was done.
    fn strength(&self, day: usize) -> Option<usize> {
        let count = self.counts[day];
        (count > 0).then(|| self.limits.iter().filter(|&&limit| count > limit).count())
    }

    /// The same as a share of the colour of the busiest days.
    fn strong(&self, day: usize) -> f32 {
        self.strength(day).map_or(0., |strength| STRONG[strength.min(3)])
    }

    /// How much later than a week the next one changes: a few years take no longer than one.
    fn later(&self) -> f32 {
        LATER.0.min(50. * LATER.0 / self.weeks().max(1) as f32)
    }

    /// The width of the grid, and its height.
    fn size(&self, pitch: f32) -> [f32; 2] {
        [self.weeks().max(1), 7].map(|days| (days as f32 - 1. + DAY) * pitch + 2. * EDGE)
    }

    /// The first week of each month with its month, where there is room for the name.
    fn months(&self) -> Vec<(usize, usize)> {
        let mut months: Vec<(usize, usize)> = Vec::new();
        for day in 0..self.counts.len() {
            let date = self.date(day);
            if day == 0 || date.day() == 1 {
                let week = if day == 0 { 0 } else { (self.before + day).div_ceil(7) };
                // A month of which only an end shows gives way to the next one.
                if months.last().is_some_and(|&(last, _)| week < last + 3) {
                    months.pop();
                }
                months.push((week, usize::from(date.month()) - 1));
            }
        }
        months.retain(|&(week, _)| week + 2 <= self.weeks().max(2));
        months
    }
}

struct State {
    theme: Given<Theme>,
    days: Given<Days>,
    words: Given<Words>,
    options: Given<ActivityOptions>,
    /// The way from one day to the next.
    pitch: Cell<f32>,
    /// How strong each day was before the last change, and the seconds since that while it goes on.
    from: RefCell<Vec<f32>>,
    since: Cell<Option<f32>>,
    /// Whether that change is the first one, in which the days grow in.
    comes: Cell<bool>,
    /// Where the days swell, and how much.
    spot: Cell<[Spring; 2]>,
    near: Cell<Spring>,
    moves: Moves,
    /// The day whose words show.
    at: Cell<Option<usize>>,
    /// Whether it has not been laid out yet. Then it shows the last weeks.
    is_new: Cell<bool>,
    root: Slot,
    view: Slot,
    column: Slot,
    grid: Slot,
    tip: Slot,
    says: Slot,
    me: Weak<State>,
}

impl State {
    /// Shows the words of a day, or puts them away.
    fn mark(&self, ui: &mut Ui, at: Option<usize>) {
        if self.at.replace(at) != at {
            self.show(ui);
            self.wake(ui);
        }
    }

    /// How strong a day is drawn now.
    fn now(&self, day: usize) -> f32 {
        let (days, from) = (self.days.get(), self.from.borrow());
        let (from, to) = (from.get(day).copied().unwrap_or(0.), days.strong(day));
        from + (to - from) * self.done(day)
    }

    /// How much of the change of a day is done, from 0 to 1.
    fn done(&self, day: usize) -> f32 {
        let Some(since) = self.since.get() else { return 1. };
        let (days, at) = (self.days.get(), self.days.get().before + day);
        let begins = (at / 7) as f32 * days.later() + (at % 7) as f32 * LATER.1;
        ease_out(part(since, begins, begins + CHANGE))
    }

    /// Moves on until nothing does.
    fn wake(&self, ui: &mut Ui) {
        let (Some(grid), Some(state)) = (self.grid.get(), self.me.upgrade()) else { return };
        roll(ui, grid, &self.moves, Rc::new(move |ui, _: NodeId, secs| state.step(ui, secs)));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut spot, mut near) = (self.spot.get(), self.near.get());
        if let Some(day) = self.at.get() {
            let (place, half) = (self.days.get().place(day, self.pitch.get()), self.pitch.get() * DAY / 2.);
            // From nowhere it comes up in its place, and does not fly in.
            let is_new = near.now < 0.05;
            for (spot, to) in spot.iter_mut().zip([place.x + half, place.y + half]) {
                spot.aim = to;
                if is_new {
                    spot.jump();
                }
            }
        }
        near.aim = f32::from(u8::from(self.at.get().is_some()));
        match secs {
            Some(secs) => {
                spot.iter_mut().for_each(|spot| spot.step(secs, 30., 1.));
                near.step(secs, 20., 1.);
                let last = self.days.get().weeks() as f32 * self.days.get().later() + 7. * LATER.1 + CHANGE;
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
        self.grid.get().into_iter().for_each(|id| ui.repaint(id));
        rests.contains(&false) || self.since.get().is_some()
    }

    /// Makes the days as large as there is room for all weeks, between the least and the usual size.
    fn fit(&self, ui: &mut Ui) {
        let (Some(view), Some(column), Some(grid)) = (self.view.get(), self.column.get(), self.grid.get()) else {
            return;
        };
        let Some(room) = ui.layout_size(view) else { return };
        let days = self.days.get();
        let weeks = days.weeks().max(1) as f32 - 1. + DAY;
        // A hair less, so that all of them never scroll by a part of a pixel.
        let pitch = ((room.w - 2. * EDGE - 0.02) / weeks).clamp(LEAST, PITCH);
        let [width, height] = days.size(pitch).map(Dimension::Length);
        ui.set_style(column, |s| s.size.width = width);
        ui.set_style(grid, |s| s.size.height = height);
        if self.pitch.replace(pitch) != pitch {
            ui.repaint(grid);
            self.show(ui);
        }
    }

    fn show(&self, ui: &mut Ui) {
        let days = self.days.get();
        let shown = self
            .at
            .get()
            .map(|day| (days.place(day, self.pitch.get()), (self.words.get())(days.date(day), days.counts[day])));
        if let Some(root) = self.root.get() {
            let value = shown.as_ref().map_or(AccessValue::None, |(_, words)| AccessValue::Text(words.clone()));
            ui.set_access(root, |a| a.value = value);
        }
        let (Some(tip), Some(says)) = (self.tip.get(), self.says.get()) else { return };
        ui.set_text(says, shown.as_ref().map_or("", |(_, words)| words));
        let Some((place, _)) = shown else {
            return ui.set_style(tip, |s| {
                s.display = Display::None;
                (s.inset.left, s.inset.bottom) = (LengthPercentageAuto::Auto, LengthPercentageAuto::Auto);
            });
        };
        let past = self.view.get().and_then(|view| ui.scroll_x(view)).unwrap_or(0.);
        let length = LengthPercentageAuto::Length;
        ui.set_style(tip, |s| {
            s.display = Display::Flex;
            s.inset.left = length(NAMES + place.x - past + self.pitch.get() * DAY / 2.);
            // It stands over the day.
            s.inset.bottom = length(-(MONTHS + place.y) + 6.);
        });
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let Some(last) = self.days.get().counts.len().checked_sub(1) else { return false };
        let at = self.at.get().unwrap_or(last);
        let to = match key.name.as_str() {
            "left" => at.checked_sub(7).unwrap_or(at),
            "right" => {
                if at + 7 <= last {
                    at + 7
                } else {
                    at
                }
            }
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(last),
            "home" => 0,
            "end" => last,
            "escape" if self.at.get().is_some() => {
                self.mark(ui, None);
                return true;
            }
            _ => return false,
        };
        self.reveal(ui, to);
        self.mark(ui, Some(to));
        // A press may have given it the focus. From now on the focus shows, and the words go with it.
        self.root.get().into_iter().for_each(|id| ui.focus_visible(id));
        true
    }

    /// Scrolls the week of `day` into view.
    fn reveal(&self, ui: &mut Ui, day: usize) {
        let Some(view) = self.view.get() else { return };
        let (Some(at), Some(size)) = (ui.scroll_x(view), ui.layout_size(view)) else { return };
        let pitch = self.pitch.get();
        let left = self.days.get().place(day, pitch).x;
        let to = at.min(left - pitch).max(left + 2. * pitch - size.w);
        if to != at {
            ui.scroll_to_x(view, to);
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let (theme, days, options) = (self.theme.get(), self.days.get(), self.options.get());
        let (pitch, [x, y], near) = (self.pitch.get(), self.spot.get(), self.near.get().now);
        let color = options.color.unwrap_or(theme.accent);
        // One that is larger lies over those beside it, so the marked one comes last.
        let marked = self.at.get();
        let order = (0..days.counts.len()).filter(|&day| Some(day) != marked).chain(marked);
        let today = options.today.map(|today| today.days() - days.first.days());
        // There is always a ring, as a grid that keeps the number of its shapes costs less to draw again.
        let mut ring = (Rect::default(), 0., Color::TRANSPARENT);
        for day in order {
            let (corner, half) = (days.place(day, pitch), pitch * DAY / 2.);
            let middle = point(corner.x + half, corner.y + half);
            let far = (middle.x - x.now).hypot(middle.y - y.now) / (pitch * NEAR);
            let close = (1. - far * far).max(0.) * near;
            let grown = if self.comes.get() { self.done(day) } else { 1. };
            let side = 2. * half * (1. + SWELL * close * close) * grown;
            let place = Rect::new(middle.x - side / 2., middle.y - side / 2., side, side);
            c.rounded_rect(place, Corners::all(side * ROUND), theme.day_color(color, self.now(day)));
            if Some(day) == marked {
                let around = Rect::new(place.x - 1.5, place.y - 1.5, side + 3., side + 3.);
                ring = (around, side * ROUND + 1.5, theme.text);
            } else if today == Some(day as i64) && ring.2.a == 0. {
                ring = (place, side * ROUND, theme.muted);
            }
        }
        c.outline(ring.0, Corners::all(ring.1), 1.5, ring.2);
    }
}

impl Lasting for State {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.theme.take(&next.theme);
        self.words.take(&next.words);
        self.options.take(&next.options);
        if *self.days.get() != *next.days.get() {
            let (days, by) = (self.days.get(), next.days.get().first.days() - self.days.get().first.days());
            // Each day goes on from the colour that it has.
            let old = |day: usize| usize::try_from(day as i64 + by).ok().filter(|&day| day < days.counts.len());
            let from = (0..next.days.get().counts.len()).map(|day| old(day).map_or(0., |day| self.now(day)));
            let from: Vec<f32> = from.collect();
            self.days.take(&next.days);
            // Those that still come in come in with what is new.
            if !(self.comes.get() && self.since.get().is_some()) {
                self.from.replace(from);
                self.since.set(Some(0.));
                self.comes.set(false);
            }
            self.wake(ui);
        }
        if self.at.get().is_some_and(|at| at >= self.days.get().counts.len()) {
            self.at.set(None);
        }
        self.grid.get().into_iter().for_each(|id| ui.repaint(id));
        self.fit(ui);
        self.show(ui);
    }
}

impl Theme {
    /// The colour of a day that is so strong, from 0 to 1, where the busiest have `color`.
    fn day_color(&self, color: Color, strong: f32) -> Color {
        let rest = self.border.opacity(0.4);
        let least = STRONG[0];
        // A day that changes goes from the grey of a day of rest to the palest colour first.
        if strong < least {
            rest.lerp(self.surface.lerp(color, least), strong / least)
        } else {
            self.surface.lerp(color, strong)
        }
    }

    /// The days from `first` on as small squares, one week beside the other, each the stronger in the accent colour the
    /// more was done on it: `counts` says how much, day after day. For habits, commits or orders over a year. The colours
    /// are shared out so that a quarter of the busy days has each. The pointer over a day shows what `words` makes of it,
    /// and so do the arrow keys, which go by days and weeks, Home and End: a screen reader says it. Where the page is
    /// narrow the days are smaller, and in a still narrower one it scrolls sideways and shows the last weeks at first. The
    /// days grow in one after the other, swell around the pointer, and go to their new colours when a view draws them with
    /// other counts. Give it an `access_label` with what it counts.
    ///
    /// ```
    /// use organza_widgets::{ActivityOptions, Date, Theme};
    ///
    /// let first = Date::new(2026, 1, 1).unwrap();
    /// let runs = (0..365).map(|day| (day * 7 % 5) as u32);
    /// let words = |date: Date, count: u32| format!("{count} km on {date}");
    /// let year = Theme::light().activity_grid(first, runs, &ActivityOptions::default(), words);
    /// let year = year.access_label("Running in 2026");
    /// # let _ = year;
    /// ```
    pub fn activity_grid(
        &self,
        first: Date,
        counts: impl IntoIterator<Item = u32>,
        options: &ActivityOptions,
        words: impl Fn(Date, u32) -> String + 'static,
    ) -> El {
        let days = Days::new(first, counts.into_iter().collect(), options);
        let [width, height] = days.size(PITCH);
        let color = options.color.unwrap_or(self.accent);
        let small = self.text_size * SMALL;
        let small_text = |words: &str| {
            text(words).whitespace_nowrap().text_size(small).line_height(PITCH).text_color(self.muted).access_hidden()
        };
        // A share of the width, as the weeks are.
        let weeks = days.weeks().max(1) as f32;
        let months = days.months().into_iter().map(|(week, month)| {
            let left = LengthPercentageAuto::Percent(week as f32 / weeks);
            small_text(&options.months[month]).absolute().top(0.).style(|s| s.inset.left = left)
        });
        let months = div().absolute().left(EDGE).right(0.).top(0.).children(months.collect::<Vec<_>>());
        let months = div().relative().h(MONTHS).child(months);
        let state = Rc::new_cyclic(|me| State {
            theme: Given::new(self.clone()),
            days: Given::new(days),
            words: Given::new(Box::new(words)),
            options: Given::new(options.clone()),
            pitch: Cell::new(PITCH),
            from: RefCell::default(),
            since: Cell::new(Some(0.)),
            comes: Cell::new(true),
            spot: Cell::default(),
            near: Cell::default(),
            moves: Moves::default(),
            at: Cell::new(None),
            is_new: Cell::new(true),
            root: Slot::default(),
            view: Slot::default(),
            column: Slot::default(),
            grid: Slot::default(),
            tip: Slot::default(),
            says: Slot::default(),
            me: me.clone(),
        });
        let shared = Local::of(&state);
        let (drawn, moved, left, pressed) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let (scrolled, keys, focused, sized) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let grid = canvas(move |c: &mut Canvas| drawn.get().paint(c))
            .slot(&state.grid)
            .w_full()
            .h(height)
            .on_move(move |ui, _, p| {
                if !ui.pointer_is_finger() {
                    let state = moved.get();
                    state.mark(ui, state.days.get().under(p, state.pitch.get()));
                }
            })
            .on_hover(move |ui, _, on| {
                // A finger that is gone leaves the words that it asked for.
                if !on && !ui.pointer_is_finger() {
                    left.get().mark(ui, None);
                }
            })
            .on_any_press(move |ui, _, event| {
                if ui.pointer_is_finger() {
                    let state = pressed.get();
                    let day = state.days.get().under(event.local, state.pitch.get());
                    state.mark(ui, day.filter(|_| day != state.at.get()));
                }
            });
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .on_scroll(move |ui, _| scrolled.get().show(ui))
            .on_scroll_metrics(move |ui, view, _| {
                let state = sized.get();
                state.fit(ui);
                if state.is_new.replace(false) {
                    ui.layout();
                    ui.scroll_to_x(view, f32::MAX);
                    state.wake(ui);
                }
            })
            .child(div().slot(&state.column).flex_col().flex_shrink_0().w(width).child(months).child(grid));
        let names = (0..7).map(|row| {
            let weekday = if options.sunday_first { (row + 6) % 7 } else { row };
            // Every second one, as they are higher than a day. Each has a seventh of the height.
            let name = small_text(if row % 2 == 0 { &options.weekdays[weekday] } else { "" }).flex_shrink_0();
            div().flex_1().min_h_0().flex_row().items_center().child(name)
        });
        // They take the height that the days have, and give it none.
        let names =
            div().absolute().left(0.).right(0.).top(MONTHS + EDGE - 1.).bottom(EDGE - 1.).flex_col().children(names);
        let names = div().relative().flex_shrink_0().w(NAMES).child(names);
        let side = PITCH * DAY;
        let samples = [0., STRONG[0], STRONG[1], STRONG[2], STRONG[3]]
            .map(|strong| div().size(side).rounded(side * ROUND).bg(self.day_color(color, strong)));
        let legend = div()
            .access_hidden()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(PITCH - side)
            .child(small_text(&options.ends[0]).pr(4.))
            .children(samples)
            .child(small_text(&options.ends[1]).pl(4.));
        let says = text("")
            .slot(&state.says)
            .flex_shrink_0()
            .whitespace_nowrap()
            .text_size(small)
            .text_color(self.text)
            .px(8.)
            .py(4.)
            .rounded(self.radius)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .shadow(Color::BLACK.opacity(0.15), point(0., 2.), 8., 0.);
        // At the top of the grid and without a size, so that the words stand over the middle of a day.
        let tip = div().slot(&state.tip).hidden().absolute().w(0.).flex_row().justify_center().child(says);
        let tips = div().access_hidden().ignore_pointer().absolute().left(0.).top(0.).w(0.).h(0.).child(tip);
        div()
            .local(&shared)
            .slot(&state.root)
            .role(Role::Image)
            .focusable()
            .focus_ring(self.focus, 2., 4.)
            .rounded(self.radius)
            .relative()
            .flex_col()
            .gap(6.)
            .w_full()
            .max_w(NAMES + width)
            .min_w_0()
            .disabled_opacity(DISABLED)
            .child(div().flex_row().child(names).child(view))
            .child(legend)
            .child(tips)
            .on_focus_visible(move |ui, _, on| {
                let state = focused.get();
                let last = state.days.get().counts.len().checked_sub(1);
                let at = state.at.get().or(last).filter(|_| on);
                at.into_iter().for_each(|day| state.reveal(ui, day));
                state.mark(ui, at);
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, El, Ui, View, point, rgb, size};

    use super::{ActivityOptions, Days, EDGE, LEAST, MONTHS, NAMES, PITCH};
    use crate::test_support::*;
    use crate::{Date, Theme};

    fn day(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    /// The days from Thursday, 1 January 2026, on.
    fn grid(count: usize) -> El {
        let words = |date: Date, count: u32| format!("{count} on {date}");
        Theme::light().activity_grid(
            day(2026, 1, 1),
            (0..count as u32).map(|i| i % 5),
            &ActivityOptions::default(),
            words,
        )
    }

    fn said(ui: &Ui) -> String {
        match &ui.access_tree()[0].value {
            AccessValue::Text(words) => words.clone(),
            _ => String::new(),
        }
    }

    /// The middle of the day in this week and row.
    fn place(week: usize, row: usize) -> organza::Point {
        let middle = |at: usize| EDGE + at as f32 * PITCH + 6.;
        point(NAMES + middle(week), MONTHS + middle(row))
    }

    #[test]
    fn a_day_lies_in_the_row_of_its_weekday() {
        let monday = Days::new(day(2026, 1, 1), vec![0; 365], &ActivityOptions::default());
        assert_eq!((monday.before, monday.weeks()), (3, 53));
        let sunday = ActivityOptions { sunday_first: true, ..Default::default() };
        assert_eq!(Days::new(day(2026, 1, 4), vec![0; 7], &sunday).before, 0);
        for at in [0, 3, 4, 100, 364] {
            let p = monday.place(at, 11.);
            assert_eq!(monday.under(point(p.x + 4., p.y + 4.), 11.), Some(at));
        }
        assert_eq!((monday.under(point(6., 6.), 15.), monday.under(point(6., 200.), 15.)), (None, None));
    }

    #[test]
    fn a_quarter_of_the_busy_days_has_each_colour() {
        let options = ActivityOptions::default();
        let days = Days::new(day(2026, 1, 1), vec![0, 1, 2, 3, 4, 5, 6, 7, 9000], &options);
        let strong: Vec<_> = (0..9).map(|at| days.strength(at)).collect();
        assert_eq!(strong, [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(3), Some(3)]);
        let alike = Days::new(day(2026, 1, 1), vec![2, 0, 2], &options);
        assert_eq!([0, 1, 2].map(|at| alike.strength(at)), [Some(0), None, Some(0)]);
    }

    #[test]
    fn a_month_stands_over_its_first_whole_week_when_there_is_room() {
        let options = ActivityOptions::default();
        let year = Days::new(day(2026, 1, 1), vec![0; 365], &options).months();
        assert_eq!((year.len(), year[0], year[1], year[11]), (12, (0, 0), (5, 1), (49, 11)));
        let late = Days::new(day(2026, 1, 25), vec![0; 60], &options).months();
        assert_eq!(late, [(2, 1), (6, 2)], "the end of January has no room");
    }

    #[test]
    fn the_pointer_and_the_keys_say_what_was_done_on_a_day() {
        let mut ui = ui_with(grid(60));
        assert_eq!(said(&ui), "");
        move_to(&mut ui, place(0, 3));
        assert_eq!(said(&ui), "0 on 2026-01-01");
        move_to(&mut ui, place(1, 1));
        assert_eq!(said(&ui), "0 on 2026-01-06");
        move_to(&mut ui, point(390., 290.));
        assert_eq!(said(&ui), "");
        tab(&mut ui);
        assert_eq!(said(&ui), "4 on 2026-03-01", "the last day");
        for (name, wanted) in [("left", "2 on 2026-02-22"), ("up", "1 on 2026-02-21"), ("home", "0 on 2026-01-01")] {
            assert!(key(&mut ui, name));
            assert_eq!(said(&ui), wanted);
        }
        key(&mut ui, "left");
        assert_eq!(said(&ui), "0 on 2026-01-01");
        key(&mut ui, "escape");
        assert_eq!(said(&ui), "");
    }

    #[test]
    fn a_narrow_one_shows_the_last_weeks_and_scrolls_to_the_marked_day() {
        let mut ui = ui_with(grid(365));
        settle(&mut ui);
        let view = child(&ui, child(&ui, widget(&ui), 0), 1);
        let end = ui.scroll_x(view).unwrap();
        assert!(end > 160., "{end}");
        tab(&mut ui);
        key(&mut ui, "home");
        assert_eq!(ui.scroll_x(view), Some(0.));
        let tip = child(&ui, child(&ui, child(&ui, widget(&ui), 2), 0), 0);
        let (b, x, y) = (ui.bounds(tip).unwrap(), NAMES + EDGE + 4., MONTHS + EDGE + 3. * LEAST);
        assert!((b.x + b.w / 2. - x).abs() < 0.6 && b.y + b.h < y, "{b:?} over {x} {y}");
    }

    #[test]
    fn it_stays_where_the_user_has_scrolled_it_when_the_page_is_drawn_again() {
        let page = View::new(0, |_: &i32, _: &View<i32>| grid(365));
        let mut ui = ui_with(page.el());
        settle(&mut ui);
        let view = child(&ui, child(&ui, widget(&ui), 0), 1);
        ui.scroll_to_x(view, 50.);
        settle(&mut ui);
        page.update(&mut ui, |count| *count += 1);
        ui.set_viewport(size(380., 300.), 1.);
        settle(&mut ui);
        assert_eq!(ui.scroll_x(view), Some(50.));
    }

    #[test]
    fn without_days_it_is_empty_and_the_keys_do_nothing() {
        let mut ui = ui_with(grid(0));
        tab(&mut ui);
        assert!(!key(&mut ui, "left"));
        assert_eq!(said(&ui), "");
    }

    /// How strong the first days are drawn, by the colour of their squares.
    fn squares(film: &Film, color: organza::Color) -> usize {
        film.drawn(|i| i.color == color.pack_premul()).len()
    }

    #[test]
    fn the_days_grow_in_and_go_on_to_other_counts_from_the_colour_they_have() {
        let ink = rgb(0xf6511d);
        let options = ActivityOptions { color: Some(ink), ends: Default::default(), ..Default::default() };
        let page = View::new(false, move |alike: &bool, _: &View<bool>| {
            let counts = (0..60).map(|day| if *alike { 2 } else { 1 + day % 4 });
            Theme::light().activity_grid(day(2026, 1, 1), counts, &options, |_, n| n.to_string())
        });
        let mut film = Film::of(page.el());
        // The last of the row that explains the colours.
        assert_eq!(squares(&film, ink), 1);
        film.go(0.3);
        assert!(film.ui.wants_frame());
        film.rest();
        assert_eq!(squares(&film, ink), 16);
        assert!(film.sleeps());
        page.update(&mut film.ui, |alike| *alike = true);
        film.go(0.1);
        film.rest();
        assert_eq!(squares(&film, ink), 1, "none is busier than another now");
        page.update(&mut film.ui, |alike| *alike = false);
        film.go(0.1);
        assert_eq!(squares(&film, ink), 1, "they are on their way");
        film.rest();
        assert_eq!((squares(&film, ink), film.sleeps()), (16, true));
    }

    #[test]
    fn the_days_swell_around_the_pointer() {
        let mut film = Film::of(grid(60));
        film.rest();
        let largest = |film: &Film| film.drawn(|i| i.rect[3] < 20.).iter().map(|i| i.rect[2]).fold(0., f32::max);
        assert_eq!(largest(&film), 12.);
        let p = place(4, 3);
        film.point_at(p.x, p.y);
        film.rest();
        assert!(largest(&film) > 14.);
        film.point_at(390., 290.);
        film.rest();
        assert_eq!((largest(&film), film.sleeps()), (12., true));
    }

    #[test]
    fn a_year_fits_where_there_is_room_for_its_least_size() {
        for (width, scrolls) in [(900., false), (650., false), (580., false), (400., true)] {
            let mut ui = Ui::new(Box::new(organza::text::FakeText::default()), size(width, 300.), 1., grid(365));
            ui.prepare();
            let root = ui.root();
            let view = child(&ui, child(&ui, root, 0), 1);
            assert_eq!(ui.scroll_x(view).unwrap() > 0., scrolls, "{width}");
        }
    }

    #[test]
    fn with_reduced_motion_the_days_are_there_at_once() {
        let mut film = Film::with_motion(grid(60), true);
        film.go(0.);
        assert!(film.sleeps());
        assert!(film.drawn(|i| (i.rect[2] - 12.).abs() < 0.01).len() >= 60);
    }
}
