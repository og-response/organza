//! The text of an input for a screen reader, which walks it with ranges: it moves the ends
//! of a range by letters, words and lines, asks what is in it and where, and selects it.
//!
//! A range is two bytes of the text and no more. The text is asked for anew with each call,
//! so a range of a text that got shorter ends where the text does.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use organza_shell::parts::Unit;

/// The text of an input as it is laid out now.
#[derive(Debug, Default, PartialEq)]
struct Words {
    text: String,
    /// Where the caret can stand.
    stops: Vec<usize>,
    /// Where the lines start, as the input's box wraps them.
    lines: Vec<usize>,
}

impl Words {
    /// `None` for a node that is not an input, and for a password.
    fn of(ui: &Ui, id: NodeId) -> Option<Words> {
        if ui.is_password(id) {
            return None;
        }
        let lines = ui.input_lines(id).into_iter().map(|line| line.start).collect();
        Some(Words { text: ui.input_text(id)?.into(), stops: ui.input_stops(id), lines })
    }

    fn end(&self) -> usize {
        self.text.len()
    }

    /// The nearest place at `at` or before it that is between two characters.
    fn snap(&self, at: usize) -> usize {
        (0..=at.min(self.end())).rev().find(|&at| self.text.is_char_boundary(at)).unwrap_or(0)
    }

    /// Where the parts of `unit` start, the first at 0. A part lasts until the next one, and the last until the end.
    fn starts(&self, unit: i32) -> Result<Vec<usize>, HResult> {
        let after_a_break = || self.text.match_indices('\n').map(|(at, _)| at + 1).collect();
        let words = || {
            let (places, letters): (Vec<_>, Vec<_>) = self.text.char_indices().unzip();
            (1..letters.len()).filter(|&i| Unit::Word.starts(&letters, i)).map(|i| places[i]).collect()
        };
        let mut starts: Vec<usize> = match unit {
            unit::CHARACTER => self.stops.iter().copied().filter(|&at| at < self.end()).collect(),
            unit::WORD => words(),
            unit::LINE => self.lines.clone(),
            unit::PARAGRAPH => after_a_break(),
            // The whole text has one look, and is on one page.
            unit::FORMAT | unit::PAGE | unit::DOCUMENT => Vec::new(),
            _ => return Err(INVALID_ARGUMENT),
        };
        if starts.first() != Some(&0) {
            starts.insert(0, 0);
        }
        Ok(starts)
    }

    /// The part with the number `index` of those that `starts` has.
    fn part(&self, starts: &[usize], index: usize) -> Range<usize> {
        starts[index]..starts.get(index + 1).copied().unwrap_or(self.end())
    }

    /// The part that the letter at `at` is in. At the end of the text it is the last one, but there is no letter.
    fn around(&self, at: usize, unit: i32) -> Result<Range<usize>, HResult> {
        let starts = self.starts(unit)?;
        if unit == unit::CHARACTER && at >= self.end() {
            return Ok(self.end()..self.end());
        }
        Ok(self.part(&starts, starts.partition_point(|&start| start <= at) - 1))
    }

    /// The place that is `count` parts after `at`, or before it when that is less than zero, and how many of
    /// them there were. The end of the text is such a place too.
    fn step(&self, at: usize, unit: i32, count: i32) -> Result<(usize, i32), HResult> {
        let mut places = self.starts(unit)?;
        if places.last() != Some(&self.end()) {
            places.push(self.end());
        }
        let asked = count.unsigned_abs() as usize;
        let passed: Vec<usize> = if count > 0 {
            places.into_iter().filter(|&place| place > at).take(asked).collect()
        } else {
            places.into_iter().rev().filter(|&place| place < at).take(asked).collect()
        };
        Ok((passed.last().copied().unwrap_or(at), passed.len() as i32 * count.signum()))
    }

    /// `range` moved by `count` parts, and by how many it did. One with letters in it becomes a whole part.
    fn moved(&self, range: Range<usize>, unit: i32, count: i32) -> Result<(Range<usize>, i32), HResult> {
        if count == 0 {
            return Ok((range, 0));
        }
        if range.is_empty() {
            let (at, moved) = self.step(range.start, unit, count)?;
            return Ok((at..at, moved));
        }
        let starts = self.starts(unit)?;
        let here = starts.partition_point(|&start| start <= range.start) - 1;
        let there = here.saturating_add_signed(count as isize).min(starts.len() - 1);
        Ok((self.part(&starts, there), there as i32 - here as i32))
    }

