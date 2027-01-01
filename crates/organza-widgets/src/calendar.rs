//! Calendars: a month of days to choose from, one or all from one to another, on the page or under a field.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, Key, Lasting, Local, NodeId, Point, Role, Slot, Ui,
    canvas, div, point, text,
};

use crate::callback::Callback;
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Date, Theme, Value};

/// The side of a day.
const DAY: f32 = 34.;
/// The days that a month shows: six weeks, so that the calendar keeps its height.
const DAYS: usize = 42;
/// The space between two weeks of a range, whose days are joined to a band.
const APART: f32 = 2.;
/// The width of the field of a date picker the app does not size, for one day and for all from one to another.
const WIDTH: f32 = 180.;
const SPAN_WIDTH: f32 = 300.;

/// The words of a calendar and the days that can be chosen in it. The
/// default is in English, with Monday first and every day free.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarOptions {
    /// The day that gets a ring. The app gives it, since the calendar has no clock.
    pub today: Option<Date>,
    /// The first day that can be chosen.
    pub first: Option<Date>,
    /// The last day that can be chosen.
    pub last: Option<Date>,
    /// Whether a week starts with Sunday, and not with Monday.
    pub sunday_first: bool,
    /// The names of the months, from January.
    pub months: [String; 12],
    /// The short names of the days, from Monday.
    pub weekdays: [String; 7],
    /// What the field of a date picker says while there is no date.
    pub empty: String,
}

impl Default for CalendarOptions {
    fn default() -> CalendarOptions {
        let months = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        CalendarOptions {
            today: None,
            first: None,
            last: None,
            sunday_first: false,
            months: months.map(String::from),
            weekdays: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(String::from),
            empty: "Choose a date".to_string(),
        }
    }
}

impl CalendarOptions {
    fn free(&self, date: Date) -> bool {
        self.first.is_none_or(|first| date >= first) && self.last.is_none_or(|last| date <= last)
    }

    /// The free day that is nearest to `date`.
    fn nearest(&self, date: Date) -> Date {
        let date = self.first.map_or(date, |first| date.max(first));
        self.last.map_or(date, |last| date.min(last))
    }

    /// The month of `date` with its year, such as "December 2026".
    fn month(&self, date: Date) -> String {
        format!("{} {}", self.months[usize::from(date.month()) - 1], date.year())
    }

    /// Such as "29 December 2026".
    pub(crate) fn words(&self, date: Date) -> String {
        format!("{} {}", date.day(), self.month(date))
    }

    /// The first day of the week that holds `date`.
    fn week_start(&self, date: Date) -> Date {
        let past = if self.sunday_first { (date.weekday() + 1) % 7 } else { date.weekday() };
        date.plus_days(-i64::from(past))
    }
}

/// What is chosen in a calendar: a day, or all days from one to another.
trait Pick: Clone + PartialEq + 'static {
    /// Whether it takes two days to choose it.
    const SPAN: bool;

    fn of(first: Date, last: Date) -> Self;

    /// Its first and its last day.
    fn ends(&self) -> (Date, Date);

    fn words(&self, options: &CalendarOptions) -> String;
}

impl Pick for Date {
    const SPAN: bool = false;

    fn of(_: Date, last: Date) -> Date {
        last
    }

    fn ends(&self) -> (Date, Date) {
        (*self, *self)
    }

    fn words(&self, options: &CalendarOptions) -> String {
        options.words(*self)
    }
}

impl Pick for (Date, Date) {
    const SPAN: bool = true;

    fn of(first: Date, last: Date) -> (Date, Date) {
        (first, last)
    }

    fn ends(&self) -> (Date, Date) {
        *self
    }

    /// Such as "12 – 22 January 2027".
    fn words(&self, options: &CalendarOptions) -> String {
        let (first, last) = *self;
        if first == last {
            options.words(first)
        } else if (first.year(), first.month()) == (last.year(), last.month()) {
            format!("{} – {}", first.day(), options.words(last))
        } else {
            format!("{} – {}", options.words(first), options.words(last))
        }
    }
}

/// The days with the earlier one first.
fn in_order(days: Option<(Date, Date)>) -> Option<(Date, Date)> {
    days.map(|(a, b)| (a.min(b), a.max(b)))
}

/// How a day looks.
struct Look {
    ink: Color,
    bg: Color,
    hover: Color,
    border: Color,
    corners: Corners,
}

struct Month<P> {
    theme: Given<Theme>,
    options: Given<CalendarOptions>,
    chosen: Value<Option<P>>,
    /// The day that Tab stops at. Its month is the one that shows.
    at: Cell<Date>,
    /// A day of the month that shows instead for as long as the pointer holds a day, so that the days stay under it.
    held_page: Cell<Option<Date>>,
    /// The first day that was taken of two, and the one that the pointer or the focus is on since then.
    begun: Cell<Option<Date>>,
    over: Cell<Date>,
    /// Whether the pointer holds the days, and whether that began with the first of the two.
    held: Cell<Option<bool>>,
    /// Whether the click that is to come belongs to a press that was used.
    used: Cell<bool>,
    title: Slot,
    /// The buttons to the month before and the one after.
    turns: [Slot; 2],
    days: Vec<Slot>,
    on_change: Callback<P>,
}

