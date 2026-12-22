//! The pixels of a title bar, its buttons and the shadow around a window, for a desktop that draws none: GNOME leaves
//! them to each window. They look like those of its own programs.

use std::cell::RefCell;
use std::rc::Rc;

use organza::Room;
use organza::text::{FontSpec, GlyphKey, SUBPIXEL_VARIANTS};

use crate::text::Glyphs;

/// How high the bar is, in points.
pub const HEIGHT: i32 = 37;

/// How far the shadow reaches from the window, in points.
pub const SHADOW: i32 = 24;

/// The radius of the upper corners of a window.
const RADIUS: f32 = 12.;

/// The radius of a button, and the way from the middle of one to that of the next.
const BUTTON: f32 = 12.;
const STEP: f32 = 37.;

/// The size of the title, which is that of 11 points of print.
const TITLE: f32 = 14.67;

/// A button of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// The buttons at both ends of the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buttons {
    left: Vec<Button>,
    right: Vec<Button>,
}

impl Buttons {
    /// Those of a setting of GNOME, such as `appmenu:minimize,maximize,close`. What is no button here is left out.
    pub fn read(setting: &str) -> Buttons {
        let side = |names: &str| {
            let button = |name| match name {
                "minimize" => Some(Button::Minimize),
                "maximize" => Some(Button::Maximize),
                "close" => Some(Button::Close),
                _ => None,
            };
            names.split(',').filter_map(button).collect()
        };
        let (left, right) = setting.split_once(':').unwrap_or((setting, ""));
        Buttons { left: side(left), right: side(right) }
    }

    /// Each button of a bar of this width, and where its middle is.
    fn places(&self, width: f32) -> impl Iterator<Item = (Button, f32)> {
        const FIRST: f32 = HEIGHT as f32 / 2.;
        let left = self.left.iter().enumerate().map(|(at, &button)| (button, FIRST + STEP * at as f32));
        let right =
            self.right.iter().rev().enumerate().map(move |(at, &button)| (button, width - FIRST - STEP * at as f32));
        left.chain(right)
    }

    /// The button at a place of the bar. It has the whole height, so that the corner of a screen is one too.
    pub fn at(&self, width: f32, x: f32) -> Option<Button> {
        self.places(width).find(|(_, middle)| (x - middle).abs() <= STEP / 2.).map(|place| place.0)
    }

    /// The room for the title, from its left to its right.
    fn room(&self, width: f32) -> (f32, f32) {
        let side = |buttons: &Vec<Button>| STEP * buttons.len() as f32 + 6.;
        (side(&self.left), width - side(&self.right))
    }
}

/// All that the look of the bar depends on, but for its title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// In points.
    pub width: i32,
    pub scale: f64,
    pub dark: bool,
    /// Whether the window has the keyboard.
    pub active: bool,
    /// Whether it fills the screen or a side of it: then it has square corners.
    pub filled: bool,
    pub maximized: bool,
    /// The button that the pointer is over, and whether it is pressed.
    pub over: Option<(Button, bool)>,
}

/// The title as it is drawn once for all sizes of the bar: how much of each pixel is covered.
pub struct Title {
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only a window asks for it"))]
    pub scale: f64,
    size: (usize, usize),
    coverage: Vec<u8>,
}

/// The glyphs that were drawn, each at the place that is its number.
#[derive(Default)]
struct Sheet(Vec<(usize, Vec<u8>)>);

impl organza_shell::text::Atlas for Sheet {
    fn allocate(&mut self, _: usize, _: usize) -> Room {
        self.0.push((0, Vec::new()));
        Room::At(self.0.len() - 1, 0)
    }

    fn write(&mut self, x: usize, _: usize, width: usize, height: usize, pixels: &[u8]) {
        self.0[x] = (width, pixels[..pixels.len().min(width * height * 4)].to_vec());
    }

    fn release(&mut self) {
        self.0.clear();
    }

    fn start_over_if_full(&mut self) -> bool {
        false
    }

    fn take_lost(&mut self) -> bool {
        false
    }
}

