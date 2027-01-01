//! Times of the day, and the field for one.

use std::cell::Cell;
use std::fmt;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{Color, Cursor, El, Key, Lasting, Local, NodeId, PointerButton, Slot, Ui, div};

use crate::callback::Callback;
use crate::steps::{ARROWS, Arrows, Steps};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// A time of the day: an hour, a minute and a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u8,
    minute: u8,
    second: u8,
}

impl Time {
    /// The first second of a day, 00:00.
    pub const MIN: Time = Time { hour: 0, minute: 0, second: 0 };
    /// The last second of a day, 23:59:59.
    pub const MAX: Time = Time { hour: 23, minute: 59, second: 59 };

    /// The time `hour`:`minute`:`second`, with the hour from 0 to 23. None when there is no such time.
    pub fn new(hour: u8, minute: u8, second: u8) -> Option<Time> {
        (hour < 24 && minute < 60 && second < 60).then_some(Time { hour, minute, second })
    }

    /// The time at the second `seconds` since the start of 1970, or since any
    /// other midnight. Give it the seconds of the user's clock, as
    /// `organza_files::local_time` does, for the time the user has.
    pub fn from_seconds(seconds: i64) -> Time {
        let of_day = seconds.rem_euclid(86_400);
        Time { hour: (of_day / 3600) as u8, minute: (of_day / 60 % 60) as u8, second: (of_day % 60) as u8 }
    }

    /// The hour, from 0 to 23.
    pub fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    pub fn minute(self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 59.
    pub fn second(self) -> u8 {
        self.second
    }

    /// The seconds since midnight.
    pub fn seconds(self) -> u32 {
        u32::from(self.hour) * 3600 + u32::from(self.minute) * 60 + u32::from(self.second)
    }
}

/// As `09:30`, or `09:30:15` when it has seconds.
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)?;
        if self.second > 0 { write!(f, ":{:02}", self.second) } else { Ok(()) }
    }
}

/// How a time field shows a time, and the times that it takes. The default
/// is hours from 0 to 23 with minutes, and any time of the day.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeOptions {
    /// Whether the hours go from 12 to 11 twice, with one of `halves` after them.
    pub twelve_hours: bool,
    /// Whether the seconds have a place. Without it they are 0.
    pub seconds: bool,
    /// The first time that the user can give.
    pub first: Option<Time>,
    /// The last time that the user can give.
    pub last: Option<Time>,
    /// The names of the halves of the day.
    pub halves: [String; 2],
}

impl Default for TimeOptions {
    fn default() -> TimeOptions {
        TimeOptions {
            twelve_hours: false,
            seconds: false,
            first: None,
            last: None,
            halves: ["AM", "PM"].map(String::from),
        }
    }
}

/// A part of the time that is typed and stepped by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Hour,
    Minute,
    Second,
    /// Before or after noon.
    Half,
}

/// What the field says of each part. None for one that is empty. The hour is as it is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Draft {
    hour: Option<u8>,
    minute: Option<u8>,
    second: Option<u8>,
    half: Option<u8>,
}

impl TimeOptions {
    fn parts(&self) -> impl Iterator<Item = Part> + use<> {
        let shown =
            [(Part::Hour, true), (Part::Minute, true), (Part::Second, self.seconds), (Part::Half, self.twelve_hours)];
        shown.into_iter().filter_map(|(part, shown)| shown.then_some(part))
    }

    /// The lowest and the highest number that `part` shows.
    fn range(&self, part: Part) -> (u8, u8) {
        match part {
            Part::Hour if self.twelve_hours => (1, 12),
            Part::Hour => (0, 23),
            Part::Minute | Part::Second => (0, 59),
            Part::Half => (0, 1),
        }
    }

    fn fit(&self, time: Time) -> Time {
        let time = self.last.map_or(time, |last| time.min(last));
        self.first.map_or(time, |first| time.max(first))
    }

    fn draft(&self, time: Option<Time>) -> Draft {
        let Some(time) = time else { return Draft::default() };
        let hour = if self.twelve_hours { (time.hour + 11) % 12 + 1 } else { time.hour };
        Draft { hour: Some(hour), minute: Some(time.minute), second: Some(time.second), half: Some(time.hour / 12) }
    }

    /// The time that `draft` says. None while a part is empty.
    fn time(&self, draft: Draft) -> Option<Time> {
        let hour = draft.hour?;
        let hour = if self.twelve_hours { hour % 12 + 12 * draft.half? } else { hour };
        Time::new(hour, draft.minute?, if self.seconds { draft.second? } else { 0 })
    }

