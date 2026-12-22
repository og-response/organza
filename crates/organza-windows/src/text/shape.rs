//! Shapes any text with DirectWrite's analyzer: splits it into runs, asks for the glyphs of each, and puts them in
//! the order they are seen in.
//!
//! - A text is split where a paragraph ends: at a line feed and the other separators of Unicode's algorithm of
//!   directions. A separator stays in the run as a glyph without ink or width, so that whoever breaks lines finds it.
//! - A paragraph is split into groups, the characters that are seen as one: a letter with its marks, an emoji of
//!   several parts, a flag. A group is in one font, and all its glyphs are of its first character.
//! - The font that fills in for a group does not depend on the groups near it, so the system is asked once for each.
//! - A run is the characters of one font, one script and one direction. Its glyphs come in the order of the text,
//!   with their advances in the design units of the font: DirectWrite's own advance at a size is the units times
//!   the size over the units of an em, and so is the one here, to the bit.
//! - A tab goes to the next multiple of four spaces. The other control characters, and the marks that only say how to
//!   set a text, have no ink and no width.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::ptr;

use organza::hash::FastMap;
use organza::text::{FontId, ShapedGlyph, ShapedRun};

use super::faces::{Face, Faces, Features, features_of};
use super::fonts::Fonts;
use super::script::Script;
use super::words::Words;
use crate::sys::com::{Com, HResult, IUnknown, Object};
use crate::sys::dwrite::{
    self, Feature, GlyphOffset, IDWriteFactory, IDWriteTextAnalysisSink, IDWriteTextAnalysisSinkVtable,
    IDWriteTextAnalysisSource, IDWriteTextAnalysisSourceVtable, IDWriteTextAnalyzer, ScriptAnalysis, tag, value,
};

/// The most groups whose font is remembered. After more of them it starts over.
const MAX_CHOSEN: usize = 1 << 12;

/// The most UTF-16 units of a run. The system numbers the glyphs of a run with 16 bits.
pub(super) const MAX_RUN: usize = 4096;

/// The most units whose memory is kept after a text is shaped. A longer text, such as a large file in an input,
/// gives its memory back.
const MAX_KEPT: usize = 1 << 14;

/// The spaces between two stops of the tabs.
const TAB: f64 = 4.;

/// An OpenType feature that is on.
const fn on(name: [u8; 4]) -> Feature {
    Feature { name: tag(name), value: 1 }
}

/// The features that DirectWrite has on when it is asked for none, but those it never turns off, then `tnum`. A list
/// takes their place, so one that adds a feature names them too.
const JOINED: [Feature; 6] = [on(*b"kern"), on(*b"calt"), on(*b"rclt"), on(*b"liga"), on(*b"clig"), on(*b"tnum")];
/// As [`JOINED`], without the ligatures.
const APART: [Feature; 4] = [on(*b"kern"), on(*b"calt"), on(*b"rclt"), on(*b"tnum")];

/// The list for `features`. `None` asks for the defaults.
fn list(features: Features) -> Option<&'static [Feature]> {
    match (features.tabular, features.apart) {
        (false, false) => None,
        (true, false) => Some(&JOINED),
        (true, true) => Some(&APART),
        (false, true) => Some(&APART[..3]),
    }
}

/// Characters of one font, script and direction, and their glyphs.
#[derive(Clone, Debug)]
pub(super) struct Run {
    /// The UTF-16 units of the paragraph.
    pub units: Range<usize>,
    pub font: FontId,
    pub script: ScriptAnalysis,
    /// The level of direction: odd is right to left.
    pub level: u8,
    /// Its glyphs in the shaper's lists, in the order of the text.
    pub glyphs: Range<usize>,
}

impl Run {
    /// Whether the characters have no glyphs of their own.
    pub fn hidden(&self) -> bool {
        self.script.shapes == value::SCRIPT_SHAPES_NO_VISUAL
    }
}

/// A glyph of a run, in design units.
#[derive(Clone, Copy, Debug)]
pub(super) struct Glyph {
    pub id: u16,
    pub advance: f32,
    pub offset: GlyphOffset,
    /// The first byte of the group it is made from.
    pub cluster: u32,
}

