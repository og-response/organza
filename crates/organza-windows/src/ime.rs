//! The input method: what it composes and commits, and where its candidates show.
//!
//! The page draws the composition itself, so the system's own window for it is
//! turned off, and the messages of a composition do not reach the system's
//! handler. The candidates are the input method's window: it is told where the
//! caret is. It is off while a password has the keyboard, so that it neither
//! shows nor learns it.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;

use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// What a message of the input method means for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The composition is now this text, with the selection as byte offsets in it.
    /// Empty text removes the composition.
    Compose(String, Option<(usize, usize)>),
    /// This text is typed.
    Commit(String),
}

/// How far a composition is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Off,
    Started,
    /// Text was composed that is not committed yet.
    Composing,
}

/// The input method of a window.
#[derive(Default)]
pub(crate) struct InputMethod {
    stage: Cell<Stage>,
    /// The caret in the window, in device pixels.
    caret: Cell<Option<RECT>>,
    /// Whether the window has no input method now.
    is_off: Cell<bool>,
}

impl InputMethod {
    /// `WM_IME_STARTCOMPOSITION`.
    pub(crate) fn started(&self, window: Hwnd) {
        self.stage.set(Stage::Started);
        self.place(window);
    }

    /// `WM_IME_COMPOSITION`, whose argument says what changed.
    pub(crate) fn changed(&self, window: Hwnd, what: u32) -> Vec<Step> {
        self.read(what, &Context::of(window))
    }

    fn read(&self, what: u32, composition: &impl Composition) -> Vec<Step> {
        let mut steps = Vec::new();
        // The Korean input method sends one more change after the end.
        if self.stage.get() == Stage::Off {
            return steps;
        }
        if what == 0 {
            steps.push(Step::Compose(String::new(), None));
        }
        // Some input methods commit one word and compose the next in one message.
        if what & GCS_RESULTSTR != 0
            && let Some(text) = result(composition)
        {
            self.stage.set(Stage::Started);
            steps.extend([Step::Compose(String::new(), None), Step::Commit(text)]);
        }
        if what & GCS_COMPSTR != 0
            && let Some(text) = composition.data(GCS_COMPSTR).map(|data| text_of(&data))
        {
            self.stage.set(Stage::Composing);
            let clauses = composition.data(GCS_COMPATTR).unwrap_or_default();
            let selected = selection(&text, &clauses, composition.caret());
            steps.push(Step::Compose(text, selected));
        }
        steps
    }

    /// `WM_IME_ENDCOMPOSITION`.
    pub(crate) fn ended(&self, window: Hwnd) -> Vec<Step> {
        self.finish(&Context::of(window))
    }

    fn finish(&self, composition: &impl Composition) -> Vec<Step> {
        let last = self.stage.replace(Stage::Off);
        let mut steps = vec![Step::Compose(String::new(), None)];
        // The Korean input method commits its text only after the end.
        if last == Stage::Composing {
            steps.extend(result(composition).map(Step::Commit));
        }
        steps
    }

