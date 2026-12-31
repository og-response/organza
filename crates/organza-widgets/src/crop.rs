//! A picture of which the user chooses a part.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Image, ImageId, Key, Lasting,
    Local, Point, Rect, Role, Size, Slot, Ui, canvas, div, img, point, size, text,
};

use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::glance::on_size;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The height of a crop that the app does not size.
const HEIGHT: f32 = 320.;
/// The room around the picture, in which the handles have a place too.
const AROUND: f32 = 10.;
/// The side of what a hand takes a corner by, and how thick an edge is for it.
const CORNER: f32 = 28.;
const EDGE: f32 = 16.;
/// What the frame is pulled by, each with the sides that it pulls: see [`pulled`]. The corners are over the edges.
const HANDLES: [((i8, i8), Cursor); 8] = [
    ((-1, 0), Cursor::ResizeX),
    ((1, 0), Cursor::ResizeX),
    ((0, -1), Cursor::ResizeY),
    ((0, 1), Cursor::ResizeY),
    ((-1, -1), Cursor::ResizeNwse),
    ((1, 1), Cursor::ResizeNwse),
    ((1, -1), Cursor::ResizeNesw),
    ((-1, 1), Cursor::ResizeNesw),
];
/// The least side of the part on the screen, so that its corners can be told apart.
const LEAST: f32 = 32.;
/// How long and how thick the marks at the corners are.
const MARK: f32 = 18.;
const THICK: f32 = 3.;
/// The share of the picture that a key moves by.
const STEP: f32 = 0.02;
/// How fast the part goes where the app puts it, in radians a second, and how fast the lines in it come.
const QUICK: f32 = 18.;
const COMES: f32 = 16.;

/// All of a picture, as shares of it.
const WHOLE: Rect = Rect::new(0., 0., 1., 1.);

/// Which parts of a picture can be chosen with [`Theme::picture_crop`], and its words. All of them and in English by
/// default.
#[derive(Clone, Debug, PartialEq)]
pub struct CropOptions {
    /// The width of the part for a height of 1, such as `16. / 9.`. None leaves the form to the user.
    pub aspect: Option<f32>,
    /// Shows the part as a circle, for the picture of a person. It is as wide as high then, whatever `aspect` says.
    pub round: bool,
    /// The least width and height of the part, in pixels of the picture. 1 by default.
    pub least: u32,
    /// The word in "1280 by 720".
    pub by: String,
    /// The word before the place of the part: "at".
    pub at: String,
    /// How to change the part, for screen readers: "The arrow keys move the part" and so on.
    pub help: String,
}

impl Default for CropOptions {
    fn default() -> CropOptions {
        CropOptions {
            aspect: None,
            round: false,
            least: 1,
            by: "by".into(),
            at: "at".into(),
            help: "The arrow keys move the part, and with Shift they change its size".into(),
        }
    }
}

/// The part `area` of `image` as a picture of its own, for an app that saves it or shows it. `area` is in shares of the
/// picture, as [`Theme::picture_crop`] gives it. It goes to the nearest whole pixels, and is one pixel at least.
///
/// ```
/// use organza::{Image, Rect};
/// use organza_widgets::crop_image;
///
/// let image = Image::new(4, 2, vec![255; 32]).unwrap();
/// let half = crop_image(&image, Rect::new(0.5, 0., 0.5, 1.));
/// assert_eq!((half.width, half.height), (2, 2));
/// ```
pub fn crop_image(image: &Image, area: Rect) -> Image {
    let [x, y, width, height] = in_pixels(area, image.width, image.height);
    let mut pixels = Vec::with_capacity(4 * width as usize * height as usize);
    for row in y..y + height {
        let from = 4 * (row as usize * image.width as usize + x as usize);
        pixels.extend_from_slice(image.pixels.get(from..from + 4 * width as usize).unwrap_or_default());
    }
    Image { width, height, pixels: pixels.into() }
}

/// The left and the upper edge of a part, its width and its height, in pixels of a picture of this size.
fn in_pixels(area: Rect, width: u32, height: u32) -> [u32; 4] {
    let along = |from: f32, share: f32, side: u32| {
        // Half a pixel goes up, also when reckoning has made it a hair less.
        let at = |share: f32| (share.clamp(0., 1.) * side as f32 + 0.001).round() as u32;
        let first = at(from).min(side.saturating_sub(1));
        (first, at(from + share).max(first + 1).min(side) - first)
    };
    let (x, w) = along(area.x, area.w, width);
    let (y, h) = along(area.y, area.h, height);
    [x, y, w, h]
}

