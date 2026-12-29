//! The part of fontconfig that finds the fonts of the system.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::ptr;
use std::rc::Rc;
use std::sync::OnceLock;

use super::library::{Library, table};

/// The library as the system names it.
const LIBRARY: &CStr = if cfg!(windows) { c"libfontconfig-1.dll" } else { c"libfontconfig.so.1" };

/// An object of the library, of any kind.
type Object = *mut c_void;

/// `FcMatchPattern`: the rules for what is asked for, not for what is found.
const FOR_PATTERN: c_int = 0;
/// `FcResultMatch`: there is such a value.
const FOUND: c_int = 0;

/// The slants of a font.
const ROMAN: c_int = 0;
const ITALIC: c_int = 100;

/// `FcFontSet`: a list of fonts.
#[repr(C)]
struct Set {
    count: c_int,
    room: c_int,
    fonts: *const Object,
}

table! {
    /// The functions of the library.
    Functions {
        config_use = c"FcConfigReference": fn(Object) -> Object;
        config_done = c"FcConfigDestroy": fn(Object);
        substitute = c"FcConfigSubstitute": fn(Object, Object, c_int) -> c_int;
        complete = c"FcDefaultSubstitute": fn(Object);
        best = c"FcFontMatch": fn(Object, Object, *mut c_int) -> Object;
        sorted = c"FcFontSort": fn(Object, Object, c_int, *mut Object, *mut c_int) -> *mut Set;
        list = c"FcFontList": fn(Object, Object, Object) -> *mut Set;
        fields = c"FcObjectSetCreate": fn() -> Object;
        add_field = c"FcObjectSetAdd": fn(Object, *const c_char) -> c_int;
        fields_done = c"FcObjectSetDestroy": fn(Object);
        set_done = c"FcFontSetDestroy": fn(*mut Set);
        pattern = c"FcPatternCreate": fn() -> Object;
        pattern_done = c"FcPatternDestroy": fn(Object);
        add_text = c"FcPatternAddString": fn(Object, *const c_char, *const c_char) -> c_int;
        add_number = c"FcPatternAddInteger": fn(Object, *const c_char, c_int) -> c_int;
        add_real = c"FcPatternAddDouble": fn(Object, *const c_char, c_double) -> c_int;
        add_flag = c"FcPatternAddBool": fn(Object, *const c_char, c_int) -> c_int;
        text = c"FcPatternGetString": fn(Object, *const c_char, c_int, *mut *const c_char) -> c_int;
        number = c"FcPatternGetInteger": fn(Object, *const c_char, c_int, *mut c_int) -> c_int;
        flag = c"FcPatternGetBool": fn(Object, *const c_char, c_int, *mut c_int) -> c_int;
        characters = c"FcPatternGetCharSet": fn(Object, *const c_char, c_int, *mut Object) -> c_int;
        has = c"FcCharSetHasChar": fn(Object, u32) -> c_int;
        weight = c"FcWeightFromOpenTypeDouble": fn(c_double) -> c_double;
    }
}

/// The library, loaded at the first call. `None` when this system has none, or one that is too old.
fn library() -> Option<&'static Functions> {
    static FOUND: OnceLock<Option<Functions>> = OnceLock::new();
    let load = || Library::open(LIBRARY).and_then(|library| Functions::load(|name| library.find(name)).ok());
    FOUND.get_or_init(load).as_ref()
}

/// The fonts of the system, and the rules of the user for them.
pub struct Config {
    functions: &'static Functions,
    config: Object,
}

/// What a font is looked for by.
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    /// The families, the one wanted most first.
    pub families: &'a [&'a str],
    /// The weight, from 1 to 1000.
    pub weight: u16,
    pub italic: bool,
    /// Whether it is for emoji in their colours.
    pub colour: bool,
}

/// A pattern of the library, which describes a font.
pub struct Pattern {
    functions: &'static Functions,
    pattern: Object,
    /// A pattern in a list is given back with it, and holds the list.
    list: Option<Rc<List>>,
}

/// A list of fonts, the best first.
struct List {
    functions: &'static Functions,
    set: *mut Set,
    /// The fonts are the configuration's.
    _config: Rc<Config>,
}

impl Config {
    /// The configuration of this process, which reads that of the system at the first call.
    pub fn new() -> Option<Rc<Config>> {
        let functions = library()?;
        // SAFETY: null stands for the current configuration, of which the call gives a share.
        let config = unsafe { (functions.config_use)(ptr::null_mut()) };
        (!config.is_null()).then(|| Rc::new(Config { functions, config }))
    }

    /// A pattern of what is wanted, with what the rules of the system add to it.
    fn pattern(&self, wanted: Wanted<'_>) -> Pattern {
        let functions = self.functions;
        // SAFETY: the pattern is alive, the texts end with a zero, and the calls copy them.
        let pattern = unsafe {
            let pattern = (functions.pattern)();
            for family in wanted.families.iter().filter_map(|&family| CString::new(family).ok()) {
                (functions.add_text)(pattern, c"family".as_ptr(), family.as_ptr());
            }
            let weight = (functions.weight)(wanted.weight.into());
            (functions.add_real)(pattern, c"weight".as_ptr(), weight);
            (functions.add_number)(pattern, c"slant".as_ptr(), if wanted.italic { ITALIC } else { ROMAN });
            (functions.add_flag)(pattern, c"scalable".as_ptr(), 1);
            if wanted.colour {
                (functions.add_flag)(pattern, c"color".as_ptr(), 1);
            }
            (functions.substitute)(self.config, pattern, FOR_PATTERN);
            (functions.complete)(pattern);
            pattern
        };
        Pattern { functions, pattern, list: None }
    }

