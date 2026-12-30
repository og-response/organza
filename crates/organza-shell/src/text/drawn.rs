//! Text of a system that draws a text and says how wide it is, but names no glyphs: a browser with its canvas, Android
//! with its `Paint`. Such a system has the fonts, shapes every script and draws it. All else is that of [`crate::text`].
//!
//! The glyphs here are texts:
//!
//! - A character with its marks, an emoji, a sign of Chinese: each is one glyph. Two letters stand as far apart as the
//!   system sets them, which it is asked once for each pair.
//! - A word of a script whose letters take the shape of their neighbours, as those of Arabic and Hindi do. The word is
//!   one picture. Its other characters are glyphs without ink, each at its place, so that a caret finds them.
//!
//! A font may differ by its size. So each size is a font of its own here.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;

use organza::font_tables::SimplePlan;
use organza::hash::FastMap;

use super::directions::Directions;
use super::faces::{Features, Measures, Style};
use super::layers::Picture;
use super::outline::{Bounds, Step};
use super::raster::Raster;
use super::shape::{self, Analysis, Glyph, Groups, Paragraph, Run, RunScript};
use super::{MOST_MASK, System};

/// The design units of an em. The system gives pixels, and the shared code wants units.
const UNITS: f32 = 1000.;

/// The size that a font without one is measured at.
const USUAL: f32 = 16.;

/// What the system does for a text. It knows its fonts by numbers.
pub trait Drawer: 'static {
    /// The number of the font of `family`, or of the system's own for none, at `size` pixels to an em.
    fn font(family: Option<&str>, style: Style, size: f32) -> u32;

    /// How far it reaches above the baseline and below it, in pixels.
    fn reach(font: u32) -> [f32; 2];

    /// How wide `text` is, in pixels.
    fn width(font: u32, text: &str) -> f32;

    /// Draws `text` larger by `scale` and further to the right by `shift`. Returns where its pixels are: left, top,
    /// right and bottom, from the start of the baseline. `None` when it has none, or a side longer than `most`.
    fn picture(font: u32, text: &str, scale: f32, shift: f32, most: usize) -> Option<[i32; 4]>;

    /// Writes the pixels that were drawn last: how much each is covered, or their premultiplied `colours`.
    fn pixels(colours: bool, to: &mut [u8]);
}

/// The text of a system that draws it.
pub struct Drawn<D> {
    codes: Vec<u32>,
    directions: Directions,
    system: PhantomData<D>,
}

impl<D> Default for Drawn<D> {
    fn default() -> Drawn<D> {
        Drawn { codes: Vec::new(), directions: Directions::default(), system: PhantomData }
    }
}

/// A font of the system, at a size.
pub struct Font<D>(Rc<Named>, PhantomData<D>);

impl<D> Clone for Font<D> {
    fn clone(&self) -> Font<D> {
        Font(self.0.clone(), PhantomData)
    }
}

struct Named {
    /// The family that was asked for. `None`: the system's own.
    family: Option<Rc<str>>,
    style: Style,
    size: f32,
    /// The number that the system knows it by.
    number: u32,
    glyphs: RefCell<Glyphs>,
    /// How wide the widest digit is.
    digit: Cell<Option<f32>>,
}

/// The texts that are glyphs, and what the system said of them.
#[derive(Default)]
struct Glyphs {
    texts: Vec<Rc<str>>,
    /// How wide each is, in pixels.
    widths: Vec<f32>,
    numbers: FastMap<Rc<str>, u16>,
    /// How much closer two of them stand.
    pairs: FastMap<(u16, u16), f32>,
}

impl<D> PartialEq for Font<D> {
    fn eq(&self, other: &Font<D>) -> bool {
        let (a, b) = (&self.0, &other.0);
        Rc::ptr_eq(a, b) || (a.size.to_bits(), a.style, &a.family) == (b.size.to_bits(), b.style, &b.family)
    }
}

