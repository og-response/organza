//! Text: the trait a platform's text backend implements, the values it trades
//! (fonts, glyphs, runs and places in the atlas), and line wrapping.
//! [`FakeText`] is a headless backend for tests and examples.
//!
//! The backend's glyph atlas is shared by all text. When a glyph finds no room,
//! the atlas starts over and every layer is encoded again. If the glyphs still
//! do not fit, the ones left out are not drawn until the next start over, which
//! waits a second when the last one left some out. A page with more distinct
//! glyphs than the atlas holds at once, such as a long list of text, needs
//! [`crate::VirtualList`] so that only the rows in view are built.

use std::collections::hash_map::Entry;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::hash::{FastHasher, FastMap};

use crate::color::Color;

/// A resolved font face, handed out by the [`TextBackend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct FontId(pub u32);

/// A font to shape with: a family, a weight, italic, tabular figures and ligatures.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontSpec {
    /// `None` is the platform's UI font.
    pub family: Option<Rc<str>>,
    /// The weight on the CSS scale: 400 is regular, 700 bold.
    pub weight: u16,
    /// Whether the italic face is used.
    pub italic: bool,
    /// Tabular figures (`tnum`): every digit has the same advance.
    pub tabular: bool,
    /// The common ligatures (`liga` and `clig`), on unless the text has letter spacing.
    pub ligatures: bool,
}

impl Default for FontSpec {
    fn default() -> Self {
        Self { family: None, weight: 400, italic: false, tabular: false, ligatures: true }
    }
}

/// Distances from the baseline of a font, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct FontMetrics {
    /// How far the font reaches above the baseline, in logical pixels.
    pub ascent: f32,
    /// How far the font reaches below the baseline, in logical pixels.
    pub descent: f32,
}

/// One glyph of a shaped run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// The glyph's id in its font.
    pub id: u16,
    /// The glyph's x in logical pixels, from the start of the run.
    pub x: f32,
    /// How far above the baseline the glyph's origin is. Marks of Hindi, Arabic
    /// and other scripts sit above or below it.
    pub y: f32,
    /// Byte offset of the cluster in the source text.
    pub cluster: u32,
    /// The face that has the glyph: the run's own, or a fallback.
    pub font: FontId,
}

/// A run of text shaped into glyphs, with its width and font metrics.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShapedRun {
    /// The glyphs, in order.
    pub glyphs: Vec<ShapedGlyph>,
    /// The advance of the whole run, in logical pixels.
    pub width: f32,
    /// The font metrics of the run's font.
    pub metrics: FontMetrics,
}

/// A glyph raster request: the font size in logical pixels, the device
/// pixels per logical pixel, and a quarter-pixel x phase in device pixels.
/// The font is drawn at its logical size, so that its shapes match the
/// system's at every scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    /// The font of the glyph.
    pub font: FontId,
    /// The glyph's id in its font.
    pub glyph: u16,
    /// The font size, as the bits of an `f32`.
    pub size_bits: u32,
    /// The device pixels per logical pixel, as the bits of an `f32`.
    pub scale_bits: u32,
    /// The horizontal phase of the glyph, from 0 to `SUBPIXEL_VARIANTS - 1`.
    pub subpixel: u8,
}

/// Where a rasterised glyph lives in the atlas, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct AtlasGlyph {
    /// The place in the atlas: x, y, width and height, in device pixels.
    pub atlas: [u16; 4],
    /// The offset of the glyph's left edge from its origin, in device pixels.
    pub left: i16,
    /// How far the glyph's top edge is above the baseline, in device pixels.
    pub top: i16,
    /// An emoji: its own colours, drawn from the colour atlas.
    pub colored: bool,
}

/// The platform text system: shaping and glyph rasterisation.
pub trait TextBackend {
    /// The face for `spec`. The backend loads it on first use.
    fn font(&mut self, spec: &FontSpec) -> FontId;
    /// Shapes `text` at `size` logical pixels into a run of glyphs.
    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun;
    /// Shapes `text` into `out`, in place of the run it held. A backend that
    /// writes the glyphs into `out.glyphs` keeps that list's memory, so a run
    /// whose glyphs fit in it allocates nothing. By default this is
    /// [`TextBackend::shape`], which makes a new list.
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        *out = self.shape(font, size, text);
    }
    /// Rasterises the glyph into the atlas on first use. `None` when the
    /// glyph has no pixels.
    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph>;
    /// Puts a coverage mask (one byte per pixel, row by row from the top)
    /// into the atlas. Returns its rectangle in device pixels, `None` when
    /// it does not fit.
    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]>;
    /// Whether a glyph or a mask found no room in the atlas since the last
    /// call.
    fn out_of_room(&mut self) -> bool {
        false
    }
    /// Empties every atlas that found no room since it last started over.
    /// The places handed out before are then stale.
    fn start_over(&mut self) {}
    /// Gives back every atlas and what else can be made again. The places
    /// handed out before are then stale. See [`crate::Trim::Hidden`].
    fn release(&mut self) {}
}

