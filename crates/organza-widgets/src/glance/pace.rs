//! How much is used of something that has to last, and how much would be right by now: a bar and a ring.

use std::f32::consts::TAU;

use organza::{Canvas, Color, Corners, El, Rect, Role, canvas, point};

use super::dot;
use super::grip::{Gauge, Reach};
use crate::{Theme, Value};

/// The height of a bar, the width of its tick, the space beside the tick, and how far that stands out of the bar.
const BAR: f32 = 8.;
const TICK: f32 = 3.;
const GAP: f32 = 2.;
const RISE: f32 = 4.;
/// The width of the line round what is planned.
const OUTLINE: f32 = 2.;
/// The side of a ring, and the width of its band as a share of that.
const SIDE: f32 = 224.;
const BAND: f32 = 0.072;
/// The opacity of the lap that is full, under the one that runs over.
const LAP: f32 = 0.22;

/// A share of a limit, up to twice that.
const REACH: Reach = Reach { least: 0., most: 2., step: 0.05, stops: false };

/// What a [`Theme::pace_bar`] and a [`Theme::pace_ring`] show beside the value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaceOptions {
    /// The share that would be right by now, such as 0.5 in the middle of the month: a tick marks it.
    pub pace: Option<f32>,
    /// The share that is planned but not used yet, such as the bills to come: an outline after the fill.
    pub planned: f32,
    /// Another colour for the fill than the accent of the theme.
    pub color: Option<Color>,
}

/// The colours of a bar or a ring.
#[derive(Clone, Copy)]
struct Inks {
    track: Color,
    fill: Color,
    over: Color,
    behind: Color,
    tick: Color,
}

/// What is drawn: shares of a whole from 0, each with its colour and how much narrower it is, and the tick.
fn laps(value: f32, options: PaceOptions, inks: Inks) -> ([(f32, Color, f32); 4], Option<f32>) {
    if value > 1. {
        let none = (0., inks.over, 0.);
        return ([(1., inks.over.opacity(LAP), 0.), ((value - 1.).min(1.), inks.over, 0.), none, none], None);
    }
    let planned = if options.planned > 0. { (value + options.planned).min(1.) } else { 0. };
    let shown =
        [(1., inks.track, 0.), (planned, inks.fill, 0.), (planned, inks.behind, OUTLINE), (value, inks.fill, 0.)];
    (shown, options.pace.map(super::unit))
}

fn bar(c: &mut Canvas, value: f32, options: PaceOptions, inks: Inks) {
    let (wide, top) = (c.size.w, RISE);
    let high = c.size.h - 2. * RISE;
    let (laps, tick) = laps(value, options, inks);
    let tick = tick.map(|at| (at * wide).clamp(TICK / 2., (wide - TICK / 2.).max(TICK / 2.)));
    let hole = tick.map_or((wide, wide), |at| (at - TICK / 2. - GAP, at + TICK / 2. + GAP));
    for (share, color, inset) in laps {
        if share <= 0. {
            continue;
        }
        let (left, right) = (inset, (wide * share).max(high).min(wide) - inset);
        let round = high / 2. - inset;
        let mut piece = |from: f32, to: f32, starts: bool, ends: bool| {
            if to > from {
                let [l, r] = [starts, ends].map(|is_end| if is_end { round } else { 0. });
                let corners = Corners { tl: l, bl: l, tr: r, br: r };
                c.rounded_rect(Rect::new(from, top + inset, to - from, high - 2. * inset), corners, color);
            }
        };
        piece(left, right.min(hole.0), true, right <= hole.0);
        piece(left.max(hole.1), right, left >= hole.1, true);
    }
    if let Some(at) = tick {
        c.rounded_rect(Rect::new(at - TICK / 2., 0., TICK, c.size.h), Corners::all(TICK / 2.), inks.tick);
    }
}

