//! The system clipboard: the general pasteboard that every app shares, or a
//! private pasteboard that only the holder sees.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardType, NSPasteboardTypeString};
use objc2_foundation::NSString;
use organza::Clipboard;

/// Text on an AppKit pasteboard, for [`Ui::set_clipboard`](organza::Ui::set_clipboard).
pub struct SystemClipboard {
    pasteboard: Retained<NSPasteboard>,
    /// A private pasteboard is released when its clipboard is dropped.
    private: bool,
}

impl SystemClipboard {
    /// The general pasteboard, shared with every app.
    pub fn general() -> SystemClipboard {
        SystemClipboard { pasteboard: NSPasteboard::generalPasteboard(), private: false }
    }

    /// A pasteboard of its own. No other app sees it.
    pub fn private() -> SystemClipboard {
        SystemClipboard { pasteboard: NSPasteboard::pasteboardWithUniqueName(), private: true }
    }
}

/// The pasteboard type of plain text.
fn text_type() -> &'static NSPasteboardType {
    // SAFETY: AppKit defines this constant for the whole process.
    unsafe { NSPasteboardTypeString }
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.pasteboard.stringForType(text_type()).map(|text| text.to_string())
    }

    fn write(&mut self, text: &str) {
        self.pasteboard.clearContents();
        self.pasteboard.setString_forType(&NSString::from_str(text), text_type());
    }
}

impl Drop for SystemClipboard {
    fn drop(&mut self) {
        if self.private {
            // SAFETY: `releaseGlobally` takes no arguments and the pasteboard is ours alone.
            let _: () = unsafe { msg_send![&*self.pasteboard, releaseGlobally] };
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
