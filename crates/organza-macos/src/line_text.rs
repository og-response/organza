//! The text of a line for Core Text: an attributed string of Organza's own,
//! used again for every line. Its string reads the characters where this object
//! keeps them, and Core Text's copy of it is itself, so a line is made without a
//! new string, a new attributed string or a copy of either. Each costs about six
//! `malloc`s when it is made new.

use std::cell::RefCell;

use crate::sys::Retained;
use crate::sys::core_foundation::{CFAttributedString, CFDictionary, CFString};
use crate::sys::foundation::{NSAttributedString, NSString, NSZone};
use crate::sys::geometry::NSRange;
use crate::sys::subclass::{Given, Lent, Subclass};
use crate::{messages, subclass};

/// The most UTF-16 units whose memory is kept after a line. A longer text gives
/// its memory back.
const MAX_KEPT: usize = 1 << 16;

/// What the string holds for the line being made.
pub(crate) struct Text {
    /// Reads `units` where they are.
    string: Retained<CFString>,
    /// The characters, in UTF-16.
    units: RefCell<Vec<u16>>,
    /// The attributes of the whole text.
    attributes: RefCell<Option<Retained<CFDictionary>>>,
}

impl Drop for Text {
    fn drop(&mut self) {
        // The string is let go before the units, but whoever may still hold it reads nothing.
        // SAFETY: the string is external, and the empty slice stays valid.
        unsafe { self.string.read_from(&mut []) };
    }
}

subclass! {
    /// An attributed string whose text and attributes change from line to line.
    /// It answers for the whole text with one set of attributes.
    pub(crate) struct OrganzaLineText: NSAttributedString, state: Text, protocols: [];
    const LINE_TEXT_METHODS;

    override "string" fn string(&self) -> Lent {
        Lent::of(Some(self.state().string.as_ns()))
    }

    override "length" fn length(&self) -> usize {
        self.state().units.borrow().len()
    }

    override "attributesAtIndex:effectiveRange:" fn attributes_at(&self, _index: usize, range: *mut NSRange) -> Lent {
        self.whole(range);
        Lent::of(self.state().attributes.borrow().as_deref())
    }

    override "attribute:atIndex:effectiveRange:" fn attribute_at(&self, name: &NSString, _index: usize, range: *mut NSRange) -> Lent {
        self.whole(range);
        let attributes = self.state().attributes.borrow();
        // SAFETY: the values of a text's attributes are objects.
        Lent::of(attributes.as_deref().and_then(|a| unsafe { a.get(name.as_cf()) }))
    }

    /// The text does not change while a line is made from it, so a copy may be the object itself.
    override "copyWithZone:" fn copy_with_zone(&self, _zone: *mut NSZone) -> Given<OrganzaLineText> {
        Given(Retained::from(self))
    }
}

messages! {
    const LINE_TEXT_SENT;

    impl OrganzaLineText {
        super_init with_state() -> Retained<OrganzaLineText> = "init";
    }
}

impl OrganzaLineText {
    /// An empty text.
    pub fn new() -> Retained<OrganzaLineText> {
        let text = Text { string: CFString::external(), units: RefCell::default(), attributes: RefCell::default() };
        OrganzaLineText::with_state(text)
    }

    /// Writes the range of the whole text to `range`, unless it is null.
    fn whole(&self, range: *mut NSRange) {
        if !range.is_null() {
            let length = self.length();
            // SAFETY: a caller that is not null passes a range to fill, as the method's contract says.
            unsafe { range.write(NSRange { location: 0, length }) };
        }
    }

    /// Makes the text `text`, with `attributes` on all of it, and returns it as Core Text takes it.
    pub fn set(&self, text: &str, attributes: &CFDictionary) -> &CFAttributedString {
        let state = self.state();
        let mut units = state.units.borrow_mut();
        units.clear();
        units.extend(text.encode_utf16());
        // SAFETY: the units stay as they are until the next text is set, and the state, which owns them, outlives
        // the string's reading of them: see the `Drop` of `Text`.
        unsafe { state.string.read_from(&mut units) };
        let mut kept = state.attributes.borrow_mut();
        if kept.as_deref().is_none_or(|a| !std::ptr::eq(a, attributes)) {
            *kept = Some(Retained::from(attributes));
        }
        self.as_cf()
    }