/// The part that is nearest to `area` and may be chosen. `ratio` is its width for a height of 1, in shares of the
/// picture, and `least` its least size.
fn tidy(area: Rect, ratio: Option<f32>, least: Size) -> Rect {
    if ![area.x, area.y, area.w, area.h].iter().all(|v| v.is_finite()) || area.w <= 0. || area.h <= 0. {
        return tidy(WHOLE, ratio, least);
    }
    let (mut w, mut h) = (area.w, area.h);
    if let Some(ratio) = ratio {
        // It covers as much as before in the other form.
        if (w / h / ratio - 1.).abs() > 0.002 {
            (w, h) = ((w * h * ratio).sqrt(), (w * h / ratio).sqrt());
        }
        let grow = (least.w / w).max(least.h / h).max(1.);
        let shrink = (1. / (w * grow)).min(1. / (h * grow)).min(1.);
        (w, h) = (w * grow * shrink, h * grow * shrink);
    } else {
        (w, h) = (w.clamp(least.w, 1.), h.clamp(least.h, 1.));
    }
    let along = |from: f32, was: f32, is: f32| (from + (was - is) / 2.).clamp(0., (1. - is).max(0.));
    Rect::new(along(area.x, area.w, w), along(area.y, area.h, h), w, h)
}

/// `was` with the sides that `part` says pulled by `by`: -1 is the left or the upper one, and 1 the right or the lower
/// one. The sides across from them stay. In no side, all of it moves.
fn pulled(was: Rect, part: (i8, i8), by: Point, ratio: Option<f32>, least: Size) -> Rect {
    let (left, top) = ((1. - was.w).max(0.), (1. - was.h).max(0.));
    if part == (0, 0) {
        return Rect::new((was.x + by.x).clamp(0., left), (was.y + by.y).clamp(0., top), was.w, was.h);
    }
    let room = |side: i8, from: f32, share: f32| match side {
        -1 => from + share,
        1 => 1. - from,
        _ => 1.,
    };
    let (wide, high) = (room(part.0, was.x, was.w), room(part.1, was.y, was.h));
    let (mut w, mut h) = (was.w + f32::from(part.0) * by.x, was.h + f32::from(part.1) * by.y);
    if let Some(ratio) = ratio {
        // The side that is pulled further says how large it is.
        w = match part {
            (_, 0) => w,
            (0, _) => h * ratio,
            _ => w.max(h * ratio),
        };
        w = w.max(least.w).max(least.h * ratio).min(wide).min(high * ratio);
        h = w / ratio;
    } else {
        w = if part.0 == 0 { was.w } else { w.max(least.w).min(wide) };
        h = if part.1 == 0 { was.h } else { h.max(least.h).min(high) };
    }
    let along = |side: i8, from: f32, was: f32, is: f32| match side {
        -1 => (from + was - is).max(0.),
        1 => from,
        _ => (from + (was - is) / 2.).clamp(0., (1. - is).max(0.)),
    };
    Rect::new(along(part.0, was.x, was.w, w), along(part.1, was.y, was.h, h), w, h)
}

/// The picture as large as it fits into a field, in the middle.
fn contained(picture: Size, field: Size) -> Rect {
    let (w, h) = ((field.w - 2. * AROUND).max(1.), (field.h - 2. * AROUND).max(1.));
    let scale = (w / picture.w.max(1.)).min(h / picture.h.max(1.));
    let (w, h) = (picture.w * scale, picture.h * scale);
    Rect::new((field.w - w) / 2., (field.h - h) / 2., w, h)
}

/// What the hand holds.
#[derive(Clone, Copy)]
struct Grab {
    part: (i8, i8),
    from: Point,
    was: Rect,
}

struct Crop {
    theme: Given<Theme>,
    options: Given<CropOptions>,
    image: Cell<ImageId>,
    area: Value<Rect>,
    /// The part as the app or the user has last given it, before it was made one that may be chosen. Options that allow
    /// more bring it back.
    asked: Cell<Rect>,
    field: Slot,
    picture: Slot,
    shade: Slot,
    frame: Slot,
    border: Slot,
    thirds: Slot,
    tag: Slot,
    says: Slot,
    handles: [Slot; 8],
    /// The least sides that the frame had for how far its handles reach into it now, up to where they reach no further.
    held: Cell<Size>,
    /// The size of the field, and where the picture is in it.
    size: Cell<Size>,
    shown: Cell<Rect>,
    /// The left, the upper, the right and the lower side as they are drawn, in shares of the picture.
    sides: Cell<[Spring; 4]>,
    /// How much of the lines and the size shows.
    seen: Cell<Spring>,
    has_focus: Cell<bool>,
    grab: Cell<Option<Grab>>,
    moves: Moves,
    on_change: Callback<Rect>,
    me: Weak<Self>,
}

impl Crop {
    /// The size of the picture in pixels.
    fn pixels(&self, ui: &Ui) -> Option<(u32, u32)> {
        ui.image(self.image.get()).map(|image| (image.width, image.height)).filter(|&(w, h)| w > 0 && h > 0)
    }

    /// The form that the part must have, and its least size, in shares of the picture.
    fn limits(&self, ui: &Ui) -> (Option<f32>, Size) {
        let (options, shown) = (self.options.get(), self.shown.get());
        let (w, h) = self.pixels(ui).map_or((1., 1.), |(w, h)| (w as f32, h as f32));
        let aspect = if options.round { Some(1.) } else { options.aspect.filter(|a| a.is_finite() && *a > 0.) };
        let least = |side: f32, shown: f32| (options.least as f32 / side).max(LEAST / shown.max(1.)).clamp(0., 1.);
        (aspect.map(|aspect| aspect * h / w), size(least(w, shown.w), least(h, shown.h)))
    }

