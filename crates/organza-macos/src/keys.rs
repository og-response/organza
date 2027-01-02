//! Maps what AppKit sends a text input to organza's edit commands, decides where
//! a key press goes first, and converts between UTF-16 offsets (AppKit's) and
//! byte offsets (organza's). Plain functions, so they are tested without a window.

use organza::{EditCommand, Key, KeyModifiers, Motion, PointerButton};

use crate::sys::appkit::NSEventModifierFlags;
use crate::sys::core_graphics::KeyboardType;

/// The US keyboard's characters by virtual key code, `0` where a code is no
/// character key.
const US_KEYS: &[u8; 48] = b"asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";

/// The key a shortcut matches. A key that types a non-Latin character, as
/// on a Russian or Greek layout, gives the US key at the same place, as
/// AppKit's Command shortcuts and GPUI do. Latin layouts keep their own
/// letters (`ö` stays `ö`), and arrows and other function keys pass through.
pub fn shortcut_key(chars: String, key_code: u16) -> String {
    let latin = |c: char| c <= '\u{24f}' || ('\u{1e00}'..='\u{1eff}').contains(&c);
    match US_KEYS.get(key_code as usize) {
        Some(&us) if us != 0 && !chars.chars().all(latin) => (us as char).to_string(),
        _ => chars,
    }
}

