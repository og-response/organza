//! Sliders with two knobs, for a range from one value to another, such as that of a price.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Corners, Cursor, Curve, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, Lasting, Local, Rect,
    Role, Slot, Timing, Ui, canvas, div, text,
};

use crate::callback::Callback;
use crate::slider::{HEIGHT, KNOB, clamp_unit, fraction_at};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of a slider the app does not size.
const WIDTH: f32 = 240.;
/// The height of the bars over the track, and how far they come down to it.
const BARS: f32 = 56.;
const DOWN: f32 = 8.;
/// How long the words over a knob take to come and to go.
const FADE: Duration = Duration::from_millis(120);

type Words = Box<dyn Fn(f32) -> String>;

/// What a [`Theme::range_slider`] says of its knobs, and what it shows over its track.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeOptions {
    /// The names of the two knobs, which a screen reader says: "From" and "To" by default.
    pub names: [String; 2],
    /// How many things there are in each part of the track, from left to right, such as homes at a price. They stand over
    /// it as bars, the highest one 56 px high, and those in the range have the accent colour. None by default.
    pub bars: Vec<f32>,
    /// How far an arrow key moves a knob: 0.05 by default.
    pub step: f32,
}

impl Default for RangeOptions {
    fn default() -> RangeOptions {
        RangeOptions { names: ["From", "To"].map(String::from), bars: Vec::new(), step: 0.05 }
    }
}

/// One of the two knobs.
#[derive(Default)]
struct Knob {
    node: Slot,
    tip: Slot,
    words: Slot,
    /// Whether the pointer is over it, and whether it shows the focus.
    is_under: Cell<bool>,
    is_focused: Cell<bool>,
}

struct State {
    theme: Given<Theme>,
    options: Given<RangeOptions>,
    words: Given<Words>,
    range: Value<(f32, f32)>,
    bars: Slot,
    fill: Slot,
    knobs: [Knob; 2],
    /// The knob that the pointer holds, and how far from its middle.
    held: Cell<Option<(usize, f32)>>,
    /// Where the pointer pressed two knobs that lie on each other. The way it goes tells which one it takes.
    pressed: Cell<Option<f32>>,
    on_change: Callback<(f32, f32)>,
}

fn clean((from, to): (f32, f32)) -> (f32, f32) {
    let (from, to) = (clamp_unit(from), clamp_unit(to));
    (from.min(to), from.max(to))
}

impl State {
    fn at(&self, knob: usize) -> f32 {
        let (from, to) = self.range.get();
        [from, to][knob]
    }

    /// Moves a knob for the user, no further than the other one.
    fn set(&self, ui: &mut Ui, knob: usize, to: f32) {
        let (from, until) = self.range.get();
        let to = clamp_unit(to);
        let range = if knob == 0 { (to.min(until), until) } else { (from, to.max(from)) };
        if self.range.put(range) {
            self.show(ui, range);
            self.range.tell(ui, &self.on_change, range);
        }
    }

    fn drag(&self, ui: &mut Ui, width: f32, event: DragEvent) {
        let at = fraction_at(event.local.x, width);
        match event.phase {
            DragPhase::Start => {
                let [from, to] = [0, 1].map(|knob| (at - self.at(knob)).abs());
                let near = KNOB / 2. / (width - KNOB).max(1.);
                if from == to && from <= near {
                    return self.pressed.set(Some(at));
                }
                let knob = usize::from(to < from || to == from && at > self.at(1));
                // One that was taken at its edge does not jump to the pointer.
                let away = at - self.at(knob);
                self.hold(ui, knob, if away.abs() <= near { away } else { 0. });
            }
            DragPhase::Move => {
                if let Some(pressed) = self.pressed.get().filter(|&pressed| pressed != at) {
                    self.pressed.set(None);
                    self.hold(ui, usize::from(at > pressed), pressed - self.at(0));
                }
            }
            DragPhase::End => {
                self.pressed.set(None);
                if self.held.take().is_some() {
                    self.show_tips(ui);
                }
                return;
            }
        }
        if let Some((knob, away)) = self.held.get() {
            self.set(ui, knob, at - away);
        }
    }

    fn hold(&self, ui: &mut Ui, knob: usize, away: f32) {
        self.held.set(Some((knob, away)));
        self.knobs[knob].node.get().into_iter().for_each(|id| ui.focus(id));
        self.show_tips(ui);
    }

    fn key(&self, ui: &mut Ui, knob: usize, key: &Key) -> bool {
        let (at, step) = (self.at(knob), self.options.get().step);
        let to = match key.name.as_str() {
            "left" | "down" => at - step,
            "right" | "up" => at + step,
            "home" => 0.,
            "end" => 1.,
            _ => return false,
        };
        self.set(ui, knob, to);
        true
    }

