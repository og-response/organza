//! The part of HarfBuzz that shapes text: files, faces, fonts and buffers, each
//! owned by a type that gives it back.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::rc::Rc;
use std::sync::OnceLock;

use super::library::{Library, table};

/// The library as the system names it.
const LIBRARY: &CStr = if cfg!(windows) { c"libharfbuzz-0.dll" } else { c"libharfbuzz.so.0" };

/// An object of the library, of any kind.
type Object = *mut c_void;

/// `hb_destroy_func_t`: called with the data of the caller when it is not needed any more.
type Destroy = unsafe extern "C" fn(*mut c_void);

/// `HB_MEMORY_MODE_READONLY`: the bytes are not copied and not written.
const READONLY: c_int = 1;

/// `hb_direction_t`.
const LEFT_TO_RIGHT: c_int = 4;
const RIGHT_TO_LEFT: c_int = 5;

/// A tag of OpenType: four letters, the first one highest.
pub const fn tag(name: [u8; 4]) -> u32 {
    u32::from_be_bytes(name)
}

/// `hb_feature_t`: a feature of OpenType, what it is set to, and for which characters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    name: u32,
    value: u32,
    start: c_uint,
    end: c_uint,
}

impl Feature {
    /// The feature `name` for all of a text, on or off.
    pub const fn new(name: [u8; 4], on: bool) -> Feature {
        Feature { name: tag(name), value: on as u32, start: 0, end: c_uint::MAX }
    }
}

/// `hb_variation_t`: a place on an axis of a font.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variation {
    /// The tag of the axis.
    pub axis: u32,
    /// The place on it.
    pub value: f32,
}

/// `hb_glyph_info_t`: a glyph, and what it is made from.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Info {
    /// Its number in the font.
    pub glyph: u32,
    mask: u32,
    /// The first unit of the characters it is made from.
    pub cluster: u32,
    own: [u32; 2],
}

/// `hb_glyph_position_t`: where a glyph is, y up.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Position {
    /// How far the next glyph is.
    pub x_advance: i32,
    y_advance: i32,
    /// How far this one is drawn from its place.
    pub x_offset: i32,
    /// How far it is drawn above it.
    pub y_offset: i32,
    own: u32,
}

/// `hb_font_extents_t`: the height of a line.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Extents {
    ascender: i32,
    descender: i32,
    line_gap: i32,
    reserved: [i32; 9],
}

table! {
    /// The functions of the library.
    pub Functions {
        blob_create = c"hb_blob_create": fn(*const c_char, c_uint, c_int, *mut c_void, Option<Destroy>) -> Object;
        blob_from_file = c"hb_blob_create_from_file": fn(*const c_char) -> Object;
        blob_data = c"hb_blob_get_data": fn(Object, *mut c_uint) -> *const c_char;
        blob_destroy = c"hb_blob_destroy": fn(Object);
        face_count = c"hb_face_count": fn(Object) -> c_uint;
        face_create = c"hb_face_create": fn(Object, c_uint) -> Object;
        face_table = c"hb_face_reference_table": fn(Object, u32) -> Object;
        face_units = c"hb_face_get_upem": fn(Object) -> c_uint;
        face_glyphs = c"hb_face_get_glyph_count": fn(Object) -> c_uint;
        face_destroy = c"hb_face_destroy": fn(Object);
        font_create = c"hb_font_create": fn(Object) -> Object;
        font_functions = c"hb_ot_font_set_funcs": fn(Object);
        font_scale = c"hb_font_set_scale": fn(Object, c_int, c_int);
        font_axes = c"hb_font_set_variations": fn(Object, *const Variation, c_uint);
        font_glyph = c"hb_font_get_nominal_glyph": fn(Object, u32, *mut u32) -> c_int;
        font_advance = c"hb_font_get_glyph_h_advance": fn(Object, u32) -> i32;
        font_extents = c"hb_font_get_h_extents": fn(Object, *mut Extents) -> c_int;
        font_destroy = c"hb_font_destroy": fn(Object);
        buffer_create = c"hb_buffer_create": fn() -> Object;
        buffer_clear = c"hb_buffer_clear_contents": fn(Object);
        buffer_add = c"hb_buffer_add_utf16": fn(Object, *const u16, c_int, c_uint, c_int);
        buffer_direction = c"hb_buffer_set_direction": fn(Object, c_int);
        buffer_script = c"hb_buffer_set_script": fn(Object, u32);
        buffer_infos = c"hb_buffer_get_glyph_infos": fn(Object, *mut c_uint) -> *const Info;
        buffer_positions = c"hb_buffer_get_glyph_positions": fn(Object, *mut c_uint) -> *const Position;
        buffer_whole = c"hb_buffer_allocation_successful": fn(Object) -> c_int;
        buffer_destroy = c"hb_buffer_destroy": fn(Object);
        shape = c"hb_shape": fn(Object, Object, *const Feature, c_uint);
        unicode = c"hb_unicode_funcs_get_default": fn() -> Object;
        script = c"hb_unicode_script": fn(Object, u32) -> u32;
    }
}

