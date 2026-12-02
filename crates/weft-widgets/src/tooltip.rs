//! Tooltips: a small box of text that shows while the pointer is over an element.

use std::cell::Cell;
use std::rc::Rc;

use weft::taffy::prelude::LengthPercentageAuto;
use weft::{Color, DragPhase, El, NodeId, Overlay, Ui, div, text};

use crate::Theme;
use crate::place::place;

/// The gap between an element and its tooltip.
const GAP: f32 = 6.;

/// What a tooltip box shows: its text and how it looks.
struct Bubble {
    label: String,
    fill: Color,
    ink: Color,
    radius: f32,
    size: f32,
}

impl Bubble {
    /// The box. It ignores the pointer, so a box under the pointer does not
    /// hide its element.
    fn el(&self) -> El {
        div()
            .absolute()
            .ignore_pointer()
            .px(8.)
            .py(4.)
            .rounded(self.radius)
            .bg(self.fill)
            .text_size(self.size)
            .text_color(self.ink)
            .child(text(self.label.clone()))
    }
}

impl Theme {
    /// Shows `text` in a small box 6 px below `el` while the pointer is over
    /// it, or above it when there is no room below, inside the window. Leaving
    /// `el`, pressing it or removing it closes the box. It uses the `on_hover`
    /// and `on_drag` handlers of `el`, so a handler set on `el` before is replaced.
    pub fn tooltip(&self, el: El, text: &str) -> El {
        let open: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
        let bubble = Rc::new(Bubble { label: text.to_string(), fill: self.text, ink: self.background, radius: self.radius, size: self.text_size });
        let (press, leave) = (open.clone(), open.clone());
        el.on_hover(move |ui, id, entered| {
            if entered {
                show(ui, id, &open, &bubble);
            } else {
                hide(ui, &leave);
            }
        })
        .on_drag(move |ui, _, e| {
            if e.phase == DragPhase::Start {
                hide(ui, &press);
            }
        })
    }
}

/// Opens the box for `owner` unless one is open, and places it.
fn show(ui: &mut Ui, owner: NodeId, open: &Cell<Option<NodeId>>, bubble: &Bubble) {
    if open.get().is_some_and(|t| ui.is_live(t)) {
        return;
    }
    let Some(anchor) = ui.bounds(owner) else { return };
    let tip = ui.open_overlay(bubble.el(), Overlay { owner: Some(owner), ..Default::default() });
    open.set(Some(tip));
    ui.layout();
    let Some(size) = ui.layout_size(tip) else { return };
    let at = place(anchor, size, ui.viewport(), anchor.x + (anchor.w - size.w) / 2., GAP);
    ui.set_style(tip, |s| {
        s.inset.left = LengthPercentageAuto::length(at.x);
        s.inset.top = LengthPercentageAuto::length(at.y);
    });
}

/// Closes the box that `open` holds, if any.
fn hide(ui: &mut Ui, open: &Cell<Option<NodeId>>) {
    if let Some(tip) = open.take() {
        ui.close_overlay(tip);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use weft::{Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    fn element(theme: &Theme) -> weft::El {
        theme.tooltip(div().w(100.).h(30.), "Copy")
    }

    fn tip(ui: &Ui) -> weft::NodeId {
        ui.overlays()[0]
    }

    #[test]
    fn hovering_shows_the_text_6_px_below_and_leaving_hides_it() {
        let mut ui = ui_with(element(&Theme::light()));
        move_to(&mut ui, point(50., 15.));
        assert_eq!(ui.overlays().len(), 1);
        assert_eq!(ui.bounds(tip(&ui)).map(|b| b.y), Some(36.));
        move_to(&mut ui, point(50., 200.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn the_box_is_above_the_element_when_there_is_no_room_below() {
        let mut ui = ui_with(weft::div().size_full().child(weft::div().h(270.)).child(Theme::light().tooltip(weft::div().w(100.).h(30.), "Copy")));
        move_to(&mut ui, point(50., 285.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.bottom() <= 270. + 30., "above: {b:?}");
        assert!(b.y + b.h <= 300.);
    }

    #[test]
    fn the_box_stays_inside_the_window() {
        let root = weft::div().size_full().child(weft::div().h(10.)).child(weft::div().w(4.).h(30.).child(weft::div()));
        let el = Theme::light().tooltip(weft::div().w(4.).h(30.).absolute().left(396.).top(0.), "A long tooltip text");
        let mut ui = ui_with(root.child(el));
        move_to(&mut ui, point(397., 5.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.x >= 0. && b.right() <= 400., "{b:?}");
    }

    #[test]
    fn a_press_on_the_element_hides_the_box() {
        let mut ui = ui_with(element(&Theme::light()));
        move_to(&mut ui, point(50., 15.));
        press(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn removing_the_element_closes_the_box_and_the_box_is_not_modal() {
        let mut ui = ui_with(element(&Theme::light()));
        move_to(&mut ui, point(50., 15.));
        assert!(ui.hit_test(point(300., 200.)).is_some(), "the page under a tooltip still gets presses");
        ui.remove(widget(&ui));
        assert!(ui.overlays().is_empty());
    }

    /// Moves the box so that it covers the point (50, 15) of the element.
    fn put_box_over_the_element(ui: &mut Ui) {
        let b = tip(ui);
        ui.set_style(b, |s| {
            s.inset.left = weft::taffy::prelude::LengthPercentageAuto::length(20.);
            s.inset.top = weft::taffy::prelude::LengthPercentageAuto::length(5.);
        });
        ui.prepare();
        let at = ui.bounds(b).unwrap();
        assert!(at.x <= 50. && 50. <= at.right() && at.y <= 15. && 15. <= at.bottom(), "the box covers the point: {at:?}");
    }

    #[test]
    fn a_box_under_the_pointer_stays_open_and_the_element_stays_hovered() {
        let mut ui = ui_with(element(&Theme::light()));
        move_to(&mut ui, point(50., 15.));
        put_box_over_the_element(&mut ui);
        move_to(&mut ui, point(51., 16.));
        move_to(&mut ui, point(52., 17.));
        assert_eq!(ui.overlays().len(), 1, "the box under the pointer does not close");
        move_to(&mut ui, point(200., 200.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_press_under_the_box_reaches_the_element() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let el = Theme::light().tooltip(div().w(100.).h(30.).on_click(move |_, _| c.set(c.get() + 1)), "Copy");
        let mut ui = ui_with(el);
        move_to(&mut ui, point(50., 15.));
        put_box_over_the_element(&mut ui);
        click(&mut ui, point(51., 16.));
        assert_eq!(clicks.get(), 1);
    }
}
