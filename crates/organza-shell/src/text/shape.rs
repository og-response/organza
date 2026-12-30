//! Shapes any text: splits it into runs, asks the system for the glyphs of each, and puts them in the order they are
//! seen in.
//!
//! - A text is split where a paragraph ends: at a line feed and the other separators of Unicode's algorithm of
//!   directions. A separator stays in the run as a glyph without ink or width, so that whoever breaks lines finds it.
//! - A paragraph is split into groups, the characters that are seen as one: a letter with its marks, an emoji of
//!   several parts, a flag. A group is in one font, and all its glyphs are of its first character.
//! - The font that fills in for a group does not depend on the groups near it, so the system is asked once for each.
//! - A run is the characters of one font, one script and one direction. Its glyphs come in the order of the text,
//!   with their advances in the design units of the font.
//! - A tab goes to the next multiple of four spaces. The other control characters, and the marks that only say how to
//!   set a text, have no ink and no width.

use std::ops::Range;

use organza::hash::FastMap;
use organza::order::{key_of, sort_by_key};
use organza::text::{FontId, ShapedGlyph, ShapedRun};

use super::faces::{Face, Faces, Features, Style, features_of, set_like};
use super::words::Words;
use super::{Font, System};

/// The most groups whose font is remembered. After more of them it starts over.
const MAX_CHOSEN: usize = 1 << 12;

/// The most UTF-16 units of a run. DirectWrite numbers the glyphs of a run with 16 bits.
pub(super) const MAX_RUN: usize = 4096;

/// The most units whose memory is kept after a text is shaped. A longer text, such as a large file in an input,
/// gives its memory back.
const MAX_KEPT: usize = 1 << 14;

/// The spaces between two stops of the tabs.
const TAB: f64 = 4.;

/// A text without separators, as the system is given it.
#[derive(Clone, Copy, Debug)]
pub struct Paragraph<'a> {
    /// Its UTF-16 units.
    pub units: &'a [u16],
    /// Whether it runs to the left as a whole.
    pub rtl: bool,
    /// Whether some of it may run to the left.
    pub mixed: bool,
}

/// The script of some characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunScript {
    /// The system's number of it.
    pub number: u32,
    /// Whether the characters have no glyphs of their own, as control characters have not.
    pub hidden: bool,
}

/// What the system says of a paragraph: the unit after the end of each stretch, and its script or its level of
/// direction. What it does not say is taken for text of no script in the direction of the paragraph.
#[derive(Debug, Default)]
pub struct Analysis {
    /// The stretches of one script.
    pub scripts: Vec<(usize, RunScript)>,
    /// Those of one direction. An odd level runs to the left.
    pub levels: Vec<(usize, u8)>,
}

/// Characters of one font, script and direction, and their glyphs.
#[derive(Clone, Debug)]
pub struct Run {
    /// The UTF-16 units of the paragraph.
    pub units: Range<usize>,
    /// The font of all of them.
    pub font: FontId,
    /// Their script.
    pub script: RunScript,
    /// The level of direction: odd is right to left.
    pub level: u8,
    /// Its glyphs in the shaper's list, in the order of the text.
    pub glyphs: Range<usize>,
}

impl Run {
    /// Whether it runs to the left.
    pub fn leftward(&self) -> bool {
        self.level % 2 == 1
    }

    /// The features it is set with.
    pub fn features(&self) -> Features {
        features_of(self.font)
    }
}

/// A glyph of a run, in design units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// Its number in the font.
    pub id: u16,
    /// How far the next glyph is from it.
    pub advance: f32,
    /// How far it is drawn from its place, in the direction of the run.
    pub along: f32,
    /// How far it is drawn above the baseline.
    pub up: f32,
    /// What it is made from: the first unit of its cluster in the run when the system gives it, then the first byte
    /// of the group.
    pub cluster: u32,
}

