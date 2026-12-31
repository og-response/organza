//! A change of the whole page that spreads over it in a circle, such as from a light theme to a dark one, and the button
//! that does so.

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::Duration;

use organza::{
    AccessValue, Canvas, Color, Curve, El, Hole, Image, NodeId, Overlay, Point, Role, Slot, Timing, Ui, canvas, img,
    point,
};

use crate::button::ICON;
use crate::toggle::Toggle;
use crate::{Theme, Value};

/// How long the circle grows until it has reached the farthest corner.
const GROWS: Duration = Duration::from_millis(600);
/// The width of the lines of the sun and of the moon.
const STROKE: f32 = 1.6;

/// Runs `change`, which gives the page another look, and shows the new page in a circle that grows from the middle of
/// `from` over the old one: for a switch from light to dark, or to another theme. The page is new at once and takes
/// clicks and keys. Only what is seen of it lags behind, for 0.6 seconds.
///
/// `change` runs after the next frame, which gives the picture of the old page. It runs at once, and no circle grows,
/// with reduced motion, and in a browser, on iOS and on Android, which take no picture of a page. [`Theme::dark_switch`]
/// is a button that does all this.
///
/// ```
/// use organza::El;
/// use organza_widgets::{Theme, Value, theme_wave};
///
/// // `look` is what the page is drawn with.
/// fn looks(theme: &Theme, look: &Value<usize>) -> El {
///     let look = look.clone();
///     theme.button("Sepia").on_click(move |ui, button| {
///         let look = look.clone();
///         theme_wave(ui, button, move |ui| look.set(ui, 2));
///     })
/// }
/// ```
pub fn theme_wave(ui: &mut Ui, from: NodeId, change: impl FnOnce(&mut Ui) + 'static) {
    let has_pictures = !cfg!(any(target_family = "wasm", target_os = "ios", target_os = "android"));
    if !has_pictures || ui.reduced_motion() {
        return change(ui);
    }
    let view = ui.viewport();
    let from = ui.drawn_bounds(from).map_or(point(view.w * 0.5, view.h * 0.5), |b| b.center());
    ui.take_picture(move |ui, picture| {
        change(ui);
        if let Ok(old) = picture {
            grow(ui, old, from);
        }
    });
}

/// Lays the picture of the old page over the new one, with a hole around `from` that grows until nothing is left.
fn grow(ui: &mut Ui, old: Image, from: Point) {
    // The picture has what an earlier wave has left over the page.
    for id in ui.overlays() {
        if is_wave(ui, id) {
            end(ui, id);
        }
    }
    let view = ui.viewport();
    let far = from.x.max(view.w - from.x).hypot(from.y.max(view.h - from.y)) + 1.;
    let picture = ui.add_image(old);
    let page = img(picture).absolute().left(0.).top(0.).w(view.w).h(view.h).ignore_pointer();
    let page = ui.open_overlay(page, Overlay::default());
    let hole = move |ui: &mut Ui, id: NodeId, radius: f32| {
        ui.set_paint(id, |p| {
            if let Some(image) = &mut p.image {
                image.hole = Some(Hole { centre: from, radius });
            }
        });
    };
    hole(ui, page, 0.);
    ui.animate_own(
        page,
        Timing::ease(GROWS, Curve::InOut),
        move |ui, id, t| {
            if t < 1. { hole(ui, id, far * t) } else { end(ui, id) }
        },
    );
}

/// Whether the overlay is the old page of a wave.
fn is_wave(ui: &Ui, id: NodeId) -> bool {
    ui.paint(id).and_then(|p| p.image).is_some_and(|image| image.hole.is_some())
}

fn end(ui: &mut Ui, id: NodeId) {
    let picture = ui.paint(id).and_then(|p| p.image);
    ui.close_overlay(id);
    if let Some(picture) = picture {
        ui.remove_image(picture.id);
    }
}

