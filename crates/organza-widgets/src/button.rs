//! Buttons: a label in a box that is clicked by a press, Enter or Space.

use organza::{Color, Cursor, El, Role, div, text};

use crate::Theme;

impl Theme {
    /// A button with `label`, centred when the button is wider than the label.
    /// Give it an `on_click`: a press, Enter or Space calls it while the button
    /// has the focus.
    pub fn button(&self, label: &str) -> El {
        self.button_with(label, self.surface, self.text, self.hover, self.pressed, self.border)
    }

    /// A button in the accent colour, for the main action of a view.
    pub fn primary_button(&self, label: &str) -> El {
        self.button_with(
            label,
            self.accent,
            self.on_accent,
            self.accent.opacity(0.85),
            self.accent.opacity(0.7),
            self.accent,
        )
    }

    /// The box both buttons share, filled and inked as given.
    fn button_with(&self, label: &str, fill: Color, ink: Color, hover: Color, pressed: Color, edge: Color) -> El {
        div()
            .role(Role::Button)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex()
            .items_center()
            .justify_center()
            .px(14.)
            .py(8.)
            .rounded(self.radius)
            .bg(fill)
            .border(1.)
            .border_color(edge)
            .hover_bg(hover)
            .active_bg(pressed)
            .focus_ring(self.focus, 2., 0.)
            .child(text(label).text_size(self.text_size).text_color(ink))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::Color;

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn a_press_enter_and_space_each_click_the_button() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let mut ui = ui_with(Theme::light().button("Save").on_click(move |_, _| c.set(c.get() + 1)));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(widget(&ui)), "the button takes the focus from Tab");
        key(&mut ui, "enter");
        key(&mut ui, "space");
        let t = widget(&ui);
        click_on(&mut ui, t);
        assert_eq!(clicks.get(), 3);
    }

    #[test]
    fn a_button_wider_than_its_label_shows_the_label_in_the_centre() {
        let ui = ui_with(Theme::light().button("Save").w(200.));
        let (b, t) =
            (ui.bounds(widget(&ui)).expect("laid out"), ui.bounds(child(&ui, widget(&ui), 0)).expect("laid out"));
        assert!((t.x + t.w / 2. - (b.x + b.w / 2.)).abs() < 0.5, "centred across: {t:?} in {b:?}");
    }

    #[test]
    fn a_caller_slot_gets_the_button_and_a_second_on_click_runs_with_the_first() {
        let (clicks, extra) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (c, e) = (clicks.clone(), extra.clone());
        let slot = organza::Slot::default();
        let mut ui = ui_with(
            Theme::light()
                .button("Save")
                .slot(&slot)
                .on_click(move |_, _| c.set(c.get() + 1))
                .on_click(move |_, _| e.set(e.get() + 1)),
        );
        assert_eq!(slot.get(), Some(widget(&ui)));
        let b = widget(&ui);
        click_on(&mut ui, b);
        assert_eq!((clicks.get(), extra.get()), (1, 1));
    }

    #[test]
    fn a_focused_plain_or_primary_button_shows_a_2_px_ring_around_its_box() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.button("Save"));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus));
        let mut ui = ui_with(theme.primary_button("Save"));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus), "the ring is as clear on the primary button");
        assert_eq!(ui.paint(widget(&ui)).map(|p| p.bg), Some(theme.accent));
        assert_ne!(theme.accent, Color::TRANSPARENT);
    }
}
