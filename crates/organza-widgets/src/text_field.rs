//! Text fields and text areas: a text input with a border and a focus border.

use organza::text::TextStyle;
use organza::{El, text_input};

use crate::Theme;
use crate::theme::DISABLED;

/// The padding above and below the text of a text area, in logical pixels.
const PADDING: f32 = 8.;
/// The border's width, in logical pixels.
const BORDER: f32 = 1.;
/// The lines that an empty text area has room for.
const LINES: f32 = 3.;
/// The share of the focus colour that fills selected text.
const SELECTED: f32 = 0.3;

impl Theme {
    /// A single-line text field with `initial` text, 200 px wide unless the
    /// app sets a width. It keeps one line plus its padding and border in a
    /// short column, and may shrink in width in a narrow row. Its
    /// border is muted while hovered, unless it has the focus. Selected text is
    /// filled with the focus colour at 30 %. Chain
    /// `placeholder`, `on_change`, `on_submit` and `password` on it.
    pub fn text_field(&self, initial: &str) -> El {
        // The fill of an input ends at its border, so one without a border has an edge like its fill.
        let [fill, over, _] = self.resting();
        let (edge, edge_over) = if self.has_borders { (self.border, self.muted) } else { (fill, over) };
        text_input(initial)
            .min_h(self.control_height())
            .w(200.)
            .px(self.field_room())
            .py(self.field_padding(BORDER))
            .rounded(self.round())
            .bg(fill)
            .border(BORDER)
            .border_color(edge)
            .hover_border_color(edge_over)
            .focus_border_color(self.focus)
            .invalid_border_color(self.danger)
            .disabled_opacity(DISABLED)
            .selection_color(self.focus.opacity(SELECTED))
            .text_size(self.text_size)
            .text_color(self.text)
    }

    /// A field for several lines of `initial` text, 320 px wide unless the app
    /// sets a width. Enter starts a new line. It has room for three lines and
    /// grows with its text: give it a `max_h` from which on it scrolls, an `h`
    /// that it keeps, or a `min_h` for fewer lines. Chain `enter_submits` for a
    /// chat, where Enter sends and Shift-Enter starts a line. The rest is as in
    /// [`Theme::text_field`].
    pub fn text_area(&self, initial: &str) -> El {
        self.text_field(initial).multiline().rounded(self.radius).py(PADDING).min_h(self.room_for(LINES)).w(320.)
    }

    /// The height of a text area with room for `lines`.
    fn room_for(&self, lines: f32) -> f32 {
        lines * self.line() + 2. * PADDING + 2. * BORDER
    }

    /// The height of a line.
    pub(crate) fn line(&self) -> f32 {
        TextStyle { size: self.text_size, ..Default::default() }.line_height_px()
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
    fn a_text_area_has_room_for_three_lines_and_grows_up_to_its_max_h() {
        let theme = Theme::light();
        let line = theme.room_for(2.) - theme.room_for(1.);
        let height = |ui: &organza::Ui| ui.layout_size(child(ui, widget(ui), 0)).map_or(0., |s| s.h);
        let mut ui = ui_with(organza::div().flex_col().child(theme.text_area("One").max_h(theme.room_for(5.))));
        assert_eq!(height(&ui), theme.room_for(3.));
        tab(&mut ui);
        for (lines, high) in [(2., 3.), (3., 3.), (4., 4.), (5., 5.), (6., 5.)] {
            ui.edit(EditCommand::Enter);
            ui.prepare();
            assert!((height(&ui) - theme.room_for(high)).abs() < 0.1 * line, "{lines} lines: {}", height(&ui));
        }
        let field = child(&ui, widget(&ui), 0);
        assert_eq!(ui.input_text(field), Some("One\n\n\n\n\n"));
        let ui = ui_with(organza::div().flex_col().child(theme.text_area(&"One\n".repeat(9)).h(120.)));
        assert_eq!(height(&ui), 120., "a height that the app sets stays");
    }

    #[test]
    fn a_text_area_is_one_for_a_screen_reader_and_enter_may_send() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut sent = logging(&log);
        let area = theme.text_area("Hi").enter_submits().access_label("Note");
        let mut ui = ui_with(area.on_submit(move |ui, _| sent(ui, ())));
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str(), node.focusable), (organza::Role::TextArea, "Note", true));
        assert_eq!(node.value, organza::AccessValue::Text("Hi".into()));
        tab(&mut ui);
        assert!(border_is(&ui, widget(&ui), theme.focus));
        ui.edit(EditCommand::Enter);
        assert_eq!(log.borrow().len(), 1);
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
