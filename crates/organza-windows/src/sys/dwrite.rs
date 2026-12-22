//! DirectWrite: the system's fonts, their tables, the shaping of a text and the pixels of a glyph.
//!
//! The interfaces are those up to Windows 10 1803, in the order of `dwrite.h` to `dwrite_3.h`. A method
//! that C++ overloads has a name of its own here, and overloads stand in the table in the reverse of the
//! header's order, as the compiler of the system places them. A pointer to an object that Organza never asks
//! for is a pointer to an [`IUnknown`], and one to a struct that it never reads is a pointer to `c_void`.

use std::ffi::c_void;

use super::com::{Com, Failed, Guid, HResult, IUnknown, Interface, interface};

/// A truth value of the system: zero is false.
pub type Bool = i32;

/// The numbers of the enumerations that Organza passes, named as in the headers without `DWRITE_`.
pub mod value {
    /// `FACTORY_TYPE_SHARED`: the factory shares what it knows of the fonts with the rest of the process.
    pub const FACTORY_TYPE_SHARED: i32 = 0;
    /// `FONT_FAMILY_MODEL_TYPOGRAPHIC`: a family is all fonts of one typographic name.
    pub const FONT_FAMILY_MODEL_TYPOGRAPHIC: i32 = 0;
    /// `FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE`: the fonts of a family differ by weight, stretch and style alone.
    pub const FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE: i32 = 1;
    /// `FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME`: a family of any number of weights, widths and other designs.
    pub const FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME: i32 = 2;
    /// `FONT_PROPERTY_ID_FULL_NAME`: the name of one font.
    pub const FONT_PROPERTY_ID_FULL_NAME: i32 = 4;
    /// `FONT_PROPERTY_ID_WIN32_FAMILY_NAME`: a family of four styles at most.
    pub const FONT_PROPERTY_ID_WIN32_FAMILY_NAME: i32 = 5;
    /// `FONT_STRETCH_NORMAL`.
    pub const FONT_STRETCH_NORMAL: i32 = 5;
    /// `FONT_STYLE_NORMAL`.
    pub const FONT_STYLE_NORMAL: i32 = 0;
    /// `FONT_STYLE_ITALIC`.
    pub const FONT_STYLE_ITALIC: i32 = 2;
    /// `FONT_SIMULATIONS_NONE`: the font as its file has it.
    pub const FONT_SIMULATIONS_NONE: u32 = 0;
    /// `SCRIPT_SHAPES_NO_VISUAL`: a control character, which draws nothing.
    pub const SCRIPT_SHAPES_NO_VISUAL: i32 = 1;
    /// `GLYPH_IMAGE_FORMATS_PNG`: a picture in PNG.
    pub const GLYPH_IMAGE_FORMATS_PNG: u32 = 0x10;
}

/// `ERROR_INSUFFICIENT_BUFFER`: the lists that a call was given are too short for its answer.
pub const NOT_ENOUGH_ROOM: HResult = HResult(0x8007_007A_u32 as i32);

/// The four letters of a table, a feature or an axis, as DirectWrite writes them: the first letter in the lowest byte.
pub const fn tag(letters: [u8; 4]) -> u32 {
    u32::from_le_bytes(letters)
}

/// `DWRITE_GLYPH_OFFSET`: how far a glyph is drawn from its place, along the direction of the text and up.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphOffset {
    /// Along the direction of the text.
    pub advance: f32,
    /// Above the baseline.
    pub ascender: f32,
}

/// `DWRITE_GLYPH_IMAGE_DATA`: the picture of a glyph.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GlyphImage {
    /// The bytes of the picture, as long as its context is not released.
    pub data: *const c_void,
    /// How many bytes there are.
    pub size: u32,
    /// A number of the picture's own in the font.
    pub id: u32,
    /// The size of the text that the picture is made for, in pixels.
    pub pixels_per_em: u32,
    /// Width and height, in pixels.
    pub pixels: [u32; 2],
    /// Where in the picture, from its top left, the origin of the glyph is.
    pub origin: [i32; 2],
    /// Where the next glyph starts.
    pub end: [i32; 2],
    /// The origin when text runs down.
    pub vertical_origin: [i32; 2],
    /// Where the next glyph starts then.
    pub vertical_end: [i32; 2],
}

impl Default for GlyphImage {
    fn default() -> GlyphImage {
        let (data, size, id, pixels_per_em) = (std::ptr::null(), 0, 0, 0);
        let (pixels, origin, end) = ([0; 2], [0; 2], [0; 2]);
        GlyphImage { data, size, id, pixels_per_em, pixels, origin, end, vertical_origin: [0; 2], vertical_end: [0; 2] }
    }
}

/// `D2D1_POINT_2F`: a point.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointF {
    /// To the right.
    pub x: f32,
    /// Down.
    pub y: f32,
}

/// `RECT`: the pixels from `left` and `top` up to `right` and `bottom`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    /// The first column.
    pub left: i32,
    /// The first row.
    pub top: i32,
    /// The column after the last.
    pub right: i32,
    /// The row after the last.
    pub bottom: i32,
}

/// `DWRITE_FONT_AXIS_VALUE`: a place on an axis of a variable font.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisValue {
    /// The [`tag`] of the axis.
    pub axis: u32,
    /// The place.
    pub value: f32,
}

/// `DWRITE_FONT_AXIS_RANGE`: the ends of an axis.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisRange {
    /// The [`tag`] of the axis.
    pub axis: u32,
    /// The least place.
    pub min: f32,
    /// The greatest place.
    pub max: f32,
}

/// `DWRITE_FONT_PROPERTY`: something a font is, to look for it by.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FontProperty {
    /// What: one of the `FONT_PROPERTY_ID`.
    pub id: i32,
    /// Its value, with a zero at the end.
    pub value: *const u16,
    /// The language of the value, with a zero at the end. Null: any.
    pub locale: *const u16,
}

/// `DWRITE_FONT_METRICS`: the measures of a font, in its design units.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FontMetrics {
    /// The units that the size of the font stands for.
    pub units_per_em: u16,
    /// How far the font reaches above the baseline.
    pub ascent: u16,
    /// How far it reaches below.
    pub descent: u16,
    /// The space between two lines.
    pub line_gap: i16,
    /// The height of a capital.
    pub cap_height: u16,
    /// The height of an x.
    pub x_height: u16,
    /// Where the underline is.
    pub underline_position: i16,
    /// How thick it is.
    pub underline_thickness: u16,
    /// Where the line through the text is.
    pub strikethrough_position: i16,
    /// How thick it is.
    pub strikethrough_thickness: u16,
}

/// `DWRITE_SCRIPT_ANALYSIS`: the script of some characters.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptAnalysis {
    /// The system's number of the script.
    pub script: u16,
    /// Whether the characters draw anything.
    pub shapes: i32,
}

