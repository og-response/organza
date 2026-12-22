//! Text on wgpu: shaping with cosmic-text, and glyphs rasterised with swash
//! into the atlases of the renderer. It implements the trait that the macOS
//! crate implements with Core Text.

use std::borrow::Cow;
use std::sync::Arc;

use cosmic_text::fontdb::{self, Query, Stretch};
use cosmic_text::{
    Attrs, AttrsList, CacheKey, CacheKeyFlags, Ellipsize, Fallback, Family, FeatureTag, FontFeatures, FontSystem,
    Hinting, LayoutLine, PlatformFallback, ShapeBuffer, ShapeLine, Shaping, Style, SwashCache, SwashContent,
    SwashImage, Weight, Wrap,
};
use organza::Room;
use organza::hash::FastMap;
use organza::text::{
    AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun, TextBackend,
};
use unicode_script::Script;

use crate::atlas::SharedAtlas;
use crate::renderer::Renderer;
use crate::words::{self, Direct};

/// The family names that stand for the platform's UI font, in order.
#[cfg(target_os = "windows")]
const UI_FAMILIES: &[&str] = &["Segoe UI"];
#[cfg(target_os = "macos")]
const UI_FAMILIES: &[&str] = &["Helvetica Neue"];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const UI_FAMILIES: &[&str] = &["Cantarell", "Ubuntu", "Noto Sans", "DejaVu Sans", "Liberation Sans"];

/// The platform's fallback fonts with Linux's emoji font before them. Their own
/// order has DejaVu Sans first, whose emoji have no colour.
struct EmojiFirst {
    families: Vec<&'static str>,
}

impl EmojiFirst {
    fn new() -> EmojiFirst {
        let rest = PlatformFallback.common_fallback().iter().copied().filter(|&f| f != LINUX_EMOJI);
        EmojiFirst { families: std::iter::once(LINUX_EMOJI).chain(rest).collect() }
    }
}

impl Fallback for EmojiFirst {
    fn common_fallback(&self) -> &[&'static str] {
        &self.families
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        PlatformFallback.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        PlatformFallback.script_fallback(script, locale)
    }
}

const LINUX_EMOJI: &str = "Noto Color Emoji";

/// The spec a face was asked for, as the shaper needs it.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    family: String,
    weight: u16,
    italic: bool,
    tabular: bool,
    ligatures: bool,
}

/// A face the text system uses: a face of the database at a weight, and,
/// for a face a spec asked for, the attributes that shape it.
#[derive(Debug)]
struct Face {
    id: Option<fontdb::ID>,
    weight: Weight,
    attrs: Option<AttrsList>,
}

/// What shaping keeps between calls, so that a run that changes every frame
/// reuses the buffers of the last one.
#[derive(Default)]
struct Scratch {
    line: Option<ShapeLine>,
    buffer: ShapeBuffer,
    laid: Vec<LayoutLine>,
}

/// The atlas is full for now.
struct NoRoom;

/// Text that draws into the atlases of a [`Renderer`]. Build it with
/// [`Text::new`] for the system's fonts, [`Text::with_app_fonts`] to add fonts
/// the app ships, or [`Text::with_fonts`] for those alone.
pub struct Text {
    system: FontSystem,
    cache: SwashCache,
    faces: Vec<Face>,
    scratch: Scratch,
    direct: Direct,
    by_spec: FastMap<FontSpec, FontId>,
    by_face: FastMap<(fontdb::ID, u16), FontId>,
    glyphs: FastMap<GlyphKey, Option<AtlasGlyph>>,
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Set when an atlas had no room, and cleared by [`TextBackend::out_of_room`].
    refused: bool,
}

impl Text {
    /// Text with the system's fonts, drawing into the atlases of `renderer`.
    pub fn new(renderer: &Renderer) -> Text {
        Text::with_app_fonts(renderer, Vec::new())
    }