/// The library, loaded at the first call. `None` when this system has none, or one that is too old.
pub fn library() -> Option<&'static Functions> {
    static FOUND: OnceLock<Option<Functions>> = OnceLock::new();
    let load = || Library::open(LIBRARY).and_then(|library| Functions::load(|name| library.find(name)).ok());
    FOUND.get_or_init(load).as_ref()
}

/// The script of the character `code`, as a tag of ISO 15924.
pub fn script(functions: &Functions, code: u32) -> u32 {
    // SAFETY: the functions of Unicode are the library's own, and stay. The call takes any number.
    unsafe { (functions.script)((functions.unicode)(), code) }
}

/// Bytes that the library holds: a file, or a table of a font.
pub struct Blob {
    functions: &'static Functions,
    blob: Object,
}

impl Blob {
    /// The file at `path`, which is read as it is needed.
    pub fn open(functions: &'static Functions, path: &CStr) -> Blob {
        // SAFETY: the path ends with a zero. The call gives an owned blob, an empty one when there is no file.
        Blob { functions, blob: unsafe { (functions.blob_from_file)(path.as_ptr()) } }
    }

    /// A blob of `bytes`, which are not copied.
    pub fn of(functions: &'static Functions, bytes: Rc<dyn AsRef<[u8]>>) -> Blob {
        type Bytes = Rc<dyn AsRef<[u8]>>;
        unsafe extern "C" fn drop_bytes(owner: *mut c_void) {
            // SAFETY: the library calls this once, with the pointer that it was given below.
            drop(unsafe { Box::from_raw(owner.cast::<Bytes>()) });
        }
        let data = (*bytes).as_ref();
        let (start, length) = (data.as_ptr(), c_uint::try_from(data.len()).unwrap_or(0));
        let owner = Box::into_raw(Box::new(bytes));
        // SAFETY: the bytes stay where they are while their owner lives, which the library drops with the blob.
        let blob = unsafe { (functions.blob_create)(start.cast(), length, READONLY, owner.cast(), Some(drop_bytes)) };
        Blob { functions, blob }
    }

    /// How many fonts the file has.
    pub fn faces(&self) -> u32 {
        // SAFETY: the blob is alive.
        unsafe { (self.functions.face_count)(self.blob) }
    }
}

impl AsRef<[u8]> for Blob {
    fn as_ref(&self) -> &[u8] {
        let mut length = 0;
        // SAFETY: the blob is alive, and holds as many bytes as it says for as long as it is.
        unsafe {
            let data = (self.functions.blob_data)(self.blob, &mut length);
            if data.is_null() { &[] } else { std::slice::from_raw_parts(data.cast(), length as usize) }
        }
    }
}

impl Drop for Blob {
    fn drop(&mut self) {
        // SAFETY: the blob is owned, and is given back once.
        unsafe { (self.functions.blob_destroy)(self.blob) };
    }
}

/// One of the fonts in a file.
pub struct Face {
    functions: &'static Functions,
    face: Object,
}

impl Face {
    /// The font `index` of `file`.
    pub fn new(file: &Blob, index: u32) -> Face {
        // SAFETY: the blob is alive, and the face holds it. A file that is no font gives a face without glyphs.
        Face { functions: file.functions, face: unsafe { (file.functions.face_create)(file.blob, index) } }
    }

    /// How many glyphs it has, none when the file is no font.
    pub fn glyphs(&self) -> u32 {
        // SAFETY: the face is alive.
        unsafe { (self.functions.face_glyphs)(self.face) }
    }

    /// The units that the size of the font stands for.
    pub fn units_per_em(&self) -> u32 {
        // SAFETY: the face is alive.
        unsafe { (self.functions.face_units)(self.face) }
    }

