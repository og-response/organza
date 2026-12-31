//! A plan by days: a bar for each task, which the user moves and makes longer, with those that follow it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, KeyModifiers, Lasting,
    Local, NodeId, Point, Rect, Role, ScrollMetrics, Size, Slot, Ui, canvas, div, point, text,
};

use super::{Grasp, REST, dashed_box, lay, restyle, rewrite, scroll_by_finger, scroll_near_edge, shadows, step};
use crate::button::ink_on;
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::outline::move_focus;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{CalendarOptions, Date, Theme, Value};

/// The least width of a day.
const LEAST: f32 = 36.;
/// The height of the names of the days, and of the names of the months over them.
const HEAD: f32 = 66.;
const MONTHS: f32 = 20.;
/// The height of a row, and of a bar in it.
const ROW: f32 = 46.;
const BAR: f32 = 34.;
const ROUND: f32 = 11.;
/// The space between a bar and the lines of its days, and between a bar and its name.
const APART: f32 = 3.;
const INSET: f32 = 13.;
/// The height of a name, and the space at its ends.
const LABEL: f32 = 22.;
const NAME: f32 = 6.;
/// The width of what the pointer takes at the end of a bar.
const GRIP: f32 = 12.;
/// How far before the end of a bar the line to the next one leaves it, and how round that is.
const BACK: f32 = 16.;
const TURN: f32 = 7.;
/// The height of the words over a bar that is carried.
const PILL: f32 = 22.;
/// What lies over what: the names of the days over the bars, and the words over those.
const OVER_BARS: i16 = 2;
const OVER_ALL: i16 = 3;

/// A task of a [`Theme::day_plan`], with a row of its own.
pub struct PlanTask {
    id: u64,
    name: String,
    color: Option<Color>,
    after: Vec<u64>,
    done: Option<f32>,
    on_open: Option<Callback<()>>,
}

impl PlanTask {
    /// A task. `id` names it in the spans of the plan: no two tasks have the same one. `name` stands on its bar, or beside a
    /// short one.
    pub fn new(id: u64, name: impl Into<String>) -> PlanTask {
        PlanTask { id, name: name.into(), color: None, after: Vec::new(), done: None, on_open: None }
    }

    /// Gives its bar another colour than the accent of the theme.
    pub fn color(mut self, color: Color) -> PlanTask {
        self.color = Some(color);
        self
    }

    /// Says that it begins only after the task `id` has ended. A line shows it, and when that task ends later, this one is
    /// moved along. It can come after several.
    pub fn after(mut self, id: u64) -> PlanTask {
        self.after.push(id);
        self
    }

    /// Shows how much of it is done, from 0 to 1.
    pub fn done(mut self, share: f32) -> PlanTask {
        self.done = Some(if share.is_finite() { share.clamp(0., 1.) } else { 0. });
        self
    }

    /// Calls `f` when the user opens the task, by a click on its bar or with Enter.
    pub fn on_open(mut self, mut f: impl FnMut(&mut Ui) + 'static) -> PlanTask {
        self.on_open = Some(Callback::new(move |ui, ()| f(ui)));
        self
    }
}

/// The days that a task of a [`Theme::day_plan`] takes: plain data, for the app to store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlanSpan {
    /// The id of the task.
    pub task: u64,
    /// Its first day.
    pub first: Date,
    /// Its last day, which is the first one for a task of one day.
    pub last: Date,
}

impl PlanSpan {
    /// The task `task` from the day `first` on, for a number of days, at least one.
    pub fn new(task: u64, first: Date, days: u32) -> PlanSpan {
        PlanSpan { task, first, last: first.plus_days(i64::from(days.max(1)) - 1) }
    }

    /// How many days it takes.
    pub fn days(&self) -> u32 {
        (self.last.days() - self.first.days() + 1).clamp(1, i64::from(u32::MAX)) as u32
    }
}

/// The days of a task, counted from the first one of the plan.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    id: u64,
    first: i64,
    last: i64,
}

/// What the plan knows of a task.
struct Task {
    id: u64,
    name: String,
    color: Color,
    ink: Color,
    after: Vec<u64>,
    done: Option<f32>,
    on_open: Option<Callback<()>>,
    /// Its row while it has no days yet, and its name there.
    row: Slot,
    row_name: Slot,
    bar: Slot,
    label: Slot,
    grips: [Slot; 2],
}

/// Where a bar is on its way, in days.
#[derive(Clone, Copy, Default)]
struct Way {
    left: Spring,
    right: Spring,
    lift: Spring,
    come: Spring,
    /// The width of its name.
    label: f32,
}

/// What of a task the pointer has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Bar,
    First,
    Last,
    /// The row of a task without days, from that day on.
    Row(i64),
}

struct Held {
    id: u64,
    part: Part,
    down: Point,
    last: Point,
    /// How far from the edge that it moves the pointer took it, in days.
    grip: f32,
    grasp: Grasp,
    /// The spans as they were, and as they would be.
    before: Vec<Span>,
    to: Vec<Span>,
}

struct State {
    me: Weak<State>,
    first: Cell<Date>,
    days: Cell<i64>,
    theme: Given<Theme>,
    options: Given<CalendarOptions>,
    tasks: Given<Vec<Task>>,
    /// The names of the months, each with the day that it begins at and the one after its last.
    months: Given<Vec<(i64, i64, Slot)>>,
    spans: Value<Vec<PlanSpan>>,
    view: Slot,
    body: Slot,
    head: Slot,
    lines: Slot,
    /// Where the bar that is carried would lie, and the words over that.
    hint: Slot,
    pill: Slot,
    pill_words: Slot,
    said: Slot,
    ways: RefCell<HashMap<u64, Way>>,
    /// The width of a day. 0 before the first layout.
    wide: Cell<f32>,
    held: RefCell<Option<Held>>,
    /// The task that Tab stops at.
    stop: Cell<Option<u64>>,
    moves: Moves,
    on_change: Callback<Vec<PlanSpan>>,
}

