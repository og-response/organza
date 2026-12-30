//! Drawers: a panel that slides in from an edge of the window.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Color, Curve, El, NodeId, Overlay, Point, Role, Slot, Timing, Ui, div, point};

use crate::Theme;
use crate::outline::focus_first;
use crate::scroll_area::TRACK;

/// The width of a drawer at a side, and the most height of one at the bottom.
const SIZE: f32 = 320.;
/// What stays free of the page beside a drawer in a small window, to press on.
const FREE: f32 = 48.;
/// The space between the content and the edges of the drawer.
const PADDING: f32 = 24.;
/// How long a drawer takes to come and to go.
const SLIDE: Duration = Duration::from_millis(220);

/// The edge of the window that a drawer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerSide {
    /// The left edge.
    Left,
    /// The right edge.
    Right,
    /// The bottom edge.
    Bottom,
}

/// The open drawer.
struct Drawer {
    shade: Slot,
    panel: Slot,
    /// Where the panel is when it is out of the window.
    away: Point,
    closing: Cell<bool>,
}

impl Drawer {
    /// Slides the drawer out, and closes the overlay `id` when it is gone.
    fn close(&self, ui: &mut Ui, id: NodeId) {
        if ui.reduced_motion() {
            ui.close_overlay(id);
        }
        if self.closing.replace(true) {
            return;
        }
        if let (Some(shade), Some(panel)) = (self.shade.get(), self.panel.get()) {
            ui.set_opacity(shade, 0.);
            ui.set_paint(panel, |p| p.transform.translate = self.away);
        }
        ui.after(id, SLIDE, |ui, id| ui.close_overlay(id));
    }
}

impl Theme {
    /// Opens a drawer with `content` that slides in from `side` over the dimmed
    /// page: for a menu, the parts of an item or filters. At a side it is as high
    /// as the window and 320 px wide, and at the bottom as wide as the window and
    /// at most 320 px high, but it leaves 48 px of the page free. The content
    /// scrolls when it is longer. The first focusable widget gets the focus.
    /// Escape and a press beside the drawer slide it out and give the focus back.
    /// Returns the overlay, which `Ui::close_overlay` closes from code, at once.
    /// Reduced motion lets it come and go at once too.
    pub fn open_drawer(&self, ui: &mut Ui, side: DrawerSide, content: El) -> NodeId {
        let window = ui.viewport();
        let slide = Timing::ease(SLIDE, Curve::Out);
        let room = if side == DrawerSide::Bottom { window.h } else { window.w };
        let size = SIZE.min(room - FREE).max(0.);
        let away = match side {
            DrawerSide::Left => point(-size, 0.),
            DrawerSide::Right => point(size, 0.),
            DrawerSide::Bottom => point(0., size),
        };
        let drawer =
            Rc::new(Drawer { shade: Slot::default(), panel: Slot::default(), away, closing: Cell::new(false) });
        let content = div().pt(PADDING).pb(PADDING).pl(PADDING).pr(PADDING - TRACK).child(content);
        let panel = div()
            .slot(&drawer.panel)
            .role(Role::Dialog)
            .absolute()
            .flex_col()
            .bg(self.surface)
            .shadow(Color::BLACK.opacity(0.25), point(0., 0.), 24., 0.)
            .transition(slide)
            .enter_from(move |p| p.transform.translate = away)
            .on_click(|_, _| {});
        let panel = match side {
            DrawerSide::Left => panel.top(0.).bottom(0.).left(0.).w(size),
            DrawerSide::Right => panel.top(0.).bottom(0.).right(0.).w(size),
            DrawerSide::Bottom => panel.left(0.).right(0.).bottom(0.).max_h(size),
        };
        let shade = div()
            .slot(&drawer.shade)
            .absolute()
            .top(0.)
            .bottom(0.)
            .left(0.)
            .right(0.)
            .bg(Color::BLACK.opacity(0.4))
            .transition(slide)
            .enter_from(|p| p.opacity = 0.);
        let (press, dismiss) = (drawer.clone(), drawer);
        let page = div()
            .size_full()
            .overflow_hidden()
            .on_click(move |ui, id| press.close(ui, id))
            .child(shade)
            .child(panel.child(self.scroll_area(content).flex_1().min_h_0()));
        let on_dismiss = Box::new(move |ui: &mut Ui, id: NodeId| dismiss.close(ui, id));
        let id = ui.open_overlay(page, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() });
        focus_first(ui, id);
        id
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{NodeId, Rect, Role, Ui, div, point};

    use super::*;
    use crate::test_support::*;

    fn open(side: DrawerSide) -> (Ui, NodeId, Instant) {
        let theme = Theme::light();
        let mut ui = ui_with(theme.button("Menu"));
        tab(&mut ui);
        let start = Instant::now();
        ui.advance_to(start);
        let id = theme.open_drawer(&mut ui, side, theme.button("Home"));
        ui.prepare();
        (ui, id, start)
    }

    fn panel(ui: &Ui, id: NodeId) -> Rect {
        ui.bounds(child(ui, id, 1)).expect("laid out")
    }

    #[test]
    fn it_lies_at_its_edge_and_leaves_some_of_the_page_free() {
        // The window is 400 by 300.
        for (side, want) in
            [(DrawerSide::Left, Rect::new(0., 0., 320., 300.)), (DrawerSide::Right, Rect::new(80., 0., 320., 300.))]
        {
            let (ui, id, _) = open(side);
            assert_eq!(panel(&ui, id), want, "{side:?}");
        }
        let (ui, id, _) = open(DrawerSide::Bottom);
        let p = panel(&ui, id);
        assert_eq!((p.x, p.w, p.y + p.h), (0., 400., 300.));
        assert!(p.h > 48. && p.h <= 252.);
    }

    #[test]
    fn it_slides_in_and_escape_slides_it_out_and_gives_the_focus_back() {
        let (mut ui, id, start) = open(DrawerSide::Left);
        assert!(ui.wants_frame());
        ui.advance_to(start + SLIDE);
        ui.prepare();
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None), "an open drawer rests");
        assert!(ui.access_tree().iter().any(|n| n.role == Role::Dialog));
        key(&mut ui, "escape");
        assert!(ui.is_live(id), "it is on its way out");
        key(&mut ui, "escape");
        ui.start_frame(start + SLIDE * 2);
        ui.prepare();
        assert!(!ui.is_live(id));
        assert_eq!(ui.focused(), Some(widget(&ui)));
    }

    #[test]
    fn a_press_on_the_page_closes_it_and_one_on_the_drawer_does_not() {
        let (mut ui, id, start) = open(DrawerSide::Left);
        ui.advance_to(start + SLIDE);
        ui.prepare();
        click(&mut ui, point(200., 280.));
        ui.start_frame(start + SLIDE * 3);
        ui.prepare();
        assert!(ui.is_live(id));
        click(&mut ui, point(390., 150.));
        ui.start_frame(start + SLIDE * 5);
        ui.prepare();
        assert!(!ui.is_live(id));
    }

    #[test]
    fn with_reduced_motion_it_comes_and_goes_at_once() {
        let theme = Theme::light();
        let mut ui = ui_with(div());
        ui.set_reduced_motion(true);
        let id = theme.open_drawer(&mut ui, DrawerSide::Right, div().h(20.));
        ui.prepare();
        assert!(!ui.wants_frame());
        key(&mut ui, "escape");
        assert!(!ui.is_live(id));
    }
}
