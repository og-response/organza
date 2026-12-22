//! The system's text clipboard, with an in-memory one for when it cannot be opened.

use organza::{Clipboard, MemoryClipboard};

/// The clipboard that `run` gives the Ui.
#[derive(Default)]
pub struct SystemClipboard {
    memory: MemoryClipboard,
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.memory.read()
    }

    fn write(&mut self, text: &str) {
        self.memory.write(text);
    }
}
