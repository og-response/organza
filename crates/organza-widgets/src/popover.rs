//! Popovers: a panel beside the control that opened it.

use std::time::Duration;

use organza::{Anchor, AnchorAlign, Color, El, NodeId, Overlay, Role, Ui, div, point};

use crate::Theme;
use crate::outline::focus_first;

/// The space between the control and the panel.
const GAP: f32 = 6.;
/// How long the panel takes to come.
const COME: Duration = Duration::from_millis(120);

impl Theme {
    /// Opens a panel with `content` under `owner`, or above it when there is no
    /// room below: for a few settings or a short explanation that need no page
    /// of their own. Call it from the `on_click` of a button, with the id that
    /// it gets. The panel follows `owner` and closes with it. The first focusable
    /// widget in it gets the focus. Escape and a press outside close it and give
    /// the focus back. It is at most 360 px wide, and scrolls when it is higher
    /// than the room. Returns the panel, which `Ui::close_overlay` closes from code.
    pub fn open_popover(&self, ui: &mut Ui, owner: NodeId, content: El) -> NodeId {
        let panel = div()
            .role(Role::Dialog)
            .max_w(360.)
            .flex_col()
            .overflow_y_scroll()
            .p(14.)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .rounded(self.radius + 4.)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            // Who works with the keys does not wait for what they open.
            .when(!ui.used_keyboard(), |panel| {
                panel.transition(COME).enter_from(|p| {
                    p.opacity = 0.;
                    p.transform.translate = point(0., -4.);
                })
            })
            // A press on the panel itself is not one outside it.
            .on_click(|_, _| {})
            .child(content);
        let overlay = Overlay {
            modal: true,
            on_dismiss: Some(Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id))),
            owner: Some(owner),
            anchor: Some(Anchor { node: owner, gap: GAP, align: AnchorAlign::Start, match_width: false }),
        };
        let id = ui.open_overlay(panel, overlay);
        ui.layout();
        focus_first(ui, id);
        id
    }
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, Role, Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    /// A page with a button that opens a popover with a switch in it.
    fn page() -> Ui {
        let theme = Theme::light();
        let t = theme.clone();
        let button = theme.button("Filter").on_click(move |ui, id| {
            let content = div().flex_col().child(t.switch(false, |_, _| {}).access_label("Only mine"));
            t.open_popover(ui, id, content);
        });
        ui_with(div().p(20.).flex_row().child(button))
    }

    fn button(ui: &Ui) -> NodeId {
        child(ui, widget(ui), 0)
    }

    #[test]
    fn it_opens_under_its_button_and_escape_gives_the_focus_back() {
        let mut ui = page();
        tab(&mut ui);
        key(&mut ui, "enter");
        settle(&mut ui);
        let panel = ui.overlays()[0];
        let (b, p) = (ui.bounds(button(&ui)).unwrap(), ui.bounds(panel).unwrap());
        assert_eq!((p.x, p.y), (b.x, b.y + b.h + 6.));
        assert_eq!(ui.focused(), Some(child(&ui, child(&ui, panel, 0), 0)), "the switch has the focus");
        assert!(focus_drawn(&ui, Theme::light().focus), "and shows it, since a key opened the panel");
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None), "an open panel rests");
        key(&mut ui, "escape");
        assert!(ui.overlays().is_empty());
        assert_eq!(ui.focused(), Some(button(&ui)));
    }

    #[test]
    fn a_press_outside_closes_it_and_one_on_the_panel_does_not() {
        let mut ui = page();
        let b = button(&ui);
        click_on(&mut ui, b);
        let panel = ui.overlays()[0];
        let r = ui.bounds(panel).unwrap();
        click(&mut ui, point(r.x + 3., r.y + 3.));
        assert!(ui.is_live(panel));
        click(&mut ui, point(390., 290.));
        assert!(!ui.is_live(panel));
    }

    #[test]
    fn it_goes_with_its_button_and_is_a_dialog_to_a_screen_reader() {
        let mut ui = page();
        let b = button(&ui);
        click_on(&mut ui, b);
        assert_eq!(ui.access_tree()[0].role, Role::Dialog);
        ui.remove(b);
        assert!(ui.overlays().is_empty());
    }
}
