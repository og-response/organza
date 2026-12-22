//! The part of FreeType that has the outlines of glyphs of every kind of font,
//! and their pictures.

use std::ffi::{CStr, c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ushort, c_void};
use std::ptr;
use std::rc::Rc;
use std::sync::OnceLock;

use organza_shell::text::outline::{Point, Step};

use super::harfbuzz::Blob;
use super::library::{Library, table};

/// The library as the system names it.
const LIBRARY: &CStr = if cfg!(windows) { c"libfreetype-6.dll" } else { c"libfreetype.so.6" };

/// `FT_LOAD_NO_SCALE`: the outline in the design units of the font, without hints.
const NO_SCALE: i32 = 1;
/// `FT_LOAD_COLOR`: a picture with its colours.
const COLOUR: i32 = 1 << 20;
/// `FT_FACE_FLAG_COLOR`: some glyphs have colours.
const HAS_COLOUR: c_long = 1 << 14;
/// `FT_GLYPH_FORMAT_OUTLINE` and `FT_GLYPH_FORMAT_BITMAP`.
const OUTLINE: u32 = u32::from_be_bytes(*b"outl");
const BITMAP: u32 = u32::from_be_bytes(*b"bits");
/// `FT_PIXEL_MODE_BGRA`: four bytes a pixel, premultiplied.
const BGRA: c_uchar = 7;

/// `FT_Vector`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Vector {
    x: c_long,
    y: c_long,
}

/// `FT_Generic`.
#[repr(C)]
struct Generic {
    data: *mut c_void,
    finalizer: *const c_void,
}

/// `FT_Bitmap_Size`: a size that the font has pictures for.
#[repr(C)]
struct Strike {
    height: c_short,
    width: c_short,
    /// In 64ths, as the two after it.
    size: c_long,
    x_pixels: c_long,
    y_pixels: c_long,
}

/// `FT_FaceRec`, up to the last field that is read.
#[repr(C)]
struct FaceRecord {
    faces: c_long,
    index: c_long,
    flags: c_long,
    styles: c_long,
    glyphs: c_long,
    family: *const c_char,
    style: *const c_char,
    strike_count: c_int,
    strikes: *const Strike,
    map_count: c_int,
    maps: *const c_void,
    generic: Generic,
    bounds: [c_long; 4],
    units_per_em: c_ushort,
    ascender: c_short,
    descender: c_short,
    height: c_short,
    max_advance: [c_short; 2],
    underline: [c_short; 2],
    slot: *const Slot,
}

/// `FT_Bitmap`.
#[repr(C)]
struct Bitmap {
    rows: c_uint,
    width: c_uint,
    pitch: c_int,
    buffer: *const u8,
    greys: c_ushort,
    mode: c_uchar,
    palette_mode: c_uchar,
    palette: *const c_void,
}

/// `FT_Outline`.
#[repr(C)]
struct Outline {
    contours: c_short,
    points: c_short,
    places: *const Vector,
    tags: *const c_char,
    ends: *const c_short,
    flags: c_int,
}

/// `FT_GlyphSlotRec`, up to the last field that is read.
#[repr(C)]
struct Slot {
    library: *const c_void,
    face: *const FaceRecord,
    next: *const Slot,
    glyph: c_uint,
    generic: Generic,
    metrics: [c_long; 8],
    linear_advances: [c_long; 2],
    advance: Vector,
    format: u32,
    bitmap: Bitmap,
    left: c_int,
    top: c_int,
    outline: Outline,
}

type To = unsafe extern "C" fn(*const Vector, *mut c_void) -> c_int;
type By = unsafe extern "C" fn(*const Vector, *const Vector, *mut c_void) -> c_int;
type ByTwo = unsafe extern "C" fn(*const Vector, *const Vector, *const Vector, *mut c_void) -> c_int;

/// `FT_Outline_Funcs`: what is called for each step of an outline.
#[repr(C)]
struct Pen {
    move_to: To,
    line_to: To,
    quad_to: By,
    cubic_to: ByTwo,
    shift: c_int,
    delta: c_long,
}

table! {
    /// The functions of the library.
    Functions {
        init = c"FT_Init_FreeType": fn(*mut *mut c_void) -> c_int;
        done = c"FT_Done_FreeType": fn(*mut c_void) -> c_int;
        new_face = c"FT_New_Memory_Face": fn(*mut c_void, *const u8, c_long, c_long, *mut *mut FaceRecord) -> c_int;
        done_face = c"FT_Done_Face": fn(*mut FaceRecord) -> c_int;
        set_axes = c"FT_Set_Var_Design_Coordinates": fn(*mut FaceRecord, c_uint, *const c_long) -> c_int;
        load_glyph = c"FT_Load_Glyph": fn(*mut FaceRecord, c_uint, i32) -> c_int;
        select_size = c"FT_Select_Size": fn(*mut FaceRecord, c_int) -> c_int;
        decompose = c"FT_Outline_Decompose": fn(*const Outline, *const Pen, *mut c_void) -> c_int;
    }
}

