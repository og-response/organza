//! Sections that open and close under their titles: one alone, or an accordion of several.

use std::rc::Rc;
use std::time::Duration;

use organza::style::Display;
use organza::{Canvas, Cursor, El, Lasting, Local, Role, Slot, Ui, canvas, div, text};

use crate::callback::Callback;
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// How long the arrow takes to turn.
const TURN: Duration = Duration::from_millis(120);
/// The turn of the arrow of a closed section, in degrees: it points right, and down when open.
const CLOSED: f32 = -90.;

/// The parts of a section that change.
#[derive(Clone, Default)]
struct Section {
    title: Slot,
    arrow: Slot,
    body: Slot,
}

impl Section {
    fn show(&self, ui: &mut Ui, open: bool) {
        let (Some(title), Some(arrow), Some(body)) = (self.title.get(), self.arrow.get(), self.body.get()) else {
            return;
        };
        ui.set_access(title, |a| a.expanded = Some(open));
        ui.set_paint(arrow, |p| p.transform.rotate = if open { 0. } else { CLOSED });
        ui.set_style(body, |s| s.display = if open { Display::Flex } else { Display::None });
    }
}

/// The state of an accordion.
struct Accordion {
    sections: Given<Vec<Section>>,
    open: Value<Option<usize>>,
    on_change: Callback<Option<usize>>,
}

impl Accordion {
    fn press(&self, ui: &mut Ui, index: usize) {
        let to = if self.open.get() == Some(index) { None } else { Some(index) };
        self.open.put(to);
        self.show(ui, to);
        self.open.tell(ui, &self.on_change, to);
    }
}

impl Lasting for Accordion {
    fn fits(&self, next: &Self) -> bool {
        self.open.fits(&next.open)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let more = self.sections.get().len() != next.sections.get().len();
        self.sections.take(&next.sections);
        self.open.go_on(ui, self, &next.open, more);
    }
}

impl Show<Option<usize>> for Accordion {
    fn show(&self, ui: &mut Ui, open: Option<usize>) {
        for (index, section) in self.sections.get().iter().enumerate() {
            section.show(ui, open == Some(index));
        }
    }
}

/// The state of a section that stands alone.
struct Disclosure {
    section: Section,
    open: Value<bool>,
    on_change: Callback<bool>,
}

impl Disclosure {
    fn press(&self, ui: &mut Ui) {
        let open = !self.open.get();
        self.open.put(open);
        self.show(ui, open);
        self.open.tell(ui, &self.on_change, open);
    }
}

impl Lasting for Disclosure {
    fn fits(&self, next: &Self) -> bool {
        self.open.fits(&next.open)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.open.go_on(ui, self, &next.open, false);
    }
}

impl Show<bool> for Disclosure {
    fn show(&self, ui: &mut Ui, open: bool) {
        self.section.show(ui, open);
    }
}

impl Theme {
    /// A `title` that opens and closes `content` under it, open at first when
    /// `open` is. A press on the title, Enter or Space turns it over and calls
    /// `on_change` with whether it is open. While it is closed the content is
    /// neither laid out nor drawn. Give it a [`Value`] to read and set it from
    /// outside. For several of which one is open use [`Theme::accordion`].
    pub fn disclosure(
        &self,
        title: &str,
        content: El,
        open: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let open = open.into();
        let section = Section::default();
        let state =
            Rc::new(Disclosure { section: section.clone(), open: open.clone(), on_change: Callback::new(on_change) });
        open.shown_by(&state);
        let state = Local::of(&state);
        let pressed = state.clone();
        self.section(&section, title, content, open.get(), move |ui| pressed.get().press(ui))
            .local(&state)
            .disabled_opacity(DISABLED)
    }

    /// An accordion: sections under each other, of which at most one is open.
    /// `sections` are the titles with their contents. A press on a title opens
    /// its section and closes the open one, or closes its own, and calls
    /// `on_change` with the index of the one that is open now. Give it a
    /// [`Value`] to read and set that from outside.
    pub fn accordion<'a>(
        &self,
        sections: impl IntoIterator<Item = (&'a str, El)>,
        open: impl Into<Value<Option<usize>>>,
        on_change: impl FnMut(&mut Ui, Option<usize>) + 'static,
    ) -> El {
        let sections: Vec<(&str, El)> = sections.into_iter().collect();
        let open = open.into();
        let state = Rc::new(Accordion {
            sections: Given::new(sections.iter().map(|_| Section::default()).collect()),
            open: open.clone(),
            on_change: Callback::new(on_change),
        });
        open.shown_by(&state);
        let shared = Local::of(&state);
        let rows = sections.into_iter().enumerate().map(|(i, (title, content))| {
            let shared = shared.clone();
            self.section(&state.sections.get()[i], title, content, open.get() == Some(i), move |ui| {
                shared.get().press(ui, i)
            })
            .border_b(1.)
            .border_color(self.border)
        });
        div().local(&shared).flex_col().min_w_0().disabled_opacity(DISABLED).children(rows)
    }

