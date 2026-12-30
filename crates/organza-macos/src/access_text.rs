//! The text of an input for VoiceOver, which reads it by letters, words and lines and selects in
//! it. The system counts in units of UTF-16, and the page in bytes.

use std::ops::Range;

use organza::{NodeId, Rect, Ui};

use crate::access_element::OrganzaAccessElement;
use crate::keys::{byte_to_utf16, utf16_to_byte};
use crate::sys::Retained;
use crate::sys::foundation::NSString;
use crate::sys::geometry::{CGPoint, CGRect, NOT_FOUND, NSRange};
use crate::view::{no_range, utf16_range};

/// The methods of an element that only an input answers.
pub(crate) const OF_INPUTS: [&str; 13] = [
    "setAccessibilityValue:",
    "accessibilitySelectedText",
    "accessibilitySelectedTextRange",
    "setAccessibilitySelectedTextRange:",
    "accessibilityNumberOfCharacters",
    "accessibilityVisibleCharacterRange",
    "accessibilityInsertionPointLineNumber",
    "accessibilityStringForRange:",
    "accessibilityLineForIndex:",
    "accessibilityRangeForLine:",
    "accessibilityRangeForPosition:",
    "accessibilityRangeForIndex:",
    "accessibilityFrameForRange:",
];

/// The bytes of `text` that the system means by `range`, as far as the text has them.
fn bytes(text: &str, range: NSRange) -> Range<usize> {
    let end = range.location.saturating_add(range.length);
    utf16_to_byte(text, range.location)..utf16_to_byte(text, end)
}

/// The number of the line that `at` is on, of lines that follow each other from 0 on.
fn line_of(lines: &[Range<usize>], at: usize) -> usize {
    lines.partition_point(|line| line.start <= at).saturating_sub(1)
}

impl OrganzaAccessElement {
    /// What `read` finds in the input and its text. `None` for a node that is not one, for a password, and while the
    /// state is busy.
    fn of_input<R>(&self, read: impl FnOnce(&Ui, NodeId, &str) -> Option<R>) -> Option<R> {
        let id = self.id();
        self.view()?.read_ui(|ui| read(ui, id, ui.input_text(id).filter(|_| !ui.is_password(id))?)).flatten()
    }

    /// The range of the bytes that `read` finds, and no range for none.
    fn range_of(&self, read: impl FnOnce(&Ui, NodeId, &str) -> Option<Range<usize>>) -> NSRange {
        self.of_input(|ui, id, text| Some(utf16_range(text, read(ui, id, text)?))).unwrap_or_else(no_range)
    }

    pub(crate) fn letters(&self) -> isize {
        self.of_input(|_, _, text| Some(byte_to_utf16(text, text.len()) as isize)).unwrap_or(0)
    }

    pub(crate) fn chosen_text(&self) -> Option<Retained<NSString>> {
        self.of_input(|ui, id, text| Some(NSString::from_text(&text[ui.input_selection(id)?])))
    }

    pub(crate) fn chosen(&self) -> NSRange {
        self.range_of(|ui, id, _| ui.input_selection(id))
    }

    pub(crate) fn choose(&self, range: NSRange) {
        let Some(range) = self.of_input(|_, _, text| (range.location != NOT_FOUND).then(|| bytes(text, range))) else {
            return;
        };
        self.act_on(|ui, id| {
            ui.set_input_selection(id, range);
            true
        });
    }

    pub(crate) fn seen(&self) -> NSRange {
        self.range_of(|ui, id, _| ui.input_seen(id))
    }

    pub(crate) fn text_in(&self, range: NSRange) -> Option<Retained<NSString>> {
        self.of_input(|_, _, text| Some(NSString::from_text(&text[bytes(text, range)])))
    }

    /// The line where the caret is.
    pub(crate) fn caret_line(&self) -> isize {
        let line = self.of_input(|ui, id, _| Some(line_of(&ui.input_lines(id), ui.input_selection(id)?.end)));
        line.unwrap_or(0) as isize
    }

    pub(crate) fn line_at(&self, index: isize) -> isize {
        let index = usize::try_from(index).unwrap_or(0);
        self.of_input(|ui, id, text| Some(line_of(&ui.input_lines(id), utf16_to_byte(text, index)))).unwrap_or(0)
            as isize
    }

    pub(crate) fn letters_on(&self, line: isize) -> NSRange {
        self.range_of(|ui, id, _| ui.input_lines(id).get(usize::try_from(line).ok()?).cloned())
    }

    /// The one visible character that the byte `at` is in, or none at the end of the text.
    fn letter_at(ui: &Ui, id: NodeId, at: usize) -> Option<Range<usize>> {
        let stops = ui.input_stops(id);
        let next = stops.partition_point(|&stop| stop <= at);
        Some(*stops.get(next.checked_sub(1)?)?..*stops.get(next).or(stops.last())?)
    }

    pub(crate) fn letter_with(&self, index: isize) -> NSRange {
        self.range_of(|ui, id, text| Self::letter_at(ui, id, utf16_to_byte(text, usize::try_from(index).ok()?)))
    }

    /// The character under a place of the screen.
    pub(crate) fn letter_under(&self, screen: CGPoint) -> NSRange {
        let Some(place) = self.view().and_then(|view| view.page_point(screen)) else { return no_range() };
        self.range_of(|ui, id, _| Self::letter_at(ui, id, ui.input_offset_at(id, place)?))
    }

    /// The box on the screen around the letters of `range`.
    pub(crate) fn frame_of(&self, range: NSRange) -> CGRect {
        let around = |all: Rect, line: Rect| all.union(&line);
        let letters = self.of_input(|ui, id, text| ui.input_rects(id, bytes(text, range)).into_iter().reduce(around));
        match (self.view(), letters) {
            (Some(view), Some(letters)) => view.screen_rect(letters),
            _ => CGRect::ZERO,
        }
    }
}
