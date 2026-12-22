//! The text system on a system that has one font, whose glyphs are the numbers of their characters.

use organza::text::ShapedGlyph;

use super::*;

/// A font whose letters are 10 units wide of 20, and which lacks the characters above U+3000, or the one that fills in
/// for it from U+4000 on.
#[derive(PartialEq)]
enum Plain {
    Usual,
    FillsIn,
}

impl Font for Plain {
    fn measures(&self) -> Measures {
        Measures { units_per_em: 20, ascent: 15., descent: 5., space: (32, 10) }
    }

    fn style(&self) -> Style {
        Style { weight: 400, italic: false }
    }

    fn glyphs(&self, codes: &[u32], to: &mut Vec<u16>) {
        let lacks = |code| code > 0x3000 && *self == Plain::Usual;
        to.extend(codes.iter().map(|&code| if lacks(code) { 0 } else { code as u16 }));
    }

    fn plan(&self) -> Option<SimplePlan> {
        None
    }

    /// Every letter but the space is a square of 10 units.
    fn outline(&self, glyph: u16, to: &mut Vec<Step>) {
        if glyph == 32 {
            return;
        }
        let point = |x, y| outline::Point { x, y };
        to.extend([Step::Move(point(0., 0.)), Step::Line(point(10., 0.)), Step::Line(point(10., 10.))]);
        to.extend([Step::Line(point(0., 10.)), Step::Line(point(0., 0.))]);
    }

    fn is_coloured(&self, _: u16) -> bool {
        false
    }

    fn picture(&self, _: u16, _: f32, _: usize, _: &mut Raster) -> Option<Picture> {
        None
    }

    fn release(&mut self) {}
}

/// Gives each letter its glyph, and takes the letters of Hebrew for one direction and those of Latin for the other.
struct Alone;

impl System for Alone {
    type Font = Plain;

    fn font(&mut self, _: Option<&str>, _: Style) -> Option<Plain> {
        Some(Plain::Usual)
    }

    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis) {
        let hidden = |unit: u16| unit < 32;
        let leftward = |unit: u16| (0x590..0x600).contains(&unit);
        for (i, &unit) in text.units.iter().enumerate() {
            to.scripts.push((i + 1, shape::RunScript { number: 0, hidden: hidden(unit) }));
            let base = u8::from(text.rtl);
            let level = if leftward(unit) { 1 } else { 2 * base };
            to.levels.push((i + 1, level));
        }
    }

    fn fallback(
        &mut self,
        text: Paragraph<'_>,
        units: Range<usize>,
        _: usize,
        _: Style,
        _: bool,
    ) -> (usize, Option<Plain>) {
        let fills_in = text.units[units.clone()].iter().all(|&unit| unit >= 0x4000);
        (units.len(), fills_in.then_some(Plain::FillsIn))
    }

    fn app_font_with(&mut self, _: &[u32], _: Style) -> Option<Plain> {
        None
    }

    fn shape(&mut self, units: &[u16], _: &Run, _: &Plain, to: &mut Vec<Glyph>) -> bool {
        let glyph = |(i, &id): (usize, &u16)| Glyph { id, advance: 10., along: 0., up: 0., cluster: i as u32 };
        to.extend(units.iter().enumerate().map(glyph));
        true
    }

    fn release(&mut self) {}
}

/// An atlas that has room for a few glyphs, side by side.
#[derive(Default)]
struct Row {
    used: usize,
    pixels: Vec<Vec<u8>>,
    lost: bool,
}

const ROOM: usize = 100;

impl Atlas for Row {
    fn allocate(&mut self, width: usize, _: usize) -> Room {
        if self.used + width > ROOM {
            return Room::Full;
        }
        self.used += width;
        Room::At(self.used - width, 0)
    }

    fn write(&mut self, _: usize, _: usize, _: usize, _: usize, pixels: &[u8]) {
        self.pixels.push(pixels.to_vec());
    }

    fn release(&mut self) {
        *self = Row::default();
    }