    /// Finds the place of the picture, and makes the part one that may be chosen.
    fn measure(&self, ui: &mut Ui, at_once: bool) {
        let Some((w, h)) = self.pixels(ui) else { return };
        if self.size.get().w <= 0. {
            return;
        }
        let shown = contained(size(w as f32, h as f32), self.size.get());
        self.shown.set(shown);
        self.picture.get().into_iter().for_each(|node| place(ui, node, shown));
        let (ratio, least) = self.limits(ui);
        self.area.put(tidy(self.asked.get(), ratio, least));
        self.go(ui, at_once);
    }

    /// Has the frame go to the part.
    fn go(&self, ui: &mut Ui, at_once: bool) {
        let area = self.area.get();
        let mut sides = self.sides.get();
        for (side, aim) in sides.iter_mut().zip([area.x, area.y, area.right(), area.bottom()]) {
            side.aim = aim;
            if at_once {
                side.jump();
            }
        }
        self.sides.set(sides);
        self.say(ui);
        self.draw(ui);
        self.start(ui);
    }

    fn start(&self, ui: &mut Ui) {
        let (Some(field), Some(me)) = (self.field.get(), self.me.upgrade()) else { return };
        run(ui, field, &self.moves, move |ui, _, secs| {
            let (mut sides, mut seen) = (me.sides.get(), me.seen.get());
            match secs {
                Some(secs) => {
                    sides.iter_mut().for_each(|side| side.step(secs, QUICK, 1.));
                    seen.step(secs, COMES, 1.);
                }
                None => sides.iter_mut().chain([&mut seen]).for_each(Spring::jump),
            }
            // Each is asked, since one that rests is put on its aim.
            let rests = sides.iter_mut().fold(seen.rests(0.004), |rests, side| side.rests(0.0002) && rests);
            me.sides.set(sides);
            me.seen.set(seen);
            me.draw(ui);
            !rests
        });
    }

    /// Puts the frame where its sides are.
    fn draw(&self, ui: &mut Ui) {
        let (shown, [left, top, right, bottom]) = (self.shown.get(), self.sides.get().map(|side| side.now));
        if let Some(frame) = self.frame.get() {
            let at = |from: f32, share: f32, side: f32| ((from + share * side) * 2.).round() / 2.;
            let (x, y) = (at(shown.x, left, shown.w), at(shown.y, top, shown.h));
            let (x2, y2) = (at(shown.x, right, shown.w), at(shown.y, bottom, shown.h));
            place(ui, frame, Rect::new(x, y, x2 - x, y2 - y));
            self.reach(ui, size(x2 - x, y2 - y));
        }
        let seen = self.seen.get().now.clamp(0., 1.);
        for node in [self.thirds.get(), self.tag.get()].into_iter().flatten() {
            ui.set_opacity(node, seen);
        }
        self.shade.get().into_iter().for_each(|shade| ui.repaint(shade));
    }

    /// Has the handles reach less far into a small frame, so that a third of it is left to move it by.
    fn reach(&self, ui: &mut Ui, frame: Size) {
        let full = 1.5 * CORNER;
        let held = size(frame.w.clamp(0., full), frame.h.clamp(0., full));
        if self.held.replace(held) == held {
            return;
        }
        let thick = |handle: f32, side: f32| Dimension::Length(handle / 2. + (handle / 2.).min(side / 3.));
        for (slot, ((x, y), _)) in self.handles.iter().zip(HANDLES) {
            let Some(handle) = slot.get() else { continue };
            ui.set_style(handle, |s| {
                if x != 0 {
                    s.size.width = thick(CORNER, held.w);
                }
                if y != 0 {
                    s.size.height = thick(if x == 0 { EDGE } else { CORNER }, held.h);
                }
            });
        }
    }

    /// Says how large the part is, and where.
    fn say(&self, ui: &mut Ui) {
        let Some((width, height)) = self.pixels(ui) else { return };
        let options = self.options.get();
        let [x, y, w, h] = in_pixels(self.area.get(), width, height);
        let words = format!("{w} {} {h} {} {x}, {y}", options.by, options.at);
        if let Some(says) = self.says.get() {
            ui.set_text(says, &format!("{w} × {h}"));
        }
        if let Some(field) = self.field.get() {
            ui.set_access(field, |a| a.value = AccessValue::Text(words));
        }
    }

    /// Shows the lines in the part and its size while the user changes it, or has the focus with the keyboard.
    fn show_help(&self, ui: &mut Ui) {
        let mut seen = self.seen.get();
        let aim = f32::from(self.grab.get().is_some() || self.has_focus.get());
        if seen.aim != aim {
            seen.aim = aim;
            self.seen.set(seen);
            self.start(ui);
        }
    }

    /// The user makes the part another one.
    fn change(&self, ui: &mut Ui, area: Rect, at_once: bool) {
        self.asked.set(area);
        if self.area.put(area) {
            self.go(ui, at_once);
            self.area.tell(ui, &self.on_change, area);
        }
    }

