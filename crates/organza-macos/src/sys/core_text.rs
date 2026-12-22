//! Core Text: fonts, and lines of glyphs shaped from attributed text.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use super::core_foundation::{
    CFArray, CFAttributedString, CFData, CFDictionary, CFIndex, CFNumber, CFRange, CFString, CFType, cf_types,
};
use super::core_graphics::CGContext;
use super::geometry::{CGFloat, CGPoint, CGRect, CGSize, bits, constants};
use super::rc::Retained;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C-unwind" {
    static kCTFontAttributeName: &'static CFString;
    static kCTLigatureAttributeName: &'static CFString;
    static kCTFontFamilyNameAttribute: &'static CFString;
    static kCTFontTraitsAttribute: &'static CFString;
    static kCTFontSymbolicTrait: &'static CFString;
    static kCTFontWeightTrait: &'static CFString;
    static kCTFontWidthTrait: &'static CFString;
    static kCTFontCascadeListAttribute: &'static CFString;
    static kCTFontVariationAttribute: &'static CFString;
    static kCTFontVariationAxisIdentifierKey: &'static CFString;
    static kCTFontVariationAxisMinimumValueKey: &'static CFString;
    static kCTFontVariationAxisMaximumValueKey: &'static CFString;

    fn CTFontCreateWithName(name: *const CFString, size: CGFloat, matrix: *const c_void) -> *const CTFont;
    fn CTFontCreateWithFontDescriptor(
        descriptor: *const CTFontDescriptor,
        size: CGFloat,
        matrix: *const c_void,
    ) -> *const CTFont;
    fn CTFontCreateCopyWithAttributes(
        font: *const CTFont,
        size: CGFloat,
        matrix: *const c_void,
        attributes: *const CTFontDescriptor,
    ) -> *const CTFont;
    fn CTFontCreateCopyWithSymbolicTraits(
        font: *const CTFont,
        size: CGFloat,
        matrix: *const c_void,
        value: CTFontSymbolicTraits,
        mask: CTFontSymbolicTraits,
    ) -> *const CTFont;
    fn CTFontCopyPostScriptName(font: *const CTFont) -> *const CFString;
    fn CTFontCopyFamilyName(font: *const CTFont) -> *const CFString;
    fn CTFontCopyFullName(font: *const CTFont) -> *const CFString;
    fn CTFontCopyVariationAxes(font: *const CTFont) -> *const CFArray;
    fn CTFontGetSymbolicTraits(font: *const CTFont) -> CTFontSymbolicTraits;
    fn CTFontCopyTable(font: *const CTFont, tag: u32, options: u32) -> *const CFData;
    fn CTFontCopyAvailableTables(font: *const CTFont, options: u32) -> *const CFArray;
    fn CTFontGetGlyphsForCharacters(
        font: *const CTFont,
        characters: *const u16,
        glyphs: *mut u16,
        count: CFIndex,
    ) -> bool;
    fn CTFontGetAscent(font: *const CTFont) -> CGFloat;
    fn CTFontGetDescent(font: *const CTFont) -> CGFloat;
    fn CTFontGetBoundingRectsForGlyphs(
        font: *const CTFont,
        orientation: CTFontOrientation,
        glyphs: *const u16,
        rects: *mut CGRect,
        count: CFIndex,
    ) -> CGRect;
    fn CTFontGetAdvancesForGlyphs(
        font: *const CTFont,
        orientation: CTFontOrientation,
        glyphs: *const u16,
        advances: *mut CGSize,
        count: CFIndex,
    ) -> f64;
    fn CTFontDrawGlyphs(
        font: *const CTFont,
        glyphs: *const u16,
        positions: *const CGPoint,
        count: usize,
        context: *const CGContext,
    );

    fn CTFontDescriptorCreateWithAttributes(attributes: *const CFDictionary) -> *const CTFontDescriptor;
    fn CTFontDescriptorCreateMatchingFontDescriptors(
        descriptor: *const CTFontDescriptor,
        mandatory: *const c_void,
    ) -> *const CFArray;
    fn CTFontDescriptorCopyAttribute(descriptor: *const CTFontDescriptor, name: *const CFString) -> *const CFType;
    fn CTFontManagerCreateFontDescriptorsFromData(data: *const CFData) -> *const CFArray;

    fn CTLineCreateWithAttributedString(string: *const CFAttributedString) -> *const CTLine;
    fn CTLineGetGlyphRuns(line: *const CTLine) -> *const CFArray;
    fn CTLineGetTypographicBounds(
        line: *const CTLine,
        ascent: *mut CGFloat,
        descent: *mut CGFloat,
        leading: *mut CGFloat,
    ) -> CGFloat;

    fn CTRunGetGlyphCount(run: *const CTRun) -> CFIndex;
    fn CTRunGetAttributes(run: *const CTRun) -> *const CFDictionary;
    fn CTRunGetGlyphs(run: *const CTRun, range: CFRange, buffer: *mut u16);
    fn CTRunGetPositions(run: *const CTRun, range: CFRange, buffer: *mut CGPoint);
    fn CTRunGetStringIndices(run: *const CTRun, range: CFRange, buffer: *mut CFIndex);
    fn CTRunGetAdvances(run: *const CTRun, range: CFRange, buffer: *mut CGSize);
}