    /// Text with the system's fonts and the given font files, each the bytes
    /// of a font. A family of the app hides an installed one of the same name,
    /// and text it has no glyph for falls back to the system's fonts. Bytes
    /// that are not a font are skipped.
    pub fn with_app_fonts(renderer: &Renderer, fonts: Vec<Cow<'static, [u8]>>) -> Text {
        let (locale, mut db) = FontSystem::new().into_locale_and_db();
        for bytes in fonts {
            let added = db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
            let names: Vec<String> = added.iter().filter_map(|id| db.face(*id)).flat_map(family_of).collect();
            let hidden: Vec<fontdb::ID> = db
                .faces()
                .filter(|face| !matches!(face.source, fontdb::Source::Binary(_)))
                .filter(|face| family_of(face).any(|name| names.contains(&name)))
                .map(|face| face.id)
                .collect();
            for id in hidden {
                db.remove_face(id);
            }
        }
        Text::from_db(renderer, locale, db)
    }

    /// Text with only the given font files, each the bytes of a font. No
    /// system font is used. Bytes that are not a font are skipped, so with
    /// none, every run is empty.
    pub fn with_fonts(renderer: &Renderer, fonts: Vec<Vec<u8>>) -> Text {
        let mut db = fontdb::Database::new();
        for bytes in fonts {
            db.load_font_data(bytes);
        }
        Text::from_db(renderer, "en-US".to_string(), db)
    }

    fn from_db(renderer: &Renderer, locale: String, db: fontdb::Database) -> Text {
        let (mask, colour) = renderer.atlases();
        Text {
            system: FontSystem::new_with_locale_and_db_and_fallback(locale, db, EmojiFirst::new()),
            cache: SwashCache::new(),
            faces: Vec::new(),
            scratch: Scratch::default(),
            direct: Direct::default(),
            by_spec: FastMap::default(),
            by_face: FastMap::default(),
            glyphs: FastMap::default(),
            mask,
            colour,
            refused: false,
        }
    }

    /// The weight the face `id` draws `wanted` with: `wanted` when its weight
    /// axis reaches it, else the nearest end of the axis, and its own weight
    /// when it has no axis. The shaper takes a face of the family only
    /// at a weight it has, and another family otherwise.
    fn nearest_weight(&mut self, id: fontdb::ID, wanted: Weight) -> Weight {
        let Some(own) = self.system.db().face(id).map(|face| face.weight) else { return wanted };
        if own == wanted {
            return wanted;
        }
        let axis = self.system.get_font(id, wanted).and_then(|font| {
            let axis = font.as_swash().variations().find_by_tag(u32::from_be_bytes(*b"wght"))?;
            Some((axis.min_value(), axis.max_value()))
        });
        axis.map_or(own, |(min, max)| Weight(f32::from(wanted.0).min(max.floor()).max(min.ceil()) as u16))
    }

    /// Whether the database holds no face, so that nothing can be shaped.
    fn no_fonts(&self) -> bool {
        self.system.db().faces().next().is_none()
    }

    /// The face of the database at `id` and `weight`, as a font of this text.
    /// Faces that a spec asked for keep their spec, so the same spec gives
    /// the same font.
    fn face_font(&mut self, id: fontdb::ID, weight: Weight) -> FontId {
        if let Some(&font) = self.by_face.get(&(id, weight.0)) {
            return font;
        }
        let font = FontId(self.faces.len() as u32);
        self.faces.push(Face { id: Some(id), weight, attrs: None });
        self.by_face.insert((id, weight.0), font);
        font
    }

    /// The ascent and descent of the font, at `size` logical pixels. Both are positive.
    fn metrics(&mut self, font: FontId, size: f32) -> FontMetrics {
        let face = &self.faces[font.0 as usize];
        let (weight, Some(id)) = (face.weight, face.id) else { return FontMetrics::default() };
        let Some(loaded) = self.system.get_font(id, weight) else { return FontMetrics::default() };
        let m = loaded.metrics();
        let scale = size / m.units_per_em as f32;
        FontMetrics { ascent: (m.ascent * scale).abs(), descent: (m.descent * scale).abs() }
    }