/// The number of horizontal phases a glyph is rasterised at within one device pixel.
pub const SUBPIXEL_VARIANTS: f32 = 4.;

/// The height of a line of text.
#[derive(Clone, Debug, PartialEq)]
pub enum LineHeight {
    /// A multiple of the font size, such as 1.5.
    Relative(f32),
    /// A height in logical pixels.
    Px(f32),
}

/// Where each line of a text sits in its box, from the box's left edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// The line starts at the box's left edge.
    #[default]
    Left,
    /// The line is centred in the box.
    Center,
    /// The line ends at the box's right edge.
    Right,
}

/// How text is set: its font, size, line height, colour, alignment, decorations and wrapping.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// The font.
    pub font: FontSpec,
    /// The font size, in logical pixels.
    pub size: f32,
    /// The height of a line.
    pub line_height: LineHeight,
    /// The space added after each character, in logical pixels. [`crate::El::letter_spacing`]
    /// sets it, and turns the ligatures of the font off with it.
    pub letter_spacing: f32,
    /// The colour of the text.
    pub color: Color,
    /// Whether the text wraps at the width of its box. When false, it stays on one line.
    pub wrap: bool,
    /// The most lines the text takes. Text left out ends the last line in "…". 0 is no limit.
    pub max_lines: u32,
    /// Where each line sits in the box.
    pub align: TextAlign,
    /// Whether each line has a rule under it.
    pub underline: bool,
    /// Whether each line has a rule through its middle.
    pub line_through: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: FontSpec::default(),
            size: 16.,
            line_height: LineHeight::Relative(1.618_034),
            letter_spacing: 0.,
            color: Color::BLACK,
            wrap: true,
            max_lines: 0,
            align: TextAlign::Left,
            underline: false,
            line_through: false,
        }
    }
}

impl TextStyle {
    /// The height of a line in logical pixels.
    /// A relative height is measured from the usable font size, so it is 0 for a size that draws nothing.
    pub fn line_height_px(&self) -> f32 {
        match self.line_height {
            LineHeight::Relative(r) => usable_size(self.size).unwrap_or(0.) * r,
            LineHeight::Px(px) => px,
        }
    }
}

/// `run` with `spacing` logical pixels after each cluster, so that everything
/// that reads the places of glyphs and the width follows it: wrapping, the line
/// limit, the caret and the selection. No cluster gets an advance below 0, and a
/// character that shows nothing gets no spacing, as in CSS.
///
/// The glyphs are in the order of their places, so a wide mark can come after
/// the start of the next cluster. Each glyph moves with the first of its cluster.
pub(crate) fn letter_spaced(run: &ShapedRun, text: &str, spacing: f32) -> ShapedRun {
    let mut spaced = run.clone();
    let mut moved: FastMap<u32, f32> = FastMap::default();
    let mut shift = 0.;
    let mut last = None;
    // The space after the cluster `last`, its byte and its start, when the next one starts at `to`.
    let after = |last: Option<(u32, f32)>, to: f32| match last {
        Some((byte, from)) if !shows_nothing(text, byte as usize) => spacing.max(-(to - from).max(0.)),
        _ => 0.,
    };
    for g in &mut spaced.glyphs {
        let (cluster, x) = (g.cluster, g.x);
        g.x += *moved.entry(cluster).or_insert_with(|| {
            shift += after(last.replace((cluster, x)), x);
            shift
        });
    }
    spaced.width += shift + after(last, run.width);
    // A spacing near the largest f32 has no sum.
    if !spaced.width.is_finite() {
        return run.clone();
    }
    if !spaced.glyphs.is_sorted_by(|a, b| a.x <= b.x) {
        spaced.glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    spaced
}

/// Whether the character at `byte` is a format character with no width: a soft
/// hyphen, a zero-width space or joiner, a mark of direction.
fn shows_nothing(text: &str, byte: usize) -> bool {
    let c = text.get(byte..).and_then(|rest| rest.chars().next());
    c.is_some_and(|c| {
        matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
    })
}

/// A line of a wrapped run: glyphs `start..end`, shifted left by `x0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSpan {
    /// The index of the first glyph of the line.
    pub start: u32,
    /// The index one past the line's last glyph.
    pub end: u32,
    /// How far the line is shifted left, in logical pixels, so that it starts at 0.
    pub x0: f32,
    /// The width of the line, in logical pixels.
    pub width: f32,
}

