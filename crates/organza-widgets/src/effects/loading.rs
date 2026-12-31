//! A page that covers another one until it is ready, and then opens like a blind.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, Display};
use organza::{
    AccessValue, Color, Curve, El, Gradient, Lasting, Local, NodeId, Pose, Role, Slot, Timing, Ui, div, text,
};

use crate::callback::Callback;
use crate::value::Show;
use crate::{Theme, Value};

/// The tiles in a row and in a column of the sign, and their size.
const TILES: usize = 3;
const TILE: f32 = 18.;
/// How long a wave goes over the tiles.
const WAVE: Duration = Duration::from_millis(1700);
/// The slats of the blind.
const SLATS: usize = 9;
/// How long the blind takes to open, and the share of it in which the words go away first.
const OPEN: Timing = Timing::Ease { duration: Duration::from_millis(1150), curve: Curve::Linear };
const WORDS: f32 = 0.2;
/// How much of the rest of the time passes before the last slat starts.
const SPREAD: f32 = 0.45;

/// The share of the way at `t`, which starts and ends slowly. Both are from 0 to 1.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The turn of the slat `index` at the moment `t` of the opening, from 0 (closed) to 1 (seen from its edge).
fn opened(index: usize, t: f32) -> f32 {
    let t = (t - WORDS) / (1. - WORDS);
    let start = index as f32 / (SLATS - 1) as f32 * SPREAD;
    ease((t - start) / (1. - SPREAD))
}

/// The state of a loading screen.
struct Loading {
    value: Value<f32>,
    on_open: Callback<()>,
    /// Whether the blind is open, or opens just now.
    open: Cell<bool>,
    /// The colour of the blind, and of the light on its slats.
    cover: Cell<Color>,
    light: Cell<Color>,
    root: Slot,
    words: Slot,
    sign: Slot,
    number: Slot,
    bar: Slot,
    tiles: Vec<Slot>,
    slats: Vec<Slot>,
    /// Itself, for the animation.
    me: Weak<Loading>,
}

impl Loading {
    /// Turns the tiles to the moment `t` of a wave.
    fn wave(tiles: &[Slot], ui: &mut Ui, t: f32) {
        for (index, tile) in tiles.iter().enumerate() {
            let Some(tile) = tile.get() else { continue };
            let start = (index / TILES + index % TILES) as f32 * 0.11;
            let turn = ease((t - start) / 0.5) * 180.;
            // A square turned by half a turn looks as before, so the next wave begins where this one ends.
            let level = (index + index / TILES).is_multiple_of(2);
            ui.set_paint(tile, |p| {
                let (turn_x, turn_y) = if level { (turn, 0.) } else { (0., turn) };
                p.pose = if turn % 180. == 0. { Pose::FLAT } else { Pose { turn_x, turn_y, z: 0., eye: 160. } };
                p.opacity = 0.35 + 0.65 * turn.to_radians().sin();
            });
        }
    }

    /// Shows the moment `t` of the opening.
    fn at(&self, ui: &mut Ui, t: f32) {
        let set = |ui: &mut Ui, slot: &Slot, opacity: f32| {
            slot.get().into_iter().for_each(|id| ui.set_opacity(id, opacity));
        };
        set(ui, &self.words, 1. - ease(t / WORDS));
        if let Some(root) = self.root.get() {
            // One sheet as long as the blind is closed, so that no seam is seen.
            ui.set_bg(root, if t > WORDS { Color::TRANSPARENT } else { self.cover.get() });
        }
        for (index, slat) in self.slats.iter().enumerate() {
            let Some(id) = slat.get() else { continue };
            let open = opened(index, t);
            ui.set_paint(id, |p| {
                p.pose = if open == 0. { Pose::FLAT } else { Pose { turn_y: 90. * open, z: 60. * open, ..Pose::FLAT } };
                p.opacity = if t <= WORDS || open >= 1. { 0. } else { 1. - open.powi(6) };
                // The edge that comes nearer catches the light.
                let light = self.cover.get().lerp(self.light.get(), 0.4 * (open * std::f32::consts::PI).sin());
                let shaded = Gradient { angle: 90., from: light, to: self.cover.get() };
                p.gradient = (open > 0.).then_some(shaded);
            });
        }
    }