/// `DWRITE_FONT_FEATURE`: an OpenType feature and what it is set to.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    /// The [`tag`] of the feature.
    pub name: u32,
    /// 0 is off, 1 is on.
    pub value: u32,
}

/// `DWRITE_TYPOGRAPHIC_FEATURES`: the features of a stretch of text.
#[repr(C)]
pub struct Features {
    /// The features.
    pub features: *const Feature,
    /// How many there are.
    pub count: u32,
}

#[link(name = "dwrite", kind = "raw-dylib")]
unsafe extern "system" {
    fn DWriteCreateFactory(kind: i32, id: *const Guid, factory: *mut *mut IUnknown) -> HResult;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
}

/// The factory that the whole process shares.
pub fn factory() -> Result<Com<IDWriteFactory6>, Failed> {
    // SAFETY: the call writes an owned object of the interface whose id it is given.
    unsafe {
        Com::made("DWriteCreateFactory", |out: *mut *mut IDWriteFactory6| {
            DWriteCreateFactory(value::FACTORY_TYPE_SHARED, &IDWriteFactory6::IID, out.cast())
        })
    }
}

/// The name of the user's language, such as `en-US`, with the zero that ends it. Empty but for the zero when the
/// system does not say.
pub fn user_locale() -> Vec<u16> {
    let mut name = [0u16; 85];
    // SAFETY: the system writes at most the units that the array has, the zero among them.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    match usize::try_from(length) {
        Ok(length) if length > 0 => name[..length].to_vec(),
        _ => vec![0],
    }
}