/// The library, loaded at the first call. `None` when this system has none, or one that is too old.
fn library() -> Option<&'static Functions> {
    static FOUND: OnceLock<Option<Functions>> = OnceLock::new();
    let load = || Library::open(LIBRARY).and_then(|library| Functions::load(|name| library.find(name)).ok());
    FOUND.get_or_init(load).as_ref()
}

/// The memory of the library that faces are made in.
pub struct Shared {
    functions: &'static Functions,
    library: *mut c_void,
}

impl Shared {
    /// `None` when this system has no such library.
    pub fn new() -> Option<Rc<Shared>> {
        let functions = library()?;
        let mut library = ptr::null_mut();
        // SAFETY: the call writes one pointer.
        let failed = unsafe { (functions.init)(&mut library) } != 0;
        (!failed).then(|| Rc::new(Shared { functions, library }))
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the memory is owned and is given back once, after every face, each of which holds this.
        unsafe { (self.functions.done)(self.library) };
    }
}

/// The picture of a glyph.
pub struct Picture {
    /// How many columns and rows it has.
    pub size: [usize; 2],
    /// How far its left edge is to the right of the origin, and its top edge above it.
    pub origin: [i32; 2],
    /// How many of its pixels an em is.
    pub pixels_per_em: f32,
    /// Its pixels, four bytes each: RGBA, premultiplied.
    pub pixels: Vec<u8>,
}

/// One of the fonts in a file.
pub struct Face {
    face: *mut FaceRecord,
    shared: Rc<Shared>,
    /// The library reads the file through this pointer for as long as the face lives.
    _file: Rc<Blob>,
}

impl Face {
    /// The font `index` of `file`, at `places` on its axes, one for each in their order, or at its own when there are
    /// none.
    pub fn new(shared: &Rc<Shared>, file: &Rc<Blob>, index: u32, places: &[f32]) -> Option<Face> {
        let functions = shared.functions;
        let bytes = (**file).as_ref();
        let mut face = ptr::null_mut();
        // SAFETY: the library is alive, the bytes are as many as the call is told, and it writes one pointer.
        let failed = unsafe {
            (functions.new_face)(shared.library, bytes.as_ptr(), bytes.len() as c_long, index as c_long, &mut face)
        } != 0;
        if failed || face.is_null() {
            return None;
        }
        let face = Face { face, shared: shared.clone(), _file: file.clone() };
        if !places.is_empty() {
            // Numbers of 16 bits before the point and 16 after.
            let places: Vec<c_long> = places.iter().map(|&place| (place * 65536.) as c_long).collect();
            // SAFETY: the face is alive, and the list is as long as the call is told.
            unsafe { (functions.set_axes)(face.face, places.len() as c_uint, places.as_ptr()) };
        }
        Some(face)
    }

    fn record(&self) -> &FaceRecord {
        // SAFETY: the face is alive, and its first fields are those declared here. They change only in calls that are
        // over when this is read.
        unsafe { &*self.face }
    }

    /// Loads `glyph`, and gives where it is.
    fn load(&self, glyph: u16, flags: i32) -> Option<&Slot> {
        // SAFETY: the face is alive, and the call takes any glyph.
        let failed = unsafe { (self.shared.functions.load_glyph)(self.face, glyph.into(), flags) } != 0;
        // SAFETY: a face has a slot for as long as it lives, whose first fields are those declared here.
        unsafe { self.record().slot.as_ref() }.filter(|_| !failed)
    }

    /// Adds the outline of `glyph` to `to`, in the design units of the font with y up.
    pub fn outline(&self, glyph: u16, to: &mut Vec<Step>) {
        let Some(slot) = self.load(glyph, NO_SCALE).filter(|slot| slot.format == OUTLINE) else { return };
        let mut drawing = Drawing { steps: to, start: None };
        let pen = Pen { move_to, line_to, quad_to, cubic_to, shift: 0, delta: 0 };
        // SAFETY: the outline is that of the glyph just loaded, and the functions take the drawing, which lives
        // through the call.
        unsafe { (self.shared.functions.decompose)(&slot.outline, &pen, (&raw mut drawing).cast()) };
        drawing.close();
    }

    /// Whether some glyphs are pictures.
    pub fn has_pictures(&self) -> bool {
        self.record().flags & HAS_COLOUR != 0 && self.record().strike_count > 0
    }

