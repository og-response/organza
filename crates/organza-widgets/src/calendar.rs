//! Calendars: a month of days to choose from, on the page or under a field.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{Canvas, Cursor, El, Key, Lasting, Local, NodeId, Role, Slot, Ui, canvas, div, point, text};

use crate::callback::Callback;
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Date, Theme, Value};

/// The side of a day.
const DAY: f32 = 34.;
/// The days that a month shows: six weeks, so that the calendar keeps its height.
const DAYS: usize = 42;
/// The width of the field of a date picker the app does not size.
const WIDTH: f32 = 180.;
/// The height of that field.
const HEIGHT: f32 = 36.;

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

    /// The month of `date` with its year, such as "December 2026".
    fn month(&self, date: Date) -> String {
        format!("{} {}", self.months[usize::from(date.month()) - 1], date.year())
    }

    /// Such as "29 December 2026".
    pub(crate) fn words(&self, date: Date) -> String {
        format!("{} {}", date.day(), self.month(date))
    }

    /// The first day of the week that holds `date`.
    pub(crate) fn week_start(&self, date: Date) -> Date {
        let past = if self.sunday_first { (date.weekday() + 1) % 7 } else { date.weekday() };
        date.plus_days(-i64::from(past))
    }
}

struct Month {
    theme: Given<Theme>,
    options: Given<CalendarOptions>,
    chosen: Value<Option<Date>>,
    /// The day that Tab stops at. Its month is the one that shows.
    at: Cell<Date>,
    title: Slot,
    /// The buttons to the month before and the one after.
    turns: [Slot; 2],
    days: Vec<Slot>,
    on_change: Callback<Date>,
}

impl Month {
    /// The day in the first place.
    fn start(&self) -> Date {
        self.options.get().week_start(self.at.get().first_of_month())
    }

    /// Shows the month of the day that Tab stops at.
    fn draw(&self, ui: &mut Ui) {
        let (at, start, theme, options) = (self.at.get(), self.start(), self.theme.get(), self.options.get());
        if let Some(title) = self.title.get() {
            ui.set_text(title, &options.month(at));
        }
        for (turn, by) in self.turns.iter().zip([-1, 1]) {
            if let Some(turn) = turn.get() {
                ui.set_access(turn, |a| a.label = Some(options.month(at.plus_months(by))));
            }
        }
        for (place, slot) in self.days.iter().enumerate() {
            let Some(node) = slot.get() else { continue };
            let date = start.plus_days(place as i64);
            let (chosen, free) = (self.chosen.get() == Some(date), options.free(date));
            let ink = match (chosen, free, date.month() == at.month()) {
                (true, ..) => theme.on_accent,
                (_, false, _) => theme.muted.opacity(0.4),
                (_, _, false) => theme.muted,
                _ => theme.text,
            };
            ui.set_text(node, &date.day().to_string());
            ui.set_text_color(node, ink);
            let clear = organza::Color::TRANSPARENT;
            ui.set_bg(node, if chosen { theme.accent } else { clear });
            ui.set_hover(node, |r| {
                r.bg = Some(if chosen {
                    theme.accent
                } else if free {
                    theme.hover
                } else {
                    clear
                })
            });
            ui.set_paint(node, |p| {
                p.border_color = if options.today == Some(date) { theme.muted } else { clear };
            });
            ui.set_tab_index(node, if date == at { 0 } else { -1 });
            ui.set_access(node, |a| {
                a.label = Some(options.words(date));
                a.selected = chosen;
                a.disabled = !free;
            });
        }
    }