impl<P: Pick> Month<P> {
    /// A day of the month that shows.
    fn page(&self) -> Date {
        self.held_page.get().unwrap_or(self.at.get())
    }

    /// The day in the first place.
    fn start(&self) -> Date {
        self.options.get().week_start(self.page().first_of_month())
    }

    /// Shows the month of the day that Tab stops at.
    fn draw(&self, ui: &mut Ui) {
        let (at, start, theme, options) = (self.at.get(), self.start(), self.theme.get(), self.options.get());
        let page = self.page();
        if let Some(title) = self.title.get() {
            ui.set_text(title, &options.month(page));
        }
        for (turn, by) in self.turns.iter().zip([-1, 1]) {
            if let Some(turn) = turn.get() {
                ui.set_access(turn, |a| a.label = Some(options.month(page.plus_months(by))));
            }
        }
        let span = self.span();
        for (place, slot) in self.days.iter().enumerate() {
            let Some(node) = slot.get() else { continue };
            let date = start.plus_days(place as i64);
            let look = look(&theme, &options, span, page, place, date);
            ui.set_text(node, &date.day().to_string());
            ui.set_text_color(node, look.ink);
            ui.set_hover(node, |r| r.bg = Some(look.hover));
            ui.set_paint(node, |p| (p.bg, p.border_color, p.radius) = (look.bg, look.border, look.corners));
            ui.set_tab_index(node, if date == at { 0 } else { -1 });
            ui.set_access(node, |a| {
                a.label = Some(options.words(date));
                a.selected = is_in(span, date);
                a.disabled = !options.free(date);
            });
        }
    }

    /// The days that are marked: those from the one that was taken to the one under the pointer, or the chosen ones.
    fn span(&self) -> Option<(Date, Date)> {
        let begun = self.begun.get().map(|begun| (begun, self.over.get()));
        in_order(begun.or_else(|| self.chosen.get().map(|chosen| chosen.ends())))
    }

    /// Moves the stop of Tab to `date`, or to the nearest day that is free, and gives it the focus.
    fn go(&self, ui: &mut Ui, date: Date) {
        let date = self.options.get().nearest(date);
        let reaches = self.over.replace(date) != date && self.begun.get().is_some();
        if self.at.replace(date) != date || reaches {
            self.draw(ui);
        }
        if let Some(node) = self.node(date) {
            ui.focus_visible(node);
        }
    }

    /// The node that shows `date`.
    fn node(&self, date: Date) -> Option<NodeId> {
        let start = self.start();
        (0..DAYS).find(|&place| start.plus_days(place as i64) == date).and_then(|place| self.days[place].get())
    }

    /// Takes `date` for the user: the day itself, or the first or the second of two.
    fn take(&self, ui: &mut Ui, date: Date) {
        if !self.options.get().free(date) {
            return;
        }
        self.at.set(date);
        if P::SPAN && self.begun.get().is_none() {
            return self.begin(ui, date);
        }
        let first = self.begun.take().unwrap_or(date);
        let picked = P::of(first.min(date), first.max(date));
        let other = self.chosen.put(Some(picked.clone()));
        self.show(ui, Some(picked.clone()));
        if other {
            self.chosen.tell(ui, &self.on_change, picked);
        }
    }

    fn begin(&self, ui: &mut Ui, date: Date) {
        self.begun.set(Some(date));
        self.over.set(date);
        self.draw(ui);
    }

    /// Marks the days up to `date`, once the first one was taken.
    fn reach(&self, ui: &mut Ui, date: Date) {
        let date = self.options.get().nearest(date);
        if self.begun.get().is_some() && self.over.replace(date) != date {
            self.draw(ui);
        }
    }

    /// The day under the point `p` of the days, which are the node `days`, or the one nearest to it.
    fn under(&self, ui: &Ui, days: NodeId, p: Point) -> Date {
        // The app may have made the calendar wider.
        let wide = ui.layout_size(days).map_or(DAY, |size| size.w / 7.).max(1.);
        let place = |v: f32, day: f32, count: usize| ((v / day).max(0.) as usize).min(count - 1);
        self.start().plus_days((place(p.y, DAY + APART, DAYS / 7) * 7 + place(p.x, wide, 7)) as i64)
    }

