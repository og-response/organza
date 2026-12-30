//! Shaping with CTLine and glyph rasterisation into the Metal atlases.

use std::borrow::Cow;
use std::fmt::Write;

use organza::font_tables::SimplePlan;
use organza::hash::{FastMap, FastSet};
use organza::text::{
    AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun, TextBackend,
};

use organza::Room;

use crate::atlas::SharedAtlas;
use crate::bitmap::{Format, with_context};
use crate::line_text::OrganzaLineText;
use crate::renderer::Renderer;
use crate::simple_shaper::{Fast, Learned, MAX_LEARNED, MAX_PER_SIZE, STALE, SimpleShaper};
use crate::sys::Retained;
#[cfg(target_os = "macos")]
use crate::sys::appkit::NSFont;
use crate::sys::core_foundation::{CFArray, CFData, CFDictionary, CFNumber, CFString};
use crate::sys::core_graphics::CGContext;
use crate::sys::core_text::{self, CTFont, CTFontDescriptor, CTFontSymbolicTraits, CTLine, CTRun};
use crate::sys::geometry::{CGFloat, CGPoint, CGRect, CGSize};
#[cfg(target_os = "ios")]
use crate::sys::uikit::UIFont as NSFont;

enum Face {
    System {
        weight: CGFloat,
        tabular: bool,
        italic: bool,
    },
    Named {
        name: Retained<CFString>,
        weight: u16,
        italic: bool,
    },
    /// A font the app ships, or a fallback font CoreText picked for characters the face lacks.
    Concrete {
        font: Retained<CTFont>,
    },
    /// The face of a text that has no font: only those of the app were allowed, and it ships none.
    Nothing,
}

/// A font the app ships.
struct Shipped {
    font: Retained<CTFont>,
    descriptor: Retained<CTFontDescriptor>,
    family: String,
    weight: u16,
    italic: bool,
}

impl Shipped {
    /// The fonts in the file whose bytes these are: none when it is no font.
    fn in_file(bytes: Cow<'static, [u8]>) -> Vec<Shipped> {
        let one = |descriptor: Retained<CTFontDescriptor>| {
            let font = CTFont::with_descriptor(&descriptor, ANY_SIZE);
            let traits = descriptor.traits();
            // SAFETY: the traits are objects of Core Foundation.
            let weight = traits.and_then(|traits| unsafe { traits.get(core_text::weight_trait()) }?.as_number());
            Shipped {
                family: font.family_name().to_string(),
                weight: weight.map_or(400, css_weight),
                italic: font.symbolic_traits().contains(CTFontSymbolicTraits::Italic),
                descriptor,
                font,
            }
        };
        CTFontDescriptor::in_file(&CFData::of(bytes)).into_iter().map(one).collect()
    }

    /// How far its weight is from `weight`. Between two at the same distance, the lighter one is nearer up to 500 and
    /// the bolder one above it.
    fn distance(&self, weight: u16) -> (u16, u16) {
        let own = match self.font.weights() {
            Some((least, most)) => f64::from(weight).clamp(least, most) as u16,
            None => self.weight,
        };
        (own.abs_diff(weight), if weight <= 500 { own } else { u16::MAX - own })
    }

    /// The font at `weight`, or at the end of its axis that is nearest. A font without an axis is as it is.
    fn at(&self, weight: u16) -> Retained<CTFont> {
        match self.font.weights() {
            Some((least, most)) => self.font.at_weight(ANY_SIZE, f64::from(weight).clamp(least, most) as i32),
            None => self.font.clone(),
        }
    }
}

/// The size of a font that is only looked at, or made again at another size.
const ANY_SIZE: CGFloat = 12.;

/// How many fonts (one per face and size) are kept. A CTFont takes tens of
/// kilobytes, and an animated text size asks for a new one every frame.
const MAX_SIZED: usize = 512;

/// The most offsets whose memory is kept after a text is shaped. A longer
/// text, such as a large file in an input, gives its memory back.
const MAX_KEPT: usize = 1 << 16;

/// The glyphs read from a run at a time, into memory on the stack.
const CHUNK: usize = 64;

/// How many fonts of runs are remembered by their pointer. Core Text may make a
/// fallback font again for each line, so they are forgotten when there are more.
const MAX_RUN_FONTS: usize = 256;

/// A face at one size, with what every text in it needs.
struct AtSize {
    font: Retained<CTFont>,
    /// The attributes of a text: the font, and no ligatures where they were not asked for.
    attributes: Retained<CFDictionary>,
    metrics: FontMetrics,
    /// What the fast path learned of simple text in it.
    learned: Learned,
    /// The count of shapes when the size was made, and when it last shaped a text.
    born: u64,
    used: u64,
}

/// Text for a [`Ui`](organza::Ui) on Core Text: it shapes runs, and rasterizes
/// their glyphs into the atlases of the [`Renderer`] it was made from.
pub struct CoreText {
    faces: Vec<Face>,
    by_spec: FastMap<FontSpec, FontId>,
    /// The fonts asked for without ligatures.
    unjoined: FastSet<FontId>,
    by_name: FastMap<String, FontId>,
    /// The name of the fallback font being looked up. Only its memory is kept.
    name: String,
    /// The face each font of a run stands for, by the font's pointer and the face asked for, or `None` for one that
    /// the text may not have. The font is kept, so that its pointer names no other font while it is here.
    by_run_font: FastMap<(usize, FontId), (Retained<CTFont>, Option<FontId>)>,
    /// The fonts the app ships, and whether a text may have others.
    shipped: Vec<Shipped>,
    only_shipped: bool,
    /// The attributed string every line is made from.
    line_text: Retained<OrganzaLineText>,
    sized: FastMap<(FontId, u32), AtSize>,
    /// Shapes simple text without Core Text, from what it learned of Core Text's lines.
    simple: SimpleShaper,
    glyphs: FastMap<GlyphKey, Option<AtlasGlyph>>,
    mask: SharedAtlas,
    colour: SharedAtlas,
    bitmap: Vec<u8>,
    /// The byte of each UTF-16 unit of the text being shaped. Only its memory is kept.
    bytes: Vec<u32>,
    /// The number of glyphs drawn into an atlas so far.
    rasterized: usize,
    /// Set when a glyph or a mask found no room, until `out_of_room` reads it.
    refused: bool,
}

/// The atlas has no room for the glyph now. It is not remembered, so a later frame tries again.
struct NoRoom;

/// The weights of CSS and the weights CoreText has for them.
const WEIGHTS: [(u16, CGFloat); 9] =
    [(100, -0.8), (200, -0.6), (300, -0.4), (400, 0.), (500, 0.23), (600, 0.3), (700, 0.4), (800, 0.56), (900, 0.62)];

/// The CoreText weight of the hundred nearest to a CSS weight.
fn ns_weight(css: u16) -> CGFloat {
    let hundred = (css.min(900) + 49) / 100;
    WEIGHTS[hundred.max(1) as usize - 1].1
}

