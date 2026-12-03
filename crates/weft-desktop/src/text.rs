//! Text on wgpu: shaping with cosmic-text, and glyphs rasterised with swash
//! into the atlases of the renderer. It implements the trait that the macOS
//! crate implements with Core Text.

use cosmic_text::fontdb::{self, Query, Stretch};
use cosmic_text::{
    Attrs, AttrsList, CacheKey, CacheKeyFlags, Fallback, FeatureTag, Family, FontFeatures, FontSystem, Hinting,
    PlatformFallback, Shaping, ShapeLine, Style, SwashCache, SwashContent, SwashImage, Weight, Wrap,
};
use rustc_hash::FxHashMap;
use unicode_script::Script;
use weft::Room;
use weft::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun, TextBackend};

use crate::atlas::SharedAtlas;
use crate::renderer::Renderer;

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
}

/// A face the text system uses: a face of the database at a weight, and,
/// for a face a spec asked for, the spec.
#[derive(Clone, Debug)]
struct Face {
    id: Option<fontdb::ID>,
    weight: Weight,
    request: Option<Request>,
}

/// The atlas is full for now.
struct NoRoom;

/// Text that draws into the atlases of a [`Renderer`]. Build it with
/// [`Text::new`] for the system's fonts, or [`Text::with_fonts`] for fonts
/// the app ships.
pub struct Text {
    system: FontSystem,
    cache: SwashCache,
    faces: Vec<Face>,
    by_spec: FxHashMap<FontSpec, FontId>,
    by_face: FxHashMap<(fontdb::ID, u16), FontId>,
    glyphs: FxHashMap<GlyphKey, Option<AtlasGlyph>>,
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Set when an atlas had no room, and cleared by [`TextBackend::out_of_room`].
    refused: bool,
}

impl Text {
    /// Text with the system's fonts, drawing into the atlases of `renderer`.
    pub fn new(renderer: &Renderer) -> Text {
        let (locale, db) = FontSystem::new().into_locale_and_db();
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
            by_spec: FxHashMap::default(),
            by_face: FxHashMap::default(),
            glyphs: FxHashMap::default(),
            mask,
            colour,
            refused: false,
        }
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
        self.faces.push(Face { id: Some(id), weight, request: None });
        self.by_face.insert((id, weight.0), font);
        font
    }

    /// The ascent and descent of the font, at `size` logical pixels. Both are positive.
    fn metrics(&mut self, font: FontId, size: f32) -> FontMetrics {
        let face = self.faces[font.0 as usize].clone();
        let Some(id) = face.id else { return FontMetrics::default() };
        let Some(loaded) = self.system.get_font(id, face.weight) else { return FontMetrics::default() };
        let m = loaded.metrics();
        let scale = size / m.units_per_em as f32;
        FontMetrics { ascent: (m.ascent * scale).abs(), descent: (m.descent * scale).abs() }
    }

    /// The picture of the glyph, at the device size `size` and the
    /// quarter-pixel phase `subpixel`. It is not in an atlas yet.
    fn raster(&mut self, font: FontId, glyph: u16, size: f32, subpixel: u8) -> Option<SwashImage> {
        let face = self.faces[font.0 as usize].clone();
        let id = face.id?;
        let phase = subpixel as f32 / SUBPIXEL_VARIANTS;
        let (key, _, _) =
            CacheKey::new(id, glyph, size, (phase, 0.), face.weight, CacheKeyFlags::DISABLE_HINTING);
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
fn paragraphs(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if is_separator(c) {
            if at > start {
                out.push((start, &text[start..at]));
            }
            start = at + c.len_utf8();
        }
    }
    if start < text.len() {
        out.push((start, &text[start..]));
    }
    out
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

/// The family names of every face in `system`'s database.
fn family_names(system: &FontSystem) -> Vec<String> {
    system.db().faces().flat_map(|face| face.families.iter().map(|(name, _)| name.clone())).collect()
}

/// The attributes that shape a run of `request`.
fn attrs(request: &Request) -> Attrs<'_> {
    let style = if request.italic { Style::Italic } else { Style::Normal };
    let mut attrs = Attrs::new().family(Family::Name(&request.family)).weight(Weight(request.weight)).style(style);
    if request.tabular {
        let mut features = FontFeatures::new();
        features.enable(FeatureTag::new(b"tnum"));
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
        let query = Query { families: &[Family::Name(&family)], weight: Weight(spec.weight), stretch: Stretch::Normal, style };
        let id = if self.no_fonts() { None } else { self.system.db().query(&query) };
        let request = Request { family, weight: spec.weight, italic: spec.italic, tabular: spec.tabular };
        let font = FontId(self.faces.len() as u32);
        self.faces.push(Face { id, weight: Weight(spec.weight), request: Some(request) });
        self.by_spec.insert(spec.clone(), font);
        font
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let Some(request) = self.faces[font.0 as usize].request.clone() else {
            return ShapedRun::default();
        };
        let Some(size) = usable_size(size) else { return ShapedRun::default() };
        let metrics = self.metrics(font, size);
        if self.no_fonts() {
            return ShapedRun { glyphs: Vec::new(), width: 0., metrics };
        }
        let primary = self.faces[font.0 as usize].clone();
        let mut glyphs = Vec::new();
        let mut width = 0.;
        for (base, paragraph) in paragraphs(text) {
            let defaults = attrs(&request);
            let list = AttrsList::new(&defaults);
            let line = ShapeLine::new(&mut self.system, paragraph, &list, Shaping::Advanced, 4);
            let laid = line.layout(size, None, Wrap::None, None, None, Hinting::default());
            for laid_line in &laid {
                for g in &laid_line.glyphs {
                    let face = if Some(g.font_id) == primary.id && g.font_weight == primary.weight { font } else { self.face_font(g.font_id, g.font_weight) };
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_and_font_maps_use_the_workspace_hasher() {
        fn fx<K, V>(_: &FxHashMap<K, V>) {}
        let text = Text::new(&Renderer::new().unwrap());
        fx(&text.by_spec);
        fx(&text.by_face);
        fx(&text.glyphs);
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
        let key = GlyphKey { font: glyph.font, glyph: glyph.id, size_bits: 32f32.to_bits(), scale_bits: 1f32.to_bits(), subpixel: 0 };
        let picture = text.glyph(key).expect("a picture");
        let [x, y, w, h] = picture.atlas.map(usize::from);
        let bytes = text.colour.borrow().read(x, y, w, h);
        assert_eq!(bytes.len(), w * h * 4);
        assert!(bytes.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "colours are premultiplied");
        assert!(bytes.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }
}
