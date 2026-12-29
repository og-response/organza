//! Turns the messages of the keyboard into presses that the shell takes.
//!
//! A press comes as a key message, and the text it types as messages of
//! characters that the system posts right after it. [`Keyboard::read`] takes both, and
//! [`press`] names the key:
//!
//! - One of the keys that Organza names, by its name.
//! - Otherwise by the character that the layout types. While Control is held it
//!   is the character without Control. One that is not Latin becomes the letter
//!   that a US keyboard has at that place, so Control-C works on every layout.
//! - The Alt at the right of a layout that types with it (AltGr) comes with a
//!   Control that nobody pressed. Neither counts as held.
//! - A key that waits for the next one, such as an accent, is no press. The
//!   next key has the text of both.

use std::cell::Cell;

use organza_shell::{KeyName, KeyPress, Modifiers};

use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// The names of the keys above the digits, from the first.
const FUNCTION_KEYS: [&str; 12] = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"];

/// The name organza uses for a key, if it has one.
fn named(key: u16) -> Option<&'static str> {
    Some(match key {
        VK_RETURN => "enter",
        VK_TAB => "tab",
        VK_SPACE => "space",
        VK_ESCAPE => "escape",
        VK_LEFT => "left",
        VK_RIGHT => "right",
        VK_UP => "up",
        VK_DOWN => "down",
        VK_BACK => "backspace",
        VK_DELETE => "delete",
        VK_HOME => "home",
        VK_END => "end",
        VK_PRIOR => "pageup",
        VK_NEXT => "pagedown",
        VK_F1..=VK_F12 => FUNCTION_KEYS[usize::from(key - VK_F1)],
        _ => return None,
    })
}

/// The rows of letters and digits, each with the scan code of its first key.
const ROWS: [(usize, &[u8]); 4] =
    [(0x02, b"1234567890"), (0x10, b"qwertyuiop"), (0x1e, b"asdfghjkl"), (0x2c, b"zxcvbnm")];

/// The Latin letter or digit of the key at a place on the keyboard, as a US
/// layout has it. Keys that are neither give None.
fn latin_at(scan: u8) -> Option<char> {
    ROWS.iter().find_map(|(first, row)| row.get(usize::from(scan).checked_sub(*first)?)).map(|key| char::from(*key))
}

/// The character that names a key. With Control held and no Alt, one that is not
/// ASCII (a Cyrillic or Greek letter, say) is replaced by the Latin letter at the
/// key's place. Text that the layout types is not changed.
fn character(text: String, scan: u8, control_without_alt: bool) -> KeyName {
    let latin = if control_without_alt && !text.is_ascii() { latin_at(scan) } else { None };
    KeyName::Character(match latin {
        Some(letter) if text.starts_with(char::is_uppercase) => letter.to_ascii_uppercase().to_string(),
        Some(letter) => letter.to_string(),
        None => text,
    })
}

/// Text that is typed: not empty, and with no control character.
fn typed(text: String) -> Option<String> {
    (!text.is_empty() && !text.contains(char::is_control)).then_some(text)
}

/// A key message: the key, its place, and what was held.
#[derive(Clone, Copy)]
struct Stroke {
    key: u16,
    scan: u8,
    held: Modifiers,
    /// Whether the right Alt types the third character of the keys and is held.
    altgr: bool,
}

/// The press that a key message is, if organza has a name for its key. `units`
/// is the text that came with it, and `plain` gives the character the key types
/// with neither Control nor Alt.
fn press(stroke: Stroke, units: &[u16], plain: impl Fn() -> Option<String>) -> Option<KeyPress> {
    let Stroke { key, scan, held, altgr } = stroke;
    let text = String::from_utf16(units).ok().and_then(typed);
    if let Some(name) = named(key) {
        return Some(KeyPress { key: KeyName::Named(name), text });
    }
    let control_without_alt = held.control && !held.alt;
    if control_without_alt || (text.is_none() && !altgr) {
        return Some(KeyPress { key: character(plain()?, scan, control_without_alt), text: None });
    }
    let text = text?;
    // An accent that the letter does not take comes before it: the key is the letter.
    let own = if text.chars().nth(1).is_some() { plain() } else { None };
    Some(KeyPress { key: character(own.unwrap_or_else(|| text.clone()), scan, false), text: Some(text) })
}

/// What the keyboard needs to remember between two messages.
#[derive(Default)]
pub(crate) struct Keyboard {
    /// The first half of a character that came in two presses, as a program that types for the user sends it.
    half: Cell<Option<u16>>,
    /// The last layout asked about, and whether its right Alt types.
    altgr: Cell<Option<(Handle, bool)>>,
}