/// The analyzer, and the memory of the paragraph being shaped.
pub(super) struct Shaper {
    analyzer: Com<IDWriteTextAnalyzer>,
    source: Com<IDWriteTextAnalysisSource>,
    sink: Com<IDWriteTextAnalysisSink>,
    /// The paragraph in UTF-16, and the first byte of the group of each unit.
    units: Vec<u16>,
    groups: Vec<u32>,
    /// Its characters, and the unit each starts at.
    codes: Vec<u32>,
    starts: Vec<u32>,
    /// The glyph of each character in the font asked for.
    own: Vec<u16>,
    /// Where each stretch of one font ends, and the font.
    spans: Vec<(usize, FontId)>,
    /// The font of the system for each group that another one lacked, `None` when none has it, and the key of the
    /// group looked for last.
    chosen: FastMap<Box<[u32]>, Option<FontId>>,
    key: Vec<u32>,
    /// The runs of the paragraph shaped last, in the order of the text, and their glyphs.
    pub runs: Vec<Run>,
    pub glyphs: Vec<Glyph>,
    /// The runs in the order they are seen in.
    order: Vec<usize>,
    words: Words,
    /// Whether the words of this text are kept.
    keep: bool,
    answer: Answer,
}

/// The lists that the system writes the glyphs of a run to.
#[derive(Default)]
struct Answer {
    clusters: Vec<u16>,
    text: Vec<u16>,
    ids: Vec<u16>,
    props: Vec<u16>,
    advances: Vec<f32>,
    offsets: Vec<GlyphOffset>,
    /// Whole numbers that a font gives for each glyph: its own width, or its kerning.
    widths: Vec<i32>,
}

impl Shaper {
    pub fn new(factory: &IDWriteFactory) -> Shaper {
        // SAFETY: the call writes an owned analyzer.
        let analyzer = unsafe { Com::made("CreateTextAnalyzer", |out| factory.CreateTextAnalyzer(out)) };
        let source = Source { text: Cell::new((ptr::null(), 0)), rtl: Cell::new(false), locale: dwrite::user_locale() };
        Shaper {
            analyzer: analyzer.expect("the text analyzer of DirectWrite"),
            // SAFETY: the tables are those of these types.
            source: unsafe { Object::make(&SOURCE, source) },
            sink: unsafe { Object::make(&SINK, Sink::default()) },
            units: Vec::new(),
            groups: Vec::new(),
            codes: Vec::new(),
            starts: Vec::new(),
            own: Vec::new(),
            spans: Vec::new(),
            chosen: FastMap::default(),
            key: Vec::new(),
            runs: Vec::new(),
            glyphs: Vec::new(),
            order: Vec::new(),
            words: Words::default(),
            keep: false,
            answer: Answer::default(),
        }
    }