impl Theme {
    /// A button that switches the page between light and dark: a sun while it is light and a moon while it is dark. A
    /// click, Enter or Space flips `is_dark` and calls `on_change` with it, which draws the page in the other theme, and
    /// the new page spreads from the button in a circle, as [`theme_wave`] says. A screen reader reads it as a switch
    /// called `name`, such as "Dark theme".
    ///
    /// ```
    /// use organza::{View, div};
    /// use organza_widgets::Theme;
    ///
    /// // A page that is drawn anew in the theme that its state asks for.
    /// let page = View::new(false, |&is_dark, view| {
    ///     let theme = if is_dark { Theme::dark() } else { Theme::light() };
    ///     let switch = theme.dark_switch("Dark theme", is_dark, view.on_value(|state, is_dark| *state = is_dark));
    ///     div().size_full().bg(theme.background).child(switch)
    /// });
    /// ```
    pub fn dark_switch(
        &self,
        name: &str,
        is_dark: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let is_dark = is_dark.into();
        let shown = is_dark.get();
        let ink = self.text;
        let (sky, night) = (Slot::default(), Rc::new(Cell::new(shown)));
        let draw = {
            let (sky, night) = (sky.clone(), night.clone());
            move |ui: &mut Ui, is_dark: bool, _: bool| {
                night.set(is_dark);
                sky.get().into_iter().for_each(|id| ui.repaint(id));
            }
        };
        let toggle = Toggle::new(self, is_dark, draw, on_change);
        self.pressable(Color::TRANSPARENT, self.hover, self.pressed, Color::TRANSPARENT)
            .local(&toggle)
            .slot(&toggle.get().root)
            .role(Role::Switch)
            .access_label(name)
            .access_value(AccessValue::Toggled(shown))
            .flex_shrink_0()
            .size(self.control_height())
            .child(canvas(move |c: &mut Canvas| paint_sky(c, night.get(), ink)).size(ICON).slot(&sky))
            .on_click(move |ui, button| {
                let toggle = toggle.get();
                theme_wave(ui, button, move |ui| toggle.flip(ui));
            })
    }
}

