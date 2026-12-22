//! Key bindings: a list of key sequences and the actions they run, and the
//! text form of a [`Key`] that names them.

use std::cell::Cell;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::el::El;
use crate::focus::{KEY_NAMES, Key};
use crate::menu::{Action, input_takes};
use crate::tree::Ui;

/// How long a waiting chord stays alive, in Ui time.
const CHORD_TIMEOUT: Duration = Duration::from_secs(1);

/// Why a text is not a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyParseError {
    /// The text is empty.
    Empty,
    /// The text has white space. Bind a chord with [`Keymap::bind`] instead.
    Spaces,
    /// A modifier other than `cmd`, `ctrl`, `alt` and `shift`.
    UnknownModifier(String),
    /// A modifier that is named twice.
    RepeatedModifier(String),
    /// The text names modifiers and no key.
    NoKey,
    /// A key that is neither one of [`KEY_NAMES`] nor one character.
    UnknownName(String),
}

impl fmt::Display for KeyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyParseError::Empty => f.write_str("the key is empty"),
            KeyParseError::Spaces => f.write_str("a key has no spaces"),
            KeyParseError::UnknownModifier(m) => write!(f, "unknown modifier `{m}`: use cmd, ctrl, alt or shift"),
            KeyParseError::RepeatedModifier(m) => write!(f, "the modifier `{m}` is named twice"),
            KeyParseError::NoKey => f.write_str("the modifiers have no key after them"),
            KeyParseError::UnknownName(n) => {
                write!(f, "unknown key `{n}`: use a character or one of {}", KEY_NAMES.join(", "))
            }
        }
    }
}

impl std::error::Error for KeyParseError {}

/// A key from text such as `cmd-shift-p`: modifiers (`cmd`, `ctrl`, `alt`,
/// `shift`) in any order and letter case, each followed by `-`, then one key,
/// which is one of [`KEY_NAMES`] (in any letter case, kept in lower case) or one
/// character (`-` too: `cmd--`), whose case is kept. On Windows and Linux, `cmd` is the Ctrl key.
impl FromStr for Key {
    type Err = KeyParseError;

    fn from_str(text: &str) -> Result<Key, KeyParseError> {
        if text.is_empty() {
            return Err(KeyParseError::Empty);
        }
        if text.contains(char::is_whitespace) {
            return Err(KeyParseError::Spaces);
        }
        let mut key = Key::default();
        let mut rest = text;
        while let Some(at) = rest.find('-').filter(|&at| at > 0) {
            let (head, tail) = (&rest[..at], &rest[at + 1..]);
            let flag = match head.to_ascii_lowercase().as_str() {
                "cmd" => &mut key.command,
                "ctrl" => &mut key.control,
                "alt" => &mut key.option,
                "shift" => &mut key.shift,
                _ => return Err(KeyParseError::UnknownModifier(head.into())),
            };
            if std::mem::replace(flag, true) {
                return Err(KeyParseError::RepeatedModifier(head.to_ascii_lowercase()));
            }
            rest = tail;
        }
        let lower = rest.to_ascii_lowercase();
        if rest.is_empty() || matches!(lower.as_str(), "cmd" | "ctrl" | "alt" | "shift") {
            return Err(KeyParseError::NoKey);
        }
        key.name = if rest.chars().count() == 1 {
            rest.into()
        } else if KEY_NAMES.contains(&lower.as_str()) {
            lower
        } else {
            return Err(KeyParseError::UnknownName(rest.into()));
        };
        Ok(key)
    }
}

/// The key as text that parses back to an equal key: modifiers in the order
/// `ctrl`, `alt`, `shift`, `cmd`, then the name.
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [(self.control, "ctrl"), (self.option, "alt"), (self.shift, "shift"), (self.command, "cmd")] {
            if on {
                write!(f, "{name}-")?;
            }
        }
        f.write_str(&self.name)
    }
}

/// A chord that waits for its next key: the keys so far, and the Ui time of the last.
struct Waiting {
    keys: Vec<Key>,
    at: std::time::Instant,
}

/// What a run of keys is in a keymap.
enum Found {
    /// A binding that is complete.
    Run(Action),
    /// The start of a longer binding.
    Wait,
    /// Neither.
    Nothing,
}

