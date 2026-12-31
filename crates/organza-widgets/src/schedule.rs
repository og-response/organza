//! A week with its hours, on which events lie that the user moves, makes longer and adds.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, Display, FlexDirection, LengthPercentage, LengthPercentageAuto, Style};
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, Lasting, Local, NodeId,
    Point, PointerButton, PressEvent, Rect, Role, Shadow, Slot, Ui, canvas, div, point, text,
};

use crate::afloat::Afloat;
use crate::callback::Callback;
use crate::effects::follow::{Moves, run};
use crate::glance::{on_size, on_width};
use crate::outline::{keep_focus, move_focus};
use crate::rows::{FOLLOW, HOLD, is_near_edge, scroll_by_finger, scroll_near_edges};
use crate::theme::DISABLED;
use crate::tiles::{is_far, toward};
use crate::value::{Given, Show};
use crate::{CalendarOptions, Date, Theme, Time, Value};

/// The minutes of a day.
const DAY: i32 = 24 * 60;
/// The width of the hours at the left, and the height of the names of the days.
const GUTTER: f32 = 56.;
const HEAD: f32 = 52.;
/// The height of a schedule that the app does not size.
const HEIGHT: f32 = 520.;
/// The room that a day keeps free at its right, where a press begins a new event.
const FREE: f32 = 8.;
/// The least height of an event, and the least one that has its time under its name and its words under that.
const LEAST: f32 = 18.;
const TWO_LINES: f32 = 38.;
const THREE_LINES: f32 = 62.;
/// The height of the lower edge by which an event is made longer.
const EDGE: f32 = 8.;
/// How far events come from when another week shows.
const SLIDE: f32 = 28.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.87;

/// An event of a [`Theme::week_schedule`]: a meeting, a lesson, a shift.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleEvent {
    /// What it is.
    pub name: String,
    /// More about it, such as where it is. It shows on an event that is high enough.
    pub words: String,
    /// The day that it is on.
    pub day: Date,
    /// When it begins.
    pub from: Time,
    /// When it ends. One that is not after the beginning, such as 00:00, is the end of the day.
    pub to: Time,
    /// Its colour, or that of the theme's accent.
    pub tint: Option<Color>,
}

impl ScheduleEvent {
    /// An event on this day, from one time to another.
    pub fn new(name: impl Into<String>, day: Date, from: Time, to: Time) -> ScheduleEvent {
        ScheduleEvent { name: name.into(), words: String::new(), day, from, to, tint: None }
    }

    /// More about it, such as where it is.
    pub fn words(mut self, words: impl Into<String>) -> ScheduleEvent {
        self.words = words.into();
        self
    }

    /// Gives it a colour of its own.
    pub fn tint(mut self, tint: Color) -> ScheduleEvent {
        self.tint = Some(tint);
        self
    }

    /// Its first minute of the day, and the one after its last.
    fn span(&self) -> (i32, i32) {
        let [from, to] = [self.from, self.to].map(|time| (time.seconds() / 60) as i32);
        (from, if to > from { to } else { DAY })
    }

    /// The same event at another time.
    fn at(&self, day: Date, (from, to): (i32, i32)) -> ScheduleEvent {
        let time = |minute: i32| Time::from_seconds(i64::from(minute % DAY) * 60);
        ScheduleEvent { day, from: time(from), to: time(to), ..self.clone() }
    }
}

/// What the user did on a [`Theme::week_schedule`]. An event is named by its place in the list that the app gave.
#[derive(Clone, Debug, PartialEq)]
pub enum ScheduleAct {
    /// Pressed the event, or Enter on it.
    Open(usize),
    /// Moved the event or changed its length. This is it now, and it shows so already.
    Change(usize, ScheduleEvent),
    /// Pulled over free time, or pressed twice there. The new event has no name yet, and shows once the app adds it.
    Add(ScheduleEvent),
    /// Pressed Delete on the event. It shows until the app takes it away.
    Remove(usize),
}

/// The hours and the words of a [`Theme::week_schedule`]. The words are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleOptions {
    /// The names of the days and the months, and the day of today, which is marked.
    pub calendar: CalendarOptions,
    /// How many days it shows, 7 by default. One is a day alone.
    pub days: usize,
    /// The time now. With [`CalendarOptions::today`] a line shows it. The app gives it, once a minute say, since the
    /// schedule has no clock.
    pub now: Option<Time>,
    /// The height of an hour, 52 by default.
    pub hour: f32,
    /// The hour at the top at first, 8 by default.
    pub first_hour: u8,
    /// The minutes that an event moves by, 15 by default.
    pub step: u8,
    /// Whether the user can move, add and take away events. Without it they can only be opened.
    pub changes: bool,
    /// What stands after the hours before noon and after it, such as "AM" and "PM", which then go from 12 to 11 twice.
    pub halves: Option<[String; 2]>,
    /// The word between two times, for screen readers: "to".
    pub to: String,
    /// What a screen reader says before the time of an event that is lifted: "Lifted".
    pub lifted: String,
    /// How to move an event, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.
    pub help: String,
}

impl Default for ScheduleOptions {
    fn default() -> ScheduleOptions {
        ScheduleOptions {
            calendar: CalendarOptions::default(),
            days: 7,
            now: None,
            hour: 52.,
            first_hour: 8,
            step: 15,
            changes: true,
            halves: None,
            to: "to".into(),
            lifted: "Lifted".into(),
            help:
                "Press Space to lift it, the arrow keys to move it, with Shift to change its length, Space to put it \
                   down and Escape to put it back"
                    .into(),
        }
    }
}

impl ScheduleOptions {
    fn step(&self) -> i32 {
        i32::from(self.step).clamp(1, 120)
    }

    /// The nearest minute that events begin or end at.
    fn snap(&self, minute: f32) -> i32 {
        let step = self.step() as f32;
        ((minute / step).round() * step) as i32
    }

    /// A time of the day, such as "9:30" or "9:30 AM", and without its minutes when it has none and `short` is set.
    fn clock(&self, minute: i32, short: bool) -> String {
        let (hour, minute) = (minute / 60 % 24, minute % 60);
        match &self.halves {
            None => format!("{hour}:{minute:02}"),
            Some(halves) => {
                let (half, hour) = (&halves[usize::from(hour >= 12)], (hour + 11) % 12 + 1);
                if short && minute == 0 { format!("{hour} {half}") } else { format!("{hour}:{minute:02} {half}") }
            }
        }
    }

    /// The day and the time of an event in words: "We, 30 December 2026, 9:00 to 10:30".
    fn words(&self, event: &ScheduleEvent, is_lifted: bool) -> String {
        let (from, to) = event.span();
        let lifted = if is_lifted { format!("{}, ", self.lifted) } else { String::new() };
        let day = &self.calendar.weekdays[usize::from(event.day.weekday())];
        let times = format!("{} {} {}", self.clock(from, false), self.to, self.clock(to, false));
        format!("{lifted}{day}, {}, {times}", self.calendar.words(event.day))
    }
}

/// How the events of a day share its width: for each the share at which it begins, and the share that it has. Those at one
/// time stand beside each other, and one goes on to the right as far as nobody is there.
fn lanes(spans: &[(i32, i32)]) -> Vec<(f32, f32)> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| (spans[i].0, -spans[i].1, i));
    let mut shares = vec![(0., 1.); spans.len()];
    let mut group: Vec<(usize, usize)> = Vec::new();
    let mut end = i32::MIN;
    let meet = |a: usize, b: usize| spans[a].0 < spans[b].1 && spans[b].0 < spans[a].1;
    let mut close = |group: &mut Vec<(usize, usize)>| {
        let count = group.iter().map(|&(_, lane)| lane + 1).max().unwrap_or(1);
        for &(i, lane) in &*group {
            let is_taken = |at: usize| group.iter().any(|&(other, lane)| lane == at && meet(i, other));
            let until = (lane + 1..count).find(|&at| is_taken(at)).unwrap_or(count);
            shares[i] = (lane as f32 / count as f32, (until - lane) as f32 / count as f32);
        }
        group.clear();
    };
    for i in order {
        if spans[i].0 >= end {
            close(&mut group);
        }
        let is_taken = |at: usize| group.iter().any(|&(other, lane)| lane == at && meet(i, other));
        let lane = (0..).find(|&at| !is_taken(at)).unwrap_or(0);
        group.push((i, lane));
        end = end.max(spans[i].1);
    }
    close(&mut group);
    shares
}

/// An event that shows.
struct Block {
    /// What the schedule knows it by: its name, and which one of that name it is.
    key: String,
    index: Cell<usize>,
    float: Afloat,
    body: Slot,
    name: Slot,
    time: Slot,
    words: Slot,
}

/// What of an event goes with the hand: all of it, or its end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    End,
}

/// The event that is lifted.
struct Lift {
    key: String,
    index: usize,
    /// As it was, and as it would be.
    was: ScheduleEvent,
    now: ScheduleEvent,
    /// The part in the hand, and how many minutes the hand is from its beginning or its end. None for the keyboard.
    hand: Option<(Part, f32)>,
}

impl Lift {
    /// How short it can be made: a step, or as long as it was when that is less.
    fn least(&self, step: i32) -> i32 {
        let (from, to) = self.was.span();
        step.min(to - from)
    }
}

/// What a press on free time does.
#[derive(Clone, Copy)]
enum Pull {
    /// It adds an event on this day of those that show. It began at this minute, and goes over these.
    Adds { day: usize, from: f32, over: Option<(i32, i32)> },
    /// A finger scrolls, also one that came down on an event: where it was last.
    Scrolls { last: Point },
}