impl LineSpan {
    /// The one line that holds all of `run`, unshifted.
    pub(crate) fn whole(run: &ShapedRun) -> LineSpan {
        LineSpan { start: 0, end: run.glyphs.len() as u32, x0: 0., width: run.width }
    }
}

/// How far a line of `line_width` moves right inside a box of `box_width`.
/// A line wider than the box is not moved.
pub(crate) fn line_shift(align: TextAlign, box_width: f32, line_width: f32) -> f32 {
    let free = box_width - line_width;
    if free <= 0. {
        return 0.;
    }
    match align {
        TextAlign::Left => 0.,
        TextAlign::Center => free / 2.,
        TextAlign::Right => free,
    }
}

/// Whether the byte at `at` of the text is a space or a tab.
fn is_space_at(bytes: &[u8], at: usize) -> bool {
    at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b'\t')
}

/// Breaks `run` into lines no wider than `max_width`, after whitespace. A
/// newline always ends a line, and is not part of it.
#[doc(hidden)]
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
    let is_space = |i: usize| is_space_at(bytes, byte_at(i));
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
        out.push(LineSpan { start: start as u32, end: visible_end as u32, x0, width: x_at(visible_end) - x0 });
        if line_end >= n && !hard_break {
            break;
        }
        start = line_end;
    }
}