    /// Whether `glyph` is a picture.
    pub fn has_picture(&self, glyph: u16) -> bool {
        self.has_pictures() && self.select(0.).is_some() && self.load(glyph, COLOUR).is_some_and(is_picture)
    }

    /// Loads the pictures for the least size of at least `size` pixels to an em from now on, or else those for the
    /// largest size. Returns how many pixels an em is in them.
    fn select(&self, size: f32) -> Option<f32> {
        let record = self.record();
        // SAFETY: the face is alive, and has that many sizes.
        let strikes = unsafe { std::slice::from_raw_parts(record.strikes, record.strike_count as usize) };
        let all = || strikes.iter().map(|strike| strike.y_pixels as f32 / 64.).enumerate();
        let above = all().filter(|strike| strike.1 >= size).min_by(|a, b| a.1.total_cmp(&b.1));
        let (index, pixels) = above.or_else(|| all().max_by(|a, b| a.1.total_cmp(&b.1)))?;
        // SAFETY: the face is alive, and has a size of that number.
        let failed = unsafe { (self.shared.functions.select_size)(self.face, index as c_int) } != 0;
        (!failed).then_some(pixels)
    }

    /// The picture of `glyph` that the font has for the size nearest to `size` pixels to an em.
    pub fn picture(&self, glyph: u16, size: f32) -> Option<Picture> {
        let pixels_per_em = self.has_pictures().then(|| self.select(size)).flatten()?;
        let slot = self.load(glyph, COLOUR).filter(|slot| is_picture(slot))?;
        let bitmap = &slot.bitmap;
        let (rows, width) = (bitmap.rows as usize, bitmap.width as usize);
        let mut pixels = Vec::with_capacity(4 * rows * width);
        for row in 0..rows {
            // SAFETY: the picture has that many rows, each `pitch` bytes after the one above it.
            let row = unsafe {
                let start = bitmap.buffer.offset(row as isize * bitmap.pitch as isize);
                std::slice::from_raw_parts(start.cast::<[u8; 4]>(), width)
            };
            pixels.extend(row.iter().flat_map(|&[b, g, r, a]| [r, g, b, a]));
        }
        Some(Picture { size: [width, rows], origin: [slot.left, slot.top], pixels_per_em, pixels })
    }
}

/// Whether the glyph in `slot` is a picture with colours.
fn is_picture(slot: &Slot) -> bool {
    slot.format == BITMAP && slot.bitmap.mode == BGRA && !slot.bitmap.buffer.is_null()
}

impl Drop for Face {
    fn drop(&mut self) {
        // SAFETY: the face is owned, and is given back once, before its library and its file.
        unsafe { (self.shared.functions.done_face)(self.face) };
    }
}

/// An outline while the library says its steps.
struct Drawing<'a> {
    steps: &'a mut Vec<Step>,
    /// Where the contour started.
    start: Option<Point>,
}

impl Drawing<'_> {
    /// Ends the contour where it started.
    fn close(&mut self) {
        self.steps.extend(self.start.take().map(Step::Line));
    }
}

/// # Safety
///
/// `at` is a point, for as long as the call.
unsafe fn point(at: *const Vector) -> Point {
    // SAFETY: the caller says so.
    let Vector { x, y } = unsafe { *at };
    Point { x: x as f32, y: y as f32 }
}

/// # Safety
///
/// `drawing` is the one that [`Face::outline`] gave.
unsafe fn add(drawing: *mut c_void, step: Step) -> c_int {
    // SAFETY: the caller says so, and nothing else uses the drawing during the call.
    unsafe { &mut *drawing.cast::<Drawing<'_>>() }.steps.push(step);
    0
}

unsafe extern "C" fn move_to(to: *const Vector, drawing: *mut c_void) -> c_int {
    // SAFETY: the library gives a point, and the drawing that it was given.
    unsafe {
        let start = point(to);
        let open = &mut *drawing.cast::<Drawing<'_>>();
        open.close();
        open.start = Some(start);
        add(drawing, Step::Move(start))
    }
}

unsafe extern "C" fn line_to(to: *const Vector, drawing: *mut c_void) -> c_int {
    // SAFETY: as in `move_to`.
    unsafe { add(drawing, Step::Line(point(to))) }
}

unsafe extern "C" fn quad_to(by: *const Vector, to: *const Vector, drawing: *mut c_void) -> c_int {
    // SAFETY: as in `move_to`.
    unsafe { add(drawing, Step::Quad(point(by), point(to))) }
}

unsafe extern "C" fn cubic_to(a: *const Vector, b: *const Vector, to: *const Vector, drawing: *mut c_void) -> c_int {
    // SAFETY: as in `move_to`.
    unsafe { add(drawing, Step::Cubic(point(a), point(b), point(to))) }
}