fn row_top(row: usize) -> f32 {
    HEAD + row as f32 * ROW
}

impl State {
    /// The spans of the tasks that there are, one for each.
    fn spans(&self) -> Vec<Span> {
        let (tasks, start) = (self.tasks.get(), self.first.get().days());
        let mut spans: Vec<Span> = Vec::new();
        for span in self.spans.get() {
            let is_known = tasks.iter().any(|task| task.id == span.task);
            if is_known && !spans.iter().any(|other| other.id == span.task) {
                let first = span.first.days() - start;
                spans.push(Span { id: span.task, first, last: (span.last.days() - start).max(first) });
            }
        }
        spans
    }

    /// Those that show: with what is carried where it would lie.
    fn shown(&self) -> Vec<Span> {
        match &*self.held.borrow() {
            Some(held) if held.grasp == Grasp::Carried => held.to.clone(),
            _ => self.spans(),
        }
    }

    fn carried(&self) -> Option<u64> {
        self.held.borrow().as_ref().filter(|held| held.grasp == Grasp::Carried).map(|held| held.id)
    }

    /// The first day on which the task `id` can begin.
    fn earliest(&self, id: u64, spans: &[Span]) -> Option<i64> {
        let tasks = self.tasks.get();
        let task = tasks.iter().find(|task| task.id == id)?;
        spans.iter().filter(|span| task.after.contains(&span.id)).map(|span| span.last + 1).max()
    }

    /// `spans` with `span` for its task, after those that it comes after, and with the tasks that follow it moved along.
    fn with(&self, spans: &[Span], span: Span, keeps_length: bool) -> Vec<Span> {
        let mut next = spans.to_vec();
        let mut span = span;
        if let Some(late) = self.earliest(span.id, spans).map(|earliest| earliest - span.first).filter(|&late| late > 0)
        {
            span.first += late;
            span.last = if keeps_length { span.last + late } else { span.last.max(span.first) };
        }
        match next.iter_mut().find(|other| other.id == span.id) {
            Some(other) => *other = span,
            None => next.push(span),
        }
        let tasks = self.tasks.get();
        let mut changed = vec![span.id];
        // It has an end, as no task comes after itself.
        while let Some(id) = changed.pop() {
            for task in tasks.iter().filter(|task| task.after.contains(&id)) {
                let Some(earliest) = next.iter().find(|span| span.id == id).map(|span| span.last + 1) else { continue };
                let follower = next.iter_mut().find(|span| span.id == task.id);
                if let Some(follower) = follower.filter(|follower| follower.first < earliest) {
                    let late = earliest - follower.first;
                    (follower.first, follower.last) = (follower.first + late, follower.last + late);
                    changed.push(task.id);
                }
            }
        }
        next
    }

    /// A day of the plan as a date.
    fn date(&self, day: i64) -> Date {
        self.first.get().plus_days(day)
    }

    /// The days of a span in words, such as `3 – 7 January`.
    fn words(&self, span: Span) -> String {
        let (options, first, last) = (self.options.get(), self.date(span.first), self.date(span.last));
        let month = |date: Date| &options.months[usize::from(date.month()) - 1];
        if first == last {
            format!("{} {}", first.day(), month(first))
        } else if (first.year(), first.month()) == (last.year(), last.month()) {
            format!("{} \u{2013} {} {}", first.day(), last.day(), month(last))
        } else {
            format!("{} {} \u{2013} {} {}", first.day(), month(first), last.day(), month(last))
        }
    }

