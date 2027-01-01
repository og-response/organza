//! Maps the keys a platform reports to organza's keys and edit commands. Plain
//! functions with no window, so they are tested headless. Control is the main
//! shortcut key: the page and the app see it as Command, as on macOS.

use organza::{EditCommand, Key, KeyModifiers, Motion, Ui};

use crate::shell::{KeyName, KeyPress, Modifiers};

/// The letters and digits of a US keyboard, each row with the scan code of its first key.
const LETTERS: [(usize, &[u8]); 4] =
    [(0x02, b"1234567890"), (0x10, b"qwertyuiop"), (0x1e, b"asdfghjkl"), (0x2c, b"zxcvbnm")];

/// The signs beside them: without Shift, and with it.
const SIGNS: [(usize, &[u8], &[u8]); 5] =
    [(0x0c, b"-=", b"_+"), (0x1a, b"[]", b"{}"), (0x27, b";'`", b":\"~"), (0x2b, b"\\", b"|"), (0x33, b",./", b"<>?")];

/// The character that names a key while Control is held: the `text` that the
/// layout types, or what a US keyboard has at `scan`, the scan code of the key.
/// So Control-C and Control-comma work on a Cyrillic or Greek layout too.
///
/// At the place of a letter or a digit all but ASCII is replaced, such as the
/// `é` that France has at the place of 2. At the place of a sign a Latin letter
/// stays, such as the `ö` that Germany has at the place of the semicolon.
pub fn shortcut_character(text: String, scan: usize, shift: bool) -> String {
    let is_latin = |c: char| c <= '\u{24f}' || ('\u{1e00}'..='\u{1eff}').contains(&c);
    let letter = LETTERS.iter().find_map(|(first, row)| row.get(scan.checked_sub(*first)?));
    let sign = SIGNS.iter().find_map(|(first, plain, shifted)| {
        let row = if shift { shifted } else { plain };
        row.get(scan.checked_sub(*first)?)
    });
    let us = match (letter, sign) {
        (Some(letter), _) if !text.is_ascii() => {
            let is_upper = text.starts_with(char::is_uppercase);
            if is_upper { letter.to_ascii_uppercase() } else { *letter }
        }
        (_, Some(sign)) if !text.chars().all(is_latin) => *sign,
        _ => return text,
    };
    char::from(us).to_string()
}

/// Whether the press is AltGr: Control and Alt held with text that is typed
/// (not a control character). AltGr types; it is not a shortcut.
fn is_altgr(press: &KeyPress, modifiers: Modifiers) -> bool {
    modifiers.control && modifiers.alt && typed(press).is_some()
}

/// The text the press types: its text when it is not empty and has no control character.
fn typed(press: &KeyPress) -> Option<&str> {
    let text = press.text.as_deref()?;
    (!text.is_empty() && !text.chars().any(char::is_control)).then_some(text)
}

/// The name of the key as a string: the name of a named key, or the character.
fn name_of(key: &KeyName) -> &str {
    match key {
        KeyName::Named(name) => name,
        KeyName::Character(text) => text,
    }
}

/// The modifiers as the page has them. Control becomes Command.
pub fn held(modifiers: Modifiers) -> KeyModifiers {
    KeyModifiers { shift: modifiers.shift, control: false, option: modifiers.alt, command: modifiers.control }
}

/// The organza key of a press with `modifiers`. Control becomes Command. AltGr is neither that nor Option.
pub fn organza_key(press: &KeyPress, modifiers: Modifiers) -> Key {
    let shortcut = !is_altgr(press, modifiers);
    Key {
        name: name_of(&press.key).to_string(),
        shift: modifiers.shift,
        control: false,
        option: modifiers.alt && shortcut,
        command: modifiers.control && shortcut,
    }
}