    /// The words of the field, and where each part is in them.
    fn words(&self, draft: Draft) -> (String, Vec<(Part, Range<usize>)>) {
        let (mut words, mut places) = (String::new(), Vec::new());
        for part in self.parts() {
            words.push_str(match part {
                Part::Hour => "",
                Part::Minute | Part::Second => ":",
                Part::Half => " ",
            });
            let from = words.len();
            match (draft.of(part), part) {
                (Some(half), Part::Half) => words.push_str(&self.halves[usize::from(half.min(1))]),
                (Some(number), _) => words.push_str(&format!("{number:02}")),
                (None, _) => words.push_str("--"),
            }
            places.push((part, from..words.len()));
        }
        (words, places)
    }

    /// The half of the day that starts with the letter `c`.
    fn half(&self, c: char) -> Option<u8> {
        let small = |c: char| c.to_lowercase().next();
        let first = |half: usize| self.halves[half].chars().next().and_then(small);
        // Halves that start alike are told apart by the arrows, or by a and p.
        let named = (first(0) != first(1)).then(|| (0..2).find(|&half| first(half) == small(c))).flatten();
        named.map(|half| half as u8).or(match c.to_ascii_lowercase() {
            'a' => Some(0),
            'p' => Some(1),
            _ => None,
        })
    }

    /// The time that `words` say, as `9:30`, `0930`, `9.30 pm` or `21:30:15`.
    fn parse(&self, words: &str) -> Option<Time> {
        let small = words.trim().to_lowercase();
        let groups: Vec<&str> = small.split(|c: char| !c.is_ascii_digit()).filter(|group| !group.is_empty()).collect();
        let groups = match groups[..] {
            [all] if (3..=6).contains(&all.len()) => {
                // The last two digits are the minutes, or the seconds after them.
                let (rest, last) = all.split_at(all.len() - 2);
                if rest.len() > 2 {
                    let (hour, minute) = rest.split_at(rest.len() - 2);
                    vec![hour, minute, last]
                } else {
                    vec![rest, last]
                }
            }
            _ => groups,
        };
        let number = |index: usize| groups.get(index).map_or(Some(0), |group| group.parse::<u8>().ok());
        let hour = groups.first().and_then(|group| group.parse::<u8>().ok())?;
        // The half has its name anywhere, maybe as `p.m.`, or a letter after the digits. Other words may stand before them.
        let bare = small.replace('.', "");
        let named = (0..2).find(|&half| has_word(&bare, &self.halves[half].to_lowercase().replace('.', "")));
        let after = bare.rsplit(|c: char| c.is_ascii_digit()).next().unwrap_or_default();
        let half = named.map(|half| half as u8).or_else(|| self.half(after.chars().find(|c| c.is_alphabetic())?));
        let hour = match half {
            Some(half) if (1..=12).contains(&hour) => hour % 12 + 12 * half,
            _ => hour,
        };
        Time::new(hour, number(1)?, if self.seconds { number(2)? } else { 0 })
    }
}

/// Whether `word` stands in `words` by itself, and not in a longer word. The scripts from Thai on, with the Chinese and
/// the Korean ones, may have no space beside it.
fn has_word(words: &str, word: &str) -> bool {
    let alone = |at: usize| {
        let beside = [words[..at].chars().next_back(), words[at + word.len()..].chars().next()];
        !beside.into_iter().flatten().any(|c| c.is_alphabetic() && c < '\u{E00}')
    };
    !word.is_empty() && words.match_indices(word).any(|(at, _)| alone(at))
}

impl Draft {
    fn of(&self, part: Part) -> Option<u8> {
        match part {
            Part::Hour => self.hour,
            Part::Minute => self.minute,
            Part::Second => self.second,
            Part::Half => self.half,
        }
    }

    fn with(mut self, part: Part, number: Option<u8>) -> Draft {
        let place = match part {
            Part::Hour => &mut self.hour,
            Part::Minute => &mut self.minute,
            Part::Second => &mut self.second,
            Part::Half => &mut self.half,
        };
        *place = number;
        self
    }
}

struct Clock {
    /// Itself, for the check that the focus is still in the field.
    me: Weak<Clock>,
    value: Value<Option<Time>>,
    options: Given<TimeOptions>,
    draft: Cell<Draft>,
    /// The part that is typed and stepped now.
    part: Cell<Part>,
    /// What is selected in the text, which is what the next character takes the place of. Empty until the field
    /// is told of the focus.
    marked: Cell<(usize, usize)>,
    /// The first digit of a part that may get another one.
    begun: Cell<bool>,
    /// Whether the user has changed the time since the focus came.
    touched: Cell<bool>,
    field: Slot,
    arrows: Arrows,
    on_change: Callback<Option<Time>>,
}