impl<D: Drawer> Font<D> {
    fn new(family: Option<Rc<str>>, style: Style, size: f32) -> Font<D> {
        let number = D::font(family.as_deref(), style, size);
        let (glyphs, digit) = Default::default();
        let font = Font(Rc::new(Named { family, style, size, number, glyphs, digit }), PhantomData);
        // The first glyph is a space: what has no ink of its own takes it.
        font.glyph(" ");
        font
    }

    /// The glyph that `text` is.
    fn glyph(&self, text: &str) -> u16 {
        let glyphs = &mut *self.0.glyphs.borrow_mut();
        if let Some(&glyph) = glyphs.numbers.get(text) {
            return glyph;
        }
        // Beyond as many words as a font can have glyphs the next ones show nothing. A page is far from it.
        let Ok(glyph) = u16::try_from(glyphs.texts.len()) else { return SPACE };
        let text: Rc<str> = text.into();
        glyphs.widths.push(D::width(self.0.number, &text));
        glyphs.texts.push(text.clone());
        glyphs.numbers.insert(text, glyph);
        glyph
    }

    fn text(&self, glyph: u16) -> Option<Rc<str>> {
        self.0.glyphs.borrow().texts.get(usize::from(glyph)).cloned()
    }

    fn width(&self, glyph: u16) -> f32 {
        self.0.glyphs.borrow().widths[usize::from(glyph)]
    }

    /// How much further from `a` the letter `b` stands than its width says.
    fn between(&self, a: u16, b: u16) -> f32 {
        if let Some(&far) = self.0.glyphs.borrow().pairs.get(&(a, b)) {
            return far;
        }
        let [Some(one), Some(other)] = [a, b].map(|glyph| self.text(glyph)) else { return 0. };
        // These two are drawn as one glyph in many fonts, whose width says nothing of theirs.
        let far = if one.starts_with('f') && other.starts_with(['f', 'i', 'j', 'l', 't']) {
            0.
        } else {
            let far = D::width(self.0.number, &[&*one, &*other].concat()) - self.width(a) - self.width(b);
            // The system rounds the sum of two numbers.
            if far.abs() < 0.01 { 0. } else { far }
        };
        self.0.glyphs.borrow_mut().pairs.insert((a, b), far);
        far
    }

    /// How wide the widest digit is.
    fn digit(&self) -> f32 {
        self.0.digit.get().unwrap_or_else(|| {
            let widths = ('0'..='9').map(|digit| self.width(self.glyph(digit.encode_utf8(&mut [0; 4]))));
            let widest = widths.fold(0., f32::max);
            self.0.digit.set(Some(widest));
            widest
        })
    }

    /// Has the system draw `glyph` at `size` pixels to an em, `shift` further to the right.
    fn draw(&self, glyph: u16, size: f32, shift: f32, most: usize) -> Option<Bounds> {
        let text = self.text(glyph).filter(|text| !text.trim().is_empty())?;
        let bounds = D::picture(self.0.number, &text, size / self.0.size, shift, most);
        bounds.map(|[left, top, right, bottom]| Bounds { left, top, right, bottom })
    }
}

/// The glyph without ink.
const SPACE: u16 = 0;

impl<D: Drawer> super::Font for Font<D> {
    const DRAWS: bool = true;

    fn measures(&self) -> Measures {
        let unit = UNITS / self.0.size;
        let [ascent, descent] = D::reach(self.0.number).map(|far| far * unit);
        let space = (SPACE, (self.width(SPACE) * unit).round() as i32);
        Measures { units_per_em: UNITS as u16, ascent, descent, space }
    }

    fn style(&self) -> Style {
        self.0.style
    }

    /// The system finds a font for every character by itself, so this one has them all.
    fn glyphs(&self, codes: &[u32], to: &mut Vec<u16>) {
        to.resize(to.len() + codes.len(), 1);
    }

    fn plan(&self) -> Option<SimplePlan> {
        None
    }

    fn outline(&self, _: u16, _: &mut Vec<Step>) {}

    fn is_coloured(&self, glyph: u16) -> bool {
        self.text(glyph).is_some_and(|text| is_emoji(&text))
    }