/// Key sequences and the actions they run. Build one with [`Keymap::bind`],
/// then call [`Keymap::press`] from [`App::key`](crate::App::key), or give it
/// to a node with [`El::keymap`].
///
/// A sequence is one key (`cmd-s`) or a chord of several (`cmd-k cmd-s`).
/// Keys match as menu shortcuts do. The last binding added for a sequence
/// wins. A chord that waits for its next key ends after a second of Ui time
/// (see [`Ui::advance_to`]), counted from the last key of the chord. A plain
/// Escape (no modifiers) cancels a waiting chord and is used, even when a text
/// input has the focus.
#[derive(Default)]
pub struct Keymap {
    bindings: Vec<(Vec<Key>, Action)>,
    waiting: Cell<Option<Waiting>>,
}

impl Keymap {
    /// An empty keymap.
    pub fn new() -> Keymap {
        Keymap::default()
    }

    /// Adds a binding: `keys` is one key or several separated by white space
    /// (a chord), each as [`Key`] parses. `action` runs when they are pressed.
    pub fn bind(mut self, keys: &str, action: impl Fn(&mut Ui) + 'static) -> Result<Keymap, KeyParseError> {
        let sequence = keys.split_whitespace().map(str::parse).collect::<Result<Vec<Key>, _>>()?;
        if sequence.is_empty() {
            return Err(KeyParseError::Empty);
        }
        self.bindings.push((sequence, std::rc::Rc::new(action)));
        Ok(self)
    }

    /// Gives `key` to the keymap. Returns true when it ran a binding or
    /// started or kept a chord waiting, and false when it is none of the
    /// keymap's: an app returns that from `App::key` unchanged.
    ///
    /// A key that does not continue a waiting chord cancels it and is then
    /// matched as a first key. Escape cancels it and is used. While a text
    /// input has the focus, a key without Command or Control and the edit
    /// shortcuts run nothing, as for menus.
    pub fn press(&self, ui: &mut Ui, key: &Key) -> bool {
        let now = ui.now;
        let kept = self.waiting.take().filter(|w| now.saturating_duration_since(w.at) <= CHORD_TIMEOUT);
        let mut keys = kept.map(|w| w.keys).unwrap_or_default();
        let waited = !keys.is_empty();
        let blocked = input_takes(ui, key);
        keys.push(key.clone());
        if !blocked && self.advance(ui, keys) {
            return true;
        }
        if !waited {
            return false;
        }
        if key.name == "escape" && !(key.command || key.control || key.option || key.shift) {
            return true;
        }
        !blocked && self.advance(ui, vec![key.clone()])
    }

    /// Runs the binding that `keys` complete, or keeps `keys` waiting when a
    /// longer binding starts with them. Returns whether it did either.
    fn advance(&self, ui: &mut Ui, keys: Vec<Key>) -> bool {
        match self.find(&keys) {
            Found::Run(action) => {
                action(ui);
                true
            }
            Found::Wait => {
                self.waiting.set(Some(Waiting { keys, at: ui.now }));
                true
            }
            Found::Nothing => false,
        }
    }

    fn find(&self, keys: &[Key]) -> Found {
        let same = |binding: &[Key], len: usize| {
            binding.len() >= len && binding.iter().zip(keys).all(|(a, b)| a.is_press_of(b))
        };
        if let Some((_, action)) =
            self.bindings.iter().rev().find(|(b, _)| b.len() == keys.len() && same(b, keys.len()))
        {
            return Found::Run(action.clone());
        }
        if self.bindings.iter().any(|(b, _)| b.len() > keys.len() && same(b, keys.len())) {
            Found::Wait
        } else {
            Found::Nothing
        }
    }
}

impl El {
    /// Gives the node `keymap` as one of its key handlers, so the keymap sees
    /// the keys while the node or a node under it has the focus, and a
    /// binding on an inner node wins over the same key on an outer one. The
    /// node needs a focusable node at or under it to get any key.
    pub fn keymap(self, keymap: Keymap) -> El {
        self.on_key(move |ui, _, key| keymap.press(ui, key))
    }
}