struct Week {
    theme: Given<Theme>,
    options: Given<ScheduleOptions>,
    first: Value<Date>,
    events: Value<Vec<ScheduleEvent>>,
    /// The first day that shows now.
    shown: Cell<Date>,
    /// The name and the number of each day.
    heads: Vec<[Slot; 2]>,
    view: Slot,
    field: Slot,
    lines: Slot,
    layer: Slot,
    line: Slot,
    ghost: Slot,
    ghost_time: Slot,
    blocks: RefCell<Vec<Rc<Block>>>,
    width: Cell<f32>,
    /// Whether its days or its events are others since before it was on the page, where they do not show yet.
    is_behind: Cell<bool>,
    /// Where the hours were scrolled to at first. While they still stand there, the first hour stays at the top.
    began: Cell<Option<f32>>,
    lift: RefCell<Option<Lift>>,
    pull: Cell<Option<Pull>>,
    /// Where the press began, and where the hand is.
    pressed: Cell<Option<Point>>,
    hand: Cell<Point>,
    /// The event that the last press was on, once that has moved something, so that its click opens nothing.
    has_moved: Cell<Option<NodeId>>,
    /// Whether the last press on free time went on as a pull, so that the next one there is no second press.
    has_pulled: Cell<bool>,
    /// The event that Tab goes to.
    current: RefCell<String>,
    follows: Cell<bool>,
    moves: Moves,
    on_act: Callback<ScheduleAct>,
    me: Weak<Self>,
}

/// How an event looks, and what it says.
struct Dress {
    name: String,
    time: String,
    words: String,
    said: String,
    fill: Color,
    bar: Color,
    /// How many lines it has room for.
    lines: usize,
}

impl Week {
    fn block(&self, key: &str) -> Option<Rc<Block>> {
        self.blocks.borrow().iter().find(|block| block.key == key).cloned()
    }

    fn days(&self) -> usize {
        self.heads.len()
    }

    fn wide(&self) -> f32 {
        (self.width.get() - GUTTER).max(0.) / self.days() as f32
    }

    /// The days that show, counted from the first.
    fn day_of(&self, day: Date) -> Option<usize> {
        (0..self.days()).find(|&i| self.shown.get().plus_days(i as i64) == day)
    }

    /// The events as they show, with the lifted one where it would go.
    fn events(&self) -> Vec<ScheduleEvent> {
        let mut events = self.events.get();
        if let Some(lift) = &*self.lift.borrow()
            && let Some(event) = events.get_mut(lift.index)
        {
            event.clone_from(&lift.now);
        }
        events
    }

    /// The events of the days that show, by their time, and what each is known by.
    fn visible(&self, events: &[ScheduleEvent]) -> Vec<(String, usize)> {
        let mut nth: HashMap<&str, usize> = HashMap::new();
        let mut visible = Vec::new();
        for (i, event) in events.iter().enumerate() {
            let nth = nth.entry(&event.name).and_modify(|nth| *nth += 1).or_insert(0);
            if let Some(day) = self.day_of(event.day) {
                visible.push(((day, event.span()), format!("{}\n{nth}", event.name), i));
            }
        }
        visible.sort_by_key(|(at, _, i)| (*at, *i));
        visible.into_iter().map(|(_, key, i)| (key, i)).collect()
    }

    fn rect(&self, day: usize, (from, to): (i32, i32), (left, share): (f32, f32)) -> Rect {
        let (hour, wide) = (self.options.get().hour, self.wide());
        let room = (wide - FREE).max(0.);
        let height = ((to - from) as f32 / 60. * hour - 1.5).max(LEAST);
        let x = GUTTER + day as f32 * wide + left * room;
        Rect::new(x, from as f32 / 60. * hour, (share * room - 1.5).max(0.), height)
    }

    fn dress(&self, event: &ScheduleEvent, is_lifted: bool) -> Dress {
        let (theme, options) = (self.theme.get(), self.options.get());
        let tint = event.tint.unwrap_or(theme.accent);
        let (from, to) = event.span();
        let height = self.rect(0, (from, to), (0., 1.)).h;
        Dress {
            name: event.name.clone(),
            time: self.time_in((from, to), f32::MAX),
            words: event.words.clone(),
            said: options.words(event, is_lifted),
            fill: theme.surface.lerp(tint, if is_lifted { 0.26 } else { 0.17 }),
            bar: tint,
            lines: 1 + usize::from(height >= TWO_LINES) + usize::from(height >= THREE_LINES),
        }
    }

    /// Has the blocks show the events: those that are new come, and those that are gone go.
    fn fill(&self, ui: &mut Ui, beside: Option<f32>) {
        let Some(layer) = self.layer.get() else { return self.is_behind.set(true) };
        let events = self.events();
        let mut old = self.blocks.take();
        let place = old.iter().position(|block| block.key == *self.current.borrow()).unwrap_or(0);
        let mut blocks = Vec::new();
        let mut come = Vec::new();
        for (nth, (key, index)) in self.visible(&events).into_iter().enumerate() {
            let block = match old.iter().position(|block| block.key == key) {
                Some(at) => old.swap_remove(at),
                None => {
                    let block = Rc::new(Block::new(key, index));
                    let el = self.block_el(&block, &events[index]);
                    ui.insert(layer, nth, el);
                    come.push(block.clone());
                    block
                }
            };
            block.index.set(index);
            blocks.push(block);
        }
        let gone: Vec<NodeId> = old.iter().filter_map(|block| block.float.node.get()).collect();
        let had_focus = ui.focused().is_some_and(|node| gone.contains(&node));
        gone.into_iter().for_each(|node| ui.remove(node));
        self.blocks.replace(blocks);
        let current = self.current.borrow().clone();
        if self.block(&current).is_none() {
            let blocks = self.blocks.borrow();
            let next = blocks.get(place).or(blocks.last()).map(|block| block.key.clone());
            self.current.replace(next.unwrap_or_default());
        }
        self.say(ui, &events);
        self.arrange(ui, false);
        // It goes on to the event that stood after the one that is gone.
        if had_focus && let Some(node) = self.block(&self.current.borrow()).and_then(|block| block.float.node.get()) {
            move_focus(ui, node);
        }
        if let Some(beside) = beside {
            come.iter().for_each(|block| block.float.come_from(beside));
            self.start(ui);
        }
    }

    /// Gives each block the look and the words of its event. Its time is written once it has its width.
    fn say(&self, ui: &mut Ui, events: &[ScheduleEvent]) {
        let current = self.current.borrow().clone();
        for block in &*self.blocks.borrow() {
            let is_lifted = self.lift.borrow().as_ref().is_some_and(|lift| lift.key == block.key);
            let dress = self.dress(&events[block.index.get()], is_lifted);
            let slots = [&block.float.node, &block.body, &block.name, &block.words];
            let [Some(node), Some(body), Some(name), Some(words)] = slots.map(Slot::get) else { continue };
            for (id, says) in [(name, &dress.name), (words, &dress.words)] {
                ui.set_text(id, says);
            }
            ui.set_paint(node, |p| p.bg = dress.bar);
            ui.set_paint(body, |p| p.bg = dress.fill);
            ui.set_style(body, |s| s.flex_direction = direction(dress.lines));
            show_or_hide(ui, words, dress.lines == 3 && !dress.words.is_empty());
            ui.set_access(node, |a| {
                a.label = Some(dress.name.clone());
                a.value = AccessValue::Text(dress.said.clone());
            });
            ui.set_tab_index(node, if block.key == current { 0 } else { -1 });
        }
    }

    /// Puts the first hour at the top, unless the user has scrolled since. What it is in may get its height later.
    fn begin(&self, ui: &mut Ui) {
        let Some(view) = self.view.get() else { return };
        let options = self.options.get();
        if self.began.get().is_none_or(|began| ui.scroll_y(view) == Some(began)) {
            ui.scroll_to(view, f32::from(options.first_hour.min(23)) * options.hour - 10.);
            self.began.set(ui.scroll_y(view));
        }
    }

    /// Gives each block its place. They go there on their own, or at once.
    fn arrange(&self, ui: &mut Ui, at_once: bool) {
        if self.width.get() <= 0. {
            return;
        }
        let events = self.events();
        let blocks = self.blocks.borrow().clone();
        let lifted = self.lift.borrow().as_ref().map(|lift| lift.key.clone());
        // One that is drawn higher than its time is long takes the room of what follows.
        let least = (LEAST / self.options.get().hour * 60.).min(DAY as f32) as i32;
        for day in 0..self.days() {
            let date = self.shown.get().plus_days(day as i64);
            let of_day = |block: &&Rc<Block>| events[block.index.get()].day == date;
            // The lifted one lies over the others, who do not make room before it is put down.
            let (held, others): (Vec<_>, Vec<_>) =
                blocks.iter().filter(of_day).partition(|block| Some(&block.key) == lifted.as_ref());
            let drawn = |(from, to): (i32, i32)| (from, to.max(from + least));
            let spans: Vec<_> = others.iter().map(|block| drawn(events[block.index.get()].span())).collect();
            let others = others.into_iter().zip(lanes(&spans));
            for (block, share) in others.chain(held.into_iter().map(|block| (block, (0., 1.)))) {
                let span = events[block.index.get()].span();
                let rect = self.rect(day, span, share);
                block.float.aim(ui, rect, at_once);
                if let Some(time) = block.time.get() {
                    ui.set_text(time, &self.time_in(span, rect.w));
                }
            }
        }
        self.start(ui);
    }

    /// The time from and to, or in a narrow block only from when.
    fn time_in(&self, (from, to): (i32, i32), wide: f32) -> String {
        let options = self.options.get();
        let start = options.clock(from, true);
        let both = format!("{start} – {}", options.clock(to, true));
        // A digit is a bit over half as wide as it is high, and a colon less.
        let long = both.chars().count() as f32 * 0.45 * SMALL * self.theme.get().text_size;
        if wide - 13. < long { start } else { both }
    }

