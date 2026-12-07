//! The system's text clipboard, with an in-memory one for when it cannot be
//! opened (no display, or a session that refuses it).

use organza::{Clipboard, MemoryClipboard};

/// The clipboard that `run` gives the Ui: the system's text when it opens,
/// and otherwise a clipboard kept in memory.
pub struct SystemClipboard {
    system: Option<arboard::Clipboard>,
    memory: MemoryClipboard,
}

impl SystemClipboard {
    /// The system's clipboard, or the memory one when the system refuses it.
    pub fn open() -> SystemClipboard {
        SystemClipboard { system: arboard::Clipboard::new().ok(), memory: MemoryClipboard::default() }
    }

    /// A clipboard that never touches the system's. Tests use it.
    #[cfg(test)]
    fn in_memory() -> SystemClipboard {
        SystemClipboard { system: None, memory: MemoryClipboard::default() }
    }
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        match &mut self.system {
            Some(system) => system.get_text().ok(),
            None => self.memory.read(),
        }
    }

    fn write(&mut self, text: &str) {
        let stored = self.system.as_mut().is_some_and(|system| system.set_text(text).is_ok());
        if !stored {
            self.memory.write(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_clipboard_keeps_what_was_copied() {
        let mut clipboard = SystemClipboard::in_memory();
        assert_eq!(clipboard.read(), None);
        clipboard.write("copied");
        assert_eq!(clipboard.read().as_deref(), Some("copied"));
        clipboard.write("");
        assert_eq!(clipboard.read().as_deref(), Some(""));
    }
}