    /// Gives all its size and its place, to which the bars glide, or are put `at_once`.
    fn arrange(self: &Rc<Self>, ui: &mut Ui, at_once: bool) {
        let view = self.view.get().and_then(|view| ui.scroll_metrics(view)).map(|metrics| metrics.view);
        let (Some(view), Some(body)) = (view.filter(|view| view.w > 0.), self.body.get()) else { return };
        let tasks = self.tasks.get();
        let days = self.days.get() as f32;
        let wide = (view.w / days).max(LEAST);
        let was = self.wide.replace(wide);
        let at_once = was != wide || at_once;
        let high = (row_top(tasks.len()) + 6.).max(view.h);
        restyle(ui, body, |s| {
            s.size.width = Dimension::Length(wide * days);
            s.size.height = Dimension::Length(high);
        });
        let (shown, carried) = (self.shown(), self.carried());
        for task in tasks.iter() {
            let span = shown.iter().find(|span| span.id == task.id);
            let show = |is_there: bool| if is_there { Display::Flex } else { Display::None };
            if let Some(bar) = task.bar.get() {
                restyle(ui, bar, |s| s.display = show(span.is_some()));
            }
            if let Some(row) = task.row.get() {
                // While its first days are drawn it stays, as it has the pointer.
                let is_drawn = carried == Some(task.id);
                restyle(ui, row, |s| s.display = show(span.is_none() || is_drawn));
                if let Some(name) = task.row_name.get() {
                    ui.set_opacity(name, if span.is_none() { 1. } else { 0. });
                }
            }
        }
        ui.layout();
        let mut ways = self.ways.borrow_mut();
        ways.retain(|id, _| shown.iter().any(|span| span.id == *id));
        for (row, task) in tasks.iter().enumerate() {
            let Some(span) = shown.iter().find(|span| span.id == task.id) else { continue };
            let is_new = !ways.contains_key(&task.id);
            let way = ways.entry(task.id).or_default();
            (way.left.aim, way.right.aim, way.come.aim) = (span.first as f32, (span.last + 1) as f32, 1.);
            if is_new || at_once && carried != Some(task.id) {
                (way.left, way.right) = (Spring::at(way.left.aim), Spring::at(way.right.aim));
            }
            if at_once {
                way.come.jump();
            }
            way.label = task.label.get().and_then(|label| ui.layout_size(label)).map_or(0., |size| size.w);
            let mut words = self.words(*span);
            if let Some(done) = task.done {
                words = format!("{words}, {}%", (done * 100.).round());
            }
            if let Some(bar) = task.bar.get() {
                ui.set_access(bar, |a| a.value = AccessValue::Text(words));
            }
            if carried == Some(task.id)
                && let Some(hint) = self.hint.get()
            {
                let at = point(span.first as f32 * wide + APART, row_top(row) + (ROW - BAR) / 2.);
                let long = (span.last + 1 - span.first) as f32 * wide - 2. * APART;
                lay(ui, hint, at, Some(long), Some(BAR));
                rewrite(ui, self.pill_words.get(), &self.words(*span));
            }
        }
        drop(ways);
        for over in [&self.hint, &self.pill].into_iter().filter_map(Slot::get) {
            ui.set_opacity(over, if carried.is_some() { 1. } else { 0. });
        }
        if was == 0.
            && let (Some(node), Some(today)) = (self.view.get(), self.options.get().today)
        {
            // What is now is what one looks for first.
            ui.layout();
            ui.scroll_to_x(node, (today.days() - self.first.get().days()) as f32 * wide - view.w / 4.);
        }
        self.stop_at(ui, self.stop.get());
        self.put(ui);
    }

    /// Draws the bars where they are on their way.
    fn put(&self, ui: &mut Ui) {
        let wide = self.wide.get();
        let (carried, room) = (self.carried(), self.days.get() as f32 * wide);
        let (theme, ways) = (self.theme.get(), self.ways.borrow());
        for (row, task) in self.tasks.get().iter().enumerate() {
            let (Some(bar), Some(way)) = (task.bar.get(), ways.get(&task.id)) else { continue };
            let (left, right) = (way.left.now * wide + APART, way.right.now * wide - APART);
            let long = (right - left).max(4.);
            let top = row_top(row) + (ROW - BAR) / 2.;
            lay(ui, bar, point(left, top), Some(long), None);
            let come = way.come.now.clamp(0., 1.);
            ui.set_paint(bar, |p| {
                p.shadows = shadows(&theme, way.lift.now * 0.7).into();
                p.transform.scale = 1. + 0.02 * way.lift.now;
                p.opacity = come;
            });
            if let Some(label) = task.label.get() {
                let fits = long >= way.label;
                let beside = if right + 4. + way.label <= room { long + 4. } else { -way.label - 4. };
                let at = if fits { (INSET - NAME).min((long - way.label) / 2.) } else { beside };
                ui.set_paint(label, |p| {
                    p.transform.translate.x = at;
                    // Beside the bar it covers the lines that go by.
                    p.bg = if fits { Color::TRANSPARENT } else { theme.surface.opacity(0.88) };
                });
                ui.set_text_color(label, if fits { task.ink } else { theme.text });
            }
            if carried == Some(task.id)
                && let Some(pill) = self.pill.get()
            {
                let half = ui.layout_size(pill).map_or(0., |size| size.w / 2.);
                let (seen, down) = self
                    .view
                    .get()
                    .map_or((0., 0.), |view| (ui.scroll_x(view).unwrap_or(0.), ui.scroll_y(view).unwrap_or(0.)));
                let view = self.view.get().and_then(|view| ui.layout_size(view)).map_or(room, |size| size.w);
                let middle = (left + right) / 2.;
                let x = middle.min(seen + view - half - 4.).max(seen + half + 4.) - half;
                // Where the names of the days are it goes over that of the month.
                let above = top - PILL - 5.;
                let y = if above < down + HEAD - 6. { down } else { above };
                ui.set_paint(pill, |p| p.transform.translate = point(x, y));
            }
        }
        if let Some(lines) = self.lines.get() {
            ui.repaint(lines);
        }
    }

    fn paint_ground(&self, c: &mut Canvas, line: Color, rest: Color, now: Color) {
        let (wide, days) = (self.wide.get(), self.days.get());
        for day in 0..days {
            let x = day as f32 * wide;
            if self.date(day).weekday() >= 5 {
                c.rect(Rect::new(x, HEAD, wide, c.size.h - HEAD), rest);
            }
            if day > 0 {
                c.rect(Rect::new(x - 0.5, HEAD, 1., c.size.h - HEAD), line);
            }
        }
        let today = self.options.get().today.map(|today| today.days() - self.first.get().days());
        if let Some(today) = today.filter(|today| (0..days).contains(today)) {
            let x = (today as f32 + 0.5) * wide;
            c.rect(Rect::new(x - 1., HEAD - 8., 2., c.size.h - HEAD + 8.), now);
        }
    }

