//! Text in a browser. The browser has the fonts, shapes every script and draws it, into a canvas that nobody sees. All
//! else is that of [`organza_shell::text`].
//!
//! A browser says how wide a text is and draws it, but it names no glyphs. So the glyphs here are texts:
//!
//! - A character with its marks, an emoji, a sign of Chinese: each is one glyph. Two letters stand as far apart as the
//!   browser sets them, which it is asked once for each pair.
//! - A word of a script whose letters take the shape of their neighbours, as those of Arabic and Hindi do. The word is
//!   one picture. Its other characters are glyphs without ink, each at its place, so that a caret finds them.
//!
//! A font of a browser may differ by its size, as those of a system do. So each size is a font of its own here.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use organza::font_tables::SimplePlan;
use organza::hash::FastMap;
use organza_shell::text::directions::Directions;
use organza_shell::text::faces::{Features, Measures, Style};
use organza_shell::text::layers::Picture;
use organza_shell::text::outline::{Bounds, Step};
use organza_shell::text::raster::Raster;
use organza_shell::text::shape::{Analysis, Glyph, Groups, Paragraph, Run, RunScript};
use organza_shell::text::{MOST_MASK, System};

use crate::sys;

/// The design units of an em. The browser gives pixels, and the shared code wants units.
const UNITS: f32 = 1000.;

/// The size that a font without one is measured at.
const USUAL: f32 = 16.;

/// The fonts of the page.
#[derive(Default)]
pub struct Browser {
    codes: Vec<u32>,
    directions: Directions,
}

/// A font as CSS names it, at a size.
#[derive(Clone)]
pub struct Font(Rc<Named>);

struct Named {
    /// The families in the words of CSS.
    families: Rc<str>,
    style: Style,
    size: f32,
    /// The number that the script knows it by.
    number: u32,
    glyphs: RefCell<Glyphs>,
    /// How wide the widest digit is.
    digit: Cell<Option<f32>>,
}

/// The texts that are glyphs, and what the browser said of them.
#[derive(Default)]
struct Glyphs {
    texts: Vec<Rc<str>>,
    /// How wide each is, in pixels.
    widths: Vec<f32>,
    numbers: FastMap<Rc<str>, u16>,
    /// How much closer two of them stand.
    pairs: FastMap<(u16, u16), f32>,
}

impl PartialEq for Font {
    fn eq(&self, other: &Font) -> bool {
        let (a, b) = (&self.0, &other.0);
        Rc::ptr_eq(a, b) || (a.size.to_bits(), a.style, &a.families) == (b.size.to_bits(), b.style, &b.families)
    }
}

/// The families for a font asked for by `name`, in the words of CSS.
fn families(name: Option<&str>) -> String {
    let Some(name) = name else { return "system-ui, sans-serif".into() };
    let quoted: String = name.chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect();
    let lower = name.to_lowercase();
    let is_mono = ["mono", "menlo", "consolas", "courier", "code"].iter().any(|part| lower.contains(part));
    let others = if is_mono { "ui-monospace, monospace" } else { "system-ui, sans-serif" };
    format!("\"{quoted}\", {others}")
}

impl Font {
    fn new(families: Rc<str>, style: Style, size: f32) -> Font {
        let slant = if style.italic { "italic " } else { "" };
        let number = sys::font(&format!("{slant}{} {size}px {families}", style.weight));
        let (glyphs, digit) = Default::default();
        let font = Font(Rc::new(Named { families, style, size, number, glyphs, digit }));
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
        glyphs.widths.push(sys::width(self.0.number, &text));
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
            let far = sys::width(self.0.number, &[&*one, &*other].concat()) - self.width(a) - self.width(b);
            // The browser rounds the sum of two numbers.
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

    /// Has the browser draw `glyph` at `size` pixels to an em, `shift` further to the right.
    fn draw(&self, glyph: u16, size: f32, shift: f32, most: usize) -> Option<Bounds> {
        let text = self.text(glyph).filter(|text| !text.trim().is_empty())?;
        let bounds = sys::picture(self.0.number, &text, size / self.0.size, shift, most);
        bounds.map(|[left, top, right, bottom]| Bounds { left, top, right, bottom })
    }
}

/// The glyph without ink.
const SPACE: u16 = 0;

impl organza_shell::text::Font for Font {
    const DRAWS: bool = true;

