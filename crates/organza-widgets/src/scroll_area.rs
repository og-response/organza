//! Scroll areas: a column that scrolls its content, with a thumb at its right
//! edge.

use organza::style::Dimension;
use organza::style::Display;
use organza::{DragEvent, DragPhase, El, Local, NodeId, Point, Rect, ScrollMetrics, Slot, Ui, div, point};

use crate::Theme;

/// The width of the track at the right edge.
pub(crate) const TRACK: f32 = 8.;
/// The width of the thumb inside the track.
const THUMB: f32 = 6.;
/// The shortest a thumb gets, in logical pixels.
const MIN_THUMB: f32 = 24.;

/// An `on_wheel` for a row that scrolls sideways: the wheel of a mouse, which only turns up and down, goes along it.
pub(crate) fn along(ui: &mut Ui, row: NodeId, delta: Point) -> bool {
    let from = ui.scroll_x(row);
    if let Some(from) = from.filter(|_| delta.x == 0.) {
        ui.scroll_to_x(row, from + delta.y);
    }
    delta.x == 0. && ui.scroll_x(row) != from
}

/// Scrolls `row`, whose box is `room`, as little as shows the `item` in it, and nothing around the row.
pub(crate) fn show_in(ui: &mut Ui, row: NodeId, room: Rect, item: Rect) {
    let by = (item.x - room.x).min(0.) + (item.right() - room.right()).min(item.x - room.x).max(0.);
    if by != 0. {
        ui.scroll_to_x(row, ui.scroll_x(row).unwrap_or(0.) + by);
    }
}

/// Scrolls `row` as little as shows the `item` in it whole.
pub(crate) fn reveal_in(ui: &mut Ui, row: NodeId, item: NodeId) {
    if let (Some(room), Some(item)) = (ui.bounds(row), ui.bounds(item)) {
        show_in(ui, row, room, item);
    }
}

/// Makes `row` scroll sideways when it has no room for its `items`, also by the wheel of a mouse, and shows the one that
/// `now` gives whenever the row or all that is in it gets another width.
pub(crate) fn keeps_in_view(row: El, items: Vec<Slot>, now: impl Fn() -> usize + 'static) -> El {
    // The widths of the row and of all in it that the item was last scrolled into view for.
    let fitted = Local::new((0., 0.));
    let last = fitted.clone();
    row.local(&fitted).overflow_x_scroll().on_wheel(along).on_scroll_metrics(move |ui, row, m| {
        // Else the user has scrolled to others.
        let size = (m.view.w, m.content.w);
        if last.get() != size {
            last.set(size);
            if let Some(item) = items.get(now()).and_then(Slot::get) {
                reveal_in(ui, row, item);
            }
        }
    })
}

impl Theme {
    /// A scroll area that shows `content` and scrolls it vertically, with a
    /// thumb at the right edge. The thumb is hidden when the content fits, its
    /// length is the view squared over the content (at least 24 px, at most
    /// the track), and it can be dragged. A press on the thumb drags from
    /// there; a press elsewhere on the track first moves the thumb's middle to
    /// the pointer. The wheel scrolls the content from anywhere over the area,
    /// the track included, and at an end of the content it goes on to an outer
    /// scroll box. The app sets the size of the returned element. A scroll area
    /// cuts what is drawn outside its box, so give its content 4 px of padding
    /// to show the focus rings at its edge.
    pub fn scroll_area(&self, content: El) -> El {
        let view = Slot::default();
        let viewport = div().slot(&view).flex_1().min_w_0().min_h_0().overflow_y_scroll().child(content);
        self.thumbed(&view, viewport)
    }

    /// A scroll area whose thumb lies over `content`, which so reaches the right edge. While the content fits, nothing lies
    /// over it.
    pub(crate) fn scroll_over(&self, content: El) -> El {
        let view = Slot::default();
        let viewport = div().slot(&view).flex_1().min_w_0().min_h_0().overflow_y_scroll().child(content);
        self.with_track(&view, viewport, true)
    }

    /// Puts the thumb of a scroll area at the right of `viewport`, a box that
    /// scrolls down and whose [`Slot`] is `view`. For a view that makes its own
    /// rows, as one with a [`VirtualGrid`](organza::VirtualGrid) does.
    pub fn thumbed(&self, view: &Slot, viewport: El) -> El {
        self.with_track(view, viewport, false)
    }

