//! A rating: a row of stars, of which the user fills as many as the thing is worth.

use std::cell::Cell;
use std::rc::Rc;

use organza::{AccessValue, Canvas, Color, Cursor, El, Key, Lasting, Local, Point, Role, Slot, Ui, canvas, div, point};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The side of a star, and of the box around it that takes the press. The boxes touch.
const STAR: f32 = 20.;
const BOX: f32 = 26.;
/// How far the notches of a star are from its centre, as a share of its points.
const NOTCH: f32 = 0.45;

struct Rating {
    theme: Given<Theme>,
    most: Given<usize>,
    stars: Given<Vec<Slot>>,
    value: Value<usize>,
    /// The star under the pointer, which shows what a press would give.
    pointed: Cell<Option<usize>>,
    root: Slot,
    on_change: Callback<usize>,
}

impl Rating {
    /// The value, within the stars that there are.
    fn now(&self) -> usize {
        self.value.get().min(*self.most.get())
    }

    /// The colour of the star `index` now.
    fn ink(&self, index: usize) -> Color {
        let filled = self.pointed.get().map_or(self.now(), |star| star + 1);
        let theme = self.theme.get();
        if index < filled { theme.accent } else { theme.border }
    }

    fn draw(&self, ui: &mut Ui) {
        self.stars.get().iter().filter_map(Slot::get).for_each(|star| ui.repaint(star));
    }

    /// Takes `value` for the user.
    fn take(&self, ui: &mut Ui, value: usize) {
        if self.value.put(value) {
            self.show(ui, value);
            self.value.tell(ui, &self.on_change, value);
        }
    }

    fn press(&self, ui: &mut Ui, star: usize) {
        // The stars show the answer, and not what the next press would give.
        self.pointed.set(None);
        self.draw(ui);
        self.take(ui, if self.now() == star + 1 { 0 } else { star + 1 });
    }

    fn point(&self, ui: &mut Ui, star: usize, entered: bool) {
        if entered {
            self.pointed.set(Some(star));
        } else if self.pointed.get() == Some(star) {
            self.pointed.set(None);
        }
        self.draw(ui);
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        let (now, most) = (self.now(), *self.most.get());
        let to = match key.name.as_str() {
            "left" | "down" => now.saturating_sub(1),
            "right" | "up" => (now + 1).min(most),
            "home" => 0,
            "end" => most,
            digit => match digit.parse() {
                Ok(value) if value <= most => value,
                _ => return false,
            },
        };
        self.take(ui, to);
        true
    }
}

impl Lasting for Rating {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.stars.take(&next.stars);
        let most = self.most.go_on(&next.most);
        let anew = self.theme.go_on(&next.theme) || most;
        self.value.go_on(ui, self, &next.value, false);
        if anew {
            self.show(ui, self.value.get());
        }
    }
}

impl Show<usize> for Rating {
    fn show(&self, ui: &mut Ui, _: usize) {
        self.draw(ui);
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = heard(self.now(), *self.most.get()));
        }
    }
}

/// What a screen reader hears of `now` stars of `most`.
fn heard(now: usize, most: usize) -> AccessValue {
    AccessValue::Number { now: now as f32, min: 0., max: most as f32 }
}

/// A star with five points, as large as the canvas.
fn star(c: &mut Canvas, color: Color) {
    let round = c.size.w.min(c.size.h) / 2.;
    // The halves meet beside the middle, where no centre of a pixel is. One on their edge may belong to neither.
    let centre = point(c.size.w / 2. + 0.01, c.size.h / 2.);
    // Ten corners from the top to the right, a point and a notch in turn.
    let corner = |at: usize, side: f32| {
        let (sin, cos) = (at as f32 * std::f32::consts::PI / 5.).sin_cos();
        let far = if at.is_multiple_of(2) { round } else { round * NOTCH };
        point(centre.x + side * sin * far, centre.y - cos * far)
    };
    // The place on the line from `a` to `b` at `x`.
    let on = |a: Point, b: Point, x: f32| point(x, a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x));
    // Each half is cut at upright lines, where the parts meet without a seam and lie nowhere over each other.
    for side in [1., -1.] {
        let [top, upper, right, lower, foot, bottom] = std::array::from_fn(|at| corner(at, side));
        let (under_upper, over_lower, under_lower) =
            (on(bottom, foot, upper.x), on(upper, right, lower.x), on(bottom, foot, lower.x));
        c.quad([top, upper, under_upper, bottom], color);
        c.quad([upper, over_lower, under_lower, under_upper], color);
        c.triangle(over_lower, right, lower, color);
        c.triangle(lower, foot, under_lower, color);
    }
}