    fn start_over_if_full(&mut self) -> bool {
        *self = Row::default();
        true
    }

    fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }
}

fn text() -> Text<Alone, Row> {
    Text::new(Alone, (Rc::default(), Rc::default()))
}

/// The glyphs of `source` at 20 pixels to an em, each as its character, and where they are.
fn seen(source: &str) -> (String, Vec<f32>, Vec<u32>) {
    let mut text = text();
    let font = text.font(&FontSpec::default());
    let glyphs = text.shape(font, 20., source).glyphs;
    let letter = |g: &ShapedGlyph| char::from_u32(g.id.into()).unwrap();
    (
        glyphs.iter().map(letter).collect(),
        glyphs.iter().map(|g| g.x).collect(),
        glyphs.iter().map(|g| g.cluster).collect(),
    )
}

#[test]
fn runs_are_put_in_the_order_they_are_seen_in() {
    let (letters, places, bytes) = seen("ab \u{5d0}\u{5d1} c");
    assert_eq!(letters, "ab \u{5d1}\u{5d0} c");
    assert_eq!(places, [0., 10., 20., 30., 40., 50., 60.]);
    assert_eq!(bytes, [0, 1, 2, 5, 3, 7, 8]);
    assert_eq!(seen("\u{5d0}bc").0, "bc\u{5d0}", "a text that starts to the left runs there as a whole");
}

#[test]
fn a_mark_and_the_letter_under_it_are_one_group_and_a_break_has_no_width() {
    let (letters, places, bytes) = seen("e\u{301}\r\nx");
    assert_eq!((letters.as_str(), &bytes[..]), ("e\u{301} x", &[0, 0, 4, 5][..]));
    assert_eq!(places, [0., 10., 20., 20.]);
}

#[test]
fn a_font_that_fills_in_is_set_like_the_one_that_it_fills_in_for() {
    let mut text = text();
    for (tabular, ligatures) in [(false, true), (true, true), (false, false), (true, false)] {
        let font = text.font(&FontSpec { tabular, ligatures, ..FontSpec::default() });
        // The second time it is remembered which font it is.
        for _ in 0..2 {
            let glyphs = text.shape(font, 20., "a\u{4e00}").glyphs;
            assert_eq!((glyphs[0].id, glyphs[1].id, glyphs[0].font), (0x61, 0x4e00, font));
            let (face, features) = (glyphs[1].font.0 >> 2, faces::features_of(glyphs[1].font));
            assert_eq!((face != font.0 >> 2, features), (true, faces::features_of(font)));
        }
    }
}

#[test]
fn a_tab_goes_to_the_next_stop() {
    assert_eq!(seen("a\tb\t\tc").1, [0., 10., 40., 50., 80., 120.]);
}

#[test]
fn a_glyph_that_found_no_room_is_drawn_when_the_atlas_started_over() {
    let mut text = text();
    let font = text.font(&FontSpec::default());
    let key = |glyph| GlyphKey { font, glyph, size_bits: 80f32.to_bits(), scale_bits: 1f32.to_bits(), subpixel: 0 };
    assert_eq!(text.glyph(key(97)).map(|glyph| glyph.atlas), Some([0, 0, 40, 40]));
    assert!(text.glyph(key(98)).is_some() && !text.out_of_room());
    assert_eq!(text.glyph(key(32)), None);
    assert!(!text.out_of_room(), "a space needs no room");
    assert_eq!(text.glyph(key(99)), None);
    assert!(text.out_of_room() && !text.out_of_room());
    text.start_over();
    assert_eq!(text.glyph(key(99)).map(|glyph| glyph.atlas), Some([0, 0, 40, 40]));
    assert_eq!(text.drawn().0, 2, "the space and the last letter");
}

#[test]
fn maps_use_the_hasher_of_the_workspace() {
    fn fast<K, V>(_: &FastMap<K, V>) {}
    let text = text();
    fast(&text.by_spec);
    fast(&text.glyphs);
}