    /// The pointer goes from the first day to the last one, or presses the one and then the other.
    fn drag(self: &Rc<Self>, ui: &mut Ui, days: NodeId, event: DragEvent) {
        let date = self.under(ui, days, event.local);
        match event.phase {
            DragPhase::Start => {
                ui.stop_timer(days);
                self.used.set(true);
                if !self.options.get().free(date) {
                    return;
                }
                self.held_page.set(Some(self.at.replace(date)));
                self.held.set(Some(self.begun.get().is_none()));
                if self.begun.get().is_none() { self.begin(ui, date) } else { self.reach(ui, date) }
            }
            DragPhase::Move if self.held.get().is_some() => self.reach(ui, date),
            DragPhase::Move => {}
            DragPhase::End => {
                let over = self.over.get();
                // No click comes when the pointer is let go over another day.
                self.used.set(self.used.get() && date == self.at.get());
                // One that comes does so at once.
                let month = self.clone();
                ui.after(days, Duration::ZERO, move |_, _| month.used.set(false));
                if self.held_page.take().is_some() {
                    self.draw(ui);
                }
                if self.held.take().is_some_and(|begins| !begins || Some(over) != self.begun.get()) {
                    self.take(ui, over);
                }
            }
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let focused = ui.focused();
        if key.modifiers() != Default::default()
            || !self.days.iter().any(|day| day.get().is_some() && day.get() == focused)
        {
            return false;
        }
        let at = self.at.get();
        if key.name == "escape" && self.begun.take().is_some() {
            self.draw(ui);
            return true;
        }
        let to = match key.name.as_str() {
            "left" => at.plus_days(-1),
            "right" => at.plus_days(1),
            "up" => at.plus_days(-7),
            "down" => at.plus_days(7),
            "pageup" => at.plus_months(-1),
            "pagedown" => at.plus_months(1),
            "home" => self.options.get().week_start(at),
            "end" => self.options.get().week_start(at).plus_days(6),
            _ => return false,
        };
        self.go(ui, to);
        true
    }
}

impl<P: Pick> Lasting for Month<P> {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.chosen.go_on(ui, self, &next.chosen, false);
        // The user may have turned to another month than the one that is described.
        self.draw(ui);
    }
}

impl<P: Pick> Show<Option<P>> for Month<P> {
    fn show(&self, ui: &mut Ui, picked: Option<P>) {
        self.begun.set(None);
        if !is_in(picked.as_ref().map(P::ends), self.at.get())
            && let Some(picked) = picked
        {
            self.at.set(picked.ends().0);
        }
        self.draw(ui);
    }
}

fn is_in(span: Option<(Date, Date)>, date: Date) -> bool {
    span.is_some_and(|(first, last)| (first..=last).contains(&date))
}

/// The look of `date` in the place `place` of the month of `page`, with the days of `span` marked: the ends of it in the
/// accent colour, and what is between them as a band.
fn look(
    theme: &Theme,
    options: &CalendarOptions,
    span: Option<(Date, Date)>,
    page: Date,
    place: usize,
    date: Date,
) -> Look {
    let (within, free) = (is_in(span, date), options.free(date));
    let ends = span.is_some_and(|(first, last)| date == first || date == last);
    let ink = match (ends, free, date.month() == page.month()) {
        (true, ..) => theme.on_accent,
        (_, false, _) => theme.muted.opacity(0.4),
        (_, _, false) => theme.muted,
        _ => theme.text,
    };
    let (bg, hover) = match (ends, within, free) {
        (true, ..) => (theme.accent, theme.accent),
        (_, true, _) => (theme.accent.opacity(0.12), theme.accent.opacity(0.2)),
        (_, _, true) => (Color::TRANSPARENT, theme.hover),
        _ => (Color::TRANSPARENT, Color::TRANSPARENT),
    };
    let border = if options.today == Some(date) { theme.muted } else { Color::TRANSPARENT };
    let round = |is_end: bool| if !within || is_end { theme.round() } else { 0. };
    let left = round(place.is_multiple_of(7) || span.is_some_and(|(first, _)| date == first));
    let right = round(place % 7 == 6 || span.is_some_and(|(_, last)| date == last));
    Look { ink, bg, hover, border, corners: Corners { tl: left, tr: right, br: right, bl: left } }
}

/// The state of a date picker.
struct Picker<P> {
    theme: Given<Theme>,
    options: Given<CalendarOptions>,
    chosen: Value<Option<P>>,
    label: Slot,
    on_change: Callback<P>,
    /// The open calendar and what it hangs in.
    open: RefCell<Option<NodeId>>,
}

impl<P: Pick> Picker<P> {
    fn open(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        if self.open.borrow().is_some_and(|panel| ui.is_live(panel)) {
            return;
        }
        let picker = self.clone();
        let (month, el) =
            self.theme.get().month(Value::new(self.chosen.get()), &self.options.get(), move |ui, picked| {
                picker.take(ui, picked);
            });
        let panel = self.theme.get().open_popover(ui, field, el);
        *self.open.borrow_mut() = Some(panel);
        // The day has the focus, and not the first button of the calendar.
        if let Some(day) = month.node(month.at.get()) {
            crate::outline::move_focus(ui, day);
        }
    }