/// The CSS weight nearest to a CoreText weight.
fn css_weight(ns: CGFloat) -> u16 {
    WEIGHTS.iter().min_by(|a, b| (a.1 - ns).abs().total_cmp(&(b.1 - ns).abs())).map_or(400, |w| w.0)
}

/// The italic face of `font`, or `font` itself when its family has none.
fn italic_or_upright(font: Retained<CTFont>, italic: bool, size: CGFloat) -> Retained<CTFont> {
    if !italic {
        return font;
    }
    font.with_traits(size, CTFontSymbolicTraits::Italic).unwrap_or(font)
}

/// The face of the named family nearest to `weight` on the CSS scale. A name
/// that is no family (a face name, for one) is that face. `None` when no
/// installed font has the name.
fn named_face(name: &CFString, weight: u16, size: CGFloat) -> Option<Retained<CTFont>> {
    family_face(name, weight, size).or_else(|| {
        // The system gives a font of its choice for a name that it does not know.
        let font = CTFont::with_name(name, size);
        let asked = name.to_string();
        let is_asked = |own: Retained<CFString>| own.to_string().eq_ignore_ascii_case(&asked);
        [font.postscript_name(), font.full_name(), font.family_name()].into_iter().any(is_asked).then_some(font)
    })
}

/// The upright, normal-width face of the family `name` nearest to `weight`.
/// Between two faces at the same distance, the lighter one up to 500 and the
/// bolder one above it. `None` when the family has no such face, or the
/// name is not the family's own.
fn family_face(name: &CFString, weight: u16, size: CGFloat) -> Option<Retained<CTFont>> {
    let query = CTFontDescriptor::with_attributes(&CFDictionary::pair(core_text::family_name_attribute(), name));
    let faces = query.matching(core_text::family_name_attribute())?;
    let tie = |css: u16| if weight <= 500 { css } else { u16::MAX - css };
    let (_, descriptor) = (0..faces.len())
        // SAFETY: the array holds descriptors.
        .map(|i| unsafe { faces.get::<CTFontDescriptor>(i) })
        .filter_map(|face| Some((css_weight_of(face)?, face)))
        .min_by_key(|(css, _)| (css.abs_diff(weight), tie(*css)))?;
    let font = CTFont::with_descriptor(descriptor, size);
    (font.family_name().to_string() == name.to_string()).then_some(font)
}

/// The face's weight on the CSS scale, or `None` for a face that is italic
/// or not of normal width. The italic face is made from the upright one. A
/// trait that is not said is 0, the normal one: iOS leaves some out.
fn css_weight_of(face: &CTFontDescriptor) -> Option<u16> {
    let traits = face.traits()?;
    // SAFETY: the traits are objects of Core Foundation.
    let number = |key: &CFString| unsafe { traits.get(key) }.and_then(|value| value.as_number()).unwrap_or(0.);
    let symbolic = CTFontSymbolicTraits(number(core_text::symbolic_trait()) as u32);
    let width: CGFloat = number(core_text::width_trait());
    if symbolic.contains(CTFontSymbolicTraits::Italic) || width.abs() > 0.05 {
        return None;
    }
    Some(css_weight(number(core_text::weight_trait())))
}

impl CoreText {
    /// Text with the system's fonts, drawn into the atlases of `renderer`.
    pub fn new(renderer: &Renderer) -> Self {
        CoreText::with_app_fonts(renderer, Vec::new())
    }

    /// Text with the fonts in `fonts` over the system's, each the bytes of a font file: a family is looked for among
    /// them first, and hides an installed one of the same name. The system's fonts draw what they lack. Bytes that
    /// are not a font are skipped.
    pub fn with_app_fonts(renderer: &Renderer, fonts: Vec<Cow<'static, [u8]>>) -> Self {
        CoreText::with(renderer, fonts, false)
    }

    /// Text with only the fonts in `fonts`, each the bytes of a font file, and none of the system's. Bytes that are
    /// not a font are skipped, so with none every run is empty.
    pub fn with_fonts(renderer: &Renderer, fonts: Vec<Vec<u8>>) -> Self {
        CoreText::with(renderer, fonts.into_iter().map(Cow::Owned).collect(), true)
    }

    fn with(renderer: &Renderer, fonts: Vec<Cow<'static, [u8]>>, only_shipped: bool) -> Self {
        CoreText {
            shipped: fonts.into_iter().flat_map(Shipped::in_file).collect(),
            only_shipped,
            faces: Vec::new(),
            by_spec: FastMap::default(),
            unjoined: FastSet::default(),
            by_name: FastMap::default(),
            name: String::new(),
            by_run_font: FastMap::default(),
            line_text: OrganzaLineText::new(),
            sized: FastMap::default(),
            simple: SimpleShaper::new(),
            glyphs: FastMap::default(),
            mask: renderer.atlas.clone(),
            colour: renderer.colour.clone(),
            bitmap: Vec::new(),
            bytes: Vec::new(),
            rasterized: 0,
            refused: false,
        }
    }

    fn ctfont(&mut self, font: FontId, size: f32) -> Retained<CTFont> {
        self.sized(font, size).font.clone()
    }

    /// The face at this size, made the first time it is asked for.
    fn sized(&mut self, font: FontId, size: f32) -> &mut AtSize {
        let key = (font, size.to_bits());
        if !self.sized.contains_key(&key) {
            let sized = self.make_sized(font, size);
            if self.sized.len() == MAX_SIZED {
                self.sized.clear();
                self.simple.learned = 0;
                self.simple.full_until = 0;
            }
            self.sized.insert(key, sized);
        }
        self.sized.get_mut(&key).expect("the size was just made")
    }

    fn make_sized(&self, font: FontId, size: f32) -> AtSize {
        let size_cg = size as CGFloat;
        let ct = match &self.faces[font.0 as usize] {
            Face::System { weight, tabular, italic } => {
                let upright =
                    if *tabular { NSFont::system_tabular(size_cg, *weight) } else { NSFont::system(size_cg, *weight) };
                italic_or_upright(NSFont::into_ct(upright), *italic, size_cg)
            }
            Face::Named { name, weight, italic } => {
                let upright = named_face(name, *weight, size_cg).unwrap_or_else(|| CTFont::with_name(name, size_cg));
                italic_or_upright(upright, *italic, size_cg)
            }
            Face::Concrete { font } => font.resized(size_cg),
            Face::Nothing => unreachable!("a text without a font has no size"),
        };
        let attributes = if self.unjoined.contains(&font) {
            CFDictionary::pairs([
                (core_text::font_attribute(), &ct),
                (core_text::ligature_attribute(), &CFNumber::from_i32(0)),
            ])
        } else {
            CFDictionary::pair(core_text::font_attribute(), &ct)
        };
        AtSize {
            attributes,
            metrics: FontMetrics { ascent: ct.ascent() as f32, descent: ct.descent() as f32 },
            font: ct,
            learned: Learned::default(),
            born: self.simple.shapes,
            used: self.simple.shapes,
        }
    }