impl Title {
    /// Draws `text` in the bold font of the system.
    pub fn new(text: &str, scale: f64) -> Title {
        let (mask, colour) = (Rc::<RefCell<Sheet>>::default(), Rc::<RefCell<Sheet>>::default());
        let mut glyphs = Glyphs::of_the_system((mask.clone(), colour));
        let font = glyphs.font(&FontSpec { weight: 700, ..FontSpec::default() });
        let run = glyphs.shape(font, TITLE, text);
        let pixels = |points: f32| f64::from(points) * scale;
        let above = pixels(run.metrics.ascent).ceil() as usize + 1;
        let width = pixels(run.width).ceil() as usize + 2;
        let height = above + pixels(run.metrics.descent).ceil() as usize + 1;
        let mut title = Title { scale, size: (width, height), coverage: vec![0; width * height] };
        for glyph in &run.glyphs {
            let x = pixels(glyph.x) + 1.;
            let phase = (x.fract() as f32 * SUBPIXEL_VARIANTS) as u8;
            let (size_bits, scale_bits) = (TITLE.to_bits(), (scale as f32).to_bits());
            let key = GlyphKey { font: glyph.font, glyph: glyph.id, size_bits, scale_bits, subpixel: phase };
            // An emoji has colours of its own, which a title does without.
            let Some(place) = glyphs.glyph(key).filter(|place| !place.colored) else { continue };
            let sheet = mask.borrow();
            let Some((own, pixels_of_it)) = sheet.0.get(usize::from(place.atlas[0])).filter(|own| own.0 > 0) else {
                continue;
            };
            let left = x.floor() as i64 + i64::from(place.left);
            let top = above as i64 - i64::from(place.top) - pixels(glyph.y).round() as i64;
            for (row, line) in pixels_of_it.chunks_exact(*own).enumerate() {
                for (column, &covered) in line.iter().enumerate() {
                    title.cover(left + column as i64, top + row as i64, covered);
                }
            }
        }
        title
    }

    fn cover(&mut self, x: i64, y: i64, covered: u8) {
        if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y))
            && x < self.size.0
            && y < self.size.1
        {
            let to = &mut self.coverage[y * self.size.0 + x];
            *to = to.saturating_add(covered);
        }
    }
}

/// Pixels as a compositor takes them: BGRA whose colours are multiplied by their alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub size: (u32, u32),
    pub bytes: Vec<u8>,
}

impl Pixels {
    fn new(width: i32, height: i32, scale: f64) -> Pixels {
        let side = |side: i32| (f64::from(side) * scale).round().max(1.) as u32;
        let size = (side(width), side(height));
        Pixels { size, bytes: vec![0; (size.0 * size.1 * 4) as usize] }
    }

    /// Puts `colour` over the pixels of these columns and rows, as much as `covers` says for the middle of each.
    fn paint(
        &mut self,
        (left, right): (f32, f32),
        (top, bottom): (f32, f32),
        (colour, alpha): (u32, f32),
        covers: impl Fn(f32, f32) -> f32,
    ) {
        let within = |from: f32, to: f32, side: u32| from.floor().max(0.) as u32..(to.ceil().max(0.) as u32).min(side);
        let [_, r, g, b] = colour.to_be_bytes().map(f32::from);
        for y in within(top, bottom, self.size.1) {
            for x in within(left, right, self.size.0) {
                let alpha = alpha * covers(x as f32 + 0.5, y as f32 + 0.5).clamp(0., 1.);
                let at = ((y * self.size.0 + x) * 4) as usize;
                for (to, own) in self.bytes[at..at + 4].iter_mut().zip([b, g, r, 255.]) {
                    *to = (own * alpha + f32::from(*to) * (1. - alpha)).round() as u8;
                }
            }
        }
    }
}

/// How much of a pixel is covered whose middle is as far from an edge as this. It is less than zero within.
fn within(distance: f32) -> f32 {
    0.5 - distance
}

/// The way from (x, y) to the line from `a` to `b`.
fn to_line((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - a.0 - along * dx).hypot(y - a.1 - along * dy)
}

/// The way from (x, y) to a rectangle from (0, 0) to `size` whose upper corners are round. It is less than zero within.
fn to_window((x, y): (f32, f32), (width, height): (f32, f32), radius: f32) -> f32 {
    let radius = if y < radius { radius } else { 0. };
    let (dx, dy) = ((x - width / 2.).abs() - width / 2. + radius, (y - height / 2.).abs() - height / 2. + radius);
    dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - radius
}