    /// The table `name`, if the font has it.
    pub fn table(&self, name: [u8; 4]) -> Option<Blob> {
        // SAFETY: the face is alive. The call gives an owned blob, an empty one when there is no such table.
        let blob = unsafe { (self.functions.face_table)(self.face, tag(name)) };
        Some(Blob { functions: self.functions, blob }).filter(|table| !table.as_ref().is_empty())
    }
}

impl Drop for Face {
    fn drop(&mut self) {
        // SAFETY: the face is owned, and is given back once.
        unsafe { (self.functions.face_destroy)(self.face) };
    }
}

/// A font at a place on each of its axes, with its measures in its design units.
pub struct Font {
    functions: &'static Functions,
    font: Object,
}

impl Font {
    /// The font of `face` at `places` on its axes, and at its own places on the others.
    pub fn new(face: &Face, places: &[Variation]) -> Font {
        let functions = face.functions;
        let units = face.units_per_em() as c_int;
        // SAFETY: the face is alive, and the font holds it. The list is as long as the call is told, and is copied.
        let font = unsafe {
            let font = (functions.font_create)(face.face);
            (functions.font_functions)(font);
            (functions.font_scale)(font, units, units);
            (functions.font_axes)(font, places.as_ptr(), places.len() as c_uint);
            font
        };
        Font { functions, font }
    }

    /// The glyph of the character `code`, if the font has it.
    pub fn glyph(&self, code: u32) -> Option<u16> {
        let mut glyph = 0;
        // SAFETY: the font is alive, and the call writes one number.
        let found = unsafe { (self.functions.font_glyph)(self.font, code, &mut glyph) } != 0;
        u16::try_from(glyph).ok().filter(|&glyph| found && glyph != 0)
    }

    /// The advance of `glyph`.
    pub fn advance(&self, glyph: u16) -> i32 {
        // SAFETY: the font is alive, and the call takes any glyph.
        unsafe { (self.functions.font_advance)(self.font, glyph.into()) }
    }

    /// How far the font reaches above the baseline, and how far below it.
    pub fn extents(&self) -> (i32, i32) {
        let mut extents = Extents::default();
        // SAFETY: the font is alive, and the call writes one struct.
        unsafe { (self.functions.font_extents)(self.font, &mut extents) };
        (extents.ascender, -extents.descender)
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: the font is owned, and is given back once.
        unsafe { (self.functions.font_destroy)(self.font) };
    }
}

/// The characters of a run, and then its glyphs.
pub struct Buffer {
    functions: &'static Functions,
    buffer: Object,
}

impl Buffer {
    /// An empty one.
    pub fn new(functions: &'static Functions) -> Buffer {
        // SAFETY: the call gives an owned buffer.
        Buffer { functions, buffer: unsafe { (functions.buffer_create)() } }
    }

    /// Shapes `units`, which are of one `script` and run to the left if `leftward` says so, in `font`. Returns the
    /// glyphs as they are seen from left to right. `None` when there is no memory.
    pub fn shape(
        &mut self,
        font: &Font,
        units: &[u16],
        script: u32,
        leftward: bool,
        features: &[Feature],
    ) -> Option<(&[Info], &mut [Position])> {
        let (functions, buffer) = (self.functions, self.buffer);
        let length = c_int::try_from(units.len()).ok()?;
        // SAFETY: the buffer and the font are alive, and the lists are as long as the calls are told. The answers are
        // read before the buffer is changed again, which this borrow sees to.
        unsafe {
            (functions.buffer_clear)(buffer);
            (functions.buffer_add)(buffer, units.as_ptr(), length, 0, length);
            (functions.buffer_direction)(buffer, if leftward { RIGHT_TO_LEFT } else { LEFT_TO_RIGHT });
            (functions.buffer_script)(buffer, script);
            (functions.shape)(font.font, buffer, features.as_ptr(), features.len() as c_uint);
            if (functions.buffer_whole)(buffer) == 0 {
                return None;
            }
            let (mut count, mut places) = (0, 0);
            let infos = (functions.buffer_infos)(buffer, &mut count);
            let positions = (functions.buffer_positions)(buffer, &mut places);
            if count == 0 || infos.is_null() || positions.is_null() {
                return Some((&[], &mut []));
            }
            let positions = std::slice::from_raw_parts_mut(positions.cast_mut(), places as usize);
            Some((std::slice::from_raw_parts(infos, count as usize), positions))
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: the buffer is owned, and is given back once.
        unsafe { (self.functions.buffer_destroy)(self.buffer) };
    }
}