    fn start(&self, ui: &mut Ui) {
        if let (Some(field), Some(me)) = (self.field.get(), self.me.upgrade()) {
            run(ui, field, &self.moves, move |ui, _, secs| {
                let blocks = me.blocks.borrow().clone();
                // Each has its step, also when one before it still moves.
                blocks.iter().filter(|block| !block.float.step(ui, secs, shadow)).count() > 0
            });
        }
    }

    /// Writes the names of the days that show, and marks today.
    fn say_days(&self, ui: &mut Ui) {
        let (theme, options) = (self.theme.get(), self.options.get());
        for (i, [name, number]) in self.heads.iter().enumerate() {
            let date = self.shown.get().plus_days(i as i64);
            let is_today = options.calendar.today == Some(date);
            if let Some(name) = name.get() {
                ui.set_text(name, &options.calendar.weekdays[usize::from(date.weekday())]);
            }
            if let Some(number) = number.get() {
                ui.set_text(number, &date.day().to_string());
                let (ink, fill) = theme.day_of_head(is_today);
                ui.set_text_color(number, ink);
                ui.set_paint(number, |p| p.bg = fill);
            }
        }
        [&self.lines, &self.line].into_iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
    }

    /// Shows the time over which a new event would go.
    fn show_ghost(&self, ui: &mut Ui) {
        let over = match self.pull.get() {
            Some(Pull::Adds { day, over: Some(over), .. }) => Some((day, over)),
            _ => None,
        };
        let (Some(ghost), Some(time)) = (self.ghost.get(), self.ghost_time.get()) else { return };
        show_or_hide(ui, ghost, over.is_some());
        // It keeps nothing of the last one while it is hidden.
        let Some((day, (from, to))) = over else {
            ui.set_text(time, "");
            return ui.set_style(ghost, |s| (s.inset, s.size) = (Style::DEFAULT.inset, Style::DEFAULT.size));
        };
        let (rect, options) = (self.rect(day, (from, to), (0., 1.)), self.options.get());
        ui.set_text(time, &format!("{} – {}", options.clock(from, true), options.clock(to, true)));
        ui.set_style(ghost, |s| {
            s.inset.left = LengthPercentageAuto::Length(rect.x);
            s.inset.top = LengthPercentageAuto::Length(rect.y);
            (s.size.width, s.size.height) = (Dimension::Length(rect.w), Dimension::Length(rect.h));
        });
    }

    fn paint_lines(&self, c: &mut Canvas) {
        let (theme, options) = (self.theme.get(), self.options.get());
        let wide = (c.size.w - GUTTER) / self.days() as f32;
        if let Some(day) = options.calendar.today.and_then(|today| self.day_of(today)) {
            let column = Rect::new(GUTTER + day as f32 * wide, 0., wide, c.size.h);
            c.rect(column, theme.accent.opacity(0.05));
        }
        let ink = theme.border.opacity(0.75);
        for hour in 1..24 {
            c.rect(Rect::new(GUTTER - 6., hour as f32 * options.hour - 0.5, c.size.w - GUTTER + 6., 1.), ink);
        }
        for day in 0..self.days() {
            c.rect(Rect::new(GUTTER + day as f32 * wide - 0.5, 0., 1., c.size.h), ink);
        }
    }

    /// The line of the time now, over the events of today.
    fn paint_now(&self, c: &mut Canvas) {
        let (theme, options) = (self.theme.get(), self.options.get());
        let today = options.calendar.today.and_then(|today| self.day_of(today));
        let Some((day, now)) = today.zip(options.now) else { return };
        let wide = (c.size.w - GUTTER) / self.days() as f32;
        let (x, y) = (GUTTER + day as f32 * wide, now.seconds() as f32 / 3600. * options.hour);
        c.rounded_rect(Rect::new(x, y - 1., wide, 2.), Corners::all(1.), theme.danger);
        c.rounded_rect(Rect::new(x - 4., y - 4., 8., 8.), Corners::all(4.), theme.danger);
    }

    /// The day under a point of the window, and the minute there.
    fn under(&self, ui: &Ui, p: Point) -> Option<(usize, f32)> {
        let b = ui.drawn_bounds(self.field.get()?)?;
        let day = ((p.x - b.x - GUTTER) / self.wide().max(1.)).floor().clamp(0., self.days() as f32 - 1.);
        Some((day as usize, (p.y - b.y) / self.options.get().hour * 60.))
    }

    fn make_current(&self, ui: &mut Ui, key: &str) {
        self.current.replace(key.to_string());
        for block in &*self.blocks.borrow() {
            if let Some(node) = block.float.node.get() {
                ui.set_tab_index(node, if block.key == key { 0 } else { -1 });
            }
        }
    }

    fn lift(&self, ui: &mut Ui, key: &str, hand: Option<(Part, f32)>) {
        let Some(block) = self.block(key).filter(|_| self.lift.borrow().is_none()) else { return };
        let index = block.index.get();
        let was = self.events.get().swap_remove(index);
        self.lift.replace(Some(Lift { key: key.to_string(), index, now: was.clone(), was, hand }));
        block.float.lift(true);
        self.say(ui, &self.events());
        self.arrange(ui, false);
    }

    /// Forgets which event is lifted. It sinks where it is.
    fn forget_lift(&self) -> Option<Lift> {
        let lift = self.lift.take()?;
        self.block(&lift.key).into_iter().for_each(|block| block.float.let_go());
        Some(lift)
    }

    /// Puts the lifted event down where it would go, or where it was.
    fn put_down(&self, ui: &mut Ui, stays: bool) {
        let Some(Lift { index, was, now, .. }) = self.forget_lift() else { return };
        let mut events = self.events.get();
        let is_other = stays && was != now && index < events.len();
        if is_other {
            events[index].clone_from(&now);
            self.events.put(events.clone());
            // Home and End go by the time.
            let time = |block: &Rc<Block>| (events[block.index.get()].day, events[block.index.get()].span());
            self.blocks.borrow_mut().sort_by_key(time);
        }
        self.say(ui, &events);
        self.arrange(ui, false);
        if is_other {
            self.events.tell(ui, &self.on_act, ScheduleAct::Change(index, now));
        }
    }

    /// Puts the event down that the keyboard has lifted, as the focus goes elsewhere.
    fn leave(&self, ui: &mut Ui, key: &str) {
        if self.lift.borrow().as_ref().is_some_and(|lift| lift.key == key && lift.hand.is_none()) {
            self.put_down(ui, true);
        }
    }

    /// Moves the lifted event to a day of those that show, and to a span.
    fn go_to(&self, ui: &mut Ui, day: usize, span: (i32, i32)) {
        let date = self.shown.get().plus_days(day as i64);
        let is_other = match &mut *self.lift.borrow_mut() {
            Some(lift) if lift.now.day != date || lift.now.span() != span => {
                lift.now = lift.now.at(date, span);
                true
            }
            _ => false,
        };
        if is_other {
            self.say(ui, &self.events());
            self.arrange(ui, false);
        }
    }

    fn drag(&self, ui: &mut Ui, node: NodeId, key: &str, part: Part, event: DragEvent) {
        self.hand.set(event.pos);
        match event.phase {
            DragPhase::Start => {
                ui.stop_timer(node);
                // The last drag has no end if its event went away meanwhile.
                self.has_moved.set(None);
                self.pull.set(None);
                self.make_current(ui, key);
                // An event that the keyboard has lifted is put down by a press.
                self.put_down(ui, true);
                self.pressed.set(Some(event.pos));
                if ui.pointer_is_finger() {
                    let (me, key) = (self.me.clone(), key.to_string());
                    ui.after(node, HOLD, move |ui, _| {
                        me.upgrade().into_iter().for_each(|me| me.grab(ui, &key, part));
                    });
                }
            }
            DragPhase::Move => {
                if self.scroll(ui, event.pos) {
                    return;
                }
                if let Some(from) = self.pressed.get().filter(|&from| is_far(ui, from, event.pos)) {
                    if ui.pointer_is_finger() {
                        ui.stop_timer(node);
                        self.has_moved.set(Some(node));
                        self.pull.set(Some(Pull::Scrolls { last: from }));
                        self.scroll(ui, event.pos);
                        return;
                    }
                    self.grab(ui, key, part);
                }
                self.follow(ui);
            }
            DragPhase::End => {
                self.pressed.set(None);
                self.pull.set(None);
                // The click that may follow comes at once.
                let me = self.me.clone();
                ui.after(node, Duration::ZERO, move |_, _| {
                    me.upgrade().into_iter().for_each(|me| me.has_moved.set(None));
                });
                if self.lift.borrow().as_ref().is_some_and(|lift| lift.hand.is_some()) {
                    self.follow(ui);
                    self.put_down(ui, true);
                }
            }
        }
    }

    /// The hand takes the event that it came down on.
    fn grab(&self, ui: &mut Ui, key: &str, part: Part) {
        let Some(from) = self.pressed.take() else { return };
        // A finger may have slipped a bit before it rested, which pulls nothing.
        let from = if ui.pointer_is_finger() { self.hand.get() } else { from };
        let block = self.block(key);
        self.has_moved.set(block.as_ref().and_then(|block| block.float.node.get()));
        let index = block.map(|block| block.index.get());
        let span = index.and_then(|index| Some(self.events.get().get(index)?.span()));
        if let (Some(span), Some((_, minute))) = (span, self.under(ui, from)) {
            let edge = if part == Part::Whole { span.0 } else { span.1 };
            self.lift(ui, key, Some((part, minute - edge as f32)));
        }
    }