    /// Puts the track with the thumb beside `viewport`, or `over` its right edge.
    pub(crate) fn with_track(&self, view: &Slot, viewport: El, over: bool) -> El {
        let (view, thumb) = (view.clone(), Slot::default());
        let drag = Local::new(None);
        let thumb_el = div()
            .slot(&thumb)
            .absolute()
            .left(1.)
            .w(THUMB)
            .h(MIN_THUMB)
            .rounded(THUMB / 2.)
            .bg(self.muted.opacity(0.6));
        let viewport = viewport.on_scroll_metrics({
            let thumb = thumb.clone();
            move |ui, _, m| {
                place_thumb(ui, thumb.get(), m);
                if let Some(track) = thumb.get().filter(|_| over).and_then(|thumb| ui.parent(thumb)) {
                    let shows = m.content.h > m.view.h;
                    ui.set_style(track, |s| s.display = if shows { Display::Block } else { Display::None });
                }
            }
        });
        let track = div()
            .local(&drag)
            .w(TRACK)
            .on_drag({
                let (view, thumb, drag) = (view.clone(), thumb.clone(), drag.clone());
                move |ui, _, e| drag_track(ui, &view, &thumb, &drag, e)
            })
            .when(over, |track| track.absolute().top(0.).right(0.).bottom(0.))
            .child(thumb_el);
        div().relative().flex_row().on_wheel(move |ui, _, d| scroll_by(ui, &view, d.y)).child(viewport).child(track)
    }
}

/// Scrolls the content of the area by `dy`. Returns whether it moved, so at
/// an end the wheel goes on to the outer scroll box.
fn scroll_by(ui: &mut Ui, view: &Slot, dy: f32) -> bool {
    let Some(v) = view.get() else { return false };
    let before = ui.scroll_y(v).unwrap_or(0.);
    ui.scroll_to(v, before + dy);
    ui.scroll_y(v) != Some(before)
}

/// The length of the thumb for `m`: the view over the content, of a share of
/// the track, at least 24 px and at most the track's length.
fn thumb_len(m: ScrollMetrics) -> f32 {
    (m.view.h * m.view.h / m.content.h).max(MIN_THUMB).min(m.view.h)
}

/// Shows the thumb at its place for `m`, or hides it when the content fits.
fn place_thumb(ui: &mut Ui, thumb: Option<NodeId>, m: ScrollMetrics) {
    let Some(thumb) = thumb else { return };
    if m.content.h <= m.view.h {
        ui.set_style(thumb, |s| s.display = Display::None);
        return;
    }
    let len = thumb_len(m);
    let travel = (m.view.h - len).max(0.);
    let top = travel * m.offset.y / (m.content.h - m.view.h);
    ui.set_style(thumb, |s| {
        s.display = Display::Block;
        s.size.height = Dimension::Length(len);
    });
    ui.set_paint(thumb, |p| p.transform.translate = point(0., top));
}

/// Drags the content along the track. A press on the thumb keeps the point of
/// the thumb that was pressed under the pointer. A press elsewhere on the track
/// first moves the thumb's middle to the pointer, as far as it can go, and
/// drags from there. `drag` holds the pointer's y in the track and the offset
/// at the start. Both are in the track's own box, so a scale does not skew them.
fn drag_track(ui: &mut Ui, view: &Slot, thumb: &Slot, drag: &Local<Option<(f32, f32)>>, e: DragEvent) {
    match e.phase {
        DragPhase::Start => {
            let (Some(v), Some(t)) = (view.get(), thumb.get()) else { return };
            let Some(m) = ui.scroll_metrics(v) else { return };
            if m.content.h <= m.view.h {
                return;
            }
            let len = thumb_len(m);
            let top = ui.paint(t).map_or(0., |p| p.transform.translate.y);
            let travel = (m.view.h - len).max(0.);
            if !(top..top + len).contains(&e.local.y) && travel > 0. {
                let at = (e.local.y - len / 2.).clamp(0., travel);
                ui.scroll_to(v, at * (m.content.h - m.view.h) / travel);
            }
            let offset = ui.scroll_metrics(v).map_or(0., |m| m.offset.y);
            drag.set(Some((e.local.y, offset)));
        }
        DragPhase::Move => {
            let (Some((from, offset)), Some(v)) = (drag.get(), view.get()) else { return };
            let Some(m) = ui.scroll_metrics(v) else { return };
            let travel = (m.view.h - thumb_len(m)).max(0.);
            if travel > 0. {
                ui.scroll_to(v, offset + (e.local.y - from) * (m.content.h - m.view.h) / travel);
            }
        }
        DragPhase::End => drag.set(None),
    }
}

