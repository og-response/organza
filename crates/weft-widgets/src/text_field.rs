//! Single-line text fields: a text input with a border and a focus border.

use weft::{El, text_input};

use crate::Theme;

impl Theme {
    /// A single-line text field with `initial` text, 200 px wide unless the
    /// app sets a width. Chain `placeholder`, `on_change` and `on_submit` on it.
    pub fn text_field(&self, initial: &str) -> El {
        text_input(initial)
            .w(200.)
            .px(10.)
            .py(8.)
            .rounded(self.radius)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .focus_border_color(self.focus)
            .text_size(self.text_size)
            .text_color(self.text)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use weft::EditCommand;

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn a_text_field_is_200_px_wide_unless_the_app_sets_a_width() {
        let theme = Theme::light();
        let ui = ui_with(theme.text_field(""));
        assert_eq!(ui.layout_size(widget(&ui)).map(|s| s.w), Some(200.));
        let ui = ui_with(theme.text_field("").w(120.));
        assert_eq!(ui.layout_size(widget(&ui)).map(|s| s.w), Some(120.));
    }

    #[test]
    fn typing_calls_on_change_and_enter_calls_on_submit() {
        let changes = Rc::new(Cell::new(0));
        let submitted = Rc::new(RefCell::new(String::new()));
        let (c, s) = (changes.clone(), submitted.clone());
        let mut ui = ui_with(
            Theme::light()
                .text_field("")
                .placeholder("Name")
                .on_change(move |_, _| c.set(c.get() + 1))
                .on_submit(move |ui, id| *s.borrow_mut() = ui.input_text(id).unwrap_or_default().to_string()),
        );
        let field = widget(&ui);
        ui.focus(field);
        ui.edit(EditCommand::Insert("ab".into()));
        assert_eq!((changes.get(), ui.input_text(field)), (1, Some("ab")));
        ui.edit(EditCommand::Enter);
        assert_eq!(submitted.borrow().as_str(), "ab");
    }

    #[test]
    fn a_field_focused_from_the_keyboard_shows_the_focus_border() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.text_field(""));
        tab(&mut ui);
        assert!(border_is(&ui, widget(&ui), theme.focus));
    }
}