    /// The lines from the tasks to those that come after them.
    fn paint_lines(&self, c: &mut Canvas, color: Color) {
        let (tasks, ways, wide) = (self.tasks.get(), self.ways.borrow(), self.wide.get());
        let place = |id: u64| {
            let row = tasks.iter().position(|task| task.id == id)?;
            let way = ways.get(&id)?;
            Some((row_top(row) + ROW / 2., way.left.now * wide + APART, way.right.now * wide - APART))
        };
        const WIDE: f32 = 1.5;
        for task in tasks.iter() {
            let Some((to, left, _)) = place(task.id) else { continue };
            for &before in &task.after {
                let Some((from, start, end)) = place(before) else { continue };
                let x = (end - BACK).max((start + end) / 2.);
                let down = if to > from { 1. } else { -1. };
                let from = from + down * BAR / 2.;
                if left < x + TURN + 5. {
                    // The other one is not to the right, so the line comes to its edge.
                    let edge = to - down * BAR / 2.;
                    let x = x.max(left + ROUND);
                    c.line(point(x, from), point(x, edge - down * 4.), WIDE, color);
                    let foot = edge - down * 6.;
                    c.triangle(point(x - 4., foot), point(x + 4., foot), point(x, edge - down), color);
                    continue;
                }
                c.line(point(x, from), point(x, to - down * TURN), WIDE, color);
                let quarter = std::f32::consts::FRAC_PI_2;
                // From the left of the turn to its foot, or from its top to the left.
                let begin = if down > 0. { 2. * quarter } else { 3. * quarter };
                c.arc(point(x + TURN, to - down * TURN), TURN, begin, quarter, WIDE, color);
                c.line(point(x + TURN, to), point(left - 4., to), WIDE, color);
                c.triangle(point(left - 6., to - 4.), point(left - 6., to + 4.), point(left - 1., to), color);
            }
        }
    }

    /// Moves all on by a step.
    fn step(self: &Rc<Self>, ui: &mut Ui, secs: Option<f32>) -> bool {
        let carried = self.carried();
        let mut goes_on = false;
        if carried.is_some() {
            if let (Some(view), Some(at)) = (self.view.get(), self.held.borrow().as_ref().map(|held| held.last)) {
                goes_on |= scroll_near_edge(ui, view, at, secs.unwrap_or(1. / 60.));
            }
            self.follow(ui);
        }
        for (id, way) in self.ways.borrow_mut().iter_mut() {
            let holds = carried == Some(*id);
            way.lift.aim = if holds { 1. } else { 0. };
            if !holds {
                goes_on |= step(&mut way.left, secs, 21., 0.84, 0.004);
                goes_on |= step(&mut way.right, secs, 21., 0.84, 0.004);
            }
            goes_on |= step(&mut way.lift, secs, 24., 0.9, 0.004);
            goes_on |= step(&mut way.come, secs, 18., 1., 0.004);
        }
        self.put(ui);
        goes_on
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        let Some(body) = self.body.get() else { return };
        let state = self.clone();
        run(ui, body, &self.moves, move |ui, _, secs| state.step(ui, secs));
    }

    /// Which day the window point `p` is at.
    fn day_at(&self, ui: &Ui, p: Point) -> Option<f32> {
        let body = ui.bounds(self.body.get()?)?;
        Some((p.x - body.x) / self.wide.get().max(1.))
    }

    /// Has the carried end or bar be where the pointer is, and finds the days that it would take.
    fn follow(self: &Rc<Self>, ui: &mut Ui) {
        let Some(at) = self.held.borrow().as_ref().map(|held| held.last).and_then(|last| self.day_at(ui, last)) else {
            return;
        };
        let (id, left, right, to, changed) = {
            let held = self.held.borrow();
            let Some(held) = &*held else { return };
            let days = self.days.get();
            let room = days as f32;
            let was = held.before.iter().find(|span| span.id == held.id);
            let (first, last) = was.map_or((0, 0), |span| (span.first, span.last));
            let (from, to) = (first as f32, (last + 1) as f32);
            let at = at - held.grip;
            let (left, right) = match held.part {
                Part::Bar => {
                    let left = at.min(room - (to - from)).max(0.);
                    (left, left + to - from)
                }
                Part::First => (at.clamp(0_f32.min(to - 1.), to - 0.5), to),
                Part::Last => (from, at.clamp(from + 0.5, room.max(from + 1.))),
                Part::Row(day) => (at.clamp(0., day as f32), at.clamp((day + 1) as f32, room.max((day + 1) as f32))),
            };
            let (first, last) = match held.part {
                Part::Bar => (left.round() as i64, left.round() as i64 + last - first),
                Part::First => ((left.round() as i64).min(last), last),
                Part::Last => (first, (right.round() as i64 - 1).max(first)),
                Part::Row(_) => (left.floor() as i64, right.ceil() as i64 - 1),
            };
            let span = Span { id: held.id, first, last };
            let next = self.with(&held.before, span, held.part == Part::Bar);
            let changed = next != held.to;
            (held.id, left, right, next, changed)
        };
        if changed && let Some(held) = &mut *self.held.borrow_mut() {
            held.to = to;
        }
        if changed {
            self.arrange(ui, false);
        }
        if let Some(way) = self.ways.borrow_mut().get_mut(&id) {
            (way.left.now, way.right.now) = (left, right);
        }
        self.put(ui);
    }