/// The bar with its title and buttons.
pub fn bar(look: &Look, buttons: &Buttons, title: &Title) -> Pixels {
    const EVERYWHERE: (f32, f32) = (0., f32::MAX);
    let mut pixels = Pixels::new(look.width, HEIGHT, look.scale);
    let scale = look.scale as f32;
    let (width, height) = (pixels.size.0 as f32, pixels.size.1 as f32);
    let ground = match (look.dark, look.active) {
        (false, true) => 0xffffff,
        (false, false) => 0xfafafb,
        (true, true) => 0x2e2e32,
        (true, false) => 0x222226,
    };
    let (ink, faded) = (if look.dark { 0xffffff } else { 0x000006 }, if look.active { 1. } else { 0.5 });
    let strength = faded * if look.dark { 1. } else { 0.8 };
    // Below the bar the window goes on.
    let radius = if look.filled { 0. } else { RADIUS * scale };
    pixels.paint(EVERYWHERE, EVERYWHERE, (ground, 1.), |x, y| within(to_window((x, y), (width, height * 9.), radius)));
    let line = scale.round().max(1.);
    pixels.paint(EVERYWHERE, (height - line, height), (ink, 0.07), |_, _| 1.);

    let (from, to) = buttons.room(look.width as f32);
    let (from, to) = ((from * scale).ceil(), (to * scale).floor());
    let own = title.size.0 as f32;
    // In the middle of the bar, or as near to it as the buttons let it, and cut where it is too long.
    let left = ((width - own) / 2.).round().min(to - own).max(from);
    let top = ((height - title.size.1 as f32) / 2.).round();
    let cover = |x: f32, y: f32| {
        let covered = title.coverage[(y - top) as usize * title.size.0 + (x - left) as usize];
        // It fades where it is cut.
        let fades = if own > to - from { ((to - x) / (12. * scale)).min(1.) } else { 1. };
        f32::from(covered) / 255. * fades
    };
    if to > from {
        pixels.paint((left, (left + own).min(to)), (top, top + title.size.1 as f32), (ink, strength), cover);
    }

    let middle_row = height / 2.;
    for (button, middle) in buttons.places(look.width as f32) {
        let (x, y) = ((middle * scale).round(), middle_row.round());
        let shade = match look.over {
            Some((over, true)) if over == button => 0.3,
            Some((over, false)) if over == button => 0.15,
            _ => 0.1,
        };
        let around = |radius: f32| ((x - radius - 1., x + radius + 1.), (y - radius - 1., y + radius + 1.));
        let (columns, rows) = around(BUTTON * scale);
        pixels.paint(columns, rows, (ink, shade * faded), |px, py| within((px - x).hypot(py - y) - BUTTON * scale));
        let (arm, half) = (4. * scale, 0.8 * scale);
        let (columns, rows) = around(6. * scale);
        pixels.paint(columns, rows, (ink, strength), |px, py| {
            let at = (px - x, py - y);
            let square = |side: f32| (to_window((at.0 + side, at.1 + side), (side * 2., side * 2.), 0.)).abs() - half;
            within(match button {
                Button::Close => {
                    to_line(at, (-arm, -arm), (arm, arm)).min(to_line(at, (-arm, arm), (arm, -arm))) - half
                }
                Button::Minimize => to_line(at, (-arm, arm), (arm, arm)) - half,
                Button::Maximize if look.maximized => square(arm * 0.7),
                Button::Maximize => square(arm),
            })
        });
    }
    pixels
}

/// A side of the shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Above the window and below it, with the corners.
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];

    /// Its place and its size around a window of this size, from the upper left corner of that.
    pub fn place(self, (width, height): (i32, i32)) -> ((i32, i32), (i32, i32)) {
        let wide = (width + 2 * SHADOW, SHADOW);
        // The round corners show some of what is below them.
        let round = RADIUS as i32;
        match self {
            Side::Top => ((-SHADOW, -SHADOW), (wide.0, wide.1 + round)),
            Side::Bottom => ((-SHADOW, height), wide),
            Side::Left => ((-SHADOW, round), (SHADOW, (height - round).max(1))),
            Side::Right => ((width, round), (SHADOW, (height - round).max(1))),
        }
    }
}

