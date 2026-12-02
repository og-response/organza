//! Dialogs: modal panels over a dimmed backdrop.

use weft::{Color, El, NodeId, Overlay, Ui, div, point};

use crate::Theme;

impl Theme {
    /// Opens a modal dialog that holds `content` in a centred panel of at most
    /// 480 px over a dimmed backdrop. A press on the backdrop or Escape closes
    /// it; a press in the panel does not. Returns the backdrop, which
    /// `Ui::close_overlay` closes from code.
    pub fn open_dialog(&self, ui: &mut Ui, content: El) -> NodeId {
        let panel = div()
            .max_w(480.)
            .p(24.)
            .rounded(12.)
            .bg(self.surface)
            .shadow(Color::BLACK.opacity(0.3), point(0., 8.), 24., 0.)
            .on_click(|_, _| {})
            .child(content);
        let backdrop = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(Color::BLACK.opacity(0.4))
            .on_click(|ui, id| ui.close_overlay(id))
            .child(panel);
        ui.open_overlay(backdrop, Overlay { modal: true, on_dismiss: Some(Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id))), owner: None, anchor: None })
    }
}

#[cfg(test)]
mod tests {
    use weft::{Ui, point};

    use crate::Theme;
    use crate::test_support::*;

    fn open(ui: &mut Ui) -> weft::NodeId {
        let content = weft::div().w(200.).h(100.);
        Theme::light().open_dialog(ui, content)
    }

    fn page() -> Ui {
        ui_with(weft::div().size_full())
    }

    #[test]
    fn a_dialog_is_modal_and_its_panel_is_centred_and_at_most_480_wide() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        assert_eq!(ui.overlays().last(), Some(&backdrop));
        assert_eq!(ui.hit_test(point(5., 5.)), Some(backdrop), "the backdrop covers the page");
        let panel = child(&ui, backdrop, 0);
        let b = ui.bounds(panel).unwrap();
        assert!((b.x + b.w / 2. - 200.).abs() < 1., "centred across: {b:?}");
        assert!((b.y + b.h / 2. - 150.).abs() < 1., "centred down: {b:?}");
        assert!(b.w <= 480.);
    }

    #[test]
    fn a_press_on_the_backdrop_closes_the_dialog_and_a_press_in_the_panel_does_not() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        let panel = child(&ui, backdrop, 0);
        let t = panel;
        click_on(&mut ui, t);
        assert!(ui.is_live(backdrop), "a press in the panel keeps it open");
        click(&mut ui, point(5., 5.));
        assert!(!ui.is_live(backdrop));
    }

    #[test]
    fn escape_closes_the_dialog_and_close_overlay_closes_it_from_code() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        assert!(key(&mut ui, "escape"));
        assert!(!ui.is_live(backdrop));
        let backdrop = open(&mut ui);
        ui.close_overlay(backdrop);
        assert!(!ui.is_live(backdrop));
    }
}