    fn drag(self: &Rc<Self>, ui: &mut Ui, id: u64, part: Part, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                let before = self.spans();
                let Some(at) = self.day_at(ui, e.pos) else { return };
                let (part, edge) = match (part, before.iter().find(|span| span.id == id)) {
                    (Part::Row(_), _) => (Part::Row((at.floor() as i64).clamp(0, self.days.get() - 1)), at),
                    (Part::Last, Some(span)) => (part, (span.last + 1) as f32),
                    (_, Some(span)) => (part, span.first as f32),
                    _ => return,
                };
                let (grip, to) = (at - edge, before.clone());
                let held = Held { id, part, down: e.pos, last: e.pos, grip, grasp: Grasp::Pressed, before, to };
                self.held.replace(Some(held));
                self.stop_at(ui, Some(id));
                if let Some(hint) = self.hint.get().filter(|_| ui.pointer_is_finger()) {
                    let state = self.clone();
                    ui.after(hint, REST, move |ui, _| {
                        let rests = |held: &Held| held.id == id && held.grasp == Grasp::Pressed;
                        if state.held.borrow().as_ref().is_some_and(rests) {
                            state.lift(ui);
                        }
                    });
                }
            }
            DragPhase::Move => {
                let Some((down, last, was)) = self.held.borrow().as_ref().map(|h| (h.down, h.last, h.grasp)) else {
                    return;
                };
                let now = was.after(ui, down, e.pos);
                if let Some(held) = &mut *self.held.borrow_mut() {
                    held.last = e.pos;
                    held.grasp = if now == Grasp::Scrolls { now } else { was };
                }
                match (was, now) {
                    (Grasp::Pressed, Grasp::Carried) => self.lift(ui),
                    (Grasp::Carried, _) => {
                        self.follow(ui);
                        self.play(ui);
                    }
                    (_, Grasp::Scrolls) => {
                        ui.cancel_click();
                        if let Some(view) = self.view.get() {
                            scroll_by_finger(ui, view, point(e.pos.x - last.x, e.pos.y - last.y));
                        }
                    }
                    _ => {}
                }
            }
            DragPhase::End => {
                if let Some(held) = self.held.take().filter(|held| held.grasp == Grasp::Carried) {
                    self.commit(ui, held.id, held.to);
                }
            }
        }
    }

    fn lift(self: &Rc<Self>, ui: &mut Ui) {
        ui.cancel_click();
        let id = self.held.borrow_mut().as_mut().map(|held| {
            held.grasp = Grasp::Carried;
            held.id
        });
        for task in self.tasks.get().iter() {
            if let Some(bar) = task.bar.get() {
                ui.set_z_index(bar, i16::from(Some(task.id) == id));
            }
        }
        self.follow(ui);
        self.arrange(ui, false);
        self.play(ui);
    }

    /// Leaves all as it was. Returns whether something was carried.
    fn let_go(self: &Rc<Self>, ui: &mut Ui) -> bool {
        let was = self.held.take().is_some_and(|held| held.grasp == Grasp::Carried);
        if was {
            self.arrange(ui, false);
            self.play(ui);
        }
        was
    }

    /// Takes the spans from the user, who has changed that of the task `id`.
    fn commit(self: &Rc<Self>, ui: &mut Ui, id: u64, next: Vec<Span>) {
        let is_other = next != self.spans();
        let spans: Vec<PlanSpan> = next
            .iter()
            .map(|span| PlanSpan { task: span.id, first: self.date(span.first), last: self.date(span.last) })
            .collect();
        if is_other {
            self.spans.put(spans.clone());
        }
        self.arrange(ui, false);
        self.play(ui);
        if is_other {
            let tasks = self.tasks.get();
            let name = tasks.iter().find(|task| task.id == id).map_or("", |task| &task.name);
            if let Some(span) = next.iter().find(|span| span.id == id) {
                rewrite(ui, self.said.get(), &format!("{name}: {}", self.words(*span)));
            }
            self.spans.tell(ui, &self.on_change, spans);
        }
    }

    /// What of a task has the focus: its bar, or its row while it has no days.
    fn node_of(&self, task: &Task) -> Option<NodeId> {
        let has_days = self.spans().iter().any(|span| span.id == task.id);
        if has_days { task.bar.get() } else { task.row.get() }
    }

    /// Has Tab stop at the task `id`, or at the first one when that is not there.
    fn stop_at(&self, ui: &mut Ui, id: Option<u64>) {
        let tasks = self.tasks.get();
        let id = id.filter(|&id| tasks.iter().any(|task| task.id == id)).or_else(|| tasks.first().map(|task| task.id));
        self.stop.set(id);
        for task in tasks.iter() {
            for node in [&task.bar, &task.row].into_iter().filter_map(Slot::get) {
                ui.set_tab_index(node, if Some(task.id) == id { 0 } else { -1 });
            }
        }
    }

    /// Gives the focus to the task `id` and scrolls it into view, below the names of the days.
    fn go_to(&self, ui: &mut Ui, id: u64) {
        self.stop_at(ui, Some(id));
        let tasks = self.tasks.get();
        let Some(row) = tasks.iter().position(|task| task.id == id) else { return };
        let (Some(node), Some(view)) = (self.node_of(&tasks[row]), self.view.get()) else { return };
        ui.layout();
        move_focus(ui, node);
        let span = self.spans().into_iter().find(|span| span.id == id);
        let seen = ui.layout_size(view).unwrap_or_default();
        if let (Some(span), Some(x)) = (span, ui.scroll_x(view)) {
            let (left, right) = (span.first as f32 * self.wide.get(), (span.last + 1) as f32 * self.wide.get());
            // One that is wider than the view shows its beginning.
            ui.scroll_to_x(view, x.max(right - seen.w).min(left));
        }
        if let Some(y) = ui.scroll_y(view) {
            ui.scroll_to(view, y.max(row_top(row + 1) - seen.h).min(row_top(row) - HEAD));
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if key.name == "escape" {
            return self.let_go(ui);
        }
        let Some(focused) = ui.focused().filter(|_| self.held.borrow().is_none()) else { return false };
        let tasks = self.tasks.get();
        let Some(at) = tasks.iter().position(|task| self.node_of(task) == Some(focused)) else { return false };
        let (id, spans) = (tasks[at].id, self.spans());
        let span = spans.iter().find(|span| span.id == id).copied();
        let days = self.days.get();
        let held = key.modifiers();
        let option = held == (KeyModifiers { option: true, ..Default::default() });
        let shift = held == (KeyModifiers { shift: true, ..Default::default() });
        let by = match key.name.as_str() {
            "left" => -1,
            "right" => 1,
            _ => 0,
        };
        if let (true, Some(span)) = (by != 0 && (option || shift), span) {
            let next = if option {
                Span { first: span.first + by, last: span.last + by, ..span }
            } else {
                Span { last: (span.last + by).max(span.first), ..span }
            };
            let is_in = |span: Span| span.first >= 0 && span.last < days;
            if is_in(next) || !is_in(span) {
                self.commit(ui, id, self.with(&spans, next, option));
                self.go_to(ui, id);
            }
            return true;
        }
        if held != Default::default() {
            return false;
        }
        let next = match key.name.as_str() {
            "up" => at.checked_sub(1),
            "down" => Some(at + 1).filter(|&next| next < tasks.len()),
            "home" => Some(0),
            "end" => Some(tasks.len() - 1),
            "enter" | "space" if span.is_none() => {
                let today = self.options.get().today.map(|today| today.days() - self.first.get().days());
                let day = today.filter(|day| (0..days).contains(day)).unwrap_or(0);
                self.commit(ui, id, self.with(&spans, Span { id, first: day, last: day }, true));
                self.go_to(ui, id);
                return true;
            }
            _ => return false,
        };
        let Some(next) = next else { return false };
        self.go_to(ui, tasks[next].id);
        true
    }

    fn open(&self, ui: &mut Ui, id: u64) {
        let tasks = self.tasks.get();
        if let Some(on_open) = tasks.iter().find(|task| task.id == id).and_then(|task| task.on_open.as_ref()) {
            on_open.call(ui, ());
        }
    }

    /// Keeps the names of the days at the top of the view, and those of the months and of the empty rows at its left.
    fn stick(&self, ui: &mut Ui, view: NodeId) {
        let (x, y) = (ui.scroll_x(view).unwrap_or(0.), ui.scroll_y(view).unwrap_or(0.));
        if let Some(head) = self.head.get() {
            ui.set_paint(head, |p| p.transform.translate.y = y);
        }
        let wide = self.wide.get();
        for (first, end, name) in self.months.get().iter() {
            let Some(node) = name.get() else { continue };
            let long = ui.layout_size(node).map_or(0., |size| size.w);
            let (left, room) = (*first as f32 * wide, (end - first) as f32 * wide);
            ui.set_paint(node, |p| p.transform.translate.x = left + (x - left).min(room - long).max(0.));
        }
        for name in self.tasks.get().iter().filter_map(|task| task.row_name.get()) {
            ui.set_paint(name, |p| p.transform.translate.x = x);
        }
    }

    fn hover(&self, ui: &mut Ui, id: u64, is_over: bool) {
        if let Some(task) = self.tasks.get().iter().find(|task| task.id == id) {
            for grip in task.grips.iter().filter_map(Slot::get) {
                ui.set_opacity(grip, if is_over { 1. } else { 0. });
            }
        }
    }
}