    /// Shows the words over the knobs that are used.
    fn show_tips(&self, ui: &mut Ui) {
        for (i, knob) in self.knobs.iter().enumerate() {
            let held = self.held.get().map(|(held, _)| held);
            let on = held == Some(i) || held.is_none() && (knob.is_under.get() || knob.is_focused.get());
            knob.tip.get().into_iter().for_each(|id| ui.set_opacity(id, f32::from(on)));
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let (theme, options, (from, to)) = (self.theme.get(), self.options.get(), self.range.get());
        let real = |bar: f32| if bar.is_finite() { bar.max(0.) } else { 0. };
        let most = options.bars.iter().copied().map(real).fold(0., f32::max);
        if most <= 0. {
            return;
        }
        let count = options.bars.len() as f32;
        let place = c.size.w / count;
        let cut = if place > 4. { 2. } else { 0. };
        for (i, &bar) in options.bars.iter().enumerate() {
            let (left, height) = (i as f32, real(bar) / most * c.size.h);
            let inside = (((left + 1.) / count).min(to) - (left / count).max(from)) * count;
            let color = theme.border.lerp(theme.accent, inside.clamp(0., 1.));
            let round = 2f32.min(height);
            let bar = Rect::new(left * place + cut / 2., c.size.h - height, place - cut, height);
            c.rounded_rect(bar, Corners { tl: round, tr: round, ..Corners::default() }, color);
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.range.fits(&next.range)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.words.take(&next.words);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.range.go_on(ui, self, &next.range, false);
        self.show(ui, self.range.get());
        self.show_tips(ui);
    }
}

impl Show<(f32, f32)> for State {
    fn show(&self, ui: &mut Ui, (from, to): (f32, f32)) {
        let words = self.words.get();
        for (knob, at) in self.knobs.iter().zip([from, to]) {
            let words = words(at);
            knob.words.get().into_iter().for_each(|id| ui.set_text(id, &words));
            if let Some(node) = knob.node.get() {
                ui.set_style(node, |s| s.inset.left = LengthPercentageAuto::Percent(at));
                ui.set_access(node, |a| a.value = AccessValue::Text(words));
            }
        }
        if let Some(fill) = self.fill.get() {
            ui.set_style(fill, |s| {
                (s.inset.left, s.size.width) = (LengthPercentageAuto::Percent(from), Dimension::Percent(to - from));
            });
        }
        self.bars.get().into_iter().for_each(|id| ui.repaint(id));
    }
}

impl Theme {
    /// A slider with two knobs at the ends of `range`, each from 0 to 1, for a filter such as a price from one to another.
    /// `words` says what a value is, such as "$120": it stands over the knob that is used, and a screen reader says it.
    /// With [`RangeOptions::bars`] it shows what there is to choose from. A press takes the knob that is nearer, and a
    /// knob stops at the other one. Each has a place in the order of Tab: the arrow keys move it, and Home and End take
    /// it as far as it goes. `on_change` is called with both values, the lower one first. It is 240 px wide unless the
    /// app sizes it. Give it an `access_label` with what it filters.
    ///
    /// ```
    /// use organza_widgets::{RangeOptions, Theme};
    ///
    /// let options = RangeOptions { bars: vec![2., 5., 9., 12., 7., 3.], ..Default::default() };
    /// let price = |share: f32| format!("${:.0}", share * 500.);
    /// let slider = Theme::light().range_slider((0.2, 0.6), &options, price, |_, (from, to)| {
    ///     println!("from {from} to {to}");
    /// });
    /// # let _ = slider;
    /// ```
    pub fn range_slider(
        &self,
        range: impl Into<Value<(f32, f32)>>,
        options: &RangeOptions,
        words: impl Fn(f32) -> String + 'static,
        on_change: impl FnMut(&mut Ui, (f32, f32)) + 'static,
    ) -> El {
        let state = Rc::new(State {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            words: Given::new(Box::new(words)),
            range: range.into().cleaned(clean),
            bars: Slot::default(),
            fill: Slot::default(),
            knobs: Default::default(),
            held: Cell::new(None),
            pressed: Cell::new(None),
            on_change: Callback::new(on_change),
        });
        state.range.shown_by(&state);
        let (from, to) = state.range.get();
        let shared = Local::of(&state);
        let (drawn, drag) = (shared.clone(), shared.clone());
        let bars = canvas(move |c: &mut Canvas| drawn.get().paint(c))
            .slot(&state.bars)
            .access_hidden()
            .ignore_pointer()
            .h(BARS)
            .style(|s| {
                let side = LengthPercentageAuto::Length(KNOB / 2.);
                (s.margin.left, s.margin.right) = (side, side);
                s.margin.bottom = LengthPercentageAuto::Length(-DOWN);
            })
            .when(options.bars.is_empty(), El::hidden);
        let rail = div().absolute().left(0.).right(0.).top(8.).h(4.).rounded(2.).bg(self.border);
        let fill = div().slot(&state.fill).absolute().top(8.).h(4.).bg(self.accent).style(|s| {
            (s.inset.left, s.size.width) = (LengthPercentageAuto::Percent(from), Dimension::Percent(to - from));
        });
        let knobs = [from, to].into_iter().enumerate().map(|(i, at)| self.range_knob(&state, &shared, i, at));
        let track = div().absolute().left(KNOB / 2.).right(KNOB / 2.).top(0.).bottom(0.).child(fill).children(knobs);
        let line = div().relative().h(HEIGHT).cursor(Cursor::Pointer).child(rail).child(track).on_drag(
            move |ui, id, event| {
                let width = ui.layout_size(id).map_or(WIDTH, |s| s.w);
                drag.get().drag(ui, width, event);
            },
        );
        div().local(&shared).role(Role::Group).flex_col().w(WIDTH).disabled_opacity(DISABLED).child(bars).child(line)
    }

    fn range_knob(&self, state: &Rc<State>, shared: &Local<Rc<State>>, i: usize, at: f32) -> El {
        let knob = &state.knobs[i];
        let words = (state.words.get())(at);
        let (over, focus, keys) = (shared.clone(), shared.clone(), shared.clone());
        let pill = text(&*words)
            .slot(&knob.words)
            .flex_shrink_0()
            .whitespace_nowrap()
            .tabular_numbers()
            .text_size(self.text_size * 0.8)
            .font_weight(FONT_SEMIBOLD)
            .text_color(self.on_accent)
            .bg(self.accent)
            // The bars behind it may have its colour.
            .border(2.)
            .border_color(self.surface)
            .rounded(self.radius + 2.)
            .px(7.)
            .py(2.);
        // It has no width, so that the pill stands over the middle of the knob, however wide it is.
        let tip = div()
            .slot(&knob.tip)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .bottom(KNOB)
            .left(KNOB / 2. - 2.)
            .w(0.)
            .flex_row()
            .justify_center()
            .opacity(0.)
            .transition(Timing::ease(FADE, Curve::Out))
            .child(pill);
        div()
            .slot(&knob.node)
            .role(Role::Slider)
            .access_label(&*state.options.get().names[i])
            .access_value(AccessValue::Text(words))
            .absolute()
            .top(1.)
            .size(KNOB)
            .rounded_full()
            .bg(self.surface)
            .border(2.)
            .border_color(self.accent)
            .invalid_border_color(self.danger)
            .style(move |s| {
                s.margin.left = LengthPercentageAuto::Length(-KNOB / 2.);
                s.inset.left = LengthPercentageAuto::Percent(at);
            })
            .focusable()
            .focus_ring(self.focus, 2., 2.)
            .child(tip)
            .on_hover(move |ui, _, on| {
                let state = over.get();
                state.knobs[i].is_under.set(on);
                state.show_tips(ui);
            })
            .on_focus_visible(move |ui, _, on| {
                let state = focus.get();
                state.knobs[i].is_focused.set(on);
                state.show_tips(ui);
            })
            .on_key(move |ui, _, key| keys.get().key(ui, i, key))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessNode, AccessValue, Event, Role, Ui, point};

    use super::{RangeOptions, WIDTH};
    use crate::test_support::*;
    use crate::{Theme, Value};

    const TRAVEL: f32 = WIDTH - 18.;

    fn dollars(share: f32) -> String {
        format!("${:.0}", share * 100.)
    }

    /// Where the middle of the knob is with the value `share`.
    fn at(share: f32) -> organza::Point {
        point(9. + share * TRAVEL, 10.)
    }

    fn knobs(ui: &Ui) -> Vec<AccessNode> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Slider).collect()
    }