    /// The string of the text, the same object as the line reads.
    pub fn characters(&self) -> &CFString {
        &self.state().string
    }

    /// Gives back the memory of a long text. The string then reads nothing.
    pub fn trim(&self) {
        let state = self.state();
        let mut units = state.units.borrow_mut();
        if units.capacity() > MAX_KEPT {
            // SAFETY: the empty slice stays valid.
            unsafe { state.string.read_from(&mut []) };
            *units = Vec::new();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use crate::sys::appkit::NSFont;
    use crate::sys::core_foundation::CFIndex;
    use crate::sys::core_text::{self, CTLine};
    use crate::sys::geometry::CGPoint;
    #[cfg(target_os = "ios")]
    use crate::sys::uikit::UIFont as NSFont;

    unsafe extern "C" {
        fn CFGetRetainCount(object: *const CFString) -> CFIndex;
    }

    /// Glyphs, places and indices of each run, and the width.
    fn read(line: &CTLine) -> (Vec<(u16, u64, u64, isize)>, u64) {
        let mut glyphs = Vec::new();
        for run in line.runs() {
            let n = run.len();
            if n == 0 {
                continue;
            }
            let (mut ids, mut at, mut indices) = (vec![0; n], vec![CGPoint::default(); n], vec![0; n]);
            run.read(0, &mut ids, &mut at, &mut indices);
            glyphs.extend((0..n).map(|i| (ids[i], at[i].x.to_bits(), at[i].y.to_bits(), indices[i])));
        }
        (glyphs, line.width().to_bits())
    }

    #[test]
    fn a_line_of_the_text_is_the_line_of_a_new_attributed_string() {
        let font = NSFont::into_ct(NSFont::system(13., 0.));
        let attributes = CFDictionary::pair(core_text::font_attribute(), &font);
        let text = OrganzaLineText::new();
        for s in [
            "Row 48213",
            "",
            "Офис в Москве",
            "مرحبا بالعالم 12",
            "नमस्ते दुनिया",
            "Hi 👋🏽 team 🎉",
            "e\u{301}te\u{301}",
            "x",
        ] {
            let ours = read(&CTLine::new(text.set(s, &attributes)));
            let new = read(&CTLine::new(&CFAttributedString::new(&CFString::from_text(s), &attributes)));
            assert_eq!(ours, new, "{s:?}");
            assert_eq!(text.characters().to_string(), s);
        }
    }

    #[test]
    fn a_line_keeps_no_reference_to_the_text_once_it_is_gone() {
        let font = NSFont::into_ct(NSFont::system(13., 0.));
        let attributes = CFDictionary::pair(core_text::font_attribute(), &font);
        let text = OrganzaLineText::new();
        let count = |text: &OrganzaLineText| {
            let object = std::ptr::from_ref(text).cast();
            // SAFETY: both are live objects of Core Foundation, and the count is only read.
            unsafe { (CFGetRetainCount(object), CFGetRetainCount(text.characters())) }
        };
        let before = count(&text);
        for s in ["Row 48213", "مرحبا بالعالم", "Hi 👋🏽"] {
            let line = CTLine::new(text.set(s, &attributes));
            assert!(line.runs().count() > 0);
            drop(line);
            assert_eq!(count(&text), before, "{s:?}");
        }
    }

    #[test]
    fn a_long_text_gives_its_memory_back() {
        let font = NSFont::into_ct(NSFont::system(13., 0.));
        let attributes = CFDictionary::pair(core_text::font_attribute(), &font);
        let text = OrganzaLineText::new();
        text.set(&"x".repeat(MAX_KEPT + 1), &attributes);
        text.trim();
        assert_eq!(text.state().units.borrow().capacity(), 0);
        assert_eq!(text.characters().to_string(), "");
        text.set("short", &attributes);
        text.trim();
        assert!(text.state().units.borrow().capacity() >= 5, "a short text keeps its memory");
        assert_eq!(text.characters().to_string(), "short");
    }
}