/// The shadow at a side of a window of this size in points. It has a pixel for each point, as it has no edge.
pub fn shadow(side: Side, window: (i32, i32), active: bool) -> Pixels {
    let ((left, top), (width, height)) = side.place(window);
    let mut pixels = Pixels::new(width, height, 1.);
    let size = (window.0 as f32, window.1 as f32);
    let most = if active { 0.32 } else { 0.18 };
    // It falls down a little, and a thin line goes around the window itself.
    let covers = |x: f32, y: f32| {
        let (x, y) = (x + left as f32, y + top as f32);
        let own = to_window((x, y), size, RADIUS);
        let far = (to_window((x, y - 3.), size, RADIUS) / (SHADOW as f32 - 3.)).clamp(0., 1.);
        let line = if own < 1. { 0.15 } else { 0. };
        // What the window covers is left out, as its corners are seen through.
        if own < -1. { 0. } else { most * (1. - far).powi(3) + line }
    };
    pixels.paint((0., f32::MAX), (0., f32::MAX), (0, 1.), covers);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look =
        Look { width: 400, scale: 1., dark: false, active: true, filled: false, maximized: false, over: None };

    fn title() -> Title {
        Title { scale: 1., size: (4, 3), coverage: vec![255; 12] }
    }

    /// The pixel at a place as alpha, red, green and blue.
    fn at(pixels: &Pixels, x: u32, y: u32) -> u32 {
        let at = ((y * pixels.size.0 + x) * 4) as usize;
        u32::from_le_bytes(*pixels.bytes[at..].first_chunk().unwrap())
    }

    #[test]
    fn a_setting_says_which_buttons_there_are() {
        let all = Buttons::read("appmenu:minimize,maximize,close");
        assert_eq!((all.left.len(), all.right.len()), (0, 3));
        let places = [399., 380., 345., 308., 280., 5.].map(|x| all.at(400., x));
        let (minimize, maximize, close) = (Some(Button::Minimize), Some(Button::Maximize), Some(Button::Close));
        assert_eq!(places, [close, close, maximize, minimize, None, None]);
        let mac = Buttons::read("close,minimize:");
        assert_eq!([0., 40., 80., 399.].map(|x| mac.at(400., x)), [close, minimize, None, None]);
        assert_eq!(mac.room(400.), (80., 394.));
        assert_eq!(Buttons::read(""), Buttons { left: vec![], right: vec![] });
    }

    #[test]
    fn a_bar_has_round_corners_a_title_in_its_middle_and_buttons_that_light_up() {
        let buttons = Buttons::read(":close");
        let plain = bar(&LOOK, &buttons, &title());
        assert_eq!(plain.size, (400, 37));
        assert_eq!((at(&plain, 0, 0), at(&plain, 399, 0)), (0, 0), "nothing is outside of the corners");
        assert_eq!(
            (at(&plain, 12, 0), at(&plain, 0, 12), at(&plain, 100, 10)),
            (0xffff_ffff, 0xffff_ffff, 0xffff_ffff)
        );
        assert_eq!(at(&plain, 200, 18), 0xff33_3338, "the ink of the title");
        assert_eq!(at(&plain, 206, 18), 0xffff_ffff);
        let button = |look: Look| at(&bar(&look, &buttons, &title()), 382, 9) & 0xff;
        let lit =
            [None, Some((Button::Close, false)), Some((Button::Close, true))].map(|over| button(Look { over, ..LOOK }));
        assert!(lit[0] > lit[1] && lit[1] > lit[2], "{lit:x?}");
        let filled = bar(&Look { filled: true, ..LOOK }, &buttons, &title());
        assert_eq!(at(&filled, 0, 0), 0xffff_ffff);
        assert_eq!(bar(&Look { scale: 1.5, ..LOOK }, &buttons, &title()).size, (600, 56));
    }

    #[test]
    fn a_title_that_is_too_long_is_cut_before_the_buttons() {
        let long = Title { size: (900, 3), coverage: vec![255; 2700], ..title() };
        let buttons = Buttons::read(":close");
        let bar = bar(&LOOK, &buttons, &long);
        assert_eq!(at(&bar, 10, 18), 0xff33_3338);
        assert_eq!(at(&bar, 358, 18), 0xffff_ffff);
        // A window that is narrower than its buttons has no title.
        let _ = super::bar(&Look { width: 20, ..LOOK }, &buttons, &long);
    }

    #[test]
    fn the_shadow_goes_around_the_window_and_fades() {
        for window in [(400, 300), (1, 1)] {
            for side in Side::ALL {
                let (_, (width, height)) = side.place(window);
                assert_eq!(shadow(side, window, true).size, (width as u32, height as u32));
            }
        }
        let alpha = |pixels: &Pixels, x, y| at(pixels, x, y) >> 24;
        let left = shadow(Side::Left, (400, 300), true);
        let row: Vec<u32> = (0..SHADOW as u32).map(|x| alpha(&left, x, 150)).collect();
        assert!(row[0] <= 2 && row.is_sorted() && *row.last().unwrap() > 60, "{row:?}");
        assert!(alpha(&shadow(Side::Left, (400, 300), false), 20, 150) < row[20]);
        let top = shadow(Side::Top, (400, 300), true);
        assert_eq!(alpha(&top, 200, SHADOW as u32 + 5), 0, "the bar is there");
        assert!(alpha(&top, SHADOW as u32, SHADOW as u32) > 20, "a corner is seen through");
    }

    #[test]
    fn the_title_is_drawn_in_the_font_of_the_system() {
        let title = Title::new("Title \u{44f}", 2.);
        let ink: usize = title.coverage.iter().map(|&covered| usize::from(covered > 128)).sum();
        assert!(title.size.0 > 60 && title.size.0 < 120 && title.size.1 > 25, "{:?}", title.size);
        assert!(ink > 200, "{ink}");
        assert_eq!(Title::new("", 1.).size.0, 2);
    }
}