    fn coverage(&self, glyph: u16, size: f32, shift: f32, raster: &mut Raster) -> Option<Bounds> {
        let bounds = self.draw(glyph, size, shift, MOST_MASK)?;
        raster.coverage.clear();
        raster.coverage.resize(bounds.width() * bounds.height(), 0);
        D::pixels(false, &mut raster.coverage);
        Some(bounds)
    }

    fn picture(&self, glyph: u16, size: f32, most: usize, _: &mut Raster) -> Option<Picture> {
        let bounds = self.draw(glyph, size, 0., most)?;
        let mut pixels = vec![0; bounds.width() * bounds.height() * 4];
        D::pixels(true, &mut pixels);
        Some(Picture { bounds, pixels })
    }

    fn release(&mut self) {}
}

/// Whether the group `text` is drawn in colours.
fn is_emoji(text: &str) -> bool {
    if text.contains('\u{fe0e}') {
        return false;
    }
    let first = text.chars().next().unwrap_or(' ');
    text.contains(['\u{fe0f}', '\u{20e3}']) || shape::is_emoji(first.into())
}

/// Whether `c` looks the same whatever stands near it. All others are drawn by the word.
fn stands_alone(c: char) -> bool {
    matches!(c, '\0'..='\u{5ff}' | '\u{10a0}'..='\u{10ff}' | '\u{1e00}'..='\u{2fff}' | '\u{3000}'..='\u{a4ff}'
        | '\u{a640}'..='\u{a69f}' | '\u{a700}'..='\u{a7ff}' | '\u{ac00}'..='\u{d7a3}' | '\u{e000}'..='\u{fb4f}'
        | '\u{fe10}'..='\u{fe6f}' | '\u{ff00}'..='\u{ffff}' | '\u{1d400}'..='\u{1d7ff}' | '\u{1f000}'..='\u{3ffff}')
}

/// Whether letters like `c` stand closer to some letters than to others.
fn is_kerned(c: char) -> bool {
    matches!(c, '!'..='\u{5ff}' | '\u{10a0}'..='\u{10ff}' | '\u{1e00}'..='\u{1fff}' | '\u{2010}'..='\u{203a}')
}

/// Characters that are seen as one: their units, and their text.
struct Group {
    start: usize,
    text: String,
}

impl Group {
    fn first(&self) -> char {
        self.text.chars().next().unwrap_or(' ')
    }
}

/// The groups of `units`.
fn groups(units: &[u16]) -> Vec<Group> {
    let (mut groups, mut all, mut at) = (Groups::default(), Vec::<Group>::new(), 0);
    for c in char::decode_utf16(units.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)) {
        match all.last_mut() {
            Some(last) if groups.joins(c) => last.text.push(c),
            None if groups.joins(c) => {}
            _ => all.push(Group { start: at, text: c.into() }),
        }
        at += c.len_utf16();
    }
    all
}

impl<D: Drawer> Font<D> {
    /// Adds the glyphs of a word whose letters take the shape of their neighbours.
    fn shape_word(&self, word: &[Group], leftward: bool, unit: f32, to: &mut Vec<Glyph>) {
        let mut text = String::new();
        // How wide the word is up to the end of each group.
        let mut before = 0.;
        let first = to.len();
        for group in word {
            text.push_str(&group.text);
            let until = D::width(self.0.number, &text).max(before);
            let advance = (until - before) * unit;
            to.push(Glyph { id: SPACE, advance, along: 0., up: 0., cluster: group.start as u32 });
            before = until;
        }
        // The picture starts at the left end of the word.
        let at = if leftward { to.len() - 1 } else { first };
        to[at].id = self.glyph(&text);
    }