fn ring(c: &mut Canvas, value: f32, options: PaceOptions, inks: Inks) {
    let side = c.size.w.min(c.size.h) - 2. * RISE;
    let width = side * BAND;
    let radius = (side - width) / 2.;
    if radius <= 0. {
        return;
    }
    let middle = point(c.size.w / 2., c.size.h / 2.);
    let out = |angle: f32, far: f32| point(middle.x + angle.sin() * far, middle.y - angle.cos() * far);
    let at = |angle: f32| out(angle, radius);
    let (laps, tick) = laps(value, options, inks);
    // What the tick takes of the circle, and what a round end does.
    let (tick, half) = (tick.map(|share| share * TAU), (TICK / 2. + GAP) / radius);
    let cap = width / 2. / radius;
    for (share, color, inset) in laps {
        if share <= 0. {
            continue;
        }
        let is_whole = share >= 1.;
        let mut to = if is_whole { TAU } else { (share * TAU - cap).max(0.001) };
        // Whether a round end at this angle does not touch the tick.
        let is_clear = |angle: f32| {
            tick.is_none_or(|tick| {
                let off = (angle - tick).rem_euclid(TAU);
                off.min(TAU - off) >= half + cap
            })
        };
        let ends = [0., to].map(|angle| !is_whole && is_clear(angle));
        if !is_whole && !ends[1] {
            to += cap;
        }
        let mut piece = |from: f32, to: f32| {
            if to > from {
                c.arc(middle, radius, from, to - from, width - 2. * inset, color);
            }
        };
        match tick {
            Some(tick) => {
                piece(0_f32.max(tick + half - TAU), to.min(tick - half));
                piece(tick + half, to.min(TAU + tick - half));
            }
            None => piece(0., to),
        }
        for angle in [0., to].into_iter().zip(ends).filter_map(|(angle, is_round)| is_round.then_some(angle)) {
            dot(c, at(angle), width / 2. - inset, color);
        }
    }
    if let Some(tick) = tick {
        let reach = width / 2. + RISE - TICK / 2.;
        c.line(out(tick, radius - reach), out(tick, radius + reach), TICK, inks.tick);
    }
}

impl Theme {
    fn pace(&self, value: Value<f32>, options: PaceOptions, draw: fn(&mut Canvas, f32, PaceOptions, Inks)) -> El {
        let inks = Inks {
            track: self.pressed,
            fill: options.color.unwrap_or(self.accent),
            over: self.danger,
            behind: self.surface,
            tick: self.text,
        };
        let gauge = Gauge::new(value, REACH, |_, _, _| None);
        let moving = gauge.moving.clone();
        gauge
            .el(Role::Progress, canvas(move |c: &mut Canvas| draw(c, moving.get().first() * REACH.most, options, inks)))
    }

    /// A bar that says how much of a limit is used, and whether that is too fast: `value` is the share of the limit, such
    /// as 0.7, and the tick of [`PaceOptions::pace`] is where it would be right by now. A fill past the tick is ahead of
    /// its time. Past 1 the bar turns pale in the danger colour, and a second lap shows by how much. Give it a [`Value`]
    /// and set that: the bar goes there. It is as wide as its parent. Give it an `access_label` with what it measures.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{PaceOptions, Theme};
    ///
    /// fn food(theme: &Theme) -> El {
    ///     // 299 of 520 are spent, half of the month is over, and 60 are to be paid yet.
    ///     let options = PaceOptions { pace: Some(0.5), planned: 60. / 520., ..Default::default() };
    ///     theme.pace_bar(299. / 520., options).access_label("Food")
    /// }
    /// ```
    pub fn pace_bar(&self, value: impl Into<Value<f32>>, options: PaceOptions) -> El {
        self.pace(value.into(), options, bar).w_full().h(BAR + 2. * RISE)
    }

    /// The same as [`Theme::pace_bar`] on a ring, for the one limit that a page is about. What you chain with `child`
    /// stands in its middle, such as what is left. It is 224 px wide; chain `size` for another.
    pub fn pace_ring(&self, value: impl Into<Value<f32>>, options: PaceOptions) -> El {
        self.pace(value.into(), options, ring).flex_col().items_center().justify_center().size(SIDE)
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, Color, Role, Ui, div, rgb};

    use super::PaceOptions;
    use crate::test_support::*;
    use crate::{Theme, Value};

