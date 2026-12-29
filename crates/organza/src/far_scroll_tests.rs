//! Tests of what is drawn far down a long scroll box: an `f32` has no room for
//! the fractions of a pixel there, so a layer is encoded from a point near its scroll.

use crate::text::FakeText;
use crate::tree::BASE_STEP;
use crate::{El, GridShape, NodeId, Point, Slot, Ui, VirtualGrid, VirtualList, div, rgb, size, text};

const ROW: f32 = 44.;

/// A row whose parts stand at a quarter and three quarters of a pixel, one of them in a layer of its own.
fn row(i: usize) -> El {
    let chip = div().absolute().left(100.25).top(7.25).w(20.).h(9.5).overflow_hidden();
    div()
        .h(ROW)
        .flex_shrink_0()
        .bg(rgb(0x112233))
        .child(div().absolute().left(10.).top(12.25).child(text(format!("Thread {}", 10_000 + i % 10))))
        .child(chip.child(div().absolute().left(2.).top(3.75).w(30.).h(30.).bg(rgb(0x445566))))
        .child(div().absolute().left(60.).top(5.75).w(20.).h(20.25).translate(0., 0.75).bg(rgb(0x778899)))
}

fn window(page: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(300., 200.), 2., page);
    ui.prepare();
    ui
}

/// What is drawn in the window: each instance that is in view, cut to it, and its colour.
fn drawn(ui: &Ui) -> Vec<([f32; 4], u32)> {
    let mut out = Vec::new();
    for d in ui.plan() {
        for i in &ui.layer_instances(d.layer).0[d.start as usize..(d.start + d.len) as usize] {
            let ([x, y, w, h], [x0, y0, x1, y1]) = (i.rect, i.clip);
            let a = d.to_window(Point { x: x.max(x0), y: y.max(y0) });
            let b = d.to_window(Point { x: (x + w).min(x1), y: (y + h).min(y1) });
            let seen = crate::Rect::new(a.x, a.y, b.x - a.x, b.y - a.y).intersect(&d.clip);
            if !seen.is_empty() {
                out.push(([seen.x, seen.y, seen.w, seen.h], i.color));
            }
        }
    }
    out
}

struct List {
    ui: Ui,
    view: NodeId,
    list: VirtualList,
}

impl List {
    fn new(count: usize) -> List {
        let slot = Slot::default();
        let mut ui = window(div().size_full().child(div().h(200.).overflow_y_scroll().slot(&slot)));
        let view = slot.get().unwrap();
        let list = VirtualList::new(&mut ui, view, count, ROW);
        let mut it = List { ui, view, list };
        it.scroll(0.);
        it
    }

    fn scroll(&mut self, y: f32) {
        self.ui.scroll_to(self.view, y);
        self.list.update(&mut self.ui, &mut |_, i| row(i));
        self.ui.prepare();
    }
}

#[test]
fn the_rows_at_the_end_of_a_long_list_are_drawn_as_the_first_ones() {
    let mut it = List::new(150_000);
    let first = drawn(&it.ui);
    // One row in ten has the same words. The last place is past 6 million pixels.
    for at in [10, 1_000, 20_000, 95_320, 99_990, 149_980, 47_660, 0] {
        it.scroll(at as f32 * ROW);
        assert_eq!(drawn(&it.ui), first, "from row {at}");
    }
}