/// The memory of the paragraph being shaped, and what is kept of those before.
#[derive(Default)]
pub struct Shaper {
    /// The paragraph in UTF-16, and the first byte of the group of each unit.
    units: Vec<u16>,
    groups: Vec<u32>,
    /// Its characters, and the unit each starts at.
    codes: Vec<u32>,
    starts: Vec<u32>,
    analysis: Analysis,
    /// Whether the paragraph as a whole runs to the left, and whether any character may.
    rtl: bool,
    mixed: bool,
    /// The glyph of each character in the font asked for.
    own: Vec<u16>,
    /// Where each stretch of one font ends, and the font.
    spans: Vec<(usize, FontId)>,
    /// The font of the system for each group that another one lacked, `None` when none has it, and the key of the
    /// group looked for last.
    chosen: FastMap<Box<[u32]>, Option<FontId>>,
    key: Vec<u32>,
    /// The runs of the paragraph shaped last, in the order of the text, and their glyphs.
    pub(super) runs: Vec<Run>,
    pub(super) glyphs: Vec<Glyph>,
    /// The runs in the order they are seen in.
    order: Vec<usize>,
    words: Words,
    /// Whether the words of this text are kept.
    keep: bool,
}

impl Shaper {
    /// Writes the glyphs of `text` at `size` to `out`, whose glyphs are empty, and its width. With `keep` its words
    /// are kept for the texts after it.
    #[allow(clippy::too_many_arguments)]
    pub fn shape<S: System>(
        &mut self,
        system: &mut S,
        faces: &mut Faces<S::Font>,
        font: FontId,
        size: f32,
        text: &str,
        keep: bool,
        out: &mut ShapedRun,
    ) {
        self.keep = keep;
        let mut x = 0.;
        let mut rest = 0..text.len();
        while !rest.is_empty() {
            let start = rest.start;
            let end = text[rest.clone()].find(is_separator).map_or(text.len(), |at| start + at);
            if start < end {
                x = self.paragraph(system, faces, font, size, &text[start..end], start, x, out);
            }
            let separator = text[end..].chars().next();
            rest.start = end + separator.map_or(0, char::len_utf8);
            // A carriage return before a line feed is one break with it.
            if separator.is_some() && !text[end..].starts_with("\r\n") {
                let id = faces.get(font).map_or(0, |face| face.measures.space.0);
                out.glyphs.push(ShapedGlyph { id, x: x as f32, y: 0., cluster: end as u32, font });
            }
        }
        out.width = x as f32;
        if !out.glyphs.is_sorted_by(|a, b| a.x <= b.x) {
            sort_by_key(&mut out.glyphs, |g| key_of(g.x));
        }
        if self.units.capacity() > MAX_KEPT {
            self.forget();
            system.release();
        }
    }

    /// Gives back all that can be made again.
    pub fn release(&mut self) {
        (self.chosen, self.key, self.words) = Default::default();
        self.forget();
    }

    /// Gives back the memory of the paragraph.
    fn forget(&mut self) {
        (self.units, self.groups, self.codes, self.starts, self.own) = Default::default();
        (self.spans, self.runs, self.glyphs, self.order, self.analysis) = Default::default();
    }

    /// The units whose memory is kept, the groups whose font is, and the words.
    pub fn kept(&self) -> [usize; 3] {
        [self.units.capacity(), self.chosen.capacity(), self.words.len()]
    }

    /// Shapes `text`, which has no separators and starts at `byte` of the whole, and writes its glyphs from `x` on.
    /// Returns where it ends.
    #[allow(clippy::too_many_arguments)]
    fn paragraph<S: System>(
        &mut self,
        system: &mut S,
        faces: &mut Faces<S::Font>,
        font: FontId,
        size: f32,
        text: &str,
        byte: usize,
        x: f64,
        out: &mut ShapedRun,
    ) -> f64 {
        self.read(text, byte);
        self.mixed = text.chars().any(runs_left);
        self.rtl = self.mixed && starts_left(text);
        self.analysis.scripts.clear();
        self.analysis.levels.clear();
        system.analyse(paragraph(&self.units, self.rtl, self.mixed), &mut self.analysis);
        self.choose_fonts(system, faces, font);
        self.split();
        self.glyphs.clear();
        let mut runs = std::mem::take(&mut self.runs);
        for run in &mut runs {
            let Some(face) = faces.get(run.font) else { continue };
            run.glyphs = self.shape_run(system, run, face);
        }
        self.runs = runs;
        self.place(faces, size, x, out)
    }

