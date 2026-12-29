//! The keys of the user, as the page knows them.

use organza_shell::{KeyName, KeyPress, Modifiers};

use crate::sys::xkb::{Board, Composed, Held, Layout, Xkb};

/// How the numbers of the keys differ between the kernel, whose own a compositor gives, and the layouts.
pub const FIRST_CODE: u32 = 8;

/// The keyboard, once the system said what layouts it has.
pub struct Keyboard {
    board: Option<Board>,
}

/// The names of the keys above the digits, from the first.
const FUNCTION_KEYS: [&str; 12] = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"];

/// The name that Organza has for the key that `symbol` stands for: see `xkbcommon-keysyms.h`.
fn named(symbol: u32) -> Option<&'static str> {
    Some(match symbol {
        0xff0d | 0xff8d => "enter",
        // With Shift it is another one.
        0xff09 | 0xfe20 | 0xff89 => "tab",
        0x20 | 0xff80 => "space",
        0xff1b => "escape",
        0xff51 | 0xff96 => "left",
        0xff53 | 0xff98 => "right",
        0xff52 | 0xff97 => "up",
        0xff54 | 0xff99 => "down",
        0xff08 => "backspace",
        0xffff | 0xff9f => "delete",
        0xff50 | 0xff95 => "home",
        0xff57 | 0xff9c => "end",
        0xff55 | 0xff9a => "pageup",
        0xff56 | 0xff9b => "pagedown",
        0xffbe..=0xffc9 => FUNCTION_KEYS[(symbol - 0xffbe) as usize],
        _ => return None,
    })
}

/// The Latin letter or digit of the key `code` on a keyboard of the US. Keys that are neither give none.
fn latin_at(code: u32) -> Option<char> {
    let rows = [(10, "1234567890"), (24, "qwertyuiop"), (38, "asdfghjkl"), (52, "zxcvbnm")];
    let (first, row) = rows.into_iter().rfind(|&(first, _)| first <= code)?;
    row.chars().nth((code - first) as usize)
}

/// The name of a key that types `text`. With Control held and no Alt, a character that is
/// not ASCII (a Cyrillic or Greek letter, say) is replaced by the Latin letter at
/// the key's place, so shortcuts such as Control-C match on every layout.
fn character(text: String, code: u32, held: Modifiers) -> KeyName {
    let latin = (held.control && !held.alt && !text.is_ascii()).then(|| latin_at(code)).flatten();
    let is_upper = text.chars().next().is_some_and(char::is_uppercase);
    KeyName::Character(match latin {
        Some(letter) if is_upper => letter.to_ascii_uppercase().to_string(),
        Some(letter) => letter.to_string(),
        None => text,
    })
}

impl Keyboard {
    /// A keyboard without layouts. Without `libxkbcommon` it never types anything.
    pub fn new() -> Keyboard {
        Keyboard { board: Xkb::new().map(Board::new) }
    }

    /// Takes the layouts that `make` finds. Those before stay when it finds none.
    pub fn set(&mut self, make: impl FnOnce(&Xkb) -> Option<Layout>) {
        if let Some(board) = &mut self.board
            && let Some(layout) = make(board.xkb())
        {
            board.set(Some(layout));
        }
    }

    /// The user holds other keys. Gives those that the page knows.
    pub fn hold(&mut self, held: Held) -> Modifiers {
        if let Some(board) = &mut self.board {
            board.hold(held);
        }
        self.held()
    }

    /// The modifier keys that are held.
    pub fn held(&self) -> Modifiers {
        let is_held = |name| self.board.as_ref().is_some_and(|board| board.is_held(name));
        Modifiers { shift: is_held(c"Shift"), control: is_held(c"Control"), alt: is_held(c"Mod1") }
    }

