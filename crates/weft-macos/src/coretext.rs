//! Shaping with CTLine and glyph rasterisation into the Metal atlas.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_app_kit::NSFont;
use objc2_core_foundation::{CFDictionary, CFRange, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect};
use objc2_core_graphics::{CGColorSpace, CGContext};
use objc2_core_text::{CTFont, CTFontOrientation, CTLine, CTRun, kCTFontAttributeName};
use rustc_hash::FxHashMap;
use weft::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, ShapedGlyph, ShapedRun, TextBackend};

use crate::renderer::{ATLAS_SIZE, Renderer, Texture};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *const CGColorSpace,
        bitmap_info: u32,
    ) -> *mut CGContext;
}

const ALPHA_ONLY: u32 = 7;

enum Face {
    System { weight: CGFloat, tabular: bool },
    Named { name: CFRetained<CFString> },
    /// A fallback font CoreText picked for characters the face lacks.
    Concrete { font: CFRetained<CTFont> },
}

struct Shelf {
    y: usize,
    h: usize,
    x: usize,
}

pub struct CoreText {
    faces: Vec<Face>,
    by_spec: FxHashMap<FontSpec, FontId>,
    by_name: FxHashMap<String, FontId>,
    sized: FxHashMap<(FontId, u32), CFRetained<CTFont>>,
    glyphs: FxHashMap<GlyphKey, Option<AtlasGlyph>>,
    atlas: Retained<Texture>,
    shelves: Vec<Shelf>,
    next_shelf_y: usize,
    bitmap: Vec<u8>,
    gray: CFRetained<CGColorSpace>,
    pub rasterized: usize,
}

fn ns_weight(weight: u16) -> CGFloat {
    match weight {
        0..=150 => -0.8,
        151..=250 => -0.6,
        251..=350 => -0.4,
        351..=450 => 0.0,
        451..=550 => 0.23,
        551..=650 => 0.3,
        651..=750 => 0.4,
        751..=850 => 0.56,
        _ => 0.62,
    }
}

impl CoreText {
    pub fn new(atlas: Retained<Texture>) -> Self {
        CoreText {
            faces: Vec::new(),
            by_spec: FxHashMap::default(),
            by_name: FxHashMap::default(),
            sized: FxHashMap::default(),
            glyphs: FxHashMap::default(),
            atlas,
            shelves: Vec::new(),
            next_shelf_y: 0,
            bitmap: Vec::new(),
            gray: CGColorSpace::new_device_gray().expect("gray colour space"),
            rasterized: 0,
        }
    }

    fn ctfont(&mut self, font: FontId, size: f32) -> CFRetained<CTFont> {
        let key = (font, size.to_bits());
        if let Some(f) = self.sized.get(&key) {
            return f.clone();
        }
        let size_cg = size as CGFloat;
        let ct = match &self.faces[font.0 as usize] {
            Face::System { weight, tabular } => {
                let ns: Retained<NSFont> = if *tabular {
                    NSFont::monospacedDigitSystemFontOfSize_weight(size_cg, *weight)
                } else {
                    NSFont::systemFontOfSize_weight(size_cg, *weight)
                };
                // SAFETY: NSFont is toll-free bridged with CTFont.
                unsafe { CFRetained::retain(NonNull::from(&*ns).cast::<CTFont>()) }
            }
            Face::Named { name } => unsafe { CTFont::with_name(name, size_cg, std::ptr::null()) },
            Face::Concrete { font } => unsafe { font.copy_with_attributes(size_cg, std::ptr::null(), None) },
        };
        self.sized.insert(key, ct.clone());
        ct
    }

    fn concrete_face(&mut self, font: &CTFont) -> FontId {
        let name = unsafe { font.post_script_name() }.to_string();
        if let Some(&id) = self.by_name.get(&name) {
            return id;
        }
        let id = FontId(self.faces.len() as u32);
        self.faces.push(Face::Concrete { font: unsafe { CFRetained::retain(NonNull::from(font)) } });
        self.by_name.insert(name, id);
        id
    }

    fn allocate(&mut self, w: usize, h: usize) -> Option<(usize, usize)> {
        let w_pad = w + 1;
        let h_pad = h + 1;
        for shelf in &mut self.shelves {
            if h_pad <= shelf.h && shelf.h <= h_pad + h_pad / 2 + 2 && shelf.x + w_pad <= ATLAS_SIZE {
                let at = (shelf.x, shelf.y);
                shelf.x += w_pad;
                return Some(at);
            }
        }
        if self.next_shelf_y + h_pad > ATLAS_SIZE || w_pad > ATLAS_SIZE {
            return None;
        }
        let y = self.next_shelf_y;
        self.next_shelf_y += h_pad;
        self.shelves.push(Shelf { y, h: h_pad, x: w_pad });
        Some((0, y))
    }

