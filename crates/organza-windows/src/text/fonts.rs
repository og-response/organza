//! The faces that text is set in: the family that a spec names, the face of it nearest in weight, and the face that
//! has a character which another one lacks.
//!
//! - A family is looked for among the app's fonts first, then among the system's. It is found by the name that covers
//!   its weights and styles, such as `Segoe UI`, or else by another name of its fonts: the typographic family
//!   (`Segoe UI Variable`), the family of four styles (`Arial Black`), the full name.
//! - Only the families by weight and style are held. A name of another kind is found in the set of fonts they are
//!   made from, which costs nothing until one is asked for.
//! - A variable font is set to the very weight asked for, or to the end of its axis.
//! - The system says which font has a character that the one in use lacks. For a character with the mark of an emoji
//!   it starts from the font of emoji, or it would give a keycap the plain digit of the font of the text.
//! - A bold or a slant that the system would make up for a font without one is not used: the font is drawn as it is.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::ptr;

use crate::sys::com::{Com, IUnknown, IUnknownVtable, Object};
use crate::sys::dwrite::{
    self, AxisRange, AxisValue, FontProperty, IDWriteFactory2, IDWriteFactory5, IDWriteFactory6, IDWriteFont,
    IDWriteFontCollection, IDWriteFontCollection1, IDWriteFontCollection2, IDWriteFontFace, IDWriteFontFace5,
    IDWriteFontFallback, IDWriteFontFallback1, IDWriteFontFamily, IDWriteFontSet, IDWriteInMemoryFontFileLoader,
    IDWriteTextAnalysisSource, tag, value,
};

/// The family of the system's own text, and that of its emoji, each with a zero at the end.
static UI_FAMILY: [u16; 9] = wide_name("Segoe UI");
static EMOJI_FAMILY: [u16; 15] = wide_name("Segoe UI Emoji");

/// A name of ASCII letters in UTF-16, with a zero at the end.
const fn wide_name<const N: usize>(name: &str) -> [u16; N] {
    assert!(name.is_ascii() && name.len() + 1 == N);
    let mut wide = [0; N];
    let mut at = 0;
    while at < name.len() {
        wide[at] = name.as_bytes()[at] as u16;
        at += 1;
    }
    wide
}

/// The names of a font other than that of its weights and styles, in the order they are tried, each with the model
/// that puts all fonts of the name in one family.
const OTHER_NAMES: [(i32, i32); 3] = [
    (value::FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME, value::FONT_FAMILY_MODEL_TYPOGRAPHIC),
    (value::FONT_PROPERTY_ID_WIN32_FAMILY_NAME, value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE),
    (value::FONT_PROPERTY_ID_FULL_NAME, value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE),
];

/// `text` as the system reads it: UTF-16 with a zero at the end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The fonts a text may use.
pub(super) struct Fonts {
    pub factory: Com<IDWriteFactory6>,
    app: Option<Families>,
    system: Option<Families>,
    fallback: OnceCell<Option<Com<IDWriteFontFallback1>>>,
    /// Opens the app's fonts, for as long as they may be read.
    _loader: Option<Loader>,
}

impl Fonts {
    /// The fonts whose files are `files`, over those of the system if `system` says so. Bytes that are not a font
    /// are skipped.
    pub fn new(files: Vec<Cow<'static, [u8]>>, system: bool) -> Fonts {
        let factory = dwrite::factory().expect("DirectWrite of Windows 10 1803 or later");
        let loader = if files.is_empty() { None } else { Loader::new(&factory) };
        let app = loader.as_ref().and_then(|loader| loader.families(files));
        let system = system.then(|| Families::of_system(&factory)).flatten();
        Fonts { factory, app, system, fallback: OnceCell::new(), _loader: loader }
    }

    /// The collections of the app and of the system, in the order they are searched.
    fn sources(&self) -> impl Iterator<Item = &Families> {
        self.app.iter().chain(&self.system)
    }

    /// The face for a family, a weight and a style: of the family `name` if there is one, or else of the system's own
    /// text, or else of any family, one without serifs if its name says so. `None` when there is no font at all.
    pub fn face(&self, name: Option<&str>, weight: u16, italic: bool) -> Option<Com<IDWriteFontFace5>> {
        let named = |name: &[u16]| self.sources().find_map(|families| families.family(name));
        let family = name
            .and_then(|name| named(&wide(name)))
            .or_else(|| named(&UI_FAMILY))
            .or_else(|| self.sources().find_map(|f| f.families().find(|f| family_name(f).contains("Sans"))))
            .or_else(|| self.sources().find_map(|f| f.families().next()))?;
        face_in(&family, weight, italic)
    }