impl Clock {
    /// Shows the draft, with the current part selected while the field has the focus.
    fn write(&self, ui: &mut Ui) {
        let Some(field) = self.field.get() else { return };
        let (words, places) = self.options.get().words(self.draft.get());
        if ui.input_text(field) != Some(&words) {
            ui.set_input_text(field, &words);
        }
        let place = places.into_iter().find(|(part, _)| *part == self.part.get() && ui.focused() == Some(field));
        let place = place.map_or(0..0, |(_, place)| place);
        self.marked.set((place.start, place.end));
        ui.set_input_selection(field, place);
    }

    /// Goes to the part `by` places after the current one, or stays at the first or the last.
    fn go(&self, ui: &mut Ui, by: isize) {
        self.end_part();
        let parts: Vec<Part> = self.options.get().parts().collect();
        let at = parts.iter().position(|&part| part == self.part.get()).unwrap_or(0);
        self.part.set(parts[at.saturating_add_signed(by).min(parts.len() - 1)]);
        self.tell(ui, false);
    }

    /// A part with one digit has all that it gets.
    fn end_part(&self) {
        let (part, draft) = (self.part.get(), self.draft.get());
        if self.begun.take() && draft.of(part) < Some(self.options.get().range(part).0) {
            // The hour 0 of a clock with twelve of them.
            self.draft.set(draft.with(part, Some(12)));
        }
    }

    /// Takes the draft for the user, shows it, and calls `on_change` when it is another time. One that
    /// is outside of what the field takes is still being typed, until the user is `done`. Going to another
    /// part alone changes no time, which may have seconds that the field does not show.
    fn tell(&self, ui: &mut Ui, done: bool) {
        let options = self.options.get();
        let mut time = options.time(self.draft.get());
        let touched = self.touched.get();
        if done && self.touched.take() {
            time = time.map(|time| options.fit(time));
            if time.is_some() {
                self.draft.set(options.draft(time));
            }
        }
        self.write(ui);
        let free = done || time.is_none_or(|time| options.fit(time) == time);
        if touched && !self.begun.get() && free && self.value.put(time) {
            self.value.tell(ui, &self.on_change, time);
        }
    }

    /// The user is done: Enter, or the focus leaves.
    fn done(&self, ui: &mut Ui) {
        if self.touched.get() {
            self.end_part();
            self.tell(ui, true);
        }
    }

    /// The focus has left: the next one starts at the hour.
    fn leave(&self, ui: &mut Ui) {
        self.done(ui);
        self.part.set(Part::Hour);
        self.write(ui);
    }

    fn change(&self, ui: &mut Ui, draft: Draft) {
        self.draft.set(draft);
        let Some(field) = self.field.get().filter(|_| !self.touched.replace(true)) else { return };
        // A focus that comes and goes between two frames is not told to the field.
        let me = self.me.clone();
        ui.after(field, Duration::ZERO, move |ui, field| {
            if let Some(clock) = me.upgrade().filter(|_| ui.focused() != Some(field)) {
                clock.leave(ui);
            }
        });
    }

    /// Takes one typed character. One that means nothing here changes nothing.
    fn char(&self, ui: &mut Ui, c: char) {
        let (options, part) = (self.options.get(), self.part.get());
        let digit = match u32::from(c) {
            // An East Asian keyboard may type the wide digits.
            wide @ 0xFF10..=0xFF19 => Some((wide - 0xFF10) as u8),
            _ => c.to_digit(10).map(|digit| digit as u8),
        };
        if let Some(digit) = digit.filter(|_| part != Part::Half) {
            let (least, most) = options.range(part);
            let first = self.draft.get().of(part).filter(|_| self.begun.get());
            let number = match first.map(|first| first * 10 + digit) {
                Some(number) if (least..=most).contains(&number) => number,
                // The digit belongs to the next part, as the 3 of 9:30 typed in one go.
                Some(_) if part != options.parts().last().unwrap_or(part) => {
                    self.go(ui, 1);
                    return self.char(ui, c);
                }
                _ => digit,
            };
            self.change(ui, self.draft.get().with(part, Some(number)));
            let more = first.is_none() && number * 10 <= most;
            self.begun.set(more);
            if more { self.tell(ui, false) } else { self.go(ui, 1) }
        } else if let Some(half) = options.half(c).filter(|_| options.twelve_hours) {
            self.end_part();
            self.part.set(Part::Half);
            self.change(ui, self.draft.get().with(Part::Half, Some(half)));
            self.tell(ui, false);
        } else if matches!(c, ':' | '.' | ' ' | ',') && self.draft.get().of(part).is_some() {
            self.go(ui, 1);
        }
    }

