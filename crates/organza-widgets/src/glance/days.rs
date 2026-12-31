//! A strip of days to choose one from.

use std::cell::Cell;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{Cursor, El, FONT_SEMIBOLD, Role, Slot, Ui, div, text};

use crate::choice::Choice;
use crate::segmented::slide;
use crate::{CalendarOptions, Date, Theme, Value};

/// The height of a day, and the radius of its corners.
const HEIGHT: f32 = 64.;
const ROUND: f32 = 16.;
/// The size of the names of the days as a share of the theme's text, and that of the numbers.
const SMALL: f32 = 0.75;
const LARGE: f32 = 1.15;
/// The side of the dot under today.
const DOT: f32 = 4.;

impl Theme {
    /// The `count` days from `first` on side by side, with a pill on the `chosen` one, which counts from 0. A press on
    /// another day moves the pill there and calls `on_change` with its number: the day is `first.plus_days(number)`. Tab
    /// stops at the chosen day, and the arrow keys, Home and End choose another. `options` have the names of the days,
    /// and today, which gets a dot. It is as wide as its parent. For a whole month use [`Theme::calendar`].
    pub fn day_strip(
        &self,
        first: Date,
        count: usize,
        chosen: impl Into<Value<usize>>,
        options: &CalendarOptions,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let held = chosen.into();
        let chosen = held.get();
        // The name, the number and the dot of each day.
        let parts: Vec<[Slot; 3]> = (0..count).map(|_| Default::default()).collect();
        let pill = Slot::default();
        let (ink, faint, on_ink, mark) = (self.text, self.muted, self.on_accent, self.accent);
        let inks = move |on: bool| if on { [on_ink.opacity(0.7), on_ink, on_ink] } else { [faint, ink, mark] };
        let share = move |index: usize| index as f32 / count as f32;
        let draw = {
            let (parts, pill) = (parts.clone(), pill.clone());
            let before = Cell::new(None);
            move |ui: &mut Ui, index: usize, on: bool| {
                let [name, number, dot] = &parts[index];
                let [name_ink, number_ink, dot_ink] = inks(on);
                name.get().into_iter().for_each(|id| ui.set_text_color(id, name_ink));
                number.get().into_iter().for_each(|id| ui.set_text_color(id, number_ink));
                dot.get().into_iter().for_each(|id| ui.set_bg(id, dot_ink));
                let Some(pill) = pill.get() else { return };
                // The day that was chosen is drawn first, so the pill stays hidden when none is now.
                ui.set_opacity(pill, if on { 1. } else { 0. });
                if on {
                    slide(ui, pill, before.take(), share(index), count);
                } else {
                    before.set(Some(share(index)));
                    ui.set_style(pill, |s| s.inset.left = LengthPercentageAuto::Percent(0.));
                }
            }
        };
        let choice = Choice::new(self, count, held, draw, on_change);
        let days = parts.iter().enumerate().map(|(i, [name, number, dot])| {
            let date = first.plus_days(i as i64);
            let [name_ink, number_ink, dot_ink] = inks(i == chosen);
            let word = |words: String, size: f32| {
                text(words)
                    .whitespace_nowrap()
                    .text_size(self.text_size * size)
                    .line_height(self.text_size * size * 1.3)
            };
            let name = word(options.weekdays[usize::from(date.weekday())].clone(), SMALL).slot(name);
            let number = word(date.day().to_string(), LARGE).slot(number).font_weight(FONT_SEMIBOLD).tabular_numbers();
            let is_today = options.today == Some(date);
            let dot = div().slot(dot).size(DOT).rounded_full().bg(dot_ink).opacity(f32::from(u8::from(is_today)));
            let day = div()
                .access_label(options.words(date))
                .cursor(Cursor::Pointer)
                .min_w_0()
                .h(HEIGHT)
                .flex_col()
                .items_center()
                .justify_center()
                .gap(2.)
                .pt(DOT)
                .rounded(ROUND)
                .focus_ring(self.focus, 2., 2.)
                .child(name.text_color(name_ink))
                .child(number.text_color(number_ink))
                .child(dot);
            choice.item(i, Role::RadioButton, day)
        });
        let pill = div().slot(&pill).absolute().top(0.).bottom(0.).rounded(ROUND).bg(self.accent).style(|s| {
            s.inset.left = LengthPercentageAuto::Percent(if chosen < count { share(chosen) } else { 0. });
            s.size.width = Dimension::Percent(share(1));
        });
        let pill = pill.opacity(if chosen < count { 1. } else { 0. });
        let row = div().relative().grid_cols(count.max(1)).child(pill).children(days);
        choice.root(choice.row(div().role(Role::RadioGroup).w_full().min_w_0().flex_shrink_0().child(row)))
    }
}