    /// Fills the lists of the paragraph's units and characters.
    fn read(&mut self, text: &str, byte: usize) {
        self.units.clear();
        self.groups.clear();
        self.codes.clear();
        self.starts.clear();
        let mut groups = Groups::default();
        let mut group = byte as u32;
        for (at, c) in text.char_indices() {
            if !groups.joins(c) {
                group = (byte + at) as u32;
            }
            self.starts.push(self.units.len() as u32);
            self.codes.push(c.into());
            self.units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            self.groups.resize(self.units.len(), group);
        }
        self.starts.push(self.units.len() as u32);
    }

    /// Finds the font of each group: the one asked for if it has its characters, else what the system chooses.
    fn choose_fonts<S: System>(&mut self, system: &mut S, faces: &mut Faces<S::Font>, font: FontId) {
        self.spans.clear();
        let Some(face) = faces.get(font) else { return };
        self.own.clear();
        face.font.glyphs(&self.codes, &mut self.own);
        // A character that the system said nothing of has the glyph for none.
        self.own.resize(self.codes.len(), 0);
        let style = face.style;
        let plain = |code: u32| code != VARIATION_16 && !is_emoji(code);
        if self.own.iter().zip(&self.codes).all(|(&g, &c)| g != 0 && plain(c)) {
            self.spans.push((self.units.len(), font));
            return;
        }
        let mut at = 0;
        while at < self.codes.len() {
            let (end, need) = self.group(at);
            // The groups after it with the same need are asked for together.
            let mut last = end;
            while last < self.codes.len() {
                let (next, other) = self.group(last);
                if other != need {
                    break;
                }
                last = next;
            }
            if need == Need::Nothing {
                self.push_span(last, font);
            } else {
                self.fall_back(system, faces, font, style, at..last, need == Need::Emoji);
            }
            at = last;
        }
    }

    /// The end of the group of the character `at`.
    fn group_end(&self, at: usize) -> usize {
        let group = |i: usize| self.groups[self.starts[i] as usize];
        let first = group(at);
        (at..self.codes.len()).find(|&i| group(i) != first).unwrap_or(self.codes.len())
    }

    /// The end of the group of the character `at`, and what it needs of another font.
    fn group(&self, at: usize) -> (usize, Need) {
        let end = self.group_end(at);
        let codes = &self.codes[at..end];
        let picture = char::from_u32(codes[0]).is_some_and(is_picture) || codes.contains(&KEYCAP);
        let emoji = is_emoji(codes[0]) && !codes.contains(&VARIATION_15);
        let need = if emoji || picture && codes.contains(&VARIATION_16) {
            Need::Emoji
        } else if codes.iter().zip(&self.own[at..end]).all(|(&c, &glyph)| glyph != 0 || shows_nothing(c)) {
            Need::Nothing
        } else {
            Need::Other
        };
        (end, need)
    }

    /// Ends a stretch of `font` before the character `end`, together with the one before it if that is the same.
    fn push_span(&mut self, end: usize, font: FontId) {
        let end = self.starts[end] as usize;
        match self.spans.last_mut() {
            Some(last) if last.1 == font => last.0 = end,
            _ => self.spans.push((end, font)),
        }
    }

    /// Finds fonts for the characters `range`, which `font` of that `style` lacks or should not draw.
    fn fall_back<S: System>(
        &mut self,
        system: &mut S,
        faces: &mut Faces<S::Font>,
        font: FontId,
        style: Style,
        range: Range<usize>,
        emoji: bool,
    ) {
        let of = u32::from(style.weight) << 2 | u32::from(style.italic) << 1 | u32::from(emoji);
        let mut at = range.start;
        while at < range.end {
            let group = at..self.group_end(at);
            let (end, found) = match self.remembered(of, group.clone()) {
                Some(found) => (group.end, found),
                None => {
                    let whole = paragraph(&self.units, self.rtl, self.mixed);
                    let units = self.starts[at] as usize..self.starts[range.end] as usize;
                    let first = self.starts[group.end] as usize;
                    let (length, found) = system.fallback(whole, units, first, style, emoji);
                    let found = found.map(|font| faces.number(font, Features::default()));
                    // The characters whose units the answer is about, at least one.
                    let until = self.starts[at] + length as u32;
                    let end = self.starts.partition_point(|&start| start < until).clamp(at + 1, range.end);
                    self.remember(of, at..end, found);
                    (end, found)
                }
            };
            match found {
                Some(found) => self.push_span(end, set_like(found, font)),
                None => self.fall_back_to_app(system, faces, font, style, at..end),
            }
            at = end;
        }
    }