    /// Has the hours go with a finger that scrolls, and the page once they are at their end. Returns whether there is
    /// one.
    fn scroll(&self, ui: &mut Ui, to: Point) -> bool {
        let Some(Pull::Scrolls { last }) = self.pull.get() else { return false };
        self.pull.set(Some(Pull::Scrolls { last: to }));
        let by = point(to.x - last.x, to.y - last.y);
        self.field.get().into_iter().for_each(|field| scroll_by_finger(ui, field, by));
        true
    }

    /// Has what is in the hand go to where the hand is, also after the view has scrolled under it.
    fn follow(&self, ui: &mut Ui) {
        let at = self.hand.get();
        let Some((day, minute)) = self.under(ui, at) else { return };
        let options = self.options.get();
        let step = options.step();
        let lifted = self
            .lift
            .borrow()
            .as_ref()
            .and_then(|lift| Some((lift.hand?, lift.now.day, lift.was.span(), lift.least(step))));
        if let Some(((part, grab), date, (from, to), least)) = lifted {
            // It goes by whole steps from the time that it had, as with the arrow keys.
            let along = |was: i32| was + options.snap(minute - grab - was as f32);
            match part {
                Part::Whole => {
                    let first = along(from).clamp(0, DAY - (to - from));
                    self.go_to(ui, day, (first, first + to - from));
                }
                Part::End => {
                    let day = self.day_of(date).unwrap_or(day);
                    self.go_to(ui, day, (from, along(to).clamp(from + least, DAY)));
                }
            }
        } else if let Some(Pull::Adds { day, from, .. }) = self.pull.get() {
            let first = (from / step as f32).floor() as i32 * step;
            let over = if minute >= first as f32 {
                (first, options.snap(minute).clamp((first + step).min(DAY), DAY))
            } else {
                (options.snap(minute).clamp(0, first), first + step)
            };
            self.pull.set(Some(Pull::Adds { day, from, over: Some(over) }));
            self.show_ghost(ui);
        } else {
            return;
        }
        let Some(field) = self.field.get() else { return };
        if is_near_edge(ui, field, at) && !self.follows.replace(true) {
            let me = self.me.clone();
            ui.after(field, FOLLOW, move |ui, field| {
                let Some(me) = me.upgrade() else { return };
                me.follows.set(false);
                let is_pulled = me.lift.borrow().as_ref().is_some_and(|lift| lift.hand.is_some());
                let is_held = is_pulled || matches!(me.pull.get(), Some(Pull::Adds { over: Some(_), .. }));
                if is_held && scroll_near_edges(ui, field, me.hand.get()) {
                    me.follow(ui);
                }
            });
        }
    }

    /// A drag that began on free time.
    fn drag_free(&self, ui: &mut Ui, event: DragEvent) {
        self.hand.set(event.pos);
        match event.phase {
            DragPhase::Start => {
                self.put_down(ui, true);
                self.pressed.set(Some(event.pos));
                let left = self.field.get().and_then(|field| ui.drawn_bounds(field)).map_or(0., |b| b.x + GUTTER);
                let pull = if ui.pointer_is_finger() {
                    Some(Pull::Scrolls { last: event.pos })
                } else {
                    let under = self.under(ui, event.pos).filter(|_| event.pos.x > left);
                    under.map(|(day, from)| Pull::Adds { day, from, over: None })
                };
                self.pull.set(pull);
            }
            DragPhase::Move => {
                let Some(from) = self.pressed.get() else { return };
                self.has_pulled.set(self.has_pulled.get() || is_far(ui, from, event.pos));
                if self.scroll(ui, event.pos) {
                    return;
                }
                if let Some(Pull::Adds { over, .. }) = self.pull.get()
                    && (over.is_some() || is_far(ui, from, event.pos))
                {
                    self.follow(ui);
                }
            }
            DragPhase::End => {
                self.pressed.set(None);
                let pull = self.pull.take();
                self.show_ghost(ui);
                if let Some(Pull::Adds { day, over: Some(over), .. }) = pull {
                    self.add(ui, day, over);
                }
            }
        }
    }

    fn add(&self, ui: &mut Ui, day: usize, span: (i32, i32)) {
        let date = self.shown.get().plus_days(day as i64);
        let event = ScheduleEvent::new("", date, Time::MIN, Time::MIN).at(date, span);
        self.events.tell(ui, &self.on_act, ScheduleAct::Add(event));
    }

    /// A second press on free time adds an hour there.
    fn press_free(&self, ui: &mut Ui, press: PressEvent) -> bool {
        let is_free = !self.has_pulled.take() && press.button == PointerButton::Primary && press.count == 2;
        let Some((day, minute)) = self.under(ui, press.pos).filter(|_| is_free && press.local.x > GUTTER) else {
            return false;
        };
        self.pull.set(None);
        let from = ((minute / 30.).floor() as i32 * 30).clamp(0, DAY - 60);
        self.add(ui, day, (from, from + 60));
        true
    }

    fn open(&self, ui: &mut Ui, node: NodeId, key: &str) {
        if let Some(block) = self.block(key).filter(|_| self.has_moved.take() != Some(node)) {
            self.events.tell(ui, &self.on_act, ScheduleAct::Open(block.index.get()));
        }
    }