    /// `text` shaped by harfrust alone. It must qualify, see `words`. `None`
    /// when a check fails, and the text is left to cosmic-text.
    #[inline(never)]
    fn shape_directly(
        &mut self,
        font: FontId,
        size: f32,
        text: &str,
        out: &mut ShapedRun,
        primary: (Option<fontdb::ID>, Weight),
    ) -> bool {
        let list = self.faces[font.0 as usize].attrs.as_ref().expect("checked by the caller");
        let Some(done) = self.direct.shape(&mut self.system, font, list, size, text) else { return false };
        let face = if Some(done.face) == primary.0 { font } else { self.face_font(done.face, primary.1) };
        let glyphs = &mut out.glyphs;
        glyphs.clear();
        glyphs.extend(self.direct.glyphs.iter().map(|g| ShapedGlyph {
            id: g.id,
            x: g.x,
            y: g.y,
            cluster: g.cluster,
            font: face,
        }));
        if !glyphs.is_sorted_by(|a, b| a.x.total_cmp(&b.x).is_le()) {
            glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        out.width = done.width;
        true
    }

    /// The picture of the glyph, at the device size `size` and the
    /// quarter-pixel phase `subpixel`. It is not in an atlas yet.
    fn raster(&mut self, font: FontId, glyph: u16, size: f32, subpixel: u8) -> Option<SwashImage> {
        let face = &self.faces[font.0 as usize];
        let (weight, id) = (face.weight, face.id?);
        let phase = subpixel as f32 / SUBPIXEL_VARIANTS;
        let (key, _, _) = CacheKey::new(id, glyph, size, (phase, 0.), weight, CacheKeyFlags::DISABLE_HINTING);
        self.cache.get_image_uncached(&mut self.system, key)
    }

    /// Puts the picture of `image` into the atlas for colour or masks.
    /// `Ok(None)` when it has no pixels or never fits, `Err` when the atlas
    /// is full for now.
    fn place(&mut self, image: SwashImage, colour: bool) -> Result<Option<AtlasGlyph>, NoRoom> {
        let (w, h) = (image.placement.width as usize, image.placement.height as usize);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        let bytes_per_pixel = if colour { 4 } else { 1 };
        if image.data.len() != w * h * bytes_per_pixel {
            return Ok(None);
        }
        let atlas = if colour { &self.colour } else { &self.mask };
        let room = atlas.borrow_mut().allocate(w, h);
        match room {
            Room::At(x, y) => {
                let mut bytes = image.data;
                if colour {
                    premultiply(&mut bytes);
                }
                atlas.borrow().write(x, y, w, h, &bytes);
                Ok(Some(AtlasGlyph {
                    atlas: [x as u16, y as u16, w as u16, h as u16],
                    left: image.placement.left as i16,
                    top: image.placement.top as i16,
                    colored: colour,
                }))
            }
            Room::Never => Ok(None),
            Room::Full => Err(NoRoom),
        }
    }

    /// Rasterises `key` into an atlas. A colour glyph is drawn at phase 0,
    /// so that all its phases share one picture.
    fn rasterize(&mut self, key: GlyphKey) -> Result<Option<AtlasGlyph>, NoRoom> {
        let size = f32::from_bits(key.size_bits) * f32::from_bits(key.scale_bits);
        let Some(image) = self.raster(key.font, key.glyph, size, key.subpixel) else { return Ok(None) };
        if !matches!(image.content, SwashContent::Color) {
            return self.place(image, false);
        }
        let image = if key.subpixel == 0 { Some(image) } else { self.raster(key.font, key.glyph, size, 0) };
        let placed = image.map_or(Ok(None), |image| self.place(image, true))?;
        self.glyphs.insert(GlyphKey { subpixel: 0, ..key }, placed);
        Ok(placed)
    }

    /// Forgets the glyphs placed in the atlas that started over. Glyphs with
    /// no place stay: they have none to lose.
    fn forget(&mut self, colour: bool) {
        self.glyphs.retain(|_, g| g.is_none_or(|g| g.colored != colour));
    }
}

/// Multiplies the colours of RGBA `bytes` by their alpha. Swash gives emoji
/// straight colours, and the blend reads premultiplied ones.
fn premultiply(bytes: &mut [u8]) {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        for channel in &mut pixel[..3] {
            *channel = ((*channel as u32 * alpha + 127) / 255) as u8;
        }
    }
}

/// Whether `c` ends a paragraph: the separators that bidi splits on.
fn is_separator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}')
}

