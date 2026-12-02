use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHasher};

use crate::color::Color;

/// A resolved font face, handed out by the [`TextBackend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FontId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontSpec {
    /// `None` is the platform's UI font.
    pub family: Option<Rc<str>>,
    pub weight: u16,
    pub italic: bool,
    /// Tabular figures (`tnum`): every digit has the same advance.
    pub tabular: bool,
}

impl Default for FontSpec {
    fn default() -> Self {
        Self { family: None, weight: 400, italic: false, tabular: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub id: u16,
    pub x: f32,
    /// Byte offset of the cluster in the source text.
    pub cluster: u32,
    /// The face that has the glyph: the run's own, or a fallback.
    pub font: FontId,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShapedRun {
    pub glyphs: Vec<ShapedGlyph>,
    pub width: f32,
    pub metrics: FontMetrics,
}

/// A glyph raster request: the font size in logical pixels, the device
/// pixels per logical pixel, and a quarter-pixel x phase in device pixels.
/// The font is drawn at its logical size, so that its shapes match the
/// system's at every scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    pub font: FontId,
    pub glyph: u16,
    pub size_bits: u32,
    pub scale_bits: u32,
    pub subpixel: u8,
}

/// Where a rasterised glyph lives in the atlas, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct AtlasGlyph {
    pub atlas: [u16; 4],
    pub left: i16,
    pub top: i16,
    /// An emoji: its own colours, drawn from the colour atlas.
    pub colored: bool,
}

/// The platform text system: shaping and glyph rasterisation.
pub trait TextBackend {
    fn font(&mut self, spec: &FontSpec) -> FontId;
    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun;
    /// Rasterises the glyph into the atlas on first use. `None` when the
    /// glyph has no pixels.
    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph>;
    /// Puts a coverage mask (one byte per pixel, row by row from the top)
    /// into the atlas. Returns its rectangle in device pixels, `None` when
    /// it does not fit.
    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]>;
    /// Counts the times the atlas has started over, which empties it. The
    /// places handed out before are then stale. `prepare` calls this once a
    /// frame and encodes again when the count changed.
    fn atlas_generation(&mut self) -> u64 {
        0
    }
}

pub const SUBPIXEL_VARIANTS: f32 = 4.;

#[derive(Clone, Debug, PartialEq)]
pub enum LineHeight {
    Relative(f32),
    Px(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub font: FontSpec,
    pub size: f32,
    pub line_height: LineHeight,
    pub color: Color,
    pub wrap: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: FontSpec::default(),
            size: 16.,
            line_height: LineHeight::Relative(1.618_034),
            color: Color::BLACK,
            wrap: true,
        }
    }
}

impl TextStyle {
    pub fn line_height_px(&self) -> f32 {
        match self.line_height {
            LineHeight::Relative(r) => self.size * r,
            LineHeight::Px(px) => px,
        }
    }
}

/// A line of a wrapped run: glyphs `start..end`, shifted left by `x0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSpan {
    pub start: u32,
    pub end: u32,
    pub x0: f32,
    pub width: f32,
}

/// Breaks `run` into lines no wider than `max_width`, after whitespace. A
/// newline always ends a line, and is not part of it.
pub fn wrap_lines(run: &ShapedRun, text: &str, max_width: f32, out: &mut Vec<LineSpan>) {
    out.clear();
    let glyphs = &run.glyphs;
    let n = glyphs.len();
    if n == 0 {
        out.push(LineSpan { start: 0, end: 0, x0: 0., width: 0. });
        return;
    }
    let bytes = text.as_bytes();
    let x_at = |i: usize| if i < n { glyphs[i].x } else { run.width };
    let byte_at = |i: usize| glyphs[i].cluster as usize;
    let is_space = |i: usize| byte_at(i) < bytes.len() && (bytes[byte_at(i)] == b' ' || bytes[byte_at(i)] == b'\t');
    let is_newline = |i: usize| byte_at(i) < bytes.len() && bytes[byte_at(i)] == b'\n';
    // A line may only break before a glyph that starts a new cluster.
    let starts_cluster = |i: usize| glyphs[i].cluster != glyphs[i - 1].cluster;
    // The first glyph of the cluster that holds `i`, if the line has glyphs before it.
    let cluster_start = |i: usize, start: usize| (start + 1..=i).rev().find(|&b| starts_cluster(b));
    let mut start = 0usize;
    loop {
        let x0 = x_at(start);
        let mut end = start;
        let mut last_break: Option<usize> = None;
        let mut hard_break = false;
        while end < n {
            if is_newline(end) {
                hard_break = true;
                break;
            }
            if is_space(end) {
                last_break = Some(end + 1);
            } else if x_at(end + 1) - x0 > max_width + 0.01
                && end > start
                && let Some(b) = cluster_start(end, start)
            {
                end = b;
                break;
            }
            end += 1;
        }
        let line_end = if hard_break {
            end + 1
        } else {
            match last_break.filter(|&b| end < n && b > start) {
                Some(b) => b,
                None => end,
            }
        };
        let mut visible_end = if hard_break { end } else { line_end };
        while visible_end > start && is_space(visible_end - 1) {
            visible_end -= 1;
        }
        out.push(LineSpan {
            start: start as u32,
            end: visible_end as u32,
            x0,
            width: x_at(visible_end) - x0,
        });
        if line_end >= n && !hard_break {
            break;
        }
        start = line_end;
    }
}