    /// Drops the composition, whose text the page has kept or lost by itself.
    pub(crate) fn cancel(&self, window: Hwnd) {
        if self.stage.get() == Stage::Composing {
            ImmNotifyIME(Context::of(window).context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
        }
    }

    /// Turns the input method of the window off, or on again.
    pub(crate) fn turn_off(&self, window: Hwnd, off: bool) {
        if self.is_off.replace(off) == off {
            return;
        }
        if off {
            self.cancel(window);
        }
        ImmAssociateContextEx(window, ptr::null_mut(), if off { 0 } else { IACE_DEFAULT });
        // It may not have heard where the caret went while it was off.
        self.place(window);
    }

    /// The caret is now at `rect`, in device pixels.
    pub(crate) fn caret_at(&self, window: Hwnd, rect: RECT) {
        if self.caret.replace(Some(rect)) != Some(rect) {
            self.place(window);
        }
    }

    /// Puts the candidates under the caret, and never over it.
    fn place(&self, window: Hwnd) {
        let Some(area) = self.caret.get() else { return };
        let context = Context::of(window).context;
        let below = POINT { x: area.left, y: area.bottom };
        ImmSetCompositionWindow(context, &COMPOSITIONFORM { style: CFS_POINT, at: below, area });
        let at = POINT { x: area.left, y: area.top };
        ImmSetCandidateWindow(context, &CANDIDATEFORM { index: 0, style: CFS_EXCLUDE, at, area });
    }
}

/// What can be asked about the composition under way.
trait Composition {
    /// One of its strings, or the clauses of one, as the system gives it.
    fn data(&self, which: u32) -> Option<Vec<u8>>;
    /// The caret in the composed text, in UTF-16 units.
    fn caret(&self) -> Option<usize>;
}

/// The input context of a window, while it is held.
struct Context {
    window: Hwnd,
    /// Null when the window has none, which the system's functions take as one with nothing in it.
    context: Handle,
}

impl Context {
    fn of(window: Hwnd) -> Context {
        Context { window, context: ImmGetContext(window) }
    }
}

impl Composition for Context {
    fn data(&self, which: u32) -> Option<Vec<u8>> {
        // SAFETY: with no buffer the call only answers the size.
        let size = unsafe { ImmGetCompositionStringW(self.context, which, ptr::null_mut(), 0) };
        let mut data = vec![0_u8; usize::try_from(size).ok()?];
        // SAFETY: the buffer has the size that is told.
        let size =
            unsafe { ImmGetCompositionStringW(self.context, which, data.as_mut_ptr().cast::<c_void>(), size as u32) };
        data.truncate(usize::try_from(size).ok()?);
        Some(data)
    }

