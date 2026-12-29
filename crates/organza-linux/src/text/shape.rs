//! The scripts, the directions and the glyphs of a text.
//!
//! The advances are in the design units of the font: HarfBuzz gives whole ones when the font is as large as its em has
//! units.

use std::ops::Range;

use organza_shell::text::System;
use organza_shell::text::directions::Directions;
use organza_shell::text::faces::{Features, Style};
use organza_shell::text::script::Script;
use organza_shell::text::shape::{Analysis, Glyph, Paragraph, Run, RunScript, shows_nothing};

use super::font::Font;
use super::fonts::Fonts;
use crate::sys::harfbuzz::{self, Buffer, Feature, tag};

/// The features that differ from those that HarfBuzz has on, for each of [`Features`].
const TABULAR: Feature = Feature::new(*b"tnum", true);
const APART: [Feature; 2] = [Feature::new(*b"liga", false), Feature::new(*b"clig", false)];

/// The list for `features`.
fn list(features: Features) -> &'static [Feature] {
    const ALL: [Feature; 3] = [TABULAR, APART[0], APART[1]];
    match (features.tabular, features.apart) {
        (false, false) => &[],
        (true, false) => &ALL[..1],
        (true, true) => &ALL,
        (false, true) => &ALL[1..],
    }
}

const LATIN: u32 = tag(*b"Latn");
/// The scripts of characters that are of that of the letters near them.
const COMMON: u32 = tag(*b"Zyyy");
const INHERITED: u32 = tag(*b"Zinh");

/// The fonts, and the memory that text is shaped in.
pub struct Libraries {
    pub fonts: Fonts,
    library: &'static harfbuzz::Functions,
    buffer: Buffer,
    codes: Vec<u32>,
    directions: Directions,
}

impl Libraries {
    pub fn new(fonts: Fonts) -> Libraries {
        let library = harfbuzz::library().expect("the library that the fonts are opened with");
        Libraries { fonts, library, buffer: Buffer::new(library), codes: Vec::new(), directions: Directions::default() }
    }

    /// The script of a character, `None` for one of that of the letters near it. The letters of simple text have
    /// theirs without a call.
    fn script(&self, code: u32) -> Option<u32> {
        match char::from_u32(code).filter(|_| code < 0x500).and_then(Script::of) {
            Some(Script::Common) if code < 0x300 => None,
            Some(Script::Latin) => Some(LATIN),
            Some(Script::Greek) => Some(tag(*b"Grek")),
            _ => Some(harfbuzz::script(self.library, code)).filter(|&script| script != COMMON && script != INHERITED),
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

/// The characters of `units`. One that is cut in half is replaced, as a font would draw it.
fn codes(units: &[u16]) -> impl Iterator<Item = u32> {
    char::decode_utf16(units.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER).into())
}

/// How many units `code` has.
fn units_of(code: u32) -> usize {
    if code > 0xFFFF { 2 } else { 1 }
}

/// Gives the kerning between two glyphs to the first one alone. The table `kern` of a font has the library give each a
/// half, and shift the second one. What is drawn stays where it is.
fn kern_before(infos: &[harfbuzz::Info], positions: &mut [harfbuzz::Position]) {
    for next in 1..infos.len() {
        let shift = positions[next].x_offset;
        if infos[next - 1].cluster != infos[next].cluster && positions[next].y_offset == 0 {
            positions[next - 1].x_advance += shift;
            positions[next].x_advance -= shift;
            positions[next].x_offset = 0;
        }
    }
}

impl System for Libraries {
    type Font = Font;

    fn font(&mut self, name: Option<&str>, style: Style) -> Option<Font> {
        self.fonts.font(name, style)
    }

    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis) {
        self.codes.clear();
        self.codes.extend(codes(text.units));
        // The characters before the first letter are of its script. A text without one is of the Latin script, for
        // which more fonts have figures of one width than for none.
        let first = self.codes.iter().find_map(|&code| self.script(code));
        let (mut script, mut at) = (first.unwrap_or(LATIN), 0);
        for &code in &self.codes {
            at += units_of(code);
            let hidden = matches!(code, 0..0x20 | 0x7F..0xA0);
            script = self.script(code).unwrap_or(script);
            extend(&mut to.scripts, at, RunScript { number: if hidden { 0 } else { script }, hidden });
        }
        if text.mixed {
            let levels = self.directions.levels(&self.codes, text.rtl);
            let mut at = 0;
            for (&code, &level) in self.codes.iter().zip(levels) {
                at += units_of(code);
                extend(&mut to.levels, at, level);
            }
        }
    }

    fn fallback(
        &mut self,
        text: Paragraph<'_>,
        units: Range<usize>,
        first: usize,
        style: Style,
        emoji: bool,
    ) -> (usize, Option<Font>) {
        let group = units.start..first;
        self.codes.clear();
        self.codes.extend(codes(&text.units[group.clone()]).filter(|&code| !shows_nothing(code)));
        (group.len(), self.fonts.fallback(&self.codes, style, emoji))
    }

    fn app_font_with(&mut self, codes: &[u32], style: Style) -> Option<Font> {
        self.fonts.app_font_with(codes, style)
    }

    fn shape(&mut self, units: &[u16], run: &Run, font: &Font, to: &mut Vec<Glyph>) -> bool {
        let leftward = run.leftward();
        let shaped = self.buffer.shape(&font.font, units, run.script.number, leftward, list(run.features()));
        let Some((infos, positions)) = shaped else { return false };
        kern_before(infos, positions);
        let glyph = |(info, position): (&harfbuzz::Info, &harfbuzz::Position)| Glyph {
            id: info.glyph as u16,
            advance: position.x_advance as f32,
            // It is to the right, whichever way the run goes.
            along: if leftward { -position.x_offset } else { position.x_offset } as f32,
            up: position.y_offset as f32,
            cluster: info.cluster,
        };
        let glyphs = infos.iter().zip(&*positions).map(glyph);
        // The library gives them as they are seen.
        if leftward {
            to.extend(glyphs.rev())
        } else {
            to.extend(glyphs)
        }
        true
    }

    fn release(&mut self) {
        self.buffer = Buffer::new(self.library);
        (self.codes, self.directions) = Default::default();
        self.fonts.release();
    }
}
