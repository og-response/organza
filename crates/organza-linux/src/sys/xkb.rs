//! The layouts of keyboards, over the `libxkbcommon` of the system.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

use super::library::{Library, table};

table! {
    /// What is called of the library.
    Functions {
        context_new = c"xkb_context_new": fn(c_int) -> *mut c_void;
        context_unref = c"xkb_context_unref": fn(*mut c_void);
        map_from_bytes = c"xkb_keymap_new_from_buffer": fn(*mut c_void, *const c_char, usize, c_int, c_int) -> *mut c_void;
        map_from_names = c"xkb_keymap_new_from_names": fn(*mut c_void, *const Names, c_int) -> *mut c_void;
        map_unref = c"xkb_keymap_unref": fn(*mut c_void);
        repeats = c"xkb_keymap_key_repeats": fn(*mut c_void, u32) -> c_int;
        state_new = c"xkb_state_new": fn(*mut c_void) -> *mut c_void;
        state_unref = c"xkb_state_unref": fn(*mut c_void);
        update = c"xkb_state_update_mask": fn(*mut c_void, u32, u32, u32, u32, u32, u32) -> c_int;
        symbol = c"xkb_state_key_get_one_sym": fn(*mut c_void, u32) -> u32;
        text = c"xkb_state_key_get_utf8": fn(*mut c_void, u32, *mut u8, usize) -> c_int;
        is_held = c"xkb_state_mod_name_is_active": fn(*mut c_void, *const c_char, c_int) -> c_int;
        text_of = c"xkb_keysym_to_utf8": fn(u32, *mut u8, usize) -> c_int;
        table_new = c"xkb_compose_table_new_from_locale": fn(*mut c_void, *const c_char, c_int) -> *mut c_void;
        table_unref = c"xkb_compose_table_unref": fn(*mut c_void);
        compose_new = c"xkb_compose_state_new": fn(*mut c_void, c_int) -> *mut c_void;
        compose_unref = c"xkb_compose_state_unref": fn(*mut c_void);
        compose_feed = c"xkb_compose_state_feed": fn(*mut c_void, u32) -> c_int;
        compose_status = c"xkb_compose_state_get_status": fn(*mut c_void) -> c_int;
        compose_text = c"xkb_compose_state_get_utf8": fn(*mut c_void, *mut u8, usize) -> c_int;
        compose_reset = c"xkb_compose_state_reset": fn(*mut c_void);
    }
}

table! {
    /// What asks the X server for the layout. It is a library of its own.
    X11Functions {
        setup = c"xkb_x11_setup_xkb_extension": fn(*mut c_void, u16, u16, c_int, *mut u16, *mut u16, *mut u8, *mut u8) -> c_int;
        device = c"xkb_x11_get_core_keyboard_device_id": fn(*mut c_void) -> i32;
        map = c"xkb_x11_keymap_new_from_device": fn(*mut c_void, *mut c_void, i32, c_int) -> *mut c_void;
        state = c"xkb_x11_state_new_from_device": fn(*mut c_void, *mut c_void, i32) -> *mut c_void;
    }
}

/// `xkb_rule_names`: what a layout is made from by its name.
#[repr(C)]
struct Names {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

/// The library, with the user's folders of layouts.
pub struct Xkb {
    functions: Functions,
    context: *mut c_void,
}

/// The layouts of a keyboard and which of its keys are held.
pub struct Layout {
    map: *mut c_void,
    state: *mut c_void,
}

/// The sequences of keys that make one character, such as an accent and a letter.
struct Compose {
    table: *mut c_void,
    state: *mut c_void,
}

/// What a key adds to a sequence of keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Composed {
    /// The key is not in a sequence.
    Nothing,
    /// A sequence is under way, or ended without a character.
    Pending,
    Text(String),
}

/// What keys the user holds: numbers that the library gives and takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub depressed: u32,
    pub latched: u32,
    pub locked: u32,
    /// The layouts, in the same order.
    pub layouts: [u32; 3],
}

/// The text that `call` writes into a buffer, which is `None` when it is empty.
fn text(call: impl Fn(*mut u8, usize) -> c_int) -> Option<String> {
    let mut bytes = [0; 64];
    // The answer counts the bytes, some of them with the zero at the end.
    let length = usize::try_from(call(bytes.as_mut_ptr(), bytes.len())).ok()?.min(bytes.len());
    let text = str::from_utf8(&bytes[..length]).ok()?.trim_end_matches('\0');
    (!text.is_empty()).then(|| text.to_string())
}