/// Gives a press to the text that has the keyboard: it edits the focused input or types into it, unless the input has
/// [`organza::El::keys_first`] and its handler uses the key. Without an input, copy and select all act on the text
/// selected on the page. Returns whether the press was used. One that was not is a key for the page: see
/// [`organza_key`].
pub fn edit_by_key(ui: &mut Ui, press: &KeyPress, modifiers: Modifiers) -> bool {
    if ui.key_first(&organza_key(press, modifiers)) {
        return true;
    }
    if ui.focused_input().is_some() {
        if let Some(command) = edit_command(press, modifiers) {
            ui.edit(command);
            return true;
        }
        if let Some(text) = typed_text(press, modifiers) {
            ui.edit(EditCommand::Insert(text));
            return true;
        }
    }
    if let Some(command) = edit_command(press, modifiers).filter(|command| ui.takes_edit(command)) {
        ui.edit(command);
        return true;
    }
    false
}

/// The text to insert for a press into a focused input, if it types one.
/// Control shortcuts type nothing, and neither do control characters.
pub fn typed_text(press: &KeyPress, modifiers: Modifiers) -> Option<String> {
    if modifiers.control && !is_altgr(press, modifiers) {
        return None;
    }
    typed(press).map(str::to_string)
}

/// The edit that a press makes in a focused input, if any. Page Up and Page
/// Down are not edits: they go to the Ui.
pub fn edit_command(press: &KeyPress, modifiers: Modifiers) -> Option<EditCommand> {
    if press.key == KeyName::Named("insert") {
        return insert_edit(modifiers, cfg!(target_vendor = "apple"));
    }
    if modifiers.control && !is_altgr(press, modifiers) {
        return control_edit(name_of(&press.key), modifiers.shift);
    }
    let shift = modifiers.shift;
    Some(match name_of(&press.key) {
        "left" => EditCommand::Move(Motion::Left, shift),
        "right" => EditCommand::Move(Motion::Right, shift),
        "up" => EditCommand::Move(Motion::Up, shift),
        "down" => EditCommand::Move(Motion::Down, shift),
        "home" => EditCommand::Move(Motion::LineStart, shift),
        "end" => EditCommand::Move(Motion::LineEnd, shift),
        "backspace" => EditCommand::Delete(Motion::Left),
        "delete" => EditCommand::Delete(Motion::Right),
        "enter" if shift => EditCommand::LineBreak,
        "enter" => EditCommand::Enter,
        _ => return None,
    })
}

/// The edit of Insert: with Control it copies and with Shift it pastes, but not
/// on a system of Apple. Alone it is none, and goes to the Ui.
fn insert_edit(held: Modifiers, apple: bool) -> Option<EditCommand> {
    match (held.control, held.shift) {
        _ if apple || held.alt => None,
        (true, false) => Some(EditCommand::Copy),
        (false, true) => Some(EditCommand::Paste),
        _ => None,
    }
}

