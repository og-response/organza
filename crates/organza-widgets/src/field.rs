//! A field of a form: a control with its label over it, and a hint or an error under it.

use std::rc::Rc;

use organza::{Color, El, FONT_MEDIUM, Lasting, Local, NodeId, PointerButton, Role, Slot, Ui, div, text};

use crate::outline::{focus_first, move_focus};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The space between the label, the control and the words under it.
const GAP: f32 = 6.;
/// How much smaller than a label the words under the control are.
const SMALLER: f32 = 2.;

/// A control with a label, made with [`Theme::field`]. Give it to `child`, or to `El::from` for more builders.
pub struct Field {
    theme: Theme,
    label: String,
    control: El,
    hint: String,
    error: Value<Option<String>>,
}

/// The words under a control.
struct Note {
    error: Value<Option<String>>,
    hint: Given<String>,
    /// The help that the control has of its own, for while there are no words.
    help: Given<Option<String>>,
    /// The colours of the hint and of an error.
    inks: Given<[Color; 2]>,
    control: Slot,
    words: Slot,
}

/// The words that `error` leaves under the control, and whether they are its own and not the `hint`.
fn words<'a>(error: &'a Option<String>, hint: &'a str) -> (&'a str, bool) {
    match error.as_deref() {
        Some(error) if !error.is_empty() => (error, true),
        _ => (hint, false),
    }
}

impl Show<Option<String>> for Note {
    fn show(&self, ui: &mut Ui, error: Option<String>) {
        let hint = self.hint.get();
        let (said, wrong) = words(&error, &hint);
        if let Some(control) = self.control.get() {
            ui.set_invalid(control, error.is_some());
            let own = self.help.get();
            ui.set_access(control, |a| a.help = if said.is_empty() { (*own).clone() } else { Some(said.to_string()) });
        }
        if let Some(note) = self.words.get() {
            ui.set_text(note, said);
            ui.set_text_color(note, self.inks.get()[usize::from(wrong)]);
            ui.set_style(note, |s| {
                s.display =
                    if said.is_empty() { organza::style::Display::None } else { organza::style::Display::Block };
            });
            ui.set_access(note, |a| (a.role, a.hidden) = (wrong.then_some(Role::Status), !wrong));
        }
    }
}

impl Lasting for Note {
    fn fits(&self, next: &Self) -> bool {
        self.error.fits(&next.error)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let hint = self.hint.go_on(&next.hint);
        let help = self.help.go_on(&next.help);
        let anew = self.inks.go_on(&next.inks) || hint || help;
        self.error.go_on(ui, self, &next.error, anew);
    }
}

impl Theme {
    /// A `control`, such as a text field, with `label` over it. Chain
    /// [`Field::hint`] and [`Field::error`] for the words under it. A press on
    /// the label focuses the control, and a screen reader names the control
    /// by the label. An empty label takes no room and names nothing, for a
    /// checkbox, which has words of its own. The control keeps its width:
    /// give it `w_full` to fill the form.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Theme, Value};
    ///
    /// let (theme, wrong) = (Theme::light(), Value::new(None));
    /// let name = theme.field("Name", theme.text_field("")).hint("As in your passport").error(&wrong);
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., div().child(name));
    /// wrong.set(&mut ui, Some("Write your name".to_string()));
    /// ```
    pub fn field(&self, label: &str, control: impl Into<El>) -> Field {
        Field {
            theme: self.clone(),
            label: label.to_string(),
            control: control.into(),
            hint: String::new(),
            error: Value::from(None::<String>),
        }
    }
}

impl Field {
    /// Shows `hint` under the control while there is no error. A screen reader says it after the name.
    pub fn hint(mut self, hint: &str) -> Field {
        self.hint = hint.to_string();
        self
    }