/// The widest unbreakable piece of `run`: its min-content width.
#[allow(clippy::needless_range_loop)]
pub fn min_content_width(run: &ShapedRun, text: &str) -> f32 {
    let bytes = text.as_bytes();
    let n = run.glyphs.len();
    let x_at = |i: usize| if i < n { run.glyphs[i].x } else { run.width };
    let mut widest: f32 = 0.;
    let mut word_start: Option<usize> = None;
    for i in 0..=n {
        let space = i < n && {
            let c = run.glyphs[i].cluster as usize;
            c < bytes.len() && (bytes[c] == b' ' || bytes[c] == b'\t')
        };
        if i == n || space {
            if let Some(s) = word_start.take() {
                widest = widest.max(x_at(i) - x_at(s));
            }
        } else if word_start.is_none() {
            word_start = Some(i);
        }
    }
    widest
}

struct ShapeEntry {
    font: FontId,
    size_bits: u32,
    text: Box<str>,
    run: Rc<ShapedRun>,
    last_used: u64,
}

/// Shaped runs keyed by font, size and text, kept while recently used.
#[derive(Default)]
pub struct ShapeCache {
    entries: FxHashMap<u64, Vec<ShapeEntry>>,
    len: usize,
    pub hits: u64,
    pub misses: u64,
}

const SHAPE_CACHE_SOFT_CAP: usize = 8192;

impl ShapeCache {
    pub fn shape(
        &mut self,
        backend: &mut dyn TextBackend,
        font: FontId,
        size: f32,
        text: &str,
        frame: u64,
    ) -> Rc<ShapedRun> {
        let size_bits = size.to_bits();
        let mut h = FxHasher::default();
        font.hash(&mut h);
        size_bits.hash(&mut h);
        text.hash(&mut h);
        let key = h.finish();
        let bucket = self.entries.entry(key).or_default();
        if let Some(e) = bucket
            .iter_mut()
            .find(|e| e.font == font && e.size_bits == size_bits && &*e.text == text)
        {
            e.last_used = frame;
            self.hits += 1;
            return e.run.clone();
        }
        self.misses += 1;
        let run = Rc::new(backend.shape(font, size, text));
        bucket.push(ShapeEntry { font, size_bits, text: text.into(), run: run.clone(), last_used: frame });
        self.len += 1;
        run
    }