    fn take(&self, ui: &mut Ui, picked: P) {
        if let Some(panel) = self.open.borrow_mut().take() {
            ui.close_overlay(panel);
        }
        if self.chosen.put(Some(picked.clone())) {
            self.show(ui, Some(picked.clone()));
            self.chosen.tell(ui, &self.on_change, picked);
        }
    }

    fn words(&self, picked: Option<&P>) -> String {
        let options = self.options.get();
        picked.map_or_else(|| options.empty.clone(), |picked| picked.words(&options))
    }
}

impl<P: Pick> Lasting for Picker<P> {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.chosen.go_on(ui, self, &next.chosen, true);
    }
}

impl<P: Pick> Show<Option<P>> for Picker<P> {
    fn show(&self, ui: &mut Ui, picked: Option<P>) {
        if let Some(label) = self.label.get() {
            ui.set_text(label, &self.words(picked.as_ref()));
            ui.set_text_color(label, if picked.is_some() { self.theme.get().text } else { self.theme.get().muted });
        }
    }
}

impl Theme {
    /// A calendar that shows a month, with the day `date` chosen, or with none
    /// for `None`. A press on a day, or Enter, chooses it and calls `on_change`
    /// when it is another one. Tab stops at one day, and from there the arrow
    /// keys go by days and weeks, Home and End to the ends of the week, and
    /// Page Up and Page Down by months. The two buttons at the top turn the
    /// month. The words and the days that are free are in [`CalendarOptions`].
    /// Give it a [`Value`] to read and set the date from outside.
    pub fn calendar(
        &self,
        date: impl Into<Value<Option<Date>>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, Date) + 'static,
    ) -> El {
        self.month(date.into(), options, on_change).1
    }

    /// A field that shows `date` and opens a calendar under it, where the user
    /// chooses another. It opens by a press, Enter, Space or Down, with the
    /// focus on the chosen day, and closes when a day is chosen. Escape and a
    /// press outside close it with no change. Else it is as [`Theme::calendar`].
    pub fn date_picker(
        &self,
        date: impl Into<Value<Option<Date>>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, Date) + 'static,
    ) -> El {
        self.picker(date.into(), options, on_change)
    }

    /// A calendar in which the user chooses all days from one to another, for a journey, a report or a filter: `days` are
    /// the first and the last one, or `None`. The pointer goes from the one to the other in one movement, or presses
    /// the one and then the other. So does Enter, with the arrow keys between, and Escape forgets the first one. Then
    /// `on_change` is called with both, the earlier one first. Else it is as [`Theme::calendar`].
    ///
    /// ```
    /// use organza_widgets::{CalendarOptions, Date, Theme};
    ///
    /// let january = |day| Date::new(2027, 1, day).unwrap();
    /// let stay = Some((january(12), january(22)));
    /// let calendar = Theme::light().range_calendar(stay, &CalendarOptions::default(), |_, (first, last)| {
    ///     println!("from {first} to {last}");
    /// });
    /// # let _ = calendar;
    /// ```
    pub fn range_calendar(
        &self,
        days: impl Into<Value<Option<(Date, Date)>>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, (Date, Date)) + 'static,
    ) -> El {
        self.month(days.into().cleaned(in_order), options, on_change).1
    }

    /// A field that shows the first and the last of `days` and opens a [`Theme::range_calendar`] under it. It closes when
    /// both are chosen. Else it is as [`Theme::date_picker`].
    pub fn date_range_picker(
        &self,
        days: impl Into<Value<Option<(Date, Date)>>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, (Date, Date)) + 'static,
    ) -> El {
        self.picker(days.into().cleaned(in_order), options, on_change).w(SPAN_WIDTH)
    }

    fn picker<P: Pick>(
        &self,
        chosen: Value<Option<P>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, P) + 'static,
    ) -> El {
        let state = Rc::new(Picker {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            chosen,
            label: Slot::default(),
            on_change: Callback::new(on_change),
            open: RefCell::new(None),
        });
        state.chosen.shown_by(&state);
        let picked = state.chosen.get();
        let label = text(state.words(picked.as_ref()))
            .slot(&state.label)
            .truncate()
            .flex_1()
            .min_w_0()
            .text_size(self.text_size)
            .text_color(if picked.is_some() { self.text } else { self.muted });
        let ink = self.muted;
        let state = Local::of(&state);
        let (press, keys) = (state.clone(), state.clone());
        div()
            .local(&state)
            .role(Role::PopUpButton)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .gap(8.)
            .min_w_0()
            .w(WIDTH)
            .h(self.control_height())
            .min_h(self.control_height())
            .px(self.field_room())
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(label)
            .child(canvas(move |c: &mut Canvas| page(c, ink)).flex_shrink_0().size(16.))
            .on_click(move |ui, field| press.get().open(ui, field))
            .on_key(move |ui, field, key| {
                let down = key.name == "down" && key.modifiers() == Default::default();
                if down {
                    keys.get().open(ui, field);
                }
                down
            })
    }

    fn month<P: Pick>(
        &self,
        chosen: Value<Option<P>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, P) + 'static,
    ) -> (Rc<Month<P>>, El) {
        let at = chosen
            .get()
            .map(|chosen| chosen.ends().0)
            .or(options.today)
            .or(options.first)
            .unwrap_or(Date::from_seconds(0));
        let month = Rc::new(Month {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            chosen,
            at: Cell::new(at),
            held_page: Cell::new(None),
            begun: Cell::new(None),
            over: Cell::new(at),
            held: Cell::new(None),
            used: Cell::new(false),
            title: Slot::default(),
            turns: Default::default(),
            days: (0..DAYS).map(|_| Slot::default()).collect(),
            on_change: Callback::new(on_change),
        });
        month.chosen.shown_by(&month);
        let shared = Local::of(&month);
        let small = self.text_size - 1.;
        let turn = |by: i32| {
            let (press, ink) = (shared.clone(), self.muted);
            div()
                .slot(&month.turns[usize::from(by > 0)])
                .role(Role::Button)
                .access_label(options.month(at.plus_months(by)))
                .focusable()
                .cursor(Cursor::Pointer)
                .size(28.)
                .flex()
                .items_center()
                .justify_center()
                .rounded(self.round())
                .hover_bg(self.hover)
                .active_bg(self.pressed)
                .focus_ring(self.focus, 2., 0.)
                .child(canvas(move |c: &mut Canvas| chevron(c, ink)).w(10.).h(6.).rotate(if by < 0 {
                    90.
                } else {
                    -90.
                }))
                .on_click(move |ui, _| {
                    let month = press.get();
                    month.at.set(month.at.get().plus_months(by));
                    month.draw(ui);
                })
        };
        let title = text(options.month(at))
            .slot(&month.title)
            .role(Role::Status)
            .flex_1()
            .text_center()
            .truncate()
            .text_size(self.text_size)
            .font_weight(600)
            .text_color(self.text);
        let head = div().flex_row().items_center().pb(6.).child(turn(-1)).child(title).child(turn(1));
        let names = (0..7).map(|place| {
            let day = if options.sunday_first { (place + 6) % 7 } else { place };
            text(options.weekdays[day].as_str())
                .access_hidden()
                .text_center()
                .text_size(self.text_size - 3.)
                .text_color(self.muted)
        });
        let names = div().grid_cols(7).pb(4.).children(names);
        let (start, span) = (month.start(), month.span());
        let days = (0..DAYS).map(|place| {
            let date = start.plus_days(place as i64);
            let look = look(self, options, span, at, place, date);
            let press = shared.clone();
            text(date.day().to_string())
                .slot(&month.days[place])
                .role(Role::Button)
                .access_label(options.words(date))
                .access_selected(is_in(span, date))
                .when(!options.free(date), El::access_disabled)
                .focusable()
                .tab_index(if date == at { 0 } else { -1 })
                .cursor(Cursor::Pointer)
                .size(DAY)
                .text_center()
                .tabular_numbers()
                .text_size(small)
                // One line as high as the day, so that the number stands in its middle.
                .line_height(DAY - 2.)
                .rounded_corners(look.corners)
                .border(1.)
                .text_color(look.ink)
                .border_color(look.border)
                .bg(look.bg)
                .hover_bg(look.hover)
                .focus_ring(self.focus, 2., 0.)
                .on_click(move |ui, _| {
                    let month = press.get();
                    if !month.used.take() {
                        month.take(ui, month.start().plus_days(place as i64));
                    }
                })
        });
        let (drag, point_at) = (shared.clone(), shared.clone());
        let days = div().grid_cols(7).children(days).when(P::SPAN, |days| {
            days.gap_y(APART).on_drag(move |ui, days, event| drag.get().drag(ui, days, event)).on_move(
                move |ui, days, p| {
                    let month = point_at.get();
                    month.reach(ui, month.under(ui, days, p));
                },
            )
        });
        let keys = shared.clone();
        let el = div()
            .local(&shared)
            .disabled_opacity(DISABLED)
            .flex_col()
            .flex_shrink_0()
            .w(7. * DAY)
            .child(head)
            .child(names)
            .child(days)
            .on_key(move |ui, _, key| keys.get().key(ui, key));
        (month, el)
    }
}