impl Keyboard {
    /// The modifier keys that are held, as of the message that is being handled.
    pub(crate) fn held(&self) -> Modifiers {
        let altgr = self.altgr_held();
        Modifiers { shift: is_down(VK_SHIFT), control: is_down(VK_CONTROL) && !altgr, alt: is_down(VK_MENU) && !altgr }
    }

    fn altgr_held(&self) -> bool {
        if !is_down(VK_RMENU) {
            return false;
        }
        let layout = GetKeyboardLayout(0);
        let known = self.altgr.get().filter(|(of, _)| *of == layout);
        let (_, types) = known.unwrap_or_else(|| (layout, types_with_altgr(layout)));
        self.altgr.set(Some((layout, types)));
        types
    }

    /// The press of a key message `message` with its arguments. It takes the
    /// characters that the key typed off the queue of `window`.
    pub(crate) fn read(&self, window: Hwnd, message: u32, w: usize, l: isize) -> Option<KeyPress> {
        let (key, layout) = (halves(w).0, GetKeyboardLayout(0));
        let (units, waits) = characters(window, message == WM_SYSKEYDOWN);
        if key == VK_PROCESSKEY || waits {
            return None;
        }
        let units = self.whole(units)?;
        let scan = match (l >> 16) as u8 {
            0 => MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, layout) as u8,
            scan => scan,
        };
        let stroke = Stroke { key, scan, held: self.held(), altgr: self.altgr_held() };
        press(stroke, &units, || plain(key, scan, layout))
    }

    /// The press of a character that came without a key: one typed by its
    /// number with Alt, or by another program.
    pub(crate) fn lone(&self, unit: u16) -> Option<KeyPress> {
        let units = self.whole(vec![unit])?;
        let text = String::from_utf16(&units).ok().and_then(typed)?;
        let key = if text == " " { KeyName::Named("space") } else { KeyName::Character(text.clone()) };
        Some(KeyPress { key, text: Some(text) })
    }

    /// `units` after the half of a character that came before them. A half at
    /// their end is kept for the next ones, and there is no text yet.
    fn whole(&self, mut units: Vec<u16>) -> Option<Vec<u16>> {
        if let Some(half) = self.half.take().filter(|_| units.first().is_some_and(|unit| is_second_half(*unit))) {
            units.insert(0, half);
        }
        if units.last().is_some_and(|unit| (0xd800..0xdc00).contains(unit)) {
            self.half.set(units.pop());
            return None;
        }
        Some(units)
    }
}

fn is_second_half(unit: u16) -> bool {
    (0xdc00..0xe000).contains(&unit)
}

fn is_down(key: u16) -> bool {
    GetKeyState(i32::from(key)) < 0
}

/// Takes the characters of the key message that is being handled off the queue:
/// the system posted them before it gave the message. Returns them, and whether
/// the key waits for the next one.
fn characters(window: Hwnd, system: bool) -> (Vec<u16>, bool) {
    let (first, waiting) = if system { (WM_SYSCHAR, WM_SYSDEADCHAR) } else { (WM_CHAR, WM_DEADCHAR) };
    let (mut units, mut waits, mut message) = (Vec::new(), false, MSG::default());
    while PeekMessageW(&mut message, window, first, waiting, PM_REMOVE) != 0 {
        if message.message == waiting {
            waits = true;
        } else {
            units.push(message.w as u16);
        }
    }
    (units, waits)
}

/// The text that `key` types on `layout` while the keys of `keys` are down. It
/// leaves an accent that waits for its letter alone.
fn text_of(key: u16, scan: u8, keys: &[u8; 256], layout: Handle) -> Option<String> {
    /// Windows 10 1607 and later: the state of the keyboard does not change.
    const KEEP: u32 = 1 << 2;
    let mut units = [0_u16; 8];
    // SAFETY: the system reads the 256 bytes of `keys` and writes no more units than there are.
    let count = unsafe {
        let length = units.len() as i32;
        ToUnicodeEx(u32::from(key), u32::from(scan), keys.as_ptr(), units.as_mut_ptr(), length, KEEP, layout)
    };
    // An accent that waits gives -1, and is there by itself.
    let count = count.unsigned_abs() as usize;
    String::from_utf16(units.get(..count)?).ok().and_then(typed)
}

/// The character that a key types with the Shift and Caps Lock of now, and with neither Control nor Alt.
fn plain(key: u16, scan: u8, layout: Handle) -> Option<String> {
    let mut keys = [0; 256];
    GetKeyboardState(&mut keys);
    for key in [VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU] {
        keys[usize::from(key)] = 0;
    }
    text_of(key, scan, &keys, layout)
}