    /// Drops entries unused for `keep_frames` once the cache is over its cap.
    pub fn collect(&mut self, frame: u64, keep_frames: u64) {
        if self.len <= SHAPE_CACHE_SOFT_CAP {
            return;
        }
        let mut len = 0;
        self.entries.retain(|_, bucket| {
            bucket.retain(|e| frame.saturating_sub(e.last_used) <= keep_frames || Rc::strong_count(&e.run) > 1);
            len += bucket.len();
            !bucket.is_empty()
        });
        self.len = len;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Emoji in the fake: characters from U+1F000 on. A glyph id is the
/// character's code, except that emoji take the ids from `FAKE_EMOJI_IDS` up.
const FAKE_EMOJI: std::ops::Range<u32> = 0x1F000..0x20000;
const FAKE_EMOJI_IDS: u16 = 0xE000;

fn fake_glyph_id(ch: char) -> u16 {
    let code = ch as u32;
    if FAKE_EMOJI.contains(&code) { FAKE_EMOJI_IDS + (code - FAKE_EMOJI.start) as u16 } else { ch as u16 }
}

/// A headless backend for tests: every glyph is `size * 0.5` wide, spaces too.
/// Emoji are coloured glyphs.
#[derive(Default)]
pub struct FakeText {
    pub shaped: usize,
}

impl TextBackend for FakeText {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        FontId(spec.weight as u32)
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        self.shaped += 1;
        let advance = size * 0.5;
        let glyphs = text
            .char_indices()
            .enumerate()
            .map(|(i, (byte, ch))| ShapedGlyph { id: fake_glyph_id(ch), x: i as f32 * advance, cluster: byte as u32, font })
            .collect::<Vec<_>>();
        let width = glyphs.len() as f32 * advance;
        ShapedRun { glyphs, width, metrics: FontMetrics { ascent: size * 0.8, descent: size * 0.2 } }
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        let colored = key.glyph >= FAKE_EMOJI_IDS;
        (key.glyph != ' ' as u16).then_some(AtlasGlyph { atlas: [0, 0, 4, 8], left: 0, top: 8, colored })
    }

    fn mask(&mut self, width: usize, height: usize, _coverage: &[u8]) -> Option<[u16; 4]> {
        Some([0, 0, width as u16, height as u16])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> ShapedRun {
        FakeText::default().shape(FontId(0), 10., text)
    }

    #[test]
    fn wraps_after_spaces() {
        let text = "aaa bbb ccc";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 40., &mut lines);
        let words: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(words, vec![(0, 7), (8, 11)]);
        assert_eq!(lines[0].width, 35.);
        assert_eq!(lines[1].x0, 40.);
    }

    #[test]
    fn long_word_breaks_anywhere() {
        let text = "abcdefgh";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 20., &mut lines);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.width <= 20.));
    }

    #[test]
    fn everything_fits_on_one_line() {
        let text = "a b";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 100., &mut lines);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].width, 15.);
    }

    #[test]
    fn a_newline_ends_the_line_and_is_not_part_of_it() {
        let text = "ab\ncd";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 100., &mut lines);
        let spans: Vec<(u32, u32, f32)> = lines.iter().map(|l| (l.start, l.end, l.width)).collect();
        assert_eq!(spans, vec![(0, 2, 10.), (3, 5, 10.)]);
        assert_eq!(lines[1].x0, 15.);
    }

    #[test]
    fn consecutive_and_trailing_newlines_make_empty_lines() {
        let text = "a\n\n";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 100., &mut lines);
        let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(spans, vec![(0, 1), (2, 2), (3, 3)]);
    }

    #[test]
    fn a_newline_only_text_is_two_empty_lines() {
        let text = "\n";
        let r = run(text);
        let mut lines = Vec::new();
        wrap_lines(&r, text, 100., &mut lines);
        assert_eq!(lines.iter().map(|l| (l.start, l.end)).collect::<Vec<_>>(), vec![(0, 0), (1, 1)]);
    }

    #[test]
    fn a_line_never_breaks_inside_a_cluster() {
        // Glyphs 0 and 1 are one character drawn as two glyphs: one cluster.
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, cluster, font: FontId(0) };
        let run = ShapedRun { glyphs: vec![glyph(0., 0), glyph(12., 0), glyph(16., 1)], width: 20., metrics: FontMetrics::default() };
        let mut lines = Vec::new();
        wrap_lines(&run, "ab", 10., &mut lines);
        let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(spans, vec![(0, 2), (2, 3)]);
    }

    /// "aa", then one character drawn as two glyphs of one cluster.
    fn pair_run(second_end: f32) -> ShapedRun {
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, cluster, font: FontId(0) };
        let glyphs = vec![glyph(0., 0), glyph(10., 1), glyph(20., 2), glyph(32., 2)];
        ShapedRun { glyphs, width: second_end, metrics: FontMetrics::default() }
    }

    #[test]
    fn a_two_glyph_character_that_does_not_fit_moves_whole_to_the_next_line() {
        let run = pair_run(44.);
        // Widths between the first glyph's end (32) and the second's (44).
        for width in [32., 36., 43.9] {
            let mut lines = Vec::new();
            wrap_lines(&run, "aa\u{1F48B}", width, &mut lines);
            let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
            assert_eq!(spans, vec![(0, 2), (2, 4)], "width {width}");
        }
    }

    #[test]
    fn a_two_glyph_character_alone_on_a_line_stays_whole() {
        let run = pair_run(44.);
        let mut lines = Vec::new();
        wrap_lines(&run, "aa\u{1F48B}", 15., &mut lines);
        let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(spans, vec![(0, 1), (1, 2), (2, 4)]);
    }

    #[test]
    fn a_space_before_a_two_glyph_character_is_still_the_break() {
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, cluster, font: FontId(0) };
        let glyphs = vec![glyph(0., 0), glyph(10., 1), glyph(20., 2), glyph(32., 2)];
        let run = ShapedRun { glyphs, width: 44., metrics: FontMetrics::default() };
        let mut lines = Vec::new();
        wrap_lines(&run, "a \u{1F48B}", 36., &mut lines);
        let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(spans, vec![(0, 1), (2, 4)]);
    }

    #[test]
    fn min_content_is_the_longest_word() {
        let text = "ab abcd a";
        assert_eq!(min_content_width(&run(text), text), 20.);
    }

    #[test]
    fn cache_reuses_and_collects() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let a = cache.shape(&mut fake, FontId(1), 10., "x", 0);
        let b = cache.shape(&mut fake, FontId(1), 10., "x", 1);
        assert!(Rc::ptr_eq(&a, &b));
        assert_eq!(fake.shaped, 1);
        drop((a, b));
        for i in 0..SHAPE_CACHE_SOFT_CAP + 10 {
            cache.shape(&mut fake, FontId(1), 10., &i.to_string(), 2);
        }
        cache.collect(1000, 10);
        assert_eq!(cache.len(), 0);
    }
}
