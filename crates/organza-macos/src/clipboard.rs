//! The system clipboard: the general pasteboard that every app shares, or a
//! private pasteboard that only the holder sees.

use organza::Clipboard;

use crate::sys::Retained;
use crate::sys::appkit::{NSPasteboard, pasteboard_text};
use crate::sys::foundation::NSString;

/// Text on an AppKit pasteboard, for [`Ui::set_clipboard`](organza::Ui::set_clipboard).
pub struct SystemClipboard {
    pasteboard: Retained<NSPasteboard>,
    /// A private pasteboard is released when its clipboard is dropped.
    private: bool,
}

impl SystemClipboard {
    /// The general pasteboard, shared with every app.
    pub fn general() -> SystemClipboard {
        SystemClipboard { pasteboard: NSPasteboard::general(), private: false }
    }

    /// A pasteboard of its own. No other app sees it.
    pub fn private() -> SystemClipboard {
        SystemClipboard { pasteboard: NSPasteboard::unique(), private: true }
    }
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.pasteboard.string(pasteboard_text()).map(|text| text.to_string())
    }

    fn write(&mut self, text: &str) {
        self.pasteboard.clear();
        self.pasteboard.set_string(&NSString::from_text(text), pasteboard_text());
    }
}

impl Drop for SystemClipboard {
    fn drop(&mut self) {
        if self.private {
            self.pasteboard.release_globally();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_to_a_private_pasteboard_is_read_back() {
        let mut clipboard = SystemClipboard::private();
        assert_eq!(clipboard.read(), None);
        clipboard.write("one\ntwo");
        assert_eq!(clipboard.read().as_deref(), Some("one\ntwo"));
        clipboard.write("");
        assert_eq!(clipboard.read().as_deref(), Some(""));
    }
}