    /// Moves the lifted event as an arrow key says, or its end.
    fn nudge(&self, ui: &mut Ui, key: &str, sizes: bool) {
        let step = self.options.get().step();
        let lifted = self.lift.borrow().as_ref().map(|lift| (lift.now.day, lift.now.span(), lift.least(step)));
        let Some((date, (from, to), least)) = lifted else { return };
        let day = self.day_of(date).unwrap_or(0);
        let by = if key == "up" { -step } else { step };
        match key {
            "left" => self.go_to(ui, day.saturating_sub(1), (from, to)),
            "right" => self.go_to(ui, (day + 1).min(self.days() - 1), (from, to)),
            _ if sizes => self.go_to(ui, day, (from, (to + by).clamp(from + least, DAY))),
            _ => {
                let next = (from + by).clamp(0, DAY - (to - from));
                self.go_to(ui, day, (next, next + to - from));
            }
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let current = self.current.borrow().clone();
        let Some(block) = self.block(&current) else { return false };
        let node = block.float.node.get();
        if ui.focused().is_none() || ui.focused() != node || key.control || key.command || key.option {
            return false;
        }
        let (is_lifted, changes) = (self.lift.borrow().is_some(), self.options.get().changes);
        let blocks = self.blocks.borrow().clone();
        let to = match key.name.as_str() {
            "space" if changes => {
                if is_lifted {
                    self.put_down(ui, true);
                } else {
                    self.lift(ui, &current, None);
                    // A press may have given it the focus. From now on the focus shows, and its end is heard of.
                    node.into_iter().for_each(|node| ui.focus_visible(node));
                }
                return true;
            }
            "enter" | "escape" if is_lifted => {
                self.put_down(ui, key.name == "enter");
                return true;
            }
            "delete" | "backspace" if changes && !is_lifted => {
                self.events.tell(ui, &self.on_act, ScheduleAct::Remove(block.index.get()));
                return true;
            }
            name @ ("left" | "right" | "up" | "down") => {
                if is_lifted {
                    self.nudge(ui, name, key.shift);
                    ui.layout();
                    node.into_iter().for_each(|node| ui.reveal(node));
                    return true;
                }
                let boxes: Vec<Rect> = blocks.iter().filter_map(|block| block.float.home()).collect();
                blocks.iter().position(|block| block.key == current).and_then(|at| toward(&boxes, at, name))
            }
            "home" if !is_lifted => Some(0),
            "end" if !is_lifted => Some(blocks.len() - 1),
            _ => return false,
        };
        if let Some(next) = to.and_then(|to| blocks.get(to)) {
            self.make_current(ui, &next.key);
            next.float.node.get().into_iter().for_each(|node| ui.focus_visible(node));
        }
        true
    }

    fn block_el(&self, block: &Block, event: &ScheduleEvent) -> El {
        let theme = self.theme.get();
        let dress = self.dress(event, false);
        let (me, key) = (&self.me, &block.key);
        let on = |f: fn(&Week, &mut Ui, NodeId, &str, Option<DragEvent>)| {
            let (me, key) = (me.clone(), key.clone());
            move |ui: &mut Ui, node: NodeId, event: Option<DragEvent>| {
                if let Some(me) = me.upgrade() {
                    f(&me, ui, node, &key, event);
                }
            }
        };
        let whole = on(|me, ui, node, key, event| {
            event.into_iter().for_each(|event| me.drag(ui, node, key, Part::Whole, event));
        });
        let end = on(|me, ui, _, key, event| {
            // The timer after a drag is one of the event, whose click is meant.
            let node = me.block(key).and_then(|block| block.float.node.get());
            event.zip(node).into_iter().for_each(|(event, node)| me.drag(ui, node, key, Part::End, event));
        });
        let opened = on(|me, ui, node, key, _| me.open(ui, node, key));
        let left = on(|me, ui, _, key, _| me.leave(ui, key));
        let small = theme.text_size * SMALL;
        let line = |words: &str| {
            text(words)
                .flex_shrink_0()
                .style(|s| s.max_size.width = LengthPercentageAuto::Percent(1.))
                .truncate()
                .text_size(small)
                .line_height(16.)
        };
        let name = line(&dress.name).slot(&block.name).font_weight(FONT_SEMIBOLD);
        let time = line(&dress.time).slot(&block.time).tabular_numbers().text_color(theme.text.opacity(0.75));
        let words = line(&dress.words).slot(&block.words).text_color(theme.text.opacity(0.75));
        let words = words.when(dress.lines < 3 || dress.words.is_empty(), El::hidden);
        // The bar at its left is what the body leaves of the block.
        let body = div()
            .slot(&block.body)
            .flex_1()
            .flex_row()
            .overflow_hidden()
            .style(|s| {
                s.flex_direction = direction(dress.lines);
                s.margin.left = LengthPercentageAuto::Length(3.);
                s.gap.width = LengthPercentage::Length(6.);
            })
            .pl(6.)
            .pr(4.)
            .pt(1.)
            .rounded(3.)
            .bg(dress.fill)
            .children([name, time, words]);
        let edge = div()
            .absolute()
            .left(0.)
            .right(0.)
            .bottom(0.)
            .h(EDGE)
            .cursor(Cursor::ResizeY)
            .on_drag(move |ui, node, event| end(ui, node, Some(event)));
        let changes = self.options.get().changes;
        div()
            .slot(&block.float.node)
            .role(Role::ListItem)
            .access_label(dress.name)
            .access_value(AccessValue::Text(dress.said))
            .when(changes, |el| el.access_help(&*self.options.get().help))
            .tab_index(if *key == *self.current.borrow() { 0 } else { -1 })
            .absolute()
            .left(0.)
            .top(0.)
            .flex_row()
            .rounded(5.)
            .bg(dress.bar)
            .cursor(Cursor::Pointer)
            .focusable()
            .focus_ring(theme.focus, 2., 1.)
            .on_focus_visible(move |ui, node, on| {
                if !on {
                    left(ui, node, None);
                }
            })
            .on_click(move |ui, node| opened(ui, node, None))
            // A press on an event is none on the free time behind it. That of another button is for the app.
            .on_press(|_, _, press| press.button == PointerButton::Primary)
            .child(body)
            .when(changes, |el| el.on_drag(move |ui, node, event| whole(ui, node, Some(event))).child(edge))
    }
}

impl Block {
    fn new(key: String, index: usize) -> Block {
        Block {
            key,
            index: Cell::new(index),
            float: Afloat::default(),
            body: Slot::default(),
            name: Slot::default(),
            time: Slot::default(),
            words: Slot::default(),
        }
    }
}

fn show_or_hide(ui: &mut Ui, id: NodeId, shows: bool) {
    ui.set_style(id, |s| s.display = if shows { Display::Flex } else { Display::None });
}

/// An event with one line has its time beside its name.
fn direction(lines: usize) -> FlexDirection {
    if lines == 1 { FlexDirection::Row } else { FlexDirection::Column }
}

fn shadow(lift: f32) -> Shadow {
    Shadow::new(Color::BLACK.opacity(0.22 * lift.min(1.)), point(0., 8. * lift), 20. * lift, -2. * lift)
}

impl Lasting for Week {
    fn fits(&self, next: &Self) -> bool {
        self.first.fits(&next.first) && self.events.fits(&next.events) && self.days() == next.days()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_act.go_on(&next.on_act);
        // The time goes on while an event is in the hand. All else has the events made anew.
        let timeless = |options: &ScheduleOptions| {
            let calendar = CalendarOptions { today: None, ..options.calendar.clone() };
            ScheduleOptions { now: None, calendar, ..options.clone() }
        };
        let was = self.options.get();
        self.options.take(&next.options);
        let is_other = self.theme.go_on(&next.theme) | (timeless(&was) != timeless(&self.options.get()));
        if is_other {
            self.dress_again(ui);
        }
        self.first.go_on(ui, self, &next.first, false);
        self.events.go_on(ui, self, &next.events, false);
        self.say_days(ui);
        self.show_ghost(ui);
    }
}

impl Week {
    /// Makes the events anew, where they are, as the theme or the words are others.
    fn dress_again(&self, ui: &mut Ui) {
        // The hand holds a node that goes now. What the keyboard has lifted stays so.
        let is_held = self.lift.borrow().as_ref().is_some_and(|lift| lift.hand.is_some());
        if is_held || !self.options.get().changes {
            self.forget_lift();
        }
        let Some(layer) = self.layer.get() else { return };
        let (events, old, nodes) = (self.events(), self.blocks.take(), ui.children(layer));
        let is_focused = |block: &&Rc<Block>| ui.focused().is_some() && ui.focused() == block.float.node.get();
        let focused = old.iter().find(is_focused).map(|block| block.key.clone());
        ui.clear_children(layer);
        let blocks: Vec<_> = old.iter().map(|was| Rc::new(Block::new(was.key.clone(), was.index.get()))).collect();
        // The nodes keep their order, which is not that of the times once an event was moved.
        let mut pairs: Vec<_> = blocks.iter().zip(&old).collect();
        pairs.sort_by_key(|(_, was)| nodes.iter().position(|&node| Some(node) == was.float.node.get()));
        for (nth, (block, _)) in pairs.iter().enumerate() {
            let el = self.block_el(block, &events[block.index.get()]);
            ui.insert(layer, nth, el);
        }
        self.blocks.replace(blocks.clone());
        self.say(ui, &events);
        self.arrange(ui, true);
        for (block, was) in blocks.iter().zip(&old) {
            block.float.take(&was.float);
            block.float.draw_again();
        }
        self.arrange(ui, false);
        if let Some(node) = focused.and_then(|key| self.block(&key)?.float.node.get()) {
            keep_focus(ui, node);
        }
    }
}

impl Show<Date> for Week {
    fn show(&self, ui: &mut Ui, first: Date) {
        let was = self.shown.replace(first);
        self.forget_lift();
        self.say_days(ui);
        self.fill(ui, Some(if first > was { SLIDE } else { -SLIDE }));
    }
}

impl Show<Vec<ScheduleEvent>> for Week {
    fn show(&self, ui: &mut Ui, _: Vec<ScheduleEvent>) {
        self.forget_lift();
        self.fill(ui, Some(0.));
    }
}

impl Theme {
    /// The colour of the number of a day over its column, and what is behind it.
    fn day_of_head(&self, is_today: bool) -> (Color, Color) {
        if is_today { (self.on_accent, self.accent) } else { (self.text, Color::TRANSPARENT) }
    }

    /// The days from `first` on side by side with their hours, and the events that are on them, for a calendar, a plan
    /// of shifts or a timetable. The user pulls an event to another day or time, and its lower edge to another end. A
    /// finger scrolls the hours and then the page, and takes an event once it has rested on it for a moment. A pull
    /// over free time, or a double press there, asks for a new event. Events at one time stand beside each other, and
    /// so do those too short to stand under each other. `on_act` is called with what the user did, see [`ScheduleAct`];
    /// give a [`Value`] for the first day to turn to another week, and one for the events to change them from outside.
    /// [`ScheduleOptions::days`] makes it a day, or a week of work.
    ///
    /// The events are one stop of Tab. The arrow keys go from one to another, Enter opens one, Space lifts it, the arrow
    /// keys move it then and with Shift its end, Space puts it down, Escape puts it back, and Delete asks to take it
    /// away. It is 520 px high unless the app sizes it, and the hours scroll in it. An event without room for more shows
    /// only when it begins.
    ///
    /// ```
    /// use organza_widgets::{Date, ScheduleAct, ScheduleEvent, ScheduleOptions, Theme, Time};
    ///
    /// let monday = Date::new(2027, 1, 4).unwrap();
    /// let at = |hour, minute| Time::new(hour, minute, 0).unwrap();
    /// let events = vec![ScheduleEvent::new("Stand-up", monday, at(9, 0), at(9, 30)).words("Room 4")];
    /// let week = Theme::light().week_schedule(monday, events, &ScheduleOptions::default(), |_, act| match act {
    ///     ScheduleAct::Change(event, to) => println!("event {event} is at {} on {}", to.from, to.day),
    ///     act => println!("{act:?}"),
    /// });
    /// # let _ = week;
    /// ```
    pub fn week_schedule(
        &self,
        first: impl Into<Value<Date>>,
        events: impl Into<Value<Vec<ScheduleEvent>>>,
        options: &ScheduleOptions,
        on_act: impl FnMut(&mut Ui, ScheduleAct) + 'static,
    ) -> El {
        let (first, events) = (first.into(), events.into());
        let days = options.days.clamp(1, 31);
        let week = Rc::new_cyclic(|me| Week {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            first: first.clone(),
            events: events.clone(),
            shown: Cell::new(first.get()),
            heads: (0..days).map(|_| Default::default()).collect(),
            view: Slot::default(),
            field: Slot::default(),
            lines: Slot::default(),
            layer: Slot::default(),
            line: Slot::default(),
            ghost: Slot::default(),
            ghost_time: Slot::default(),
            blocks: RefCell::default(),
            width: Cell::new(0.),
            is_behind: Cell::new(false),
            began: Cell::new(None),
            lift: RefCell::default(),
            pull: Cell::new(None),
            pressed: Cell::new(None),
            hand: Cell::new(Point::default()),
            has_moved: Cell::new(None),
            has_pulled: Cell::new(false),
            current: RefCell::default(),
            follows: Cell::new(false),
            moves: Moves::default(),
            on_act: Callback::new(on_act),
            me: me.clone(),
        });
        first.shown_by(&week);
        events.shown_by(&week);
        let given = events.get();
        let visible = week.visible(&given);
        week.current.replace(visible.first().map(|(key, _)| key.clone()).unwrap_or_default());
        let blocks = visible.into_iter().map(|(key, index)| {
            let block = Rc::new(Block::new(key, index));
            let el = week.block_el(&block, &given[index]);
            week.blocks.borrow_mut().push(block);
            el
        });
        let blocks: Vec<El> = blocks.collect();
        let shared = Local::of(&week);
        let small = self.text_size * SMALL;
        let heads = week.heads.iter().enumerate().map(|(i, [name, number])| {
            let date = first.get().plus_days(i as i64);
            let (ink, fill) = self.day_of_head(options.calendar.today == Some(date));
            let name = text(&*options.calendar.weekdays[usize::from(date.weekday())])
                .slot(name)
                .text_size(small)
                .text_color(self.muted);
            let number = text(date.day().to_string())
                .slot(number)
                .tabular_numbers()
                .font_weight(FONT_SEMIBOLD)
                .text_color(ink)
                .bg(fill)
                .min_w(26.)
                .h(26.)
                .line_height(26.)
                .text_center()
                .rounded(13.);
            div().flex_1().min_w_0().flex_row().items_center().justify_center().gap(4.).children([name, number])
        });
        let heads =
            div().flex_shrink_0().h(HEAD).pl(GUTTER).flex_row().items_center().children(heads.collect::<Vec<_>>());
        let hours = (1..24).map(|hour| {
            // Its middle is at the line of the hour.
            let place = div().absolute().left(0.).w(GUTTER - 12.).top(hour as f32 * options.hour - 8.);
            let clock = text(options.clock(hour * 60, true)).tabular_numbers().whitespace_nowrap().line_height(16.);
            place.flex_row().justify_end().child(clock.text_size(small * 0.92).text_color(self.muted))
        });
        let hours =
            div().absolute().left(0.).top(0.).access_hidden().ignore_pointer().children(hours.collect::<Vec<_>>());
        let painted = |slot: &Slot, paint: fn(&Week, &mut Canvas)| {
            let drawn = shared.clone();
            let canvas = canvas(move |c: &mut Canvas| paint(&drawn.get(), c)).slot(slot).access_hidden();
            canvas.ignore_pointer().absolute().left(0.).right(0.).top(0.).bottom(0.)
        };
        let ghost_time = text("").slot(&week.ghost_time).tabular_numbers().truncate().text_size(small).line_height(16.);
        let ghost = div()
            .slot(&week.ghost)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .px(8.)
            .pt(1.)
            .rounded(5.)
            .border(1.5)
            .border_color(self.accent)
            .bg(self.accent.opacity(0.12))
            .text_color(self.accent)
            .child(ghost_time)
            .hidden();
        let layer = div().slot(&week.layer).absolute().left(0.).top(0.).keep_children().children(blocks);
        let (sized, dragged, pressed, keys) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let begun = shared.clone();
        let field = div()
            .slot(&week.field)
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(24. * options.hour)
            .when(options.changes, |el| {
                el.on_drag(move |ui, _, event| dragged.get().drag_free(ui, event))
                    .on_press(move |ui, _, press| pressed.get().press_free(ui, press))
            })
            .child(painted(&week.lines, Week::paint_lines))
            .child(hours)
            .child(layer)
            .child(ghost)
            .child(painted(&week.line, Week::paint_now))
            .child(on_width(move |ui, width| {
                let week = sized.get();
                week.width.set(width);
                if week.is_behind.take() {
                    week.say_days(ui);
                    week.fill(ui, None);
                }
                week.arrange(ui, true);
            }));
        let view = div().slot(&week.view).flex_1().min_h_0().w_full().overflow_y_scroll().flex_col().child(field);
        div()
            .local(&shared)
            .role(Role::List)
            .w_full()
            .h(HEIGHT)
            .flex_col()
            .text_size(self.text_size)
            .text_color(self.text)
            .disabled_opacity(DISABLED)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .child(heads)
            .child(view)
            .child(on_size(move |ui, _| begun.get().begin(ui)))
    }
}

#[cfg(test)]
mod tests {
    use organza::View;

