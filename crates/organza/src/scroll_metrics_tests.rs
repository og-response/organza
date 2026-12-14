//! Scroll metrics and the handler that hears of their changes, on the headless `FakeText` backend.

use std::cell::RefCell;
use std::rc::Rc;

use crate::style;
use crate::text::FakeText;
use crate::*;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

type Log = Rc<RefCell<Vec<ScrollMetrics>>>;

fn logging(log: &Log) -> impl FnMut(&mut Ui, NodeId, ScrollMetrics) + 'static {
    let log = log.clone();
    move |_, _, m| log.borrow_mut().push(m)
}

/// Metrics of a vertical container in the 800 wide window, which has no sideways scroll.
fn metrics(y: f32, view: f32, content: f32) -> ScrollMetrics {
    ScrollMetrics { offset: point(0., y), view: size(800., view), content: size(800., content) }
}

#[test]
fn a_scroll_container_reports_how_far_it_is_scrolled_and_what_it_shows() {
    let slot = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().h(100.).overflow_y_scroll().slot(&slot).child(div().h(300.))));
    let id = slot.get().unwrap();
    assert_eq!(ui.scroll_metrics(id), Some(metrics(0., 100., 300.)));
    ui.scroll_to(id, 150.);
    assert_eq!(ui.scroll_metrics(id), Some(metrics(150., 100., 300.)));
    ui.scroll_to(id, 900.);
    assert_eq!(ui.scroll_metrics(id), Some(metrics(200., 100., 300.)), "the offset is clamped to the content");
}

#[test]
fn content_equals_view_when_nothing_can_scroll() {
    let slot = Slot::default();
    let ui = ui_of(div().size_full().child(div().h(50.).overflow_y_scroll().slot(&slot).child(div().h(20.))));
    assert_eq!(ui.scroll_metrics(slot.get().unwrap()), Some(metrics(0., 50., 50.)));
}

#[test]
fn a_node_that_is_not_a_scroll_container_has_no_metrics() {
    let plain = Slot::default();
    let layered = Slot::default();
    let ui = ui_of(div().size_full().child(div().h(50.).slot(&plain)).child(div().h(50.).layer().slot(&layered)));
    assert_eq!(ui.scroll_metrics(plain.get().unwrap()), None);
    assert_eq!(ui.scroll_metrics(layered.get().unwrap()), None);
}

#[test]
fn the_handler_is_called_once_at_the_first_frame_and_not_again_without_a_change() {
    let log = Log::default();
    let mut ui = ui_of(
        div()
            .size_full()
            .child(div().h(100.).overflow_y_scroll().on_scroll_metrics(logging(&log)).child(div().h(300.))),
    );
    assert_eq!(*log.borrow(), vec![metrics(0., 100., 300.)]);
    ui.prepare();
    ui.prepare();
    assert_eq!(log.borrow().len(), 1);
}

#[test]
fn the_handler_is_called_when_the_content_or_the_offset_changes() {
    let log = Log::default();
    let scroll = Slot::default();
    let child = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .h(100.)
                .overflow_y_scroll()
                .slot(&scroll)
                .on_scroll_metrics(logging(&log))
                .child(div().h(300.).slot(&child)),
        ),
    );
    ui.set_style(child.get().unwrap(), |s| s.size.height = style::Dimension::Length(400.));
    ui.prepare();
    assert_eq!(log.borrow().last(), Some(&metrics(0., 100., 400.)));
    ui.scroll_to(scroll.get().unwrap(), 60.);
    ui.prepare();
    assert_eq!(log.borrow().last(), Some(&metrics(60., 100., 400.)));
    assert_eq!(log.borrow().len(), 3);
}

#[test]
fn what_the_handler_changes_is_laid_out_in_the_same_frame() {
    let scroll = Slot::default();
    let child = Slot::default();
    let c = child.clone();
    let root = div().size_full().child(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&scroll)
            .on_scroll_metrics(move |ui, _, m| {
                if let Some(c) = c.get() {
                    ui.set_style(c, |st| st.size.height = style::Dimension::Length(m.view.h * 2.));
                }
            })
            .child(div().h(10.).slot(&child)),
    );
    let ui = ui_of(root);
    assert_eq!(ui.layout_size(child.get().unwrap()).map(|s| s.h), Some(200.));
    assert_eq!(ui.scroll_metrics(scroll.get().unwrap()), Some(metrics(0., 100., 200.)));
}