    fn drag(&self, ui: &mut Ui, part: (i8, i8), event: DragEvent) {
        match event.phase {
            DragPhase::Start => {
                self.grab.set(Some(Grab { part, from: event.pos, was: self.area.get() }));
                self.show_help(ui);
            }
            DragPhase::Move => {
                let (Some(Grab { part, from, was }), shown) = (self.grab.get(), self.shown.get()) else { return };
                let by = point((event.pos.x - from.x) / shown.w.max(1.), (event.pos.y - from.y) / shown.h.max(1.));
                let (ratio, least) = self.limits(ui);
                self.change(ui, pulled(was, part, by, ratio, least), true);
            }
            DragPhase::End => {
                self.grab.set(None);
                self.show_help(ui);
            }
        }
    }

    /// Makes the part as large as it can be, about the same middle as far as the picture goes.
    fn take_all(&self, ui: &mut Ui) {
        // What a hand still holds goes on from there.
        self.grab.set(None);
        let (ratio, least) = self.limits(ui);
        let middle = self.area.get().center();
        self.change(ui, tidy(WHOLE.offset(middle.x - 0.5, middle.y - 0.5), ratio, least), false);
        self.show_help(ui);
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.control || key.command || key.option || self.pixels(ui).is_none() {
            return false;
        }
        let shown = self.shown.get();
        // As far on the screen in both directions.
        let (x, y) = (STEP, STEP * shown.w / shown.h.max(1.));
        let by = match key.name.as_str() {
            "left" => point(-x, 0.),
            "right" => point(x, 0.),
            "up" => point(0., -y),
            "down" => point(0., y),
            _ => return false,
        };
        let part = match (key.shift, by.x != 0.) {
            (false, _) => (0, 0),
            (true, true) => (1, 0),
            (true, false) => (0, 1),
        };
        let (ratio, least) = self.limits(ui);
        let area = pulled(self.area.get(), part, by, ratio, least);
        // A press may have given it the focus. From now on the focus shows.
        self.field.get().into_iter().for_each(|field| ui.focus_visible(field));
        self.change(ui, area, true);
        true
    }

    /// Darkens what is outside of the part. It is one edge as thick as the picture is large, which is cut off there, so that
    /// no seam shows while the part moves.
    fn paint_shade(&self, c: &mut Canvas) {
        let [left, top, right, bottom] = self.sides.get().map(|side| side.now);
        let (w, h) = (c.size.w, c.size.h);
        let thick = w + h;
        let (wide, high) = ((right - left) * w, (bottom - top) * h);
        let around = Rect::new(left * w - thick, top * h - thick, wide + 2. * thick, high + 2. * thick);
        let round = if self.options.get().round { around.w / 2. } else { 0. };
        c.outline(around, Corners::all(round), thick, Color::BLACK.opacity(0.55));
    }

    /// The edge of the part, and the marks to pull it by.
    fn paint_border(&self, c: &mut Canvas) {
        let (w, h) = (c.size.w, c.size.h);
        let ink = if self.has_focus.get() { self.theme.get().focus } else { Color::WHITE };
        // A dark line around the light one, so that it shows on a light picture too.
        let line = |c: &mut Canvas, out: f32, width: f32, color: Color| {
            let r = Rect::new(-out, -out, w + 2. * out, h + 2. * out);
            let round = if self.options.get().round { r.w / 2. } else { 0. };
            c.outline(r, Corners::all(round), width, color);
        };
        line(c, 1.5, 1., Color::BLACK.opacity(0.35));
        line(c, 0.5, 1.5, ink);
        let long = MARK.min(w / 3.).min(h / 3.);
        for (x, y) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
            let along = |share: f32, side: f32, long: f32| share * side - share * long + (share * 2. - 1.) * THICK / 2.;
            c.rounded_rect(Rect::new(along(x, w, long), along(y, h, THICK), long, THICK), Corners::all(1.), ink);
            c.rounded_rect(Rect::new(along(x, w, THICK), along(y, h, long), THICK, long), Corners::all(1.), ink);
        }
    }

    /// The part anew with all that is in it, as after a redraw, which has given the nodes their first look.
    fn paint_again(&self, ui: &mut Ui) {
        for node in [self.shade.get(), self.border.get(), self.thirds.get()].into_iter().flatten() {
            ui.repaint(node);
        }
    }
}

/// The lines at a third and two thirds of the part.
fn paint_thirds(c: &mut Canvas) {
    let (w, h, ink) = (c.size.w, c.size.h, Color::WHITE.opacity(0.45));
    for share in [1. / 3., 2. / 3.] {
        c.rect(Rect::new(share * w - 0.5, 0., 1., h), ink);
        c.rect(Rect::new(0., share * h - 0.5, w, 1.), ink);
    }
}

fn place(ui: &mut Ui, node: organza::NodeId, r: Rect) {
    ui.set_style(node, |s| {
        (s.inset.left, s.inset.top) = (LengthPercentageAuto::Length(r.x), LengthPercentageAuto::Length(r.y));
        (s.size.width, s.size.height) = (Dimension::Length(r.w.max(0.)), Dimension::Length(r.h.max(0.)));
    });
}

impl Lasting for Crop {
    fn fits(&self, next: &Self) -> bool {
        self.area.fits(&next.area)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        let is_other = self.image.replace(next.image.get()) != next.image.get();
        self.area.go_on(ui, self, &next.area, false);
        self.measure(ui, is_other);
        self.paint_again(ui);
    }
}