impl Theme {
    /// A row of `most` stars, of which the first `value` are filled. A press on
    /// a star fills it and those before it, and a press on the last filled one
    /// empties them all. The stars up to the pointer show what a press would
    /// give. The arrow keys step the value, Home and End go to its ends, and a
    /// digit sets it. Each change calls `on_change` with the number of stars. A
    /// screen reader takes it for a slider: give it an `access_label` with what
    /// is rated. A `value` over `most` fills them all. Give it a [`Value`] to
    /// read and set it from outside.
    pub fn rating(
        &self,
        value: impl Into<Value<usize>>,
        most: usize,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let rating = Rc::new(Rating {
            theme: Given::new(self.clone()),
            most: Given::new(most),
            stars: Given::new((0..most).map(|_| Slot::default()).collect()),
            value: value.into(),
            pointed: Cell::new(None),
            root: Slot::default(),
            on_change: Callback::new(on_change),
        });
        rating.value.shown_by(&rating);
        let (now, stars) = (rating.now(), rating.stars.get());
        let rating = Local::of(&rating);
        let row = stars.iter().enumerate().map(|(index, slot)| {
            let (ink, press, hover) = (rating.clone(), rating.clone(), rating.clone());
            let mark = canvas(move |c: &mut Canvas| star(c, ink.get().ink(index))).slot(slot).size(STAR);
            div()
                .access_hidden()
                .size(BOX)
                .flex()
                .items_center()
                .justify_center()
                .child(mark)
                .on_hover(move |ui, _, entered| hover.get().point(ui, index, entered))
                .on_click(move |ui, _| press.get().press(ui, index))
        });
        let keys = rating.clone();
        div()
            .local(&rating)
            .slot(&rating.get().root)
            .role(Role::Slider)
            .access_value(heard(now, most))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .flex_shrink_0()
            .rounded(self.radius)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .children(row)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}

#[cfg(test)]
mod tests {
    use organza::{Color, NodeId, Role, Ui, View, div, point};

    use super::heard;
    use crate::test_support::*;
    use crate::{Theme, Value};

    /// How many stars are filled, from the first on.
    fn filled(ui: &Ui, theme: &Theme) -> usize {
        let ink = |color: Color| {
            let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
            layers.flat_map(|l| ui.layer_instances(l).0.iter()).filter(|i| i.color == color.pack_premul()).count()
        };
        let parts = ink(theme.accent) + ink(theme.border);
        ink(theme.accent) * ui.children(widget(ui)).len() / parts
    }

    fn star(ui: &Ui, index: usize) -> NodeId {
        child(ui, widget(ui), index)
    }

    #[test]
    fn a_press_fills_the_stars_up_to_it_and_one_on_the_last_filled_one_empties_them() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut ui = ui_with(theme.rating(1, 5, logging(&log)));
        assert_eq!(filled(&ui, &theme), 1);
        let third = star(&ui, 2);
        click_on(&mut ui, third);
        assert_eq!(filled(&ui, &theme), 3);
        click_on(&mut ui, third);
        assert_eq!(filled(&ui, &theme), 0);
        assert_eq!(*log.borrow(), [3, 0]);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn the_stars_up_to_the_pointer_show_what_a_press_gives_until_it_leaves() {
        let theme = Theme::light();
        let mut ui = ui_with(div().flex_row().child(theme.rating(2, 5, |_, _| {})));
        let stars = child(&ui, widget(&ui), 0);
        let shown = |ui: &Ui| {
            let ink = theme.accent.pack_premul();
            ui.layer_instances(0).0.iter().filter(|i| i.color == ink).count() / 8
        };
        let fourth = centre(&ui, child(&ui, stars, 3));
        move_to(&mut ui, fourth);
        assert_eq!(shown(&ui), 4);
        move_to(&mut ui, point(390., 290.));
        assert_eq!(shown(&ui), 2);
    }