    fn said(ui: &Ui) -> Vec<String> {
        let said = |n: AccessNode| if let AccessValue::Text(words) = n.value { words } else { String::new() };
        knobs(ui).into_iter().map(said).collect()
    }

    fn slider(range: impl Into<Value<(f32, f32)>>, log: &Log<(f32, f32)>) -> Ui {
        ui_with(Theme::light().range_slider(range, &RangeOptions::default(), dollars, logging(log)))
    }

    fn drag(ui: &mut Ui, from: f32, to: f32) {
        press(ui, at(from));
        move_to(ui, at(to));
        release(ui, at(to));
    }

    #[test]
    fn a_press_takes_the_nearer_knob_and_a_drag_stops_at_the_other_one() {
        let log = Log::default();
        let mut ui = slider((0.2, 0.6), &log);
        assert_eq!(said(&ui), ["$20", "$60"]);
        drag(&mut ui, 0.3, 0.1);
        assert_eq!(said(&ui), ["$10", "$60"]);
        drag(&mut ui, 0.6, 0.8);
        assert_eq!(said(&ui), ["$10", "$80"]);
        drag(&mut ui, 0.1, 0.95);
        assert_eq!(said(&ui), ["$80", "$80"], "the lower one stops at the upper one");
        assert!(log.borrow().iter().all(|(from, to)| from <= to), "{:?}", log.borrow());
    }