/// A sun with eight rays, or a moon, that fills the canvas.
fn paint_sky(c: &mut Canvas, is_dark: bool, ink: Color) {
    let side = c.size.w.min(c.size.h);
    let middle = point(c.size.w * 0.5, c.size.h * 0.5);
    let on = |from: Point, radius: f32, angle: f32| point(from.x + radius * angle.sin(), from.y - radius * angle.cos());
    if !is_dark {
        c.arc(middle, side * 0.21, 0., TAU, STROKE, ink);
        for ray in 0..8 {
            let angle = ray as f32 * TAU / 8.;
            c.line(on(middle, side * 0.36, angle), on(middle, side * 0.45, angle), STROKE, ink);
        }
        return;
    }
    // The outer edge goes round from horn to horn, and the inner one, of a smaller circle, back.
    let radius = side * 0.42;
    let (from, to) = (0.12 * TAU - 0.02, TAU * 0.88 + 0.02);
    let tilt = PI / 4.;
    let horns = [on(middle, radius, from + tilt), on(middle, radius, to + tilt)];
    const PARTS: usize = 24;
    let outer = (0..=PARTS).map(|i| on(middle, radius, tilt + from + (to - from) * i as f32 / PARTS as f32));
    let between = point((horns[0].x + horns[1].x) * 0.5, (horns[0].y + horns[1].y) * 0.5);
    let half = (horns[0].x - horns[1].x).hypot(horns[0].y - horns[1].y) * 0.5;
    let inner = (0..=PARTS).map(|i| on(between, half, tilt - PI * 0.5 - PI * i as f32 / PARTS as f32));
    let edge: Vec<Point> = outer.chain(inner).collect();
    c.polyline(&edge, STROKE, ink);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use organza::{Slot, div};

    use super::*;
    use crate::test_support::*;

    /// Gives the page the picture that it waits for, as a window does after its frame.
    fn give_picture(film: &mut Film) {
        assert!(film.ui.wants_picture());
        let view = film.ui.viewport();
        let (w, h) = (view.w as usize, view.h as usize);
        film.ui.answer_pictures::<String>((w, h), Ok(vec![255; w * h * 4]));
    }

    /// The old page that lies over the new one, and the hole in it.
    fn wave(ui: &Ui) -> Option<(NodeId, Hole)> {
        let waves: Vec<_> = ui.overlays().into_iter().filter_map(|id| Some((id, ui.paint(id)?.image?.hole?))).collect();
        assert!(waves.len() < 2, "one wave at a time");
        waves.first().copied()
    }

    fn a_button(slot: &Slot) -> El {
        div().size_full().child(div().slot(slot).absolute().left(40.).top(20.).w(60.).h(20.))
    }

    #[test]
    fn the_page_changes_with_its_picture_and_the_hole_grows_from_the_button_to_every_corner() {
        let (slot, changes) = (Slot::default(), Rc::new(Cell::new(0)));
        let mut film = Film::of(a_button(&slot));
        let counts = changes.clone();
        theme_wave(&mut film.ui, slot.get().unwrap(), move |_| counts.set(counts.get() + 1));
        assert_eq!(changes.get(), 0, "the old page has to be drawn once more");
        give_picture(&mut film);
        assert_eq!(changes.get(), 1);
        let (page, first) = wave(&film.ui).unwrap();
        assert_eq!((first.centre, first.radius), (point(70., 30.), 0.));
        let picture = film.ui.paint(page).unwrap().image.unwrap().id;
        let mut last = 0.;
        let mut frames = 0;
        while let Some((_, hole)) = wave(&film.ui) {
            assert!(hole.radius >= last, "it only grows");
            last = hole.radius;
            film.go(0.);
            frames += 1;
            assert!(frames < 60, "it ends");
        }
        let view = film.ui.viewport();
        let far = (view.w - 70.).hypot(view.h - 30.);
        assert!(last > far * 0.95 && frames > 30, "{last} of {far} in {frames}");
        assert!(film.ui.image(picture).is_none(), "the picture is given back");
        assert_eq!(film.rest(), 0);
    }

    #[test]
    fn a_click_reaches_the_new_page_while_the_old_one_is_still_seen() {
        let clicks = Rc::new(Cell::new(0));
        let (slot, counts) = (Slot::default(), clicks.clone());
        let page = div().size_full().child(a_button(&slot)).on_click(move |_, _| counts.set(counts.get() + 1));
        let mut film = Film::of(page);
        theme_wave(&mut film.ui, slot.get().unwrap(), |_| {});
        give_picture(&mut film);
        film.go(0.1);
        assert!(wave(&film.ui).is_some());
        let view = film.ui.viewport();
        click(&mut film.ui, point(view.w - 5., view.h - 5.));
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn without_motion_or_without_a_picture_the_page_changes_with_no_wave() {
        for reduced in [true, false] {
            let (slot, changes) = (Slot::default(), Rc::new(Cell::new(0)));
            let mut film = Film::with_motion(a_button(&slot), reduced);
            let counts = changes.clone();
            theme_wave(&mut film.ui, slot.get().unwrap(), move |_| counts.set(counts.get() + 1));
            assert_eq!(changes.get(), i32::from(reduced));
            if !reduced {
                film.ui.answer_pictures((0, 0), Err("no GPU"));
            }
            assert_eq!(changes.get(), 1);
            assert!(wave(&film.ui).is_none() && !film.ui.wants_picture());
        }
    }

    #[test]
    fn a_wave_takes_the_place_of_the_one_before() {
        let slot = Slot::default();
        let mut film = Film::of(a_button(&slot));
        theme_wave(&mut film.ui, slot.get().unwrap(), |_| {});
        give_picture(&mut film);
        film.go(0.2);
        let (first, _) = wave(&film.ui).unwrap();
        let picture = film.ui.paint(first).unwrap().image.unwrap().id;
        theme_wave(&mut film.ui, slot.get().unwrap(), |_| {});
        give_picture(&mut film);
        let (second, hole) = wave(&film.ui).unwrap();
        assert!(second != first && hole.radius == 0. && film.ui.image(picture).is_none());
        film.go(1.);
        assert!(wave(&film.ui).is_none());
    }

    #[test]
    fn the_switch_says_what_it_is_and_flips_once_for_each_click() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let theme = Theme::light();
        let is_dark = Value::new(false);
        let mut film = Film::of(theme.dark_switch("Dark theme", &is_dark, logging(&heard)));
        let switch = widget(&film.ui);
        let drawn = |film: &Film| film.drawn(|i| i.rect[2] > 0.).len();
        let sun = drawn(&film);
        let said = |ui: &Ui| {
            let tree = ui.access_tree();
            let node = tree.iter().find(|n| n.label == "Dark theme").unwrap();
            (node.role, node.value.clone())
        };
        assert_eq!(said(&film.ui), (Role::Switch, AccessValue::Toggled(false)));
        click_on(&mut film.ui, switch);
        assert!(!is_dark.get(), "not before its picture is taken");
        give_picture(&mut film);
        assert_eq!((is_dark.get(), heard.take()), (true, vec![true]));
        assert_eq!(said(&film.ui), (Role::Switch, AccessValue::Toggled(true)));
        film.go(1.);
        assert_ne!(drawn(&film), sun, "a moon");

        // Two clicks before the picture is taken.
        click_on(&mut film.ui, switch);
        click_on(&mut film.ui, switch);
        give_picture(&mut film);
        assert_eq!((is_dark.get(), heard.take()), (true, vec![false, true]));
        film.go(1.);
        is_dark.set(&mut film.ui, false);
        film.go(0.1);
        assert_eq!((said(&film.ui).1, drawn(&film)), (AccessValue::Toggled(false), sun));
        assert!(heard.borrow().is_empty() && !film.ui.wants_picture(), "set by the app");
        assert_eq!(film.rest(), 0);
    }
}
