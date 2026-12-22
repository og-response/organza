//! The scripts of simple text: Latin, Greek and Cyrillic.

/// The script of a character that the fast path knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    /// That of the letters near it.
    Common,
    /// The Latin letters.
    Latin,
    /// The Greek ones.
    Greek,
    /// The Cyrillic ones.
    Cyrillic,
}

impl Script {
    /// Every script, in the order of their numbers, each with its tag in the tables of a font.
    pub const TAGS: [[u8; 4]; 4] = [*b"DFLT", *b"latn", *b"grek", *b"cyrl"];

    /// The script of the first letter of `units`, which are of one script.
    pub fn of_run(units: &[u16]) -> Script {
        let own = |&unit: &u16| char::from_u32(unit.into()).and_then(Script::of).filter(|&s| s != Script::Common);
        units.iter().find_map(own).unwrap_or(Script::Common)
    }

    /// The script of a fast character. `None` for a Coptic letter and the places of Greek with no character.
    pub fn of(c: char) -> Option<Script> {
        match c as u32 {
            0..=0x40 | 0x5B..=0x60 | 0x7B..=0xA9 => Some(Script::Common),
            0x41..=0x5A | 0x61..=0x7A | 0xAA | 0xBA | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x24F => Some(Script::Latin),
            0x374 | 0x37E | 0x385 | 0x387 => Some(Script::Common),
            0x378..=0x379 | 0x380..=0x383 | 0x38B | 0x38D | 0x3A2 | 0x3E2..=0x3EF => None,
            0x370..=0x3FF => Some(Script::Greek),
            0x400..=0x4FF => Some(Script::Cyrillic),
            _ => Some(Script::Common),
        }
    }
}