    #[test]
    fn two_knobs_on_each_other_part_the_way_the_pointer_goes() {
        for (to, wanted) in [(0.3, ["$30", "$50"]), (0.7, ["$50", "$70"])] {
            let log = Log::default();
            let mut ui = slider((0.5, 0.5), &log);
            press(&mut ui, at(0.5));
            assert!(log.borrow().is_empty());
            move_to(&mut ui, at(to));
            release(&mut ui, at(to));
            assert_eq!(said(&ui), wanted);
        }
    }

    #[test]
    fn a_knob_taken_at_its_edge_does_not_jump() {
        let log = Log::default();
        let mut ui = slider((0.2, 0.6), &log);
        let p = at(0.2);
        press(&mut ui, point(p.x + 7., p.y));
        assert!(log.borrow().is_empty());
        move_to(&mut ui, point(p.x + 7. + 0.1 * TRAVEL, p.y));
        assert_eq!(said(&ui), ["$30", "$60"]);
    }

    #[test]
    fn the_keys_move_the_knob_with_the_focus_no_further_than_the_other_one() {
        let log = Log::default();
        let mut ui = slider((0.2, 0.3), &log);
        tab(&mut ui);
        for _ in 0..4 {
            assert!(key(&mut ui, "right"));
        }
        assert_eq!(said(&ui), ["$30", "$30"]);
        assert_eq!(log.borrow().len(), 2, "it tells of no change when the knob does not move");
        key(&mut ui, "home");
        tab(&mut ui);
        key(&mut ui, "end");
        assert_eq!(said(&ui), ["$0", "$100"]);
        let named: Vec<_> = knobs(&ui).into_iter().map(|n| n.label).collect();
        assert_eq!(named, ["From", "To"]);
    }

    #[test]
    fn a_range_is_put_in_order_and_kept_from_0_to_1() {
        let range = Value::new((2., f32::NAN));
        let mut ui = slider(&range, &Log::default());
        assert_eq!(range.get(), (0., 1.));
        range.set(&mut ui, (0.7, 0.4));
        ui.prepare();
        assert_eq!((range.get(), said(&ui)), ((0.4, 0.7), vec!["$40".to_string(), "$70".to_string()]));
    }

    #[test]
    fn the_words_show_over_the_knob_that_is_used() {
        let range = Theme::light().range_slider((0.2, 0.6), &RangeOptions::default(), dollars, |_, _| {});
        let mut film = Film::of(organza::div().p(50.).child(range));
        let accent = Theme::light().accent.pack_premul();
        // The pill is the only thing in the accent colour that is higher than the fill and no knob.
        let pills = |film: &Film| film.drawn(|i| i.color == accent && i.rect[3] > 10.).len();
        film.rest();
        assert_eq!(pills(&film), 0);
        film.point_at(50. + at(0.2).x, 60.);
        assert!(film.rest() > 0);
        assert_eq!(pills(&film), 1);
        film.ui.dispatch(Event::MouseDown { pos: point(50. + at(0.2).x, 60.) });
        film.point_at(300., 60.);
        film.rest();
        assert_eq!(pills(&film), 1, "it stays while the knob is held");
        film.ui.dispatch(Event::MouseUp { pos: point(300., 60.) });
        film.point_at(300., 200.);
        film.rest();
        assert_eq!(pills(&film), 0);
    }

    #[test]
    fn bars_in_the_range_have_the_accent_colour() {
        let theme = Theme::light();
        let options = RangeOptions { bars: vec![1., 4., f32::NAN, 2., 3.], ..Default::default() };
        let film = Film::of(theme.range_slider((0.2, 0.8), &options, dollars, |_, _| {}));
        let bars = |color: organza::Color| {
            let bars = film.drawn(|i| i.color == color.pack_premul() && i.rect[1] + i.rect[3] == 56. && i.rect[3] > 4.);
            bars.iter().map(|i| i.rect[3]).collect::<Vec<_>>()
        };
        assert_eq!((bars(theme.accent), bars(theme.border)), (vec![56., 28.], vec![14., 42.]));
        assert_eq!(film.ui.layout_size(widget(&film.ui)).unwrap().h, 56. - 8. + 20.);
    }
}