    /// The font that the system chose before for the characters `group`. `of` stands for what else it depends on.
    fn remembered(&mut self, of: u32, group: Range<usize>) -> Option<Option<FontId>> {
        self.key.clear();
        self.key.push(of);
        self.key.extend_from_slice(&self.codes[group]);
        self.chosen.get(&self.key[..]).copied()
    }

    /// Remembers that the system chose `found` for each group that lies in `range`.
    fn remember(&mut self, of: u32, range: Range<usize>, found: Option<FontId>) {
        let mut at = range.start;
        while at < range.end {
            let end = self.group_end(at);
            if end <= range.end && self.remembered(of, at..end).is_none() {
                if self.chosen.len() == MAX_CHOSEN {
                    self.chosen.clear();
                }
                self.chosen.insert(self.key[..].into(), found);
            }
            at = end;
        }
    }

    /// Finds a font of the app for each group of `range`, which no font of the system has. A group that no font has
    /// at all stays in `font`, which draws its sign for a character it lacks.
    fn fall_back_to_app<S: System>(
        &mut self,
        system: &mut S,
        faces: &mut Faces<S::Font>,
        font: FontId,
        style: Style,
        range: Range<usize>,
    ) {
        let mut at = range.start;
        while at < range.end {
            let end = self.group(at).0.min(range.end);
            let own = |&(&code, &glyph): &(&u32, &u16)| glyph != 0 || shows_nothing(code);
            let found = if self.codes[at..end].iter().zip(&self.own[at..end]).all(|pair| own(&pair)) {
                None
            } else {
                let codes: Vec<u32> = self.codes[at..end].iter().copied().filter(|&c| !shows_nothing(c)).collect();
                system.app_font_with(&codes, style)
            };
            let found = found.map_or(font, |found| set_like(faces.number(found, Features::default()), font));
            self.push_span(end, found);
            at = end;
        }
    }

    /// Cuts the paragraph into runs, at the end of each font, script and direction.
    fn split(&mut self) {
        let Analysis { scripts, levels } = &self.analysis;
        let length = self.units.len();
        self.runs.clear();
        let (mut span, mut script, mut level) = (0, 0, 0);
        let mut at = 0;
        while at < length {
            while self.spans.get(span).is_some_and(|s| s.0 <= at) {
                span += 1;
            }
            while scripts.get(script).is_some_and(|s| s.0 <= at) {
                script += 1;
            }
            while levels.get(level).is_some_and(|l| l.0 <= at) {
                level += 1;
            }
            let Some(&(font_end, font)) = self.spans.get(span) else { break };
            let (script_end, script) = scripts.get(script).copied().unwrap_or((length, RunScript::default()));
            let (level_end, level) = levels.get(level).copied().unwrap_or((length, u8::from(self.rtl)));
            let mut end = font_end.min(script_end).min(level_end).min(length);
            if script.hidden {
                // Tabs have runs of their own.
                let tab = |unit: usize| self.units[unit] == u16::from(b'\t');
                end = (at + 1..end).find(|&next| tab(next) != tab(at)).unwrap_or(end);
            }
            if end - at > MAX_RUN {
                end = self.cut(at, at + MAX_RUN);
            }
            self.runs.push(Run { units: at..end, font, script, level, glyphs: 0..0 });
            at = end;
        }
    }

    /// Where to cut a run that is too long, from `start` to `most` at most: after its last space, or else before its
    /// last group.
    fn cut(&self, start: usize, most: usize) -> usize {
        let space = self.units[start..most].iter().rposition(|&unit| unit == u16::from(b' '));
        let group = || (start + 1..most).rev().find(|&at| self.groups[at] != self.groups[at - 1]);
        // A group that long is cut between two characters.
        let character = || self.starts[..].partition_point(|&at| at as usize <= most) - 1;
        space.map(|at| start + at + 1).or_else(group).unwrap_or_else(|| self.starts[character()] as usize)
    }