#[test]
fn the_cells_at_the_end_of_a_long_grid_are_drawn_as_the_first_ones() {
    let (view, body) = (Slot::default(), Slot::default());
    let mut ui = window(
        div().size_full().child(div().size_full().overflow_y_scroll().slot(&view).child(div().relative().slot(&body))),
    );
    let view = view.get().unwrap();
    let mut grid = VirtualGrid::new(body.get().unwrap(), GridShape::rows(ROW));
    grid.set_count(150_000);
    let mut show = |ui: &mut Ui, row_at: usize| {
        grid.scroll_to(ui, row_at as f32 * ROW);
        let mut make = |_: &mut Ui| (div().bg(rgb(0x112233)), ());
        grid.update(ui, &mut make, &mut |ui, cell| {
            ui.clear_children(cell.node);
            ui.append(cell.node, row(cell.index));
        });
        ui.prepare();
        let mut seen = drawn(ui);
        // The cells are in no order.
        seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
        seen
    };
    let first = show(&mut ui, 0);
    assert!(!first.is_empty());
    for at in [20_000, 99_990, 149_980, 10] {
        assert_eq!(show(&mut ui, at), first, "from row {at}");
    }
    assert_eq!(ui.scroll_y(view), Some(10. * ROW));
}

#[test]
fn a_change_far_down_is_drawn_where_a_new_window_draws_it() {
    let at = 99_990.;
    let mut changed = List::new(150_000);
    changed.scroll(at * ROW);
    let node = changed.list.item(99_991).expect("in view");
    // A patch of one node, a write in place, and an encode of part of the layer.
    let set = |ui: &mut Ui, step: usize| match step {
        0 => ui.set_bg(node, rgb(0xff0000)),
        1 => {
            let label = ui.children(ui.children(node)[0])[0];
            ui.set_text(label, "Thread 7");
        }
        _ => {
            ui.append(node, div().absolute().top(30.25).w(8.).h(8.).bg(rgb(0x00ff00)));
        }
    };
    for step in 0..3 {
        set(&mut changed.ui, step);
        changed.ui.prepare();
        let after = drawn(&changed.ui);
        changed.ui.mark_all_for_encode();
        changed.ui.prepare();
        assert_eq!(after, drawn(&changed.ui), "step {step}");
    }
}

#[test]
fn a_scroll_encodes_again_only_when_it_goes_far() {
    let slot = Slot::default();
    let rows = (0..5_000).map(|_| div().h(ROW).flex_shrink_0().bg(rgb(0x112233)));
    let mut ui = window(div().size_full().child(div().h(200.).overflow_y_scroll().slot(&slot).children(rows)));
    let view = slot.get().unwrap();
    let mut encodes = |to: f32| {
        ui.scroll_to(view, to);
        ui.prepare();
        ui.stats().layers_encoded
    };
    assert_eq!([100., BASE_STEP, 2. * BASE_STEP, 0.].map(&mut encodes), [0; 4], "near the start");
    assert_eq!(encodes(2. * BASE_STEP + 1.), 1, "far down");
    assert_eq!([-1., 1., -100., BASE_STEP].map(|by| encodes(2. * BASE_STEP + by)), [1, 0, 0, 0], "to and fro");
    assert_eq!(encodes(0.), 1, "and back");
}

#[test]
fn a_long_list_keeps_its_length_wherever_it_is_scrolled() {
    // Such a height has no exact float, so a sum of 100,000 of them in floats goes far off.
    let (count, height) = (100_000, 43.3);
    let slot = Slot::default();
    let mut ui = window(div().size_full().child(div().h(200.).overflow_y_scroll().slot(&slot)));
    let view = slot.get().unwrap();
    let mut list = VirtualList::new(&mut ui, view, count, height);
    let whole = count as f32 * height;
    for at in [0., 0.1, 0.5, 0.9, 0.3, 1.] {
        ui.scroll_to(view, at * whole);
        list.update(&mut ui, &mut |_, _| div().h(height).flex_shrink_0());
        ui.prepare();
        let content = ui.scroll_metrics(view).unwrap().content.h;
        assert!((content - whole).abs() <= 1., "{content} and not {whole} at {at}");
        let (first, node) = list.items().next().unwrap();
        let top = ui.bounds(node).unwrap().y + ui.scroll_y(view).unwrap();
        let place = (first as f64 * f64::from(height)) as f32;
        assert!((top - place).abs() <= 1., "row {first} is at {top} and not {place}");
    }
}