/// A page of a calendar, drawn in the canvas it fills.
fn page(c: &mut Canvas, ink: Color) {
    let (w, h) = (c.size.w, c.size.h);
    let at = |x: f32, y: f32| point(w * x, h * y);
    c.polyline(&[at(0.12, 0.2), at(0.88, 0.2), at(0.88, 0.88), at(0.12, 0.88), at(0.12, 0.2)], 1.3, ink);
    for line in [[at(0.12, 0.42), at(0.88, 0.42)], [at(0.32, 0.08), at(0.32, 0.28)], [at(0.68, 0.08), at(0.68, 0.28)]] {
        c.polyline(&line, 1.3, ink);
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessNode, AccessValue, Role, Ui, div, point};

    use super::CalendarOptions;
    use crate::test_support::*;
    use crate::{Date, Theme, Value};

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    fn page(chosen: impl Into<Value<Option<Date>>>, options: &CalendarOptions, log: &Log<Date>) -> Ui {
        ui_with(div().flex().items_start().child(Theme::light().calendar(chosen, options, logging(log))))
    }

    fn days(ui: &Ui) -> Vec<AccessNode> {
        let buttons = ui.access_tree().into_iter().filter(|n| n.role == Role::Button);
        buttons.filter(|n| n.label.starts_with(|c: char| c.is_ascii_digit())).collect()
    }

    fn month(ui: &Ui) -> String {
        ui.access_tree().into_iter().find(|n| n.role == Role::Status).unwrap().label
    }

    fn day<'a>(days: &'a [AccessNode], label: &str) -> &'a AccessNode {
        days.iter().find(|n| n.label == label).unwrap_or_else(|| panic!("no {label}"))
    }

    fn focused(ui: &Ui) -> String {
        ui.access_tree().into_iter().find(|n| n.focused).map_or(String::new(), |n| n.label)
    }

    #[test]
    fn it_shows_six_weeks_with_the_chosen_day_marked() {
        let ui = page(Some(date(2026, 12, 29)), &CalendarOptions::default(), &Log::default());
        let days = days(&ui);
        assert_eq!((month(&ui).as_str(), days.len()), ("December 2026", 42));
        assert_eq!((days[0].label.as_str(), days[41].label.as_str()), ("30 November 2026", "10 January 2027"));
        let chosen: Vec<_> = days.iter().filter(|n| n.selected).map(|n| n.label.as_str()).collect();
        assert_eq!(chosen, ["29 December 2026"]);
        let sunday = CalendarOptions { sunday_first: true, ..Default::default() };
        let ui = page(Some(date(2026, 12, 29)), &sunday, &Log::default());
        assert_eq!(self::days(&ui)[0].label, "29 November 2026");
    }

    #[test]
    fn a_press_chooses_a_day_and_the_buttons_turn_the_month() {
        let log = Log::default();
        let mut ui = page(Some(date(2026, 12, 29)), &CalendarOptions::default(), &log);
        let next = ui.access_tree().into_iter().find(|n| n.label == "January 2027").unwrap().id;
        click_on(&mut ui, next);
        assert_eq!(month(&ui), "January 2027");
        let of_february = day(&days(&ui), "3 February 2027").id;
        click_on(&mut ui, of_february);
        assert_eq!((log.borrow().as_slice(), month(&ui).as_str()), (&[date(2027, 2, 3)][..], "February 2027"));
        assert!(day(&days(&ui), "3 February 2027").selected);
        let same = day(&days(&ui), "3 February 2027").id;
        click_on(&mut ui, same);
        assert_eq!(log.borrow().len(), 1, "the same day is no change");
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn the_keys_go_by_days_weeks_and_months_and_enter_chooses() {
        let log = Log::default();
        let mut ui = page(Some(date(2026, 12, 29)), &CalendarOptions::default(), &log);
        for _ in 0..3 {
            tab(&mut ui);
        }
        assert_eq!(focused(&ui), "29 December 2026", "Tab stops at the two buttons and at one day");
        let mut seen = Vec::new();
        for name in ["right", "down", "home", "end", "pagedown", "pageup", "up", "left"] {
            assert!(key(&mut ui, name), "{name}");
            seen.push(focused(&ui));
        }
        let wanted = [
            "30 December 2026",
            "6 January 2027",
            "4 January 2027",
            "10 January 2027",
            "10 February 2027",
            "10 January 2027",
            "3 January 2027",
            "2 January 2027",
        ];
        assert_eq!(seen, wanted);
        assert!(log.borrow().is_empty(), "to go is not to choose");
        key(&mut ui, "enter");
        assert_eq!(log.borrow().as_slice(), [date(2027, 1, 2)]);
    }

    #[test]
    fn days_out_of_the_range_cannot_be_chosen() {
        let log = Log::default();
        let options =
            CalendarOptions { first: Some(date(2026, 12, 10)), last: Some(date(2026, 12, 20)), ..Default::default() };
        let mut ui = page(Some(date(2026, 12, 19)), &options, &log);
        assert!(day(&days(&ui), "9 December 2026").disabled && !day(&days(&ui), "10 December 2026").disabled);
        let id = day(&days(&ui), "21 December 2026").bounds;
        click(&mut ui, point(id.x + 5., id.y + 5.));
        assert!(log.borrow().is_empty());
        let id = day(&days(&ui), "19 December 2026").id;
        ui.focus(id);
        key(&mut ui, "down");
        assert_eq!(focused(&ui), "20 December 2026", "the keys stop at the last free day");
    }

    #[test]
    fn a_date_picker_opens_at_its_day_and_closes_with_a_choice() {
        let log = Log::default();
        let options = CalendarOptions { today: Some(date(2026, 12, 29)), ..Default::default() };
        let value = Value::new(None);
        let mut ui = ui_with(Theme::dark().date_picker(&value, &options, logging(&log)));
        let shown = |ui: &Ui| match ui.access_tree().into_iter().find(|n| n.role == Role::PopUpButton).unwrap().value {
            AccessValue::Text(words) => words,
            _ => String::new(),
        };
        assert_eq!(shown(&ui), "Choose a date");
        tab(&mut ui);
        key(&mut ui, "down");
        assert_eq!(focused(&ui), "29 December 2026", "with no date it starts at today");
        key(&mut ui, "right");
        key(&mut ui, "enter");
        settle(&mut ui);
        assert_eq!((shown(&ui).as_str(), value.get()), ("30 December 2026", Some(date(2026, 12, 30))));
        assert_eq!((log.borrow().as_slice(), ui.focused()), (&[date(2026, 12, 30)][..], Some(widget(&ui))));
        key(&mut ui, "enter");
        key(&mut ui, "escape");
        assert_eq!((days(&ui).len(), log.borrow().len()), (0, 1));
        value.set(&mut ui, None);
        assert_eq!(shown(&ui), "Choose a date");
    }

    /// A calendar for a range that starts with January 2027.
    fn january(log: &Log<(Date, Date)>) -> Ui {
        let options = CalendarOptions { today: Some(date(2027, 1, 5)), ..Default::default() };
        ui_with(Theme::light().range_calendar(None, &options, logging(log)))
    }

    fn middle(ui: &Ui, label: &str) -> organza::Point {
        let b = day(&days(ui), label).bounds;
        point(b.x + b.w / 2., b.y + b.h / 2.)
    }

    /// The days that are marked, in their order.
    fn marked(ui: &Ui) -> Vec<String> {
        days(ui).into_iter().filter(|n| n.selected).map(|n| n.label).collect()
    }

    #[test]
    fn one_movement_or_two_presses_choose_a_range() {
        let log = Log::default();
        let mut ui = january(&log);
        let [from, to] = ["12 January 2027", "15 January 2027"].map(|label| middle(&ui, label));
        press(&mut ui, from);
        move_to(&mut ui, to);
        assert_eq!((marked(&ui).len(), log.borrow().len()), (4, 0), "it shows what it would be");
        release(&mut ui, to);
        assert_eq!(log.borrow().as_slice(), [(date(2027, 1, 12), date(2027, 1, 15))]);
        // Backwards, and with the pointer over other days in between.
        let [from, over, to] =
            ["20 January 2027", "28 January 2027", "18 January 2027"].map(|label| middle(&ui, label));
        click(&mut ui, from);
        assert_eq!((marked(&ui), log.borrow().len()), (vec!["20 January 2027".to_string()], 1));
        move_to(&mut ui, over);
        assert_eq!(marked(&ui).len(), 9);
        click(&mut ui, to);
        assert_eq!(log.borrow()[1..], [(date(2027, 1, 18), date(2027, 1, 20))]);
        assert_eq!(marked(&ui), ["18 January 2027", "19 January 2027", "20 January 2027"]);
        move_to(&mut ui, over);
        assert_eq!(marked(&ui).len(), 3, "it is chosen now");
        click(&mut ui, from);
        click(&mut ui, from);
        assert_eq!(log.borrow()[2..], [(date(2027, 1, 20), date(2027, 1, 20))], "one day is a range too");
    }

    #[test]
    fn the_keys_choose_a_range_and_escape_forgets_the_first_day() {
        let (log, left) = (Log::default(), Log::default());
        let options = CalendarOptions { today: Some(date(2027, 1, 5)), ..Default::default() };
        let calendar = Theme::light().range_calendar(None, &options, logging(&log));
        let seen = left.clone();
        let mut ui = ui_with(div().child(calendar).on_key(move |_, _, key| {
            let is_escape = key.name == "escape";
            is_escape.then(|| seen.borrow_mut().push(key.name.clone()));
            is_escape
        }));
        for _ in 0..3 {
            tab(&mut ui);
        }
        key(&mut ui, "enter");
        key(&mut ui, "right");
        assert_eq!(marked(&ui), ["5 January 2027", "6 January 2027"]);
        key(&mut ui, "escape");
        assert_eq!((marked(&ui).len(), log.borrow().len(), left.borrow().len()), (0, 0, 0));
        key(&mut ui, "escape");
        assert_eq!(left.borrow().as_slice(), ["escape"], "the next one is for what is around the calendar");
        key(&mut ui, "enter");
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert_eq!(log.borrow().as_slice(), [(date(2027, 1, 6), date(2027, 1, 13))]);
    }

    #[test]
    fn the_keys_take_a_range_back_from_the_pointer() {
        let mut ui = january(&Log::default());
        let first = middle(&ui, "5 January 2027");
        click(&mut ui, first);
        key(&mut ui, "home");
        assert_eq!(marked(&ui), ["4 January 2027", "5 January 2027"]);
        let far = middle(&ui, "20 January 2027");
        move_to(&mut ui, far);
        assert_eq!(marked(&ui).len(), 16);
        key(&mut ui, "home");
        assert_eq!(marked(&ui), ["4 January 2027", "5 January 2027"], "also when the day of the keys stays");
    }

    #[test]
    fn a_grey_day_is_taken_once_and_turns_the_page_when_it_is_let_go() {
        let log = Log::default();
        let mut ui = january(&log);
        let at = middle(&ui, "3 February 2027");
        press(&mut ui, at);
        assert_eq!(month(&ui), "January 2027", "the days stay under the pointer");
        release(&mut ui, at);
        assert_eq!((month(&ui).as_str(), marked(&ui)), ("February 2027", vec!["3 February 2027".to_string()]));
        let at = middle(&ui, "2 March 2027");
        click(&mut ui, at);
        assert_eq!(log.borrow().as_slice(), [(date(2027, 2, 3), date(2027, 3, 2))]);
        assert_eq!(month(&ui), "March 2027");
        move_to(&mut ui, point(395., 295.));
        assert_eq!(marked(&ui), ["1 March 2027", "2 March 2027"], "no new range has begun");
        // From a grey day on with the pointer held.
        let [from, to] = ["3 April 2027", "30 March 2027"].map(|label| middle(&ui, label));
        press(&mut ui, from);
        move_to(&mut ui, to);
        release(&mut ui, to);
        assert_eq!(log.borrow()[1..], [(date(2027, 3, 30), date(2027, 4, 3))]);
    }

    #[test]
    fn a_wider_calendar_takes_the_days_under_the_pointer() {
        let log = Log::default();
        let options = CalendarOptions { today: Some(date(2027, 1, 5)), ..Default::default() };
        let calendar = Theme::light().range_calendar(None, &options, logging(&log)).w(392.);
        let mut ui = ui_with(div().flex().items_start().child(calendar));
        let [from, to] = ["12 January 2027", "14 January 2027"].map(|label| middle(&ui, label));
        press(&mut ui, from);
        move_to(&mut ui, to);
        release(&mut ui, to);
        assert_eq!(log.borrow().as_slice(), [(date(2027, 1, 12), date(2027, 1, 14))]);
    }

    #[test]
    fn a_press_that_is_let_go_beside_the_days_takes_no_click_away() {
        let log = Log::default();
        let options = CalendarOptions { today: Some(date(2027, 1, 5)), ..Default::default() };
        let calendar = Theme::light().range_calendar(None, &options, logging(&log));
        let mut ui = ui_with(div().flex().items_start().pl(60.).child(calendar));
        let from = middle(&ui, "11 January 2027");
        press(&mut ui, from);
        release(&mut ui, point(5., from.y));
        assert_eq!(marked(&ui), ["11 January 2027"]);
        key(&mut ui, "right");
        key(&mut ui, "enter");
        assert_eq!(log.borrow().as_slice(), [(date(2027, 1, 11), date(2027, 1, 12))]);
    }

    #[test]
    fn a_range_stays_within_the_free_days() {
        let log = Log::default();
        let options = CalendarOptions { last: Some(date(2027, 1, 20)), ..Default::default() };
        let chosen = Value::new(Some((date(2027, 1, 9), date(2027, 1, 4))));
        let mut ui = ui_with(Theme::light().range_calendar(&chosen, &options, logging(&log)));
        assert_eq!(chosen.get(), Some((date(2027, 1, 4), date(2027, 1, 9))), "the earlier one is first");
        let [from, to] = ["18 January 2027", "28 January 2027"].map(|label| middle(&ui, label));
        press(&mut ui, from);
        move_to(&mut ui, to);
        release(&mut ui, to);
        assert_eq!(log.borrow().as_slice(), [(date(2027, 1, 18), date(2027, 1, 20))]);
        click(&mut ui, to);
        assert_eq!(marked(&ui).len(), 3, "a day that is not free begins nothing");
    }

    #[test]
    fn a_picker_of_a_range_closes_with_its_second_day_and_says_both() {
        let stay = Value::new(Some((date(2026, 12, 29), date(2027, 1, 4))));
        let mut ui = ui_with(Theme::light().date_range_picker(&stay, &CalendarOptions::default(), |_, _| {}));
        let shown = |ui: &Ui| match ui.access_tree().into_iter().find(|n| n.role == Role::PopUpButton).unwrap().value {
            AccessValue::Text(words) => words,
            _ => String::new(),
        };
        assert_eq!(shown(&ui), "29 December 2026 – 4 January 2027");
        tab(&mut ui);
        key(&mut ui, "enter");
        key(&mut ui, "enter");
        assert_eq!(days(&ui).len(), 42, "it waits for the second day");
        key(&mut ui, "right");
        key(&mut ui, "enter");
        settle(&mut ui);
        assert_eq!((days(&ui).len(), shown(&ui).as_str()), (0, "29 – 30 December 2026"));
    }
}