    #[test]
    fn the_keys_step_it_within_its_ends_and_a_screen_reader_hears_a_slider() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().rating(4, 5, logging(&log)).access_label("Taste"));
        tab(&mut ui);
        for name in ["right", "up", "left", "home", "down", "end", "3"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert!(!key(&mut ui, "6"), "there is no sixth star");
        assert_eq!(*log.borrow(), [5, 4, 0, 5, 3]);
        let tree = ui.access_tree();
        assert_eq!(tree.len(), 1, "the stars are not read one by one");
        assert_eq!((tree[0].role, tree[0].label.as_str(), tree[0].value.clone()), (Role::Slider, "Taste", heard(3, 5)));
        assert!(ui.access_adjust(tree[0].id, true));
        assert_eq!(ui.access_tree()[0].value, heard(4, 5));
    }

    #[test]
    fn more_than_there_are_fills_them_all_and_steps_down_from_there() {
        let (theme, stars) = (Theme::light(), Value::new(9));
        let mut ui = ui_with(theme.rating(&stars, 5, |_, _| {}));
        assert_eq!(filled(&ui, &theme), 5);
        tab(&mut ui);
        key(&mut ui, "left");
        assert_eq!((filled(&ui, &theme), stars.get()), (4, 4));
        stars.set(&mut ui, 1);
        ui.prepare();
        assert_eq!(filled(&ui, &theme), 1);
    }

    #[test]
    fn the_parts_of_a_star_do_not_lie_over_each_other() {
        // A star that is dimmed would show it. The area of the parts is that of the star then.
        let ui = ui_with(Theme::light().rating(1, 1, |_, _| {}));
        let parts = ui.layer_instances(0).0;
        let area: f32 = parts
            .iter()
            .filter(|i| i.color == Theme::light().accent.pack_premul())
            .map(|i| {
                let [a, b, c, d] =
                    [[i.rect[0], i.rect[1]], [i.rect[2], i.rect[3]], [i.data[0], i.data[1]], [i.data[2], i.data[3]]];
                let cross = |p: [f32; 2], q: [f32; 2]| p[0] * q[1] - q[0] * p[1];
                ((cross(a, b) + cross(b, c) + cross(c, d) + cross(d, a)) / 2.).abs()
            })
            .sum();
        let round = super::STAR / 2.;
        // Ten triangles between the centre, a point and a notch.
        let wanted = 5. * round * round * super::NOTCH * (std::f32::consts::PI / 5.).sin();
        // The upright edges that they share stand up to 1/16 px beside, for the renderers.
        assert!((area - wanted).abs() < 0.6, "{area} for {wanted}");
    }

    #[test]
    fn a_view_with_more_stars_goes_on_with_what_the_user_chose() {
        let draw = |most: &usize, _: &View<usize>| div().child(Theme::light().rating(1, *most, |_, _| {}));
        let view = View::new(3, draw);
        let mut ui = ui_with(view.el());
        let stars = child(&ui, widget(&ui), 0);
        let third = child(&ui, stars, 2);
        click_on(&mut ui, third);
        view.update(&mut ui, |most| *most = 5);
        ui.prepare();
        assert_eq!(ui.children(stars).len(), 5);
        assert_eq!(ui.access_tree()[0].value, heard(3, 5));
        let last = child(&ui, stars, 4);
        click_on(&mut ui, last);
        assert_eq!(ui.access_tree()[0].value, heard(5, 5));
    }
}