/// The modifiers of an event, as the page has them.
pub fn held(flags: NSEventModifierFlags) -> KeyModifiers {
    KeyModifiers {
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        option: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

/// The button that the system counts as `number`, apart from the left and the
/// right one. None for one with no use here.
pub fn extra_button(number: isize) -> Option<PointerButton> {
    match number {
        2 => Some(PointerButton::Middle),
        3 => Some(PointerButton::Back),
        4 => Some(PointerButton::Forward),
        _ => None,
    }
}

/// The key of a key press for [`Ui::key`]: its name and its modifiers. A press
/// with Command, Control or Option has the key that a shortcut matches, and any
/// other the character that it types, as on the other systems.
pub fn organza_key(chars: &str, key_code: u16, flags: NSEventModifierFlags) -> Key {
    let asks = [NSEventModifierFlags::Command, NSEventModifierFlags::Control, NSEventModifierFlags::Option];
    let typed = chars.to_string();
    let character =
        if asks.into_iter().any(|flag| flags.contains(flag)) { shortcut_key(typed, key_code) } else { typed };
    Key {
        name: key_name(key_code, &character),
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        option: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

/// The code of Help, and of Insert, which a keyboard for a PC has at that place.
pub const HELP: u16 = 114;

/// Whether the key with the code of [`HELP`] is Insert on a keyboard of this
/// type: on one that Apple did not make. Its Help key, if it has one, is Insert too.
pub fn has_insert(keyboard: KeyboardType) -> bool {
    use KeyboardType as Type;
    matches!(
        keyboard,
        Type::UnknownThirdPartyKbd | Type::ThirdPartyANSIKbd | Type::ThirdPartyISOKbd | Type::ThirdPartyJISKbd
    )
}

/// Where a key press goes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The focused input's text system, which types the key. It answers
    /// through the text input client, and the app does not see the key.
    TextSystem,
    /// [`Ui::key`], then [`App::key`](crate::App::key).
    Ui,
    /// [`Ui::key`], and the text system when the Ui leaves the key: Tab in a
    /// focused input.
    UiThenText,
}

/// Where a key press goes, given whether a text input has focus and whether
/// it holds a composition. Keys typed into the input go to the text system. A
/// Command key goes to the Ui and the app, except the editing keys, which
/// Command turns into line and document moves and which stay with the text
/// system. The function keys and Insert type nothing, so they go to the Ui and the
/// app too, but not during a composition: Japanese input turns one with them into
/// another script.
pub fn route(editing: bool, composing: bool, key: &Key) -> Route {
    match (editing, key.command) {
        (false, _) => Route::Ui,
        (true, _) if !composing && (is_function_key(&key.name) || key.name == "insert") => Route::Ui,
        (true, true) if is_editing_motion(&key.name) => Route::TextSystem,
        (true, true) => Route::Ui,
        (true, false) if key.name == "tab" => Route::UiThenText,
        (true, false) => Route::TextSystem,
    }
}

/// Whether `name` is `f1` to `f12`, and not the letter.
fn is_function_key(name: &str) -> bool {
    name.len() > 1 && name.starts_with('f')
}

/// The keys that move the caret or delete in a text input.
fn is_editing_motion(name: &str) -> bool {
    matches!(name, "left" | "right" | "up" | "down" | "home" | "end" | "backspace" | "delete" | "pageup" | "pagedown")
}

/// The key that an AppKit command selector stands for, for [`Ui::key`]:
/// Escape is `cancelOperation:`. Other selectors give `None`.
pub fn key_for_selector(selector: &str) -> Option<Key> {
    (selector == "cancelOperation:").then(|| Key { name: "escape".into(), ..Default::default() })
}

/// The name a key has in `Key`: the names of the keys that have one, and
/// otherwise `character`. For Insert, which has the code and the character of Help,
/// see [`has_insert`].
pub fn key_name(key_code: u16, character: &str) -> String {
    let named = match key_code {
        48 => "tab",
        36 | 76 => "enter",
        49 => "space",
        53 => "escape",
        51 => "backspace",
        117 => "delete",
        123 => "left",
        124 => "right",
        125 => "down",
        126 => "up",
        115 => "home",
        119 => "end",
        116 => "pageup",
        121 => "pagedown",
        122 => "f1",
        120 => "f2",
        99 => "f3",
        118 => "f4",
        96 => "f5",
        97 => "f6",
        98 => "f7",
        100 => "f8",
        101 => "f9",
        109 => "f10",
        103 => "f11",
        111 => "f12",
        _ => return character.to_string(),
    };
    named.to_string()
}

/// The edit that an AppKit text selector such as `moveWordLeft:` stands for.
/// Selectors that organza does not edit with, such as `insertBacktab:`, give `None`.
pub fn command_for_selector(selector: &str) -> Option<EditCommand> {
    let name = selector.strip_suffix(':')?;
    if let Some(base) = name.strip_suffix("AndModifySelection") {
        return motion_for(base).map(|motion| EditCommand::Move(motion, true));
    }
    if let Some(motion) = motion_for(name) {
        return Some(EditCommand::Move(motion, false));
    }
    Some(match name {
        "deleteBackward" => EditCommand::Delete(Motion::Left),
        "deleteForward" => EditCommand::Delete(Motion::Right),
        "deleteWordBackward" => EditCommand::Delete(Motion::WordLeft),
        "deleteWordForward" => EditCommand::Delete(Motion::WordRight),
        "deleteToBeginningOfLine" => EditCommand::Delete(Motion::LineStart),
        "deleteToEndOfLine" => EditCommand::Delete(Motion::LineEnd),
        "deleteToBeginningOfParagraph" => EditCommand::Delete(Motion::ParagraphStart),
        "deleteToEndOfParagraph" => EditCommand::Delete(Motion::ParagraphEnd),
        "insertNewline" => EditCommand::Enter,
        "insertNewlineIgnoringFieldEditor" => EditCommand::LineBreak,
        "insertTab" => EditCommand::Insert("\t".into()),
        "selectAll" => EditCommand::SelectAll,
        _ => return None,
    })
}

/// The motion of a move selector, without its `AndModifySelection` suffix.
fn motion_for(name: &str) -> Option<Motion> {
    Some(match name {
        "moveLeft" | "moveBackward" => Motion::Left,
        "moveRight" | "moveForward" => Motion::Right,
        "moveUp" => Motion::Up,
        "moveDown" => Motion::Down,
        "moveWordLeft" | "moveWordBackward" => Motion::WordLeft,
        "moveWordRight" | "moveWordForward" => Motion::WordRight,
        "moveToBeginningOfLine" | "moveToLeftEndOfLine" => Motion::LineStart,
        "moveToEndOfLine" | "moveToRightEndOfLine" => Motion::LineEnd,
        "moveToBeginningOfDocument" => Motion::Start,
        "moveToEndOfDocument" => Motion::End,
        "moveToBeginningOfParagraph" => Motion::ParagraphStart,
        "moveToEndOfParagraph" => Motion::ParagraphEnd,
        _ => return None,
    })
}

/// The command of a Command-key shortcut, given the key it is on and whether
/// Shift is held: the shortcut key as [`crate::shortcut_key`] gives it. Shift
/// makes Command-Z a redo, and it is not part of the other shortcuts. The key
/// is compared without case, as Shift makes it upper case on a Latin layout.
pub fn shortcut_command(key: &str, shift: bool) -> Option<EditCommand> {
    Some(match (key.to_ascii_lowercase().as_str(), shift) {
        ("z", false) => EditCommand::Undo,
        ("z", true) => EditCommand::Redo,
        ("a", false) => EditCommand::SelectAll,
        ("c", false) => EditCommand::Copy,
        ("x", false) => EditCommand::Cut,
        ("v", false) => EditCommand::Paste,
        _ => return None,
    })
}

/// The byte offset of the UTF-16 offset `units` in `text`. An offset past
/// the end is the end, and one inside a character is that character's start.
pub fn utf16_to_byte(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (byte, c) in text.char_indices() {
        if seen + c.len_utf16() > units {
            return byte;
        }
        seen += c.len_utf16();
    }
    text.len()
}

/// The UTF-16 offset of the byte offset `byte` in `text`. An offset past the
/// end is the end, and one inside a character is that character's start.
pub fn byte_to_utf16(text: &str, byte: usize) -> usize {
    let end = (0..=byte.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    text[..end].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, Motion};

    use super::*;

    #[test]
    fn the_page_has_the_modifiers_of_the_event() {
        let flags = NSEventModifierFlags::Shift | NSEventModifierFlags::Command | NSEventModifierFlags::CapsLock;
        assert_eq!(held(flags), KeyModifiers { shift: true, command: true, ..Default::default() });
        assert_eq!(held(flags), organza_key("a", 0, flags).modifiers());
        assert_eq!(held(NSEventModifierFlags::EMPTY), KeyModifiers::default());
    }

    #[test]
    fn caret_selectors_move_and_the_modify_variants_extend() {
        assert_eq!(command_for_selector("moveLeft:"), Some(EditCommand::Move(Motion::Left, false)));
        assert_eq!(command_for_selector("moveLeftAndModifySelection:"), Some(EditCommand::Move(Motion::Left, true)));
        assert_eq!(
            command_for_selector("moveWordRightAndModifySelection:"),
            Some(EditCommand::Move(Motion::WordRight, true))
        );
        assert_eq!(command_for_selector("moveUp:"), Some(EditCommand::Move(Motion::Up, false)));
        assert_eq!(command_for_selector("moveDownAndModifySelection:"), Some(EditCommand::Move(Motion::Down, true)));
    }

    #[test]
    fn line_and_document_selectors_map_to_their_ends() {
        assert_eq!(command_for_selector("moveToBeginningOfLine:"), Some(EditCommand::Move(Motion::LineStart, false)));
        assert_eq!(command_for_selector("moveToLeftEndOfLine:"), Some(EditCommand::Move(Motion::LineStart, false)));
        assert_eq!(
            command_for_selector("moveToRightEndOfLineAndModifySelection:"),
            Some(EditCommand::Move(Motion::LineEnd, true))
        );
        assert_eq!(
            command_for_selector("moveToBeginningOfDocumentAndModifySelection:"),
            Some(EditCommand::Move(Motion::Start, true))
        );
        assert_eq!(command_for_selector("moveToEndOfDocument:"), Some(EditCommand::Move(Motion::End, false)));
    }

    #[test]
    fn control_keys_move_by_word_and_paragraph_and_delete_to_the_paragraph_ends() {
        assert_eq!(command_for_selector("moveForward:"), Some(EditCommand::Move(Motion::Right, false)));
        assert_eq!(
            command_for_selector("moveBackwardAndModifySelection:"),
            Some(EditCommand::Move(Motion::Left, true))
        );
        assert_eq!(command_for_selector("moveWordForward:"), Some(EditCommand::Move(Motion::WordRight, false)));
        assert_eq!(
            command_for_selector("moveWordBackwardAndModifySelection:"),
            Some(EditCommand::Move(Motion::WordLeft, true))
        );
        assert_eq!(
            command_for_selector("moveToBeginningOfParagraph:"),
            Some(EditCommand::Move(Motion::ParagraphStart, false))
        );
        assert_eq!(
            command_for_selector("moveToEndOfParagraphAndModifySelection:"),
            Some(EditCommand::Move(Motion::ParagraphEnd, true))
        );
        assert_eq!(
            command_for_selector("deleteToBeginningOfParagraph:"),
            Some(EditCommand::Delete(Motion::ParagraphStart))
        );
        assert_eq!(command_for_selector("deleteToEndOfParagraph:"), Some(EditCommand::Delete(Motion::ParagraphEnd)));
    }

    #[test]
    fn delete_and_newline_selectors_edit() {
        assert_eq!(command_for_selector("deleteBackward:"), Some(EditCommand::Delete(Motion::Left)));
        assert_eq!(command_for_selector("deleteForward:"), Some(EditCommand::Delete(Motion::Right)));
        assert_eq!(command_for_selector("deleteWordBackward:"), Some(EditCommand::Delete(Motion::WordLeft)));
        assert_eq!(command_for_selector("deleteToEndOfLine:"), Some(EditCommand::Delete(Motion::LineEnd)));
        assert_eq!(command_for_selector("insertNewline:"), Some(EditCommand::Enter));
        assert_eq!(command_for_selector("insertNewlineIgnoringFieldEditor:"), Some(EditCommand::LineBreak));
        assert_eq!(command_for_selector("selectAll:"), Some(EditCommand::SelectAll));
    }

    #[test]
    fn other_selectors_are_ignored() {
        assert_eq!(command_for_selector("insertBacktab:"), None);
        assert_eq!(command_for_selector("undo:"), None);
        assert_eq!(command_for_selector("moveLeft"), None);
        assert_eq!(command_for_selector("deleteBackwardAndModifySelection:"), None);
    }

    #[test]
    fn a_tab_in_a_multi_line_input_inserts_a_tab() {
        assert_eq!(command_for_selector("insertTab:"), Some(EditCommand::Insert("\t".into())));
    }

    #[test]
    fn named_keys_have_their_names_and_other_keys_keep_the_shortcut_key() {
        assert_eq!(key_name(48, "\t"), "tab");
        assert_eq!(key_name(36, "\r"), "enter");
        assert_eq!(key_name(76, "\r"), "enter");
        assert_eq!(key_name(49, " "), "space");
        assert_eq!(key_name(53, "\u{1b}"), "escape");
        assert_eq!(key_name(51, "\u{7f}"), "backspace");
        assert_eq!(key_name(117, "\u{f728}"), "delete");
        assert_eq!(key_name(123, "\u{f702}"), "left");
        assert_eq!(key_name(124, "\u{f703}"), "right");
        assert_eq!(key_name(125, "\u{f701}"), "down");
        assert_eq!(key_name(126, "\u{f700}"), "up");
        assert_eq!(key_name(115, "\u{f729}"), "home");
        assert_eq!(key_name(119, "\u{f72b}"), "end");
        assert_eq!(key_name(116, "\u{f72c}"), "pageup");
        assert_eq!(key_name(121, "\u{f72d}"), "pagedown");
        assert_eq!(key_name(114, "\u{f746}"), "\u{f746}", "Help");
        assert_eq!(key_name(12, "q"), "q");
    }

    #[test]
    fn a_function_key_has_its_name_and_reaches_the_app_from_a_focused_input() {
        let codes = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
        for (code, number) in codes.into_iter().zip(1..) {
            let name = key_name(code, "\u{f704}");
            assert_eq!(name, format!("f{number}"));
            assert_eq!(route(true, false, &press(&name, false)), Route::Ui, "{name}");
        }
        assert_eq!(route(true, false, &press("f", false)), Route::TextSystem);
        assert_eq!(route(true, true, &press("f7", false)), Route::TextSystem, "a composition has a use for it");
    }

    #[test]
    fn cancel_operation_is_the_escape_key_for_the_ui_and_other_selectors_are_not() {
        assert_eq!(key_for_selector("cancelOperation:").map(|k| k.name), Some("escape".to_string()));
        assert_eq!(key_for_selector("insertBacktab:"), None);
    }

    #[test]
    fn command_letters_select_copy_cut_and_paste() {
        assert_eq!(shortcut_command("a", false), Some(EditCommand::SelectAll));
        assert_eq!(shortcut_command("c", false), Some(EditCommand::Copy));
        assert_eq!(shortcut_command("x", false), Some(EditCommand::Cut));
        assert_eq!(shortcut_command("v", false), Some(EditCommand::Paste));
        assert_eq!(shortcut_command("q", false), None);
    }

    #[test]
    fn command_z_undoes_and_with_shift_redoes_whatever_the_case() {
        assert_eq!(shortcut_command("z", false), Some(EditCommand::Undo));
        assert_eq!(shortcut_command("z", true), Some(EditCommand::Redo));
        assert_eq!(shortcut_command("Z", true), Some(EditCommand::Redo));
        assert_eq!(shortcut_command("Z", false), Some(EditCommand::Undo));
    }

    #[test]
    fn shift_does_not_make_the_other_letters_edits() {
        assert_eq!(shortcut_command("a", true), None);
        assert_eq!(shortcut_command("v", true), None);
    }

    #[test]
    fn a_non_latin_layout_undoes_on_the_z_key_too() {
        assert_eq!(shortcut_command(&shortcut_key("\u{44f}".into(), 6), false), Some(EditCommand::Undo));
        assert_eq!(shortcut_command(&shortcut_key("\u{42f}".into(), 6), true), Some(EditCommand::Redo));
    }

    #[test]
    fn utf16_offsets_count_surrogate_pairs_as_two_units() {
        let text = "a\u{1F600}b";
        assert_eq!(utf16_to_byte(text, 0), 0);
        assert_eq!(utf16_to_byte(text, 1), 1);
        assert_eq!(utf16_to_byte(text, 3), 5);
        assert_eq!(utf16_to_byte(text, 4), 6);
        assert_eq!(utf16_to_byte(text, 99), 6);
    }

    #[test]
    fn a_utf16_offset_inside_a_character_rounds_down_to_its_start() {
        assert_eq!(utf16_to_byte("a\u{1F600}b", 2), 1);
    }

    #[test]
    fn byte_offsets_convert_back_to_utf16() {
        let text = "a\u{1F600}b";
        assert_eq!(byte_to_utf16(text, 0), 0);
        assert_eq!(byte_to_utf16(text, 1), 1);
        assert_eq!(byte_to_utf16(text, 5), 3);
        assert_eq!(byte_to_utf16(text, 6), 4);
        assert_eq!(byte_to_utf16(text, 99), 4);
    }

    #[test]
    fn a_byte_offset_inside_a_character_is_that_characters_start() {
        assert_eq!(byte_to_utf16("\u{e9}x", 1), 0);
        assert_eq!(utf16_to_byte("\u{e9}x", 1), 2);
    }

    fn press(name: &str, command: bool) -> Key {
        Key { name: name.into(), command, ..Default::default() }
    }

    #[test]
    fn a_press_has_the_letter_that_it_types_and_a_shortcut_the_latin_one() {
        use NSEventModifierFlags as Flags;
        let name = |chars: &str, flags| organza_key(chars, 12, flags).name;
        assert_eq!(name("\u{439}", Flags::EMPTY), "\u{439}");
        assert_eq!(name("\u{419}", Flags::Shift), "\u{419}");
        assert_eq!(name("\u{439}", Flags::CapsLock), "\u{439}");
        for flags in [Flags::Command, Flags::Control, Flags::Option, Flags::Command | Flags::Shift] {
            assert_eq!(name("\u{439}", flags), "q");
        }
        assert_eq!(organza_key("\u{f702}", 123, Flags::EMPTY).name, "left");
    }

    #[test]
    fn a_non_latin_layout_gives_the_us_key_and_latin_layouts_keep_theirs() {
        assert_eq!(shortcut_key("\u{439}".into(), 12), "q");
        assert_eq!(shortcut_key("\u{43a}".into(), 15), "r");
        assert_eq!(shortcut_key("\u{445}".into(), 33), "[");
        assert_eq!(shortcut_key("q".into(), 12), "q");
        assert_eq!(shortcut_key("o".into(), 1), "o");
        assert_eq!(shortcut_key("ö".into(), 41), "ö");
        assert_eq!(shortcut_key("6".into(), 22), "6");
        assert_eq!(shortcut_key("\u{f701}".into(), 125), "\u{f701}");
        assert_eq!(shortcut_key("\r".into(), 36), "\r");
    }

    #[test]
    fn with_nothing_focused_every_key_goes_to_the_ui_first() {
        assert_eq!(route(false, false, &press("a", false)), Route::Ui);
        assert_eq!(route(false, false, &press("s", true)), Route::Ui);
        assert_eq!(route(false, false, &press("left", true)), Route::Ui);
    }

    #[test]
    fn the_extra_buttons_have_names_and_one_with_no_use_is_none() {
        use PointerButton::*;
        assert_eq!([2, 3, 4, 5].map(extra_button), [Some(Middle), Some(Back), Some(Forward), None]);
    }

    #[test]
    fn a_key_typed_into_a_focused_input_goes_to_the_text_system() {
        assert_eq!(route(true, false, &press("a", false)), Route::TextSystem);
        assert_eq!(route(true, false, &press("space", false)), Route::TextSystem);
        assert_eq!(route(true, false, &press("escape", false)), Route::TextSystem);
    }

    #[test]
    fn a_keyboard_that_apple_did_not_make_has_insert_at_the_place_of_help() {
        // 34 and 91 are keyboards of Apple, and 0 is that of an event without one.
        let types = [0, 2, 3, 4, 34, 39, 40, 41, 42, 43, 91];
        assert_eq!(
            types.map(|keyboard| has_insert(KeyboardType(keyboard))),
            types.map(|n| [3, 40, 41, 42].contains(&n))
        );
    }

    #[test]
    fn insert_goes_to_the_app_from_a_focused_input_whatever_is_held_but_not_while_it_composes() {
        for (shift, control, command) in
            [(false, false, false), (true, false, false), (false, true, false), (false, false, true)]
        {
            let key = Key { shift, control, ..press("insert", command) };
            assert_eq!(route(true, false, &key), Route::Ui, "{key}");
        }
        assert_eq!(route(true, true, &press("insert", false)), Route::TextSystem);
    }

    #[test]
    fn tab_in_a_focused_input_goes_to_the_ui_and_then_the_text_system() {
        assert_eq!(route(true, false, &press("tab", false)), Route::UiThenText);
    }

    #[test]
    fn a_command_key_in_a_focused_input_goes_to_the_ui_not_the_text_system() {
        assert_eq!(route(true, false, &press("s", true)), Route::Ui);
        assert_eq!(route(true, false, &press("z", true)), Route::Ui);
    }

    #[test]
    fn command_motions_in_a_focused_input_stay_with_the_text_system() {
        for name in ["left", "right", "up", "down", "home", "end", "backspace", "delete", "pageup", "pagedown"] {
            assert_eq!(route(true, false, &press(name, true)), Route::TextSystem, "{name}");
        }
    }

    #[test]
    fn option_and_shift_keys_are_typed_into_a_focused_input() {
        let option = Key { name: "a".into(), option: true, ..Default::default() };
        let shift = Key { name: "a".into(), shift: true, ..Default::default() };
        assert_eq!(route(true, false, &option), Route::TextSystem);
        assert_eq!(route(true, false, &shift), Route::TextSystem);
    }
}

#[cfg(test)]
mod props {
    use super::*;

    // f6da4ed: a key that types a non-Latin letter did nothing as a shortcut.
    #[test]
    fn a_shortcut_key_is_the_us_key_at_its_place_for_non_latin_text_and_the_text_for_the_rest() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % u64::from(n)) as u32
        };
        for _ in 0..2000 {
            let code = next(60) as u16;
            let (non_latin, latin) = (
                char::from_u32(0x0370 + next(0x300)).unwrap().to_string(),
                char::from_u32(0x20 + next(0x1d0)).unwrap().to_string(),
            );
            let us = US_KEYS.get(code as usize).copied().filter(|&c| c != 0);
            let want = us.map_or(non_latin.clone(), |c| (c as char).to_string());
            assert_eq!(shortcut_key(non_latin.clone(), code), want, "{non_latin:?} on key {code}");
            assert_eq!(shortcut_key(latin.clone(), code), latin, "{latin:?} on key {code}");
        }
    }
}