    /// Writes the glyphs of `run` to the end of the list, and returns their place in it.
    fn shape_run<S: System>(&mut self, system: &mut S, run: &Run, face: &Face<S::Font>) -> Range<usize> {
        let first = self.glyphs.len();
        let units = &self.units[run.units.clone()];
        let groups = &self.groups[run.units.clone()];
        let in_text = |glyph: &Glyph| Glyph { cluster: groups[glyph.cluster as usize], ..*glyph };
        let hidden = run.script.hidden;
        if !hidden
            && self.keep
            && let Some(word) = self.words.find(run, units)
        {
            self.glyphs.extend(word.iter().map(in_text));
            return first..self.glyphs.len();
        }
        if hidden || !system.shape(units, run, &face.font, &mut self.glyphs) {
            // One glyph with no ink for each character.
            self.glyphs.truncate(first);
            let [from, to] =
                [run.units.start, run.units.end].map(|unit| self.starts.partition_point(|&s| (s as usize) < unit));
            for &start in &self.starts[from..to] {
                let cluster = self.groups[start as usize];
                self.glyphs.push(Glyph { id: face.measures.space.0, advance: 0., along: 0., up: 0., cluster });
            }
            return first..self.glyphs.len();
        }
        if self.keep {
            self.words.keep(&self.glyphs[first..]);
        }
        self.glyphs[first..].iter_mut().for_each(|glyph| *glyph = in_text(glyph));
        first..self.glyphs.len()
    }

    /// Writes the glyphs of the paragraph to `out` where they are seen, from `x` on, and returns where they end.
    fn place<F: Font>(&mut self, faces: &Faces<F>, size: f32, x: f64, out: &mut ShapedRun) -> f64 {
        visual_order(&self.runs, &mut self.order);
        out.glyphs.reserve(self.glyphs.len());
        let mut pen = x;
        for &index in &self.order {
            let run = &self.runs[index];
            let Some(face) = faces.get(run.font) else { continue };
            let scale = face.scale(size);
            let glyphs = &self.glyphs[run.glyphs.clone()];
            if run.script.hidden && self.units[run.units.start] == u16::from(b'\t') {
                for glyph in glyphs {
                    out.glyphs.push(ShapedGlyph {
                        id: glyph.id,
                        x: pen as f32,
                        y: 0.,
                        cluster: glyph.cluster,
                        font: run.font,
                    });
                    let stop = TAB * f64::from(face.measures.space.1 as f32 * scale);
                    if stop > 0. {
                        pen = x + (((pen - x) / stop).floor() + 1.) * stop;
                    }
                }
                continue;
            }
            let left = run.leftward();
            for i in 0..glyphs.len() {
                // A run to the left is seen from its last glyph, and its offsets go to the left too.
                let glyph = if left { glyphs[glyphs.len() - 1 - i] } else { glyphs[i] };
                let offset = f64::from(glyph.along * scale);
                let x = if left { pen - offset } else { pen + offset };
                let y = glyph.up * scale;
                out.glyphs.push(ShapedGlyph { id: glyph.id, x: x as f32, y, cluster: glyph.cluster, font: run.font });
                pen += f64::from(glyph.advance * scale);
            }
        }
        pen
    }
}

/// The paragraph of `units`, without a borrow of the shaper as a whole.
fn paragraph(units: &[u16], rtl: bool, mixed: bool) -> Paragraph<'_> {
    Paragraph { units, rtl, mixed }
}

/// What a group needs of a font other than the one asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Need {
    Nothing,
    /// Its characters.
    Other,
    /// The look of an emoji.
    Emoji,
}

/// The marks after a character that ask for its look in a text and for its emoji, and the one that puts it on a key.
const VARIATION_15: u32 = 0xFE0E;
const VARIATION_16: u32 = 0xFE0F;
const KEYCAP: u32 = 0x20E3;

/// Whether `c` ends a paragraph: the separators that the algorithm of directions splits on.
pub(super) fn is_separator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}')
}

/// Whether a font need not have `code`, since it shows nothing by itself: a control character, a joiner, a mark of
/// direction, a variation selector, a tag.
pub fn shows_nothing(code: u32) -> bool {
    matches!(code, 0..0x20 | 0x7F..0xA0 | 0xAD | 0x34F | 0x61C | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E
        | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF)
}

/// Finds the groups of characters that are seen as one.
#[derive(Default)]
pub struct Groups {
    before: Option<char>,
    /// How many letters of flags come one after another before this character.
    flags: usize,
}