    /// The font that the system draws the characters of `source` from `at` with, up to `end`, and how many UTF-16
    /// units it has the characters of. With `emoji` they are looked for among the emoji first, and without it among
    /// them last: the system does not know every one that its font has. `None` for the font when no font of the system
    /// has them.
    pub fn fallback(
        &self,
        source: &Com<IDWriteTextAnalysisSource>,
        at: u32,
        end: u32,
        style: (u16, bool),
        emoji: bool,
    ) -> (u32, Option<Com<IDWriteFontFace5>>) {
        if emoji {
            return self.look_in(&EMOJI_FAMILY, source, at, end, style);
        }
        match self.look_in(&UI_FAMILY, source, at, end, style) {
            (length, None) => self.look_in(&EMOJI_FAMILY, source, at, at + length, style),
            found => found,
        }
    }

    /// As [`Fonts::fallback`], for one `family`, which ends with a zero and is looked at before all others.
    fn look_in(
        &self,
        family: &[u16],
        source: &Com<IDWriteTextAnalysisSource>,
        at: u32,
        end: u32,
        (weight, italic): (u16, bool),
    ) -> (u32, Option<Com<IDWriteFontFace5>>) {
        let nothing = (end - at, None);
        let Some(system) = &self.system else { return nothing };
        let Some(fallback) = self.fallback.get_or_init(|| self.system_fallback()) else { return nothing };
        let axes = [
            AxisValue { axis: tag(*b"wght"), value: f32::from(weight) },
            AxisValue { axis: tag(*b"ital"), value: f32::from(u8::from(italic)) },
        ];
        let (mut length, mut scale, mut face) = (0, 1., ptr::null_mut());
        // SAFETY: the source and the collection are alive, the source holds a text at least `end` units long, the
        // family ends with a zero, and the call writes a length, a scale and an owned face or null.
        let (answer, face) = unsafe {
            let answer = fallback.MapCharacters(
                source.as_ptr(),
                at,
                end - at,
                // The family is not looked for without a collection.
                system.collection.as_ptr().cast(),
                family.as_ptr(),
                axes.as_ptr(),
                axes.len() as u32,
                &mut length,
                &mut scale,
                &mut face,
            );
            (answer, Com::from_raw(face))
        };
        if answer.ok("MapCharacters").is_err() || length == 0 {
            return nothing;
        }
        (length.min(end - at), face.map(unsimulated))
    }

    fn system_fallback(&self) -> Option<Com<IDWriteFontFallback1>> {
        let factory: &IDWriteFactory2 = &self.factory;
        // SAFETY: the call writes an owned object.
        let fallback: Com<IDWriteFontFallback> =
            unsafe { Com::made("GetSystemFontFallback", |out| factory.GetSystemFontFallback(out)) }.ok()?;
        fallback.cast().ok()
    }

    /// The first font of the app with every character of `text`, those that show nothing left out by the caller.
    pub fn app_face_with(&self, text: &[u32], weight: u16, italic: bool) -> Option<Com<IDWriteFontFace5>> {
        self.app.iter().flat_map(Families::families).find_map(|family| {
            let face = face_in(&family, weight, italic)?;
            // SAFETY: the call takes any number.
            text.iter().all(|&c| unsafe { face.HasCharacter(c) } != 0).then_some(face)
        })
    }

    /// Whether the system was asked for the font of a character.
    #[cfg(test)]
    pub fn has_asked(&self) -> bool {
        self.fallback.get().is_some()
    }

    /// Every font that is installed, as its file has it.
    #[cfg(test)]
    pub fn every_face(&self) -> Vec<Com<IDWriteFontFace5>> {
        let fonts = |family: Com<IDWriteFontFamily>| {
            // SAFETY: the count is the family's own, and the call writes an owned font.
            let get = move |i| unsafe { Com::made("GetFont", |out| family.GetFont(i, out)) }.ok();
            // SAFETY: the call takes nothing.
            (0..1000).map_while(get).filter(|font| unsafe { font.GetSimulations() } == value::FONT_SIMULATIONS_NONE)
        };
        let face = |font: Com<IDWriteFont>| {
            // SAFETY: the call writes an owned face.
            unsafe { Com::made("CreateFontFace", |out| font.CreateFontFace(out)) }.ok()?.cast().ok()
        };
        self.system.iter().flat_map(Families::families).flat_map(fonts).filter_map(face).collect()
    }
}

