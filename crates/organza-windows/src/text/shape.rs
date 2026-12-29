//! The scripts, the directions and the glyphs of a text, from DirectWrite's analyzer.
//!
//! The advances are in the design units of the font: DirectWrite's own advance at a size is the units times the size
//! over the units of an em, and so is the one of the shared text system, to the bit.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::ptr;

use organza_shell::text::System;
use organza_shell::text::faces::{Features, Style};
use organza_shell::text::script::Script;
use organza_shell::text::shape::{Analysis, Glyph, Paragraph, Run, RunScript};

use super::face::Face;
use super::fonts::Fonts;
use crate::sys::com::{Com, HResult, IUnknown, Object};
use crate::sys::dwrite::{
    self, Feature, GlyphOffset, IDWriteTextAnalysisSink, IDWriteTextAnalysisSinkVtable, IDWriteTextAnalysisSource,
    IDWriteTextAnalysisSourceVtable, IDWriteTextAnalyzer, ScriptAnalysis, tag, value,
};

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

/// The fonts, the analyzer, and the lists that it writes to.
pub struct DirectWrite {
    pub fonts: Fonts,
    analyzer: Com<IDWriteTextAnalyzer>,
    source: Com<IDWriteTextAnalysisSource>,
    sink: Com<IDWriteTextAnalysisSink>,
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

impl DirectWrite {
    pub fn new(fonts: Fonts) -> DirectWrite {
        // SAFETY: the call writes an owned analyzer.
        let analyzer = unsafe { Com::made("CreateTextAnalyzer", |out| fonts.factory.CreateTextAnalyzer(out)) };
        let source = Source { text: Cell::new((ptr::null(), 0)), rtl: Cell::new(false), locale: dwrite::user_locale() };
        DirectWrite {
            analyzer: analyzer.expect("the text analyzer of DirectWrite"),
            // SAFETY: the tables are those of these types.
            source: unsafe { Object::make(&SOURCE, source) },
            sink: unsafe { Object::make(&SINK, Sink::default()) },
            answer: Answer::default(),
            fonts,
        }
    }

    /// Calls `ask` while the source holds `text`.
    fn reading<T>(&self, text: Paragraph<'_>, ask: impl FnOnce(&Com<IDWriteTextAnalysisSource>) -> T) -> T {
        // SAFETY: the object is of this type, and alive.
        let source = unsafe { Source::of(self.source.as_ptr()) };
        source.rtl.set(text.rtl);
        source.text.set((text.units.as_ptr(), text.units.len() as u32));
        let answer = ask(&self.source);
        // Nothing reads the text through the source any more.
        source.text.set((ptr::null(), 0));
        answer
    }
}

impl System for DirectWrite {
    type Font = Face;

    fn font(&mut self, name: Option<&str>, style: Style) -> Option<Face> {
        self.fonts.face(name, style)
    }

    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis) {
        // SAFETY: the object is of this type, and alive.
        let sink = unsafe { Sink::of(self.sink.as_ptr()) };
        sink.0.replace(std::mem::take(to));
        let length = text.units.len() as u32;
        self.reading(text, |source| {
            // SAFETY: the source holds a text of that length, which stays where it is until the source forgets it, and
            // the sink takes what the calls write.
            unsafe {
                let sink = self.sink.as_ptr();
                // What a failed call does not write is taken for a text of no script and one direction.
                let _ = self.analyzer.AnalyzeScript(source.as_ptr(), 0, length, sink);
                if text.mixed {
                    let _ = self.analyzer.AnalyzeBidi(source.as_ptr(), 0, length, sink);
                }
            }
        });
        *to = sink.0.take();
    }

    fn fallback(
        &mut self,
        text: Paragraph<'_>,
        units: Range<usize>,
        _first: usize,
        style: Style,
        emoji: bool,
    ) -> (usize, Option<Face>) {
        let (at, end) = (units.start as u32, units.end as u32);
        let (length, face) = self.reading(text, |source| self.fonts.fallback(source, at, end, style, emoji));
        (length as usize, face)
    }

    fn app_font_with(&mut self, codes: &[u32], style: Style) -> Option<Face> {
        self.fonts.app_face_with(codes, style)
    }

    fn shape(&mut self, units: &[u16], run: &Run, font: &Face, to: &mut Vec<Glyph>) -> bool {
        let answer = &mut self.answer;
        if !answer.shape(&self.analyzer, units, run, font) {
            return false;
        }
        // The unit that each glyph is made from, the first one of its cluster, and that of the cluster after it.
        let after =
            |unit: usize| answer.clusters[unit..].partition_point(|&first| first == answer.clusters[unit]) + unit;
        let (mut unit, mut next) = (0, after(0));
        for (i, &id) in answer.ids.iter().enumerate() {
            while answer.clusters.get(next).is_some_and(|&first| usize::from(first) <= i) {
                (unit, next) = (next, after(next));
            }
            let GlyphOffset { advance: along, ascender: up } = answer.offsets[i];
            to.push(Glyph { id, advance: answer.advances[i], along, up, cluster: unit as u32 });
        }
        true
    }

    fn release(&mut self) {
        self.answer = Answer::default();
    }
}

impl Answer {
    /// Asks for the glyphs of `units`, their advances and their offsets, in design units.
    fn shape(&mut self, analyzer: &IDWriteTextAnalyzer, units: &[u16], run: &Run, face: &Face) -> bool {
        let length = units.len();
        let features = list(run.features());
        let features = features.map(|list| dwrite::Features { features: list.as_ptr(), count: list.len() as u32 });
        let mut range = features.as_ref().map_or(ptr::null(), ptr::from_ref);
        let whole = length as u32;
        // One range of features that is the whole text, or none.
        let (ranges, lengths, count) = match &features {
            Some(_) => (ptr::from_mut(&mut range), ptr::from_ref(&whole), 1),
            None => (ptr::null_mut(), ptr::null(), 0),
        };
        let rtl = i32::from(run.leftward());
        // A run whose characters have no glyphs is not shaped.
        let script = ScriptAnalysis { script: run.script.number as u16, shapes: 0 };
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
                    &script,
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
                &script,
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

/// What the system says of the text.
#[derive(Default)]
struct Sink(RefCell<Analysis>);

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
    unsafe {
        let ScriptAnalysis { script: number, shapes } = *script;
        let script = RunScript { number: number.into(), hidden: shapes == value::SCRIPT_SHAPES_NO_VISUAL };
        Sink::of(this).0.borrow_mut().scripts.push(((at + length) as usize, script));
    };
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
    unsafe { Sink::of(this).0.borrow_mut().levels.push(((at + length) as usize, level)) };
    HResult::OK
}

unsafe extern "system" fn set_digits(_: *const IDWriteTextAnalysisSink, _: u32, _: u32, _: *mut IUnknown) -> HResult {
    HResult::OK
}