    /// Empties the current part, or goes back from an empty one.
    fn erase(&self, ui: &mut Ui) {
        self.begun.set(false);
        if self.draft.get().of(self.part.get()).is_none() {
            return self.go(ui, -1);
        }
        self.change(ui, self.draft.get().with(self.part.get(), None));
        self.tell(ui, false);
    }

    /// Takes all of a pasted time. Words that are none change nothing.
    fn paste(&self, ui: &mut Ui, words: &str) {
        let options = self.options.get();
        let Some(time) = options.parse(words) else { return };
        self.begun.set(false);
        self.change(ui, options.draft(Some(options.fit(time))));
        self.tell(ui, false);
    }

    /// The text of the field is another one: the user typed, pasted, or deleted something.
    fn typed(&self, ui: &mut Ui, field: NodeId) {
        // Text that is still composed is taken when it is done.
        if ui.input_marked(field).is_some() {
            return;
        }
        let Some(now) = ui.input_text(field).map(str::to_string) else { return };
        let (before, _) = self.options.get().words(self.draft.get());
        let (start, end) = self.marked.get();
        let around = before.get(..start).zip(before.get(end..));
        let typed = around.and_then(|(left, right)| now.strip_prefix(left)?.strip_suffix(right));
        // The caret is at the end when the focus has just come.
        let typed = typed.or_else(|| now.strip_prefix(&before));
        match typed {
            Some("") => self.erase(ui),
            typed => {
                let words = typed.unwrap_or(&now);
                if words.chars().count() <= 2 {
                    words.chars().for_each(|c| self.char(ui, c));
                } else {
                    self.paste(ui, words);
                }
            }
        }
        self.write(ui);
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        match key.name.as_str() {
            "left" => self.go(ui, -1),
            "right" => self.go(ui, 1),
            "home" => self.go(ui, -9),
            "end" => self.go(ui, 9),
            "up" => _ = self.step(ui, true),
            "down" => _ = self.step(ui, false),
            "backspace" | "delete" => self.erase(ui),
            _ => return false,
        }
        true
    }

    /// Goes to the part that is drawn at `x`, from the left edge of the text.
    fn press(&self, ui: &mut Ui, pos: organza::Point) {
        let Some(field) = self.field.get() else { return };
        ui.focus(field);
        let Some(at) = ui.input_offset_at(field, pos) else { return };
        let (_, places) = self.options.get().words(self.draft.get());
        if let Some((part, _)) = places.iter().rfind(|(_, place)| place.start <= at) {
            self.end_part();
            self.part.set(*part);
            self.tell(ui, false);
        }
    }
}

impl Steps for Clock {
    fn step(&self, ui: &mut Ui, up: bool) -> bool {
        self.end_part();
        let (options, part) = (self.options.get(), self.part.get());
        let (least, most) = options.range(part);
        let number = match self.draft.get().of(part) {
            None if up => least,
            None => most,
            Some(number) if up => {
                if number >= most {
                    least
                } else {
                    number + 1
                }
            }
            Some(number) => {
                if number <= least {
                    most
                } else {
                    number - 1
                }
            }
        };
        let mut draft = self.draft.get().with(part, Some(number));
        // 11 is before 12, which starts the other half.
        if options.twelve_hours
            && part == Part::Hour
            && [(11, 12), (12, 11)].contains(&(self.draft.get().hour.unwrap_or(0), number))
        {
            draft.half = draft.half.map(|half| 1 - half);
        }
        if let Some(time) = options.time(draft) {
            draft = options.draft(Some(options.fit(time)));
        }
        let other = draft != self.draft.get();
        self.change(ui, draft);
        self.tell(ui, false);
        other
    }

    fn field(&self) -> Option<NodeId> {
        self.field.get()
    }
}

impl Lasting for Clock {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        if self.options.go_on(&next.options) {
            // Its parts may be others now.
            self.show(ui, self.value.get());
        }
        self.value.go_on(ui, self, &next.value, false);
        // The view has drawn the value, which says nothing of the parts of a time that is not whole.
        let (words, _) = self.options.get().words(self.draft.get());
        if let Some(field) = self.field.get()
            && ui.input_marked(field).is_none()
            && ui.input_text(field) != Some(&words)
        {
            self.write(ui);
        }
    }
}