constants! {
    /// The numbers of `CTFontDescriptor.h` and `CTFontTraits.h`.
    const TEXT_CONSTANTS;

    /// The direction of the text that a glyph's box is asked for.
    CTFontOrientation(u32 = "I") "kCTFontOrientation" { Default = 0 }
    /// The style of a font, as a set of bits.
    CTFontSymbolicTraits(u32 = "I") "kCTFontTrait" { Italic = 1 << 0, ColorGlyphs = 1 << 13 }
}

bits!(CTFontSymbolicTraits);

cf_types! {
    /// A font at a size.
    CTFont;
    /// What a font is asked for by: a name, or traits.
    CTFontDescriptor;
    /// A line of text as glyphs.
    CTLine;
    /// The glyphs of a line that have the same attributes.
    CTRun;
}

/// Gives each constant string of Core Text as a function, and the list of them
/// for the test that compares each with its text.
macro_rules! strings {
    (const $list:ident; $( $(#[$doc:meta])* $name:ident = $constant:ident; )*) => {
        #[cfg(test)]
        pub(crate) const $list: &[(&str, fn() -> &'static CFString)] = &[$( (stringify!($name), $name) ),*];
        $(
        $(#[$doc])*
        pub fn $name() -> &'static CFString {
            // SAFETY: Core Text sets this constant before any code of the program runs.
            unsafe { $constant }
        }
        )*
    };
}

strings! {
    const TEXT_STRINGS;

    /// The attribute of text that is its font.
    font_attribute = kCTFontAttributeName;
    /// The attribute of text that says which ligatures it has: 0 for none that can be left out.
    ligature_attribute = kCTLigatureAttributeName;
    /// The attribute of a descriptor that is the family's name.
    family_name_attribute = kCTFontFamilyNameAttribute;
    /// The attribute of a descriptor that is a dictionary of traits.
    traits_attribute = kCTFontTraitsAttribute;
    /// The trait that is a [`CTFontSymbolicTraits`].
    symbolic_trait = kCTFontSymbolicTrait;
    /// The trait that is the weight, from -1 to 1.
    weight_trait = kCTFontWeightTrait;
    /// The trait that is the width, from -1 to 1.
    width_trait = kCTFontWidthTrait;
    /// The attribute of a descriptor that is an array of the descriptors whose fonts have what this one lacks.
    cascade_list_attribute = kCTFontCascadeListAttribute;
    /// The attribute of a descriptor that is a dictionary of places on the font's axes.
    variation_attribute = kCTFontVariationAttribute;
    /// The number of an axis: its tag.
    axis_identifier = kCTFontVariationAxisIdentifierKey;
    /// The least place on an axis.
    axis_minimum = kCTFontVariationAxisMinimumValueKey;
    /// The greatest place on an axis.
    axis_maximum = kCTFontVariationAxisMaximumValueKey;
}

/// The axis of the weight, which a font counts as CSS does.
const WEIGHT_AXIS: i32 = i32::from_be_bytes(*b"wght");

impl CTFont {
    /// The font named `name`, or the system's own choice when it has none.
    pub fn with_name(name: &CFString, size: CGFloat) -> Retained<CTFont> {
        // SAFETY: the name is live, and no matrix is the identity. The answer is owned.
        unsafe { Retained::from_owned(CTFontCreateWithName(name, size, null())) }.expect("a font is always found")
    }

    /// The font that `descriptor` is nearest to.
    pub fn with_descriptor(descriptor: &CTFontDescriptor, size: CGFloat) -> Retained<CTFont> {
        // SAFETY: as for `with_name`.
        unsafe { Retained::from_owned(CTFontCreateWithFontDescriptor(descriptor, size, null())) }
            .expect("a font is always found")
    }

    /// The same font at another size.
    pub fn resized(&self, size: CGFloat) -> Retained<CTFont> {
        // SAFETY: the font is live, and no attributes change nothing. The answer is owned.
        unsafe { Retained::from_owned(CTFontCreateCopyWithAttributes(self, size, null(), null())) }
            .expect("a font has every size")
    }

    /// The same font with other `attributes`, at another size.
    pub fn with_attributes(&self, size: CGFloat, attributes: &CFDictionary) -> Retained<CTFont> {
        let attributes = CTFontDescriptor::with_attributes(attributes);
        // SAFETY: the font and the descriptor are live. The answer is owned.
        unsafe { Retained::from_owned(CTFontCreateCopyWithAttributes(self, size, null(), &*attributes)) }
            .expect("a font has every size")
    }

    /// The least and the greatest weight of a font whose weight varies.
    pub fn weights(&self) -> Option<(CGFloat, CGFloat)> {
        // SAFETY: the font is live. The answer is owned, or null for a font without axes.
        let axes = unsafe { Retained::from_owned(CTFontCopyVariationAxes(self)) }?;
        // SAFETY: the array holds a dictionary for each axis, whose values are objects of Core Foundation.
        let number = |axis: &CFDictionary, key: &CFString| unsafe { axis.get(key) }?.as_number();
        (0..axes.len())
            // SAFETY: as above.
            .map(|i| unsafe { axes.get::<CFDictionary>(i) })
            .find(|axis| number(axis, axis_identifier()) == Some(WEIGHT_AXIS.into()))
            .and_then(|axis| Some((number(axis, axis_minimum())?, number(axis, axis_maximum())?)))
    }

    /// The same font at `weight` on its axis.
    pub fn at_weight(&self, size: CGFloat, weight: i32) -> Retained<CTFont> {
        let place = CFDictionary::pair(&CFNumber::from_i32(WEIGHT_AXIS), &CFNumber::from_i32(weight));
        self.with_attributes(size, &CFDictionary::pair(variation_attribute(), &place))
    }

    /// The font of the same family with exactly `traits` among the traits in
    /// `traits`. `None` when the family has none.
    pub fn with_traits(&self, size: CGFloat, traits: CTFontSymbolicTraits) -> Option<Retained<CTFont>> {
        // SAFETY: the font is live. The answer is owned.
        unsafe { Retained::from_owned(CTFontCreateCopyWithSymbolicTraits(self, size, null(), traits, traits)) }
    }

    pub fn postscript_name(&self) -> Retained<CFString> {
        // SAFETY: the font is live. The answer is owned.
        unsafe { Retained::from_owned(CTFontCopyPostScriptName(self)) }.expect("a font has a name")
    }

    pub fn family_name(&self) -> Retained<CFString> {
        // SAFETY: the font is live. The answer is owned.
        unsafe { Retained::from_owned(CTFontCopyFamilyName(self)) }.expect("a font has a family")
    }

    pub fn full_name(&self) -> Retained<CFString> {
        // SAFETY: the font is live. The answer is owned.
        unsafe { Retained::from_owned(CTFontCopyFullName(self)) }.expect("a font has a name")
    }

    pub fn symbolic_traits(&self) -> CTFontSymbolicTraits {
        // SAFETY: the font is live.
        unsafe { CTFontGetSymbolicTraits(self) }
    }

    /// The bytes of the font's table `tag`, such as `*b"GSUB"`, if it has one.
    pub fn table(&self, tag: [u8; 4]) -> Option<Retained<CFData>> {
        // SAFETY: the font is live, and 0 is kCTFontTableOptionNoOptions. The answer is
        // owned, and a copy that nothing changes.
        unsafe { Retained::from_owned(CTFontCopyTable(self, u32::from_be_bytes(tag), 0)) }
    }

    /// The tags of the font's tables.
    pub fn table_tags(&self) -> Vec<[u8; 4]> {
        // SAFETY: the font is live, and 0 is kCTFontTableOptionNoOptions. The answer is owned.
        let Some(tags) = (unsafe { Retained::from_owned(CTFontCopyAvailableTables(self, 0)) }) else {
            return Vec::new();
        };
        (0..tags.len()).map(|i| (tags.number_at(i) as u32).to_be_bytes()).collect()
    }

    /// Writes the glyph of each UTF-16 unit of `characters` to `glyphs`, 0 where
    /// the font has none, and says whether it has every one. The second unit of a
    /// pair gets 0.
    pub fn glyphs_for(&self, characters: &[u16], glyphs: &mut [u16]) -> bool {
        assert_eq!(characters.len(), glyphs.len(), "a glyph for each unit");
        // SAFETY: the font is live, and both buffers hold `characters.len()` units, as asserted above.
        unsafe {
            CTFontGetGlyphsForCharacters(self, characters.as_ptr(), glyphs.as_mut_ptr(), characters.len() as CFIndex)
        }
    }

    /// How far the font goes above the baseline.
    pub fn ascent(&self) -> CGFloat {
        // SAFETY: the font is live.
        unsafe { CTFontGetAscent(self) }
    }

    /// How far the font goes below the baseline.
    pub fn descent(&self) -> CGFloat {
        // SAFETY: the font is live.
        unsafe { CTFontGetDescent(self) }
    }

    /// The box around the ink of `glyph`.
    pub fn glyph_bounds(&self, glyph: u16) -> CGRect {
        let mut bounds = CGRect::default();
        // SAFETY: there is one glyph and room for one box.
        unsafe { CTFontGetBoundingRectsForGlyphs(self, CTFontOrientation::Default, &glyph, &mut bounds, 1) };
        bounds
    }

    /// How far `glyph` moves the next one.
    pub fn advance(&self, glyph: u16) -> CGFloat {
        // SAFETY: there is one glyph, and the sum alone is asked for.
        unsafe { CTFontGetAdvancesForGlyphs(self, CTFontOrientation::Default, &glyph, null_mut(), 1) }
    }

    /// Draws `glyph` with its origin at `at`.
    pub fn draw_glyph(&self, glyph: u16, at: CGPoint, context: &CGContext) {
        // SAFETY: there is one glyph and one place.
        unsafe { CTFontDrawGlyphs(self, &glyph, &at, 1, context) };
    }
}

impl CTFontDescriptor {
    /// A descriptor that asks for `attributes`.
    pub fn with_attributes(attributes: &CFDictionary) -> Retained<CTFontDescriptor> {
        // SAFETY: the attributes are live. The answer is owned.
        unsafe { Retained::from_owned(CTFontDescriptorCreateWithAttributes(attributes)) }
            .expect("no memory for a descriptor")
    }

    /// The descriptors of the fonts in the file whose bytes `data` has: none when it is no font.
    pub fn in_file(data: &CFData) -> Vec<Retained<CTFontDescriptor>> {
        // SAFETY: the data is live. The answer is owned.
        let fonts = unsafe { Retained::from_owned(CTFontManagerCreateFontDescriptorsFromData(data)) };
        // SAFETY: the array holds descriptors.
        fonts.map_or_else(Vec::new, |fonts| (0..fonts.len()).map(|i| Retained::from(unsafe { fonts.get(i) })).collect())
    }

    /// The descriptors of every font that this one fits, in an array of
    /// [`CTFontDescriptor`]s.
    pub fn matching(&self) -> Option<Retained<CFArray>> {
        // SAFETY: the descriptor is live, and no attribute is mandatory. The answer is owned.
        unsafe { Retained::from_owned(CTFontDescriptorCreateMatchingFontDescriptors(self, null())) }
    }

    /// The attribute `name` of the font.
    pub fn attribute(&self, name: &CFString) -> Option<Retained<CFType>> {
        // SAFETY: both are live. The answer is owned.
        unsafe { Retained::from_owned(CTFontDescriptorCopyAttribute(self, name)) }
    }

    /// The traits of the font, a dictionary of numbers.
    pub fn traits(&self) -> Option<Retained<CFDictionary>> {
        // SAFETY: the value of this attribute is a dictionary, as `CTFontDescriptor.h` says.
        self.attribute(traits_attribute()).map(|traits| unsafe { traits.cast() })
    }
}

impl CTLine {
    /// `string` shaped as one line.
    pub fn new(string: &CFAttributedString) -> Retained<CTLine> {
        // SAFETY: the string is live. The answer is owned.
        unsafe { Retained::from_owned(CTLineCreateWithAttributedString(string)) }.expect("no memory for a line")
    }

    /// The runs of the line, from left to right.
    pub fn runs(&self) -> impl Iterator<Item = &CTRun> {
        // SAFETY: the line is live, and its array holds runs and lives as long as the line.
        let runs = unsafe { &*CTLineGetGlyphRuns(self) };
        // SAFETY: as above.
        (0..runs.len()).map(|index| unsafe { runs.get::<CTRun>(index) })
    }

    /// The width of the line.
    pub fn width(&self) -> CGFloat {
        // SAFETY: the line is live, and no measure other than the width is asked for.
        unsafe { CTLineGetTypographicBounds(self, null_mut(), null_mut(), null_mut()) }
    }
}

impl CTRun {
    /// The number of glyphs.
    pub fn len(&self) -> usize {
        // SAFETY: the run is live.
        unsafe { CTRunGetGlyphCount(self) as usize }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The font the run is drawn with: the one asked for, or one that has the
    /// characters that it lacks.
    pub fn font(&self) -> Option<&CTFont> {
        // SAFETY: the run is live, and its dictionary and the font in it live as long as
        // the run. The value of the font attribute is a font.
        unsafe { (*CTRunGetAttributes(self)).get(font_attribute()).map(|font| &*std::ptr::from_ref(font).cast()) }
    }

    /// Writes the glyphs from `start` on, where each stands, and the UTF-16
    /// index of the text that each is made from. The three buffers have one
    /// length, and the run has as many glyphs from `start`.
    pub fn read(&self, start: usize, glyphs: &mut [u16], positions: &mut [CGPoint], indices: &mut [CFIndex]) {
        let count = glyphs.len();
        assert!(positions.len() == count && indices.len() == count, "the buffers have one length");
        assert!(count > 0 && start + count <= self.len(), "the glyphs are in the run");
        let range = CFRange { location: start as CFIndex, length: count as CFIndex };
        // SAFETY: the range is inside the run and is not empty, which would mean all of it,
        // and each buffer has room for it.
        unsafe {
            CTRunGetGlyphs(self, range, glyphs.as_mut_ptr());
            CTRunGetPositions(self, range, positions.as_mut_ptr());
            CTRunGetStringIndices(self, range, indices.as_mut_ptr());
        }
    }

    /// Writes the advance of each glyph from `start` on, as the line added them
    /// up, to `advances`. The run has as many glyphs from `start`.
    pub fn read_advances(&self, start: usize, advances: &mut [CGSize]) {
        let count = advances.len();
        assert!(count > 0 && start + count <= self.len(), "the glyphs are in the run");
        let range = CFRange { location: start as CFIndex, length: count as CFIndex };
        // SAFETY: the range is inside the run and is not empty, and the buffer has room for it.
        unsafe { CTRunGetAdvances(self, range, advances.as_mut_ptr()) };
    }
}
