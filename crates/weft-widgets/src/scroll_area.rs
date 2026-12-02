//! Scroll areas: a column that scrolls its content, with a thumb at its right
//! edge.

use std::cell::Cell;
use std::rc::Rc;

use weft::taffy::prelude::Dimension;
use weft::taffy::style::Display;
use weft::{DragEvent, DragPhase, El, NodeId, ScrollMetrics, Slot, Ui, div, point};

use crate::Theme;

/// The width of the track at the right edge.
const TRACK: f32 = 8.;
/// The width of the thumb inside the track.
const THUMB: f32 = 6.;
/// The shortest a thumb gets, in logical pixels.
const MIN_THUMB: f32 = 24.;

impl Theme {
    /// A scroll area that shows `content` and scrolls it vertically, with a
    /// thumb at the right edge. The thumb is hidden when the content fits, its
    /// length is the view squared over the content (at least 24 px), and it can
    /// be dragged. The app sets the size of the returned element.
    pub fn scroll_area(&self, content: El) -> El {
        let (view, thumb) = (Slot::default(), Slot::default());
        let drag: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
        let thumb_el = div()
            .slot(&thumb)
            .absolute()
            .left(1.)
            .w(THUMB)
            .h(MIN_THUMB)
            .rounded(THUMB / 2.)
            .bg(self.muted.opacity(0.6))
            .on_drag({
                let (view, drag) = (view.clone(), drag.clone());
                move |ui, _, e| drag_thumb(ui, &view, &drag, e)
            });
        let viewport = div()
            .slot(&view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .on_scroll_metrics(move |ui, _, m| place_thumb(ui, thumb.get(), m))
            .child(content);
        div().flex_row().child(viewport).child(div().w(TRACK).child(thumb_el))
    }
}

/// The length of the thumb for `m`: the view over the content, of a share of the track.
fn thumb_len(m: ScrollMetrics) -> f32 {
    (m.view * m.view / m.content).max(MIN_THUMB)
}

/// Shows the thumb at its place for `m`, or hides it when the content fits.
fn place_thumb(ui: &mut Ui, thumb: Option<NodeId>, m: ScrollMetrics) {
    let Some(thumb) = thumb else { return };
    if m.content <= m.view {
        ui.set_style(thumb, |s| s.display = Display::None);
        return;
    }
    let len = thumb_len(m);
    let travel = (m.view - len).max(0.);
    let top = travel * m.offset / (m.content - m.view);
    ui.set_style(thumb, |s| {
        s.display = Display::Block;
        s.size.height = Dimension::length(len);
    });
    ui.set_paint(thumb, |p| p.transform.translate = point(0., top));
}

/// Scrolls the content by the thumb's drag: a thumb move of one pixel moves the
/// content by the content's length over the thumb's travel.
fn drag_thumb(ui: &mut Ui, view: &Slot, drag: &Cell<Option<(f32, f32)>>, e: DragEvent) {
    match e.phase {
        DragPhase::Start => {
            if let Some(m) = view.get().and_then(|v| ui.scroll_metrics(v)) {
                drag.set(Some((e.pos.y, m.offset)));
            }
        }
        DragPhase::Move => {
            let (Some((from, offset)), Some(v)) = (drag.get(), view.get()) else { return };
            let Some(m) = ui.scroll_metrics(v) else { return };
            let travel = (m.view - thumb_len(m)).max(0.);
            if travel > 0. {
                ui.scroll_to(v, offset + (e.pos.y - from) * (m.content - m.view) / travel);
            }
        }
        DragPhase::End => drag.set(None),
    }
}

#[cfg(test)]
mod tests {
    use weft::{Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    /// A scroll area 100 px high around content of `height`. Returns the page
    /// with its viewport, and the thumb.
    fn area(height: f32) -> (Ui, weft::NodeId, weft::NodeId) {
        let content = div().w(50.).h(height);
        let root = Theme::light().scroll_area(content).h(100.);
        let ui = ui_with(root);
        let scroll = widget(&ui);
        let thumb = child(&ui, child(&ui, scroll, 1), 0);
        let viewport = child(&ui, scroll, 0);
        (ui, viewport, thumb)
    }

    fn thumb_height(ui: &Ui, thumb: weft::NodeId) -> f32 {
        ui.layout_size(thumb).map_or(0., |s| s.h)
    }

    fn thumb_top(ui: &Ui, thumb: weft::NodeId) -> f32 {
        ui.paint(thumb).map_or(0., |p| p.transform.translate.y)
    }

    #[test]
    fn the_thumb_is_hidden_when_the_content_fits() {
        let (ui, _, thumb) = area(50.);
        assert_eq!(ui.style(thumb).map(|s| s.display), Some(weft::taffy::Display::None));
    }

    #[test]
    fn the_thumb_is_the_view_squared_over_the_content_and_at_least_24_px() {
        let (ui, _, thumb) = area(400.);
        assert_eq!(thumb_height(&ui, thumb), 25.);
        let (ui, _, thumb) = area(1000.);
        assert_eq!(thumb_height(&ui, thumb), 24.);
    }

    #[test]
    fn the_thumb_is_at_the_top_at_offset_0_and_at_the_bottom_at_the_end() {
        let (mut ui, viewport, thumb) = area(400.);
        assert_eq!(thumb_top(&ui, thumb), 0.);
        ui.scroll_to(viewport, 300.);
        ui.prepare();
        assert_eq!(thumb_top(&ui, thumb), 75.);
    }

    #[test]
    fn dragging_the_thumb_scrolls_the_content_in_proportion() {
        let (mut ui, viewport, thumb) = area(400.);
        let at = centre(&ui, thumb);
        press(&mut ui, at);
        ui.dispatch(weft::Event::MouseMove { pos: point(at.x, at.y + 25.) });
        ui.prepare();
        let offset = ui.scroll_metrics(viewport).unwrap().offset;
        assert!((offset - 100.).abs() < 0.01, "25 px of thumb is 100 px of content: {offset}");
        release(&mut ui, point(at.x, at.y + 25.));
    }

    #[test]
    fn the_thumb_follows_a_change_of_the_content_in_the_same_frame() {
        let slot = weft::Slot::default();
        let content = div().w(50.).h(400.).slot(&slot);
        let mut ui = ui_with(Theme::light().scroll_area(content).h(100.));
        let thumb = child(&ui, child(&ui, widget(&ui), 1), 0);
        assert_eq!(thumb_height(&ui, thumb), 25.);
        ui.set_style(slot.get().unwrap(), |s| s.size.height = weft::taffy::Dimension::length(200.));
        ui.prepare();
        assert_eq!(thumb_height(&ui, thumb), 50.);
    }
}