    /// Marks the control as wrong while `error` is there, and shows its words
    /// in the danger colour in the place of the hint. A screen reader says
    /// them at once, and again with the control. Empty words mark the control
    /// and leave the hint. Give it a [`Value`] to set the error from outside.
    /// When something is wrong is for the app to say: at the submit, or when
    /// the control has changed.
    pub fn error(mut self, error: impl Into<Value<Option<String>>>) -> Field {
        self.error = error.into();
        self
    }
}

impl From<Field> for El {
    fn from(field: Field) -> El {
        let Field { theme, label, control, hint, error } = field;
        let note = Rc::new(Note {
            error,
            hint: Given::new(hint),
            help: Given::new(control.access().and_then(|a| a.help.clone())),
            inks: Given::new([theme.muted, theme.danger]),
            control: Slot::default(),
            words: Slot::default(),
        });
        note.error.shown_by(&note);
        let (error, hint) = (note.error.get(), note.hint.get());
        let (said, wrong) = words(&error, &hint);
        let control = control
            .slot(&note.control)
            .when(error.is_some(), |control| control.invalid(true))
            .when(!label.is_empty(), |control| control.access_label(&*label))
            .when(!said.is_empty(), |control| control.access_help(said));
        let under = text(said)
            .slot(&note.words)
            .text_size(theme.text_size - SMALLER)
            .text_color(note.inks.get()[usize::from(wrong)])
            .when(said.is_empty(), El::hidden);
        let under = if wrong { under.role(Role::Status) } else { under.access_hidden() };
        let shared = Local::of(&note);
        let pressed = shared.clone();
        let label = (!label.is_empty()).then(|| {
            // The control says it.
            text(label)
                .access_hidden()
                .text_size(theme.text_size)
                .font_weight(FONT_MEDIUM)
                .text_color(theme.text)
                .on_press(move |ui, _, press| {
                    if press.button == PointerButton::Primary
                        && let Some(control) = pressed.get().control.get()
                    {
                        focus_in(ui, control);
                    }
                    true
                })
        });
        div()
            .local(&shared)
            .flex_col()
            .min_w_0()
            .gap(GAP)
            .disabled_opacity(DISABLED)
            .children(label)
            .child(control)
            .child(under)
    }
}

/// Gives the focus to `id`, or to the first in it that Tab stops at, or else to the first that can take it.
pub(crate) fn focus_in(ui: &mut Ui, id: NodeId) {
    ui.focus(id);
    if ui.focused() != Some(id) && !focus_stop(ui, id) {
        focus_first(ui, id);
    }
}

/// Gives the focus to the first in `id` that Tab stops at, which is the chosen one of a group. Returns whether there
/// was one.
fn focus_stop(ui: &mut Ui, id: NodeId) -> bool {
    ui.children(id).into_iter().any(|child| {
        if ui.tab_index(child).is_some_and(|index| index >= 0) {
            move_focus(ui, child);
            if ui.focused() == Some(child) {
                return true;
            }
        }
        focus_stop(ui, child)
    })
}

#[cfg(test)]
mod tests {
    use organza::{El, NodeId, Role, Ui, View, div};

    use crate::test_support::*;
    use crate::{ColorOptions, Theme, Value};

    /// The label, the hint or the error, and the role of all that a screen reader finds.
    fn heard(ui: &Ui) -> Vec<(Role, String, String)> {
        ui.access_tree().into_iter().map(|n| (n.role, n.label, n.help)).collect()
    }

    fn said(role: Role, label: &str, help: &str) -> (Role, String, String) {
        (role, label.into(), help.into())
    }

    /// The label, the control and the words under it.
    fn parts(ui: &Ui) -> [NodeId; 3] {
        [0, 1, 2].map(|i| child(ui, widget(ui), i))
    }