    /// The first place of `what` in `range`, or the last one.
    fn find(&self, range: Range<usize>, what: &str, backward: bool, any_case: bool) -> Option<Range<usize>> {
        let text = &self.text[range.clone()];
        let end_from = |start: usize| {
            if !any_case {
                return text[start..].starts_with(what).then_some(start + what.len());
            }
            let mut left = what.chars().flat_map(char::to_lowercase).peekable();
            for (at, letter) in text[start..].char_indices() {
                if !letter.to_lowercase().all(|small| left.next() == Some(small)) {
                    return None;
                }
                if left.peek().is_none() {
                    return Some(start + at + letter.len_utf8());
                }
            }
            None
        };
        let found = |(at, _)| end_from(at).map(|end| range.start + at..range.start + end);
        let mut places = text.char_indices();
        match (what.is_empty(), backward) {
            (true, _) => None,
            (_, true) => places.rev().find_map(found),
            (_, false) => places.find_map(found),
        }
    }
}

/// The first letters of `text` that are no more than `most` units of UTF-16, or all for -1.
fn at_most(text: &str, most: i32) -> Result<&str, HResult> {
    if most == -1 {
        return Ok(text);
    }
    let most = usize::try_from(most).map_err(|_| INVALID_ARGUMENT)?;
    let mut units = 0;
    let end = text.char_indices().find(|(_, letter)| {
        units += letter.len_utf16();
        units > most
    });
    Ok(&text[..end.map_or(text.len(), |(at, _)| at)])
}

/// A part of the text of an input.
struct TextRange {
    input: Element,
    start: AtomicUsize,
    end: AtomicUsize,
}

type RangeObject = Object<ITextRangeProvider, TextRange>;

impl TextRange {
    fn make(input: Element, range: Range<usize>) -> Com<ITextRangeProvider> {
        let (start, end) = (AtomicUsize::new(range.start), AtomicUsize::new(range.end));
        // SAFETY: the table is the one of this type of object.
        unsafe { RangeObject::make(&RANGE, TextRange { input, start, end }) }
    }

    /// The ends as they were last set.
    fn ends(&self) -> Range<usize> {
        self.start.load(Ordering::Relaxed)..self.end.load(Ordering::Relaxed)
    }

    /// The text of the input as it is now, and the part of it that this is.
    fn now(&self) -> Result<(Words, Range<usize>), HResult> {
        let words = self.input.words()?;
        let Range { start, end } = self.ends();
        let (start, end) = (words.snap(start), words.snap(end));
        Ok((words, start..end))
    }

    fn set(&self, range: Range<usize>) {
        self.start.store(range.start, Ordering::Relaxed);
        self.end.store(range.end, Ordering::Relaxed);
    }

    /// Puts one end at `at`, and the other one too when it would come after it.
    fn set_end(&self, end: i32, at: usize, Range { start, end: last }: Range<usize>) {
        self.set(if end == endpoint::START { at..last.max(at) } else { start.min(at)..at });
    }

    /// One of the ends of `other`, a range that a client got of the same input.
    ///
    /// # Safety
    ///
    /// `other` is null or alive.
    unsafe fn end_of(&self, other: *const ITextRangeProvider, end: i32) -> Result<usize, HResult> {
        // SAFETY: the caller says so, and every range has this table.
        let other = unsafe { RangeObject::state_of_own(&RANGE, other) };
        let other = other.filter(|other| other.input == self.input).ok_or(INVALID_ARGUMENT)?;
        one_end(other.now()?.1, end)
    }
}

/// The end of `range` that a client means.
fn one_end(range: Range<usize>, end: i32) -> Result<usize, HResult> {
    match end {
        endpoint::START => Ok(range.start),
        endpoint::END => Ok(range.end),
        _ => Err(INVALID_ARGUMENT),
    }
}

impl Element {
    /// The text of the input that the element is.
    fn words(&self) -> Result<Words, HResult> {
        let id = self.node.ok_or(ELEMENT_NOT_AVAILABLE)?;
        self.bridge()?.read(|ui| Words::of(ui, id)).ok_or(INVALID_OPERATION)?.ok_or(ELEMENT_NOT_AVAILABLE)
    }