    /// The press of the key `code`. `None` when it types nothing and has no name, or is a part of a sequence of keys
    /// that types one character.
    pub fn press(&mut self, code: u32) -> Option<KeyPress> {
        let held = self.held();
        let board = self.board.as_mut()?;
        let symbol = board.symbol(code);
        match board.compose(symbol) {
            Composed::Pending => return None,
            Composed::Text(text) => {
                return Some(KeyPress { key: KeyName::Character(text.clone()), text: Some(text) });
            }
            Composed::Nothing => {}
        }
        let text = board.text(code);
        if let Some(name) = named(symbol) {
            return Some(KeyPress { key: KeyName::Named(name), text });
        }
        // The text has a control character while Control is held, and the symbol does not.
        let key = character(board.xkb().character(symbol)?, code, held);
        Some(KeyPress { key, text })
    }

    /// Whether the key `code` goes on while it is held.
    pub fn repeats(&self, code: u32) -> bool {
        self.board.as_ref().is_some_and(|board| board.repeats(code))
    }

    /// The keyboard went to another window: a sequence that was under way is over.
    pub fn leave(&mut self) {
        if let Some(board) = &mut self.board {
            board.hold(Held::default());
            board.stop_composing();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u32 = 1;
    const CONTROL: u32 = 4;
    const ALT: u32 = 8;

    /// A keyboard with the layouts of the US and of Russia.
    fn keyboard() -> Keyboard {
        let mut keyboard = Keyboard::new();
        keyboard.set(|xkb| Some(xkb.named("us,ru").expect("the layouts of the system")));
        keyboard
    }

    fn press(keyboard: &mut Keyboard, depressed: u32, layout: u32, code: u32) -> (String, Option<String>) {
        keyboard.hold(Held { depressed, layouts: [0, 0, layout], ..Held::default() });
        let press = keyboard.press(code).expect("a press");
        let name = match press.key {
            KeyName::Named(name) => format!("<{name}>"),
            KeyName::Character(text) => text,
        };
        (name, press.text)
    }

    #[test]
    fn keys_type_what_the_layout_says() {
        let mut keyboard = keyboard();
        let some = |text: &str| Some(text.to_string());
        assert_eq!(press(&mut keyboard, 0, 0, 54), ("c".into(), some("c")));
        assert_eq!(press(&mut keyboard, SHIFT, 0, 54), ("C".into(), some("C")));
        assert_eq!(press(&mut keyboard, 0, 1, 54), ("\u{441}".into(), some("\u{441}")));
        assert_eq!(press(&mut keyboard, 0, 0, 65), ("<space>".into(), some(" ")));
        assert_eq!(press(&mut keyboard, 0, 0, 113).0, "<left>");
        assert_eq!(press(&mut keyboard, SHIFT, 0, 23).0, "<tab>");
        assert_eq!([67, 71, 96].map(|code| press(&mut keyboard, 0, 0, code).0), ["<f1>", "<f5>", "<f12>"]);
        assert!(keyboard.press(50).is_none(), "Shift itself is no key of the page");
    }

    #[test]
    fn a_shortcut_has_the_latin_letter_of_its_key_on_every_layout() {
        let mut keyboard = keyboard();
        for layout in [0, 1] {
            assert_eq!(press(&mut keyboard, CONTROL, layout, 54).0, "c");
            assert_eq!(press(&mut keyboard, CONTROL | SHIFT, layout, 52).0, "Z");
        }
        assert_eq!(press(&mut keyboard, CONTROL | ALT, 1, 54).0, "\u{441}");
        assert_eq!(keyboard.held(), Modifiers { shift: false, control: true, alt: true });
        keyboard.leave();
        assert_eq!(keyboard.held(), Modifiers::default());
    }

    #[test]
    fn letters_go_on_while_they_are_held_and_modifiers_do_not() {
        let keyboard = keyboard();
        assert!(keyboard.repeats(54) && !keyboard.repeats(50));
    }

    #[test]
    fn the_latin_letter_at_a_place_is_the_one_a_us_layout_has() {
        let at = |codes: [u32; 6]| codes.map(latin_at);
        assert_eq!(at([10, 19, 24, 38, 46, 54]), ['1', '0', 'q', 'a', 'l', 'c'].map(Some));
        assert_eq!(at([9, 20, 34, 47, 59, 113]), [None; 6]);
    }
}