    /// Adds the glyphs of `units`.
    fn shape(&self, units: &[u16], leftward: bool, features: Features, to: &mut Vec<Glyph>) {
        let unit = UNITS / self.0.size;
        let groups = groups(units);
        let mut at = 0;
        let mut before: Option<(u16, usize)> = None;
        while at < groups.len() {
            let group = &groups[at];
            let first = group.first();
            if !stands_alone(first) {
                let end = groups[at..].iter().position(|group| stands_alone(group.first()));
                let end = end.map_or(groups.len(), |far| at + far);
                self.shape_word(&groups[at..end], leftward, unit, to);
                (at, before) = (end, None);
                continue;
            }
            let id = self.glyph(&group.text);
            let kerned = is_kerned(first);
            if let Some((other, place)) = before.filter(|_| kerned && !features.apart) {
                // The space between two letters is a part of the first.
                to[place].advance += self.between(other, id) * unit;
            }
            let (mut advance, mut along) = (self.width(id), 0.);
            let is_figure = features.tabular && first.is_ascii_digit();
            if is_figure {
                let widest = self.digit();
                along = (widest - advance) / 2.;
                advance = widest;
            }
            before = (kerned && !is_figure).then_some((id, to.len()));
            let cluster = group.start as u32;
            to.push(Glyph { id, advance: advance * unit, along: along * unit, up: 0., cluster });
            at += 1;
        }
    }
}

/// Adds a stretch that ends at `end` to `list`, or makes the last one longer when it is of the same `kind`.
fn extend<T: PartialEq>(list: &mut Vec<(usize, T)>, end: usize, kind: T) {
    match list.last_mut() {
        Some(last) if last.1 == kind => last.0 = end,
        _ => list.push((end, kind)),
    }
}

impl<D: Drawer> System for Drawn<D> {
    type Font = Font<D>;

    const BY_SIZE: bool = true;

    fn font(&mut self, name: Option<&str>, style: Style) -> Option<Font<D>> {
        Some(Font::new(name.map(Into::into), style, USUAL))
    }

    fn at_size(&mut self, font: &Font<D>, size: f32) -> Option<Font<D>> {
        (size != font.0.size).then(|| Font::new(font.0.family.clone(), font.0.style, size))
    }

    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis) {
        self.codes.clear();
        let codes = char::decode_utf16(text.units.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
        self.codes.extend(codes.map(u32::from));
        let levels = if text.mixed { self.directions.levels(&self.codes, text.rtl) } else { &[] };
        let mut at = 0;
        for (i, &code) in self.codes.iter().enumerate() {
            at += if code > 0xFFFF { 2 } else { 1 };
            // The system splits a text by its scripts itself.
            extend(&mut to.scripts, at, RunScript { number: 0, hidden: matches!(code, 0..0x20 | 0x7F..0xA0) });
            if let Some(&level) = levels.get(i) {
                extend(&mut to.levels, at, level);
            }
        }
    }

    /// The system does it by itself.
    fn fallback(
        &mut self,
        _: Paragraph<'_>,
        units: Range<usize>,
        _: usize,
        _: Style,
        _: bool,
    ) -> (usize, Option<Font<D>>) {
        (units.len(), None)
    }

    fn app_font_with(&mut self, _: &[u32], _: Style) -> Option<Font<D>> {
        None
    }

    fn shape(&mut self, units: &[u16], run: &Run, font: &Font<D>, to: &mut Vec<Glyph>) -> bool {
        font.shape(units, run.leftward(), run.features(), to);
        true
    }

    fn release(&mut self) {
        *self = Drawn::default();
    }
}

#[cfg(test)]
mod tests {
    use organza::text::{FontSpec, ShapedRun, TextBackend};

    use super::*;
    use crate::atlas::{Atlas, Kind};
    use crate::text::Text;

    /// A system whose characters are 8 pixels wide, and a `V` after an `A` one closer to it.
    struct Eight;

    impl Drawer for Eight {
        fn font(_: Option<&str>, _: Style, _: f32) -> u32 {
            0
        }

        fn reach(_: u32) -> [f32; 2] {
            [12., 4.]
        }

        fn width(_: u32, text: &str) -> f32 {
            text.chars().count() as f32 * 8. - text.matches("AV").count() as f32
        }