    /// What `read` finds in the input that the element is.
    fn read<R>(&self, read: impl Fn(&Ui, NodeId) -> R) -> Result<R, HResult> {
        let (bridge, node) = self.node()?;
        bridge.read(|ui| read(ui, node.id)).ok_or(INVALID_OPERATION)
    }

    /// The left, the top, the width and the height of `range` on the screen, for each line that it is on.
    fn sides(&self, range: Range<usize>) -> Result<Vec<f64>, HResult> {
        let (left, top) = self.corner();
        self.read(|ui, id| {
            let scale = f64::from(ui.scale());
            let on_screen = |Rect { x, y, w, h }: Rect| {
                let [x, y, w, h] = [x, y, w, h].map(|side| f64::from(side) * scale);
                [left + x, top + y, w, h]
            };
            ui.input_rects(id, range.clone()).into_iter().flat_map(on_screen).collect()
        })
    }
}

/// The object that answers for the text of `input`.
pub fn pattern_of(input: Element) -> Com<ITextProvider> {
    // SAFETY: the table is the one of this type of object.
    unsafe { Object::<ITextProvider, Element>::make(&TEXT, input) }
}

/// The ranges as the system takes them.
fn list(input: Element, ranges: impl IntoIterator<Item = Range<usize>>) -> *mut SafeArray {
    let objects = ranges.into_iter().filter_map(|range| TextRange::make(input, range).cast::<IUnknown>().ok());
    system_objects(&objects.collect::<Vec<_>>())
}

pattern_table! {
    /// The text of an input.
    TEXT: ITextProvider<Element>, ITextProviderVtable {
        fn GetSelection(element, out: *mut *mut SafeArray) {
            // Without letters in it, it is where the caret is.
            let chosen = element.read(Ui::input_selection).and_then(|range| range.ok_or(ELEMENT_NOT_AVAILABLE));
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, chosen.map(|range| list(*element, [range]))) }
        }
        fn GetVisibleRanges(element, out: *mut *mut SafeArray) {
            let seen = element.read(Ui::input_seen).and_then(|range| range.ok_or(ELEMENT_NOT_AVAILABLE));
            // SAFETY: as above.
            unsafe { give(out, seen.map(|range| list(*element, [range]))) }
        }
        fn RangeFromChild(_element, _child: *const IRawElementProviderSimple, out: *mut *mut ITextRangeProvider) {
            // SAFETY: as above. Nothing is in an input but its text.
            unsafe { give(out, Err(INVALID_ARGUMENT)) }
        }
        fn RangeFromPoint(element, at: UiaPoint, out: *mut *mut ITextRangeProvider) {
            let place = element.on_page(at.x, at.y);
            let letter = element.read(|ui, id| ui.input_offset_at(id, place(ui)));
            let letter = letter.and_then(|at| at.ok_or(ELEMENT_NOT_AVAILABLE));
            // SAFETY: as above.
            unsafe { give(out, letter.map(|at| given(TextRange::make(*element, at..at)))) }
        }
        fn get_DocumentRange(element, out: *mut *mut ITextRangeProvider) {
            let whole = element.words().map(|words| given(TextRange::make(*element, 0..words.end())));
            // SAFETY: as above.
            unsafe { give(out, whole) }
        }
        fn get_SupportedTextSelection(_element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, Ok(SINGLE_SELECTION)) }
        }
    }
}