    /// Covers the page again, or opens the blind.
    fn turn(&self, ui: &mut Ui, root: NodeId, open: bool) {
        if self.open.replace(open) == open {
            return;
        }
        ui.stop_animation(root);
        if !open {
            self.at(ui, 0.);
            self.spin(ui);
            return ui.set_style(root, |s| s.display = Display::Flex);
        }
        // A view may have taken it away already.
        ui.set_style(root, |s| s.display = Display::Flex);
        let me = self.me.clone();
        ui.animate(root, OPEN, move |ui, root, t| {
            let Some(loading) = me.upgrade() else { return };
            loading.at(ui, t);
            if t == 1. {
                // As it was made, for the next time.
                loading.at(ui, 0.);
                loading.sign.get().into_iter().for_each(|sign| ui.stop_animation(sign));
                Loading::wave(&loading.tiles, ui, 0.);
                ui.set_style(root, |s| s.display = Display::None);
                loading.on_open.call(ui, ());
            }
        });
    }

    fn spin(&self, ui: &mut Ui) {
        let tiles = self.tiles.clone();
        if let Some(sign) = self.sign.get() {
            let wave = Timing::ease(WAVE, Curve::Linear);
            ui.animate_loop(sign, wave, move |ui, _, t| Loading::wave(&tiles, ui, t));
        }
    }
}

/// What the screen reader hears of a share.
fn heard(now: f32) -> AccessValue {
    AccessValue::Number { now, min: 0., max: 1. }
}

fn percent(share: f32) -> String {
    format!("{:.0} %", (share * 100.).floor())
}

impl Show<f32> for Loading {
    fn show(&self, ui: &mut Ui, share: f32) {
        let Some(root) = self.root.get() else { return };
        ui.set_access(root, |a| a.value = heard(share));
        self.number.get().into_iter().for_each(|id| ui.set_text(id, &percent(share)));
        self.bar.get().into_iter().for_each(|id| ui.set_style(id, |s| s.size.width = Dimension::Percent(share)));
        self.turn(ui, root, share >= 1.);
    }
}

impl Lasting for Loading {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_open.go_on(&next.on_open);
        self.cover.set(next.cover.get());
        self.light.set(next.light.get());
        self.value.go_on(ui, self, &next.value, false);
    }
}