    fn caret(&self) -> Option<usize> {
        // SAFETY: this one answers a number and writes nothing.
        let caret = unsafe { ImmGetCompositionStringW(self.context, GCS_CURSORPOS, ptr::null_mut(), 0) };
        usize::try_from(caret).ok()
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        ImmReleaseContext(self.window, self.context);
    }
}

/// The text that is committed, if there is any.
fn result(composition: &impl Composition) -> Option<String> {
    composition.data(GCS_RESULTSTR).map(|data| text_of(&data)).filter(|text| !text.is_empty())
}

fn text_of(data: &[u8]) -> String {
    let units: Vec<u16> = data.as_chunks().0.iter().map(|unit| u16::from_ne_bytes(*unit)).collect();
    String::from_utf16_lossy(&units)
}

/// The selection in `text`, as byte offsets: the clause that is being converted,
/// or else the caret. `clauses` has a byte for each UTF-16 unit.
fn selection(text: &str, clauses: &[u8], caret: Option<usize>) -> Option<(usize, usize)> {
    let converted = |unit: usize| {
        clauses.get(unit).is_some_and(|clause| [ATTR_TARGET_CONVERTED, ATTR_TARGET_NOTCONVERTED].contains(clause))
    };
    // Where each letter starts, in bytes and in units.
    let starts = text.char_indices().scan(0, |units, (byte, letter)| {
        let unit = *units;
        *units += letter.len_utf16();
        Some((byte, unit))
    });
    let starts: Vec<(usize, usize)> = starts.collect();
    let byte_at = |place: usize| starts.get(place).map_or(text.len(), |(byte, _)| *byte);
    if let Some(first) = starts.iter().position(|(_, unit)| converted(*unit)) {
        let more = starts[first..].iter().take_while(|(_, unit)| converted(*unit)).count();
        return Some((byte_at(first), byte_at(first + more)));
    }
    let caret = caret?;
    let at = byte_at(starts.partition_point(|(_, unit)| *unit < caret));
    Some((at, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_users_desktop, plain_window};

    /// On the desktop where the thread began: its default input method belongs there, and no other desktop gives it back.
    /// The window is never shown.
    #[test]
    fn an_input_method_that_was_turned_off_comes_back() {
        on_the_users_desktop(|| {
            let (method, window) = (InputMethod::default(), plain_window(RECT::default()));
            let first = Context::of(window).context;
            assert!(!first.is_null());
            for _ in 0..2 {
                method.turn_off(window, true);
                assert!(Context::of(window).context.is_null());
                method.turn_off(window, false);
                assert_eq!(Context::of(window).context, first);
            }
        });
    }

    /// A composition as an input method would have it.
    #[derive(Default)]
    struct Fake {
        composed: Option<&'static str>,
        clauses: Vec<u8>,
        caret: Option<usize>,
        result: Option<&'static str>,
    }

    impl Composition for Fake {
        fn data(&self, which: u32) -> Option<Vec<u8>> {
            let bytes = |text: &str| text.encode_utf16().flat_map(u16::to_ne_bytes).collect();
            match which {
                GCS_COMPSTR => self.composed.map(bytes),
                GCS_RESULTSTR => self.result.map(bytes),
                GCS_COMPATTR => Some(self.clauses.clone()),
                _ => None,
            }
        }

        fn caret(&self) -> Option<usize> {
            self.caret
        }
    }

    fn started() -> InputMethod {
        InputMethod { stage: Cell::new(Stage::Started), ..Default::default() }
    }

    fn compose(text: &str, at: usize) -> Step {
        Step::Compose(text.into(), Some((at, at)))
    }

    fn removed() -> Step {
        Step::Compose(String::new(), None)
    }

    #[test]
    fn text_is_composed_and_then_committed() {
        let method = started();
        let ni = Fake { composed: Some("に"), caret: Some(1), ..Default::default() };
        assert_eq!(method.read(GCS_COMPSTR, &ni), [compose("に", 3)]);
        assert_eq!(method.stage.get(), Stage::Composing);
        let done = Fake { result: Some("日本"), ..Default::default() };
        assert_eq!(method.read(GCS_RESULTSTR, &done), [removed(), Step::Commit("日本".into())]);
        assert_eq!(method.finish(&done), [removed()], "it is not committed twice");
    }

    #[test]
    fn one_message_can_commit_a_word_and_compose_the_next() {
        let both = Fake { composed: Some("か"), caret: Some(0), result: Some("山"), ..Default::default() };
        let steps = started().read(GCS_RESULTSTR | GCS_COMPSTR, &both);
        assert_eq!(steps, [removed(), Step::Commit("山".into()), compose("か", 0)]);
    }

    #[test]
    fn a_cancelled_composition_is_removed() {
        assert_eq!(started().read(0, &Fake::default()), [removed()]);
        let method = InputMethod { stage: Cell::new(Stage::Composing), ..Default::default() };
        assert_eq!(method.finish(&Fake { result: Some(""), ..Default::default() }), [removed()]);
    }

    #[test]
    fn text_that_comes_with_the_end_is_committed_once() {
        let method = InputMethod { stage: Cell::new(Stage::Composing), ..Default::default() };
        let korean = Fake { result: Some("한"), ..Default::default() };
        assert_eq!(method.finish(&korean), [removed(), Step::Commit("한".into())]);
        assert_eq!(method.read(GCS_RESULTSTR, &korean), [], "the change after the end is old");
    }

    #[test]
    fn the_clause_that_is_converted_is_selected() {
        // Two units of a pair, two letters that are converted, and one that is not.
        let clauses = [0, 0, ATTR_TARGET_CONVERTED, ATTR_TARGET_NOTCONVERTED, 2];
        assert_eq!(selection("𠮷日本語", &clauses, Some(0)), Some((4, 10)));
        assert_eq!(selection("日本", &[1, 1], None), Some((0, 6)));
    }

    #[test]
    fn without_a_clause_the_caret_is_the_selection() {
        assert_eq!(selection("𠮷日", &[0, 0, 0], Some(2)), Some((4, 4)));
        assert_eq!(selection("日本", &[], Some(9)), Some((6, 6)));
        assert_eq!(selection("日本", &[], None), None);
        assert_eq!(selection("", &[], Some(0)), Some((0, 0)));
    }

    #[test]
    fn a_window_that_composes_nothing_has_an_empty_context() {
        let nowhere = Context::of(ptr::null_mut());
        assert_eq!((nowhere.data(GCS_COMPSTR).unwrap_or_default().len(), nowhere.caret().unwrap_or(0)), (0, 0));
    }
}
