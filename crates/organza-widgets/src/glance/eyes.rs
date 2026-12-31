//! Two eyes that look at the pointer.

use std::rc::Rc;

use organza::{Canvas, Color, Corners, El, Lasting, Local, Point, Rect, Slot, Ui, canvas, point};

use super::dot;
use super::moving::{FOLLOW, Moving};
use crate::Theme;
use crate::kept::Made;

/// The size of both eyes, the space between them, and the radius of a pupil and of the light in it.
const WIDTH: f32 = 52.;
const HEIGHT: f32 = 24.;
const GAP: f32 = 4.;
const PUPIL: f32 = 5.;
const LIGHT: f32 = 1.6;
/// How far away the pointer is when the eyes look as far to a side as they can.
const FAR: f32 = 90.;

/// Two eyes that look where the pointer is, for a greeting, a field with a password or a page where nothing was found.
/// Make them with [`Theme::eyes`] and put [`Eyes::el`] on the page. They see only what you show them: call [`Eyes::look`]
/// from the `on_move` of what they watch, such as the whole page. A clone is the same pair.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::Theme;
///
/// let theme = Theme::light();
/// let eyes = theme.eyes();
/// let hello = theme.primary_button("Say hello").gap(10.).child(eyes.el()).on_click({
///     let eyes = eyes.clone();
///     move |ui, _| eyes.blink(ui)
/// });
/// let page = div().size_full().child(hello).on_move(move |ui, _, _| eyes.look(ui));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// ui.prepare();
/// ```
#[derive(Clone)]
pub struct Eyes {
    node: Slot,
    gaze: Local<Rc<Gaze>>,
    white: Color,
    pupil: Color,
}

/// What a pair of eyes does now.
struct Gaze {
    /// Where they look, from -1 to 1 across and down, and how far they are open, from 0 to 1.
    moving: Rc<Moving>,
    made: Made,
}

impl Lasting for Gaze {
    /// A pair that a view makes anew each time goes on. One that the app keeps looks for itself.
    fn fits(&self, next: &Self) -> bool {
        std::ptr::eq(self, next) || self.made.is_before(&next.made)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

/// Open eyes that look ahead.
const AHEAD: [f32; 3] = [0., 0., 1.];

/// Where eyes in the middle of `eyes` look, for a pointer at `p`.
fn towards(eyes: Rect, p: Point) -> Point {
    let (x, y) = (p.x - eyes.x - eyes.w / 2., p.y - eyes.y - eyes.h / 2.);
    let far = x.hypot(y);
    let share = (far / FAR).min(1.) / far.max(1e-3);
    point(x * share, y * share)
}

impl Theme {
    /// Two eyes that look at the pointer. They are drawn to lie on the accent colour, as in a
    /// [`Theme::primary_button`]. See [`Eyes`].
    pub fn eyes(&self) -> Eyes {
        let gaze = Rc::new(Gaze { moving: Rc::new(Moving::at(AHEAD.to_vec())), made: Made::now() });
        Eyes { node: Slot::default(), gaze: Local::of(&gaze), white: self.on_accent, pupil: self.accent }
    }
}

impl Eyes {
    /// The eyes for the page, 52 by 24 px. They have one place there, and a screen reader does not mention them.
    pub fn el(&self) -> El {
        self.gaze.get().made.note_drawn();
        let (gaze, white, pupil) = (self.gaze.clone(), self.white, self.pupil);
        let face = canvas(move |c: &mut Canvas| {
            let &[x, y, open] = &*gaze.get().moving.now() else { return };
            let (wide, high) = ((c.size.w - GAP) / 2., (c.size.h * open).max(2.));
            for left in [0., wide + GAP] {
                let eye = Rect::new(left, (c.size.h - high) / 2., wide, high);
                c.rounded_rect(eye, Corners::all(wide.min(high) / 2.), white);
                let radius = PUPIL.min(high / 2. - 1.);
                if radius > 0. {
                    let room = point(wide / 2. - PUPIL - 2.5, (high / 2. - radius - 2.5).max(0.));
                    let at = point(left + wide / 2. + x * room.x, c.size.h / 2. + y * room.y);
                    dot(c, at, radius, pupil);
                    dot(c, point(at.x + radius * 0.35, at.y - radius * 0.35), LIGHT.min(radius / 2.), white);
                }
            }
        });
        face.local(&self.gaze).slot(&self.node).access_hidden().flex_shrink_0().w(WIDTH).h(HEIGHT)
    }

    /// Has them look at the pointer, or ahead when it is not over the window.
    pub fn look(&self, ui: &mut Ui) {
        let Some(node) = self.node.get() else { return };
        let Some(eyes) = ui.drawn_bounds(node) else { return };
        let to = ui.pointer().map_or(point(0., 0.), |p| towards(eyes, p));
        self.gaze.get().moving.go(ui, &self.node, vec![to.x, to.y, 1.], FOLLOW);
    }

    /// Has them blink once.
    pub fn blink(&self, ui: &mut Ui) {
        let gaze = self.gaze.get();
        let moving = &gaze.moving;
        let now = moving.now();
        // They are shut at once and open again.
        moving.put(vec![now[0], now[1], 0.]);
        moving.go(ui, &self.node, vec![now[0], now[1], 1.], FOLLOW * 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_look_towards_the_pointer_and_no_further_than_they_can() {
        let eyes = Rect::new(10., 10., 20., 10.);
        assert_eq!(towards(eyes, point(20., 15.)), point(0., 0.));
        assert_eq!(towards(eyes, point(20. + 5. * FAR, 15.)), point(1., 0.));
        let near = towards(eyes, point(20., 15. - FAR / 2.));
        assert!((near.y + 0.5).abs() < 1e-5 && near.x == 0., "{near:?}");
    }
}
