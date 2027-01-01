//! The keys of a keyboard on Android, by their numbers in `KeyEvent`.

use organza_shell::{KeyName, KeyPress, Modifiers};

/// The key at the bottom of the screen that leads back.
pub const BACK: i32 = 4;

/// The modifier keys in the bits of `held`: 1 for shift, 2 for control, 4 for alt.
pub fn modifiers(held: i32) -> Modifiers {
    Modifiers { shift: held & 1 != 0, control: held & 2 != 0, alt: held & 4 != 0 }
}

/// The key with this number, and the character that it types when it types one. `None` for a key that the page has no
/// name for.
pub fn key_of(code: i32, character: i32, modifiers: Modifiers) -> Option<KeyPress> {
    const F: [&str; 12] = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"];
    let name = match code {
        // Leads back in the page first: it closes what is open there.
        BACK | 111 => "escape",
        19 => "up",
        20 => "down",
        21 => "left",
        22 => "right",
        61 => "tab",
        62 => "space",
        66 | 160 => "enter",
        67 => "backspace",
        92 => "pageup",
        93 => "pagedown",
        112 => "delete",
        122 => "home",
        123 => "end",
        124 => "insert",
        131..=142 => F[(code - 131) as usize],
        _ => {
            // Above this a character waits for the one that it goes with.
            let character = u32::try_from(character).ok().and_then(char::from_u32).filter(|c| !c.is_control())?;
            let text = (!modifiers.control).then(|| character.into());
            return Some(KeyPress { key: KeyName::Character(character.into()), text });
        }
    };
    Some(KeyPress { key: KeyName::Named(name), text: (name == "space").then(|| " ".into()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_named_or_types_its_character() {
        let name =
            |code, character, held| key_of(code, character, modifiers(held)).map(|press| (press.key, press.text));
        let named = |name| Some((KeyName::Named(name), None));
        assert_eq!(name(21, 0, 0), named("left"));
        assert_eq!(name(142, 0, 0), named("f12"));
        assert_eq!(name(124, 0, 0), named("insert"));
        assert_eq!(name(BACK, 0, 0), named("escape"));
        assert_eq!(name(62, 32, 0), Some((KeyName::Named("space"), Some(" ".into()))));
        assert_eq!(name(36, 'H' as i32, 1), Some((KeyName::Character("H".into()), Some("H".into()))));
        assert_eq!(name(29, 'a' as i32, 2), Some((KeyName::Character("a".into()), None)));
        assert_eq!(name(59, 0, 1), None, "shift alone");
        // The accent of a key that waits: `KeyCharacterMap.COMBINING_ACCENT` is the highest bit.
        assert_eq!(name(75, i32::MIN | 0x301, 0), None);
    }
}