#[cfg(test)]
mod tests {
    use organza::{Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    /// A scroll area 100 px high around content of `height`. Returns the page
    /// with its viewport, and the thumb.
    fn area(height: f32) -> (Ui, organza::NodeId, organza::NodeId) {
        let content = div().w(50.).h(height);
        let root = Theme::light().scroll_area(content).h(100.);
        let ui = ui_with(root);
        let scroll = widget(&ui);
        let thumb = child(&ui, child(&ui, scroll, 1), 0);
        let viewport = child(&ui, scroll, 0);
        (ui, viewport, thumb)
    }

    fn thumb_height(ui: &Ui, thumb: organza::NodeId) -> f32 {
        ui.layout_size(thumb).map_or(0., |s| s.h)
    }

    fn thumb_top(ui: &Ui, thumb: organza::NodeId) -> f32 {
        ui.paint(thumb).map_or(0., |p| p.transform.translate.y)
    }

    #[test]
    fn the_thumb_is_hidden_when_the_content_fits() {
        let (ui, _, thumb) = area(50.);
        assert_eq!(ui.style(thumb).map(|s| s.display), Some(organza::style::Display::None));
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
        ui.dispatch(organza::Event::MouseMove { pos: point(at.x, at.y + 25.) });
        ui.prepare();
        let offset = ui.scroll_metrics(viewport).unwrap().offset.y;
        assert!((offset - 100.).abs() < 0.01, "25 px of thumb is 100 px of content: {offset}");
        release(&mut ui, point(at.x, at.y + 25.));
    }

    #[test]
    fn a_press_on_the_thumb_starts_the_drag_from_there_and_the_content_does_not_jump() {
        let (mut ui, viewport, thumb) = area(400.);
        let at = centre(&ui, thumb);
        press(&mut ui, at);
        assert_eq!(ui.scroll_metrics(viewport).unwrap().offset.y, 0., "no jump on the press");
        release(&mut ui, at);
    }

    #[test]
    fn a_press_on_the_track_moves_the_middle_of_the_thumb_there_and_drags_from_it() {
        let (mut ui, viewport, thumb) = area(400.);
        let x = ui.bounds(thumb).expect("laid out").x + 2.;
        press(&mut ui, point(x, 50.));
        let offset = ui.scroll_metrics(viewport).unwrap().offset.y;
        assert!((offset - 150.).abs() < 0.01, "the thumb centre is at the pointer: {offset}");
        ui.dispatch(organza::Event::MouseMove { pos: point(x, 60.) });
        ui.prepare();
        let offset = ui.scroll_metrics(viewport).unwrap().offset.y;
        assert!((offset - 190.).abs() < 0.01, "the drag goes on from there: {offset}");
        release(&mut ui, point(x, 60.));
    }

    #[test]
    fn a_press_on_the_track_moves_the_thumb_as_far_as_it_can_go() {
        let (mut ui, viewport, thumb) = area(400.);
        let x = ui.bounds(thumb).expect("laid out").x + 2.;
        press(&mut ui, point(x, 99.));
        let offset = ui.scroll_metrics(viewport).unwrap().offset.y;
        assert!((offset - 300.).abs() < 0.01, "the thumb is at the bottom: {offset}");
        release(&mut ui, point(x, 99.));
    }

    #[test]
    fn a_drag_under_a_scale_of_2_moves_the_thumb_with_the_pointer() {
        let root = div()
            .absolute()
            .left(150.)
            .top(100.)
            .w(100.)
            .scale(2.)
            .child(Theme::light().scroll_area(div().w(50.).h(400.)).h(100.));
        let mut ui = ui_with(root);
        let wrapper = widget(&ui);
        let scroll = child(&ui, wrapper, 0);
        let (viewport, thumb) = (child(&ui, scroll, 0), child(&ui, child(&ui, scroll, 1), 0));
        let at = drawn_centre_at_2(&ui, wrapper, thumb);
        press(&mut ui, at);
        ui.dispatch(organza::Event::MouseMove { pos: point(at.x, at.y + 40.) });
        ui.prepare();
        let offset = ui.scroll_metrics(viewport).unwrap().offset.y;
        assert!((offset - 80.).abs() < 0.01, "20 px of thumb is 80 px of content, drawn as 40 px: {offset}");
        release(&mut ui, point(at.x, at.y + 40.));
    }

    #[test]
    fn the_thumb_is_never_longer_than_the_track_at_any_height() {
        let content = div().w(50.).h(400.);
        let ui = ui_with(Theme::light().scroll_area(content).h(10.));
        let thumb = child(&ui, child(&ui, widget(&ui), 1), 0);
        assert!(thumb_height(&ui, thumb) <= 10. + 0.01, "{}", thumb_height(&ui, thumb));
    }

    #[test]
    fn the_thumb_follows_a_change_of_the_content_in_the_same_frame() {
        let slot = organza::Slot::default();
        let content = div().w(50.).h(400.).slot(&slot);
        let mut ui = ui_with(Theme::light().scroll_area(content).h(100.));
        let thumb = child(&ui, child(&ui, widget(&ui), 1), 0);
        assert_eq!(thumb_height(&ui, thumb), 25.);
        ui.set_style(slot.get().unwrap(), |s| s.size.height = organza::style::Dimension::Length(200.));
        ui.prepare();
        assert_eq!(thumb_height(&ui, thumb), 50.);
    }

    #[test]
    fn the_wheel_over_the_track_scrolls_the_content() {
        let (mut ui, viewport, thumb) = area(400.);
        let track = ui.parent(thumb).expect("the thumb is in the track");
        let b = ui.bounds(track).expect("laid out");
        ui.dispatch(organza::Event::Scroll { pos: point(b.x + 4., 90.), delta: point(0., 40.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(40.));
    }

    #[test]
    fn at_the_end_of_the_content_the_wheel_over_the_track_goes_on_to_an_outer_scroll_box() {
        let (outer, area_slot) = (organza::Slot::default(), organza::Slot::default());
        let mut ui = ui_with(
            div()
                .h(100.)
                .overflow_y_scroll()
                .slot(&outer)
                .child(Theme::light().scroll_area(div().w(50.).h(400.)).h(100.).slot(&area_slot))
                .child(div().h(300.)),
        );
        let area = area_slot.get().expect("mounted");
        let viewport = child(&ui, area, 0);
        ui.scroll_to(viewport, 300.);
        ui.prepare();
        let track = child(&ui, area, 1);
        let b = ui.bounds(track).expect("laid out");
        ui.dispatch(organza::Event::Scroll { pos: point(b.x + 4., 90.), delta: point(0., 30.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(300.), "the content is at its end");
        assert_eq!(ui.scroll_y(outer.get().expect("mounted")), Some(30.), "the outer box scrolls");
    }
}

#[cfg(test)]
mod props {
    use organza::{Point, ScrollMetrics, Size};

    use super::*;

    // 8b28834: a thumb was longer than its track in a short view.
    #[test]
    fn the_thumb_is_never_longer_than_the_track_or_shorter_than_24_px_unless_the_track_is() {
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % u64::from(n)) as f32
        };
        for _ in 0..2000 {
            let view = 1. + next(600);
            let content = view + 1. + next(5000);
            let m = ScrollMetrics {
                offset: Point { x: 0., y: 0. },
                view: Size { w: 100., h: view },
                content: Size { w: 100., h: content },
            };
            let len = thumb_len(m);
            assert!(
                len <= view + 1e-3 && len >= MIN_THUMB.min(view) - 1e-3,
                "view {view}, content {content}: thumb {len}"
            );
            assert!(len >= view * view / content - 1e-3 || len == view, "the thumb shows the share of the view");
        }
    }
}