    use super::*;
    use crate::test_support::*;

    fn day(day: u8) -> Date {
        Date::new(2027, 1, day).unwrap()
    }

    fn time(hour: u8, minute: u8) -> Time {
        Time::new(hour, minute, 0).unwrap()
    }

    fn event(name: &str, on: u8, from: (u8, u8), to: (u8, u8)) -> ScheduleEvent {
        ScheduleEvent::new(name, day(on), time(from.0, from.1), time(to.0, to.1))
    }

    /// Two at one time on Monday, one on Tuesday, and one a week later.
    fn events() -> Vec<ScheduleEvent> {
        vec![
            event("Review", 4, (9, 0), (11, 0)),
            event("Call", 4, (10, 0), (10, 30)),
            event("Lunch", 5, (12, 0), (13, 0)),
            event("Later", 12, (9, 0), (10, 0)),
        ]
    }

    /// Four days of 86 px, with hours of 40 px.
    fn options() -> ScheduleOptions {
        ScheduleOptions { days: 4, hour: 40., ..Default::default() }
    }

    type Parts = (Film, Value<Date>, Value<Vec<ScheduleEvent>>, Log<ScheduleAct>);

    fn film(options: &ScheduleOptions) -> Parts {
        let (first, value, log) = (Value::new(day(4)), Value::new(events()), Log::default());
        let el = Theme::light().week_schedule(&first, &value, options, logging(&log)).h(300.);
        let mut film = Film::of(el);
        film.rest();
        (film, first, value, log)
    }

    fn find(ui: &Ui, name: &str) -> Option<NodeId> {
        ui.access_tree().into_iter().find(|n| n.label == name && n.role == Role::ListItem).map(|n| n.id)
    }

    fn at(film: &Film, name: &str) -> Rect {
        film.ui.drawn_bounds(find(&film.ui, name).expect(name)).unwrap()
    }

    fn said(film: &Film, name: &str) -> String {
        match film.ui.access(find(&film.ui, name).expect(name)).unwrap().value.clone() {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    fn drag(film: &mut Film, from: Point, x: f32, y: f32) {
        press(&mut film.ui, from);
        for share in [0.3, 0.7, 1.] {
            move_to(&mut film.ui, point(from.x + x * share, from.y + y * share));
            film.go(0.05);
        }
        release(&mut film.ui, point(from.x + x, from.y + y));
        film.rest();
    }

    /// A place on an event, and one on its lower edge.
    fn on(film: &Film, name: &str) -> Point {
        let b = at(film, name);
        point(b.x + 12., b.y + 8.)
    }

    fn under(film: &Film, name: &str) -> Point {
        let b = at(film, name);
        point(b.x + 12., b.y + b.h - 3.)
    }

    #[test]
    fn events_at_one_time_stand_beside_each_other() {
        assert_eq!(lanes(&[(0, 60), (60, 120)]), [(0., 1.), (0., 1.)], "one after the other has all of the day");
        assert_eq!(lanes(&[(0, 60), (30, 90)]), [(0., 0.5), (0.5, 0.5)]);
        // The third one stands under the second, and the last one is alone.
        let four = lanes(&[(0, 120), (0, 30), (60, 90), (130, 140)]);
        assert_eq!(four, [(0., 0.5), (0.5, 0.5), (0.5, 0.5), (0., 1.)]);
        // Where nobody is at its right, an event goes on to the next one.
        let wide = lanes(&[(0, 60), (0, 60), (0, 60), (60, 120), (30, 120)]);
        assert_eq!(wide[3..], [(0., 0.75), (0.75, 0.25)]);
    }

    #[test]
    fn events_stand_at_their_time_and_the_hours_before_scroll_away() {
        let (film, ..) = film(&options());
        let (review, call, lunch) = (at(&film, "Review"), at(&film, "Call"), at(&film, "Lunch"));
        assert!((review.h - 78.5).abs() < 1. && (lunch.h - 38.5).abs() < 1., "{review:?} {lunch:?}");
        assert!((call.y - review.y - 40.).abs() < 0.6 && call.x > review.x + 30., "{call:?} {review:?}");
        assert!((lunch.y - review.y - 120.).abs() < 0.6 && (lunch.x - review.x - 86.).abs() < 0.6);
        assert!((review.y - (HEAD + 10. + 40.)).abs() < 0.6, "8:00 is at the top: {review:?}");
        assert!(find(&film.ui, "Later").is_none());
        assert_eq!(said(&film, "Call"), "Mo, 4 January 2027, 10:00 to 10:30");
    }

    #[test]
    fn the_first_hour_stays_at_the_top_of_a_week_that_grows_until_the_user_scrolls() {
        let week = |height: f32| {
            let events = vec![event("Review", 4, (9, 0), (11, 0))];
            div()
                .w(660.)
                .h(height)
                .flex_col()
                .child(Theme::light().week_schedule(day(4), events, &options(), |_, _| {}).flex_1().min_h_0())
        };
        let view = View::new(0., move |&height, _| week(height));
        let mut film = Film::of(view.el());
        film.rest();
        // It had no room at first, as in a tile that is not laid out yet.
        view.update(&mut film.ui, |height| *height = 420.);
        film.rest();
        assert!((at(&film, "Review").y - (HEAD + 10. + 40.)).abs() < 0.6, "{:?}", at(&film, "Review"));
        let hours = on(&film, "Review");
        film.ui.dispatch(organza::Event::Scroll { pos: hours, delta: point(0., 100.) });
        film.rest();
        let was = at(&film, "Review").y;
        view.update(&mut film.ui, |height| *height = 460.);
        film.rest();
        assert!((at(&film, "Review").y - was).abs() < 0.6 && (was - (HEAD + 50.)).abs() > 50., "{was}");
    }

    #[test]
    fn a_drag_moves_an_event_to_another_day_and_time() {
        let (mut film, _, value, log) = film(&options());
        let from = on(&film, "Review");
        drag(&mut film, from, 86. * 2., 42.);
        let moved = event("Review", 6, (10, 0), (12, 0));
        assert_eq!(*log.borrow(), [ScheduleAct::Change(0, moved.clone())]);
        assert_eq!(value.get()[0], moved);
        // The one that was beside it has the day for itself.
        assert!((at(&film, "Call").w - (86. - FREE - 1.5)).abs() < 1.);
        assert!((at(&film, "Review").w - (86. - FREE - 1.5)).abs() < 1.);
    }

    #[test]
    fn its_lower_edge_changes_its_length_to_a_step_at_least() {
        let (mut film, _, _, log) = film(&options());
        let from = under(&film, "Review");
        drag(&mut film, from, 0., 32.);
        drag(&mut film, point(from.x, from.y + 30.), 0., -140.);
        let acts = [(11, 45), (9, 15)].map(|to| ScheduleAct::Change(0, event("Review", 4, (9, 0), to)));
        assert_eq!(*log.borrow(), acts);
    }

    #[test]
    fn a_time_between_the_steps_stays_so() {
        let (mut film, _, value, log) = film(&options());
        value.set(&mut film.ui, vec![event("Talk", 4, (9, 10), (10, 0)), event("Note", 6, (9, 0), (9, 10))]);
        film.rest();
        let from = on(&film, "Talk");
        drag(&mut film, from, 86., 3.);
        let moved = event("Talk", 5, (9, 10), (10, 0));
        assert_eq!(*log.borrow(), [ScheduleAct::Change(0, moved.clone())], "to the next day at the same time");
        let from = on(&film, "Talk");
        drag(&mut film, from, 0., 4.8);
        assert_eq!(value.get()[0], moved, "a hand that shakes changes nothing");
        drag(&mut film, from, 0., 20.);
        assert_eq!(value.get()[0], event("Talk", 5, (9, 40), (10, 30)));
        let end = under(&film, "Talk");
        drag(&mut film, end, 0., 10.);
        assert_eq!(value.get()[0], event("Talk", 5, (9, 40), (10, 45)));
        // One shorter than a step is never made longer by what makes it shorter.
        tab(&mut film.ui);
        key(&mut film.ui, "end");
        key(&mut film.ui, "space");
        let shift =
            |film: &mut Film, name: &str| film.ui.key(&Key { name: name.into(), shift: true, ..Key::default() });
        shift(&mut film, "up");
        assert_eq!(said(&film, "Note"), "Lifted, We, 6 January 2027, 9:00 to 9:10");
        shift(&mut film, "down");
        assert_eq!(said(&film, "Note"), "Lifted, We, 6 January 2027, 9:00 to 9:25");
        shift(&mut film, "up");
        shift(&mut film, "up");
        assert_eq!(said(&film, "Note"), "Lifted, We, 6 January 2027, 9:00 to 9:10");
    }

    #[test]
    fn short_events_one_after_another_do_not_cover_each_other() {
        let (mut film, _, value, _) = film(&ScheduleOptions { days: 4, ..Default::default() });
        let names = ["Stand-up", "Triage", "Coffee", "Plan"];
        let quarter =
            |i: usize| event(names[i], 4, (9, 15 * i as u8), if i == 3 { (10, 0) } else { (9, 15 * i as u8 + 15) });
        value.set(&mut film.ui, (0..4).map(quarter).collect());
        film.rest();
        let boxes = names.map(|name| at(&film, name));
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.h >= LEAST - 0.5 && a.w > 30., "{a:?}");
            for b in &boxes[i + 1..] {
                let apart = a.right() <= b.x + 0.5 || b.right() <= a.x + 0.5 || a.bottom() <= b.y + 1.;
                assert!(apart, "{a:?} {b:?}");
            }
        }
        // Those of half an hour have the room.
        value.set(&mut film.ui, vec![event("A", 4, (9, 0), (9, 30)), event("B", 4, (9, 30), (10, 0))]);
        film.rest();
        assert_eq!(at(&film, "A").w, at(&film, "B").w);
        assert!((at(&film, "A").w - (86. - FREE - 1.5)).abs() < 1.);
    }