/// The widest unbreakable piece of `run`: its min-content width.
#[allow(clippy::needless_range_loop)]
pub(crate) fn min_content_width(run: &ShapedRun, text: &str) -> f32 {
    let bytes = text.as_bytes();
    let n = run.glyphs.len();
    let x_at = |i: usize| if i < n { run.glyphs[i].x } else { run.width };
    let mut widest: f32 = 0.;
    let mut word_start: Option<usize> = None;
    for i in 0..=n {
        let space = i < n && is_space_at(bytes, run.glyphs[i].cluster as usize);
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

/// Whether two runs of two texts break and are cut the same way at every
/// width: their glyphs start at the same places, and their spaces and clusters
/// are in the same places.
pub(crate) fn breaks_alike(a: &ShapedRun, a_text: &str, b: &ShapedRun, b_text: &str) -> bool {
    let starts_cluster = |run: &ShapedRun, i: usize| i > 0 && run.glyphs[i].cluster != run.glyphs[i - 1].cluster;
    let is_space = |run: &ShapedRun, text: &str, i: usize| is_space_at(text.as_bytes(), run.glyphs[i].cluster as usize);
    a.glyphs.len() == b.glyphs.len()
        && (0..a.glyphs.len()).all(|i| {
            a.glyphs[i].x == b.glyphs[i].x
                && starts_cluster(a, i) == starts_cluster(b, i)
                && is_space(a, a_text, i) == is_space(b, b_text, i)
        })
}

/// The lines of `run` in at most `n` lines of `width`, the last one ending in
/// `ellipsis` (its width) when text is left out. Returns whether text is left
/// out. A text that does not wrap is one line, cut at `width`. `lines` is the
/// unlimited layout of the text when nothing is cut.
pub(crate) fn limit_lines(
    run: &ShapedRun,
    text: &str,
    wrap: bool,
    n: usize,
    width: f32,
    ellipsis: f32,
    lines: &mut Vec<LineSpan>,
) -> bool {
    if run.width <= width + 0.01 && !text.contains('\n') {
        lines.clear();
        lines.push(LineSpan::whole(run));
    } else {
        wrap_lines(run, text, if wrap { width } else { f32::INFINITY }, lines);
    }
    let n = if wrap { n } else { 1 };
    let overflow = lines.len() > n || (!wrap && lines[0].width > width + 0.01);
    if !overflow {
        return false;
    }
    lines.truncate(n);
    cut_last_line(run, text, width, ellipsis, lines);
    true
}

/// Rebuilds the last line, the one at the limit, as the longest run of whole
/// clusters from its start that stops at a newline and leaves room for the
/// ellipsis in `width`, then the ellipsis. Its width includes the ellipsis.
fn cut_last_line(run: &ShapedRun, text: &str, width: f32, ellipsis: f32, lines: &mut [LineSpan]) {
    let Some(line) = lines.last_mut() else { return };
    let glyphs = &run.glyphs;
    let n = glyphs.len();
    let bytes = text.as_bytes();
    let x_at = |i: usize| if i < n { glyphs[i].x } else { run.width };
    let byte_at = |i: usize| glyphs[i].cluster as usize;
    let start = line.start as usize;
    let x0 = line.x0;
    let stop = (start..n).find(|&i| byte_at(i) < bytes.len() && bytes[byte_at(i)] == b'\n').unwrap_or(n);
    let is_boundary = |e: usize| e == start || e >= n || glyphs[e].cluster != glyphs[e - 1].cluster;
    let room = |e: usize| x_at(e) - x0 + ellipsis <= width + 0.01;
    let end = (start..=stop).rev().find(|&e| is_boundary(e) && room(e)).unwrap_or(start);
    let mut visible = end;
    while visible > start && is_space_at(bytes, byte_at(visible - 1)) {
        visible -= 1;
    }
    *line = LineSpan { start: start as u32, end: visible as u32, x0, width: x_at(visible) - x0 + ellipsis };
}

struct ShapeEntry {
    font: FontId,
    size_bits: u32,
    text: Box<str>,
    run: Rc<ShapedRun>,
    last_used: u64,
}

/// The entries that share one hash. Almost every bucket holds one, which
/// takes no block of its own.
enum Bucket {
    One(ShapeEntry),
    Many(Vec<ShapeEntry>),
}

impl Bucket {
    fn entries(&mut self) -> &mut [ShapeEntry] {
        match self {
            Bucket::One(entry) => std::slice::from_mut(entry),
            Bucket::Many(entries) => entries,
        }
    }

    fn as_slice(&self) -> &[ShapeEntry] {
        match self {
            Bucket::One(entry) => std::slice::from_ref(entry),
            Bucket::Many(entries) => entries,
        }
    }

    fn push(&mut self, entry: ShapeEntry) {
        match self {
            Bucket::Many(entries) => entries.push(entry),
            Bucket::One(_) => {
                let Bucket::One(first) = std::mem::replace(self, Bucket::Many(Vec::new())) else { unreachable!() };
                *self = Bucket::Many(vec![first, entry]);
            }
        }
    }

    /// Keeps the entries `keep` says yes to. Returns false when none is left.
    fn retain(&mut self, mut keep: impl FnMut(&ShapeEntry) -> bool) -> bool {
        match self {
            Bucket::One(entry) => keep(entry),
            Bucket::Many(entries) => {
                entries.retain(|e| keep(e));
                !entries.is_empty()
            }
        }
    }
}

/// Shaped runs keyed by font, size and text, kept while recently used.
pub(crate) struct ShapeCache {
    entries: FastMap<u64, Bucket>,
    len: usize,
    bytes: usize,
    /// The bytes and entries the next collection waits for.
    byte_limit: usize,
    len_limit: usize,
    /// Collections that scanned the entries, counted by the tests.
    #[cfg(test)]
    pub(crate) scans: usize,
    pub(crate) hits: u64,
    pub(crate) misses: u64,
}

impl Default for ShapeCache {
    fn default() -> Self {
        Self {
            entries: FastMap::default(),
            len: 0,
            bytes: 0,
            byte_limit: SHAPE_CACHE_BYTE_CAP,
            len_limit: SHAPE_CACHE_SOFT_CAP,
            #[cfg(test)]
            scans: 0,
            hits: 0,
            misses: 0,
        }
    }
}

const SHAPE_CACHE_SOFT_CAP: usize = 8192;
const SHAPE_CACHE_BYTE_CAP: usize = 8 * 1024 * 1024;
/// Frames a shape stays cached once the cache is over its byte cap.
const SHAPE_CACHE_BYTE_KEEP_FRAMES: u64 = 2;

/// The bytes a cached shape holds: its text and its glyphs.
fn entry_bytes(text: &str, run: &ShapedRun) -> usize {
    text.len() + run.glyphs.len() * std::mem::size_of::<ShapedGlyph>()
}

/// The largest font size that is shaped. Larger text draws nothing.
const MAX_FONT_SIZE: f32 = 4096.;

/// Font sizes are rounded to a multiple of this many logical pixels.
const SIZE_STEP: f32 = 1. / 16.;

/// The size text is shaped and keyed at: the size rounded to the nearest
/// 1/16 px. `None` when the size is not finite, rounds to a size that is not
/// positive, or is too large. Such text draws nothing.
pub(crate) fn usable_size(size: f32) -> Option<f32> {
    if !size.is_finite() {
        return None;
    }
    let rounded = (size / SIZE_STEP).round() * SIZE_STEP;
    (rounded > 0. && rounded <= MAX_FONT_SIZE).then_some(rounded)
}

impl ShapeCache {
    pub(crate) fn shape(
        &mut self,
        backend: &mut dyn TextBackend,
        font: FontId,
        size: f32,
        text: &str,
        frame: u64,
    ) -> Rc<ShapedRun> {
        let Some(size) = usable_size(size) else { return Rc::new(ShapedRun::default()) };
        let size_bits = size.to_bits();
        let mut h = FastHasher::default();
        font.hash(&mut h);
        size_bits.hash(&mut h);
        text.hash(&mut h);
        self.shape_in(h.finish(), backend, font, size, text, frame)
    }

    /// `shape` for the bucket `key`. The tests give different texts one key.
    fn shape_in(
        &mut self,
        key: u64,
        backend: &mut dyn TextBackend,
        font: FontId,
        size: f32,
        text: &str,
        frame: u64,
    ) -> Rc<ShapedRun> {
        let size_bits = size.to_bits();
        let mut slot = self.entries.entry(key);
        if let Entry::Occupied(o) = &mut slot {
            let found = o
                .get_mut()
                .entries()
                .iter_mut()
                .find(|e| e.font == font && e.size_bits == size_bits && &*e.text == text);
            if let Some(e) = found {
                e.last_used = frame;
                self.hits += 1;
                return e.run.clone();
            }
        }
        self.misses += 1;
        let run = Rc::new(backend.shape(font, size, text));
        self.bytes += entry_bytes(text, &run);
        let entry = ShapeEntry { font, size_bits, text: text.into(), run: run.clone(), last_used: frame };
        match slot {
            Entry::Occupied(mut o) => o.get_mut().push(entry),
            Entry::Vacant(v) => {
                v.insert(Bucket::One(entry));
            }
        }
        self.len += 1;
        run
    }

    /// Drops entries unused for `keep_frames` once the cache is over its
    /// entry limit. Over its byte limit it drops entries unused for the last
    /// few frames only. A scan that keeps most entries raises the limits to
    /// 1.5 times what it kept, so a cache full of shapes in use is not
    /// scanned every frame.
    pub(crate) fn collect(&mut self, frame: u64, keep_frames: u64) {
        let over_bytes = self.bytes > self.byte_limit;
        if self.len <= self.len_limit && !over_bytes {
            return;
        }
        #[cfg(test)]
        {
            self.scans += 1;
        }
        let keep = if over_bytes { SHAPE_CACHE_BYTE_KEEP_FRAMES } else { keep_frames };
        let (mut len, mut bytes) = (0, 0);
        self.entries.retain(|_, bucket| {
            let any = bucket.retain(|e| frame.saturating_sub(e.last_used) <= keep || Rc::strong_count(&e.run) > 1);
            if any {
                len += bucket.as_slice().len();
                bytes += bucket.as_slice().iter().map(|e| entry_bytes(&e.text, &e.run)).sum::<usize>();
            }
            any
        });
        self.len = len;
        self.bytes = bytes;
        self.byte_limit = SHAPE_CACHE_BYTE_CAP.max(bytes / 2 * 3);
        self.len_limit = SHAPE_CACHE_SOFT_CAP.max(len / 2 * 3);
    }

    /// Drops the entries that no node shows, and the room they took.
    pub(crate) fn drop_unused(&mut self) {
        let (mut len, mut bytes) = (0, 0);
        self.entries.retain(|_, bucket| {
            let any = bucket.retain(|e| Rc::strong_count(&e.run) > 1);
            if any {
                len += bucket.as_slice().len();
                bytes += bucket.as_slice().iter().map(|e| entry_bytes(&e.text, &e.run)).sum::<usize>();
            }
            any
        });
        self.entries.shrink_to_fit();
        (self.len, self.bytes) = (len, bytes);
        self.byte_limit = SHAPE_CACHE_BYTE_CAP.max(bytes / 2 * 3);
        self.len_limit = SHAPE_CACHE_SOFT_CAP.max(len / 2 * 3);
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// The bytes of the text and glyphs of the cached runs.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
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
    /// How many runs were shaped. Used by tests.
    pub shaped: usize,
}

impl TextBackend for FakeText {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        FontId(spec.weight as u32 | (spec.italic as u32) << 16)
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let mut run = ShapedRun::default();
        self.shape_into(font, size, text, &mut run);
        run
    }

    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        self.shaped += 1;
        let advance = size * 0.5;
        out.glyphs.clear();
        out.glyphs.extend(text.char_indices().enumerate().map(|(i, (byte, ch))| ShapedGlyph {
            id: fake_glyph_id(ch),
            x: i as f32 * advance,
            y: 0.,
            cluster: byte as u32,
            font,
        }));
        out.width = out.glyphs.len() as f32 * advance;
        out.metrics = FontMetrics { ascent: size * 0.8, descent: size * 0.2 };
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        let colored = key.glyph >= FAKE_EMOJI_IDS;
        (key.glyph != ' ' as u16).then_some(AtlasGlyph { atlas: [0, 0, 4, 8], left: 0, top: 8, colored })
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        if width == 0 || height == 0 || width.checked_mul(height) != Some(coverage.len()) {
            return None;
        }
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
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, y: 0., cluster, font: FontId(0) };
        let run = ShapedRun {
            glyphs: vec![glyph(0., 0), glyph(12., 0), glyph(16., 1)],
            width: 20.,
            metrics: FontMetrics::default(),
        };
        let mut lines = Vec::new();
        wrap_lines(&run, "ab", 10., &mut lines);
        let spans: Vec<(u32, u32)> = lines.iter().map(|l| (l.start, l.end)).collect();
        assert_eq!(spans, vec![(0, 2), (2, 3)]);
    }

    /// "aa", then one character drawn as two glyphs of one cluster.
    fn pair_run(second_end: f32) -> ShapedRun {
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, y: 0., cluster, font: FontId(0) };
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
        let glyph = |x: f32, cluster: u32| ShapedGlyph { id: 1, x, y: 0., cluster, font: FontId(0) };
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

    /// The lines of `text` in at most `n` lines of `width`, cut with "…" (5 wide at size 10).
    fn limited(text: &str, wrap: bool, n: usize, width: f32) -> (bool, Vec<LineSpan>) {
        let mut lines = Vec::new();
        let cut = limit_lines(&run(text), text, wrap, n, width, run("…").width, &mut lines);
        (cut, lines)
    }

    #[test]
    fn text_within_its_limit_is_laid_out_as_without_it() {
        let (cut, lines) = limited("aaa bbb", true, 2, 100.);
        assert!(!cut);
        assert_eq!(lines, vec![LineSpan::whole(&run("aaa bbb"))]);
    }

    #[test]
    fn the_last_kept_line_is_the_longest_run_that_leaves_room_for_the_ellipsis() {
        // "aaa bbb" is 35 wide and "…" 5: the run ends after the 7th glyph, at 40.
        let (cut, lines) = limited("aaa bbb ccc", true, 1, 40.);
        assert!(cut);
        assert_eq!(lines, vec![LineSpan { start: 0, end: 7, x0: 0., width: 40. }]);
    }

    #[test]
    fn spaces_before_the_ellipsis_are_left_out() {
        // The longest run that fits with "…" in 25 is "aaa " (25 with "…"). Its space goes, so the line is "aaa…" at 20.
        let (cut, lines) = limited("aaa  ccc", true, 1, 25.);
        assert!(cut);
        assert_eq!(lines, vec![LineSpan { start: 0, end: 3, x0: 0., width: 20. }]);
    }

    #[test]
    fn a_newline_ends_the_kept_line_and_counts_as_more_text() {
        let (cut, lines) = limited("ab\ncd", true, 1, 100.);
        assert!(cut);
        assert_eq!(lines, vec![LineSpan { start: 0, end: 2, x0: 0., width: 15. }]);
    }

    #[test]
    fn a_trailing_newline_counts_as_more_text() {
        let (cut, lines) = limited("ab\n", true, 1, 100.);
        assert!(cut);
        assert_eq!(lines[0], LineSpan { start: 0, end: 2, x0: 0., width: 15. });
    }

    #[test]
    fn with_no_room_for_the_ellipsis_the_line_holds_only_it() {
        let (cut, lines) = limited("abc", true, 1, 3.);
        assert!(cut);
        assert_eq!(lines, vec![LineSpan { start: 0, end: 0, x0: 0., width: 5. }]);
    }

    #[test]
    fn the_lines_before_the_last_kept_one_stay_as_they_are() {
        let (cut, lines) = limited("aa\nbb\ncc", true, 2, 100.);
        assert!(cut);
        assert_eq!(
            lines,
            vec![LineSpan { start: 0, end: 2, x0: 0., width: 10. }, LineSpan { start: 3, end: 5, x0: 15., width: 15. }]
        );
    }

    #[test]
    fn a_nowrap_text_wider_than_its_box_is_cut_at_the_box_width() {
        let (cut, lines) = limited("abcdef", false, 1, 20.);
        assert!(cut);
        assert_eq!(lines, vec![LineSpan { start: 0, end: 3, x0: 0., width: 20. }]);
    }

    #[test]
    fn a_nowrap_text_that_fits_is_not_cut() {
        let (cut, lines) = limited("abc", false, 1, 20.);
        assert!(!cut);
        assert_eq!(lines, vec![LineSpan::whole(&run("abc"))]);
    }
}