interface! {
    /// Makes every other object of DirectWrite.
    IDWriteFactory, IDWriteFactoryVtable: IUnknown, 0xb859ee5a_d838_4b5b_a2e8_1adc7d93db48 {
        fn GetSystemFontCollection(
            font_collection: *mut *mut IDWriteFontCollection, check_for_updates: Bool,
        ) -> HResult;
        fn CreateCustomFontCollection(
            collection_loader: *mut IUnknown, collection_key: *const c_void, collection_key_size: u32,
            font_collection: *mut *mut IDWriteFontCollection,
        ) -> HResult;
        fn RegisterFontCollectionLoader(font_collection_loader: *mut IUnknown) -> HResult;
        fn UnregisterFontCollectionLoader(font_collection_loader: *mut IUnknown) -> HResult;
        fn CreateFontFileReference(
            file_path: *const u16, last_write_time: *const c_void, font_file: *mut *mut IDWriteFontFile,
        ) -> HResult;
        fn CreateCustomFontFileReference(
            font_file_reference_key: *const c_void, font_file_reference_key_size: u32,
            font_file_loader: *mut IDWriteFontFileLoader, font_file: *mut *mut IDWriteFontFile,
        ) -> HResult;
        fn CreateFontFace(
            font_face_type: i32, number_of_files: u32, font_files: *const *mut IDWriteFontFile,
            face_index: u32, font_face_simulation_flags: u32, font_face: *mut *mut IDWriteFontFace,
        ) -> HResult;
        fn CreateRenderingParams(rendering_params: *mut *mut IUnknown) -> HResult;
        fn CreateMonitorRenderingParams(monitor: *mut c_void, rendering_params: *mut *mut IUnknown) -> HResult;
        fn CreateCustomRenderingParams(
            gamma: f32, enhanced_contrast: f32, clear_type_level: f32, pixel_geometry: i32,
            rendering_mode: i32, rendering_params: *mut *mut IUnknown,
        ) -> HResult;
        fn RegisterFontFileLoader(font_file_loader: *mut IDWriteFontFileLoader) -> HResult;
        fn UnregisterFontFileLoader(font_file_loader: *mut IDWriteFontFileLoader) -> HResult;
        fn CreateTextFormat(
            font_family_name: *const u16, font_collection: *mut IDWriteFontCollection, font_weight: i32,
            font_style: i32, font_stretch: i32, font_size: f32, locale_name: *const u16,
            text_format: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateTypography(typography: *mut *mut IUnknown) -> HResult;
        fn GetGdiInterop(gdi_interop: *mut *mut IUnknown) -> HResult;
        fn CreateTextLayout(
            string: *const u16, string_length: u32, text_format: *mut IUnknown, max_width: f32,
            max_height: f32, text_layout: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateGdiCompatibleTextLayout(
            string: *const u16, string_length: u32, text_format: *mut IUnknown, layout_width: f32,
            layout_height: f32, pixels_per_dip: f32, transform: *const c_void, use_gdi_natural: Bool,
            text_layout: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateEllipsisTrimmingSign(text_format: *mut IUnknown, trimming_sign: *mut *mut IUnknown) -> HResult;
        fn CreateTextAnalyzer(text_analyzer: *mut *mut IDWriteTextAnalyzer) -> HResult;
        fn CreateNumberSubstitution(
            substitution_method: i32, locale_name: *const u16,
            ignore_user_override: Bool, number_substitution: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateGlyphRunAnalysis(
            glyph_run: *const c_void, pixels_per_dip: f32, transform: *const c_void, rendering_mode: i32,
            measuring_mode: i32, baseline_origin_x: f32, baseline_origin_y: f32,
            glyph_run_analysis: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// The factory of Windows 8.
    IDWriteFactory1, IDWriteFactory1Vtable: IDWriteFactory, 0x30572f99_dac6_41db_a16e_0486307e606a {
        fn GetEudcFontCollection(
            font_collection: *mut *mut IDWriteFontCollection, check_for_updates: Bool,
        ) -> HResult;
        fn CreateCustomRenderingParams(
            gamma: f32, enhanced_contrast: f32, enhanced_contrast_grayscale: f32, clear_type_level: f32,
            pixel_geometry: i32, rendering_mode: i32, rendering_params: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// The factory of Windows 8.1: the fallback of the system, and layers of colour glyphs.
    IDWriteFactory2, IDWriteFactory2Vtable: IDWriteFactory1, 0x0439fc60_ca44_4994_8dee_3a9af7b732ec {
        fn GetSystemFontFallback(font_fallback: *mut *mut IDWriteFontFallback) -> HResult;
        fn CreateFontFallbackBuilder(font_fallback_builder: *mut *mut IUnknown) -> HResult;
        fn TranslateColorGlyphRun(
            baseline_origin_x: f32, baseline_origin_y: f32, glyph_run: *const c_void,
            glyph_run_description: *const c_void, measuring_mode: i32,
            world_to_device_transform: *const c_void, color_palette_index: u32,
            color_layers: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateCustomRenderingParams(
            gamma: f32, enhanced_contrast: f32, grayscale_enhanced_contrast: f32, clear_type_level: f32,
            pixel_geometry: i32, rendering_mode: i32, grid_fit_mode: i32, rendering_params: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateGlyphRunAnalysis(
            glyph_run: *const c_void, transform: *const c_void, rendering_mode: i32, measuring_mode: i32,
            grid_fit_mode: i32, antialias_mode: i32, baseline_origin_x: f32, baseline_origin_y: f32,
            glyph_run_analysis: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// The factory of Windows 10: sets of fonts.
    IDWriteFactory3, IDWriteFactory3Vtable: IDWriteFactory2, 0x9a1b41c3_d3bb_466a_87fc_fe67556a3b65 {
        fn CreateGlyphRunAnalysis(
            glyph_run: *const c_void, transform: *const c_void, rendering_mode: i32, measuring_mode: i32,
            grid_fit_mode: i32, antialias_mode: i32, baseline_origin_x: f32, baseline_origin_y: f32,
            glyph_run_analysis: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateCustomRenderingParams(
            gamma: f32, enhanced_contrast: f32, grayscale_enhanced_contrast: f32, clear_type_level: f32,
            pixel_geometry: i32, rendering_mode: i32, grid_fit_mode: i32, rendering_params: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateFontFaceReference(
            font_file: *mut IDWriteFontFile, face_index: u32, font_simulations: u32,
            font_face_reference: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateFontFaceReferenceFromPath(
            file_path: *const u16, last_write_time: *const c_void, face_index: u32, font_simulations: u32,
            font_face_reference: *mut *mut IUnknown,
        ) -> HResult;
        fn GetSystemFontSet(font_set: *mut *mut IDWriteFontSet) -> HResult;
        fn CreateFontSetBuilder(font_set_builder: *mut *mut IDWriteFontSetBuilder) -> HResult;
        fn CreateFontCollectionFromFontSet(
            font_set: *mut IDWriteFontSet, font_collection: *mut *mut IDWriteFontCollection1,
        ) -> HResult;
        fn GetSystemFontCollection(
            include_downloadable_fonts: Bool, font_collection: *mut *mut IDWriteFontCollection1,
            check_for_updates: Bool,
        ) -> HResult;
        fn GetFontDownloadQueue(font_download_queue: *mut *mut IUnknown) -> HResult;
    }
}

interface! {
    /// The factory of Windows 10 1607: colour glyphs of every kind.
    IDWriteFactory4, IDWriteFactory4Vtable: IDWriteFactory3, 0x4b0b5bd3_0797_4549_8ac5_fe915cc53856 {
        fn TranslateColorGlyphRun(
            baseline_origin: PointF, glyph_run: *const c_void, glyph_run_description: *const c_void,
            desired_glyph_image_formats: u32, measuring_mode: i32, world_and_dpi_transform: *const c_void,
            color_palette_index: u32, color_layers: *mut *mut IUnknown,
        ) -> HResult;
        fn ComputeGlyphOrigins(
            glyph_run: *const c_void, baseline_origin: PointF, glyph_origins: *mut PointF,
        ) -> HResult;
        fn ComputeGlyphOriginsMeasured(
            glyph_run: *const c_void, measuring_mode: i32, baseline_origin: PointF,
            world_and_dpi_transform: *const c_void, glyph_origins: *mut PointF,
        ) -> HResult;
    }
}

interface! {
    /// The factory of Windows 10 1703: fonts in memory.
    IDWriteFactory5, IDWriteFactory5Vtable: IDWriteFactory4, 0x958db99a_be2a_4f09_af7d_65189803d1d3 {
        fn CreateFontSetBuilder(font_set_builder: *mut *mut IDWriteFontSetBuilder1) -> HResult;
        fn CreateInMemoryFontFileLoader(new_loader: *mut *mut IDWriteInMemoryFontFileLoader) -> HResult;
        fn CreateHttpFontFileLoader(
            referrer_url: *const u16, extra_headers: *const u16, new_loader: *mut *mut IUnknown,
        ) -> HResult;
        fn AnalyzeContainerType(file_data: *const c_void, file_data_size: u32) -> i32;
        fn UnpackFontFile(
            container_type: i32, file_data: *const c_void, file_data_size: u32,
            unpacked_font_stream: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// The factory of Windows 10 1803: variable fonts and families by their typographic name.
    IDWriteFactory6, IDWriteFactory6Vtable: IDWriteFactory5, 0xf3744d80_21f7_42eb_b35d_995bc72fc223 {
        fn CreateFontFaceReference(
            font_file: *mut IDWriteFontFile, face_index: u32, font_simulations: u32,
            font_axis_values: *const AxisValue, font_axis_value_count: u32,
            font_face_reference: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateFontResource(
            font_file: *mut IDWriteFontFile, face_index: u32, font_resource: *mut *mut IDWriteFontResource,
        ) -> HResult;
        fn GetSystemFontSet(include_downloadable_fonts: Bool, font_set: *mut *mut IUnknown) -> HResult;
        fn GetSystemFontCollection(
            include_downloadable_fonts: Bool, font_family_model: i32,
            font_collection: *mut *mut IDWriteFontCollection2,
        ) -> HResult;
        fn CreateFontCollectionFromFontSet(
            font_set: *mut IDWriteFontSet, font_family_model: i32,
            font_collection: *mut *mut IDWriteFontCollection2,
        ) -> HResult;
        fn CreateFontSetBuilder(font_set_builder: *mut *mut IUnknown) -> HResult;
        fn CreateTextFormat(
            font_family_name: *const u16, font_collection: *mut IDWriteFontCollection,
            font_axis_values: *const AxisValue, font_axis_value_count: u32, font_size: f32,
            locale_name: *const u16, text_format: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// Families of fonts.
    IDWriteFontCollection, IDWriteFontCollectionVtable: IUnknown, 0xa84cee02_3eea_4eee_a827_87c1a02a0fcc {
        fn GetFontFamilyCount() -> u32;
        fn GetFontFamily(index: u32, font_family: *mut *mut IDWriteFontFamily) -> HResult;
        fn FindFamilyName(family_name: *const u16, index: *mut u32, exists: *mut Bool) -> HResult;
        fn GetFontFromFontFace(font_face: *mut IDWriteFontFace, font: *mut *mut IDWriteFont) -> HResult;
    }
}

interface! {
    /// Families of fonts, with the set they are made from.
    IDWriteFontCollection1, IDWriteFontCollection1Vtable: IDWriteFontCollection, 0x53585141_d9f8_4095_8321_d73cf6bd116c {
        fn GetFontSet(font_set: *mut *mut IDWriteFontSet) -> HResult;
        fn GetFontFamily(index: u32, font_family: *mut *mut IUnknown) -> HResult;
    }
}

interface! {
    /// Families of fonts, by one of two models of a family.
    IDWriteFontCollection2, IDWriteFontCollection2Vtable: IDWriteFontCollection1, 0x514039c6_4617_4064_bf8b_92ea83e506e0 {
        fn GetFontFamily(index: u32, font_family: *mut *mut IUnknown) -> HResult;
        fn GetMatchingFonts(
            family_name: *const u16, font_axis_values: *const AxisValue, font_axis_value_count: u32,
            font_list: *mut *mut IUnknown,
        ) -> HResult;
        fn GetFontFamilyModel() -> i32;
        fn GetFontSet(font_set: *mut *mut IUnknown) -> HResult;
    }
}

interface! {
    /// Some fonts, in an order.
    IDWriteFontList, IDWriteFontListVtable: IUnknown, 0x1a0d8438_1d97_4ec1_aef9_a2fb86ed6acb {
        fn GetFontCollection(font_collection: *mut *mut IDWriteFontCollection) -> HResult;
        fn GetFontCount() -> u32;
        fn GetFont(index: u32, font: *mut *mut IDWriteFont) -> HResult;
    }
}

interface! {
    /// The fonts of one family.
    IDWriteFontFamily, IDWriteFontFamilyVtable: IDWriteFontList, 0xda20d8ef_812a_4c43_9802_62ec4abd7add {
        fn GetFamilyNames(names: *mut *mut IDWriteLocalizedStrings) -> HResult;
        fn GetFirstMatchingFont(
            weight: i32, stretch: i32, style: i32, matching_font: *mut *mut IDWriteFont,
        ) -> HResult;
        fn GetMatchingFonts(
            weight: i32, stretch: i32, style: i32, matching_fonts: *mut *mut IDWriteFontList,
        ) -> HResult;
    }
}

interface! {
    /// A font of a family: what it is, without its tables.
    IDWriteFont, IDWriteFontVtable: IUnknown, 0xacd16696_8c14_4f5d_877e_fe3fc1d32737 {
        fn GetFontFamily(font_family: *mut *mut IDWriteFontFamily) -> HResult;
        fn GetWeight() -> i32;
        fn GetStretch() -> i32;
        fn GetStyle() -> i32;
        fn IsSymbolFont() -> Bool;
        fn GetFaceNames(names: *mut *mut IDWriteLocalizedStrings) -> HResult;
        fn GetInformationalStrings(
            informational_string_id: i32, informational_strings: *mut *mut IDWriteLocalizedStrings,
            exists: *mut Bool,
        ) -> HResult;
        fn GetSimulations() -> u32;
        fn GetMetrics(font_metrics: *mut FontMetrics);
        fn HasCharacter(unicode_value: u32, exists: *mut Bool) -> HResult;
        fn CreateFontFace(font_face: *mut *mut IDWriteFontFace) -> HResult;
    }
}

interface! {
    /// A font that shapes and draws, with its tables.
    IDWriteFontFace, IDWriteFontFaceVtable: IUnknown, 0x5f49804d_7024_4d43_bfa9_d25984f53849 {
        fn GetType() -> i32;
        fn GetFiles(number_of_files: *mut u32, font_files: *mut *mut IDWriteFontFile) -> HResult;
        fn GetIndex() -> u32;
        fn GetSimulations() -> u32;
        fn IsSymbolFont() -> Bool;
        fn GetMetrics(font_face_metrics: *mut FontMetrics);
        fn GetGlyphCount() -> u16;
        fn GetDesignGlyphMetrics(
            glyph_indices: *const u16, glyph_count: u32, glyph_metrics: *mut c_void, is_sideways: Bool,
        ) -> HResult;
        fn GetGlyphIndices(code_points: *const u32, code_point_count: u32, glyph_indices: *mut u16) -> HResult;
        fn TryGetFontTable(
            open_type_table_tag: u32, table_data: *mut *const c_void, table_size: *mut u32,
            table_context: *mut *mut c_void, exists: *mut Bool,
        ) -> HResult;
        fn ReleaseFontTable(table_context: *mut c_void);
        fn GetGlyphRunOutline(
            em_size: f32, glyph_indices: *const u16, glyph_advances: *const f32,
            glyph_offsets: *const GlyphOffset, glyph_count: u32, is_sideways: Bool, is_right_to_left: Bool,
            geometry_sink: *mut IDWriteGeometrySink,
        ) -> HResult;
        fn GetRecommendedRenderingMode(
            em_size: f32, pixels_per_dip: f32, measuring_mode: i32, rendering_params: *mut IUnknown,
            rendering_mode: *mut i32,
        ) -> HResult;
        fn GetGdiCompatibleMetrics(
            em_size: f32, pixels_per_dip: f32, transform: *const c_void, font_face_metrics: *mut FontMetrics,
        ) -> HResult;
        fn GetGdiCompatibleGlyphMetrics(
            em_size: f32, pixels_per_dip: f32, transform: *const c_void, use_gdi_natural: Bool,
            glyph_indices: *const u16, glyph_count: u32, glyph_metrics: *mut c_void, is_sideways: Bool,
        ) -> HResult;
    }
}

interface! {
    /// A face with advances in design units and the pairs of its kern table.
    IDWriteFontFace1, IDWriteFontFace1Vtable: IDWriteFontFace, 0xa71efdb4_9fdb_4838_ad90_cfc3be8c3daf {
        fn GetMetrics(font_metrics: *mut c_void);
        fn GetGdiCompatibleMetrics(
            em_size: f32, pixels_per_dip: f32, transform: *const c_void, font_metrics: *mut c_void,
        ) -> HResult;
        fn GetCaretMetrics(caret_metrics: *mut c_void);
        fn GetUnicodeRanges(
            max_range_count: u32, unicode_ranges: *mut c_void, actual_range_count: *mut u32,
        ) -> HResult;
        fn IsMonospacedFont() -> Bool;
        fn GetDesignGlyphAdvances(
            glyph_count: u32, glyph_indices: *const u16, glyph_advances: *mut i32, is_sideways: Bool,
        ) -> HResult;
        fn GetGdiCompatibleGlyphAdvances(
            em_size: f32, pixels_per_dip: f32, transform: *const c_void, use_gdi_natural: Bool,
            is_sideways: Bool, glyph_count: u32, glyph_indices: *const u16, glyph_advances: *mut i32,
        ) -> HResult;
        fn GetKerningPairAdjustments(
            glyph_count: u32, glyph_indices: *const u16, glyph_advance_adjustments: *mut i32,
        ) -> HResult;
        fn HasKerningPairs() -> Bool;
        fn GetRecommendedRenderingMode(
            font_em_size: f32, dpi_x: f32, dpi_y: f32, transform: *const c_void, is_sideways: Bool,
            outline_threshold: i32, measuring_mode: i32, rendering_mode: *mut i32,
        ) -> HResult;
        fn GetVerticalGlyphVariants(
            glyph_count: u32, nominal_glyph_indices: *const u16, vertical_glyph_indices: *mut u16,
        ) -> HResult;
        fn HasVerticalGlyphVariants() -> Bool;
    }
}

interface! {
    /// A face with the palettes of its colour glyphs.
    IDWriteFontFace2, IDWriteFontFace2Vtable: IDWriteFontFace1, 0xd8b768ff_64bc_4e66_982b_ec8e87f693f7 {
        fn IsColorFont() -> Bool;
        fn GetColorPaletteCount() -> u32;
        fn GetPaletteEntryCount() -> u32;
        fn GetPaletteEntries(
            color_palette_index: u32, first_entry_index: u32, entry_count: u32, palette_entries: *mut c_void,
        ) -> HResult;
        fn GetRecommendedRenderingMode(
            font_em_size: f32, dpi_x: f32, dpi_y: f32, transform: *const c_void, is_sideways: Bool,
            outline_threshold: i32, measuring_mode: i32, rendering_params: *mut IUnknown,
            rendering_mode: *mut i32, grid_fit_mode: *mut i32,
        ) -> HResult;
    }
}

interface! {
    /// A face that knows its family, weight and style.
    IDWriteFontFace3, IDWriteFontFace3Vtable: IDWriteFontFace2, 0xd37d7598_09be_4222_a236_2081341cc1f2 {
        fn GetFontFaceReference(font_face_reference: *mut *mut IUnknown) -> HResult;
        fn GetPanose(panose: *mut c_void);
        fn GetWeight() -> i32;
        fn GetStretch() -> i32;
        fn GetStyle() -> i32;
        fn GetFamilyNames(names: *mut *mut IDWriteLocalizedStrings) -> HResult;
        fn GetFaceNames(names: *mut *mut IDWriteLocalizedStrings) -> HResult;
        fn GetInformationalStrings(
            informational_string_id: i32, informational_strings: *mut *mut IDWriteLocalizedStrings,
            exists: *mut Bool,
        ) -> HResult;
        fn HasCharacter(unicode_value: u32) -> Bool;
        fn GetRecommendedRenderingMode(
            font_em_size: f32, dpi_x: f32, dpi_y: f32, transform: *const c_void, is_sideways: Bool,
            outline_threshold: i32, measuring_mode: i32, rendering_params: *mut IUnknown,
            rendering_mode: *mut i32, grid_fit_mode: *mut i32,
        ) -> HResult;
        fn IsCharacterLocal(unicode_value: u32) -> Bool;
        fn IsGlyphLocal(glyph_id: u16) -> Bool;
        fn AreCharactersLocal(
            characters: *const u16, character_count: u32, enqueue_if_not_local: Bool, is_local: *mut Bool,
        ) -> HResult;
        fn AreGlyphsLocal(
            glyph_indices: *const u16, glyph_count: u32, enqueue_if_not_local: Bool, is_local: *mut Bool,
        ) -> HResult;
    }
}

interface! {
    /// A face with the pictures of its glyphs.
    IDWriteFontFace4, IDWriteFontFace4Vtable: IDWriteFontFace3, 0x27f2a904_4eb8_441d_9678_0563f53e3e2f {
        fn GetGlyphImageFormatsOfGlyph(
            glyph_id: u16, pixels_per_em_first: u32, pixels_per_em_last: u32, glyph_image_formats: *mut u32,
        ) -> HResult;
        fn GetGlyphImageFormats() -> u32;
        fn GetGlyphImageData(
            glyph_id: u16, pixels_per_em: u32, glyph_image_format: u32, glyph_data: *mut GlyphImage,
            glyph_data_context: *mut *mut c_void,
        ) -> HResult;
        fn ReleaseGlyphImageData(glyph_data_context: *mut c_void);
    }
}

interface! {
    /// A face at a place on the axes of a variable font.
    IDWriteFontFace5, IDWriteFontFace5Vtable: IDWriteFontFace4, 0x98eff3a5_b667_479a_b145_e2fa5b9fdc29 {
        fn GetFontAxisValueCount() -> u32;
        fn GetFontAxisValues(font_axis_values: *mut AxisValue, font_axis_value_count: u32) -> HResult;
        fn HasVariations() -> Bool;
        fn GetFontResource(font_resource: *mut *mut IDWriteFontResource) -> HResult;
        fn Equals(font_face: *mut IDWriteFontFace) -> Bool;
    }
}

interface! {
    /// A font file at one index, which makes a face at any place on its axes.
    IDWriteFontResource, IDWriteFontResourceVtable: IUnknown, 0x1f803a76_6871_48e8_987f_b975551c50f2 {
        fn GetFontFile(font_file: *mut *mut IDWriteFontFile) -> HResult;
        fn GetFontFaceIndex() -> u32;
        fn GetFontAxisCount() -> u32;
        fn GetDefaultFontAxisValues(font_axis_values: *mut AxisValue, font_axis_value_count: u32) -> HResult;
        fn GetFontAxisRanges(font_axis_ranges: *mut AxisRange, font_axis_range_count: u32) -> HResult;
        fn GetFontAxisAttributes(axis_index: u32) -> u32;
        fn GetAxisNames(axis_index: u32, names: *mut *mut IDWriteLocalizedStrings) -> HResult;
        fn GetAxisValueNameCount(axis_index: u32) -> u32;
        fn GetAxisValueNames(
            axis_index: u32, axis_value_index: u32, font_axis_range: *mut AxisRange,
            names: *mut *mut IDWriteLocalizedStrings,
        ) -> HResult;
        fn HasVariations() -> Bool;
        fn CreateFontFace(
            font_simulations: u32, font_axis_values: *const AxisValue, font_axis_value_count: u32,
            font_face: *mut *mut IDWriteFontFace5,
        ) -> HResult;
        fn CreateFontFaceReference(
            font_simulations: u32, font_axis_values: *const AxisValue, font_axis_value_count: u32,
            font_face_reference: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// A name in several languages.
    IDWriteLocalizedStrings, IDWriteLocalizedStringsVtable: IUnknown, 0x08256209_099a_4b34_b86d_c22b110e7771 {
        fn GetCount() -> u32;
        fn FindLocaleName(locale_name: *const u16, index: *mut u32, exists: *mut Bool) -> HResult;
        fn GetLocaleNameLength(index: u32, length: *mut u32) -> HResult;
        fn GetLocaleName(index: u32, locale_name: *mut u16, size: u32) -> HResult;
        fn GetStringLength(index: u32, length: *mut u32) -> HResult;
        fn GetString(index: u32, string_buffer: *mut u16, size: u32) -> HResult;
    }
}

interface! {
    /// Which font has the characters that another one lacks.
    IDWriteFontFallback, IDWriteFontFallbackVtable: IUnknown, 0xefa008f9_f7a1_48bf_b05c_f224713cc0ff {
        fn MapCharacters(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            base_font_collection: *mut IDWriteFontCollection, base_family_name: *const u16, base_weight: i32,
            base_style: i32, base_stretch: i32, mapped_length: *mut u32, mapped_font: *mut *mut IDWriteFont,
            scale: *mut f32,
        ) -> HResult;
    }
}

interface! {
    /// The fallback by a place on the axes, which gives a face at once.
    IDWriteFontFallback1, IDWriteFontFallback1Vtable: IDWriteFontFallback, 0x2397599d_dd0d_4681_bd6a_f4f31eaade77 {
        fn MapCharacters(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            base_font_collection: *mut IDWriteFontCollection, base_family_name: *const u16,
            font_axis_values: *const AxisValue, font_axis_value_count: u32, mapped_length: *mut u32,
            scale: *mut f32, mapped_font_face: *mut *mut IDWriteFontFace5,
        ) -> HResult;
    }
}

interface! {
    /// Scripts, directions, glyphs and their places.
    IDWriteTextAnalyzer, IDWriteTextAnalyzerVtable: IUnknown, 0xb7e6163e_7f46_43b4_84b3_e4e6249c365d {
        fn AnalyzeScript(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            analysis_sink: *mut IDWriteTextAnalysisSink,
        ) -> HResult;
        fn AnalyzeBidi(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            analysis_sink: *mut IDWriteTextAnalysisSink,
        ) -> HResult;
        fn AnalyzeNumberSubstitution(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            analysis_sink: *mut IDWriteTextAnalysisSink,
        ) -> HResult;
        fn AnalyzeLineBreakpoints(
            analysis_source: *mut IDWriteTextAnalysisSource, text_position: u32, text_length: u32,
            analysis_sink: *mut IDWriteTextAnalysisSink,
        ) -> HResult;
        fn GetGlyphs(
            text_string: *const u16, text_length: u32, font_face: *mut IDWriteFontFace, is_sideways: Bool,
            is_right_to_left: Bool, script_analysis: *const ScriptAnalysis, locale_name: *const u16,
            number_substitution: *mut IUnknown, features: *mut *const Features,
            feature_range_lengths: *const u32, feature_ranges: u32, max_glyph_count: u32,
            cluster_map: *mut u16, text_props: *mut u16, glyph_indices: *mut u16, glyph_props: *mut u16,
            actual_glyph_count: *mut u32,
        ) -> HResult;
        fn GetGlyphPlacements(
            text_string: *const u16, cluster_map: *const u16, text_props: *mut u16, text_length: u32,
            glyph_indices: *const u16, glyph_props: *const u16, glyph_count: u32,
            font_face: *mut IDWriteFontFace, font_em_size: f32, is_sideways: Bool, is_right_to_left: Bool,
            script_analysis: *const ScriptAnalysis, locale_name: *const u16, features: *mut *const Features,
            feature_range_lengths: *const u32, feature_ranges: u32, glyph_advances: *mut f32,
            glyph_offsets: *mut GlyphOffset,
        ) -> HResult;
        fn GetGdiCompatibleGlyphPlacements(
            text_string: *const u16, cluster_map: *const u16, text_props: *mut u16, text_length: u32,
            glyph_indices: *const u16, glyph_props: *const u16, glyph_count: u32,
            font_face: *mut IDWriteFontFace, font_em_size: f32, pixels_per_dip: f32, transform: *const c_void,
            use_gdi_natural: Bool, is_sideways: Bool, is_right_to_left: Bool,
            script_analysis: *const ScriptAnalysis, locale_name: *const u16, features: *mut *const Features,
            feature_range_lengths: *const u32, feature_ranges: u32, glyph_advances: *mut f32,
            glyph_offsets: *mut GlyphOffset,
        ) -> HResult;
    }
}

interface! {
    /// The text the system reads while it analyses one. Organza makes this object.
    IDWriteTextAnalysisSource, IDWriteTextAnalysisSourceVtable: IUnknown, 0x688e1a58_5094_47c8_adc8_fbcea60ae92b {
        fn GetTextAtPosition(
            text_position: u32, text_string: *mut *const u16, text_length: *mut u32,
        ) -> HResult;
        fn GetTextBeforePosition(
            text_position: u32, text_string: *mut *const u16, text_length: *mut u32,
        ) -> HResult;
        fn GetParagraphReadingDirection() -> i32;
        fn GetLocaleName(text_position: u32, text_length: *mut u32, locale_name: *mut *const u16) -> HResult;
        fn GetNumberSubstitution(
            text_position: u32, text_length: *mut u32, number_substitution: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// What the system tells of the text it analysed. Organza makes this object.
    IDWriteTextAnalysisSink, IDWriteTextAnalysisSinkVtable: IUnknown, 0x5810cd44_0ca0_4701_b3fa_bec5182ae4f6 {
        fn SetScriptAnalysis(
            text_position: u32, text_length: u32, script_analysis: *const ScriptAnalysis,
        ) -> HResult;
        fn SetLineBreakpoints(text_position: u32, text_length: u32, line_breakpoints: *const u8) -> HResult;
        fn SetBidiLevel(
            text_position: u32, text_length: u32, explicit_level: u8, resolved_level: u8,
        ) -> HResult;
        fn SetNumberSubstitution(
            text_position: u32, text_length: u32, number_substitution: *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// A font file.
    IDWriteFontFile, IDWriteFontFileVtable: IUnknown, 0x739d886a_cef5_47dc_8769_1a8b41bebbb0 {
        fn GetReferenceKey(
            font_file_reference_key: *mut *const c_void, font_file_reference_key_size: *mut u32,
        ) -> HResult;
        fn GetLoader(font_file_loader: *mut *mut IDWriteFontFileLoader) -> HResult;
        fn Analyze(
            is_supported_font_type: *mut Bool, font_file_type: *mut i32, font_face_type: *mut i32,
            number_of_faces: *mut u32,
        ) -> HResult;
    }
}

interface! {
    /// Opens the font files it made references to.
    IDWriteFontFileLoader, IDWriteFontFileLoaderVtable: IUnknown, 0x727cad4e_d6af_4c9e_8a08_d695b11caa49 {
        fn CreateStreamFromKey(
            font_file_reference_key: *const c_void, font_file_reference_key_size: u32,
            font_file_stream: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// Opens font files whose bytes are in memory.
    IDWriteInMemoryFontFileLoader, IDWriteInMemoryFontFileLoaderVtable: IDWriteFontFileLoader, 0xdc102f47_a12d_4b1c_822d_9e117e33043f {
        fn CreateInMemoryFontFileReference(
            factory: *mut IDWriteFactory, font_data: *const c_void, font_data_size: u32,
            owner_object: *mut IUnknown, font_file: *mut *mut IDWriteFontFile,
        ) -> HResult;
        fn GetFileCount() -> u32;
    }
}

interface! {
    /// Collects fonts for a set.
    IDWriteFontSetBuilder, IDWriteFontSetBuilderVtable: IUnknown, 0x2f642afe_9c68_4f40_b8be_457401afcb3d {
        fn AddFontFaceReferenceWithProperties(
            font_face_reference: *mut IUnknown, properties: *const FontProperty, property_count: u32,
        ) -> HResult;
        fn AddFontFaceReference(font_face_reference: *mut IUnknown) -> HResult;
        fn AddFontSet(font_set: *mut IDWriteFontSet) -> HResult;
        fn CreateFontSet(font_set: *mut *mut IDWriteFontSet) -> HResult;
    }
}

interface! {
    /// Collects the fonts of whole files for a set.
    IDWriteFontSetBuilder1, IDWriteFontSetBuilder1Vtable: IDWriteFontSetBuilder, 0x3ff7715f_3cdc_4dc6_9b72_ec5621dccafd {
        fn AddFontFile(font_file: *mut IDWriteFontFile) -> HResult;
    }
}

interface! {
    /// Fonts with their properties, not sorted into families.
    IDWriteFontSet, IDWriteFontSetVtable: IUnknown, 0x53585141_d9f8_4095_8321_d73cf6bd116b {
        fn GetFontCount() -> u32;
        fn GetFontFaceReference(list_index: u32, font_face_reference: *mut *mut IUnknown) -> HResult;
        fn FindFontFaceReference(
            font_face_reference: *mut IUnknown, list_index: *mut u32, exists: *mut Bool,
        ) -> HResult;
        fn FindFontFace(font_face: *mut IDWriteFontFace, list_index: *mut u32, exists: *mut Bool) -> HResult;
        fn GetPropertyValues(property_id: i32, values: *mut *mut IUnknown) -> HResult;
        fn GetPropertyValuesInLocale(
            property_id: i32, preferred_locale_names: *const u16, values: *mut *mut IUnknown,
        ) -> HResult;
        fn GetPropertyValuesOfFont(
            list_index: u32, property_id: i32, exists: *mut Bool, values: *mut *mut IDWriteLocalizedStrings,
        ) -> HResult;
        fn GetPropertyOccurrenceCount(property: *const FontProperty, property_occurrence_count: *mut u32) -> HResult;
        fn GetMatchingFonts(
            family_name: *const u16, font_weight: i32, font_stretch: i32, font_style: i32,
            filtered_set: *mut *mut IDWriteFontSet,
        ) -> HResult;
        fn GetMatchingFontsByProperties(
            properties: *const FontProperty, property_count: u32, filtered_set: *mut *mut IDWriteFontSet,
        ) -> HResult;
    }
}

interface! {
    /// Takes the outline of a glyph, with y down. Organza makes this object.
    IDWriteGeometrySink, IDWriteGeometrySinkVtable: IUnknown, 0x2cd9069e_12e2_11dc_9fed_001143a055f9 {
        fn SetFillMode(fill_mode: i32);
        fn SetSegmentFlags(vertex_flags: i32);
        fn BeginFigure(start_point: PointF, figure_begin: i32);
        fn AddLines(points: *const PointF, points_count: u32);
        fn AddBeziers(beziers: *const [PointF; 3], beziers_count: u32);
        fn EndFigure(figure_end: i32);
        fn Close() -> HResult;
    }
}

/// Calls the running system through the interfaces above. A method is found by its place, so a call through an
/// interface also shows that the ones it derives from have as many methods as they are declared with. The analyzer,
/// the fallback and the objects that Organza makes are called in the tests of the text system.
#[cfg(test)]
mod tests {
    use std::ptr;

    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn collection() -> Com<IDWriteFontCollection2> {
        let factory = factory().expect("DirectWrite");
        let model = value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE;
        // SAFETY: the call writes an owned collection.
        unsafe { Com::made("GetSystemFontCollection", |out| factory.GetSystemFontCollection(0, model, out)) }.unwrap()
    }

    fn family(name: &str) -> Com<IDWriteFontFamily> {
        let collection = collection();
        let collection: &IDWriteFontCollection = &collection;
        let (mut index, mut exists) = (0, 0);
        // SAFETY: the name ends with a zero, and the calls write an index, a truth value and an owned family.
        unsafe {
            collection.FindFamilyName(wide(name).as_ptr(), &mut index, &mut exists).ok("FindFamilyName").unwrap();
            assert_ne!(exists, 0, "{name}");
            Com::made("GetFontFamily", |out| collection.GetFontFamily(index, out)).unwrap()
        }
    }

    fn font(name: &str) -> Com<IDWriteFont> {
        let family = family(name);
        // SAFETY: the call writes an owned font.
        unsafe { Com::made("GetFirstMatchingFont", |out| family.GetFirstMatchingFont(400, 5, 0, out)) }.unwrap()
    }

    fn face(name: &str) -> Com<IDWriteFontFace5> {
        let font = font(name);
        // SAFETY: the call writes an owned face.
        let face = unsafe { Com::made("CreateFontFace", |out| font.CreateFontFace(out)) }.unwrap();
        face.cast().unwrap()
    }

    fn string(names: &IDWriteLocalizedStrings) -> String {
        let (mut length, mut text) = (0, [0; 64]);
        // SAFETY: the calls write a length, and at most as many units as the array has.
        unsafe {
            assert!(names.GetCount() > 0);
            names.GetStringLength(0, &mut length).ok("GetStringLength").unwrap();
            names.GetString(0, text.as_mut_ptr(), text.len() as u32).ok("GetString").unwrap();
        }
        String::from_utf16(&text[..length as usize]).unwrap()
    }

    #[test]
    fn every_factory_answers() {
        let six = factory().unwrap();
        let (first, one, two, three, five): (
            &IDWriteFactory,
            &IDWriteFactory1,
            &IDWriteFactory2,
            &IDWriteFactory3,
            &IDWriteFactory5,
        ) = (&six, &six, &six, &six, &six);
        // SAFETY: each call writes one owned object. The numbers are of the enumerations, the strings end with a
        // zero, and there are as many bytes as the call is told.
        unsafe {
            let made = |what, call: &dyn Fn(*mut *mut IUnknown) -> HResult| drop(Com::made(what, call).unwrap());
            made("CreateNumberSubstitution", &|out| first.CreateNumberSubstitution(2, ptr::null(), 1, out));
            made("the rendering of 1", &|out| one.CreateCustomRenderingParams(1.8, 0.5, 0.5, 0., 0, 5, out));
            made("the rendering of 2", &|out| two.CreateCustomRenderingParams(1.8, 0.5, 0.5, 0., 0, 5, 1, out));
            made("GetFontDownloadQueue", &|out| three.GetFontDownloadQueue(out));
            // DWRITE_CONTAINER_TYPE_WOFF.
            assert_eq!(five.AnalyzeContainerType((*b"wOFF\0\x01\0\0").as_ptr().cast(), 8), 1);
            made("CreateTextFormat", &|out| {
                let (family, locale) = (wide("Segoe UI"), wide("en-us"));
                six.CreateTextFormat(family.as_ptr(), ptr::null_mut(), ptr::null(), 0, 12., locale.as_ptr(), out)
            });
        }
    }

    #[test]
    fn collections_families_and_fonts_answer() {
        let collection = collection();
        let (family, font) = (family("Arial"), font("Arial"));
        let list: &IDWriteFontList = &family;
        // SAFETY: each call writes one owned object or value, and takes objects that are alive.
        unsafe {
            assert_eq!(collection.GetFontFamilyModel(), value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE);
            assert!(list.GetFontCount() >= 4, "regular, italic, bold and both");
            let matching = Com::made("GetMatchingFonts", |out| family.GetMatchingFonts(400, 5, 0, out)).unwrap();
            assert!(matching.GetFontCount() >= 4);
            assert_eq!(string(&Com::made("GetFamilyNames", |out| family.GetFamilyNames(out)).unwrap()), "Arial");
            assert_eq!((font.GetWeight(), font.GetStretch()), (400, value::FONT_STRETCH_NORMAL));
            assert_eq!((font.GetStyle(), font.GetSimulations()), (value::FONT_STYLE_NORMAL, 0));
            let mut has = 0;
            font.HasCharacter('a'.into(), &mut has).ok("HasCharacter").unwrap();
            assert_ne!(has, 0);
            let base: &IDWriteFontCollection = &collection;
            let same =
                Com::made("GetFontFromFontFace", |out| base.GetFontFromFontFace(face("Arial").as_ptr().cast(), out));
            assert_eq!(same.unwrap().GetWeight(), 400);
        }
    }

    #[test]
    fn every_face_answers() {
        let (arial, emoji) = (face("Arial"), face("Segoe UI Emoji"));
        let (base, three): (&IDWriteFontFace, &IDWriteFontFace3) = (&arial, &arial);
        let (mut own, mut of_font) = (FontMetrics::default(), FontMetrics::default());
        let (mut glyph, mut advance) = (0, 0);
        // SAFETY: each call writes one value, and takes one character or one glyph.
        unsafe {
            base.GetMetrics(&mut own);
            font("Arial").GetMetrics(&mut of_font);
            assert_eq!((own, own.units_per_em), (of_font, 2048));
            base.GetGlyphIndices(&u32::from('A'), 1, &mut glyph).ok("GetGlyphIndices").unwrap();
            assert!(glyph > 0 && glyph < base.GetGlyphCount());
            arial.GetDesignGlyphAdvances(1, &glyph, &mut advance, 0).ok("GetDesignGlyphAdvances").unwrap();
            assert_eq!(advance, 1366);
            assert_eq!((arial.HasVerticalGlyphVariants(), arial.IsColorFont(), emoji.IsColorFont()), (0, 0, 1));
            assert!(emoji.GetPaletteEntryCount() > 1);
            assert_eq!((three.GetWeight(), three.GetStretch(), three.GetStyle()), (400, 5, 0));
            assert_eq!((three.HasCharacter('a'.into()), three.HasCharacter(0x4E2D)), (1, 0));
            assert_eq!(three.IsGlyphLocal(glyph), 1);
            assert_eq!(arial.GetGlyphImageFormats() & value::GLYPH_IMAGE_FORMATS_PNG, 0);
            assert_eq!((arial.HasVariations(), arial.Equals(face("Arial").as_ptr().cast())), (0, 1));
            assert_eq!(arial.Equals(emoji.as_ptr().cast()), 0);
        }
    }

    #[test]
    fn the_axes_of_a_variable_font_answer() {
        let face = face("Bahnschrift");
        let mut ranges = [AxisRange::default(); 8];
        // SAFETY: the calls write owned objects and as many ranges as the array has, and take one place on an axis.
        unsafe {
            assert_eq!(face.HasVariations(), 1);
            let resource = Com::made("GetFontResource", |out| face.GetFontResource(out)).unwrap();
            let count = resource.GetFontAxisCount();
            assert_eq!((count, resource.HasVariations()), (face.GetFontAxisValueCount(), 1));
            assert!((2..=8).contains(&count), "at least a weight and a width");
            resource.GetFontAxisRanges(ranges.as_mut_ptr(), count).ok("GetFontAxisRanges").unwrap();
            let weight = ranges.iter().find(|range| range.axis == tag(*b"wght")).expect("an axis of weight");
            assert_eq!((weight.min, weight.max), (300., 700.));
            let bold = AxisValue { axis: weight.axis, value: 700. };
            let bold = Com::made("CreateFontFace", |out| resource.CreateFontFace(0, &bold, 1, out)).unwrap();
            assert_eq!(bold.GetWeight(), 700);
        }
    }

    #[test]
    fn files_and_sets_of_fonts_answer() {
        let factory = factory().unwrap();
        let maker: &IDWriteFactory5 = &factory;
        let face = face("Arial");
        let base: &IDWriteFontFace = &face;
        let (mut count, mut supported, mut file_type, mut face_type, mut faces) = (1, 0, 0, 0, 0);
        let (mut key, mut size) = (ptr::null(), 0);
        // SAFETY: each call writes owned objects or values, and takes objects that are alive. The key is the file's
        // own, which outlives the stream made from it.
        unsafe {
            let file = Com::made("GetFiles", |out| base.GetFiles(&mut count, out)).unwrap();
            file.Analyze(&mut supported, &mut file_type, &mut face_type, &mut faces).ok("Analyze").unwrap();
            assert_eq!((count, supported, faces), (1, 1, 1));
            file.GetReferenceKey(&mut key, &mut size).ok("GetReferenceKey").unwrap();
            let loader = Com::made("GetLoader", |out| file.GetLoader(out)).unwrap();
            Com::made("CreateStreamFromKey", |out| loader.CreateStreamFromKey(key, size, out)).unwrap();
            let memory = Com::made("CreateInMemoryFontFileLoader", |out| maker.CreateInMemoryFontFileLoader(out));
            assert_eq!(memory.unwrap().GetFileCount(), 0);
            let builder = Com::made("CreateFontSetBuilder", |out| maker.CreateFontSetBuilder(out)).unwrap();
            builder.AddFontFile(file.as_ptr()).ok("AddFontFile").unwrap();
            let set = Com::made("CreateFontSet", |out| builder.CreateFontSet(out)).unwrap();
            assert_eq!(set.GetFontCount(), 1);
            let (name, other) = (wide("Arial"), wide("Arjal"));
            for (name, count) in [(name, 1), (other, 0)] {
                let id = value::FONT_PROPERTY_ID_FULL_NAME;
                let property = FontProperty { id, value: name.as_ptr(), locale: ptr::null() };
                let found =
                    Com::made("GetMatchingFonts", |out| set.GetMatchingFontsByProperties(&property, 1, out)).unwrap();
                assert_eq!(found.GetFontCount(), count);
            }
        }
    }

    #[test]
    fn the_name_of_the_language_ends_with_a_zero() {
        assert_eq!(user_locale().last(), Some(&0));
    }
}