pattern_table! {
    /// A part of the text of an input.
    RANGE: ITextRangeProvider<TextRange>, ITextRangeProviderVtable {
        fn Clone(range, out: *mut *mut ITextRangeProvider) {
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, Ok(given(TextRange::make(range.input, range.ends())))) }
        }
        fn Compare(range, other: *const ITextRangeProvider, out: *mut i32) {
            // SAFETY: as above, and the other range is alive during the call.
            unsafe {
                let ends = [endpoint::START, endpoint::END].map(|end| range.end_of(other, end));
                let same = range.now().map(|(_, now)| ends == [Ok(now.start), Ok(now.end)]);
                give(out, same.map(i32::from))
            }
        }
        fn CompareEndpoints(range, end: i32, other: *const ITextRangeProvider, of_other: i32, out: *mut i32) {
            let compare = || {
                let own = one_end(range.now()?.1, end)?;
                // SAFETY: the other range is alive during the call.
                Ok(own.cmp(&unsafe { range.end_of(other, of_other) }?) as i32)
            };
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, compare()) }
        }
        fn ExpandToEnclosingUnit(range, unit: i32) {
            let expand = || {
                let (words, now) = range.now()?;
                range.set(words.around(now.start, unit)?);
                Ok(())
            };
            answered(expand())
        }
        fn FindAttribute(
            range, attribute: i32, value: LentVariant, _backward: i32, out: *mut *mut ITextRangeProvider,
        ) {
            // The whole text can be written, and nothing else is known of its look.
            let is_there = attribute == IS_READ_ONLY && value.as_flag() == Some(false);
            let found = range.now().map(|(_, now)| is_there.then(|| TextRange::make(range.input, now)));
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, found.map(|found| found.map_or(ptr::null_mut(), given))) }
        }
        fn FindText(range, text: *const u16, backward: i32, any_case: i32, out: *mut *mut ITextRangeProvider) {
            // SAFETY: the system gives a text of its own.
            let what = unsafe { read_text(text) };
            let found = range.now().map(|(words, now)| words.find(now, &what, backward != 0, any_case != 0));
            let object = found.map(|at| at.map_or(ptr::null_mut(), |at| given(TextRange::make(range.input, at))));
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, object) }
        }
        fn GetAttributeValue(range, attribute: i32, out: *mut Variant) {
            let value = |_| if attribute == IS_READ_ONLY { Variant::flag(false) } else { not_supported() };
            // SAFETY: as above.
            unsafe { give(out, range.now().map(value)) }
        }
        fn GetBoundingRectangles(range, out: *mut *mut SafeArray) {
            let sides = range.now().and_then(|(_, now)| range.input.sides(now));
            // SAFETY: as above.
            unsafe { give(out, sides.map(|sides| system_reals(&sides))) }
        }
        fn GetEnclosingElement(range, out: *mut *mut IRawElementProviderSimple) {
            let Element { window, node } = range.input;
            let element = range.input.node().map(|_| provider(window, node).map_or(ptr::null_mut(), given));
            // SAFETY: as above.
            unsafe { give(out, element) }
        }
        fn GetText(range, most: i32, out: *mut *mut u16) {
            let text = range.now().and_then(|(words, now)| Ok(system_text(at_most(&words.text[now], most)?)));
            // SAFETY: as above.
            unsafe { give(out, text) }
        }
        fn Move(range, unit: i32, count: i32, out: *mut i32) {
            let go = || {
                let (words, now) = range.now()?;
                let (there, moved) = words.moved(now, unit, count)?;
                range.set(there);
                Ok(moved)
            };
            // SAFETY: as above.
            unsafe { give(out, go()) }
        }
        fn MoveEndpointByUnit(range, end: i32, unit: i32, count: i32, out: *mut i32) {
            let go = || {
                let (words, now) = range.now()?;
                let (at, moved) = words.step(one_end(now.clone(), end)?, unit, count)?;
                range.set_end(end, at, now);
                Ok(moved)
            };
            // SAFETY: as above.
            unsafe { give(out, go()) }
        }
        fn MoveEndpointByRange(range, end: i32, other: *const ITextRangeProvider, of_other: i32) {
            let go = || {
                let (_, now) = range.now()?;
                one_end(now.clone(), end)?;
                // SAFETY: the other range is alive during the call.
                range.set_end(end, unsafe { range.end_of(other, of_other) }?, now);
                Ok(())
            };
            answered(go())
        }
        fn Select(range) {
            let select = |(_, now): (Words, Range<usize>)| {
                range.input.act(|ui, id| {
                    ui.set_input_selection(id, now.clone());
                    ui.input_selection(id).as_ref() == Some(&now)
                })
            };
            range.now().map_or_else(|code| code, select)
        }
        // One part of a text can be selected, and always is one, if only where the caret stands.
        fn AddToSelection(_range) { INVALID_OPERATION }
        fn RemoveFromSelection(_range) { INVALID_OPERATION }
        fn ScrollIntoView(range, _to_top: i32) {
            range.input.act(|ui, id| {
                ui.reveal(id);
                true
            })
        }
        fn GetChildren(range, out: *mut *mut SafeArray) {
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, range.now().map(|_| system_objects(&[]))) }
        }
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