    /// The face of a fallback font, found by its name. The name is written into a buffer the backend keeps, so a
    /// face seen before costs no allocation.
    fn concrete_face(&mut self, font: &CTFont) -> FontId {
        let mut name = std::mem::take(&mut self.name);
        name.clear();
        // Writing into a String cannot fail.
        let _ = write!(name, "{}", font.postscript_name());
        let id = match self.by_name.get(name.as_str()) {
            Some(&id) => id,
            None => {
                let id = FontId(self.faces.len() as u32);
                self.faces.push(Face::Concrete { font: Retained::from(font) });
                self.by_name.insert(name.clone(), id);
                id
            }
        };
        self.name = name;
        id
    }

    /// The face that a text of `spec` has.
    fn face_of(&self, spec: &FontSpec) -> Face {
        let family = spec.family.as_deref();
        if let Some(font) = self.shipped_font(family, spec) {
            return Face::Concrete { font };
        }
        if self.only_shipped {
            // Any font of the app is better than none.
            let first = self.shipped.first().and_then(|first| self.shipped_font(Some(&first.family), spec));
            return first.map_or(Face::Nothing, |font| Face::Concrete { font });
        }
        let name = family.map(CFString::from_text);
        match name.filter(|name| named_face(name, spec.weight, ANY_SIZE).is_some()) {
            Some(name) => Face::Named { name, weight: spec.weight, italic: spec.italic },
            None => Face::System { weight: ns_weight(spec.weight), tabular: spec.tabular, italic: spec.italic },
        }
    }

    /// The font of `family` that the app ships and that is nearest to `spec`.
    fn shipped_font(&self, family: Option<&str>, spec: &FontSpec) -> Option<Retained<CTFont>> {
        let own = self.shipped.iter().filter(|own| family.is_some_and(|name| own.family.eq_ignore_ascii_case(name)));
        let font = own.min_by_key(|own| (own.italic != spec.italic, own.distance(spec.weight)))?.at(spec.weight);
        if !self.only_shipped {
            return Some(font);
        }
        let others = CFArray::of(self.shipped.iter().map(|own| &**own.descriptor));
        Some(font.with_attributes(ANY_SIZE, &CFDictionary::pair(core_text::cascade_list_attribute(), &others)))
    }

    /// The face of a run drawn with `run_font` when `asked` was asked for, at the size of `asked_font`: that face
    /// itself, or a fallback face. A font seen before is found by its pointer, without looking at its name. `None`
    /// for a font that the text may not have.
    fn run_face(&mut self, run_font: &CTFont, asked: FontId, asked_font: &CTFont) -> Option<FontId> {
        if std::ptr::eq(run_font, asked_font) {
            return Some(asked);
        }
        let key = (std::ptr::from_ref(run_font) as usize, asked);
        if let Some(&(_, face)) = self.by_run_font.get(&key) {
            return face;
        }
        let name = run_font.postscript_name();
        let is_shipped = |own: &Shipped| own.font.postscript_name() == name;
        let face = if name == asked_font.postscript_name() {
            Some(asked)
        } else if self.only_shipped && !self.shipped.iter().any(is_shipped) {
            None
        } else {
            Some(self.concrete_face(run_font))
        };
        if self.by_run_font.len() == MAX_RUN_FONTS {
            self.by_run_font.clear();
        }
        self.by_run_font.insert(key, (Retained::from(run_font), face));
        face
    }

    /// Shapes `text` with a CTLine into `out`, which is empty.
    fn shape_line(&mut self, font: FontId, ct: &CTFont, attributes: &CFDictionary, text: &str, out: &mut ShapedRun) {
        let line_text = self.line_text.clone();
        let line = CTLine::new(line_text.set(text, attributes));
        let mut utf16_to_byte = std::mem::take(&mut self.bytes);
        utf16_to_byte.clear();
        utf16_to_byte.reserve(text.len() + 1);
        for (byte, ch) in text.char_indices() {
            utf16_to_byte.extend(std::iter::repeat_n(byte as u32, ch.len_utf16()));
        }
        utf16_to_byte.push(text.len() as u32);
        // Only text that can join characters asks Foundation for composed sequences.
        let composed = (!never_joins(text)).then(|| line_text.characters().as_ns());
        let cluster_of = |index: usize| {
            let start = match composed {
                Some(string) if index + 1 < utf16_to_byte.len() => string.composed_character_at(index).location,
                _ => index,
            };
            utf16_to_byte.get(start).copied().unwrap_or(text.len() as u32)
        };
        let glyphs = &mut out.glyphs;
        // How much wider the line is than Core Text made it.
        let mut wider = 0.;
        for run in line.runs() {
            let n = run.len();
            if n == 0 {
                continue;
            }
            let face = match run.font() {
                Some(f) => self.run_face(f, font, ct),
                None => Some(font),
            };
            let Some(face) = face else {
                wider += lacking(run, (font, ct), wider, cluster_of, glyphs);
                continue;
            };
            let (mut ids, mut positions, mut indices) = ([0; CHUNK], [CGPoint::default(); CHUNK], [0; CHUNK]);
            for first in (0..n).step_by(CHUNK) {
                let count = (n - first).min(CHUNK);
                run.read(first, &mut ids[..count], &mut positions[..count], &mut indices[..count]);
                for k in 0..count {
                    glyphs.push(ShapedGlyph {
                        id: ids[k],
                        x: (positions[k].x + wider) as f32,
                        y: positions[k].y as f32,
                        cluster: cluster_of(indices[k] as usize),
                        font: face,
                    });
                }
            }
        }
        if utf16_to_byte.capacity() <= MAX_KEPT {
            self.bytes = utf16_to_byte;
        }
        out.width = (line.width() + wider) as f32;
        drop(line);
        line_text.trim();
    }

    /// Learns the glyphs and advances of `text`, which `plan` takes, at the size of `key`, once the size has been in
    /// use for a while. A size that has learned too much starts over. When all sizes together have, the sizes not
    /// used for a while give up what they learned, and if that is not enough this text teaches nothing: the sizes in
    /// use keep what they know, and the others take Core Text's path as if there were no fast path.
    fn learn(&mut self, plan: &SimplePlan, key: (FontId, u32), ct: &CTFont, attributes: &CFDictionary, text: &str) {
        let Some(at) = self.sized.get_mut(&key) else { return };
        if self.simple.shapes - at.born < self.simple.learn_after {
            return;
        }
        // A text adds at most one glyph and one advance for each byte.
        let most = 2 * text.len();
        if at.learned.len() + most > MAX_PER_SIZE {
            self.simple.learned -= at.learned.len();
            at.learned = Learned::default();
        }
        if self.simple.learned + most > MAX_LEARNED && !self.make_room(most) {
            return;
        }
        let Some(at) = self.sized.get_mut(&key) else { return };
        let added = self.simple.learn(plan, &mut at.learned, ct, attributes, &self.line_text, text);
        self.simple.learned += added;
        self.line_text.trim();
    }