    #[test]
    fn a_press_of_another_button_on_an_event_is_for_the_app() {
        let heard = Log::default();
        let log = heard.clone();
        let week = Theme::light().week_schedule(day(4), events(), &options(), |_, _| {}).h(300.);
        let mut film = Film::of(week.on_press(move |_, _, press| {
            log.borrow_mut().push(press.button);
            true
        }));
        film.rest();
        let pos = on(&film, "Lunch");
        film.ui.dispatch(organza::Event::ButtonDown { pos, button: PointerButton::Secondary });
        assert_eq!(*heard.borrow(), [PointerButton::Secondary]);
        click(&mut film.ui, pos);
        assert_eq!(heard.borrow().len(), 1);
    }

    #[test]
    fn a_click_opens_and_a_drag_does_not() {
        let (mut film, _, _, log) = film(&options());
        let p = on(&film, "Call");
        click(&mut film.ui, p);
        assert_eq!(*log.borrow(), [ScheduleAct::Open(1)]);
        // Back to where it was: it has moved, and nothing has changed.
        press(&mut film.ui, p);
        for y in [30., 0.] {
            move_to(&mut film.ui, point(p.x, p.y + y));
            film.go(0.05);
        }
        release(&mut film.ui, p);
        film.rest();
        assert_eq!(log.borrow().len(), 1, "{log:?}");
        click(&mut film.ui, p);
        assert_eq!(log.borrow().len(), 2, "the next click opens again");
    }

    #[test]
    fn a_pull_over_free_time_and_a_double_press_ask_for_an_event() {
        let (mut film, _, value, log) = film(&options());
        let lunch = at(&film, "Lunch");
        // Three hours over the lunch, on the day after.
        let free = point(lunch.x + 86. + 20., lunch.y - 119.);
        drag(&mut film, free, 0., 61.);
        drag(&mut film, point(free.x, free.y + 60.), 0., -61.);
        press(&mut film.ui, point(free.x, free.y + 25.));
        release(&mut film.ui, point(free.x, free.y + 25.));
        assert_eq!(log.borrow().len(), 2, "a single press asks for nothing");
        press(&mut film.ui, point(free.x, free.y + 25.));
        release(&mut film.ui, point(free.x, free.y + 25.));
        let spans = [((9, 0), (10, 30)), ((9, 0), (10, 45)), ((9, 30), (10, 30))];
        assert_eq!(*log.borrow(), spans.map(|(from, to)| ScheduleAct::Add(event("", 6, from, to))));
        assert_eq!(value.get(), events(), "the app adds it");
        // None at the hours.
        drag(&mut film, point(20., free.y), 0., 60.);
        assert_eq!(log.borrow().len(), 3);
    }