/// The edit of a Control key: the clipboard, undo and redo, and moves by word
/// and to the document's ends.
fn control_edit(name: &str, shift: bool) -> Option<EditCommand> {
    Some(match name.to_lowercase().as_str() {
        "a" => EditCommand::SelectAll,
        "c" => EditCommand::Copy,
        "x" => EditCommand::Cut,
        "v" => EditCommand::Paste,
        "y" => EditCommand::Redo,
        "z" if shift => EditCommand::Redo,
        "z" => EditCommand::Undo,
        "left" => EditCommand::Move(Motion::WordLeft, shift),
        "right" => EditCommand::Move(Motion::WordRight, shift),
        "up" => EditCommand::Move(Motion::Up, shift),
        "down" => EditCommand::Move(Motion::Down, shift),
        "home" => EditCommand::Move(Motion::Start, shift),
        "end" => EditCommand::Move(Motion::End, shift),
        "backspace" => EditCommand::Delete(Motion::WordLeft),
        "delete" => EditCommand::Delete(Motion::WordRight),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &'static str) -> KeyPress {
        KeyPress { key: KeyName::Named(name), text: None }
    }

    fn typed_key(text: &str) -> KeyPress {
        KeyPress { key: KeyName::Character(text.into()), text: Some(text.into()) }
    }

    fn control() -> Modifiers {
        Modifiers { control: true, ..Default::default() }
    }

    /// The key at `scan` where the layout types `text`, without Shift and with it.
    fn shortcut(text: &str, scan: usize) -> [String; 2] {
        [false, true].map(|shift| shortcut_character(text.into(), scan, shift))
    }

    #[test]
    fn a_shortcut_on_a_cyrillic_layout_has_the_us_character_of_its_key() {
        let letters = [("с", 0x2e, "c"), ("С", 0x2e, "C"), ("й", 0x10, "q"), ("д", 0x26, "l"), ("я", 0x2c, "z")];
        for (text, scan, us) in letters {
            assert_eq!(shortcut(text, scan), [us; 2], "{text}");
        }
        let signs = [
            ("х", 0x1a, ["[", "{"]),
            ("ъ", 0x1b, ["]", "}"]),
            ("ж", 0x27, [";", ":"]),
            ("э", 0x28, ["'", "\""]),
            ("ё", 0x29, ["`", "~"]),
            ("б", 0x33, [",", "<"]),
            ("ю", 0x34, [".", ">"]),
        ];
        for (text, scan, us) in signs {
            assert_eq!(shortcut(text, scan), us, "{text}");
            assert_eq!(shortcut(&text.to_uppercase(), scan), us, "{text} with Caps Lock");
        }
        assert_eq!(shortcut("№", 0x04), ["3"; 2]);
    }

    #[test]
    fn a_shortcut_keeps_what_is_ascii_or_a_latin_letter_of_its_own_key() {
        for (text, scan) in [("q", 0x1e), ("\\", 0x2b), (".", 0x35), ("ö", 0x27), ("Ü", 0x1a), ("ß", 0x0c), ("ù", 0x28)]
        {
            assert_eq!(shortcut(text, scan), [text; 2]);
        }
        assert_eq!(shortcut("é", 0x03), ["2"; 2], "a French layout");
        assert_eq!(shortcut("ı", 0x17), ["i"; 2], "a Turkish layout");
        for elsewhere in [0, 0x01, 0x0e, 0x1c, 0x2a, 0x36, 0x56, 0xff] {
            assert_eq!(shortcut("с", elsewhere), ["с"; 2], "{elsewhere:#x}");
        }
    }

    #[test]
    fn control_is_command_and_control_is_never_set() {
        let key = organza_key(&typed_key("s"), control());
        assert!(key.command && !key.control);
        let key = organza_key(&typed_key("s"), Modifiers { alt: true, ..Default::default() });
        assert!(!key.command && key.option);
    }

    #[test]
    fn a_named_key_keeps_its_name_and_shift() {
        let key = organza_key(&named("pageup"), Modifiers { shift: true, ..Default::default() });
        assert_eq!((key.name.as_str(), key.shift), ("pageup", true));
    }

    #[test]
    fn altgr_types_and_is_not_a_command() {
        let mods = Modifiers { control: true, alt: true, ..Default::default() };
        let at = typed_key("@");
        let key = organza_key(&at, mods);
        assert!(!key.command && !key.option);
        assert_eq!(typed_text(&at, mods).as_deref(), Some("@"));
        assert_eq!(edit_command(&at, mods), None);
    }

    #[test]
    fn a_control_shortcut_types_nothing() {
        assert_eq!(typed_text(&typed_key("a"), control()), None);
    }

    #[test]
    fn control_characters_are_never_typed() {
        let tab = KeyPress { key: KeyName::Named("tab"), text: Some("\t".into()) };
        assert_eq!(typed_text(&tab, Modifiers::default()), None);
        let esc = KeyPress { key: KeyName::Named("escape"), text: Some("\u{1b}".into()) };
        assert_eq!(typed_text(&esc, Modifiers::default()), None);
        let enter = KeyPress { key: KeyName::Named("enter"), text: Some("\r".into()) };
        assert_eq!(typed_text(&enter, Modifiers::default()), None);
    }

    #[test]
    fn plain_text_is_typed() {
        assert_eq!(typed_text(&typed_key("é"), Modifiers::default()).as_deref(), Some("é"));
        let space = KeyPress { key: KeyName::Named("space"), text: Some(" ".into()) };
        assert_eq!(typed_text(&space, Modifiers::default()).as_deref(), Some(" "));
    }

    #[test]
    fn control_letters_map_to_the_clipboard_and_history() {
        assert_eq!(edit_command(&typed_key("a"), control()), Some(EditCommand::SelectAll));
        assert_eq!(edit_command(&typed_key("c"), control()), Some(EditCommand::Copy));
        assert_eq!(edit_command(&typed_key("x"), control()), Some(EditCommand::Cut));
        assert_eq!(edit_command(&typed_key("v"), control()), Some(EditCommand::Paste));
        assert_eq!(edit_command(&typed_key("z"), control()), Some(EditCommand::Undo));
        assert_eq!(edit_command(&typed_key("y"), control()), Some(EditCommand::Redo));
    }

    #[test]
    fn insert_copies_with_control_and_pastes_with_shift_but_not_on_a_system_of_apple() {
        let shift = Modifiers { shift: true, ..Default::default() };
        let edits = [
            (Modifiers::default(), None),
            (control(), Some(EditCommand::Copy)),
            (shift, Some(EditCommand::Paste)),
            (Modifiers { control: true, ..shift }, None),
            (Modifiers { alt: true, ..control() }, None),
            (Modifiers { alt: true, ..shift }, None),
        ];
        for (held, edit) in edits {
            assert_eq!(insert_edit(held, false), edit, "{held:?}");
            assert_eq!(insert_edit(held, true), None, "{held:?}");
            assert_eq!(edit_command(&named("insert"), held), edit.filter(|_| !cfg!(target_vendor = "apple")));
        }
    }

    #[test]
    fn control_shift_z_is_redo() {
        let mods = Modifiers { control: true, shift: true, ..Default::default() };
        assert_eq!(edit_command(&typed_key("Z"), mods), Some(EditCommand::Redo));
    }

    #[test]
    fn control_arrows_move_by_word_and_home_end_by_document() {
        let shift = Modifiers { shift: true, ..Default::default() };
        assert_eq!(edit_command(&named("left"), control()), Some(EditCommand::Move(Motion::WordLeft, false)));
        let both = Modifiers { control: true, shift: true, ..Default::default() };
        assert_eq!(edit_command(&named("right"), both), Some(EditCommand::Move(Motion::WordRight, true)));
        assert_eq!(edit_command(&named("home"), control()), Some(EditCommand::Move(Motion::Start, false)));
        assert_eq!(edit_command(&named("end"), shift), Some(EditCommand::Move(Motion::LineEnd, true)));
    }

    #[test]
    fn control_backspace_and_delete_remove_by_word() {
        assert_eq!(edit_command(&named("backspace"), control()), Some(EditCommand::Delete(Motion::WordLeft)));
        assert_eq!(edit_command(&named("delete"), control()), Some(EditCommand::Delete(Motion::WordRight)));
        assert_eq!(edit_command(&named("backspace"), Modifiers::default()), Some(EditCommand::Delete(Motion::Left)));
    }

    #[test]
    fn page_keys_are_not_edits_and_enter_is() {
        assert_eq!(edit_command(&named("pageup"), Modifiers::default()), None);
        assert_eq!(edit_command(&named("pagedown"), Modifiers::default()), None);
        assert_eq!(edit_command(&named("enter"), Modifiers::default()), Some(EditCommand::Enter));
        let shift = Modifiers { shift: true, ..Default::default() };
        assert_eq!(edit_command(&named("enter"), shift), Some(EditCommand::LineBreak));
    }
}