    fn section(
        &self,
        parts: &Section,
        title: &str,
        content: El,
        open: bool,
        mut press: impl FnMut(&mut Ui) + 'static,
    ) -> El {
        let ink = self.muted;
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink))
            .slot(&parts.arrow)
            .flex_shrink_0()
            .w(10.)
            .h(6.)
            .rotate(if open { 0. } else { CLOSED })
            .transition(TURN);
        let head = div()
            .slot(&parts.title)
            .role(Role::Button)
            .access_expanded(open)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(10.)
            .px(8.)
            .py(10.)
            .rounded(self.radius)
            .hover_bg(self.hover)
            .focus_ring(self.focus, 2., -2.)
            .child(arrow)
            .child(text(title).flex_1().min_w_0().text_size(self.text_size).text_color(self.text))
            .on_click(move |ui, _| press(ui));
        // The content stands under the words of the title: past the padding, the arrow and the gap.
        let body = div().slot(&parts.body).flex_col().pl(28.).pr(8.).pt(4.).pb(12.).when(!open, El::hidden);
        div().flex_col().min_w_0().child(head).child(body.child(content))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessNode, Role, Ui, div};

    use crate::test_support::*;
    use crate::{Theme, Value};

    fn titles(ui: &Ui) -> Vec<AccessNode> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Button).collect()
    }

    fn open_ones(ui: &Ui) -> Vec<bool> {
        titles(ui).into_iter().map(|n| n.expanded.expect("it opens something")).collect()
    }

    fn accordion(log: &Log<Option<usize>>, open: impl Into<Value<Option<usize>>>) -> Ui {
        let sections = ["Post", "Payment", "Returns"].map(|t| (t, div().h(50.).access_label(t)));
        ui_with(div().flex_col().child(Theme::light().accordion(sections, open, logging(log))))
    }

    #[test]
    fn a_press_opens_one_and_closes_the_other_and_a_second_press_closes_it() {
        let log = Log::default();
        let mut ui = accordion(&log, Some(0));
        let height = |ui: &Ui| ui.bounds(child(ui, widget(ui), 0)).unwrap().h;
        let one_open = height(&ui);
        assert_eq!(open_ones(&ui), [true, false, false]);
        let third = titles(&ui)[2].id;
        click_on(&mut ui, third);
        assert_eq!((open_ones(&ui), height(&ui)), (vec![false, false, true], one_open));
        click_on(&mut ui, third);
        assert_eq!(open_ones(&ui), [false; 3]);
        assert_eq!(height(&ui), one_open - 66., "the content and its padding are gone from the page");
        assert_eq!(*log.borrow(), [Some(2), None]);
    }

    #[test]
    fn a_disclosure_turns_over_with_the_keyboard_and_rests_after_its_arrow_turned() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().disclosure("More", div().h(50.), false, logging(&log)));
        tab(&mut ui);
        assert!(focus_drawn(&ui, Theme::light().focus));
        key(&mut ui, "enter");
        assert_eq!(open_ones(&ui), [true]);
        key(&mut ui, "space");
        assert_eq!((open_ones(&ui), log.borrow().clone()), (vec![false], vec![true, false]));
        settle(&mut ui);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn set_from_outside_it_shows_and_calls_nothing() {
        let (log, open) = (Log::default(), Value::new(None));
        let mut ui = accordion(&log, &open);
        open.set(&mut ui, Some(1));
        ui.prepare();
        assert_eq!(open_ones(&ui), [false, true, false]);
        assert!(log.borrow().is_empty());
        let more = Value::new(false);
        let mut ui = ui_with(Theme::light().disclosure("More", div(), &more, |_, _| {}));
        more.set(&mut ui, true);
        assert_eq!(open_ones(&ui), [true]);
    }

    #[test]
    fn with_reduced_motion_the_arrow_is_there_at_once() {
        let mut ui = accordion(&Log::default(), None);
        ui.set_reduced_motion(true);
        let first = titles(&ui)[0].id;
        click_on(&mut ui, first);
        assert!(!ui.wants_frame());
    }

    #[test]
    fn what_is_in_a_closed_section_is_not_reached_by_tab() {
        let theme = Theme::light();
        let page = div()
            .flex_col()
            .child(theme.disclosure("More", theme.button("In it"), false, |_, _| {}))
            .child(theme.button("After it"));
        let mut ui = ui_with(page);
        tab(&mut ui);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(child(&ui, widget(&ui), 1)));
    }
}