        fn picture(_: u32, _: &str, _: f32, _: f32, _: usize) -> Option<[i32; 4]> {
            None
        }

        fn pixels(_: bool, _: &mut [u8]) {}
    }

    fn text() -> Text<Drawn<Eight>, Atlas> {
        Text::new(Drawn::default(), (Atlas::shared(Kind::Mask), Atlas::shared(Kind::Colour)))
    }

    /// The text of each glyph, its place and the byte it stands for.
    fn seen(text: &mut Text<Drawn<Eight>, Atlas>, spec: &FontSpec, shown: &str) -> Vec<(String, f32, u32)> {
        let font = text.font(spec);
        let run: ShapedRun = text.shape(font, 16., shown);
        let glyphs = run.glyphs.iter().map(|glyph| {
            let font = &text.faces.get(glyph.font).unwrap().font;
            (font.text(glyph.id).unwrap().to_string(), (glyph.x * 100.).round() / 100., glyph.cluster)
        });
        glyphs.collect()
    }

    fn plain(shown: &str) -> Vec<(String, f32, u32)> {
        seen(&mut text(), &FontSpec::default(), shown)
    }

    fn glyphs(expected: &[(&str, f32, u32)]) -> Vec<(String, f32, u32)> {
        expected.iter().map(|&(text, x, cluster)| (text.into(), x, cluster)).collect()
    }

    #[test]
    fn letters_are_glyphs_and_two_that_stand_closer_are_moved() {
        assert_eq!(plain("ab"), glyphs(&[("a", 0., 0), ("b", 8., 1)]));
        assert_eq!(plain("AVA"), glyphs(&[("A", 0., 0), ("V", 7., 1), ("A", 15., 2)]));
        let apart = FontSpec { ligatures: false, ..FontSpec::default() };
        assert_eq!(seen(&mut text(), &apart, "AV"), glyphs(&[("A", 0., 0), ("V", 8., 1)]), "spaced letters");
        assert_eq!(plain("\u{4e2d}\u{6587}"), glyphs(&[("\u{4e2d}", 0., 0), ("\u{6587}", 8., 3)]));
    }

    #[test]
    fn a_letter_with_its_marks_and_an_emoji_of_several_parts_are_one_glyph() {
        assert_eq!(plain("e\u{301}x"), glyphs(&[("e\u{301}", 0., 0), ("x", 16., 3)]));
        let family = "\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(plain(family), glyphs(&[(family, 0., 0)]));
        assert!(is_emoji(family) && is_emoji("\u{2764}\u{fe0f}") && is_emoji("1\u{fe0f}\u{20e3}"));
        assert!(!is_emoji("a") && !is_emoji("\u{2764}") && !is_emoji("\u{231a}\u{fe0e}"));
    }

    #[test]
    fn a_word_of_joined_letters_is_one_picture_at_its_left_end_and_the_caret_finds_each_letter() {
        // Three letters of Arabic, which run to the left.
        let word = "\u{633}\u{644}\u{645}";
        assert_eq!(plain(word), glyphs(&[(word, 0., 4), (" ", 8., 2), (" ", 16., 0)]));
        // Two of Hindi, which run to the right.
        let word = "\u{928}\u{92e}";
        assert_eq!(plain(&format!("a {word}")), glyphs(&[("a", 0., 0), (" ", 8., 1), (word, 16., 2), (" ", 24., 5)]));
        // Letters of Hebrew stand alone, and run to the left.
        assert_eq!(plain("\u{5d0}\u{5d1}"), glyphs(&[("\u{5d1}", 0., 2), ("\u{5d0}", 8., 0)]));
    }

    #[test]
    fn each_size_is_a_font_of_its_own_and_is_asked_for_once() {
        let mut text = text();
        let font = text.font(&FontSpec::default());
        let [small, large, again] = [12., 24., 12.].map(|size| text.shape(font, size, "a").glyphs[0].font);
        assert_eq!(small, again);
        assert_ne!(small, large);
    }
}