    /// Makes room for `most` more glyphs and advances, if it can, from the sizes not used for [`STALE`] shapes.
    /// When it cannot, it does not look again before one of them could be that old.
    fn make_room(&mut self, most: usize) -> bool {
        let now = self.simple.shapes;
        if now < self.simple.full_until {
            return false;
        }
        let mut next = u64::MAX;
        for at in self.sized.values_mut().filter(|at| at.learned.len() > 0) {
            if now - at.used >= STALE {
                self.simple.learned -= at.learned.len();
                at.learned = Learned::default();
            } else {
                next = next.min(at.used + STALE);
            }
        }
        let room = self.simple.learned + most <= MAX_LEARNED;
        if !room {
            self.simple.full_until = next;
        }
        room
    }

    /// Draws the glyph into its atlas. `Ok(None)` when it has no pixels or
    /// never fits, `Err` when the atlas is full for now.
    fn rasterize(&mut self, key: GlyphKey, colour: bool) -> Result<Option<AtlasGlyph>, NoRoom> {
        let font = self.ctfont(key.font, f32::from_bits(key.size_bits));
        let scale = f32::from_bits(key.scale_bits) as CGFloat;
        let Some(frame) = Frame::new(scaled(font.glyph_bounds(key.glyph), scale), key.subpixel) else {
            return Ok(None);
        };
        let format = if colour { Format::Rgba } else { Format::Alpha };
        let atlas = if colour { &self.colour } else { &self.mask };
        let (x, y) = match atlas.borrow_mut().allocate(frame.width, frame.height) {
            Room::At(x, y) => (x, y),
            Room::Never => return Ok(None),
            Room::Full => return Err(NoRoom),
        };
        self.bitmap.clear();
        self.bitmap.resize(frame.width * frame.height * format.bytes_per_pixel(), 0);
        if draw(&mut self.bitmap, &frame, format, &font, key.glyph, scale).is_none() {
            return Ok(None);
        }
        atlas.borrow().write(x, y, frame.width, frame.height, &self.bitmap);
        self.rasterized += 1;
        Ok(Some(AtlasGlyph {
            atlas: [x as u16, y as u16, frame.width as u16, frame.height as u16],
            left: frame.left as i16,
            top: frame.top as i16,
            colored: colour,
        }))
    }

    /// A colour glyph is drawn at sub-pixel phase 0 and sits on whole pixels,
    /// so all its phases share one raster.
    fn colour_glyph(&mut self, key: GlyphKey) -> Result<Option<AtlasGlyph>, NoRoom> {
        let whole = GlyphKey { subpixel: 0, ..key };
        if let Some(g) = self.glyphs.get(&whole) {
            return Ok(*g);
        }
        let g = self.rasterize(whole, true)?;
        self.glyphs.insert(whole, g);
        Ok(g)
    }

    /// Forgets the glyphs placed in the atlas that started over. Blank glyphs
    /// have no place in an atlas, so they stay.
    fn forget(&mut self, colour: bool) {
        self.glyphs.retain(|_, g| g.is_none_or(|g| g.colored != colour));
    }
}

/// Adds the glyph for what a font lacks, once for each character of a run whose own font the text may not have.
/// `wider` is how far the line moved to the right before it. Returns how much wider the run is now.
fn lacking(
    run: &CTRun,
    (font, ct): (FontId, &CTFont),
    wider: f64,
    cluster_of: impl Fn(usize) -> u32,
    glyphs: &mut Vec<ShapedGlyph>,
) -> f64 {
    const LACKING: u16 = 0;
    let n = run.len();
    let (mut ids, mut positions, mut indices) = (vec![0; n], vec![CGPoint::default(); n], vec![0; n]);
    let mut advances = vec![CGSize::default(); n];
    run.read(0, &mut ids, &mut positions, &mut indices);
    run.read_advances(0, &mut advances);
    let (step, first) = (ct.advance(LACKING), glyphs.len());
    let mut x = positions[0].x + wider;
    for index in indices {
        let cluster = cluster_of(index as usize);
        if glyphs[first..].last().is_none_or(|last| last.cluster != cluster) {
            glyphs.push(ShapedGlyph { id: LACKING, x: x as f32, y: 0., cluster, font });
            x += step;
        }
    }
    (glyphs.len() - first) as f64 * step - advances.iter().map(|advance| advance.width).sum::<f64>()
}

/// Whether a text can be set in this size.
fn usable(size: f32) -> bool {
    size.is_finite() && size > 0.
}

/// The bitmap that holds one glyph: its size, where its origin falls in it,
/// and the sub-pixel shift it is drawn with. A margin of one pixel surrounds
/// the ink.
struct Frame {
    width: usize,
    height: usize,
    left: i32,
    bottom: i32,
    top: i32,
    shift: CGFloat,
}

impl Frame {
    /// The frame for ink `bounds` drawn at sub-pixel `phase`. `None` when the
    /// glyph has no ink.
    fn new(bounds: CGRect, phase: u8) -> Option<Frame> {
        let finite =
            [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].iter().all(|v| v.is_finite());
        if !finite || bounds.size.width <= 0. || bounds.size.height <= 0. {
            return None;
        }
        let shift = phase as CGFloat / SUBPIXEL_VARIANTS as CGFloat;
        let edges = [
            (bounds.origin.x + shift).floor() - 1.,
            (bounds.origin.x + bounds.size.width + shift).ceil() + 1.,
            bounds.origin.y.floor() - 1.,
            (bounds.origin.y + bounds.size.height).ceil() + 1.,
        ];
        // The atlas keeps the edges in an i16, so a glyph box that is larger than that has no glyph.
        if edges.iter().any(|e| e.abs() > i16::MAX as CGFloat || e.is_nan()) {
            return None;
        }
        let [left, right, bottom, top] = edges.map(|e| e as i32);
        Some(Frame { width: (right - left) as usize, height: (top - bottom) as usize, left, bottom, top, shift })
    }
}

fn scaled(r: CGRect, scale: CGFloat) -> CGRect {
    CGRect {
        origin: CGPoint { x: r.origin.x * scale, y: r.origin.y * scale },
        size: CGSize { width: r.size.width * scale, height: r.size.height * scale },
    }
}

fn is_colour(font: &CTFont) -> bool {
    font.symbolic_traits().contains(CTFontSymbolicTraits::ColorGlyphs)
}