    fn rasterize(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        let size = f32::from_bits(key.size_bits);
        let font = self.ctfont(key.font, size);
        let mut glyph = key.glyph;
        let mut bounds = CGRect::default();
        unsafe {
            font.bounding_rects_for_glyphs(CTFontOrientation::Default, NonNull::from(&mut glyph), &mut bounds, 1);
        }
        if bounds.size.width <= 0. || bounds.size.height <= 0. {
            return None;
        }
        let shift = key.subpixel as CGFloat / weft::text::SUBPIXEL_VARIANTS as CGFloat;
        let left = (bounds.origin.x + shift).floor() as i32 - 1;
        let right = (bounds.origin.x + bounds.size.width + shift).ceil() as i32 + 1;
        let bottom = bounds.origin.y.floor() as i32 - 1;
        let top = (bounds.origin.y + bounds.size.height).ceil() as i32 + 1;
        let (w, h) = ((right - left) as usize, (top - bottom) as usize);
        let (ax, ay) = self.allocate(w, h)?;
        self.bitmap.clear();
        self.bitmap.resize(w * h, 0);
        unsafe {
            let raw = CGBitmapContextCreate(
                self.bitmap.as_mut_ptr().cast(),
                w,
                h,
                8,
                w,
                &*self.gray,
                ALPHA_ONLY,
            );
            let context = CFRetained::from_raw(NonNull::new(raw)?);
            let cx = Some(&*context);
            CGContext::set_allows_antialiasing(cx, true);
            CGContext::set_should_antialias(cx, true);
            CGContext::set_allows_font_subpixel_positioning(cx, true);
            CGContext::set_should_subpixel_position_fonts(cx, true);
            CGContext::set_allows_font_subpixel_quantization(cx, false);
            CGContext::set_should_subpixel_quantize_fonts(cx, false);
            CGContext::set_should_smooth_fonts(cx, false);
            CGContext::set_gray_fill_color(cx, 0., 1.);
            let mut pos = CGPoint { x: shift - left as CGFloat, y: -bottom as CGFloat };
            font.draw_glyphs(NonNull::from(&mut glyph), NonNull::from(&mut pos), 1, &context);
        }
        Renderer::write_atlas(&self.atlas, ax, ay, w, h, &self.bitmap);
        self.rasterized += 1;
        Some(AtlasGlyph { atlas: [ax as u16, ay as u16, w as u16, h as u16], left: left as i16, top: top as i16 })
    }
}

impl TextBackend for CoreText {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        if let Some(&id) = self.by_spec.get(spec) {
            return id;
        }
        let id = FontId(self.faces.len() as u32);
        let face = match &spec.family {
            None => Face::System { weight: ns_weight(spec.weight), tabular: spec.tabular },
            Some(name) => Face::Named { name: CFString::from_str(name) },
        };
        self.faces.push(face);
        self.by_spec.insert(spec.clone(), id);
        id
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let ct = self.ctfont(font, size);
        let metrics = unsafe { FontMetrics { ascent: ct.ascent() as f32, descent: ct.descent() as f32 } };
        if text.is_empty() {
            return ShapedRun { glyphs: Vec::new(), width: 0., metrics };
        }
        let string = CFString::from_str(text);
        let key: &CFString = unsafe { kCTFontAttributeName };
        let ct_any: &CFType = &ct;
        let attrs = CFDictionary::<CFString, CFType>::from_slices(&[key], &[ct_any]);
        let attributed = unsafe {
            objc2_core_foundation::CFAttributedString::new(None, Some(&string), Some(attrs.as_opaque()))
        }
        .expect("attributed string");
        let line = unsafe { CTLine::with_attributed_string(&attributed) };
        let utf16_to_byte: Vec<u32> = {
            let mut map = Vec::with_capacity(text.len() + 1);
            for (byte, ch) in text.char_indices() {
                for _ in 0..ch.len_utf16() {
                    map.push(byte as u32);
                }
            }
            map.push(text.len() as u32);
            map
        };
        let mut glyphs = Vec::with_capacity(text.len());
        let runs = unsafe { line.glyph_runs() };
        let count = runs.count();
        for r in 0..count {
            let run: &CTRun = unsafe { &*(runs.value_at_index(r) as *const CTRun) };
            let n = unsafe { run.glyph_count() } as usize;
            if n == 0 {
                continue;
            }
            let run_font = unsafe {
                let attrs = run.attributes();
                let value = attrs.value((key as *const CFString).cast());
                (!value.is_null()).then(|| &*(value as *const CTFont))
            };
            let face = match run_font {
                Some(f) if !std::ptr::eq(f, &*ct) && unsafe { f.post_script_name() } != unsafe { ct.post_script_name() } => {
                    self.concrete_face(f)
                }
                _ => font,
            };
            let mut ids = vec![0u16; n];
            let mut positions = vec![CGPoint::default(); n];
            let mut indices = vec![0isize; n];
            let all = CFRange { location: 0, length: n as isize };
            unsafe {
                run.glyphs(all, NonNull::new(ids.as_mut_ptr()).unwrap());
                run.positions(all, NonNull::new(positions.as_mut_ptr()).unwrap());
                run.string_indices(all, NonNull::new(indices.as_mut_ptr()).unwrap());
            }
            for k in 0..n {
                let cluster = utf16_to_byte.get(indices[k] as usize).copied().unwrap_or(text.len() as u32);
                glyphs.push(ShapedGlyph { id: ids[k], x: positions[k].x as f32, cluster, font: face });
            }
        }
        let width = unsafe { line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) } as f32;
        ShapedRun { glyphs, width, metrics }
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let g = self.rasterize(key);
        self.glyphs.insert(key, g);
        g
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        let (x, y) = self.allocate(width, height)?;
        Renderer::write_atlas(&self.atlas, x, y, width, height, coverage);
        Some([x as u16, y as u16, width as u16, height as u16])
    }
}