impl Show<Rect> for Crop {
    fn show(&self, ui: &mut Ui, area: Rect) {
        // What the hand holds goes on from where it began, as the app may give back what it was told a bit rounded.
        self.asked.set(area);
        self.measure(ui, false);
    }
}

impl Theme {
    /// The picture `image` with a frame around a part of it, which the user chooses: for the picture of a person, or a
    /// photo that is to fit somewhere. The frame is pulled by its corners and its edges, and moved by what is in it; a
    /// double press in it makes it as large as can be. `area` is the part in shares of the picture, so `Rect::new(0., 0.,
    /// 1., 1.)` is all of it, and `on_change` is called with each new one. Give it a [`Value`] to set it from outside, and
    /// to read what shows: a part that [`CropOptions`] do not allow goes to the nearest one that they do. [`crop_image`]
    /// makes a picture of the part.
    ///
    /// The arrow keys move the part, and with Shift they change its size. It takes the width that there is and is 320 px
    /// high unless the app sizes it. Give it an `access_label`, such as "Your photo".
    ///
    /// ```
    /// use organza::{Image, Rect, Ui, div, size, text::FakeText};
    /// use organza_widgets::{CropOptions, Theme, Value, crop_image};
    ///
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., div());
    /// let photo = ui.add_image(Image::new(40, 20, vec![255; 3200]).unwrap());
    /// let part = Value::new(Rect::new(0., 0., 1., 1.));
    /// let options = CropOptions { round: true, ..Default::default() };
    /// let crop = Theme::light().picture_crop(photo, &part, &options, |_, _| {}).access_label("Your photo");
    /// // And when the user presses "Save":
    /// let saved = ui.image(photo).map(|image| crop_image(image, part.get()));
    /// # let _ = (crop, saved);
    /// ```
    pub fn picture_crop(
        &self,
        image: ImageId,
        area: impl Into<Value<Rect>>,
        options: &CropOptions,
        on_change: impl FnMut(&mut Ui, Rect) + 'static,
    ) -> El {
        let area = area.into();
        let crop = Rc::new_cyclic(|me| Crop {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            image: Cell::new(image),
            asked: Cell::new(area.get()),
            area: area.clone(),
            field: Slot::default(),
            picture: Slot::default(),
            shade: Slot::default(),
            frame: Slot::default(),
            border: Slot::default(),
            thirds: Slot::default(),
            tag: Slot::default(),
            says: Slot::default(),
            handles: Default::default(),
            held: Cell::new(size(f32::MAX, f32::MAX)),
            size: Cell::default(),
            shown: Cell::default(),
            sides: Cell::default(),
            seen: Cell::default(),
            has_focus: Cell::new(false),
            grab: Cell::new(None),
            moves: Moves::default(),
            on_change: Callback::new(on_change),
            me: me.clone(),
        });
        area.shown_by(&crop);
        let shared = Local::of(&crop);
        let all = |el: El| el.absolute().left(0.).right(0.).top(0.).bottom(0.);
        let handle = |(slot, (part, cursor)): (&Slot, ((i8, i8), Cursor))| {
            let pulled = shared.clone();
            let el = div()
                .slot(slot)
                .absolute()
                .cursor(cursor)
                .on_drag(move |ui, _, event| pulled.get().drag(ui, part, event));
            let out = |side: f32| -side / 2.;
            let el = match part.0 {
                -1 => el.left(out(CORNER)).w(CORNER),
                1 => el.right(out(CORNER)).w(CORNER),
                _ => el.left(0.).right(0.).h(EDGE),
            };
            match (part.1, part.0) {
                (-1, 0) => el.top(out(EDGE)),
                (1, 0) => el.bottom(out(EDGE)),
                (-1, _) => el.top(out(CORNER)).h(CORNER),
                (1, _) => el.bottom(out(CORNER)).h(CORNER),
                _ => el.top(0.).bottom(0.),
            }
        };
        let handles: Vec<El> = crop.handles.iter().zip(HANDLES).map(handle).collect();
        let (shaded, edged, moved, pressed) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let (keys, focused, sized) = (shared.clone(), shared.clone(), shared.clone());
        let inner = all(div())
            .cursor(Cursor::Move)
            .on_drag(move |ui, _, event| moved.get().drag(ui, (0, 0), event))
            .on_press(move |ui, _, press| {
                let is_double = press.count == 2;
                if is_double {
                    pressed.get().take_all(ui);
                }
                is_double
            });
        let says = text("")
            .slot(&crop.says)
            .flex_shrink_0()
            .whitespace_nowrap()
            .tabular_numbers()
            .font_weight(FONT_SEMIBOLD)
            .text_size(self.text_size * 0.87)
            .px(8.)
            .py(2.)
            .rounded(6.)
            .bg(Color::BLACK.opacity(0.65))
            .text_color(Color::WHITE);
        let tag =
            div().slot(&crop.tag).absolute().left(0.).right(0.).bottom(12.).flex_row().justify_center().child(says);
        let frame = div()
            .slot(&crop.frame)
            .access_hidden()
            .absolute()
            .child(all(canvas(paint_thirds)).slot(&crop.thirds).ignore_pointer().opacity(0.))
            .child(all(canvas(move |c: &mut Canvas| edged.get().paint_border(c))).slot(&crop.border).ignore_pointer())
            .child(tag.ignore_pointer().opacity(0.))
            .child(inner)
            .children(handles);
        let shade = all(canvas(move |c: &mut Canvas| shaded.get().paint_shade(c))).slot(&crop.shade);
        let picture = div()
            .slot(&crop.picture)
            .access_hidden()
            .absolute()
            .overflow_hidden()
            .ignore_pointer()
            .child(img(image).absolute().left(0.).top(0.).size_full())
            .child(shade);
        div()
            .local(&shared)
            .slot(&crop.field)
            .role(Role::Image)
            .relative()
            .w_full()
            .h(HEIGHT)
            // The words come with the size of the picture.
            .access_value(AccessValue::Text(String::new()))
            .access_help(&*options.help)
            .focusable()
            .on_focus_visible(move |ui, _, on| {
                let crop = focused.get();
                crop.has_focus.set(on);
                crop.border.get().into_iter().for_each(|border| ui.repaint(border));
                crop.show_help(ui);
            })
            .disabled_opacity(DISABLED)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .child(picture)
            .child(frame)
            .child(on_size(move |ui, size| {
                let crop = sized.get();
                crop.size.set(size);
                crop.measure(ui, true);
            }))
    }
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, View};

    use super::*;
    use crate::test_support::*;

    const NONE: Size = Size { w: 0., h: 0. };

    /// Whether two parts are the same but for what floats lose.
    fn is_near(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 0.001)
    }

    #[track_caller]
    fn near(a: Rect, b: Rect) {
        assert!(is_near(a, b), "{a:?} is not {b:?}");
    }

    /// A picture of 200 by 100 pixels, each with its column and its row as its red and its green.
    fn picture() -> Image {
        let pixels = (0..100_u8).flat_map(|y| (0..200_u8).flat_map(move |x| [x, y, 0, 255]));
        Image::new(200, 100, pixels.collect::<Vec<_>>()).unwrap()
    }

    type Parts = (Film, Value<Rect>, Log<Rect>);

    /// The picture is 380 by 190 px large on the page, from 10 px at the left and 65 px at the top on.
    fn film(area: Rect, options: &CropOptions) -> Parts {
        let (value, log) = (Value::new(area), Log::default());
        let mut film = Film::of(div().w(400.));
        let image = film.ui.add_image(picture());
        let root = widget(&film.ui);
        film.ui.append(root, Theme::light().picture_crop(image, &value, options, logging(&log)));
        film.rest();
        (film, value, log)
    }

    fn field(ui: &Ui) -> NodeId {
        child(ui, widget(ui), 0)
    }

    /// The place on the page of these shares of the picture.
    fn at(x: f32, y: f32) -> Point {
        point(10. + 380. * x, 65. + 190. * y)
    }

    fn drag(film: &mut Film, from: Point, to: Point) {
        press(&mut film.ui, from);
        move_to(&mut film.ui, point((from.x + to.x) / 2., (from.y + to.y) / 2.));
        film.go(0.05);
        move_to(&mut film.ui, to);
        release(&mut film.ui, to);
        film.rest();
    }

    fn said(film: &Film) -> String {
        match film.ui.access(field(&film.ui)).unwrap().value.clone() {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    #[test]
    fn a_side_goes_no_further_than_the_picture_and_the_least_size() {
        let (was, least) = (Rect::new(0.2, 0.2, 0.4, 0.4), size(0.1, 0.1));
        let pull = |part, x, y| pulled(was, part, point(x, y), None, least);
        near(pull((0, 0), 0.9, -0.9), Rect::new(0.6, 0., 0.4, 0.4));
        near(pull((1, 1), 0.1, 0.2), Rect::new(0.2, 0.2, 0.5, 0.6));
        near(pull((-1, -1), 0.1, -0.9), Rect::new(0.3, 0., 0.3, 0.6));
        near(pull((-1, 0), 0.9, 0.9), Rect::new(0.5, 0.2, 0.1, 0.4));
        near(pull((0, 1), 0.9, 0.9), Rect::new(0.2, 0.2, 0.4, 0.8));
    }

    #[test]
    fn a_form_is_kept_whatever_is_pulled() {
        let was = Rect::new(0.2, 0.2, 0.4, 0.2);
        for part in [(1, 1), (-1, 1), (1, -1), (-1, -1), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            for (x, y) in [(0.1, 0.), (-0.3, 0.2), (0.9, 0.9), (-0.9, -0.9), (0.02, -0.4)] {
                let part_is = pulled(was, part, point(x, y), Some(2.), size(0.05, 0.05));
                assert!((part_is.w / part_is.h - 2.).abs() < 0.001, "{part:?} {part_is:?}");
                assert!(part_is.x >= 0. && part_is.right() < 1.0001, "{part:?} {part_is:?}");
                assert!(part_is.y >= 0. && part_is.bottom() < 1.0001, "{part:?} {part_is:?}");
                assert!(part_is.h > 0.0499, "{part:?} {part_is:?}");
            }
        }
        near(pulled(was, (-1, -1), point(-0.1, 0.), Some(2.), NONE), Rect::new(0.1, 0.15, 0.5, 0.25));
    }

    #[test]
    fn a_part_that_is_not_allowed_goes_to_the_nearest_one() {
        near(tidy(Rect::new(0.8, -0.2, 0.4, 0.4), None, NONE), Rect::new(0.6, 0., 0.4, 0.4));
        near(tidy(Rect::new(0.4, 0.4, 0.2, 0.2), None, size(0.4, 0.1)), Rect::new(0.3, 0.4, 0.4, 0.2));
        near(tidy(WHOLE, Some(0.5), NONE), Rect::new(0.25, 0., 0.5, 1.));
        // It covers as much as before, so that a form tried and left again takes nothing away.
        let wide = Rect::new(0.3, 0.4, 0.4, 0.1);
        let square = tidy(wide, Some(1.), NONE);
        near(square, Rect::new(0.4, 0.35, 0.2, 0.2));
        near(tidy(square, Some(4.), NONE), wide);
        assert_eq!(tidy(wide, Some(4.), NONE), wide, "one that is allowed stays to the last bit");
        near(tidy(Rect::new(f32::NAN, 0., 1., 1.), None, NONE), WHOLE);
        near(tidy(Rect::default(), None, NONE), WHOLE);
    }

    #[test]
    fn the_part_of_a_picture_has_its_pixels() {
        let part = crop_image(&picture(), Rect::new(0.25, 0.5, 0.1, 0.02));
        assert_eq!((part.width, part.height), (20, 2));
        assert_eq!(
            (&part.pixels[..4], &part.pixels[part.pixels.len() - 4..]),
            (&[50, 50, 0, 255][..], &[69, 51, 0, 255][..])
        );
        assert!(part.is_well_formed());
        let all = crop_image(&picture(), WHOLE);
        assert_eq!(all.pixels, picture().pixels);
        for area in [Rect::new(1., 1., 0.5, 0.5), Rect::new(-3., 0.999, 0.1, 0.)] {
            let least = crop_image(&picture(), area);
            assert_eq!((least.width, least.height), (1, 1), "{area:?}");
            assert!(least.is_well_formed());
        }
    }

    #[test]
    fn corners_and_edges_change_the_part_and_its_inside_moves_it() {
        let (mut film, value, log) = film(Rect::new(0.25, 0.25, 0.5, 0.5), &CropOptions::default());
        assert_eq!(said(&film), "100 by 50 at 50, 25");
        drag(&mut film, at(0.75, 0.75), at(0.85, 0.95));
        near(value.get(), Rect::new(0.25, 0.25, 0.6, 0.7));
        drag(&mut film, at(0.25, 0.6), at(0.05, 0.9));
        near(value.get(), Rect::new(0.05, 0.25, 0.8, 0.7));
        drag(&mut film, at(0.5, 0.5), at(0.6, 0.));
        near(value.get(), Rect::new(0.15, 0., 0.8, 0.7));
        assert_eq!(said(&film), "160 by 70 at 30, 0");
        assert_eq!(log.borrow().last(), Some(&value.get()));
        let told = log.borrow().len();
        drag(&mut film, at(0.05, 0.9), at(0.5, 0.5));
        assert_eq!(log.borrow().len(), told, "outside of the part nothing is pulled");
    }

    #[test]
    fn a_small_frame_is_moved_by_its_middle_third() {
        let small = Rect::new(0.5, 0.5, LEAST / 380., LEAST / 190.);
        let (mut film, value, _) = film(small, &CropOptions::default());
        near(value.get(), small);
        let (middle, third) = (small.center(), LEAST / 6. - 1.);
        for (x, y) in [(third, third), (-third, -third), (third, 0.), (0., -third)] {
            let from = at(middle.x + x / 380., middle.y + y / 190.);
            drag(&mut film, from, point(from.x + 38., from.y));
            near(value.get(), Rect::new(0.6, 0.5, small.w, small.h));
            drag(&mut film, point(from.x + 38., from.y), from);
            near(value.get(), small);
        }
        // Its corners are still there, and those of a larger one reach as far in as before.
        drag(&mut film, at(small.right(), small.bottom()), at(0.9, 0.9));
        near(value.get(), Rect::new(0.5, 0.5, 0.4, 0.4));
        let corner = at(0.9, 0.9);
        let inside = point(corner.x - CORNER / 2. + 1., corner.y - CORNER / 2. + 1.);
        drag(&mut film, inside, point(inside.x - 38., inside.y - 19.));
        near(value.get(), Rect::new(0.5, 0.5, 0.3, 0.3));
    }

    #[test]
    fn the_frame_stays_in_the_hand_when_the_app_rounds_the_part() {
        let log: Log<Rect> = Log::default();
        let start = Rect::new(0.2, 0.2, 0.4, 0.4);
        let view = View::new((None::<ImageId>, start), {
            let log = log.clone();
            move |&(image, part): &(Option<ImageId>, Rect), view: &View<(Option<ImageId>, Rect)>| {
                let log = log.clone();
                let on_change = view.on_value(move |state: &mut (Option<ImageId>, Rect), part: Rect| {
                    log.borrow_mut().push(part);
                    let [x, y, w, h] = [part.x, part.y, part.w, part.h].map(|share| (share * 50.).round() / 50.);
                    state.1 = Rect::new(x, y, w, h);
                });
                let crop = |image| Theme::light().picture_crop(image, part, &CropOptions::default(), on_change);
                div().w(400.).children(image.map(crop))
            }
        });
        let mut film = Film::of(view.el());
        let image = film.ui.add_image(picture());
        view.update(&mut film.ui, |state| state.0 = Some(image));
        film.rest();
        let from = at(0.4, 0.4);
        press(&mut film.ui, from);
        for step in 1..=20 {
            move_to(&mut film.ui, point(from.x + 4. * step as f32, from.y));
            film.go(0.02);
        }
        release(&mut film.ui, point(from.x + 80., from.y));
        film.rest();
        near(*log.borrow().last().expect("told"), Rect::new(0.2 + 80. / 380., 0.2, 0.4, 0.4));
        let frame = film.ui.drawn_bounds(child(&film.ui, field(&film.ui), 1)).unwrap();
        assert!((frame.x - at(0.42, 0.).x).abs() < 1., "it rests where the app has put it: {frame:?}");
    }

    #[test]
    fn a_double_press_takes_as_much_as_there_is() {
        let (mut film, value, log) =
            film(Rect::new(0.25, 0.25, 0.25, 0.5), &CropOptions { round: true, ..Default::default() });
        for _ in 0..2 {
            click(&mut film.ui, at(0.4, 0.5));
        }
        film.rest();
        near(value.get(), Rect::new(0.125, 0., 0.5, 1.));
        assert_eq!(*log.borrow(), [value.get()]);
    }

    #[test]
    fn the_keys_move_the_part_and_change_its_size() {
        let options = CropOptions { least: 80, ..Default::default() };
        let (mut film, value, _) = film(Rect::new(0.25, 0.2, 0.42, 0.8), &options);
        tab(&mut film.ui);
        assert_eq!(film.ui.focused(), Some(field(&film.ui)));
        film.rest();
        assert!(focus_drawn(&film.ui, Theme::light().focus));
        key(&mut film.ui, "left");
        key(&mut film.ui, "down");
        near(value.get(), Rect::new(0.23, 0.2, 0.42, 0.8));
        for name in ["left", "left", "up"] {
            film.ui.key(&Key { name: name.into(), shift: true, ..Key::default() });
        }
        near(value.get(), Rect::new(0.23, 0.2, 0.4, 0.8));
        assert!(!key(&mut film.ui, "enter"), "other keys are for the page");
    }

    #[test]
    fn a_part_set_from_outside_glides_there_and_another_form_keeps_its_middle() {
        let image = Cell::new(None);
        let (value, log) = (Value::new(WHOLE), Log::default());
        let view = View::new((None::<ImageId>, None::<f32>), {
            let (value, log) = (value.clone(), log.clone());
            move |&(image, aspect): &(Option<ImageId>, Option<f32>), _: &View<(Option<ImageId>, Option<f32>)>| {
                let options = CropOptions { aspect, ..Default::default() };
                let crop = image.map(|image| Theme::light().picture_crop(image, &value, &options, logging(&log)));
                div().w(400.).children(crop)
            }
        });
        let mut film = Film::of(view.el());
        image.set(Some(film.ui.add_image(picture())));
        view.update(&mut film.ui, |state| state.0 = image.get());
        film.rest();
        value.set(&mut film.ui, Rect::new(0.5, 0.5, 0.5, 0.5));
        film.go(0.05);
        let frame = |film: &Film| film.ui.drawn_bounds(child(&film.ui, field(&film.ui), 1)).unwrap();
        let x = frame(&film).x;
        assert!(x > 12. && x < 195., "{x}");
        film.rest();
        assert!((frame(&film).x - 200.).abs() < 0.6);
        view.update(&mut film.ui, |state| state.1 = Some(1.));
        film.rest();
        let part = value.get();
        assert!((part.w * 200. - part.h * 100.).abs() < 0.01, "{part:?}");
        assert!(
            (part.w * part.h - 0.25).abs() < 0.001 && part.right() <= 1.0001 && part.bottom() <= 1.0001,
            "{part:?}"
        );
        let b = frame(&film);
        assert!((b.w - b.h).abs() < 1. && (b.w - part.w * 380.).abs() < 1., "{b:?}");
        assert!(log.borrow().is_empty(), "only the user's changes are told");
    }

    #[test]
    fn without_its_picture_it_shows_nothing_and_does_nothing() {
        let (value, log) = (Value::new(WHOLE), Log::default());
        let el = Theme::light().picture_crop(an_image(), &value, &CropOptions::default(), logging(&log));
        let mut film = Film::of(el);
        film.rest();
        tab(&mut film.ui);
        key(&mut film.ui, "left");
        drag(&mut film, point(1., 1.), point(50., 50.));
        assert!(log.borrow().is_empty());
    }
}