/// Leaves out what would have a task come after itself.
fn without_circles(tasks: &mut [Task]) {
    let mut kept: Vec<(u64, u64)> = Vec::new();
    for task in tasks {
        let id = task.id;
        task.after.retain(|&before| {
            // All that `before` comes after.
            let mut seen = vec![before];
            let mut at = 0;
            while let Some(&one) = seen.get(at) {
                let earlier = kept.iter().filter(|(late, _)| *late == one).map(|(_, early)| *early);
                let earlier: Vec<u64> = earlier.filter(|early| !seen.contains(early)).collect();
                seen.extend(earlier);
                at += 1;
            }
            let is_new = !seen.contains(&id) && !kept.contains(&(id, before));
            if is_new {
                kept.push((id, before));
            }
            is_new
        });
    }
}

impl Show<Vec<PlanSpan>> for State {
    fn show(&self, ui: &mut Ui, _: Vec<PlanSpan>) {
        if let Some(state) = self.me.upgrade() {
            state.arrange(ui, false);
            state.play(ui);
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.spans.fits(&next.spans)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        // The days that show are other ones, so nothing glides.
        let anew = self.first.replace(next.first.get()) != next.first.get();
        let anew = self.days.replace(next.days.get()) != next.days.get() || anew;
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.tasks.take(&next.tasks);
        self.months.take(&next.months);
        self.spans.go_on(ui, self, &next.spans, anew);
        let held = self.held.borrow().as_ref().map(|held| held.id);
        if anew || held.is_some_and(|id| !self.tasks.get().iter().any(|task| task.id == id)) {
            self.held.take();
        }
        self.arrange(ui, anew);
        self.play(ui);
        if let Some(view) = self.view.get() {
            self.stick(ui, view);
        }
    }
}

impl Theme {
    /// A plan by days: a row for each of the `tasks`, with a bar over the days that it takes. `first` is the first day that shows,
    /// and `days` is how many do. The user carries a bar to other days, and pulls at its ends to make it longer or shorter. It
    /// snaps to whole days, which are written over it meanwhile. A task that comes [after](PlanTask::after) another one is
    /// moved along when that ends later, and cannot begin before it has ended. A task without days yet has its name in an empty
    /// row: a drag over that gives it some. Escape leaves all as it was. A finger scrolls, and carries once it has rested on a
    /// bar.
    ///
    /// With the keyboard Tab stops at one task, Up and Down go to the others, Option (Alt) with Left or Right moves the task by a
    /// day, Shift with them moves its last day, and Enter opens it or gives it its first day.
    ///
    /// `spans` are the days of the tasks. `on_change` is called with all of them after each change, for the app to store. Give a
    /// [`Value`] to set them from outside, as for an undo: the bars glide to their days. `options` has the names of the days
    /// and of the months, and `today`, which gets a line. A calendar takes the same ones. The first and the last day in them do not
    /// matter here.
    ///
    /// The days share the width of the element, down to 36 px each, and then the plan scrolls sideways, with today in view at
    /// first. The app sets the size of the element. The names of the days stay at the top, over the surface of the theme, so put
    /// the plan on that.
    ///
    /// ```
    /// use organza_widgets::{CalendarOptions, Date, PlanSpan, PlanTask, Theme};
    ///
    /// let theme = Theme::light();
    /// let day = |day| Date::new(2027, 1, day).unwrap();
    /// let tasks = [
    ///     PlanTask::new(1, "Draw the pages").done(0.6),
    ///     PlanTask::new(2, "Build them").after(1),
    ///     PlanTask::new(3, "Tell the world").after(2),
    /// ];
    /// let spans = vec![PlanSpan::new(1, day(4), 3), PlanSpan::new(2, day(7), 5)];
    /// let options = CalendarOptions { today: Some(day(5)), ..Default::default() };
    /// let plan = theme.day_plan(day(4), 14, tasks, spans, &options, |_, spans| {
    ///     println!("the last task ends on {}", spans[spans.len() - 1].last);
    /// });
    /// # let _ = plan.size_full();
    /// ```
    pub fn day_plan(
        &self,
        first: Date,
        days: usize,
        tasks: impl IntoIterator<Item = PlanTask>,
        spans: impl Into<Value<Vec<PlanSpan>>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, Vec<PlanSpan>) + 'static,
    ) -> El {
        let days = days.max(1) as i64;
        let known = tasks.into_iter().map(|PlanTask { id, name, color, after, done, on_open }| {
            let color = color.unwrap_or(self.accent);
            Task {
                id,
                name,
                color,
                ink: ink_on(color, [self.text, self.surface]),
                after,
                done,
                on_open,
                row: Slot::default(),
                row_name: Slot::default(),
                bar: Slot::default(),
                label: Slot::default(),
                grips: Default::default(),
            }
        });
        let mut known: Vec<Task> = known.collect();
        without_circles(&mut known);
        let mut months: Vec<(i64, i64, Slot)> = Vec::new();
        for day in 0..days {
            match months.last_mut().filter(|_| first.plus_days(day).day() > 1) {
                Some((_, end, _)) => *end = day + 1,
                None => months.push((day, day + 1, Slot::default())),
            }
        }
        let state = Rc::new_cyclic(|me| State {
            me: me.clone(),
            first: Cell::new(first),
            days: Cell::new(days),
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            tasks: Given::new(known),
            months: Given::new(months),
            spans: spans.into(),
            view: Slot::default(),
            body: Slot::default(),
            head: Slot::default(),
            lines: Slot::default(),
            hint: Slot::default(),
            pill: Slot::default(),
            pill_words: Slot::default(),
            said: Slot::default(),
            ways: RefCell::default(),
            wide: Cell::new(0.),
            held: RefCell::default(),
            stop: Cell::new(None),
            moves: Moves::default(),
            on_change: Callback::new(on_change),
        });
        state.spans.shown_by(&state);
        let shared = Local::of(&state);
        let all = |el: El| el.absolute().left(0.).right(0.).top(0.).bottom(0.).access_hidden().ignore_pointer();
        let (grounded, lined) = (shared.clone(), shared.clone());
        let (line, now) = (self.border.opacity(0.7), self.focus);
        let rest = self.muted.opacity(0.07);
        let ground = canvas(move |c: &mut Canvas| grounded.get().paint_ground(c, line, rest, now));
        let ink = self.border.lerp(self.muted, 0.7);
        let lines = canvas(move |c: &mut Canvas| lined.get().paint_lines(c, ink)).slot(&state.lines);
        let known = state.tasks.get();
        let rows = known.iter().enumerate().map(|(row, task)| {
            let (id, dragged) = (task.id, shared.clone());
            let name = text(&*task.name).slot(&task.row_name).px(INSET).text_color(self.muted);
            div()
                .key(("row", id))
                .slot(&task.row)
                .role(Role::ListItem)
                .access_label(&*task.name)
                .focusable()
                .tab_index(-1)
                .absolute()
                .left(0.)
                .right(0.)
                .top(row_top(row))
                .h(ROW)
                .flex_row()
                .items_center()
                .rounded(ROUND)
                .focus_ring(self.focus, 2., -3.)
                .cursor(Cursor::Crosshair)
                .child(name)
                .on_drag(move |ui, _, e| dragged.get().drag(ui, id, Part::Row(0), e))
        });
        let bars = known.iter().map(|task| {
            let (id, dragged, opened, hovered) = (task.id, shared.clone(), shared.clone(), shared.clone());
            let grips = [(Part::First, &task.grips[0]), (Part::Last, &task.grips[1])].map(|(part, slot)| {
                let dragged = shared.clone();
                let mark = div().slot(slot).w(3.).h(14.).rounded_full().bg(task.ink.opacity(0.55)).opacity(0.);
                let el = div()
                    .key(("grip", part == Part::Last))
                    .access_hidden()
                    .absolute()
                    .top(0.)
                    .bottom(0.)
                    .w(GRIP)
                    .items_center()
                    .justify_center()
                    .cursor(Cursor::ResizeX)
                    .child(mark)
                    .on_drag(move |ui, _, e| dragged.get().drag(ui, id, part, e));
                if part == Part::First { el.left(0.) } else { el.right(0.) }
            });
            let done = task.done.filter(|done| *done > 0.).map(|done| {
                // It ends straight before the end of the bar.
                let end = if done < 1. { 0. } else { ROUND };
                let corners = Corners { tl: ROUND, bl: ROUND, tr: end, br: end };
                all(div())
                    .style(|s| s.inset.right = LengthPercentageAuto::Percent(1. - done))
                    .rounded_corners(corners)
                    .bg(task.ink.opacity(0.16))
            });
            let label = text(&*task.name)
                .slot(&task.label)
                .access_hidden()
                .ignore_pointer()
                .absolute()
                .left(0.)
                .top((BAR - LABEL) / 2.)
                .h(LABEL)
                .line_height(LABEL)
                .px(NAME)
                .rounded(LABEL / 2.)
                .whitespace_nowrap()
                .font_weight(FONT_SEMIBOLD)
                .text_size(self.text_size * 0.93);
            let el = div()
                .key(("bar", id))
                .slot(&task.bar)
                .role(Role::ListItem)
                .access_label(&*task.name)
                .focusable()
                .tab_index(-1)
                .absolute()
                .h(BAR)
                .rounded(ROUND)
                .bg(task.color)
                .focus_ring(self.focus, 2., 1.)
                .cursor(Cursor::Grab)
                .children(done)
                .child(label)
                .children(grips)
                .on_hover(move |ui, _, is_over| hovered.get().hover(ui, id, is_over))
                .on_drag(move |ui, _, e| dragged.get().drag(ui, id, Part::Bar, e));
            el.when(task.on_open.is_some(), |el| el.on_click(move |ui, _| opened.get().open(ui, id)))
        });
        let (rows, bars): (Vec<El>, Vec<El>) = (rows.collect(), bars.collect());
        let months = state.months.get();
        let months = months.iter().map(|(first_day, _, slot)| {
            let name = &options.months[usize::from(first.plus_days(*first_day).month()) - 1];
            let name = text(&**name).key(("month", *first_day)).slot(slot).absolute().left(0.).top(2.).px(8.);
            name.font_weight(FONT_SEMIBOLD).text_size(self.text_size * 0.86).text_color(self.text)
        });
        let names = (0..days).map(|day| {
            let date = first.plus_days(day);
            let weekday = usize::from(date.weekday());
            let is_now = options.today == Some(date);
            let number = text(date.day().to_string()).tabular_numbers().text_size(self.text_size * 0.86);
            let number = div().min_w(24.).h(22.).px(4.).rounded_full().items_center().justify_center().child(
                number.font_weight(FONT_SEMIBOLD).text_color(match (is_now, weekday >= 5) {
                    (true, _) => ink_on(self.focus, [self.text, self.surface]),
                    (_, true) => self.muted,
                    _ => self.text,
                }),
            );
            let weekday = text(&*options.weekdays[weekday]).text_size(self.text_size * 0.75).text_color(self.muted);
            let el = div().flex_1().min_w_0().flex_col().items_center().child(weekday);
            el.child(number.when(is_now, |el| el.bg(self.focus)))
        });
        let names = div().absolute().left(0.).right(0.).top(MONTHS).bottom(0.).flex_row().children(names);
        let head = div()
            .slot(&state.head)
            .access_hidden()
            .ignore_pointer()
            .z_index(OVER_BARS)
            .absolute()
            .left(0.)
            .right(0.)
            .top(0.)
            .h(HEAD - 4.)
            .bg(self.surface)
            .children(months)
            .child(names);
        let focus = self.focus;
        let hint = canvas(move |c: &mut Canvas| dashed_box(c, ROUND, focus));
        let hint = hint.key("hint").slot(&state.hint).absolute().access_hidden().ignore_pointer().opacity(0.);
        let words = text("")
            .slot(&state.pill_words)
            .whitespace_nowrap()
            .font_weight(FONT_SEMIBOLD)
            .text_size(self.text_size * 0.86);
        let pill = div()
            .slot(&state.pill)
            .access_hidden()
            .ignore_pointer()
            .z_index(OVER_ALL)
            .absolute()
            .left(0.)
            .top(0.)
            .h(PILL)
            .px(9.)
            .items_center()
            .rounded_full()
            .bg(self.text)
            .opacity(0.)
            .child(words.text_color(self.surface));
        let body = div()
            .slot(&state.body)
            .role(Role::List)
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .child(all(ground))
            .child(all(lines))
            .child(hint)
            .children(rows)
            .children(bars)
            .child(head)
            .child(pill);
        let (scrolled, measured, keys) = (shared.clone(), shared.clone(), shared.clone());
        let size = Cell::new(None::<Size>);
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .on_scroll(move |ui, view| scrolled.get().stick(ui, view))
            .on_scroll_metrics(move |ui, view, m: ScrollMetrics| {
                if size.replace(Some(m.view)) != Some(m.view) {
                    let state = measured.get();
                    state.arrange(ui, true);
                    state.stick(ui, view);
                }
            })
            .child(body);
        // It takes no room and draws nothing.
        let said = text("").slot(&state.said).role(Role::Status).absolute().size(1.).overflow_hidden().opacity(0.);
        self.with_track(&state.view, view, true)
            .local(&shared)
            .min_w_0()
            .min_h_0()
            .text_size(self.text_size)
            .disabled_opacity(DISABLED)
            .child(said)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