/// Draws `glyph` of `font`, at its logical size, into `pixels`, a frame of
/// `format` in device pixels. The context is scaled by `scale`, so the glyph
/// is drawn as the system draws it at that scale.
fn draw(pixels: &mut [u8], frame: &Frame, format: Format, font: &CTFont, glyph: u16, scale: CGFloat) -> Option<()> {
    // The origin is at (shift - left, -bottom) in device pixels; in logical ones it is divided by the scale.
    let at = CGPoint { x: (frame.shift - frame.left as CGFloat) / scale, y: -frame.bottom as CGFloat / scale };
    with_context(pixels, frame.width, frame.height, format, |cx| {
        configure(cx);
        cx.scale(scale, scale);
        font.draw_glyph(glyph, at, cx);
    })
}

/// Smooth, sub-pixel placed glyphs, with font smoothing off, as Organza draws text.
fn configure(cx: &CGContext) {
    cx.set_allows_antialiasing(true);
    cx.set_should_antialias(true);
    cx.set_allows_font_subpixel_positioning(true);
    cx.set_should_subpixel_position_fonts(true);
    cx.set_allows_font_subpixel_quantization(false);
    cx.set_should_subpixel_quantize_fonts(false);
    cx.set_should_smooth_fonts(false);
    cx.set_gray_fill(0., 1.);
}

impl TextBackend for CoreText {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        if let Some(&id) = self.by_spec.get(spec) {
            return id;
        }
        let id = FontId(self.faces.len() as u32);
        self.faces.push(self.face_of(spec));
        if !spec.ligatures {
            self.unjoined.insert(id);
        }
        self.by_spec.insert(spec.clone(), id);
        id
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let mut run = ShapedRun { glyphs: Vec::with_capacity(text.len()), ..ShapedRun::default() };
        self.shape_into(font, size, text, &mut run);
        run
    }

    /// Writes the glyphs into `out.glyphs`, which keeps its memory. A simple text whose glyphs and advances were
    /// learned is shaped without Core Text, and allocates nothing once its glyphs fit. Another text takes a CTLine,
    /// and the Rust side allocates nothing for it when its glyphs fit and it needs no fallback face not seen before.
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        if !usable(size) || matches!(self.faces[font.0 as usize], Face::Nothing) {
            out.glyphs.clear();
            (out.width, out.metrics) = (0., FontMetrics::default());
            return;
        }
        self.simple.shapes += 1;
        let now = self.simple.shapes;
        let (ct, attributes, metrics) = {
            let at = self.sized(font, size);
            at.used = now;
            (at.font.clone(), at.attributes.clone(), at.metrics)
        };
        out.glyphs.clear();
        out.width = 0.;
        out.metrics = metrics;
        if text.is_empty() {
            return;
        }
        let key = (font, size.to_bits());
        let plan = self.simple.plan(font, &ct, &attributes, &self.line_text);
        let fast = match &plan {
            Some(plan) => self.simple.shape(plan, &self.sized[&key].learned, font, text, out),
            None => Fast::Refused,
        };
        if fast != Fast::Shaped {
            self.shape_line(font, &ct, &attributes, text, out);
        }
        if let (Fast::Unknown, Some(plan)) = (fast, plan) {
            self.learn(&plan, key, &ct, &attributes, text);
        }
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let font = self.ctfont(key.font, f32::from_bits(key.size_bits));
        let drawn = if is_colour(&font) { self.colour_glyph(key) } else { self.rasterize(key, false) };
        let g = match drawn {
            Ok(g) => g,
            Err(NoRoom) => {
                self.refused = true;
                return None;
            }
        };
        self.glyphs.insert(key, g);
        g
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        // The coverage must be exactly width x height bytes, and the product must not overflow: the atlas write takes the length from it.
        if width == 0 || height == 0 || width.checked_mul(height) != Some(coverage.len()) {
            return None;
        }
        let mut atlas = self.mask.borrow_mut();
        match atlas.allocate(width, height) {
            Room::At(x, y) => {
                atlas.write(x, y, width, height, coverage);
                Some([x as u16, y as u16, width as u16, height as u16])
            }
            Room::Never => None,
            Room::Full => {
                self.refused = true;
                None
            }
        }
    }

    fn out_of_room(&mut self) -> bool {
        std::mem::take(&mut self.refused)
    }

    /// Starts over each atlas that ran out of room, and forgets the glyphs
    /// it held. The other atlas keeps its glyphs.
    fn start_over(&mut self) {
        if self.mask.borrow_mut().start_over_if_full() {
            self.forget(false);
        }
        if self.colour.borrow_mut().start_over_if_full() {
            self.forget(true);
        }
    }

    fn release(&mut self) {
        self.mask.borrow_mut().release();
        self.colour.borrow_mut().release();
        self.glyphs = FastMap::default();
        self.sized = FastMap::default();
        (self.simple.learned, self.simple.full_until) = (0, 0);
        self.by_run_font = FastMap::default();
        self.bitmap = Vec::new();
    }
}

/// True when no character of `text` can join another: Latin up to U+02FF,
/// Greek and Cyrillic base letters, and Armenian.
fn never_joins(text: &str) -> bool {
    text.chars().all(|c| matches!(c as u32, 0..=0x2FF | 0x370..=0x482 | 0x48A..=0x58F))
}

/// The fast path of simple text, which needs the backend's own memory to check.
#[cfg(test)]
#[path = "simple_shaper/tests.rs"]
mod simple_tests;

#[cfg(test)]
mod tests {
    use crate::atlas::read;
    use crate::sys::core_foundation::CFAttributedString;
    use organza::text::wrap_lines;

    use super::*;

    const SIZE: f32 = 24.;
    /// 👩🏽‍❤️‍💋‍👨🏿: two skin tones, and CoreText draws it as two glyphs.
    const KISS: &str = "\u{1F469}\u{1F3FD}\u{200D}\u{2764}\u{FE0F}\u{200D}\u{1F48B}\u{200D}\u{1F468}\u{1F3FF}";

    #[test]
    fn only_text_of_safe_ranges_skips_the_composed_lookup() {
        assert!(never_joins("Hello, \u{00E9}\u{02FF}"));
        assert!(never_joins("\u{0370}\u{03A9}\u{0482}\u{048A}\u{0416}\u{058F}"));
        assert!(!never_joins("e\u{0301}"));
        assert!(!never_joins("\u{0483}"));
        assert!(!never_joins("\u{0590}"));
        assert!(!never_joins("a\u{1F600}"));
    }