impl Xkb {
    /// The library, when the system has it.
    pub fn new() -> Option<Xkb> {
        let library = Library::open(c"libxkbcommon.so.0")?;
        let functions = Functions::load(|name| library.find(name)).ok()?;
        // SAFETY: the call takes only flags, of which none is given.
        let context = unsafe { (functions.context_new)(0) };
        (!context.is_null()).then_some(Xkb { functions, context })
    }

    fn layout(&self, map: *mut c_void) -> Option<Layout> {
        if map.is_null() {
            return None;
        }
        // SAFETY: the layouts are alive.
        let state = unsafe { (self.functions.state_new)(map) };
        self.whole(map, state)
    }

    /// Both parts of a keyboard, or neither.
    fn whole(&self, map: *mut c_void, state: *mut c_void) -> Option<Layout> {
        if state.is_null() {
            // SAFETY: the layouts are alive, and given back once.
            unsafe { (self.functions.map_unref)(map) };
            return None;
        }
        Some(Layout { map, state })
    }

    /// The layouts in the text that a compositor gives.
    pub fn of_text(&self, text: &[u8]) -> Option<Layout> {
        const TEXT_V1: c_int = 1;
        // Up to the zero that ends it.
        let length = text.iter().position(|&byte| byte == 0).unwrap_or(text.len());
        // SAFETY: the text is as long as said.
        self.layout(unsafe { (self.functions.map_from_bytes)(self.context, text.as_ptr().cast(), length, TEXT_V1, 0) })
    }

    /// The layouts of the system by their names, such as `us,ru`, for a keyboard that nobody describes.
    pub fn named(&self, layouts: &str) -> Option<Layout> {
        let layouts = CString::new(layouts).ok()?;
        let none = ptr::null();
        let names = Names { rules: none, model: none, layout: layouts.as_ptr(), variant: none, options: none };
        // SAFETY: the names end with a zero or are missing, and outlive the call.
        self.layout(unsafe { (self.functions.map_from_names)(self.context, &names, 0) })
    }

    /// The layouts of the keyboard of an X server, over the `xcb_connection_t` that is given.
    ///
    /// # Safety
    ///
    /// The connection is alive.
    pub unsafe fn of_x11(&self, connection: *mut c_void) -> Option<Layout> {
        let library = Library::open(c"libxkbcommon-x11.so.0")?;
        let functions = X11Functions::load(|name| library.find(name)).ok()?;
        // SAFETY: the caller vouches for the connection. What is not asked for may be null.
        unsafe {
            let (short, byte) = (ptr::null_mut(), ptr::null_mut());
            if (functions.setup)(connection, 1, 0, 0, short, short, byte, byte) == 0 {
                return None;
            }
            let device = (functions.device)(connection);
            let map = (functions.map)(self.context, connection, device, 0);
            if map.is_null() {
                return None;
            }
            let state = (functions.state)(map, connection, device);
            self.whole(map, state)
        }
    }

    /// The sequences of the user's language.
    fn sequences(&self) -> Option<Compose> {
        let named = ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().filter_map(|name| std::env::var(name).ok());
        let locale = CString::new(named.into_iter().find(|locale| !locale.is_empty()).unwrap_or("C".into())).ok()?;
        // SAFETY: the name ends with a zero, and what was made is given back when the next part fails.
        unsafe {
            let table = (self.functions.table_new)(self.context, locale.as_ptr(), 0);
            if table.is_null() {
                return None;
            }
            let state = (self.functions.compose_new)(table, 0);
            if state.is_null() {
                (self.functions.table_unref)(table);
                return None;
            }
            Some(Compose { table, state })
        }
    }

    /// The character that `symbol` stands for.
    pub fn character(&self, symbol: u32) -> Option<String> {
        // SAFETY: the buffer is as long as said.
        text(|bytes, length| unsafe { (self.functions.text_of)(symbol, bytes, length) })
    }
}

impl Drop for Xkb {
    fn drop(&mut self) {
        // SAFETY: the context is alive, and given back once.
        unsafe { (self.functions.context_unref)(self.context) };
    }
}

