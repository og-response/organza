//! A question before something is done: a dialog with two buttons.

use std::cell::Cell;

use organza::{El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, text};

use crate::Theme;
use crate::outline::move_focus;

/// The width of the panel, where the window has room for it.
const WIDTH: f32 = 400.;

/// What runs when the user agrees.
type Act = Box<dyn FnOnce(&mut Ui)>;

/// A question for [`Theme::open_confirm`].
pub struct Confirm {
    title: String,
    words: String,
    act: String,
    cancel: String,
    danger: bool,
    run: Act,
}

impl Confirm {
    /// Asks `title`, such as "Delete 3 files?". The button `act` says what will
    /// be done, such as "Delete", and calls `run`. The other one says "Cancel".
    pub fn new(title: &str, act: &str, run: impl FnOnce(&mut Ui) + 'static) -> Confirm {
        Confirm {
            title: title.to_string(),
            words: String::new(),
            act: act.to_string(),
            cancel: "Cancel".to_string(),
            danger: false,
            run: Box::new(run),
        }
    }

    /// Says more under the title, such as what cannot be taken back.
    pub fn words(mut self, words: &str) -> Confirm {
        self.words = words.to_string();
        self
    }

    /// The words of the button that does nothing, for an app in another language.
    pub fn cancel(mut self, cancel: &str) -> Confirm {
        self.cancel = cancel.to_string();
        self
    }

    /// Something is lost by it: its button has the danger colour, and Enter
    /// does nothing at first, since the other button has the focus.
    pub fn danger(mut self) -> Confirm {
        self.danger = true;
        self
    }
}

impl Theme {
    /// Opens the question `confirm` in a dialog over the dimmed page. Its two
    /// buttons close it, and only the one that agrees calls the closure.
    /// Escape cancels too. A press beside the panel does nothing, so that
    /// nobody answers by accident. Returns the backdrop, which
    /// `Ui::close_overlay` closes from code.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Confirm, Theme};
    ///
    /// let theme = Theme::light();
    /// let button = theme.danger_button("Delete").on_click({
    ///     let theme = theme.clone();
    ///     move |ui, _| {
    ///         let ask = Confirm::new("Delete 3 files?", "Delete", |_| println!("gone"));
    ///         theme.open_confirm(ui, ask.words("They cannot be brought back.").danger());
    ///     }
    /// });
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., div().child(button));
    /// ui.prepare();
    /// ```
    pub fn open_confirm(&self, ui: &mut Ui, confirm: Confirm) -> NodeId {
        let Confirm { title, words, act, cancel, danger, run } = confirm;
        let (panel, no, yes) = (Slot::default(), Slot::default(), Slot::default());
        let button = |el: El, slot: &Slot, run: Option<Act>| {
            let (panel, run) = (panel.clone(), Cell::new(run));
            el.slot(slot).on_click(move |ui, _| {
                if let Some(backdrop) = panel.get().and_then(|panel| ui.parent(panel)) {
                    ui.close_overlay(backdrop);
                }
                if let Some(run) = run.take() {
                    run(ui);
                }
            })
        };
        let sure = if danger { self.danger_button(&act) } else { self.primary_button(&act) };
        let buttons = div()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap(8.)
            .pt(16.)
            .child(button(self.button(&cancel), &no, None))
            .child(button(sure, &yes, Some(run)));
        let heading = text(&*title).role(Role::Heading).text_size(self.text_size * 1.15).font_weight(FONT_SEMIBOLD);
        let more = (!words.is_empty()).then(|| text(&*words).text_size(self.text_size).text_color(self.muted));
        let content = div().flex_col().gap(8.).child(heading.text_color(self.text)).children(more).child(buttons);
        let content = self.dialog_panel(content).slot(&panel).w(WIDTH).access_label(title);
        let id = self.open_panel(ui, content.when(!words.is_empty(), |panel| panel.access_help(words)), false);
        if let Some(first) = if danger { no.get() } else { yes.get() } {
            move_focus(ui, first);
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, Role, Ui, div, point};

    use crate::test_support::*;
    use crate::{Confirm, Theme};

    fn asked(log: &Log<()>, change: impl FnOnce(Confirm) -> Confirm) -> (Ui, NodeId) {
        let mut ui = ui_with(div().size_full());
        let mut done = logging(log);
        let ask = change(Confirm::new("Delete 3 files?", "Delete", move |ui| done(ui, ())));
        let backdrop = Theme::light().open_confirm(&mut ui, ask);
        ui.prepare();
        (ui, backdrop)
    }

    fn named(ui: &Ui, name: &str) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.role == Role::Button && n.label == name).expect("a button").id
    }

    #[test]
    fn the_button_that_agrees_closes_the_question_and_runs_what_it_is_for() {
        let log = Log::default();
        let (mut ui, backdrop) = asked(&log, |ask| ask);
        let yes = named(&ui, "Delete");
        assert_eq!(ui.focused(), Some(yes), "Enter agrees");
        click_on(&mut ui, yes);
        assert_eq!((ui.is_live(backdrop), log.borrow().len()), (false, 1));
    }

    #[test]
    fn cancel_and_escape_run_nothing_and_a_press_beside_does_not_close_it() {
        let log = Log::default();
        let (mut ui, backdrop) = asked(&log, |ask| ask.cancel("Keep"));
        click(&mut ui, point(3., 3.));
        assert!(ui.is_live(backdrop));
        let no = named(&ui, "Keep");
        click_on(&mut ui, no);
        assert!(!ui.is_live(backdrop));
        let (mut ui, backdrop) = asked(&log, |ask| ask);
        key(&mut ui, "escape");
        assert!(!ui.is_live(backdrop));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_dangerous_one_starts_at_cancel_and_has_a_button_in_the_danger_colour() {
        let log = Log::default();
        let (mut ui, backdrop) = asked(&log, Confirm::danger);
        assert_eq!(ui.focused(), Some(named(&ui, "Cancel")));
        assert!(focus_drawn(&ui, Theme::light().danger), "the other button has that fill");
        key(&mut ui, "enter");
        assert_eq!((ui.is_live(backdrop), log.borrow().len()), (false, 0));
    }

    #[test]
    fn a_screen_reader_hears_the_question_and_what_it_says() {
        let (ui, _) = asked(&Log::default(), |ask| ask.words("They cannot be brought back."));
        let dialog = ui.access_tree().into_iter().find(|n| n.role == Role::Dialog).expect("listed");
        assert_eq!((&*dialog.label, &*dialog.help), ("Delete 3 files?", "They cannot be brought back."));
    }
}