/// The non-empty paragraphs of `text`, each with its byte offset. Separators
/// are not part of any paragraph.
fn paragraphs(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < text.len() {
            let start = at;
            let rest = &text[start..];
            let end = rest.find(is_separator).unwrap_or(rest.len());
            at = start + end + rest[end..].chars().next().map_or(0, char::len_utf8);
            if end > 0 {
                return Some((start, &rest[..end]));
            }
        }
        None
    })
}

/// A size that shapes: finite and above zero.
fn usable_size(size: f32) -> Option<f32> {
    (size.is_finite() && size > 0.).then_some(size)
}

/// The byte offset `at` moved back to the start of its character.
fn char_start(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The family a spec names when it is installed, else the platform's UI
/// font, else a sans-serif face, else any face. `installed` lists the family
/// names of the database. `None` when there is no family at all.
fn choose_family(installed: &[String], requested: Option<&str>) -> Option<String> {
    let find = |name: &str| installed.iter().find(|f| f.eq_ignore_ascii_case(name)).cloned();
    if let Some(name) = requested.and_then(find) {
        return Some(name);
    }
    if let Some(name) = UI_FAMILIES.iter().find_map(|n| find(n)) {
        return Some(name);
    }
    installed.iter().find(|f| f.contains("Sans")).or(installed.first()).cloned()
}

/// The family names of `face`.
fn family_of(face: &fontdb::FaceInfo) -> impl Iterator<Item = String> + '_ {
    face.families.iter().map(|(name, _)| name.clone())
}

/// The family names of every face in `system`'s database.
fn family_names(system: &FontSystem) -> Vec<String> {
    system.db().faces().flat_map(family_of).collect()
}

/// The attributes that shape a run of `request`.
fn attrs(request: &Request) -> Attrs<'_> {
    let style = if request.italic { Style::Italic } else { Style::Normal };
    let mut attrs = Attrs::new().family(Family::Name(&request.family)).weight(Weight(request.weight)).style(style);
    if request.tabular || !request.ligatures {
        let mut features = FontFeatures::new();
        if request.tabular {
            features.enable(FeatureTag::new(b"tnum"));
        }
        if !request.ligatures {
            features.disable(FeatureTag::STANDARD_LIGATURES).disable(FeatureTag::CONTEXTUAL_LIGATURES);
        }
        attrs = attrs.font_features(features);
    }
    attrs
}