/// Opens the font files that the app has in memory. The process shares its factory, so the loader is made known to it
/// for as long as the text lives.
struct Loader {
    factory: Com<IDWriteFactory6>,
    loader: Com<IDWriteInMemoryFontFileLoader>,
}

/// The object that owns the bytes of a font file, which the system reads them through.
type Bytes = Object<IUnknown, Cow<'static, [u8]>>;

static BYTES: IUnknownVtable = Bytes::UNKNOWN;

impl Loader {
    fn new(factory: &Com<IDWriteFactory6>) -> Option<Loader> {
        let maker: &IDWriteFactory5 = factory;
        // SAFETY: the first call writes an owned loader, and the second takes it, alive.
        unsafe {
            let loader =
                Com::made("CreateInMemoryFontFileLoader", |out| maker.CreateInMemoryFontFileLoader(out)).ok()?;
            factory.RegisterFontFileLoader(loader.as_ptr().cast()).ok("RegisterFontFileLoader").ok()?;
            Some(Loader { factory: factory.clone(), loader })
        }
    }

    /// The families of the fonts in `files`.
    fn families(&self, files: Vec<Cow<'static, [u8]>>) -> Option<Families> {
        let maker: &IDWriteFactory5 = &self.factory;
        // SAFETY: each call writes an owned object. The bytes of a file do not move while its owner lives, which the
        // file keeps for as long as it may be read, and the table of the owner is that of its type.
        let set = unsafe {
            let builder = Com::made("CreateFontSetBuilder", |out| maker.CreateFontSetBuilder(out)).ok()?;
            for bytes in files {
                let (data, size) = (bytes.as_ptr().cast(), u32::try_from(bytes.len()).unwrap_or(0));
                let borrowed = matches!(bytes, Cow::Borrowed(_));
                let owner = Bytes::make(&BYTES, bytes);
                let data = if borrowed { data } else { Bytes::state(owner.as_ptr()).as_ptr().cast() };
                let file = Com::made("CreateInMemoryFontFileReference", |out| {
                    let factory = self.factory.as_ptr().cast();
                    self.loader.CreateInMemoryFontFileReference(factory, data, size, owner.as_ptr(), out)
                });
                // A file that is no font is skipped.
                let _ = file.and_then(|file| builder.AddFontFile(file.as_ptr()).ok("AddFontFile"));
            }
            Com::made("CreateFontSet", |out| builder.CreateFontSet(out)).ok()?
        };
        // SAFETY: the call takes nothing.
        let count = unsafe { set.GetFontCount() };
        if count == 0 {
            return None;
        }
        Families::of_set(&self.factory, &set, value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE)
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        // SAFETY: the loader was registered with this factory. Faces that are still alive have opened their files.
        let _ = unsafe { self.factory.UnregisterFontFileLoader(self.loader.as_ptr().cast()) };
    }
}

/// Fonts by family.
struct Families {
    factory: Com<IDWriteFactory6>,
    collection: Com<IDWriteFontCollection2>,
}

impl Families {
    /// The installed fonts, by weight and style.
    fn of_system(factory: &Com<IDWriteFactory6>) -> Option<Families> {
        let model = value::FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE;
        // SAFETY: the call writes an owned collection.
        let collection =
            unsafe { Com::made("GetSystemFontCollection", |out| factory.GetSystemFontCollection(0, model, out)) };
        Some(Families { factory: factory.clone(), collection: collection.ok()? })
    }

    fn of_set(factory: &Com<IDWriteFactory6>, set: &Com<IDWriteFontSet>, model: i32) -> Option<Families> {
        // SAFETY: the set is alive, and the call writes an owned collection.
        let collection = unsafe {
            Com::made("CreateFontCollectionFromFontSet", |out| {
                factory.CreateFontCollectionFromFontSet(set.as_ptr(), model, out)
            })
        };
        Some(Families { factory: factory.clone(), collection: collection.ok()? })
    }

    fn collection(&self) -> &IDWriteFontCollection {
        &self.collection
    }