#[test]
fn a_handler_may_remove_its_node() {
    let slot = Slot::default();
    let s = slot.clone();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .h(100.)
                .overflow_y_scroll()
                .slot(&slot)
                .on_scroll_metrics(move |ui, id, _| ui.remove(id))
                .child(div().h(300.)),
        ),
    );
    ui.prepare();
    assert!(!ui.is_live(s.get().unwrap()));
}

#[test]
fn on_scroll_and_on_scroll_metrics_are_both_called_for_one_scroll() {
    let log = Log::default();
    let scrolled = Rc::new(RefCell::new(0));
    let count = scrolled.clone();
    let slot = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .h(100.)
                .overflow_y_scroll()
                .slot(&slot)
                .on_scroll(move |_, _| *count.borrow_mut() += 1)
                .on_scroll_metrics(logging(&log))
                .child(div().h(300.)),
        ),
    );
    ui.scroll_to(slot.get().unwrap(), 40.);
    ui.prepare();
    assert_eq!(*scrolled.borrow(), 1);
    assert_eq!(log.borrow().last(), Some(&metrics(40., 100., 300.)));
}

#[test]
fn freed_nodes_leave_the_metrics_watch_list_so_it_does_not_grow_for_ever() {
    let mut ui = ui_of(div().size_full());
    let page = ui.root();
    for _ in 0..1000 {
        ui.append(page, div().on_scroll_metrics(|_, _, _| {}));
    }
    ui.prepare();
    assert_eq!(ui.metric_nodes.len(), 1000);
    for id in ui.children(page) {
        ui.remove(id);
    }
    assert!(ui.metric_nodes.is_empty());
    for _ in 0..1000 {
        ui.append(page, div().on_scroll_metrics(|_, _, _| {}).child(div().on_scroll_metrics(|_, _, _| {})));
    }
    ui.prepare();
    ui.clear_children(page);
    assert!(ui.metric_nodes.is_empty());
}

#[test]
fn a_horizontal_scroll_container_reports_its_width_and_its_sideways_offset() {
    let slot = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(div().w(100.).h(50.).overflow_x_scroll().slot(&slot).child(div().w(300.).h(20.))),
    );
    let id = slot.get().unwrap();
    assert_eq!(
        ui.scroll_metrics(id),
        Some(ScrollMetrics { offset: point(0., 0.), view: size(100., 50.), content: size(300., 50.) })
    );
    ui.scroll_to_x(id, 150.);
    assert_eq!(ui.scroll_metrics(id).unwrap().offset, point(150., 0.));
    ui.scroll_to_x(id, 900.);
    assert_eq!(ui.scroll_metrics(id).unwrap().offset, point(200., 0.), "the offset is clamped to the content");
}

#[test]
fn a_container_that_scrolls_both_ways_reports_both_axes() {
    let slot = Slot::default();
    let mut ui =
        ui_of(div().size_full().child(div().w(100.).h(50.).overflow_scroll().slot(&slot).child(div().w(300.).h(200.))));
    let id = slot.get().unwrap();
    ui.scroll_to(id, 1e9);
    ui.scroll_to_x(id, 1e9);
    assert_eq!(
        ui.scroll_metrics(id),
        Some(ScrollMetrics { offset: point(200., 150.), view: size(100., 50.), content: size(300., 200.) })
    );
}

#[test]
fn a_vertical_container_never_scrolls_sideways_and_its_content_is_as_wide_as_its_view() {
    let slot = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(div().w(100.).h(50.).overflow_y_scroll().slot(&slot).child(div().w(300.).h(200.))),
    );
    let id = slot.get().unwrap();
    ui.scroll_to_x(id, 50.);
    assert_eq!(
        ui.scroll_metrics(id),
        Some(ScrollMetrics { offset: point(0., 0.), view: size(100., 50.), content: size(100., 200.) })
    );
}

#[test]
fn the_handler_hears_of_a_change_of_the_sideways_offset() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let k = log.clone();
    let slot = Slot::default();
    let mut ui = ui_of(
        div().size_full().child(
            div()
                .w(100.)
                .h(50.)
                .overflow_x_scroll()
                .slot(&slot)
                .on_scroll_metrics(move |_, _, m| k.borrow_mut().push(m))
                .child(div().w(300.).h(20.)),
        ),
    );
    ui.scroll_to_x(slot.get().unwrap(), 40.);
    ui.prepare();
    assert_eq!(log.borrow().last().map(|m| m.offset), Some(point(40., 0.)));
}