/// Whether some key of `layout` types another character while Control and Alt are held.
fn types_with_altgr(layout: Handle) -> bool {
    let mut held = [0; 256];
    held[usize::from(VK_CONTROL)] = 0x80;
    held[usize::from(VK_MENU)] = 0x80;
    (VK_SPACE..=VK_OEM_102).any(|key| {
        let scan = MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, layout) as u8;
        let third = if scan == 0 { None } else { text_of(key, scan, &held, layout) };
        third.is_some_and(|third| text_of(key, scan, &[0; 256], layout).is_some_and(|own| own != third))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers { shift: false, control: false, alt: false };
    const CONTROL: Modifiers = Modifiers { control: true, ..NONE };
    const ALT: Modifiers = Modifiers { alt: true, ..NONE };

    /// The press of a letter key at `scan`, on a layout where it types `own`.
    fn letter(scan: u8, held: Modifiers, text: &str, own: &str) -> Option<KeyPress> {
        let units: Vec<u16> = text.encode_utf16().collect();
        press(Stroke { key: 0x43, scan, held, altgr: false }, &units, || Some(own.into()))
    }

    fn character(key: &str, text: Option<&str>) -> Option<KeyPress> {
        Some(KeyPress { key: KeyName::Character(key.into()), text: text.map(String::from) })
    }

    #[test]
    fn the_keys_organza_names_are_named_and_others_are_not() {
        let names = [
            (VK_LEFT, "left"),
            (VK_NEXT, "pagedown"),
            (VK_PRIOR, "pageup"),
            (VK_RETURN, "enter"),
            (VK_BACK, "backspace"),
            (VK_SPACE, "space"),
            (VK_F1, "f1"),
            (VK_F10, "f10"),
            (VK_F12, "f12"),
        ];
        for (key, name) in names {
            assert_eq!(named(key), Some(name));
            assert!(organza::KEY_NAMES.contains(&name));
        }
        assert_eq!((named(VK_SHIFT), named(VK_F12 + 1)), (None, None));
    }

    #[test]
    fn a_named_key_has_the_text_it_types_and_no_control_character() {
        let stroke = |key| Stroke { key, scan: 0, held: NONE, altgr: false };
        let named =
            |name, text: Option<&str>| Some(KeyPress { key: KeyName::Named(name), text: text.map(String::from) });
        assert_eq!(press(stroke(VK_SPACE), &[0x20], || None), named("space", Some(" ")));
        assert_eq!(press(stroke(VK_RETURN), &[0x0d], || None), named("enter", None));
        assert_eq!(press(stroke(VK_LEFT), &[], || None), named("left", None));
        assert_eq!(press(stroke(VK_SHIFT), &[], || None), None);
    }

    #[test]
    fn the_latin_letter_at_a_place_is_the_one_a_us_layout_has() {
        assert_eq!(latin_at(0x2e), Some('c'));
        assert_eq!(latin_at(0x2c), Some('z'));
        assert_eq!(latin_at(0x08), Some('7'));
        assert_eq!(latin_at(0x1c), None, "Enter");
        assert_eq!(latin_at(0x2a), None, "Shift");
        assert_eq!(latin_at(0), None);
    }

    #[test]
    fn control_c_on_a_cyrillic_layout_is_the_latin_c() {
        assert_eq!(letter(0x2e, CONTROL, "\u{3}", "с"), character("c", None));
        assert_eq!(letter(0x2e, CONTROL, "", "С"), character("C", None), "with Shift or Caps Lock");
    }

    #[test]
    fn without_control_or_for_ascii_the_layout_types_its_own_letter() {
        assert_eq!(letter(0x2e, NONE, "с", "с"), character("с", Some("с")));
        assert_eq!(letter(0x1e, CONTROL, "\u{11}", "q"), character("q", None), "a French layout");
        assert_eq!(letter(0, CONTROL, "", "с"), character("с", None), "a key without a place");
        assert_eq!(letter(0x2e, ALT, "", "с"), character("с", None), "Alt is not a shortcut key everywhere");
    }

    #[test]
    fn a_letter_that_an_accent_does_not_fit_is_typed_after_it() {
        assert_eq!(letter(0x2d, NONE, "´x", "x"), character("x", Some("´x")));
        assert_eq!(letter(0x12, NONE, "é", "e"), character("é", Some("é")));
    }

    #[test]
    fn a_character_of_two_units_is_one_press() {
        let keyboard = Keyboard::default();
        let units: Vec<u16> = "😀".encode_utf16().collect();
        assert_eq!(keyboard.lone(units[0]), None);
        assert_eq!(keyboard.lone(units[1]), character("😀", Some("😀")));
        assert_eq!(keyboard.lone(units[0]), None);
        assert_eq!(keyboard.lone(0x61), character("a", Some("a")), "a half without its other one is dropped");
        assert_eq!(keyboard.lone(units[1]), None);
        assert_eq!(keyboard.lone(0x1b), None, "a control character is not typed");
        assert_eq!(keyboard.lone(0x20), Some(KeyPress { key: KeyName::Named("space"), text: Some(" ".into()) }));
    }
}