    fn measures(&self) -> Measures {
        let unit = UNITS / self.0.size;
        let [ascent, descent] = sys::reach(self.0.number).map(|far| far * unit);
        let space = (SPACE, (self.width(SPACE) * unit).round() as i32);
        Measures { units_per_em: UNITS as u16, ascent, descent, space }
    }

    fn style(&self) -> Style {
        self.0.style
    }

    /// The browser finds a font for every character by itself, so this one has them all.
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
        sys::pixels(false, &mut raster.coverage);
        Some(bounds)
    }

    fn picture(&self, glyph: u16, size: f32, most: usize, _: &mut Raster) -> Option<Picture> {
        let bounds = self.draw(glyph, size, 0., most)?;
        let mut pixels = vec![0; bounds.width() * bounds.height() * 4];
        sys::pixels(true, &mut pixels);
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
    text.contains(['\u{fe0f}', '\u{20e3}']) || organza_shell::text::shape::is_emoji(first.into())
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

impl Font {
    /// Adds the glyphs of a word whose letters take the shape of their neighbours.
    fn shape_word(&self, word: &[Group], leftward: bool, unit: f32, to: &mut Vec<Glyph>) {
        let mut text = String::new();
        // How wide the word is up to the end of each group.
        let mut before = 0.;
        let first = to.len();
        for group in word {
            text.push_str(&group.text);
            let until = sys::width(self.0.number, &text).max(before);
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

impl System for Browser {
    type Font = Font;

    const BY_SIZE: bool = true;

    fn font(&mut self, name: Option<&str>, style: Style) -> Option<Font> {
        Some(Font::new(families(name).into(), style, USUAL))
    }

    fn at_size(&mut self, font: &Font, size: f32) -> Option<Font> {
        (size != font.0.size).then(|| Font::new(font.0.families.clone(), font.0.style, size))
    }

    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis) {
        self.codes.clear();
        let codes = char::decode_utf16(text.units.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
        self.codes.extend(codes.map(u32::from));
        let levels = if text.mixed { self.directions.levels(&self.codes, text.rtl) } else { &[] };
        let mut at = 0;
        for (i, &code) in self.codes.iter().enumerate() {
            at += if code > 0xFFFF { 2 } else { 1 };
            // The browser splits a text by its scripts itself.
            extend(&mut to.scripts, at, RunScript { number: 0, hidden: matches!(code, 0..0x20 | 0x7F..0xA0) });
            if let Some(&level) = levels.get(i) {
                extend(&mut to.levels, at, level);
            }
        }
    }

    /// The browser does it by itself.
    fn fallback(
        &mut self,
        _: Paragraph<'_>,
        units: Range<usize>,
        _: usize,
        _: Style,
        _: bool,
    ) -> (usize, Option<Font>) {
        (units.len(), None)
    }

    fn app_font_with(&mut self, _: &[u32], _: Style) -> Option<Font> {
        None
    }

    fn shape(&mut self, units: &[u16], run: &Run, font: &Font, to: &mut Vec<Glyph>) -> bool {
        font.shape(units, run.leftward(), run.features(), to);
        true
    }

    fn release(&mut self) {
        *self = Browser::default();
    }
}

#[cfg(test)]
mod tests {
    use organza::text::{FontSpec, ShapedRun, TextBackend};
    use organza_shell::atlas::{Atlas, Kind};
    use organza_shell::text::Text;

    use super::*;

    fn text() -> Text<Browser, Atlas> {
        Text::new(Browser::default(), (Atlas::shared(Kind::Mask), Atlas::shared(Kind::Colour)))
    }

    /// The text of each glyph, its place and the byte it stands for.
    fn seen(text: &mut Text<Browser, Atlas>, spec: &FontSpec, shown: &str) -> Vec<(String, f32, u32)> {
        let font = text.font(spec);
        let run: ShapedRun = text.shape(font, 16., shown);
        let glyphs = run.glyphs.iter().map(|glyph| {
            let font = &text.faces.get(glyph.font).unwrap().font;
            (font.text(glyph.id).unwrap().to_string(), (glyph.x * 100.).round() / 100., glyph.cluster)
        });
        glyphs.collect()
    }

    /// Outside of a browser each character is 8 pixels wide.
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

    #[test]
    fn a_family_is_quoted_and_has_others_behind_it() {
        assert_eq!(families(None), "system-ui, sans-serif");
        assert_eq!(families(Some("Inter\"; x")), "\"Inter; x\", system-ui, sans-serif");
        assert_eq!(families(Some("SF Mono")), "\"SF Mono\", ui-monospace, monospace");
    }
}