    /// Every family.
    fn families(&self) -> impl Iterator<Item = Com<IDWriteFontFamily>> + '_ {
        let collection = self.collection();
        // SAFETY: the count is the collection's own, and the call writes an owned family.
        let count = unsafe { collection.GetFontFamilyCount() };
        (0..count).filter_map(|i| {
            // SAFETY: as above.
            unsafe { Com::made("GetFontFamily", |out| collection.GetFontFamily(i, out)) }.ok()
        })
    }

    /// The family `name`, which ends with a zero, by any of the names a font has. Case does not matter.
    fn family(&self, name: &[u16]) -> Option<Com<IDWriteFontFamily>> {
        let (mut index, mut exists) = (0, 0);
        // SAFETY: the name ends with a zero, and the call writes an index that the second takes if there is one.
        unsafe {
            let collection = self.collection();
            let found = collection.FindFamilyName(name.as_ptr(), &mut index, &mut exists).ok("FindFamilyName");
            if found.is_ok() && exists != 0 {
                return Com::made("GetFontFamily", |out| collection.GetFontFamily(index, out)).ok();
            }
        }
        OTHER_NAMES.iter().find_map(|&(id, model)| self.with_property(id, model, name))
    }

    /// The family, by `model`, of the fonts whose property `id` is `name`.
    fn with_property(&self, id: i32, model: i32, name: &[u16]) -> Option<Com<IDWriteFontFamily>> {
        let property = FontProperty { id, value: name.as_ptr(), locale: ptr::null() };
        // SAFETY: the calls write owned sets, and the property and its name live through the second.
        let set = unsafe {
            let collection: &IDWriteFontCollection1 = &self.collection;
            let all = Com::made("GetFontSet", |out| collection.GetFontSet(out)).ok()?;
            Com::made("GetMatchingFonts", |out| all.GetMatchingFontsByProperties(&property, 1, out)).ok()?
        };
        // SAFETY: the call takes nothing.
        if unsafe { set.GetFontCount() } == 0 {
            return None;
        }
        Families::of_set(&self.factory, &set, model)?.families().next()
    }
}

/// A name of the family, in English if it has one.
fn family_name(family: &IDWriteFontFamily) -> String {
    let (mut index, mut exists, mut name) = (0, 0, [0; 128]);
    // SAFETY: the calls write an owned list of names, the place of one, and at most as many units as the array has.
    let answer = unsafe {
        let Ok(names) = Com::made("GetFamilyNames", |out| family.GetFamilyNames(out)) else { return String::new() };
        let found = names.FindLocaleName(wide("en-us").as_ptr(), &mut index, &mut exists).ok("FindLocaleName");
        let index = if found.is_ok() && exists != 0 { index } else { 0 };
        names.GetString(index, name.as_mut_ptr(), name.len() as u32).ok("GetString")
    };
    let end = name.iter().position(|&unit| unit == 0).unwrap_or(0);
    if answer.is_ok() { String::from_utf16_lossy(&name[..end]) } else { String::new() }
}

/// The font of `family` nearest to what is asked for: first by its width, then by its style, then by its weight.
/// Between two weights at the same distance it is the lighter one up to 500, and the bolder one above. A font that the
/// system would make bold or slanted by itself does not count.
fn nearest(family: &IDWriteFontFamily, weight: u16, italic: bool) -> Option<Com<IDWriteFont>> {
    let weight = i32::from(weight);
    let rank = |font: &IDWriteFont| {
        // SAFETY: the calls take nothing.
        let (own, stretch, style) = unsafe { (font.GetWeight(), font.GetStretch(), font.GetStyle()) };
        let style = match style {
            value::FONT_STYLE_NORMAL => 2 * i32::from(italic),
            value::FONT_STYLE_ITALIC => 2 * i32::from(!italic),
            _ => 1,
        };
        let tie = if weight <= 500 { own } else { -own };
        ((stretch - value::FONT_STRETCH_NORMAL).abs(), style, (own - weight).abs(), tie)
    };
    // SAFETY: the count is the family's own, and the call writes an owned font.
    let fonts =
        unsafe { (0..family.GetFontCount()).filter_map(|i| Com::made("GetFont", |out| family.GetFont(i, out)).ok()) };
    // SAFETY: the call takes nothing.
    let own = |font: &Com<IDWriteFont>| unsafe { font.GetSimulations() } == value::FONT_SIMULATIONS_NONE;
    fonts.filter(own).min_by_key(|font| rank(font))
}