#[cfg(test)]
mod shape_budget_tests {
    use super::*;

    const MB: usize = 1024 * 1024;

    #[test]
    fn editing_a_long_text_keeps_the_cache_under_16_mb() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let long = "x".repeat(100_000);
        for frame in 0..300u64 {
            let text = format!("{frame}{long}");
            cache.shape(&mut fake, FontId(1), 10., &text, frame);
            cache.collect(frame, 120);
            assert!(cache.bytes() <= 16 * MB, "frame {frame} holds {} bytes", cache.bytes());
        }
    }

    #[test]
    fn a_cache_full_of_shapes_in_use_is_not_scanned_every_frame() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let long = "z".repeat(100_000);
        let kept: Vec<Rc<ShapedRun>> =
            (0..8).map(|i| cache.shape(&mut fake, FontId(1), 10., &format!("{i}{long}"), 0)).collect();
        assert!(cache.bytes() >= 12 * MB);
        cache.collect(0, 120);
        for frame in 1..=120 {
            cache.collect(frame, 120);
        }
        assert!(cache.scans <= 1, "scanned {} times", cache.scans);
        drop(kept);
        for frame in 121..150u64 {
            cache.shape(&mut fake, FontId(1), 10., &format!("n{frame}{long}"), frame);
            cache.collect(frame, 120);
        }
        let misses = cache.misses;
        cache.shape(&mut fake, FontId(1), 10., &format!("0{long}"), 150);
        assert_eq!(cache.misses, misses + 1, "the old shape was dropped");
    }

    #[test]
    fn a_shape_used_in_the_last_frames_stays_when_the_cache_is_over_its_byte_cap() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let long = "y".repeat(100_000);
        for frame in 0..100u64 {
            cache.shape(&mut fake, FontId(1), 10., &format!("{frame}{long}"), frame);
            cache.collect(frame, 120);
        }
        let last = format!("99{long}");
        let hits = cache.hits;
        cache.shape(&mut fake, FontId(1), 10., &last, 100);
        assert_eq!(cache.hits, hits + 1, "the last shape is still cached");
    }
}