impl Theme {
    /// A page that covers all of the element it is put in while the app gets
    /// ready: tiles that turn in waves, `label` under them, and how far it has
    /// come, from 0 to 1. At 1 the cover opens like a blind onto what is
    /// below it, which can be there all the time, and `on_open` is called when
    /// it has. Give it a [`Value`] and set that as the work goes on. Below 1 again it covers the page
    /// again. Add it as the last child of the page. For a part of a page use
    /// [`Theme::progress`] or [`Theme::spinner`]. With reduced motion the tiles rest and it opens at once.
    ///
    /// ```
    /// use organza::div;
    /// use organza_widgets::{Theme, Value};
    ///
    /// let done = Value::new(0.);
    /// let cover = Theme::dark().loading_screen("Opening your files", &done, |_| println!("open"));
    /// let page = div().size_full().relative().child(div()).child(cover);
    /// # let _ = page;
    /// ```
    pub fn loading_screen(
        &self,
        label: &str,
        share: impl Into<Value<f32>>,
        mut on_open: impl FnMut(&mut Ui) + 'static,
    ) -> El {
        let value = share.into().cleaned(|v| if v.is_nan() { 0. } else { v.clamp(0., 1.) });
        let share = value.get();
        let slots = |count: usize| (0..count).map(|_| Slot::default()).collect::<Vec<_>>();
        let loading = Rc::new_cyclic(|me| Loading {
            value,
            on_open: Callback::new(move |ui, ()| on_open(ui)),
            open: Cell::new(share >= 1.),
            cover: Cell::new(self.background),
            light: Cell::new(self.accent),
            root: Slot::default(),
            words: Slot::default(),
            sign: Slot::default(),
            number: Slot::default(),
            bar: Slot::default(),
            tiles: slots(TILES * TILES),
            slats: slots(SLATS),
            me: me.clone(),
        });
        loading.value.shown_by(&loading);
        let shared = Local::of(&loading);
        let blind = div().absolute().left(0.).top(0.).size_full().flex_row().children(
            loading.slats.iter().map(|slot| div().slot(slot).flex_1().h_full().bg(self.background).opacity(0.)),
        );
        let row = |tiles: &[Slot]| {
            let tile = |slot: &Slot| div().slot(slot).size(TILE).rounded(5.).bg(self.accent).opacity(0.35);
            div().flex_row().gap(7.).children(tiles.iter().map(tile).collect::<Vec<_>>())
        };
        let tiles = loading.tiles.clone();
        let sign = div()
            .slot(&loading.sign)
            .flex_col()
            .gap(7.)
            .children(loading.tiles.chunks(TILES).map(row).collect::<Vec<_>>());
        // One that is open from the start asks for no frames. It starts when it covers the page.
        let open = share >= 1.;
        let wave = Timing::ease(WAVE, Curve::Linear);
        let sign = if open { sign } else { sign.animate_loop(wave, move |ui, _, t| Loading::wave(&tiles, ui, t)) };
        let fill = div()
            .slot(&loading.bar)
            .h_full()
            .rounded_full()
            .bg(self.accent)
            .style(|s| s.size.width = Dimension::Percent(share));
        let words = div()
            .slot(&loading.words)
            .relative()
            .flex_col()
            .items_center()
            .child(sign)
            .child(text(label).pt(30.).text_size(self.text_size * 1.15).font_weight(600).text_color(self.text))
            .child(div().pt(16.).child(div().w(180.).h(3.).rounded_full().bg(self.border).child(fill)))
            .child(
                text(percent(share))
                    .slot(&loading.number)
                    .pt(10.)
                    .text_size(self.text_size * 0.86)
                    .tabular_numbers()
                    .text_color(self.muted),
            );
        div()
            .local(&shared)
            .slot(&loading.root)
            .role(Role::Progress)
            .access_label(label)
            .access_value(heard(share))
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(self.background)
            .style(|s| s.display = if open { Display::None } else { Display::Flex })
            .child(blind)
            .child(words)
            // A press on the cover is not one on the page. This also keeps the state as long as the node.
            .on_press(move |_, _, _| {
                _ = &shared;
                true
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::point;

    use super::*;
    use crate::test_support::*;

    fn cover(log: &Log<()>, share: &Value<f32>) -> Ui {
        let heard = log.clone();
        let cover = Theme::light().loading_screen("Files", share, move |_| heard.borrow_mut().push(()));
        ui_with(cover)
    }

    fn covers(ui: &Ui) -> bool {
        ui.style(widget(ui)).unwrap().display != Display::None
    }

    #[test]
    fn it_tells_how_far_it_is_and_opens_when_all_is_done() {
        let now = &mut Instant::now();
        let (log, share) = (Log::default(), Value::new(0.));
        let mut ui = cover(&log, &share);
        share.set(&mut ui, 0.425);
        ui.prepare();
        let bar = ui.access_tree().into_iter().find(|n| n.role == Role::Progress).unwrap();
        assert_eq!((bar.label.as_str(), bar.value), ("Files", heard(0.425)));
        run_on(&mut ui, now);
        assert!(covers(&ui) && log.borrow().is_empty() && ui.wants_frame(), "the tiles go on");
        share.set(&mut ui, 7.);
        assert_eq!(share.get(), 1.);
        run_on(&mut ui, now);
        assert_eq!((covers(&ui), log.borrow().len(), ui.wants_frame()), (false, 1, false));
        share.set(&mut ui, 0.);
        ui.prepare();
        assert!(covers(&ui), "for the next time");
        share.set(&mut ui, 1.);
        run_on(&mut ui, now);
        assert_eq!((covers(&ui), log.borrow().len()), (false, 2));
    }

    #[test]
    fn one_that_is_open_from_the_start_rests_until_it_covers_the_page() {
        let now = &mut Instant::now();
        let (log, share) = (Log::default(), Value::new(1.));
        let mut ui = cover(&log, &share);
        run_on(&mut ui, now);
        assert_eq!((covers(&ui), ui.wants_frame()), (false, false));
        share.set(&mut ui, 0.5);
        run_on(&mut ui, now);
        assert_eq!((covers(&ui), ui.wants_frame()), (true, true));
        share.set(&mut ui, 1.);
        run_on(&mut ui, now);
        assert_eq!((covers(&ui), ui.wants_frame(), log.borrow().len()), (false, false, 1));
    }

    #[test]
    fn the_page_below_hears_no_press_until_it_is_open() {
        let now = &mut Instant::now();
        let (log, share) = (Log::default(), Value::new(0.));
        let heard = log.clone();
        let below = div().size_full().on_click(move |_, _| heard.borrow_mut().push(()));
        let page = div().size_full().relative();
        let cover = Theme::light().loading_screen("Files", &share, |_| {});
        let mut ui = ui_with(page.child(below).child(cover));
        click(&mut ui, point(30., 30.));
        assert!(log.borrow().is_empty());
        share.set(&mut ui, 1.);
        run_on(&mut ui, now);
        click(&mut ui, point(30., 30.));
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn the_slats_open_one_after_another_and_all_are_open_at_the_end() {
        assert!((0..SLATS).all(|index| opened(index, WORDS) == 0. && opened(index, 1.) == 1.));
        assert!((1..SLATS).all(|index| opened(index, 0.6) <= opened(index - 1, 0.6)));
    }
}