impl TextBackend for Text {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        if let Some(&font) = self.by_spec.get(spec) {
            return font;
        }
        let family = choose_family(&family_names(&self.system), spec.family.as_deref()).unwrap_or_default();
        let style = if spec.italic { Style::Italic } else { Style::Normal };
        let query =
            Query { families: &[Family::Name(&family)], weight: Weight(spec.weight), stretch: Stretch::Normal, style };
        let id = if self.no_fonts() { None } else { self.system.db().query(&query) };
        let weight = id.map_or(Weight(spec.weight), |id| self.nearest_weight(id, Weight(spec.weight)));
        let request =
            Request { family, weight: weight.0, italic: spec.italic, tabular: spec.tabular, ligatures: spec.ligatures };
        let font = FontId(self.faces.len() as u32);
        let attrs = AttrsList::new(&attrs(&request));
        self.faces.push(Face { id, weight, attrs: Some(attrs) });
        self.by_spec.insert(spec.clone(), font);
        font
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let mut run = ShapedRun::default();
        self.shape_into(font, size, text, &mut run);
        run
    }

    /// Writes the glyphs into `out.glyphs`, which keeps its memory.
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        out.glyphs.clear();
        out.width = 0.;
        out.metrics = FontMetrics::default();
        if self.faces[font.0 as usize].attrs.is_none() {
            return;
        }
        let Some(size) = usable_size(size) else { return };
        out.metrics = self.metrics(font, size);
        if self.no_fonts() {
            return;
        }
        let primary = (self.faces[font.0 as usize].id, self.faces[font.0 as usize].weight);
        if words::qualifies(text) && self.shape_directly(font, size, text, out, primary) {
            return;
        }
        let mut scratch = std::mem::take(&mut self.scratch);
        let glyphs = &mut out.glyphs;
        let mut width = 0.;
        for (base, paragraph) in paragraphs(text) {
            let list = self.faces[font.0 as usize].attrs.as_ref().expect("checked above");
            match &mut scratch.line {
                Some(line) => line.build(&mut self.system, paragraph, list, Shaping::Advanced, 4),
                line => *line = Some(ShapeLine::new(&mut self.system, paragraph, list, Shaping::Advanced, 4)),
            }
            let line = scratch.line.as_ref().expect("made above");
            line.layout_to_buffer(
                &mut scratch.buffer,
                size,
                None,
                Wrap::None,
                Ellipsize::None,
                None,
                &mut scratch.laid,
                None,
                Hinting::default(),
            );
            glyphs.reserve(scratch.laid.iter().map(|l| l.glyphs.len()).sum());
            for laid_line in &scratch.laid {
                for g in &laid_line.glyphs {
                    let face = if Some(g.font_id) == primary.0 && g.font_weight == primary.1 {
                        font
                    } else {
                        self.face_font(g.font_id, g.font_weight)
                    };
                    glyphs.push(ShapedGlyph {
                        id: g.glyph_id,
                        x: width + g.x + g.x_offset * size,
                        y: g.y_offset * size - g.y,
                        cluster: (base + char_start(paragraph, g.start)) as u32,
                        font: face,
                    });
                }
                width += laid_line.w;
            }
        }
        self.scratch = scratch;
        if !glyphs.is_sorted_by(|a, b| a.x.total_cmp(&b.x).is_le()) {
            glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        out.width = width;
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let whole = GlyphKey { subpixel: 0, ..key };
        if let Some(Some(g)) = self.glyphs.get(&whole).copied()
            && g.colored
        {
            self.glyphs.insert(key, Some(g));
            return Some(g);
        }
        match self.rasterize(key) {
            Ok(g) => {
                self.glyphs.insert(key, g);
                g
            }
            Err(NoRoom) => {
                self.refused = true;
                None
            }
        }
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
        self.cache = SwashCache::new();
        self.scratch = Scratch::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_and_font_maps_use_the_workspace_hasher() {
        fn fx<K, V>(_: &FastMap<K, V>) {}
        let text = Text::new(&Renderer::new().unwrap());
        fx(&text.by_spec);
        fx(&text.by_face);
        fx(&text.glyphs);
    }

    /// `shape` as it was before the buffers were kept: every call builds its
    /// own paragraphs, attributes, shaped line and layout.
    fn shape_fresh(text: &mut Text, font: FontId, size: f32, source: &str) -> ShapedRun {
        let Some(list) = text.faces[font.0 as usize].attrs.clone() else { return ShapedRun::default() };
        let Some(size) = usable_size(size) else { return ShapedRun::default() };
        let metrics = text.metrics(font, size);
        if text.no_fonts() {
            return ShapedRun { glyphs: Vec::new(), width: 0., metrics };
        }
        let primary = (text.faces[font.0 as usize].id, text.faces[font.0 as usize].weight);
        let mut paragraphs = Vec::new();
        let mut start = 0;
        for (at, c) in source.char_indices() {
            if is_separator(c) {
                if at > start {
                    paragraphs.push((start, &source[start..at]));
                }
                start = at + c.len_utf8();
            }
        }
        if start < source.len() {
            paragraphs.push((start, &source[start..]));
        }
        let mut glyphs = Vec::new();
        let mut width = 0.;
        for (base, paragraph) in paragraphs {
            let line = ShapeLine::new(&mut text.system, paragraph, &list, Shaping::Advanced, 4);
            let laid = line.layout(size, None, Wrap::None, None, None, Hinting::default());
            for laid_line in &laid {
                for g in &laid_line.glyphs {
                    let face = if Some(g.font_id) == primary.0 && g.font_weight == primary.1 {
                        font
                    } else {
                        text.face_font(g.font_id, g.font_weight)
                    };
                    glyphs.push(ShapedGlyph {
                        id: g.glyph_id,
                        x: width + g.x + g.x_offset * size,
                        y: g.y_offset * size - g.y,
                        cluster: (base + char_start(paragraph, g.start)) as u32,
                        font: face,
                    });
                }
                width += laid_line.w;
            }
        }
        glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        ShapedRun { glyphs, width, metrics }
    }

    /// Every field of a run as bits, so that "equal" means the same bits.
    fn bits(run: &ShapedRun) -> Vec<u32> {
        let mut out = vec![run.width.to_bits(), run.metrics.ascent.to_bits(), run.metrics.descent.to_bits()];
        for g in &run.glyphs {
            out.extend([u32::from(g.id), g.x.to_bits(), g.y.to_bits(), g.cluster, g.font.0]);
        }
        out
    }

    const INPUTS: &[&str] = &[
        "",
        " ",
        "0",
        "$1,234.56",
        "-0.07%",
        "1,000,000 + 12.5",
        "Hello, world",
        "AVATAR To Wa fi ffl fl -> != <= ->> ...",
        "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442} \u{43c}\u{438}\u{440} 1234",
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
        "e\u{301} a\u{308}\u{323} n\u{303}",
        "\u{1F600} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} \u{1F1E9}\u{1F1EA} x",
        "\u{4f60}\u{597d}\u{ff0c}\u{4e16}\u{754c} \u{3053}\u{3093}\u{306b}\u{3061}\u{306f} \u{d55c}\u{ad6d}\u{c5b4}",
        "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} 123 \u{645}\u{631}\u{62d}\u{628}\u{627} \u{43f}\u{440} \u{1F600} \u{4f60}",
        "\u{0}a\u{7}b\u{1b}c\u{7f}d\u{200b}e\u{feff}f\u{202e}g\u{2066}h",
        "a\tb\t\tc",
        "one\ntwo\r\nthree\r\r\n\n\u{2029}four\u{85}five\u{1c}six",
        "\n\n",
        "x\n",
        "a long line of ordinary words that goes on and on and on, with 12 numbers 3.14159 and some punctuation; done.",
    ];

    /// The fonts the equality runs with: the platform's UI font in its four
    /// shapes, tabular figures, a family that is not installed (the fallback
    /// choice), and a second family when one is installed.
    fn specs() -> Vec<FontSpec> {
        let family = |name: &str| Some(name.into());
        let mut specs = vec![
            FontSpec::default(),
            FontSpec { weight: 700, ..FontSpec::default() },
            FontSpec { italic: true, ..FontSpec::default() },
            FontSpec { weight: 700, italic: true, ..FontSpec::default() },
            FontSpec { tabular: true, ..FontSpec::default() },
            FontSpec { ligatures: false, ..FontSpec::default() },
            FontSpec { family: family("No Such Family"), ..FontSpec::default() },
        ];
        for name in ["Times New Roman", "Arial", "Helvetica", "DejaVu Sans"] {
            specs.push(FontSpec { family: family(name), ..FontSpec::default() });
        }
        specs
    }

    #[test]
    fn kept_buffers_shape_exactly_what_fresh_ones_do() {
        let renderer = Renderer::new().unwrap();
        let mut kept = Text::new(&renderer);
        let mut fresh = Text::new(&renderer);
        let mut order: Vec<usize> = (0..INPUTS.len()).collect();
        for pass in 0..3 {
            if pass == 1 {
                order.reverse();
            }
            if pass == 2 {
                order.rotate_left(7);
            }
            for spec in specs() {
                let (a, b) = (kept.font(&spec), fresh.font(&spec));
                assert_eq!(a, b);
                for size in [0.5, 11., 13., 17.5, 64., 400.] {
                    for &i in &order {
                        let (got, want) = (kept.shape(a, size, INPUTS[i]), shape_fresh(&mut fresh, b, size, INPUTS[i]));
                        assert_eq!(bits(&got), bits(&want), "{spec:?} at {size}: {:?}", INPUTS[i]);
                    }
                }
            }
        }
        for bad in [0., -1., f32::NAN, f32::INFINITY] {
            let font = kept.font(&FontSpec::default());
            assert_eq!(kept.shape(font, bad, "12"), shape_fresh(&mut fresh, font, bad, "12"));
        }
    }

    /// Texts that qualify for the direct path, and some that come close.
    const SIMPLE: &[&str] = &[
        "0",
        "7",
        "1234.56",
        "1,234,567.89",
        "1.1.1.1",
        "12 345 678",
        "3D",
        "a1.5b",
        "Hello",
        "Hello world",
        "AVATAR To Wa Ty",
        "fi ffi fl ffl fj",
        "office affiliate waffle",
        "The quick brown fox jumps",
        "a long line of words with 12 nums",
        "\u{3b1}\u{3b2}\u{3b3} \u{3b4} 12.5",
        "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442} \u{43c}\u{438}\u{440} 1234",
        "\u{42f}\u{43a}\u{43e}\u{440}",
        "\u{c9}t\u{e9} \u{fc}ber \u{e0}\u{e9}\u{ee}\u{f5}\u{fc} \u{ff}",
        "caf\u{e9} \u{3a9}mega \u{416}",
        "\u{3b1}b \u{43f}r a\u{43f}",
        "ab12 12ab",
    ];

    /// The families of the database, a bounded number of them spread evenly.
    fn some_families(text: &Text, most: usize) -> Vec<String> {
        let mut names = family_names(&text.system);
        names.sort();
        names.dedup();
        let step = names.len().div_ceil(most).max(1);
        names.into_iter().step_by(step).collect()
    }

    fn same(kept: &mut Text, fresh: &mut Text, spec: &FontSpec, size: f32, source: &str) {
        let (a, b) = (kept.font(spec), fresh.font(spec));
        assert_eq!(
            bits(&kept.shape(a, size, source)),
            bits(&shape_fresh(fresh, b, size, source)),
            "{spec:?} at {size}: {source:?}"
        );
    }

    #[test]
    fn direct_shaping_gives_the_bits_of_the_old_way_in_every_family_it_can_find() {
        let renderer = Renderer::new().unwrap();
        let mut kept = Text::new(&renderer);
        let mut fresh = Text::new(&renderer);
        let mut direct = 0;
        let mut specs = specs();
        for name in some_families(&kept, 24) {
            for (weight, italic, tabular) in
                [(400, false, false), (700, false, false), (400, true, false), (400, false, true), (300, true, true)]
            {
                specs.push(FontSpec { family: Some(name.as_str().into()), weight, italic, tabular, ligatures: true });
            }
        }
        for spec in &specs {
            for size in [13., 17.5, 64.] {
                for source in SIMPLE.iter().chain(INPUTS) {
                    same(&mut kept, &mut fresh, spec, size, source);
                }
            }
            let font = kept.font(spec);
            let list = kept.faces[font.0 as usize].attrs.clone().unwrap();
            direct += usize::from(kept.direct.shape(&mut kept.system, font, &list, 13., "1234.56").is_some());
        }
        assert!(direct > 0 || kept.no_fonts(), "no font took the direct path");
    }

    #[test]
    fn direct_shaping_gives_the_bits_of_the_old_way_for_every_letter_that_qualifies() {
        let renderer = Renderer::new().unwrap();
        let mut kept = Text::new(&renderer);
        let mut fresh = Text::new(&renderer);
        let letters: Vec<char> =
            (0..0x600).filter_map(char::from_u32).filter(|&c| crate::words::qualifying_letter(c)).collect();
        for spec in [
            FontSpec::default(),
            FontSpec { tabular: true, weight: 600, ..FontSpec::default() },
            FontSpec { family: Some("Times New Roman".into()), italic: true, ..FontSpec::default() },
        ] {
            for &c in &letters {
                for source in [format!("{c}"), format!("{c}{c} a{c} {c}1.5 {c}")] {
                    same(&mut kept, &mut fresh, &spec, 15.25, &source);
                }
            }
        }
    }

    #[test]
    fn direct_shaping_gives_the_bits_of_the_old_way_for_made_up_texts() {
        let renderer = Renderer::new().unwrap();
        let mut kept = Text::new(&renderer);
        let mut fresh = Text::new(&renderer);
        let alphabet: Vec<char> =
            "abcfilotAVWTfi 0123456789 .,  \u{e9}\u{3b1}\u{43f}\u{416}\u{3a9}-$%:;'\u{301}\u{5d0}".chars().collect();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let texts: Vec<String> = (0..600)
            .map(|_| (0..1 + next() % 24).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect())
            .collect();
        for spec in [
            FontSpec::default(),
            FontSpec { tabular: true, ..FontSpec::default() },
            FontSpec { weight: 700, italic: true, ..FontSpec::default() },
        ] {
            for source in &texts {
                same(&mut kept, &mut fresh, &spec, 14.5, source);
            }
        }
    }

    #[test]
    fn direct_shaping_keeps_a_bounded_number_of_plans_however_many_sizes_and_texts() {
        let renderer = Renderer::new().unwrap();
        let mut text = Text::new(&renderer);
        let font = text.font(&FontSpec::default());
        for i in 0..400 {
            let size = 8. + i as f32 * 0.37;
            for source in SIMPLE {
                text.shape(font, size, source);
            }
            text.shape(font, size, &format!("{i}.{i} word{i}"));
        }
        assert!(text.direct.plans() <= 8, "{}", text.direct.plans());
    }

    #[test]
    fn direct_shaping_gives_back_the_room_of_a_long_text_at_the_next_one() {
        let renderer = Renderer::new().unwrap();
        let mut text = Text::new(&renderer);
        let font = text.font(&FontSpec::default());
        let long = "ab ".repeat(20_000) + "ab";
        let (a, b) = (text.shape(font, 14., &long), text.shape(font, 14., "12"));
        assert_eq!(a.glyphs.len(), 60_002);
        assert_eq!(b.glyphs.len(), 2);
        assert!(text.direct.glyphs.capacity() < 4096, "{}", text.direct.glyphs.capacity());
    }

    #[test]
    fn a_text_with_no_font_shapes_like_before() {
        let renderer = Renderer::new().unwrap();
        let mut kept = Text::with_fonts(&renderer, vec![b"not a font".to_vec()]);
        let mut fresh = Text::with_fonts(&renderer, vec![b"not a font".to_vec()]);
        let (a, b) = (kept.font(&FontSpec::default()), fresh.font(&FontSpec::default()));
        assert_eq!(kept.shape(a, 14., "12"), shape_fresh(&mut fresh, b, 14., "12"));
    }

    #[test]
    fn paragraphs_split_where_bidi_does_and_skip_empty_ones() {
        let all: Vec<_> = paragraphs("a\n\nbc\r\nd\u{2029}").collect();
        assert_eq!(all, [(0, "a"), (3, "bc"), (7, "d")]);
        assert_eq!(paragraphs("").count(), 0);
        assert_eq!(paragraphs("\n\u{85}").count(), 0);
        assert_eq!(paragraphs("\u{e9}x").collect::<Vec<_>>(), [(0, "\u{e9}x")]);
    }

    #[test]
    fn a_mask_whose_bytes_do_not_match_its_size_is_refused_and_writes_nothing() {
        let renderer = Renderer::new().unwrap();
        let mut text = Text::new(&renderer);
        assert_eq!(text.mask(2, 2, &[1, 2, 3]), None);
        assert_eq!(text.mask(0, 4, &[]), None);
        assert_eq!(text.mask(usize::MAX, 2, &[]), None, "the product overflows");
        assert_eq!(text.mask(2, 2, &[1; 4]), Some([0, 0, 2, 2]), "nothing was allocated by the refused calls");
    }

    #[test]
    fn the_emoji_font_comes_before_every_other_fallback_and_once() {
        let families = EmojiFirst::new().families;
        assert_eq!(families[0], LINUX_EMOJI);
        assert!(!families[1..].contains(&LINUX_EMOJI));
        assert!(PlatformFallback.common_fallback().iter().all(|f| families.contains(f)));
    }

    #[test]
    fn an_emoji_picture_is_premultiplied_and_sits_in_the_colour_atlas() {
        let renderer = Renderer::new().unwrap();
        let mut text = Text::new(&renderer);
        let id = text.font(&FontSpec::default());
        let glyph = text.shape(id, 32., "\u{1F600}").glyphs[0];
        let key = GlyphKey {
            font: glyph.font,
            glyph: glyph.id,
            size_bits: 32f32.to_bits(),
            scale_bits: 1f32.to_bits(),
            subpixel: 0,
        };
        let picture = text.glyph(key).expect("a picture");
        let [x, y, w, h] = picture.atlas.map(usize::from);
        let bytes = text.colour.borrow().read(x, y, w, h);
        assert_eq!(bytes.len(), w * h * 4);
        assert!(
            bytes.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]),
            "colours are premultiplied"
        );
        assert!(bytes.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }
}