    /// Moves the stop of Tab to `date`, or to the nearest day that is free, and gives it the focus.
    fn go(&self, ui: &mut Ui, date: Date) {
        let date = self.options.get().first.map_or(date, |first| date.max(first));
        let date = self.options.get().last.map_or(date, |last| date.min(last));
        if self.at.replace(date) != date {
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

    /// Takes `date` for the user.
    fn take(&self, ui: &mut Ui, date: Date) {
        if !self.options.get().free(date) {
            return;
        }
        let other = self.chosen.put(Some(date));
        self.show(ui, Some(date));
        if other {
            self.chosen.tell(ui, &self.on_change, date);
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

impl Lasting for Month {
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

impl Show<Option<Date>> for Month {
    fn show(&self, ui: &mut Ui, date: Option<Date>) {
        if let Some(date) = date {
            self.at.set(date);
        }
        self.draw(ui);
    }
}

/// The state of a date picker.
struct Picker {
    theme: Given<Theme>,
    options: Given<CalendarOptions>,
    chosen: Value<Option<Date>>,
    label: Slot,
    on_change: Callback<Date>,
    /// The open calendar and what it hangs in.
    open: RefCell<Option<NodeId>>,
}

impl Picker {
    fn open(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        if self.open.borrow().is_some_and(|panel| ui.is_live(panel)) {
            return;
        }
        let picker = self.clone();
        let (month, el) =
            self.theme.get().month(Value::new(self.chosen.get()), &self.options.get(), move |ui, date| {
                picker.take(ui, date);
            });
        let panel = self.theme.get().open_popover(ui, field, el);
        *self.open.borrow_mut() = Some(panel);
        // The day has the focus, and not the first button of the calendar.
        if let Some(day) = month.node(month.at.get()) {
            crate::outline::move_focus(ui, day);
        }
    }

    fn take(&self, ui: &mut Ui, date: Date) {
        if let Some(panel) = self.open.borrow_mut().take() {
            ui.close_overlay(panel);
        }
        if self.chosen.put(Some(date)) {
            self.show(ui, Some(date));
            self.chosen.tell(ui, &self.on_change, date);
        }
    }

    fn words(&self, date: Option<Date>) -> String {
        date.map_or(self.options.get().empty.clone(), |date| self.options.get().words(date))
    }
}

impl Lasting for Picker {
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

impl Show<Option<Date>> for Picker {
    fn show(&self, ui: &mut Ui, date: Option<Date>) {
        if let Some(label) = self.label.get() {
            ui.set_text(label, &self.words(date));
            ui.set_text_color(label, if date.is_some() { self.theme.get().text } else { self.theme.get().muted });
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
        let state = Rc::new(Picker {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            chosen: date.into(),
            label: Slot::default(),
            on_change: Callback::new(on_change),
            open: RefCell::new(None),
        });
        state.chosen.shown_by(&state);
        let date = state.chosen.get();
        let label = text(state.words(date))
            .slot(&state.label)
            .truncate()
            .flex_1()
            .min_w_0()
            .text_size(self.text_size)
            .text_color(if date.is_some() { self.text } else { self.muted });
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
            .h(HEIGHT)
            .min_h(HEIGHT)
            .px(10.)
            .rounded(self.radius)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .hover_border_color(self.muted)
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

    fn month(
        &self,
        chosen: Value<Option<Date>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, Date) + 'static,
    ) -> (Rc<Month>, El) {
        let at = chosen.get().or(options.today).or(options.first).unwrap_or(Date::from_seconds(0));
        let month = Rc::new(Month {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            chosen,
            at: Cell::new(at),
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
                .rounded(self.radius)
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
        let start = month.start();
        let days = (0..DAYS).map(|place| {
            let date = start.plus_days(place as i64);
            let (chosen, free) = (month.chosen.get() == Some(date), options.free(date));
            let press = shared.clone();
            let ink = match (chosen, free, date.month() == at.month()) {
                (true, ..) => self.on_accent,
                (_, false, _) => self.muted.opacity(0.4),
                (_, _, false) => self.muted,
                _ => self.text,
            };
            text(date.day().to_string())
                .slot(&month.days[place])
                .role(Role::Button)
                .access_label(options.words(date))
                .access_selected(chosen)
                .when(!free, El::access_disabled)
                .focusable()
                .tab_index(if date == at { 0 } else { -1 })
                .cursor(Cursor::Pointer)
                .size(DAY)
                .text_center()
                .tabular_numbers()
                .text_size(small)
                // One line as high as the day, so that the number stands in its middle.
                .line_height(DAY - 2.)
                .rounded(self.radius)
                .border(1.)
                .text_color(ink)
                .border_color(if options.today == Some(date) { self.muted } else { organza::Color::TRANSPARENT })
                .when(chosen, |day| day.bg(self.accent))
                .hover_bg(if chosen {
                    self.accent
                } else if free {
                    self.hover
                } else {
                    organza::Color::TRANSPARENT
                })
                .focus_ring(self.focus, 2., 0.)
                .on_click(move |ui, _| {
                    let month = press.get();
                    month.take(ui, month.start().plus_days(place as i64));
                })
        });
        let days = div().grid_cols(7).children(days);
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
fn page(c: &mut Canvas, ink: organza::Color) {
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
}
