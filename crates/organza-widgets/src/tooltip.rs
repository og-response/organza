//! Tooltips: a small box of text that shows while the pointer is over an element.

use std::cell::Cell;
use std::rc::Rc;

use organza::{Anchor, AnchorAlign, Color, DragPhase, El, NodeId, Overlay, Ui, div, text};

use crate::Theme;

/// The gap between an element and its tooltip.
const GAP: f32 = 6.;
/// The widest a tooltip box gets. Longer text wraps.
const MAX_WIDTH: f32 = 280.;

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
            .ignore_pointer()
            .access_hidden()
            .max_w(MAX_WIDTH)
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
    /// Shows `text` in a small box, centred 6 px below `el` while the pointer
    /// is over it, or above it when there is no room below, inside the window.
    /// The box is at most 280 px wide, and longer text wraps. Empty text shows
    /// nothing. Leaving `el`, pressing it or removing it closes the box. Its
    /// `on_hover` and `on_drag` are added to those `el` already has, so both run.
    pub fn tooltip(&self, el: El, text: &str) -> El {
        let el = if text.is_empty() { el } else { el.access_help(text) };
        let open: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
        let bubble = Rc::new(Bubble {
            label: text.to_string(),
            fill: self.text,
            ink: self.background,
            radius: self.radius,
            size: self.text_size,
        });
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

/// Opens the box for `owner`, anchored to it, unless one is open or the text
/// is empty.
fn show(ui: &mut Ui, owner: NodeId, open: &Cell<Option<NodeId>>, bubble: &Bubble) {
    if bubble.label.is_empty() || open.get().is_some_and(|t| ui.is_live(t)) {
        return;
    }
    let anchor = Anchor { node: owner, gap: GAP, align: AnchorAlign::Center, match_width: false };
    let tip = ui.open_overlay(bubble.el(), Overlay { owner: Some(owner), anchor: Some(anchor), ..Default::default() });
    open.set(Some(tip));
    ui.layout();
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

    use organza::{Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    fn element(theme: &Theme) -> organza::El {
        theme.tooltip(div().w(100.).h(30.), "Copy")
    }

    fn tip(ui: &Ui) -> organza::NodeId {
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
    fn the_box_is_centred_across_the_element() {
        let mut ui = ui_with(element(&Theme::light()));
        move_to(&mut ui, point(50., 15.));
        let (b, e) = (ui.bounds(tip(&ui)).unwrap(), ui.bounds(widget(&ui)).unwrap());
        assert!((b.x + b.w / 2. - (e.x + e.w / 2.)).abs() < 0.01, "centred: {b:?} over {e:?}");
    }

    #[test]
    fn a_long_text_is_at_most_280_px_wide_and_wraps() {
        let long = "A tooltip text that is long enough to need more than one line of its own space";
        let mut ui = ui_with(Theme::light().tooltip(div().w(100.).h(30.), long));
        move_to(&mut ui, point(50., 15.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.w <= 280. + 0.01, "at most 280 wide: {b:?}");
        let short = ui_with(Theme::light().tooltip(div().w(100.).h(30.), "A"));
        let mut short = short;
        move_to(&mut short, point(50., 15.));
        let one = short.bounds(tip(&short)).unwrap().h;
        assert!(b.h > one * 1.5, "more than one line: {b:?} against {one}");
    }

    #[test]
    fn an_empty_text_shows_no_tooltip() {
        let mut ui = ui_with(Theme::light().tooltip(div().w(100.).h(30.), ""));
        move_to(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_tooltip_on_an_element_with_a_hover_handler_keeps_both() {
        let entered = Rc::new(Cell::new(0));
        let e = entered.clone();
        let el = div().w(100.).h(30.).on_hover(move |_, _, on| e.set(e.get() + usize::from(on)));
        let mut ui = ui_with(Theme::light().tooltip(el, "Copy"));
        move_to(&mut ui, point(50., 15.));
        assert_eq!(entered.get(), 1, "the element's own hover handler runs");
        assert_eq!(ui.overlays().len(), 1, "and the tooltip opens");
    }

    #[test]
    fn the_box_is_above_the_element_when_there_is_no_room_below() {
        let mut ui = ui_with(
            organza::div()
                .size_full()
                .child(organza::div().h(270.))
                .child(Theme::light().tooltip(organza::div().w(100.).h(30.), "Copy")),
        );
        move_to(&mut ui, point(50., 285.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.bottom() <= 270. + 30., "above: {b:?}");
        assert!(b.y + b.h <= 300.);
    }

    #[test]
    fn the_box_stays_inside_the_window() {
        let root = organza::div()
            .size_full()
            .child(organza::div().h(10.))
            .child(organza::div().w(4.).h(30.).child(organza::div()));
        let el =
            Theme::light().tooltip(organza::div().w(4.).h(30.).absolute().left(396.).top(0.), "A long tooltip text");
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
            s.inset.left = organza::taffy::prelude::LengthPercentageAuto::length(20.);
            s.inset.top = organza::taffy::prelude::LengthPercentageAuto::length(5.);
        });
        ui.prepare();
        let at = ui.bounds(b).unwrap();
        assert!(
            at.x <= 50. && 50. <= at.right() && at.y <= 15. && 15. <= at.bottom(),
            "the box covers the point: {at:?}"
        );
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