    #[test]
    fn many_text_sizes_keep_a_bounded_number_of_fonts() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let face = t.font(&FontSpec::default());
        let width = t.shape(face, 10., "Hag").width;
        for i in 0..2 * MAX_SIZED {
            t.shape(face, 10. + i as f32 / 8., "Hag");
            assert!(t.sized.len() <= MAX_SIZED);
        }
        assert_eq!(t.shape(face, 10., "Hag").width, width, "a font made again measures the same");
    }

    #[test]
    fn a_mask_whose_bytes_do_not_match_its_size_is_refused_and_writes_nothing() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(t.mask(2, 2, &[1, 2, 3]), None);
        assert_eq!(t.mask(0, 4, &[]), None);
        assert_eq!(t.mask(4, 0, &[]), None);
        assert_eq!(t.mask(usize::MAX, 2, &[]), None, "the product overflows");
        assert_eq!(t.mask(2, 2, &[1; 4]), Some([0, 0, 2, 2]), "nothing was allocated by the refused calls");
    }

    #[test]
    fn a_glyph_box_that_does_not_fit_gives_no_frame() {
        let box_of = |x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat| CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width: w, height: h },
        };
        for bounds in [
            box_of(0., 0., f64::INFINITY, 10.),
            box_of(0., 0., f64::NAN, 10.),
            box_of(0., 0., 1e30, 10.),
            box_of(0., 1e30, 10., 10.),
            box_of(0., 0., 3e9, 3e9),
            box_of(f64::NAN, 0., 10., 10.),
        ] {
            assert!(Frame::new(bounds, 0).is_none(), "{bounds:?}");
        }
        assert!(Frame::new(box_of(0., 0., 10., 10.), 0).is_some());
    }

    #[test]
    fn a_run_longer_than_a_chunk_is_read_whole_and_in_order() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let face = t.font(&FontSpec::default());
        for len in [1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK + 7] {
            let text: String = ('a'..='z').cycle().take(len).collect();
            let shaped = t.shape(face, SIZE, &text);
            let line = CTLine::new(&CFAttributedString::new(
                &CFString::from_text(&text),
                &CFDictionary::pair(core_text::font_attribute(), &t.ctfont(face, SIZE)),
            ));
            let run = line.runs().next().expect("one run");
            let (mut ids, mut places, mut at) = (vec![0; len], vec![CGPoint::default(); len], vec![0; len]);
            run.read(0, &mut ids, &mut places, &mut at);
            assert_eq!(shaped.glyphs.iter().map(|g| g.id).collect::<Vec<_>>(), ids);
            assert_eq!(
                shaped.glyphs.iter().map(|g| g.x).collect::<Vec<_>>(),
                places.iter().map(|p| p.x as f32).collect::<Vec<_>>()
            );
            assert_eq!(shaped.glyphs.iter().map(|g| g.cluster as isize).collect::<Vec<_>>(), at);
        }
    }

    #[test]
    fn the_offsets_of_a_very_long_text_are_not_kept() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let face = t.font(&FontSpec::default());
        t.shape(face, SIZE, "short");
        let kept = t.bytes.capacity();
        assert!(kept >= 6);
        t.shape(face, SIZE, "tiny");
        assert_eq!(t.bytes.capacity(), kept, "the memory is used again");
        t.shape(face, SIZE, &"x ".repeat(MAX_KEPT));
        assert_eq!(t.bytes.capacity(), 0);
    }

    #[test]
    fn a_mark_keeps_its_vertical_offset() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let face = t.font(&FontSpec::default());
        let offsets =
            |t: &mut CoreText, text: &str| t.shape(face, 40., text).glyphs.iter().map(|g| g.y).collect::<Vec<_>>();
        assert!(offsets(&mut t, "दु").iter().any(|&y| y < 0.), "the vowel sign hangs below the letter");
        assert!(offsets(&mut t, "Hag").iter().all(|&y| y == 0.));
    }

    /// The glyph keys of `text` at `size` and `scale`, with their clusters.
    fn keys(t: &mut CoreText, text: &str, size: f32, scale: f32) -> Vec<(GlyphKey, u32)> {
        let face = t.font(&FontSpec::default());
        let run = t.shape(face, size, text);
        run.glyphs
            .iter()
            .map(|g| {
                let key = GlyphKey {
                    font: g.font,
                    glyph: g.id,
                    size_bits: size.to_bits(),
                    scale_bits: scale.to_bits(),
                    subpixel: 0,
                };
                (key, g.cluster)
            })
            .collect()
    }

    /// The key of the first glyph of `text` at the size of `SIZE`, at scale 1.
    fn first_key(t: &mut CoreText, text: &str) -> GlyphKey {
        keys(t, text, SIZE, 1.)[0].0
    }

    /// The bytes CoreText draws for `glyph` itself: its font at the logical
    /// size, in a bitmap the size of its atlas rectangle, with the context
    /// scaled by `scale`. Nothing from the atlas is used.
    fn drawn(t: &mut CoreText, key: GlyphKey, at: AtlasGlyph, scale: f32) -> Vec<u8> {
        let font = t.ctfont(key.font, f32::from_bits(key.size_bits));
        let (w, h) = (at.atlas[2] as usize, at.atlas[3] as usize);
        let format = if at.colored { Format::Rgba } else { Format::Alpha };
        let mut pixels = vec![0u8; w * h * format.bytes_per_pixel()];
        let scale = scale as CGFloat;
        let bottom = at.top as CGFloat - h as CGFloat;
        let origin = CGPoint { x: -at.left as CGFloat / scale, y: -bottom / scale };
        with_context(&mut pixels, w, h, format, |cx| {
            configure(cx);
            cx.scale(scale, scale);
            font.draw_glyph(key.glyph, origin, cx);
        })
        .expect("a bitmap context");
        pixels
    }

    /// Asserts that the first glyph of `text` is in the atlas exactly as CoreText draws it at `scale`.
    fn assert_drawn_as_coretext_draws_it(text: &str, scale: f32) {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let key = keys(&mut t, text, SIZE, scale)[0].0;
        let at = t.glyph(key).expect("the glyph has pixels");
        let (atlas, bytes_per_pixel) = if at.colored { (&renderer.colour, 4) } else { (&renderer.atlas, 1) };
        let texture = atlas.borrow().texture().cloned().expect("the atlas texture");
        let in_atlas = read(&texture, at.atlas.map(usize::from), bytes_per_pixel);
        assert!(in_atlas.iter().any(|&b| b != 0), "{text:?} has ink");
        assert!(in_atlas == drawn(&mut t, key, at, scale), "{text:?} at scale {scale} differs from CoreText's drawing");
    }

    #[test]
    fn letters_at_scale_two_are_drawn_from_the_logical_size_font() {
        assert_drawn_as_coretext_draws_it("a", 2.);
        assert_drawn_as_coretext_draws_it("m", 2.);
    }

    #[test]
    fn an_emoji_at_scale_two_is_drawn_from_the_logical_size_font() {
        assert_drawn_as_coretext_draws_it("\u{1F600}", 2.);
    }

    #[test]
    fn at_scale_one_a_letter_is_the_direct_draw_of_its_font() {
        assert_drawn_as_coretext_draws_it("m", 1.);
    }

    #[test]
    fn an_emoji_is_drawn_in_its_own_colours() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let emoji = first_key(&mut t, "\u{1F600}");
        let glyph = t.glyph(emoji).expect("an emoji has pixels");
        assert!(glyph.colored);
        let texture = renderer.colour.borrow().texture().cloned().expect("the colour atlas exists");
        let pixels = read(&texture, glyph.atlas.map(usize::from), 4);
        // A pixel is coloured when its opaque channels differ by more than a grey would.
        let coloured = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|&&[r, g, b, a]| a >= 200 && r.max(g).max(b) - r.min(g).min(b) > 60)
            .count();
        assert!(coloured > 50, "only {coloured} coloured pixels");
    }

    #[test]
    fn plain_text_is_mask_only_and_makes_no_colour_atlas() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let letter = first_key(&mut t, "a");
        let glyph = t.glyph(letter).expect("a letter has pixels");
        assert!(!glyph.colored);
        assert!(renderer.colour.borrow().texture().is_none());
    }

    #[test]
    fn an_emoji_is_one_raster_for_every_sub_pixel_phase() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let base = first_key(&mut t, "\u{1F600}");
        let glyphs: Vec<Option<AtlasGlyph>> =
            (0..SUBPIXEL_VARIANTS as u8).map(|subpixel| t.glyph(GlyphKey { subpixel, ..base })).collect();
        assert!(glyphs[0].is_some());
        assert!(glyphs.iter().all(|g| *g == glyphs[0]));
        assert_eq!(t.rasterized, 1);
    }

    #[test]
    fn an_emoji_too_big_for_the_atlas_draws_nothing() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let huge = keys(&mut t, "\u{1F600}", 3000., 1.)[0].0;
        assert_eq!(t.glyph(huge), None);
    }

    #[test]
    fn the_colour_atlas_is_made_with_the_first_emoji() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let letter = first_key(&mut t, "a");
        t.glyph(letter);
        assert!(renderer.colour.borrow().texture().is_none());
        let emoji = first_key(&mut t, "\u{1F600}");
        t.glyph(emoji);
        assert!(renderer.colour.borrow().texture().is_some());
    }

    #[test]
    fn a_family_a_flag_a_skin_tone_and_a_keycap_are_one_glyph_on_one_cluster() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        for text in [
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
            "\u{1F1EB}\u{1F1F7}",
            "\u{1F44D}\u{1F3FD}",
            "1\u{FE0F}\u{20E3}",
        ] {
            let glyphs = keys(&mut t, text, SIZE, 1.);
            assert_eq!(glyphs.len(), 1, "{text:?} is {} glyphs", glyphs.len());
            assert_eq!(glyphs[0].1, 0, "{text:?} starts at its first byte");
        }
    }

    /// A focused input on the real text system, with `text` in it and the caret at its end.
    fn focused_input(renderer: &Renderer, text: &str) -> (organza::Ui, organza::NodeId) {
        use organza::{Size, Slot, div, text_input};
        let slot = Slot::default();
        let root = div().size_full().child(text_input(text).slot(&slot));
        let mut ui = organza::Ui::new(Box::new(CoreText::new(renderer)), Size { w: 300., h: 100. }, 1., root);
        ui.prepare();
        let id = slot.get().expect("mounted");
        ui.focus(id);
        (ui, id)
    }

    #[test]
    fn the_caret_steps_over_a_family_and_backspace_deletes_it_whole() {
        use organza::{EditCommand, Motion};
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let renderer = Renderer::new().unwrap();
        let (mut ui, id) = focused_input(&renderer, &format!("a{family}"));
        ui.edit(EditCommand::Move(Motion::Left, false));
        ui.edit(EditCommand::Insert("X".into()));
        assert_eq!(ui.input_text(id), Some(format!("aX{family}").as_str()), "one left step is over the whole family");
        let (mut ui, id) = focused_input(&renderer, &format!("a{family}"));
        ui.edit(EditCommand::Delete(Motion::Left));
        assert_eq!(ui.input_text(id), Some("a"));
    }

    #[test]
    fn a_kiss_with_two_skin_tones_is_one_character_to_the_caret_and_to_backspace() {
        use organza::{EditCommand, Motion};
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let clusters: Vec<u32> = keys(&mut t, KISS, SIZE, 1.).iter().map(|k| k.1).collect();
        assert!(clusters.len() > 1, "CoreText draws the kiss as {} glyphs", clusters.len());
        assert!(clusters.iter().all(|&c| c == 0), "the glyphs share one cluster: {clusters:?}");
        let (mut ui, id) = focused_input(&renderer, &format!("a{KISS}"));
        ui.edit(EditCommand::Move(Motion::Left, false));
        ui.edit(EditCommand::Insert("X".into()));
        assert_eq!(ui.input_text(id), Some(format!("aX{KISS}").as_str()));
        let (mut ui, id) = focused_input(&renderer, &format!("a{KISS}"));
        ui.edit(EditCommand::Delete(Motion::Left));
        assert_eq!(ui.input_text(id), Some("a"));
    }

    #[test]
    fn a_line_never_breaks_inside_a_kiss() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let text = format!("a{KISS}b");
        let face = t.font(&FontSpec::default());
        let run = t.shape(face, SIZE, &text);
        let mut lines = Vec::new();
        wrap_lines(&run, &text, 0.5, &mut lines);
        // a, the kiss and b are three characters: at the narrowest width, three lines.
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn e_with_a_combining_accent_is_one_character() {
        use organza::{EditCommand, Motion};
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let clusters: Vec<u32> = keys(&mut t, "e\u{301}", SIZE, 1.).iter().map(|k| k.1).collect();
        assert!(clusters.iter().all(|&c| c == 0), "the accent starts no cluster: {clusters:?}");
        let (mut ui, id) = focused_input(&renderer, "ae\u{301}");
        ui.edit(EditCommand::Delete(Motion::Left));
        assert_eq!(ui.input_text(id), Some("a"));
    }

    /// Fills the mask atlas at its largest size, so the next mask finds no room.
    fn fill_mask_atlas(renderer: &Renderer) {
        let mut atlas = renderer.atlas.borrow_mut();
        assert!(matches!(atlas.allocate(4095, 4095), Room::At(..)));
        assert_eq!(atlas.allocate(4095, 4095), Room::Full);
    }

    #[test]
    fn a_mask_that_finds_no_room_is_reported_once() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert!(!t.out_of_room());
        fill_mask_atlas(&renderer);
        assert_eq!(t.mask(10, 10, &[0; 100]), None);
        assert!(t.out_of_room(), "the refusal is reported");
        assert!(!t.out_of_room(), "and reported once");
    }

    #[test]
    fn a_mask_larger_than_the_largest_atlas_is_not_out_of_room() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(t.mask(5000, 1, &[0; 5000]), None);
        assert!(!t.out_of_room());
    }

    #[test]
    fn a_full_colour_atlas_starts_over_and_the_letters_stay() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let face = t.font(&FontSpec::default());
        let run = t.shape(face, SIZE, "A");
        let glyph = &run.glyphs[0];
        let key = GlyphKey {
            font: glyph.font,
            glyph: glyph.id,
            size_bits: SIZE.to_bits(),
            scale_bits: 1f32.to_bits(),
            subpixel: 0,
        };
        let letter = t.glyph(key).expect("a letter");
        {
            let mut colour = renderer.colour.borrow_mut();
            assert!(matches!(colour.allocate(2047, 2047), Room::At(..)));
            assert_eq!(colour.allocate(2047, 2047), Room::Full);
        }
        t.start_over();
        assert_eq!(t.glyph(key), Some(letter), "the mask atlas did not start over, so the letter keeps its place");
        assert!(!renderer.colour.borrow_mut().start_over_if_full(), "the colour atlas started over");
    }

    fn postscript(t: &mut CoreText, spec: FontSpec) -> String {
        let id = t.font(&spec);
        t.ctfont(id, SIZE).postscript_name().to_string()
    }

    fn named(family: &str, weight: u16, italic: bool) -> FontSpec {
        FontSpec { family: Some(family.into()), weight, italic, ..FontSpec::default() }
    }

    #[test]
    fn italic_is_the_italic_face_of_the_system_font_at_every_weight() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        for weight in [400, 700] {
            let upright = postscript(&mut t, FontSpec { weight, ..FontSpec::default() });
            let italic = postscript(&mut t, FontSpec { weight, italic: true, ..FontSpec::default() });
            assert!(italic.contains("Italic"), "weight {weight}: {italic}");
            assert_ne!(upright, italic);
        }
    }

    #[test]
    fn italic_figures_of_the_system_font_keep_their_tabular_width() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let spec = FontSpec { italic: true, tabular: true, ..FontSpec::default() };
        assert!(postscript(&mut t, spec.clone()).contains("Italic"));
        let face = t.font(&spec);
        assert_eq!(t.shape(face, SIZE, "111").width, t.shape(face, SIZE, "888").width);
    }

    #[test]
    fn a_font_without_ligatures_keeps_each_letter_its_own_glyph() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let joined = t.font(&named("Hoefler Text", 400, false));
        let apart = t.font(&FontSpec { ligatures: false, ..named("Hoefler Text", 400, false) });
        assert_eq!(t.shape(joined, SIZE, "fi").glyphs.len(), 1);
        assert_eq!(t.shape(apart, SIZE, "fi").glyphs.len(), 2);
    }

    #[test]
    fn every_face_of_a_family_is_found() {
        let family = CFString::from_text("Menlo");
        let key = core_text::family_name_attribute();
        let query = CTFontDescriptor::with_attributes(&CFDictionary::pair(key, &family));
        let faces = query.matching(key).unwrap();
        // SAFETY: the array holds descriptors.
        let faces = (0..faces.len()).map(|i| unsafe { faces.get::<CTFontDescriptor>(i) });
        let name = |face| CTFont::with_descriptor(face, ANY_SIZE).postscript_name().to_string();
        let mut faces: Vec<_> = faces.map(|face| (name(face), css_weight_of(face))).collect();
        faces.sort();
        let found: Vec<_> = faces.iter().map(|(name, weight)| (name.as_str(), *weight)).collect();
        let (bold, regular) = (Some(700), Some(400));
        assert_eq!(
            found,
            [("Menlo-Bold", bold), ("Menlo-BoldItalic", None), ("Menlo-Italic", None), ("Menlo-Regular", regular)]
        );
    }

    #[test]
    fn a_named_family_without_an_italic_face_is_drawn_upright() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        let upright = postscript(&mut t, named("Zapfino", 400, false));
        assert_eq!(postscript(&mut t, named("Zapfino", 400, true)), upright);
    }

    #[test]
    fn a_named_family_uses_its_italic_face() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Menlo", 400, true)), "Menlo-Italic");
        assert_eq!(postscript(&mut t, named("Menlo", 700, true)), "Menlo-BoldItalic");
    }

    #[test]
    fn a_named_family_uses_the_face_nearest_to_its_weight() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Menlo", 400, false)), "Menlo-Regular");
        assert_eq!(postscript(&mut t, named("Menlo", 700, false)), "Menlo-Bold");
        assert_eq!(postscript(&mut t, named("Menlo", 650, false)), "Menlo-Bold");
        assert_eq!(postscript(&mut t, named("Menlo", 300, false)), "Menlo-Regular");
    }

    #[test]
    fn a_face_name_is_that_face_at_regular_weight() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Menlo-Bold", 400, false)), "Menlo-Bold");
        assert_eq!(postscript(&mut t, named("Menlo-Bold", 700, false)), "Menlo-Bold");
    }

    #[test]
    fn a_weight_between_two_faces_takes_the_one_on_the_css_scale_that_is_nearer() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Menlo", 500, false)), "Menlo-Regular");
        assert_eq!(postscript(&mut t, named("Menlo", 600, false)), "Menlo-Bold");
    }

    #[test]
    fn a_weight_halfway_between_two_faces_takes_the_lighter_up_to_500_and_the_bolder_above() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Helvetica Neue", 450, false)), "HelveticaNeue");
        assert_eq!(postscript(&mut t, named("Menlo", 550, false)), "Menlo-Bold");
    }

    #[test]
    fn a_family_with_a_medium_face_gives_it_at_500() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Helvetica Neue", 300, false)), "HelveticaNeue-Light");
        assert_eq!(postscript(&mut t, named("Helvetica Neue", 500, false)), "HelveticaNeue-Medium");
        assert_eq!(postscript(&mut t, named("Helvetica Neue", 700, false)), "HelveticaNeue-Bold");
    }

    #[test]
    fn a_family_with_one_weight_keeps_it_at_any_weight() {
        let renderer = Renderer::new().unwrap();
        let mut t = CoreText::new(&renderer);
        assert_eq!(postscript(&mut t, named("Zapfino", 700, false)), postscript(&mut t, named("Zapfino", 400, false)));
    }
}

#[cfg(test)]
mod props {
    use super::*;

    // f17d782: a glyph box that was not finite or was huge overflowed the integer edges of the frame.
    #[test]
    fn a_glyph_frame_has_edges_inside_the_atlas_range_or_no_glyph() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let numbers = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0., -3., 1e30, 3e9, 32766., 40000.];
        for round in 0..1000 {
            let mut pick = || {
                if next(2) == 0 { numbers[next(9) as usize] } else { next(200) as f64 - 60. + next(10) as f64 / 10. }
            };
            let bounds =
                CGRect { origin: CGPoint { x: pick(), y: pick() }, size: CGSize { width: pick(), height: pick() } };
            if let Some(f) = Frame::new(bounds, next(SUBPIXEL_VARIANTS as u64) as u8) {
                let (right, top) = (f.left + f.width as i32, f.bottom + f.height as i32);
                assert!(
                    [f.left, right, f.bottom, top].iter().all(|e| e.abs() <= i16::MAX as i32)
                        && f.width > 0
                        && f.height > 0
                        && top == f.top,
                    "round {round}: {bounds:?}"
                );
            }
        }
    }
}