    #[test]
    fn the_label_names_the_control_and_a_press_on_it_focuses_the_control() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.field("Name", theme.text_field("").w_full()).hint("As in your passport").into());
        assert_eq!(heard(&ui), [said(Role::TextField, "Name", "As in your passport")]);
        let [label, control, hint] = parts(&ui);
        assert_eq!((ui.text(label), ui.text(hint)), (Some("Name"), Some("As in your passport")));
        click_on(&mut ui, label);
        assert_eq!(ui.focused(), Some(control));
        assert_eq!(ui.layout_size(control).map(|s| s.w), Some(400.));
    }

    #[test]
    fn a_label_names_and_focuses_the_input_inside_of_a_control() {
        let theme = Theme::light();
        let number = theme.number_field(5., 0. ..=9., 1., |_, _| {});
        let mut ui = ui_with(theme.field("Rooms", number).hint("At most 9").into());
        let listed = [Role::Group, Role::TextField].map(|role| said(role, "Rooms", "At most 9"));
        assert_eq!(heard(&ui), listed);
        let [label, control, _] = parts(&ui);
        click_on(&mut ui, label);
        assert_eq!(ui.focused(), Some(child(&ui, control, 0)));
    }

    #[test]
    fn the_label_of_a_group_focuses_the_chosen_option() {
        let theme = Theme::light();
        let (names, none) = (["S", "M", "L"], |_: &mut Ui, _: usize| {});
        for group in [theme.radio_group(&names, 2, none), theme.segmented(&names, 2, none)] {
            let mut ui = ui_with(theme.field("Size", group).into());
            let [label, ..] = parts(&ui);
            click_on(&mut ui, label);
            let focused = ui.access_tree().into_iter().find(|n| n.focused).map(|n| n.label);
            assert_eq!(focused.as_deref(), Some("L"), "as Tab does");
        }
    }

    #[test]
    fn the_help_of_a_control_is_back_when_the_error_is_gone() {
        let theme = Theme::light();
        for first in [None, Some("bad".to_string())] {
            let wrong = Value::new(first);
            let mut ui = ui_with(theme.field("Name", theme.text_field("").access_help("own")).error(&wrong).into());
            wrong.set(&mut ui, Some("worse".into()));
            assert_eq!(heard(&ui)[0], said(Role::TextField, "Name", "worse"));
            wrong.set(&mut ui, None);
            assert_eq!(heard(&ui), [said(Role::TextField, "Name", "own")]);
        }
    }

    #[test]
    fn a_view_may_change_the_help_of_a_control_under_an_error() {
        let wrong = Value::new(None);
        let error = wrong.clone();
        let view = View::new("First", move |help: &&'static str, _: &View<&'static str>| {
            let theme = Theme::light();
            div().child(theme.field("Name", theme.text_field("").access_help(*help)).error(&error))
        });
        let mut ui = ui_with(view.el());
        wrong.set(&mut ui, Some("bad".into()));
        view.update(&mut ui, |help| *help = "Second");
        ui.prepare();
        assert_eq!(heard(&ui)[0].2, "bad");
        wrong.set(&mut ui, None);
        assert_eq!(heard(&ui)[0].2, "Second");
    }

    #[test]
    fn an_error_takes_the_place_of_the_hint_and_marks_the_control_until_it_is_gone() {
        let (theme, wrong) = (Theme::light(), Value::new(None));
        let mut ui = ui_with(theme.field("Name", theme.text_field("")).hint("In full").error(&wrong).into());
        let [_, control, note] = parts(&ui);
        assert!(border_is(&ui, control, theme.border));
        wrong.set(&mut ui, Some("Write your name".into()));
        ui.prepare();
        assert!(border_is(&ui, control, theme.danger));
        assert_eq!(ui.text(note), Some("Write your name"));
        assert!(focus_drawn(&ui, theme.danger));
        let listed = [said(Role::TextField, "Name", "Write your name"), said(Role::Status, "Write your name", "")];
        assert_eq!(heard(&ui), listed);
        wrong.set(&mut ui, Some(String::new()));
        ui.prepare();
        assert!(border_is(&ui, control, theme.danger), "no words mark it too");
        assert_eq!(ui.text(note), Some("In full"));
        wrong.set(&mut ui, None);
        ui.prepare();
        assert!(border_is(&ui, control, theme.border));
        assert_eq!(heard(&ui), [said(Role::TextField, "Name", "In full")]);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn with_no_words_under_it_a_field_is_its_label_and_its_control() {
        let theme = Theme::light();
        let boxed = theme.field("", theme.checkbox("I agree", false, |_, _| {}));
        let ui = ui_with(div().flex_col().child(theme.field("Name", theme.text_field(""))).child(boxed));
        let [first, second] = [0, 1].map(|i| child(&ui, widget(&ui), i));
        let height = |id| ui.layout_size(id).map(|s| s.h);
        let [label, control] = [0, 1].map(|i| height(child(&ui, first, i)).unwrap());
        assert_eq!(height(first), Some(label + 6. + control));
        assert_eq!(height(second), height(child(&ui, second, 0)), "an empty label takes no room");
        assert_eq!(heard(&ui)[1], said(Role::CheckBox, "I agree", ""));
    }

    #[test]
    fn a_colour_picker_and_a_code_editor_look_wrong_and_off_as_the_other_controls_do() {
        let theme = Theme::light();
        let picker = || theme.color_picker(theme.accent, &ColorOptions::default(), |_, _| {});
        let editor = || theme.code_editor("rust", "let one = 1;").el().w(200.).h(60.);
        for control in [&picker as &dyn Fn() -> El, &editor] {
            let ui = ui_with(theme.field("Look", control()).error(Some("No")).into());
            assert!(border_is(&ui, parts(&ui)[1], theme.danger));
            let ui = ui_with(control().disabled(true));
            assert!(border_is(&ui, widget(&ui), theme.border.opacity(0.5)));
        }
    }

    #[test]
    fn a_field_that_is_off_is_faded_once_and_takes_no_press() {
        let theme = Theme::light();
        let field = El::from(theme.field("Name", theme.text_field(""))).disabled(true);
        let mut ui = ui_with(field);
        let [label, control, _] = parts(&ui);
        assert!(border_is(&ui, control, theme.border.opacity(0.5)));
        click_on(&mut ui, label);
        assert_eq!(ui.focused(), None);
        assert!(ui.access_tree()[0].disabled);
    }

    #[test]
    fn a_view_says_another_error_and_keeps_one_that_the_app_has_set() {
        type Words = (Option<String>, &'static str);
        let live = Value::new(None);
        let error = live.clone();
        let view = View::new((None, "First"), move |state: &Words, _| {
            let theme = Theme::light();
            let first = theme.field("Name", theme.text_field("")).hint(state.1).error(&state.0);
            div().flex_col().child(first).child(theme.field("Age", theme.text_field("")).hint(state.1).error(&error))
        });
        let mut ui = ui_with(view.el());
        let note = |ui: &Ui, row| child(ui, child(ui, widget(ui), row), 2);
        let shown = |ui: &Ui| [0, 1].map(|row| ui.text(note(ui, row)).unwrap().to_string());
        view.update(&mut ui, |s| s.0 = Some("Too short".into()));
        ui.prepare();
        assert_eq!(shown(&ui), ["Too short", "First"]);
        live.set(&mut ui, Some("No number".into()));
        view.update(&mut ui, |s| *s = (None, "Second"));
        ui.prepare();
        assert_eq!(shown(&ui), ["Second", "No number"]);
        let invalid = |row| border_is(&ui, child(&ui, child(&ui, widget(&ui), row), 1), Theme::light().danger);
        assert_eq!([invalid(0), invalid(1)], [false, true]);
    }

    #[test]
    fn a_password_has_its_label_and_its_error_and_stays_unread() {
        let theme = Theme::light();
        let password = theme.text_field("s3cret").password();
        let ui = ui_with(div().child(theme.field("Password", password).error(Some("Too short"))));
        let tree = ui.access_tree();
        let field = tree.iter().find(|n| n.role == Role::PasswordField).expect("listed");
        assert_eq!((field.label.as_str(), field.help.as_str()), ("Password", "Too short"));
        assert!(!format!("{tree:?}").contains("s3cret"));
    }
}
