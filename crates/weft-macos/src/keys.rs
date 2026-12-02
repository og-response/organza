//! Maps what AppKit sends a text input to weft's edit commands, and converts
//! between UTF-16 offsets (AppKit's) and byte offsets (weft's). Plain
//! functions, so they are tested without a window.

use weft::{EditCommand, Key, Motion};

/// The key that an AppKit command selector stands for, for [`Ui::key`]:
/// Escape is `cancelOperation:`. Other selectors give `None`.
pub fn key_for_selector(selector: &str) -> Option<Key> {
    (selector == "cancelOperation:").then(|| Key { name: "escape".into(), ..Default::default() })
}

/// The name a key has in `Key`: the names of the keys that have one, and
/// otherwise the shortcut key as [`crate::shortcut_key`] gives it.
pub fn key_name(key_code: u16, shortcut: &str) -> String {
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
        _ => return shortcut.to_string(),
    };
    named.to_string()
}

/// The edit that an AppKit text selector such as `moveWordLeft:` stands for.
/// Selectors that weft does not edit with, such as `insertBacktab:`, give `None`.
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
        "insertNewline" | "insertNewlineIgnoringFieldEditor" => EditCommand::Newline,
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

/// The command of a Command-key shortcut, given the key it is on: the
/// shortcut key as [`crate::shortcut_key`] gives it.
pub fn shortcut_command(key: &str) -> Option<EditCommand> {
    Some(match key {
        "a" => EditCommand::SelectAll,
        "c" => EditCommand::Copy,
        "x" => EditCommand::Cut,
        "v" => EditCommand::Paste,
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
    use weft::{EditCommand, Motion};

    use super::*;

    #[test]
    fn caret_selectors_move_and_the_modify_variants_extend() {
        assert_eq!(command_for_selector("moveLeft:"), Some(EditCommand::Move(Motion::Left, false)));
        assert_eq!(command_for_selector("moveLeftAndModifySelection:"), Some(EditCommand::Move(Motion::Left, true)));
        assert_eq!(command_for_selector("moveWordRightAndModifySelection:"), Some(EditCommand::Move(Motion::WordRight, true)));
        assert_eq!(command_for_selector("moveUp:"), Some(EditCommand::Move(Motion::Up, false)));
        assert_eq!(command_for_selector("moveDownAndModifySelection:"), Some(EditCommand::Move(Motion::Down, true)));
    }

    #[test]
    fn line_and_document_selectors_map_to_their_ends() {
        assert_eq!(command_for_selector("moveToBeginningOfLine:"), Some(EditCommand::Move(Motion::LineStart, false)));
        assert_eq!(command_for_selector("moveToLeftEndOfLine:"), Some(EditCommand::Move(Motion::LineStart, false)));
        assert_eq!(command_for_selector("moveToRightEndOfLineAndModifySelection:"), Some(EditCommand::Move(Motion::LineEnd, true)));
        assert_eq!(command_for_selector("moveToBeginningOfDocumentAndModifySelection:"), Some(EditCommand::Move(Motion::Start, true)));
        assert_eq!(command_for_selector("moveToEndOfDocument:"), Some(EditCommand::Move(Motion::End, false)));
    }

    #[test]
    fn control_keys_move_by_word_and_paragraph_and_delete_to_the_paragraph_ends() {
        assert_eq!(command_for_selector("moveForward:"), Some(EditCommand::Move(Motion::Right, false)));
        assert_eq!(command_for_selector("moveBackwardAndModifySelection:"), Some(EditCommand::Move(Motion::Left, true)));
        assert_eq!(command_for_selector("moveWordForward:"), Some(EditCommand::Move(Motion::WordRight, false)));
        assert_eq!(command_for_selector("moveWordBackwardAndModifySelection:"), Some(EditCommand::Move(Motion::WordLeft, true)));
        assert_eq!(command_for_selector("moveToBeginningOfParagraph:"), Some(EditCommand::Move(Motion::ParagraphStart, false)));
        assert_eq!(command_for_selector("moveToEndOfParagraphAndModifySelection:"), Some(EditCommand::Move(Motion::ParagraphEnd, true)));
        assert_eq!(command_for_selector("deleteToBeginningOfParagraph:"), Some(EditCommand::Delete(Motion::ParagraphStart)));
        assert_eq!(command_for_selector("deleteToEndOfParagraph:"), Some(EditCommand::Delete(Motion::ParagraphEnd)));
    }

    #[test]
    fn delete_and_newline_selectors_edit() {
        assert_eq!(command_for_selector("deleteBackward:"), Some(EditCommand::Delete(Motion::Left)));
        assert_eq!(command_for_selector("deleteForward:"), Some(EditCommand::Delete(Motion::Right)));
        assert_eq!(command_for_selector("deleteWordBackward:"), Some(EditCommand::Delete(Motion::WordLeft)));
        assert_eq!(command_for_selector("deleteToEndOfLine:"), Some(EditCommand::Delete(Motion::LineEnd)));
        assert_eq!(command_for_selector("insertNewline:"), Some(EditCommand::Newline));
        assert_eq!(command_for_selector("insertNewlineIgnoringFieldEditor:"), Some(EditCommand::Newline));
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
        assert_eq!(key_name(12, "q"), "q");
    }

    #[test]
    fn cancel_operation_is_the_escape_key_for_the_ui_and_other_selectors_are_not() {
        assert_eq!(key_for_selector("cancelOperation:").map(|k| k.name), Some("escape".to_string()));
        assert_eq!(key_for_selector("insertBacktab:"), None);
    }

    #[test]
    fn command_letters_select_copy_cut_and_paste() {
        assert_eq!(shortcut_command("a"), Some(EditCommand::SelectAll));
        assert_eq!(shortcut_command("c"), Some(EditCommand::Copy));
        assert_eq!(shortcut_command("x"), Some(EditCommand::Cut));
        assert_eq!(shortcut_command("v"), Some(EditCommand::Paste));
        assert_eq!(shortcut_command("z"), None);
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
}