#[cfg(test)]
mod shape_bucket_tests {
    use super::*;

    const KEY: u64 = 7;

    fn shape(cache: &mut ShapeCache, fake: &mut FakeText, key: u64, text: &str, frame: u64) -> Rc<ShapedRun> {
        cache.shape_in(key, fake, FontId(1), 10., text, frame)
    }

    /// Fills the cache past its entry limit with entries of their own, used at `frame`.
    fn fill(cache: &mut ShapeCache, fake: &mut FakeText, frame: u64) -> usize {
        let n = SHAPE_CACHE_SOFT_CAP + 1;
        for i in 0..n {
            shape(cache, fake, 1000 + i as u64, &format!("f{i}"), frame);
        }
        n
    }

    fn bytes_of(cache: &ShapeCache) -> usize {
        cache.entries.values().flat_map(|b| b.as_slice()).map(|e| entry_bytes(&e.text, &e.run)).sum()
    }

    #[test]
    fn a_bucket_with_one_entry_holds_it_inline_and_a_second_makes_it_a_vec() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        shape(&mut cache, &mut fake, KEY, "a", 0);
        assert!(matches!(cache.entries[&KEY], Bucket::One(_)));
        shape(&mut cache, &mut fake, KEY, "b", 0);
        assert!(matches!(&cache.entries[&KEY], Bucket::Many(v) if v.len() == 2));
        shape(&mut cache, &mut fake, KEY, "c", 0);
        assert_eq!(cache.entries[&KEY].as_slice().len(), 3);
    }

    #[test]
    fn texts_with_one_hash_are_told_apart_and_counted() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let a = shape(&mut cache, &mut fake, KEY, "a", 0);
        let b = shape(&mut cache, &mut fake, KEY, "bb", 0);
        assert!(!Rc::ptr_eq(&a, &b));
        assert!(Rc::ptr_eq(&a, &shape(&mut cache, &mut fake, KEY, "a", 1)));
        assert!(Rc::ptr_eq(&b, &shape(&mut cache, &mut fake, KEY, "bb", 1)));
        assert_eq!((cache.len(), cache.hits, cache.misses, fake.shaped), (2, 2, 2, 2));
        assert_eq!(cache.bytes(), bytes_of(&cache));
    }

    #[test]
    fn a_font_or_size_that_differs_is_a_different_entry_under_one_hash() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        cache.shape_in(KEY, &mut fake, FontId(1), 10., "a", 0);
        cache.shape_in(KEY, &mut fake, FontId(2), 10., "a", 0);
        cache.shape_in(KEY, &mut fake, FontId(1), 12., "a", 0);
        assert_eq!((cache.len(), cache.misses, cache.hits), (3, 3, 0));
    }

    #[test]
    fn a_collection_drops_the_old_entry_of_a_bucket_and_keeps_the_one_in_use() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        drop(shape(&mut cache, &mut fake, KEY, "old", 0));
        drop(shape(&mut cache, &mut fake, KEY, "new", 50));
        let filler = fill(&mut cache, &mut fake, 50);
        cache.collect(60, 20);
        assert_eq!(cache.len(), filler + 1);
        assert_eq!(cache.bytes(), bytes_of(&cache));
        let misses = cache.misses;
        shape(&mut cache, &mut fake, KEY, "new", 61);
        assert_eq!(cache.misses, misses, "the new entry stayed");
        shape(&mut cache, &mut fake, KEY, "old", 61);
        assert_eq!(cache.misses, misses + 1, "the old entry went");
    }

    #[test]
    fn a_collection_keeps_an_old_entry_that_a_run_still_uses() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        let held = shape(&mut cache, &mut fake, KEY, "held", 0);
        drop(shape(&mut cache, &mut fake, KEY, "gone", 0));
        fill(&mut cache, &mut fake, 50);
        cache.collect(60, 20);
        assert!(Rc::ptr_eq(&held, &shape(&mut cache, &mut fake, KEY, "held", 61)));
        assert_eq!(cache.hits, 1);
    }

    #[test]
    fn a_collection_removes_a_bucket_whose_entries_are_all_old() {
        let mut cache = ShapeCache::default();
        let mut fake = FakeText::default();
        drop(shape(&mut cache, &mut fake, KEY, "one", 0));
        drop(shape(&mut cache, &mut fake, KEY + 1, "two", 0));
        drop(shape(&mut cache, &mut fake, KEY + 1, "three", 0));
        let filler = fill(&mut cache, &mut fake, 50);
        cache.collect(60, 20);
        assert_eq!(cache.len(), filler);
        assert!(!cache.entries.contains_key(&KEY) && !cache.entries.contains_key(&(KEY + 1)));
        assert_eq!(cache.bytes(), bytes_of(&cache));
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_size_is_rounded_to_the_nearest_sixteenth() {
        assert_eq!(usable_size(10.03), Some(10.));
        assert_eq!(usable_size(10.04), Some(161. / 16.));
        assert_eq!(usable_size(10.25), Some(10.25), "a multiple of 1/16 is unchanged");
    }

    #[test]
    fn a_size_that_rounds_to_zero_or_is_not_positive_is_not_usable() {
        assert_eq!(usable_size(0.03), None);
        assert_eq!(usable_size(0.), None);
        assert_eq!(usable_size(-4.), None);
        assert_eq!(usable_size(f32::NAN), None);
    }

    #[test]
    fn a_relative_line_height_uses_the_rounded_size() {
        let style = TextStyle { size: 10.03, line_height: LineHeight::Relative(2.), ..TextStyle::default() };
        assert_eq!(style.line_height_px(), 20.);
    }
}