impl Show<Option<Time>> for Clock {
    fn show(&self, ui: &mut Ui, time: Option<Time>) {
        let options = self.options.get();
        self.draft.set(options.draft(time));
        self.begun.set(false);
        self.touched.set(false);
        if !options.parts().any(|part| part == self.part.get()) {
            self.part.set(Part::Hour);
        }
        self.write(ui);
    }
}

impl Theme {
    /// A field for a time of the day, as `09:30`, or `--:--` while there is
    /// none. Its parts are typed one after another: digits fill the hour and
    /// go on to the minute, and `a` and `p` say the half of the day where the
    /// `options` have twelve hours. Left, Right and a press go to a part. Up,
    /// Down and the two arrows at the right step it, again and again while they
    /// are held, and Backspace empties it. A time may be pasted, as `9:30 pm`
    /// or `0930`.
    ///
    /// `on_change` gets the time when all of its parts are there, and None when
    /// one is emptied. A time before `first` or after `last` of the options
    /// gives way to them when Enter is pressed or the field is left. Give it a
    /// [`Value`] to read and set the time from outside.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Theme, Time, TimeOptions, Value};
    ///
    /// let start = Value::new(Time::new(9, 30, 0));
    /// let options = TimeOptions { last: Time::new(18, 0, 0), ..Default::default() };
    /// let field = Theme::light().time_field(&start, &options, |_, time| println!("{time:?}"));
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 100.), 1., div().child(field));
    /// start.set(&mut ui, None);
    /// ```
    pub fn time_field(
        &self,
        time: impl Into<Value<Option<Time>>>,
        options: &TimeOptions,
        on_change: impl FnMut(&mut Ui, Option<Time>) + 'static,
    ) -> El {
        let value = time.into();
        let draft = options.draft(value.get());
        let clock = Rc::new_cyclic(|me| Clock {
            me: me.clone(),
            value,
            options: Given::new(options.clone()),
            draft: Cell::new(draft),
            part: Cell::new(Part::Hour),
            marked: Cell::new((0, 0)),
            begun: Cell::new(false),
            touched: Cell::new(false),
            field: Slot::default(),
            arrows: Arrows::default(),
            on_change: Callback::new(on_change),
        });
        clock.value.shown_by(&clock);
        let shared = Local::of(&clock);
        let (typed, submit, keys, seen, pressed) =
            (shared.clone(), shared.clone(), shared.clone(), shared.clone(), shared.clone());
        // The box behind the text takes the pointer, which would select single letters in the field.
        let behind = div()
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .cursor(Cursor::Text)
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger);
        let field = self
            .text_field(&options.words(draft).0)
            .slot(&clock.field)
            .ignore_pointer()
            .tabular_numbers()
            .w_full()
            .pr(ARROWS + 6.)
            .bg(Color::TRANSPARENT)
            .border_color(Color::TRANSPARENT)
            .invalid_border_color(Color::TRANSPARENT)
            .on_change(move |ui, field| typed.get().typed(ui, field))
            .on_submit(move |ui, _| submit.get().done(ui))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, on| {
                let clock = seen.get();
                if on {
                    return clock.write(ui);
                }
                clock.leave(ui);
            });
        let arrows = clock.arrows.el(self, &shared, [false; 2]);
        let more = [options.seconds, options.twelve_hours].map(|more| if more { 24. } else { 0. });
        div()
            .local(&shared)
            .relative()
            .w(100. + more[0] + more[1])
            .min_w_0()
            .disabled_opacity(DISABLED)
            .child(behind)
            .child(field)
            .child(arrows)
            .on_press(move |ui, _, press| {
                if press.button == PointerButton::Primary {
                    pressed.get().press(ui, press.pos);
                }
                true
            })
    }
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, NodeId, Ui, View, div, point};

    use super::{Time, TimeOptions};
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn at(hour: u8, minute: u8) -> Option<Time> {
        Time::new(hour, minute, 0)
    }

    fn twelve() -> TimeOptions {
        TimeOptions { twelve_hours: true, ..Default::default() }
    }

    fn page(time: impl Into<Value<Option<Time>>>, options: &TimeOptions, log: &Log<Option<Time>>) -> Ui {
        let theme = Theme::light();
        let field = theme.time_field(time, options, logging(log));
        ui_with(div().flex_col().items_start().child(field).child(theme.button("Next")))
    }

    fn field(ui: &Ui) -> NodeId {
        child(ui, child(ui, widget(ui), 0), 1)
    }

    /// The text of the field, with the current part in brackets.
    fn shown(ui: &Ui) -> String {
        let (words, part) = (ui.input_text(field(ui)).unwrap(), ui.input_selection(field(ui)).unwrap());
        format!("{}[{}]{}", &words[..part.start], &words[part.clone()], &words[part.end..])
    }

    fn insert(ui: &mut Ui, words: &str) {
        ui.edit(EditCommand::Insert(words.into()));
        ui.prepare();
    }

    fn enter_field(ui: &mut Ui) {
        tab(ui);
        settle(ui);
    }

    #[test]
    fn a_time_has_its_parts_and_the_seconds_since_midnight() {
        let time = Time::from_seconds(86_400 * 3 - 1);
        assert_eq!((time, time.seconds()), (Time::MAX, 86_399));
        assert_eq!((time.hour(), time.minute(), time.second()), (23, 59, 59));
        assert_eq!([at(24, 0), at(0, 60), Time::new(0, 0, 60)], [None; 3]);
        assert_eq!([at(9, 5).unwrap(), Time::MAX].map(|t| t.to_string()), ["09:05", "23:59:59"]);
        assert!(at(9, 5) < at(10, 0));
    }

    #[test]
    fn a_time_is_read_as_people_write_it() {
        let options = TimeOptions { seconds: true, ..twelve() };
        let read = |words| options.parse(words).map(|time| time.to_string());
        for (words, time) in [
            ("9:30", "09:30"),
            ("0930", "09:30"),
            ("930", "09:30"),
            (" 9.30 pm ", "21:30"),
            ("12:05 a.m.", "00:05"),
            ("12 PM", "12:00"),
            ("21:30:15", "21:30:15"),
            ("213015", "21:30:15"),
            ("T07:00", "07:00"),
            ("at 9:30 pm", "21:30"),
            ("at 12:30", "12:30"),
            ("9h30 pm", "21:30"),
            ("9:30p", "21:30"),
            ("PM 9:30", "21:30"),
            ("p.m. 9:30", "21:30"),
            ("9.30 p.m.", "21:30"),
        ] {
            assert_eq!(read(words).as_deref(), Some(time), "{words}");
        }
        // They start alike, so the letter alone tells nothing.
        let halves = TimeOptions { halves: ["오전", "오후"].map(String::from), ..twelve() };
        assert_eq!(
            ["오전 9:30", "오후 9:30", "9:30 오후"].map(|w| halves.parse(w)),
            [at(9, 30), at(21, 30), at(21, 30)]
        );
        // No space stands beside them, and names may have dots of their own.
        let halves = TimeOptions { halves: ["上午", "下午"].map(String::from), ..twelve() };
        assert_eq!(["今天下午9:30", "上午9:30见"].map(|w| halves.parse(w)), [at(21, 30), at(9, 30)]);
        let halves = TimeOptions { halves: ["a. m.", "p. m."].map(String::from), ..twelve() };
        assert_eq!(["9:30 p. m.", "p. m. 9:30"].map(|w| halves.parse(w)), [at(21, 30), at(21, 30)]);
        assert_eq!(["", "pm", "25:00", "9:61", "1234567"].map(read), [None, None, None, None, None]);
    }

    #[test]
    fn digits_fill_the_hour_and_then_the_minute() {
        let log = Log::default();
        let mut ui = page(None, &TimeOptions::default(), &log);
        enter_field(&mut ui);
        assert_eq!(shown(&ui), "[--]:--");
        let mut seen = Vec::new();
        for digit in ["1", "1", "4", "5"] {
            insert(&mut ui, digit);
            seen.push(shown(&ui));
        }
        assert_eq!(seen, ["[01]:--", "11:[--]", "11:[04]", "11:[45]"]);
        assert_eq!(*log.borrow(), [at(11, 45)], "the 4 alone is no minute yet");
        insert(&mut ui, "7");
        assert_eq!(shown(&ui), "11:[07]", "a third digit starts the minute again");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!(*log.borrow(), [at(11, 45), at(11, 7)]);
        assert_eq!(shown(&ui), "[]11:07", "no part is marked without the focus");
        assert!(!ui.wants_frame());
    }

    #[test]
    fn a_digit_that_does_not_fit_in_the_hour_starts_the_minute() {
        for (digits, time) in [("930", "09:[30]"), ("2712", "02:[12]"), ("2359", "23:[59]")] {
            let mut ui = page(None, &TimeOptions::default(), &Log::default());
            enter_field(&mut ui);
            digits.chars().for_each(|digit| insert(&mut ui, &digit.to_string()));
            assert_eq!(shown(&ui), time, "{digits}");
        }
        let mut ui = page(None, &twelve(), &Log::default());
        enter_field(&mut ui);
        ["1", ":", "5", "0", "p"].iter().for_each(|key| insert(&mut ui, key));
        assert_eq!(shown(&ui), "01:50 [PM]");
    }

    #[test]
    fn a_clock_of_twelve_hours_needs_its_half_and_has_no_hour_0() {
        let log = Log::default();
        let mut ui = page(None, &twelve(), &log);
        enter_field(&mut ui);
        ["0", ":", "3", "0"].iter().for_each(|key| insert(&mut ui, key));
        assert_eq!((shown(&ui).as_str(), log.borrow().len()), ("12:30 [--]", 0));
        insert(&mut ui, "a");
        insert(&mut ui, "P");
        assert_eq!((shown(&ui).as_str(), log.borrow().as_slice()), ("12:30 [PM]", &[at(0, 30), at(12, 30)][..]));
        key(&mut ui, "home");
        key(&mut ui, "down");
        assert_eq!((shown(&ui).as_str(), log.borrow().last()), ("[11]:30 AM", Some(&at(11, 30))));
        key(&mut ui, "up");
        assert_eq!(shown(&ui), "[12]:30 PM");
    }

    #[test]
    fn the_arrow_keys_go_to_a_part_and_step_it_around() {
        let log = Log::default();
        let mut ui = page(at(23, 59), &TimeOptions::default(), &log);
        enter_field(&mut ui);
        key(&mut ui, "up");
        assert_eq!(shown(&ui), "[00]:59");
        key(&mut ui, "right");
        key(&mut ui, "right");
        key(&mut ui, "up");
        assert_eq!(shown(&ui), "00:[00]", "the hour stays");
        key(&mut ui, "down");
        assert_eq!(*log.borrow(), [at(0, 59), at(0, 0), at(0, 59)]);
        let mut ui = page(None, &TimeOptions::default(), &log);
        enter_field(&mut ui);
        key(&mut ui, "down");
        assert_eq!(shown(&ui), "[23]:--");
    }

    #[test]
    fn a_press_goes_to_a_part_and_the_arrows_at_the_right_step_it() {
        let log = Log::default();
        let mut ui = page(at(9, 30), &TimeOptions::default(), &log);
        let b = ui.bounds(field(&ui)).unwrap();
        let word = ui.input_rects(field(&ui), 3..5)[0];
        click(&mut ui, point(word.x + word.w / 2., b.y + b.h / 2.));
        settle(&mut ui);
        assert_eq!(shown(&ui), "09:[30]");
        let up = child(&ui, child(&ui, child(&ui, widget(&ui), 0), 2), 0);
        click_on(&mut ui, up);
        assert_eq!((shown(&ui).as_str(), ui.focused()), ("09:[31]", Some(field(&ui))));
        click(&mut ui, point(b.x + 12., b.y + 5.));
        assert_eq!((shown(&ui).as_str(), log.borrow().as_slice()), ("[09]:31", &[at(9, 31)][..]));
    }

    #[test]
    fn backspace_empties_a_part_and_then_goes_back() {
        let log = Log::default();
        let mut ui = page(at(9, 30), &TimeOptions::default(), &log);
        enter_field(&mut ui);
        key(&mut ui, "end");
        key(&mut ui, "backspace");
        assert_eq!(shown(&ui), "09:[--]");
        ui.edit(EditCommand::Delete(organza::Motion::Left));
        assert_eq!(shown(&ui), "[09]:--", "a platform that sends no key does the same");
        assert_eq!(*log.borrow(), [None]);
    }

    #[test]
    fn going_from_part_to_part_keeps_the_seconds_that_are_not_shown() {
        let (log, time) = (Log::default(), Value::new(Time::new(9, 30, 15)));
        let mut ui = page(&time, &TimeOptions::default(), &log);
        let field = field(&ui);
        click_on(&mut ui, field);
        ["right", "left", "end"].into_iter().for_each(|name| _ = key(&mut ui, name));
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((time.get(), log.borrow().len()), (Time::new(9, 30, 15), 0));
        click_on(&mut ui, field);
        key(&mut ui, "home");
        key(&mut ui, "up");
        assert_eq!(*log.borrow(), [at(10, 30)], "a change is one of the time that is shown");
    }

    #[test]
    fn a_pasted_time_fills_all_parts_and_other_words_change_nothing() {
        let log = Log::default();
        let mut ui = page(at(9, 30), &TimeOptions::default(), &log);
        enter_field(&mut ui);
        insert(&mut ui, "21:05");
        assert_eq!(shown(&ui), "[21]:05");
        ui.edit(EditCommand::SelectAll);
        insert(&mut ui, "8:15 pm");
        ui.edit(EditCommand::SelectAll);
        insert(&mut ui, "tomorrow");
        assert_eq!((shown(&ui).as_str(), log.borrow().as_slice()), ("[20]:15", &[at(21, 5), at(20, 15)][..]));
    }

    #[test]
    fn a_time_outside_of_the_options_gives_way_when_the_user_is_done() {
        let log = Log::default();
        let options = TimeOptions { first: at(9, 0), last: at(18, 0), ..Default::default() };
        let mut ui = page(at(12, 0), &options, &log);
        enter_field(&mut ui);
        "0830".chars().for_each(|digit| insert(&mut ui, &digit.to_string()));
        assert_eq!((shown(&ui).as_str(), log.borrow().len()), ("08:[30]", 0));
        ui.edit(EditCommand::Enter);
        assert_eq!((shown(&ui).as_str(), log.borrow().as_slice()), ("09:[00]", &[at(9, 0)][..]));
        key(&mut ui, "home");
        for _ in 0..12 {
            key(&mut ui, "up");
        }
        assert_eq!(log.borrow().last(), Some(&at(18, 0)));
    }

    #[test]
    fn a_focus_that_comes_and_goes_between_two_frames_leaves_no_time_half_done() {
        let log = Log::default();
        let options = TimeOptions { last: at(18, 0), ..Default::default() };
        let mut ui = page(at(12, 41), &options, &log);
        let field = field(&ui);
        ui.focus(field);
        ["2", "0"].into_iter().for_each(|digit| insert(&mut ui, digit));
        ui.blur();
        settle(&mut ui);
        assert_eq!((shown(&ui).as_str(), log.borrow().as_slice()), ("[]18:00", &[at(18, 0)][..]));
    }

    #[test]
    fn a_time_set_from_outside_shows_and_calls_nothing() {
        let (log, time) = (Log::default(), Value::new(None));
        let options = TimeOptions { seconds: true, ..twelve() };
        let mut ui = page(&time, &options, &log);
        time.set(&mut ui, Time::new(15, 4, 5));
        assert_eq!(ui.input_text(field(&ui)), Some("03:04:05 PM"));
        time.set(&mut ui, None);
        assert_eq!(ui.input_text(field(&ui)), Some("--:--:-- --"));
        enter_field(&mut ui);
        tab(&mut ui);
        settle(&mut ui);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_view_may_change_the_clock_and_keeps_what_is_half_typed() {
        let view = View::new((None, false), |&(time, twelve): &(Option<Time>, bool), view: &View<_>| {
            let options = TimeOptions { twelve_hours: twelve, ..Default::default() };
            let set = view.on_value(|s: &mut (Option<Time>, bool), time| s.0 = time);
            div().child(Theme::light().time_field(time, &options, set))
        });
        let mut ui = ui_with(view.el());
        let shown = |ui: &Ui| ui.input_text(child(ui, child(ui, widget(ui), 0), 1)).unwrap().to_string();
        enter_field(&mut ui);
        "214".chars().for_each(|digit| insert(&mut ui, &digit.to_string()));
        view.update(&mut ui, |_| {});
        ui.prepare();
        assert_eq!(shown(&ui), "21:04");
        insert(&mut ui, "5");
        assert_eq!(view.read(|s| s.0), at(21, 45));
        view.update(&mut ui, |s| s.1 = true);
        ui.prepare();
        assert_eq!(shown(&ui), "09:45 PM");
    }

    #[test]
    fn a_view_that_hears_of_an_empty_part_leaves_the_other_ones() {
        let view = View::new(at(9, 30), |&time: &Option<Time>, view: &View<_>| {
            let set = view.on_value(|s: &mut Option<Time>, time| *s = time);
            div().flex_col().items_start().child(Theme::light().time_field(time, &TimeOptions::default(), set))
        });
        let mut ui = ui_with(view.el());
        enter_field(&mut ui);
        key(&mut ui, "end");
        key(&mut ui, "backspace");
        assert_eq!((shown(&ui).as_str(), view.read(|s| *s)), ("09:[--]", None));
        insert(&mut ui, "1");
        insert(&mut ui, "5");
        assert_eq!((shown(&ui).as_str(), view.read(|s| *s)), ("09:[15]", at(9, 15)));
        view.update(&mut ui, |s| *s = None);
        ui.prepare();
        assert_eq!(shown(&ui), "--:[--]", "the app empties all of it");
    }
}