/// The face of `family` for a weight and a style.
fn face_in(family: &IDWriteFontFamily, weight: u16, italic: bool) -> Option<Com<IDWriteFontFace5>> {
    let font = nearest(family, weight, italic)?;
    face_of(&font, weight, italic)
}

/// The face of `font`, at `weight` if it is variable.
fn face_of(font: &IDWriteFont, weight: u16, italic: bool) -> Option<Com<IDWriteFontFace5>> {
    // SAFETY: the call writes an owned face.
    let face: Com<IDWriteFontFace> = unsafe { Com::made("CreateFontFace", |out| font.CreateFontFace(out)) }.ok()?;
    let face: Com<IDWriteFontFace5> = face.cast().ok()?;
    // SAFETY: the call takes nothing.
    let upright = unsafe { font.GetStyle() } == value::FONT_STYLE_NORMAL;
    let set = with_axes(&face, |axis, range| match &axis.to_le_bytes() {
        b"wght" => Some(f32::from(weight).clamp(range.min, range.max)),
        // An upright font whose slant is an axis.
        b"ital" | b"slnt" if italic && upright => {
            // The slant is an angle to the left, so the most of it is its least value.
            Some(if axis == tag(*b"ital") { range.max } else { range.min })
        }
        _ => None,
    });
    Some(set.unwrap_or(face))
}

/// The font of `face`, as its file has it, at the places on its axes that `place` gives, and at its own place on the
/// other axes. `None` when that is the face itself, or when the font has no axes.
fn with_axes(face: &IDWriteFontFace5, place: impl Fn(u32, AxisRange) -> Option<f32>) -> Option<Com<IDWriteFontFace5>> {
    // SAFETY: the calls take nothing.
    if unsafe { face.HasVariations() } == 0 {
        return None;
    }
    // SAFETY: the calls write an owned resource, and as many values and ranges as the lists are long.
    let (resource, mut values, ranges) = unsafe {
        let resource = Com::made("GetFontResource", |out| face.GetFontResource(out)).ok()?;
        let mut values = vec![AxisValue::default(); face.GetFontAxisValueCount() as usize];
        face.GetFontAxisValues(values.as_mut_ptr(), values.len() as u32).ok("GetFontAxisValues").ok()?;
        let mut ranges = vec![AxisRange::default(); resource.GetFontAxisCount() as usize];
        resource.GetFontAxisRanges(ranges.as_mut_ptr(), ranges.len() as u32).ok("GetFontAxisRanges").ok()?;
        (resource, values, ranges)
    };
    let mut moved = false;
    for value in &mut values {
        let range = ranges.iter().find(|range| range.axis == value.axis && range.min < range.max);
        if let Some(to) = range.and_then(|&range| place(value.axis, range)) {
            moved |= value.value != to;
            value.value = to;
        }
    }
    moved.then(|| at_axes(&resource, &values)).flatten()
}

/// The font of `resource` at `values`, as its file has it.
fn at_axes(resource: &dwrite::IDWriteFontResource, values: &[AxisValue]) -> Option<Com<IDWriteFontFace5>> {
    // SAFETY: the values live through the call, which writes an owned face.
    unsafe {
        Com::made("CreateFontFace", |out| {
            resource.CreateFontFace(value::FONT_SIMULATIONS_NONE, values.as_ptr(), values.len() as u32, out)
        })
    }
    .ok()
}

/// `face` without the bold and the slant that the system made up for it.
fn unsimulated(face: Com<IDWriteFontFace5>) -> Com<IDWriteFontFace5> {
    // SAFETY: the call takes nothing.
    if unsafe { face.GetSimulations() } == value::FONT_SIMULATIONS_NONE {
        return face;
    }
    // SAFETY: the calls write an owned resource, and as many values as the list is long.
    let plain = unsafe {
        let mut values = vec![AxisValue::default(); face.GetFontAxisValueCount() as usize];
        let read = face.GetFontAxisValues(values.as_mut_ptr(), values.len() as u32).ok("GetFontAxisValues");
        Com::made("GetFontResource", |out| face.GetFontResource(out))
            .ok()
            .filter(|_| read.is_ok())
            .and_then(|resource| at_axes(&resource, &values))
    };
    plain.unwrap_or(face)
}