    #[test]
    fn a_finger_scrolls_free_time() {
        let (mut film, _, _, log) = film(&options());
        let was = at(&film, "Lunch").y;
        let p = point(380., 250.);
        film.ui.set_pointer_is_finger(true);
        drag(&mut film, p, 0., -60.);
        assert!((was - at(&film, "Lunch").y - 60.).abs() < 1., "{} {}", was, at(&film, "Lunch").y);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_finger_goes_on_with_the_page_where_the_hours_end() {
        let (view, log) = (Slot::default(), Log::default());
        let events = vec![event("Late", 4, (22, 0), (23, 0))];
        let options = ScheduleOptions { first_hour: 23, ..options() };
        let week = Theme::light().week_schedule(day(4), events, &options, logging(&log)).h(300.);
        let page = div().w(400.).h(300.).slot(&view).overflow_y_scroll().flex_col();
        let mut film = Film::of(page.child(week.flex_shrink_0()).child(div().h(500.).flex_shrink_0()));
        film.rest();
        let scrolled = |film: &Film| film.ui.scroll_y(view.get().unwrap()).unwrap();
        film.ui.set_pointer_is_finger(true);
        let free = point(380., 250.);
        drag(&mut film, free, 0., -80.);
        assert!((scrolled(&film) - 80.).abs() < 1., "the hours are at their end: {}", scrolled(&film));
        let (from, was) = (on(&film, "Late"), at(&film, "Late").y);
        drag(&mut film, from, 0., 30.);
        assert!((at(&film, "Late").y - was - 30.).abs() < 1. && (scrolled(&film) - 80.).abs() < 1.);
        // At once from the same place, which is no second press.
        drag(&mut film, from, 0., -80.);
        assert!((scrolled(&film) - 80. - 50.).abs() < 30., "first the hours, and then the page: {}", scrolled(&film));
        assert!(log.borrow().is_empty(), "{log:?}");
    }

    #[test]
    fn an_event_that_goes_away_in_the_hand_leaves_nothing_behind() {
        for finger in [false, true] {
            let (mut film, _, value, log) = film(&options());
            film.ui.set_pointer_is_finger(finger);
            let from = on(&film, "Lunch");
            press(&mut film.ui, from);
            move_to(&mut film.ui, point(from.x, from.y - 20.));
            let mut left = value.get();
            left.remove(2);
            value.set(&mut film.ui, left);
            film.rest();
            release(&mut film.ui, point(from.x, from.y - 20.));
            film.ui.set_pointer_is_finger(false);
            tab(&mut film.ui);
            key(&mut film.ui, "enter");
            assert_eq!(*log.borrow(), [ScheduleAct::Open(1)], "Enter is no end of that pull");
            let from = on(&film, "Review");
            drag(&mut film, from, 0., 40.);
            assert_eq!(log.borrow()[1..], [ScheduleAct::Change(0, event("Review", 4, (10, 0), (12, 0)))]);
        }
    }

    #[test]
    fn what_is_set_before_the_week_is_on_the_page_shows_there() {
        type Told = Vec<(String, AccessValue, Option<Rect>)>;
        fn told(film: &Film) -> Told {
            let nodes = film.ui.access_tree().into_iter();
            nodes.map(|n| (n.label.to_string(), n.value.clone(), film.ui.drawn_bounds(n.id))).collect()
        }
        fn on_page(change: impl FnOnce(&mut Ui, &Value<Date>, &Value<Vec<ScheduleEvent>>)) -> Told {
            let (page, first, value) = (Slot::default(), Value::new(day(4)), Value::new(events()));
            let mut film = Film::of(div().slot(&page).w(400.).h(300.));
            let week = Theme::light().week_schedule(&first, &value, &options(), |_, _| {}).h(300.);
            change(&mut film.ui, &first, &value);
            film.ui.append(page.get().unwrap(), week);
            film.rest();
            told(&film)
        }
        let made = |first: Date, events: Vec<ScheduleEvent>| {
            let week = Theme::light().week_schedule(first, events, &options(), |_, _| {}).h(300.);
            let mut film = Film::of(div().w(400.).h(300.).child(week));
            film.rest();
            told(&film)
        };
        assert_eq!(on_page(|ui, _, events| events.set(ui, vec![])), made(day(4), vec![]));
        let other = vec![event("Talk", 5, (9, 0), (10, 0)), event("Lunch", 6, (12, 0), (13, 0))];
        assert_eq!(on_page(|ui, _, events| events.set(ui, other.clone())), made(day(4), other.clone()));
        assert_eq!(on_page(|ui, first, _| first.set(ui, day(11))), made(day(11), events()));
    }

    #[test]
    fn a_finger_that_slips_a_bit_opens_an_event_or_takes_it() {
        let (mut film, _, _, log) = film(&options());
        film.ui.set_pointer_is_finger(true);
        let from = on(&film, "Review");
        let beside = point(from.x, from.y + 6.);
        press(&mut film.ui, from);
        move_to(&mut film.ui, beside);
        film.go(0.05);
        release(&mut film.ui, beside);
        assert_eq!(*log.borrow(), [ScheduleAct::Open(0)]);
        film.go(1.);
        press(&mut film.ui, from);
        move_to(&mut film.ui, beside);
        film.go(0.5);
        assert!(said(&film, "Review").starts_with("Lifted"), "{}", said(&film, "Review"));
        release(&mut film.ui, beside);
        film.rest();
        assert_eq!(*log.borrow(), [ScheduleAct::Open(0)], "the slip does not pull it");
    }

    #[test]
    fn a_finger_scrolls_over_an_event_and_takes_it_after_a_moment() {
        let (mut film, _, _, log) = film(&options());
        film.ui.set_pointer_is_finger(true);
        let (from, was) = (on(&film, "Review"), at(&film, "Review").y);
        drag(&mut film, from, 0., -40.);
        assert!((was - at(&film, "Review").y - 40.).abs() < 1., "{was} {:?}", at(&film, "Review"));
        // Also one that rests after it has begun to scroll, and by the lower edge.
        let from = under(&film, "Review");
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(from.x, from.y + 20.));
        film.go(1.);
        move_to(&mut film.ui, point(from.x, from.y + 40.));
        release(&mut film.ui, point(from.x, from.y + 40.));
        film.rest();
        assert!((at(&film, "Review").y - was).abs() < 1.);
        assert!(log.borrow().is_empty(), "{log:?}");
        let from = on(&film, "Review");
        press(&mut film.ui, from);
        film.go(0.5);
        release(&mut film.ui, from);
        film.rest();
        assert!(log.borrow().is_empty(), "a finger that only rests there opens nothing: {log:?}");
        press(&mut film.ui, from);
        film.go(0.5);
        move_to(&mut film.ui, point(from.x + 86., from.y + 20.));
        move_to(&mut film.ui, point(from.x + 2. * 86., from.y + 40.));
        release(&mut film.ui, point(from.x + 2. * 86., from.y + 40.));
        film.rest();
        assert_eq!(*log.borrow(), [ScheduleAct::Change(0, event("Review", 6, (10, 0), (12, 0)))]);
        let lunch = on(&film, "Lunch");
        click(&mut film.ui, lunch);
        film.go(1.);
        assert_eq!(log.borrow()[1..], [ScheduleAct::Open(2)], "a short press opens it");
        assert_eq!(film.ui.next_wake(), None);
    }

    #[test]
    fn the_keys_go_from_event_to_event_and_move_one() {
        let (mut film, _, _, log) = film(&options());
        tab(&mut film.ui);
        assert_eq!(film.ui.focused(), find(&film.ui, "Review"), "the first one by the time");
        key(&mut film.ui, "right");
        assert_eq!(film.ui.focused(), find(&film.ui, "Call"));
        key(&mut film.ui, "end");
        assert_eq!(film.ui.focused(), find(&film.ui, "Lunch"));
        key(&mut film.ui, "space");
        assert!(said(&film, "Lunch").starts_with("Lifted, Tu"));
        for name in ["up", "left", "left"] {
            key(&mut film.ui, name);
        }
        film.ui.key(&Key { name: "down".into(), shift: true, ..Key::default() });
        assert!(log.borrow().is_empty(), "it is told when it is put down");
        key(&mut film.ui, "space");
        assert_eq!(*log.borrow(), [ScheduleAct::Change(2, event("Lunch", 4, (11, 45), (13, 0)))]);
        for name in ["space", "down", "down", "escape"] {
            key(&mut film.ui, name);
        }
        assert_eq!(log.borrow().len(), 1);
        assert_eq!(said(&film, "Lunch"), "Mo, 4 January 2027, 11:45 to 13:00");
        key(&mut film.ui, "enter");
        key(&mut film.ui, "delete");
        assert_eq!(log.borrow()[1..], [ScheduleAct::Open(2), ScheduleAct::Remove(2)]);
    }

    #[test]
    fn the_focus_goes_on_when_its_event_goes_away() {
        let (mut film, _, value, _) = film(&options());
        tab(&mut film.ui);
        value.set(&mut film.ui, events()[1..].to_vec());
        assert_eq!(film.ui.focused(), find(&film.ui, "Call"));
        value.set(&mut film.ui, Vec::new());
        assert_eq!(film.ui.focused(), None);
        value.set(&mut film.ui, events());
        film.rest();
        tab(&mut film.ui);
        assert_eq!(film.ui.focused(), find(&film.ui, "Review"));
    }

    #[test]
    fn another_week_shows_its_own_events() {
        let (mut film, first, ..) = film(&options());
        first.set(&mut film.ui, day(11));
        film.go(0.03);
        let on_its_way = at(&film, "Later").x;
        film.rest();
        let later = at(&film, "Later");
        assert!(on_its_way > later.x + 3., "it comes from the right: {on_its_way} {later:?}");
        assert!((later.x - (GUTTER + 86.)).abs() < 0.6);
        assert!(find(&film.ui, "Review").is_none());
        let words: Vec<String> = film.ui.access_tree().into_iter().map(|n| n.label).collect();
        assert!(["Mo", "11", "Th", "14"].iter().all(|word| words.iter().any(|w| w == word)), "{words:?}");
    }

    #[test]
    fn a_time_past_the_end_is_midnight_and_hours_can_go_to_twelve() {
        let late = event("Night", 4, (22, 0), (0, 0));
        assert_eq!(late.span(), (22 * 60, DAY));
        assert_eq!(late.at(day(4), late.span()), late);
        let options = ScheduleOptions { halves: Some(["AM".into(), "PM".into()]), ..options() };
        let clocks = [0, 9 * 60, 12 * 60 + 30, DAY].map(|minute| options.clock(minute, true));
        assert_eq!(clocks, ["12 AM", "9 AM", "12:30 PM", "12 AM"]);
        assert_eq!(options.clock(13 * 60, false), "1:00 PM");
    }

    #[test]
    fn a_schedule_that_is_only_read_opens_and_changes_nothing() {
        let (mut film, _, _, log) = film(&ScheduleOptions { changes: false, ..options() });
        let from = on(&film, "Lunch");
        drag(&mut film, from, 86., 40.);
        drag(&mut film, point(380., 100.), 0., 60.);
        key(&mut film.ui, "delete");
        key(&mut film.ui, "space");
        assert!(log.borrow().is_empty(), "{log:?}");
        click(&mut film.ui, from);
        assert_eq!(*log.borrow(), [ScheduleAct::Open(2)]);
    }

    #[test]
    fn a_redraw_keeps_the_week_and_takes_the_new_time_theme_and_words() {
        let log = Log::default();
        let view = View::new((8_u32, false), {
            let log = log.clone();
            move |&(hour, dark): &(u32, bool), _: &View<(u32, bool)>| {
                let theme = if dark { Theme::dark() } else { Theme::light() };
                let calendar = CalendarOptions { today: Some(day(5)), ..Default::default() };
                let options = ScheduleOptions { now: Time::new(hour as u8, 0, 0), calendar, ..options() };
                theme.week_schedule(day(4), events(), &options, logging(&log)).h(300.)
            }
        });
        let mut film = Film::of(view.el());
        film.rest();
        let node = find(&film.ui, "Lunch");
        tab(&mut film.ui);
        view.update(&mut film.ui, |state| state.0 = 12);
        film.rest();
        assert_eq!(find(&film.ui, "Lunch"), node, "the time alone makes no event anew");
        let line = film.drawn(|i| i.color == Theme::light().danger.pack_premul() && i.rect[3] == 2.);
        assert_eq!(line.iter().map(|i| i.rect[1]).collect::<Vec<_>>(), [12. * 40. - 1.]);
        view.update(&mut film.ui, |state| state.1 = true);
        film.rest();
        assert_eq!(film.ui.focused(), find(&film.ui, "Review"), "the focus stays on the event");
        let p = on(&film, "Lunch");
        click(&mut film.ui, p);
        assert_eq!(*log.borrow(), [ScheduleAct::Open(2)]);
    }
}