    /// What is used, in a colour that nothing else here has.
    const USED: Color = rgb(0x3366cc);

    /// The left and the right edges of the boxes in `color`, from the left.
    fn pieces(ui: &Ui, color: Color) -> Vec<(f32, f32)> {
        let all = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l)).flat_map(|l| ui.layer_instances(l).0);
        let mut found: Vec<_> =
            all.filter(|i| i.color == color.pack_premul()).map(|i| (i.rect[0], i.rect[0] + i.rect[2])).collect();
        found.sort_by(|a, b| a.partial_cmp(b).unwrap());
        found
    }

    fn bar(value: &Value<f32>, options: PaceOptions) -> Ui {
        ui_with(div().w(200.).child(Theme::light().pace_bar(value, options).access_label("Food")))
    }

    #[test]
    fn the_tick_cuts_the_bar_where_it_would_be_right_by_now() {
        let theme = Theme::light();
        let ui = bar(&Value::new(0.75), PaceOptions { pace: Some(0.5), color: Some(USED), ..Default::default() });
        assert_eq!(pieces(&ui, USED), [(0., 96.5), (103.5, 150.)]);
        assert_eq!(pieces(&ui, theme.pressed), [(0., 96.5), (103.5, 200.)]);
        assert_eq!(pieces(&ui, theme.text), [(98.5, 101.5)]);
        let ui = bar(&Value::new(0.25), PaceOptions { pace: Some(0.5), color: Some(USED), ..Default::default() });
        assert_eq!(pieces(&ui, USED), [(0., 50.)]);
        for (at, edge) in [(0., 0.), (1., 197.), (f32::NAN, 0.), (7., 197.)] {
            let ui = bar(&Value::new(0.5), PaceOptions { pace: Some(at), color: Some(USED), ..Default::default() });
            assert_eq!(pieces(&ui, theme.text), [(edge, edge + 3.)], "at {at} it is whole and within the bar");
        }
    }

    #[test]
    fn past_the_limit_a_second_lap_shows_by_how_much_without_a_tick() {
        let (theme, value) = (Theme::light(), Value::new(1.));
        let mut ui = bar(&value, PaceOptions { pace: Some(0.5), planned: 0.2, color: Some(USED) });
        assert!(pieces(&ui, theme.danger).is_empty(), "all of it is not too much yet");
        for (to, wide) in [(1.25, 50.), (2., 200.), (9., 200.)] {
            value.set(&mut ui, to);
            settle(&mut ui);
            assert_eq!(pieces(&ui, theme.danger), [(0., wide)], "set to {to}");
            assert!(pieces(&ui, theme.text).is_empty() && pieces(&ui, USED).is_empty());
        }
    }

    #[test]
    fn what_is_planned_follows_what_is_used_and_ends_at_the_limit() {
        let planned = |planned| PaceOptions { planned, color: Some(USED), ..Default::default() };
        assert_eq!(pieces(&bar(&Value::new(0.5), planned(0.25)), USED), [(0., 100.), (0., 150.)]);
        assert_eq!(pieces(&bar(&Value::new(0.5), planned(3.)), USED), [(0., 100.), (0., 200.)]);
        assert_eq!(pieces(&bar(&Value::new(0.5), planned(-1.)), USED), [(0., 100.)]);
    }

    #[test]
    fn a_screen_reader_hears_the_share_and_nothing_moves_at_rest() {
        let options = PaceOptions { pace: Some(0.5), planned: 0.1, color: Some(USED) };
        for (value, heard) in [(0.25, 0.25), (1.5, 1.5), (f32::NAN, 0.), (-3., 0.)] {
            for el in [Theme::light().pace_bar(value, options), Theme::light().pace_ring(value, options)] {
                let ui = ui_with(el.access_label("Food"));
                let node = &ui.access_tree()[0];
                assert_eq!((node.role, node.label.as_str()), (Role::Progress, "Food"));
                assert_eq!(node.value, AccessValue::Number { now: heard, min: 0., max: 2. });
                assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
            }
        }
    }
}
