//! Single-line text fields: a text input with a border and a focus border.

use organza::text::TextStyle;
use organza::{El, text_input};

use crate::Theme;

/// The padding above and below the text, in logical pixels.
const PADDING: f32 = 8.;
/// The border's width, in logical pixels.
const BORDER: f32 = 1.;
/// The share of the focus colour that fills selected text.
const SELECTED: f32 = 0.3;

impl Theme {
    /// A single-line text field with `initial` text, 200 px wide unless the
    /// app sets a width. It keeps one line plus its padding and border in a
    /// short column, and may shrink in width in a narrow row. Its
    /// border is muted while hovered, unless it has the focus. Selected text is
    /// filled with the focus colour at 30 %. Chain
    /// `placeholder`, `on_change` and `on_submit` on it.
    pub fn text_field(&self, initial: &str) -> El {
        let line =
            TextStyle { size: self.text_size, ..Default::default() }.line_height_px() + 2. * PADDING + 2. * BORDER;
        text_input(initial)
            .min_h(line)
            .w(200.)
            .px(10.)
            .py(PADDING)
            .rounded(self.radius)
            .bg(self.surface)
            .border(BORDER)
            .border_color(self.border)
            .hover_border_color(self.muted)
            .focus_border_color(self.focus)
            .selection_color(self.focus.opacity(SELECTED))
            .text_size(self.text_size)
            .text_color(self.text)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use organza::EditCommand;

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
    fn selected_text_has_the_focus_colour_of_the_theme_behind_it() {
        for theme in [Theme::light(), Theme::dark()] {
            let theme = Theme { focus: organza::rgb(0x12a594), ..theme };
            let mut ui = ui_with(theme.text_field("Ada Lovelace"));
            let field = widget(&ui);
            ui.focus(field);
            let filled = |ui: &organza::Ui| {
                let fill = theme.focus.opacity(0.3).pack_premul();
                (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0).filter(|i| i.color == fill).count()
            };
            ui.prepare();
            assert_eq!(filled(&ui), 0);
            ui.set_input_selection(field, 0..3);
            ui.prepare();
            assert_eq!(filled(&ui), 1);
        }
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
    fn in_a_column_too_short_for_it_a_field_keeps_a_line_plus_its_padding_and_border() {
        let theme = Theme::light();
        let roomy = ui_with(theme.text_field(""));
        let full = roomy.layout_size(widget(&roomy)).map_or(0., |s| s.h);
        assert!(full >= 16. + 2., "one line, the padding and the border: {full}");
        let ui = ui_with(organza::div().h(10.).flex_col().child(theme.text_field("")));
        assert_eq!(ui.layout_size(child(&ui, widget(&ui), 0)).map(|s| s.h), Some(full));
    }

    #[test]
    fn a_hovered_field_shows_the_muted_border_unless_it_has_the_focus() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.text_field(""));
        let field = widget(&ui);
        let at = centre(&ui, field);
        move_to(&mut ui, at);
        assert!(border_is(&ui, field, theme.muted));
        tab(&mut ui);
        assert!(border_is(&ui, field, theme.focus), "the focus border wins over the hover border");
    }

    #[test]
    fn a_caller_slot_gets_the_text_field() {
        let slot = organza::Slot::default();
        let ui = ui_with(Theme::light().text_field("").slot(&slot));
        assert_eq!(slot.get(), Some(widget(&ui)));
    }

    #[test]
    fn in_a_narrow_row_a_field_may_shrink_in_width_and_keeps_its_height() {
        let theme = Theme::light();
        let roomy = ui_with(theme.text_field(""));
        let full = roomy.layout_size(widget(&roomy)).map_or(0., |s| s.h);
        let ui = ui_with(organza::div().w(60.).flex_row().child(theme.text_field("")));
        let field = child(&ui, widget(&ui), 0);
        assert!(ui.layout_size(field).is_some_and(|s| s.w <= 60.01 && s.h == full), "{:?}", ui.layout_size(field));
    }

    #[test]
    fn a_field_focused_from_the_keyboard_shows_the_focus_border() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.text_field(""));
        tab(&mut ui);
        assert!(border_is(&ui, widget(&ui), theme.focus));
    }
}
