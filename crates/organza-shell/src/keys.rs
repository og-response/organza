//! Maps the keys a platform reports to organza's keys and edit commands. Plain
//! functions with no window, so they are tested headless. Control is the main
//! shortcut key: the page and the app see it as Command, as on macOS.

use organza::{EditCommand, Key, KeyModifiers, Motion};

use crate::shell::{KeyName, KeyPress, Modifiers};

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