    /// Writes the glyphs of `text` at `size` to `out`, whose glyphs are empty, and its width. With `keep` its words
    /// are kept for the texts after it.
    #[allow(clippy::too_many_arguments)]
    pub fn shape(
        &mut self,
        fonts: &Fonts,
        faces: &mut Faces,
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
                x = self.paragraph(fonts, faces, font, size, &text[start..end], start, x, out);
            }
            let separator = text[end..].chars().next();
            rest.start = end + separator.map_or(0, char::len_utf8);
            // A carriage return before a line feed is one break with it.
            if separator.is_some() && !text[end..].starts_with("\r\n") {
                let id = faces.get(font).map_or(0, |face| face.space.0);
                out.glyphs.push(ShapedGlyph { id, x: x as f32, y: 0., cluster: end as u32, font });
            }
        }
        out.width = x as f32;
        if !out.glyphs.is_sorted_by(|a, b| a.x <= b.x) {
            out.glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        if self.units.capacity() > MAX_KEPT {
            self.forget();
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
        (self.spans, self.runs, self.glyphs, self.order, self.answer) = Default::default();
    }

    /// The units whose memory is kept, the groups whose font is, and the words.
    #[cfg(test)]
    pub fn kept(&self) -> [usize; 3] {
        [self.units.capacity(), self.chosen.capacity(), self.words.len()]
    }

    /// Shapes `text`, which has no separators and starts at `byte` of the whole, and writes its glyphs from `x` on.
    /// Returns where it ends.
    #[allow(clippy::too_many_arguments)]
    fn paragraph(
        &mut self,
        fonts: &Fonts,
        faces: &mut Faces,
        font: FontId,
        size: f32,
        text: &str,
        byte: usize,
        x: f64,
        out: &mut ShapedRun,
    ) -> f64 {
        self.read(text, byte);
        let rtl = self.analyse(text);
        self.choose_fonts(fonts, faces, font);
        // Nothing reads the text through the source any more.
        // SAFETY: the object is of this type, and alive.
        unsafe { Source::of(self.source.as_ptr()) }.text.set((ptr::null(), 0));
        self.split(rtl);
        self.glyphs.clear();
        let mut runs = std::mem::take(&mut self.runs);
        for run in &mut runs {
            let Some(face) = faces.get(run.font) else { continue };
            run.glyphs = self.shape_run(run, face);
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

    /// Asks the system for the scripts of the paragraph, and for its directions if any character may run to the left.
    /// Returns whether the paragraph as a whole does.
    fn analyse(&mut self, text: &str) -> bool {
        // SAFETY: the objects are of these types, and alive.
        let (source, sink) = unsafe { (Source::of(self.source.as_ptr()), Sink::of(self.sink.as_ptr())) };
        let mixed = text.chars().any(runs_left);
        let rtl = mixed && starts_left(text);
        let length = self.units.len() as u32;
        source.text.set((self.units.as_ptr(), length));
        source.rtl.set(rtl);
        sink.scripts.borrow_mut().clear();
        sink.levels.borrow_mut().clear();
        // SAFETY: the source holds a text of that length, which stays where it is until the source forgets it, and the
        // sink takes what the calls write.
        unsafe {
            let (source, sink) = (self.source.as_ptr(), self.sink.as_ptr());
            // What a failed call does not write is taken for a text of no script and one direction.
            let _ = self.analyzer.AnalyzeScript(source, 0, length, sink);
            if mixed {
                let _ = self.analyzer.AnalyzeBidi(source, 0, length, sink);
            }
        }
        rtl
    }

    /// Finds the font of each group: the one asked for if it has its characters, else what the system chooses.
    fn choose_fonts(&mut self, fonts: &Fonts, faces: &mut Faces, font: FontId) {
        self.spans.clear();
        let Some(face) = faces.get(font) else { return };
        self.own.clear();
        self.own.resize(self.codes.len(), 0);
        // SAFETY: the lists are as long as the call is told.
        let answer =
            unsafe { face.base().GetGlyphIndices(self.codes.as_ptr(), self.codes.len() as u32, self.own.as_mut_ptr()) };
        let style = face.style;
        let plain = |code: u32| code != VARIATION_16;
        if answer.ok("GetGlyphIndices").is_ok() && self.own.iter().zip(&self.codes).all(|(&g, &c)| g != 0 && plain(c)) {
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
                self.fall_back(fonts, faces, font, style, at..last, need == Need::Emoji);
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
        let need = if picture && codes.contains(&VARIATION_16) {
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
    fn fall_back(
        &mut self,
        fonts: &Fonts,
        faces: &mut Faces,
        font: FontId,
        style: (u16, bool),
        range: Range<usize>,
        emoji: bool,
    ) {
        let of = u32::from(style.0) << 2 | u32::from(style.1) << 1 | u32::from(emoji);
        let mut at = range.start;
        while at < range.end {
            let group = at..self.group_end(at);
            let (end, found) = match self.remembered(of, group.clone()) {
                Some(found) => (group.end, found),
                None => {
                    let (length, face) =
                        fonts.fallback(&self.source, self.starts[at], self.starts[range.end], style, emoji);
                    let found = face.map(|face| faces.number(face, Features::default()));
                    // The characters whose units the answer is about, at least one.
                    let until = self.starts[at] + length;
                    let end = self.starts.partition_point(|&start| start < until).clamp(at + 1, range.end);
                    self.remember(of, at..end, found);
                    (end, found)
                }
            };
            match found {
                Some(found) => self.push_span(end, found),
                None => self.fall_back_to_app(fonts, faces, font, style, at..end),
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
    fn fall_back_to_app(
        &mut self,
        fonts: &Fonts,
        faces: &mut Faces,
        font: FontId,
        style: (u16, bool),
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
                fonts.app_face_with(&codes, style.0, style.1)
            };
            let found = found.map_or(font, |face| faces.number(face, Features::default()));
            self.push_span(end, found);
            at = end;
        }
    }

    /// Cuts the paragraph into runs, at the end of each font, script and direction.
    fn split(&mut self, rtl: bool) {
        // SAFETY: the sink is of this type, and alive.
        let sink = unsafe { Sink::of(self.sink.as_ptr()) };
        let (scripts, levels) = (sink.scripts.borrow(), sink.levels.borrow());
        let length = self.units.len();
        self.runs.clear();
        let (mut span, mut script, mut level) = (0, 0, 0);
        let mut at = 0;
        while at < length {
            while self.spans.get(span).is_some_and(|s| s.0 <= at) {
                span += 1;
            }
            while scripts.get(script).is_some_and(|s| s.0 as usize <= at) {
                script += 1;
            }
            while levels.get(level).is_some_and(|l| l.0 as usize <= at) {
                level += 1;
            }
            let Some(&(font_end, font)) = self.spans.get(span) else { break };
            let (script_end, script) =
                scripts.get(script).copied().unwrap_or((length as u32, ScriptAnalysis::default()));
            let (level_end, level) = levels.get(level).copied().unwrap_or((length as u32, u8::from(rtl)));
            let mut end = font_end.min(script_end as usize).min(level_end as usize).min(length);
            if script.shapes == value::SCRIPT_SHAPES_NO_VISUAL {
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
    fn shape_run(&mut self, run: &Run, face: &Face) -> Range<usize> {
        let first = self.glyphs.len();
        let units = &self.units[run.units.clone()];
        let groups = &self.groups[run.units.clone()];
        let in_text = |glyph: &Glyph| Glyph { cluster: groups[glyph.cluster as usize], ..*glyph };
        if !run.hidden()
            && self.keep
            && let Some(word) = self.words.find(run, units)
        {
            self.glyphs.extend(word.iter().map(in_text));
            return first..self.glyphs.len();
        }
        if run.hidden() || !self.answer.shape(&self.analyzer, units, run, face) {
            // One glyph with no ink for each character.
            let [from, to] =
                [run.units.start, run.units.end].map(|unit| self.starts.partition_point(|&s| (s as usize) < unit));
            for &start in &self.starts[from..to] {
                let cluster = self.groups[start as usize];
                let (id, offset) = (face.space.0, GlyphOffset::default());
                self.glyphs.push(Glyph { id, advance: 0., offset, cluster });
            }
            return first..self.glyphs.len();
        }
        let answer = &self.answer;
        // The unit that each glyph is made from, the first one of its cluster, and that of the cluster after it.
        let after =
            |unit: usize| answer.clusters[unit..].partition_point(|&first| first == answer.clusters[unit]) + unit;
        let (mut unit, mut next) = (0, after(0));
        for (i, &id) in answer.ids.iter().enumerate() {
            while answer.clusters.get(next).is_some_and(|&first| usize::from(first) <= i) {
                (unit, next) = (next, after(next));
            }
            self.glyphs.push(Glyph {
                id,
                advance: answer.advances[i],
                offset: answer.offsets[i],
                cluster: unit as u32,
            });
        }
        if self.keep {
            self.words.keep(&self.glyphs[first..]);
        }
        self.glyphs[first..].iter_mut().for_each(|glyph| *glyph = in_text(glyph));
        first..self.glyphs.len()
    }

    /// Writes the glyphs of the paragraph to `out` where they are seen, from `x` on, and returns where they end.
    fn place(&mut self, faces: &Faces, size: f32, x: f64, out: &mut ShapedRun) -> f64 {
        visual_order(&self.runs, &mut self.order);
        out.glyphs.reserve(self.glyphs.len());
        let mut pen = x;
        for &index in &self.order {
            let run = &self.runs[index];
            let Some(face) = faces.get(run.font) else { continue };
            let scale = face.scale(size);
            let glyphs = &self.glyphs[run.glyphs.clone()];
            if run.hidden() && self.units[run.units.start] == u16::from(b'\t') {
                for glyph in glyphs {
                    out.glyphs.push(ShapedGlyph {
                        id: glyph.id,
                        x: pen as f32,
                        y: 0.,
                        cluster: glyph.cluster,
                        font: run.font,
                    });
                    let stop = TAB * f64::from(face.space.1 as f32 * scale);
                    if stop > 0. {
                        pen = x + (((pen - x) / stop).floor() + 1.) * stop;
                    }
                }
                continue;
            }
            let left = run.level % 2 == 1;
            for i in 0..glyphs.len() {
                // A run to the left is seen from its last glyph, and its offsets go to the left too.
                let glyph = if left { glyphs[glyphs.len() - 1 - i] } else { glyphs[i] };
                let offset = f64::from(glyph.offset.advance * scale);
                let x = if left { pen - offset } else { pen + offset };
                let y = glyph.offset.ascender * scale;
                out.glyphs.push(ShapedGlyph { id: glyph.id, x: x as f32, y, cluster: glyph.cluster, font: run.font });
                pen += f64::from(glyph.advance * scale);
            }
        }
        pen
    }
}

impl Answer {
    /// Asks for the glyphs of `units`, their advances and their offsets, in design units.
    fn shape(&mut self, analyzer: &IDWriteTextAnalyzer, units: &[u16], run: &Run, face: &Face) -> bool {
        let length = units.len();
        let features = list(features_of(run.font));
        let features = features.map(|list| dwrite::Features { features: list.as_ptr(), count: list.len() as u32 });
        let mut range = features.as_ref().map_or(ptr::null(), ptr::from_ref);
        let whole = length as u32;
        // One range of features that is the whole text, or none.
        let (ranges, lengths, count) = match &features {
            Some(_) => (ptr::from_mut(&mut range), ptr::from_ref(&whole), 1),
            None => (ptr::null_mut(), ptr::null(), 0),
        };
        let rtl = i32::from(run.level % 2 == 1);
        for list in [&mut self.clusters, &mut self.text] {
            list.clear();
            list.resize(length, 0);
        }
        // What the documentation advises to begin with.
        let mut room = length * 3 / 2 + 16;
        let mut glyphs = 0;
        loop {
            self.ids.resize(room, 0);
            self.props.resize(room, 0);
            // SAFETY: the lists are as long as the call is told, the face and the features live through it, and there
            // is no language and no substitution of digits.
            let answer = unsafe {
                analyzer.GetGlyphs(
                    units.as_ptr(),
                    whole,
                    face.as_ptr(),
                    0,
                    rtl,
                    &run.script,
                    ptr::null(),
                    ptr::null_mut(),
                    ranges,
                    lengths,
                    count,
                    room as u32,
                    self.clusters.as_mut_ptr(),
                    self.text.as_mut_ptr(),
                    self.ids.as_mut_ptr(),
                    self.props.as_mut_ptr(),
                    &mut glyphs,
                )
            };
            if answer != dwrite::NOT_ENOUGH_ROOM {
                if answer.ok("GetGlyphs").is_err() {
                    return false;
                }
                break;
            }
            room *= 2;
        }
        let glyphs = glyphs as usize;
        self.ids.truncate(glyphs);
        self.props.truncate(glyphs);
        self.advances.clear();
        self.advances.resize(glyphs, 0.);
        self.offsets.clear();
        self.offsets.resize(glyphs, GlyphOffset::default());
        // SAFETY: the lists are those that the call above filled, and two as long as there are glyphs.
        let answer = unsafe {
            analyzer.GetGlyphPlacements(
                units.as_ptr(),
                self.clusters.as_ptr(),
                self.text.as_mut_ptr(),
                whole,
                self.ids.as_ptr(),
                self.props.as_ptr(),
                glyphs as u32,
                face.as_ptr(),
                f32::from(face.units.units_per_em),
                0,
                rtl,
                &run.script,
                ptr::null(),
                ranges,
                lengths,
                count,
                self.advances.as_mut_ptr(),
                self.offsets.as_mut_ptr(),
            )
        };
        if rtl == 0 && face.has_old_kerning(Script::of_run(units)) {
            self.kern(face);
        }
        if rtl != 0 {
            self.lean_right(face);
        }
        answer.ok("GetGlyphPlacements").is_ok()
    }

    /// Moves the glyphs of a run to the left that are kerned: the system puts the right edge of each where the glyph
    /// before it ends, whatever the kerning makes of its advance.
    fn lean_right(&mut self, face: &Face) {
        self.widths.clear();
        self.widths.resize(self.ids.len(), 0);
        // SAFETY: the lists are as long as the call is told.
        let answer = unsafe {
            let count = self.ids.len() as u32;
            face.face.GetDesignGlyphAdvances(count, self.ids.as_ptr(), self.widths.as_mut_ptr(), 0)
        };
        if answer.ok("GetDesignGlyphAdvances").is_ok() {
            for ((offset, &width), &advance) in self.offsets.iter_mut().zip(&self.widths).zip(&self.advances) {
                offset.advance += width as f32 - advance;
            }
        }
    }

    /// Adds the kerning of a font that has it in its old table alone.
    fn kern(&mut self, face: &Face) {
        self.widths.clear();
        self.widths.resize(self.ids.len(), 0);
        // SAFETY: the lists are as long as the call is told.
        let answer = unsafe {
            let count = self.ids.len() as u32;
            face.face.GetKerningPairAdjustments(count, self.ids.as_ptr(), self.widths.as_mut_ptr())
        };
        if answer.ok("GetKerningPairAdjustments").is_ok() {
            self.advances.iter_mut().zip(&self.widths).for_each(|(advance, &pair)| *advance += pair as f32);
        }
    }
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

/// The mark after a character that asks for its emoji, and the one that puts it on a key.
const VARIATION_16: u32 = 0xFE0F;
const KEYCAP: u32 = 0x20E3;

/// Whether `c` ends a paragraph: the separators that the algorithm of directions splits on.
pub(super) fn is_separator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}')
}

/// Whether a font need not have `code`, since it shows nothing by itself: a control character, a joiner, a mark of
/// direction, a variation selector, a tag.
fn shows_nothing(code: u32) -> bool {
    matches!(code, 0..0x20 | 0x7F..0xA0 | 0xAD | 0x34F | 0x61C | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E
        | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF)
}

/// Finds the groups of characters that are seen as one.
#[derive(Default)]
struct Groups {
    before: Option<char>,
    /// How many letters of flags come one after another before this character.
    flags: usize,
}

impl Groups {
    /// Whether `c` belongs to the group of the character before it.
    fn joins(&mut self, c: char) -> bool {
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

/// The text that the system reads while it analyses one.
struct Source {
    text: Cell<(*const u16, u32)>,
    rtl: Cell<bool>,
    /// The user's language, with a zero at the end.
    locale: Vec<u16>,
}

impl Source {
    /// # Safety
    ///
    /// `this` came from [`Object::make`] with this state, and is alive for `'a`.
    unsafe fn of<'a>(this: *const IDWriteTextAnalysisSource) -> &'a Source {
        // SAFETY: the caller says so.
        unsafe { Object::<IDWriteTextAnalysisSource, Source>::state(this) }
    }

    /// The units from `from` to `to`, those of them that there are.
    fn units(&self, from: u32, to: u32) -> (*const u16, u32) {
        let (text, length) = self.text.get();
        let to = to.min(length);
        // Past the end there is no text.
        if from < to { (text.wrapping_add(from as usize), to - from) } else { (ptr::null(), 0) }
    }
}

static SOURCE: IDWriteTextAnalysisSourceVtable = IDWriteTextAnalysisSourceVtable {
    base: Object::<IDWriteTextAnalysisSource, Source>::UNKNOWN,
    GetTextAtPosition: text_from,
    GetTextBeforePosition: text_before,
    GetParagraphReadingDirection: direction,
    GetLocaleName: locale,
    GetNumberSubstitution: digits,
};

unsafe extern "system" fn text_from(
    this: *const IDWriteTextAnalysisSource,
    at: u32,
    text: *mut *const u16,
    length: *mut u32,
) -> HResult {
    // SAFETY: the table with this method is only in objects of that type, and the system gives places for the answer.
    unsafe { (*text, *length) = Source::of(this).units(at, u32::MAX) };
    HResult::OK
}

unsafe extern "system" fn text_before(
    this: *const IDWriteTextAnalysisSource,
    at: u32,
    text: *mut *const u16,
    length: *mut u32,
) -> HResult {
    // SAFETY: as in `text_from`.
    unsafe { (*text, *length) = Source::of(this).units(0, at) };
    HResult::OK
}

unsafe extern "system" fn direction(this: *const IDWriteTextAnalysisSource) -> i32 {
    // SAFETY: as in `text_from`. Left to right is 0, and right to left 1.
    i32::from(unsafe { Source::of(this) }.rtl.get())
}

unsafe extern "system" fn locale(
    this: *const IDWriteTextAnalysisSource,
    at: u32,
    length: *mut u32,
    name: *mut *const u16,
) -> HResult {
    // SAFETY: as in `text_from`. The name lives as long as the object.
    unsafe {
        let source = Source::of(this);
        (*length, *name) = (source.units(at, u32::MAX).1, source.locale.as_ptr());
    }
    HResult::OK
}

unsafe extern "system" fn digits(
    this: *const IDWriteTextAnalysisSource,
    at: u32,
    length: *mut u32,
    substitution: *mut *mut IUnknown,
) -> HResult {
    // SAFETY: as in `text_from`.
    unsafe { (*length, *substitution) = (Source::of(this).units(at, u32::MAX).1, ptr::null_mut()) };
    HResult::OK
}

/// What the system says of the text: where each stretch ends, and its script or its level of direction.
#[derive(Default)]
struct Sink {
    scripts: RefCell<Vec<(u32, ScriptAnalysis)>>,
    levels: RefCell<Vec<(u32, u8)>>,
}

impl Sink {
    /// # Safety
    ///
    /// `this` came from [`Object::make`] with this state, and is alive for `'a`.
    unsafe fn of<'a>(this: *const IDWriteTextAnalysisSink) -> &'a Sink {
        // SAFETY: the caller says so.
        unsafe { Object::<IDWriteTextAnalysisSink, Sink>::state(this) }
    }
}

static SINK: IDWriteTextAnalysisSinkVtable = IDWriteTextAnalysisSinkVtable {
    base: Object::<IDWriteTextAnalysisSink, Sink>::UNKNOWN,
    SetScriptAnalysis: set_script,
    SetLineBreakpoints: set_breaks,
    SetBidiLevel: set_level,
    SetNumberSubstitution: set_digits,
};

unsafe extern "system" fn set_script(
    this: *const IDWriteTextAnalysisSink,
    at: u32,
    length: u32,
    script: *const ScriptAnalysis,
) -> HResult {
    // SAFETY: the table with this method is only in objects of that type, and the system gives a script to read.
    unsafe { Sink::of(this).scripts.borrow_mut().push((at + length, *script)) };
    HResult::OK
}

unsafe extern "system" fn set_breaks(_: *const IDWriteTextAnalysisSink, _: u32, _: u32, _: *const u8) -> HResult {
    HResult::OK
}

unsafe extern "system" fn set_level(
    this: *const IDWriteTextAnalysisSink,
    at: u32,
    length: u32,
    _explicit: u8,
    level: u8,
) -> HResult {
    // SAFETY: as in `set_script`.
    unsafe { Sink::of(this).levels.borrow_mut().push((at + length, level)) };
    HResult::OK
}

unsafe extern "system" fn set_digits(_: *const IDWriteTextAnalysisSink, _: u32, _: u32, _: *mut IUnknown) -> HResult {
    HResult::OK
}