impl Groups {
    /// Whether `c` belongs to the group of the character before it.
    pub fn joins(&mut self, c: char) -> bool {
        let before = self.before.replace(c);
        let flag = |c: char| matches!(c, '\u{1f1e6}'..='\u{1f1ff}');
        let odd = self.flags % 2 == 1;
        self.flags = if flag(c) { self.flags + 1 } else { 0 };
        let Some(before) = before else { return false };
        let mark = matches!(c,
            // The marks of every script, the joiners and the variation selectors.
            '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}' | '\u{302a}'..='\u{302f}' | '\u{3099}' | '\u{309a}' | '\u{ff9e}' | '\u{ff9f}'
            | '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}'
            // The colours of skin and the tags of flags.
            | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}' | '\u{e0100}'..='\u{e01ef}');
        // A mark after a control character stands alone.
        (mark && !before.is_control()) || (flag(c) && odd) || (before == '\u{200d}' && is_picture(c))
    }
}

/// Whether `c` may be a part of an emoji that is joined from several.
fn is_picture(c: char) -> bool {
    matches!(c, '\u{a9}' | '\u{ae}' | '\u{203c}'..='\u{2bff}' | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}'
        | '\u{1f000}'..='\u{1faff}')
}

/// Whether the character `code` is an emoji without a mark that asks for it.
pub fn is_emoji(code: u32) -> bool {
    code >= 0x231A
        && matches!(code,
            0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653
            | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA
            | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E
            | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 | 0x1F004
            | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F1E6..=0x1F1FF | 0x1F201 | 0x1F21A | 0x1F22F
            | 0x1F232..=0x1F236 | 0x1F238..=0x1F23A | 0x1F250..=0x1F251 | 0x1F300..=0x1F320 | 0x1F32D..=0x1F335
            | 0x1F337..=0x1F37C | 0x1F37E..=0x1F393 | 0x1F3A0..=0x1F3CA | 0x1F3CF..=0x1F3D3 | 0x1F3E0..=0x1F3F0
            | 0x1F3F4 | 0x1F3F8..=0x1F43E | 0x1F440 | 0x1F442..=0x1F4FC | 0x1F4FF..=0x1F53D | 0x1F54B..=0x1F54E
            | 0x1F550..=0x1F567 | 0x1F57A | 0x1F595..=0x1F596 | 0x1F5A4 | 0x1F5FB..=0x1F64F | 0x1F680..=0x1F6C5
            | 0x1F6CC | 0x1F6D0..=0x1F6D2 | 0x1F6D5..=0x1F6D7 | 0x1F6DC..=0x1F6DF | 0x1F6EB..=0x1F6EC
            | 0x1F6F4..=0x1F6FC | 0x1F7E0..=0x1F7EB | 0x1F7F0 | 0x1F90C..=0x1F93A | 0x1F93C..=0x1F945
            | 0x1F947..=0x1F9FF | 0x1FA70..=0x1FAFF)
}

/// Whether `c` is of a script that runs to the left, or turns the direction of a text.
fn runs_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

/// Whether the first letter of `text` is of a script that runs to the left. A part that is set apart by its own marks
/// of direction does not count.
fn starts_left(text: &str) -> bool {
    let mut apart = 0usize;
    for c in text.chars() {
        match c {
            '\u{2066}'..='\u{2068}' => apart += 1,
            '\u{2069}' => apart = apart.saturating_sub(1),
            '\u{200f}' if apart == 0 => return true,
            '\u{200e}' if apart == 0 => return false,
            c if apart == 0 && c.is_alphabetic() => return runs_left(c),
            _ => {}
        }
    }
    false
}

/// Writes the places of `runs` to `order` as they are seen from left to right: from the highest level down to the
/// lowest odd one, every stretch of that level and above is turned around.
fn visual_order(runs: &[Run], order: &mut Vec<usize>) {
    order.clear();
    order.extend(0..runs.len());
    let highest = runs.iter().map(|run| run.level).max().unwrap_or(0);
    for level in (1..=highest).rev() {
        let mut at = 0;
        while at < runs.len() {
            let end = (at..runs.len()).find(|&i| runs[order[i]].level < level).unwrap_or(runs.len());
            order[at..end].reverse();
            at = end + 1;
        }
    }
}