    /// The font nearest to what is wanted, of whatever family.
    pub fn best(&self, wanted: Wanted<'_>) -> Option<Pattern> {
        let pattern = self.pattern(wanted);
        let mut result = 0;
        // SAFETY: the configuration and the pattern are alive. The call gives an owned pattern or null.
        let found = unsafe { (self.functions.best)(self.config, pattern.pattern, &mut result) };
        (!found.is_null()).then_some(Pattern { functions: self.functions, pattern: found, list: None })
    }

    /// A font whose full name is `name`, which is that of its family and its style. Case does not matter.
    pub fn named(self: &Rc<Config>, name: &str) -> Option<Pattern> {
        let functions = self.functions;
        let name = CString::new(name).ok()?;
        // SAFETY: the pattern and the list of fields are alive until they are given back, the texts end with a zero, and
        // the calls copy them. The last one gives an owned list or null.
        let set = unsafe {
            let pattern = (functions.pattern)();
            (functions.add_text)(pattern, c"fullname".as_ptr(), name.as_ptr());
            let fields = (functions.fields)();
            for field in [c"file", c"index", c"scalable"] {
                (functions.add_field)(fields, field.as_ptr());
            }
            let set = (functions.list)(self.config, pattern, fields);
            (functions.fields_done)(fields);
            (functions.pattern_done)(pattern);
            set
        };
        // The places that a variable font has names for are not fonts of their own here.
        let is_font =
            |font: &Pattern| font.number(c"index").is_some_and(|index| index <= 0xFFFF) && font.flag(c"scalable");
        self.patterns(set).into_iter().find(is_font)
    }

    /// The fonts from the nearest to what is wanted on: all of them, or only those with a character that every one
    /// before them lacks.
    pub fn sorted(self: &Rc<Config>, wanted: Wanted<'_>, all: bool) -> Vec<Pattern> {
        let functions = self.functions;
        let pattern = self.pattern(wanted);
        let mut result = 0;
        // SAFETY: the configuration and the pattern are alive. The call gives an owned list or null.
        let set =
            unsafe { (functions.sorted)(self.config, pattern.pattern, (!all).into(), ptr::null_mut(), &mut result) };
        self.patterns(set)
    }

    /// The fonts of `set`, which is owned, or null.
    fn patterns(self: &Rc<Config>, set: *mut Set) -> Vec<Pattern> {
        let functions = self.functions;
        if set.is_null() {
            return Vec::new();
        }
        let list = Rc::new(List { functions, set, _config: self.clone() });
        // SAFETY: the list is alive, and has that many fonts.
        let fonts = unsafe {
            let Set { count, fonts, .. } = *set;
            if fonts.is_null() { &[] } else { std::slice::from_raw_parts(fonts, count as usize) }
        };
        fonts.iter().map(|&pattern| Pattern { functions, pattern, list: Some(list.clone()) }).collect()
    }
}

impl Drop for Config {
    fn drop(&mut self) {
        // SAFETY: this share is given back once.
        unsafe { (self.functions.config_done)(self.config) };
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the list is owned, and is given back once.
        unsafe { (self.functions.set_done)(self.set) };
    }
}

impl Pattern {
    /// The value `place` of `name`, if there is one that is a text.
    fn text(&self, name: &CStr, place: c_int) -> Option<&CStr> {
        let mut text = ptr::null();
        // SAFETY: the pattern is alive, the name ends with a zero, and the call writes a pointer to a text that ends
        // with a zero and lives as long as the pattern.
        unsafe {
            let found = (self.functions.text)(self.pattern, name.as_ptr(), place, &mut text) == FOUND;
            (found && !text.is_null()).then(|| CStr::from_ptr(text))
        }
    }

    fn number(&self, name: &CStr) -> Option<c_int> {
        let mut number = 0;
        // SAFETY: the pattern is alive, the name ends with a zero, and the call writes one number.
        let found = unsafe { (self.functions.number)(self.pattern, name.as_ptr(), 0, &mut number) } == FOUND;
        found.then_some(number)
    }

    /// The names of its family, in every language that it has one in.
    pub fn families(&self) -> impl Iterator<Item = &str> {
        (0..).map_while(|place| self.text(c"family", place)).filter_map(|name| name.to_str().ok())
    }

    /// Its file, and which of the fonts in it it is.
    pub fn file(&self) -> Option<(&CStr, u32)> {
        // The upper half of the number is one of the places on the axes of the font that have names.
        Some((self.text(c"file", 0)?, self.number(c"index").unwrap_or(0) as u32 & 0xFFFF))
    }

    fn flag(&self, name: &CStr) -> bool {
        let mut flag = 0;
        // SAFETY: the pattern is alive, the name ends with a zero, and the call writes one number.
        let found = unsafe { (self.functions.flag)(self.pattern, name.as_ptr(), 0, &mut flag) } == FOUND;
        found && flag != 0
    }

    /// Whether its glyphs have colours of their own.
    pub fn has_colours(&self) -> bool {
        self.flag(c"color")
    }

    /// Whether it has every character of `codes`.
    pub fn has(&self, codes: impl IntoIterator<Item = u32>) -> bool {
        let mut set = ptr::null_mut();
        // SAFETY: the pattern is alive, the name ends with a zero, and the call writes a pointer to a set that lives as
        // long as the pattern.
        let found = unsafe { (self.functions.characters)(self.pattern, c"charset".as_ptr(), 0, &mut set) } == FOUND;
        // SAFETY: as above, and the call takes any number.
        found && !set.is_null() && codes.into_iter().all(|code| unsafe { (self.functions.has)(set, code) } != 0)
    }
}

impl Drop for Pattern {
    fn drop(&mut self) {
        if self.list.is_none() {
            // SAFETY: a pattern outside of a list is owned, and is given back once.
            unsafe { (self.functions.pattern_done)(self.pattern) };
        }
    }
}