/// A keyboard: its layouts, which keys are held, and the sequence that is under way.
pub struct Board {
    xkb: Xkb,
    layout: Option<Layout>,
    /// Read at the first key: the file of all sequences is long.
    compose: Option<Option<Compose>>,
}

impl Board {
    pub fn new(xkb: Xkb) -> Board {
        Board { xkb, layout: None, compose: None }
    }

    pub fn xkb(&self) -> &Xkb {
        &self.xkb
    }

    /// Gives the keyboard other layouts.
    pub fn set(&mut self, layout: Option<Layout>) {
        if let Some(old) = std::mem::replace(&mut self.layout, layout) {
            // SAFETY: both are alive, and given back once.
            unsafe {
                (self.xkb.functions.state_unref)(old.state);
                (self.xkb.functions.map_unref)(old.map);
            }
        }
    }

    /// The user holds other keys than before.
    pub fn hold(&mut self, held: Held) {
        if let Some(layout) = &self.layout {
            let [depressed, latched, locked] = held.layouts;
            // SAFETY: the state is alive, as in all other calls.
            unsafe {
                let update = self.xkb.functions.update;
                (update)(layout.state, held.depressed, held.latched, held.locked, depressed, latched, locked);
            }
        }
    }

    /// Whether the modifier that the library calls `name` is held.
    pub fn is_held(&self, name: &CStr) -> bool {
        /// Held, or in effect by another way.
        const EFFECTIVE: c_int = 1 << 3;
        // SAFETY: as in `hold`, and the name ends with a zero.
        self.layout
            .as_ref()
            .is_some_and(|l| unsafe { (self.xkb.functions.is_held)(l.state, name.as_ptr(), EFFECTIVE) } > 0)
    }

    /// What the key `code` stands for with the keys that are held. Zero when it stands for nothing.
    pub fn symbol(&self, code: u32) -> u32 {
        // SAFETY: as in `hold`. A code that the keyboard lacks is no error.
        self.layout.as_ref().map_or(0, |layout| unsafe { (self.xkb.functions.symbol)(layout.state, code) })
    }

    /// The text that the key `code` types with the keys that are held.
    pub fn text(&self, code: u32) -> Option<String> {
        let layout = self.layout.as_ref()?;
        // SAFETY: as in `symbol`, and the buffer is as long as said.
        text(|bytes, length| unsafe { (self.xkb.functions.text)(layout.state, code, bytes, length) })
    }

    /// Whether the key `code` goes on while it is held.
    pub fn repeats(&self, code: u32) -> bool {
        // SAFETY: as in `symbol`.
        self.layout.as_ref().is_some_and(|layout| unsafe { (self.xkb.functions.repeats)(layout.map, code) } != 0)
    }

    /// Adds a key to the sequence that is under way, or starts one with it.
    pub fn compose(&mut self, symbol: u32) -> Composed {
        const COMPOSING: c_int = 1;
        const COMPOSED: c_int = 2;
        const CANCELLED: c_int = 3;
        let Some(compose) = self.compose.get_or_insert_with(|| self.xkb.sequences()) else { return Composed::Nothing };
        let functions = &self.xkb.functions;
        // SAFETY: the state is alive, and the buffer is as long as said.
        unsafe {
            (functions.compose_feed)(compose.state, symbol);
            match (functions.compose_status)(compose.state) {
                COMPOSING => Composed::Pending,
                COMPOSED => {
                    let made = text(|bytes, length| (functions.compose_text)(compose.state, bytes, length));
                    (functions.compose_reset)(compose.state);
                    made.map_or(Composed::Pending, Composed::Text)
                }
                CANCELLED => {
                    (functions.compose_reset)(compose.state);
                    Composed::Pending
                }
                _ => Composed::Nothing,
            }
        }
    }

    /// Ends the sequence that is under way, without a character.
    pub fn stop_composing(&mut self) {
        if let Some(Some(compose)) = &self.compose {
            // SAFETY: as in `compose`.
            unsafe { (self.xkb.functions.compose_reset)(compose.state) };
        }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        self.set(None);
        if let Some(Some(compose)) = self.compose.take() {
            // SAFETY: both are alive, and given back once.
            unsafe {
                (self.xkb.functions.compose_unref)(compose.state);
                (self.xkb.functions.table_unref)(compose.table);
            }
        }
    }
}
