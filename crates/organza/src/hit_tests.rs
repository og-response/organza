//! Hit testing against a walk of every node. Whatever the layout, the
//! transforms and the changes since the last frame, the target under a point
//! is the one a walk that visits each node finds.

use crate::geom::{Point, Rect};
use crate::hit::{Order, SEARCH_MIN};
use crate::style;
use crate::tests::{Rng, all_nodes, grid_tracks, random_el, ui};
use crate::tree::NONE;
use crate::*;

/// The topmost node under `p` in the subtree of `n`, found by visiting every child of every node.
fn walk(ui: &Ui, n: u32, origin: Point, clip: Rect, p: Point) -> Option<u32> {
    let node = &ui.nodes[n as usize];
    if node.style.display == style::Display::None || node.ignores_pointer {
        return None;
    }
    let size = node.layout.size;
    let rect = Rect::new(origin.x, origin.y, size.width, size.height);
    let centre = Point { x: origin.x + size.width / 2., y: origin.y + size.height / 2. };
    let transform = node.paint.transform;
    let q = transform.inverse(centre, p)?;
    let mapped_clip = transform.inverse_cut(centre, clip, p)?;
    let inside = rect.contains(q) && clip.contains(p);
    let mut child_clip = mapped_clip;
    let mut scroll = Point::default();
    if node.clips() && n != ui.root {
        child_clip = child_clip.intersect(&node.padding_box(origin));
        if !child_clip.contains(q) {
            return inside.then_some(n);
        }
    }
    if node.own_layer != NONE && n != ui.root {
        scroll = ui.layers[node.own_layer as usize].scroll;
    }
    for &c in ui.drawn_order(n).as_ref().unwrap_or(&node.children).iter().rev() {
        let loc = ui.nodes[c as usize].layout.location;
        let o = Point { x: origin.x + loc.x - scroll.x, y: origin.y + loc.y - scroll.y };
        if let Some(h) = walk(ui, c, o, child_clip, q) {
            return Some(h);
        }
    }
    inside.then_some(n)
}

/// The box of node `n` and what it holds, as drawn, found from every node below it. None when the pointer skips the node.
fn walked_extent(ui: &Ui, n: u32) -> Option<[f32; 4]> {
    let node = &ui.nodes[n as usize];
    let size = node.layout.size;
    let mut e = [0., size.width, 0., size.height];
    let scrolls = n != ui.root
        && node.own_layer != NONE
        && !node.clips()
        && ui.layers[node.own_layer as usize].scroll != Point::default();
    if scrolls {
        e = [f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY];
    } else if !node.clips() || n == ui.root {
        for &c in &node.children {
            if let Some(k) = walked_extent(ui, c) {
                let at = ui.nodes[c as usize].layout.location;
                e = [e[0].min(at.x + k[0]), e[1].max(at.x + k[1]), e[2].min(at.y + k[2]), e[3].max(at.y + k[3])];
            }
        }
    }
    let t = node.paint.transform;
    if node.style.display == style::Display::None || node.ignores_pointer || !(t.is_identity() || t.is_drawable()) {
        return None;
    }
    if !t.is_identity() {
        let (cx, cy) = (size.width / 2., size.height / 2.);
        if t.rotate != 0. {
            let corners = [(e[0], e[2]), (e[1], e[2]), (e[1], e[3]), (e[0], e[3])];
            let r = Rect::around(corners.map(|(x, y)| t.apply(point(cx, cy), point(x, y))));
            let r = [r.x, r.x + r.w, r.y, r.y + r.h];
            let endless = [f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY];
            return Some(if r.iter().all(|v| v.is_finite()) { r } else { endless });
        }
        let (x, y) =
            (|v: f32| cx + (v - cx) * t.scale + t.translate.x, |v: f32| cy + (v - cy) * t.scale + t.translate.y);
        e = [x(e[0]), x(e[1]), y(e[2]), y(e[3])];
    }
    Some(e)
}

/// What [`Ui::hit_test`] must answer: the overlays from the top down, then the page.
fn walked(ui: &Ui, p: Point) -> Option<NodeId> {
    let viewport = Rect::new(0., 0., ui.viewport.w, ui.viewport.h);
    for o in ui.open_overlays.iter().rev() {
        let Some(n) = ui.resolve(o.id) else { continue };
        let loc = ui.nodes[n as usize].layout.location;
        if let Some(hit) = walk(ui, n, Point { x: loc.x, y: loc.y }, viewport, p) {
            return Some(ui.id(hit));
        }
        if o.modal {
            return None;
        }
    }
    walk(ui, ui.root, Point::default(), viewport, p).map(|n| ui.id(n))
}

fn assert_same(ui: &Ui, p: Point, what: &str) {
    assert_eq!(ui.hit_test(p), walked(ui, p), "{what}: the target at {p:?}");
}

/// Compares every point of a grid, from `from` to `to` in steps of `step`.
fn sweep(ui: &Ui, from: Point, to: Point, step: f32, what: &str) {
    let mut y = from.y;
    while y <= to.y {
        let mut x = from.x;
        while x <= to.x {
            assert_same(ui, point(x, y), what);
            x += step;
        }
        y += step;
    }
}

fn rows_in_a_scroller(count: usize, row: impl Fn(usize) -> El) -> (Ui, NodeId) {
    let scroller = Slot::default();
    let page = div()
        .size_full()
        .flex_col()
        .child(div().h(200.).w(300.).overflow_y_scroll().flex_col().slot(&scroller).children((0..count).map(row)));
    (ui(page), scroller.get().unwrap())
}

fn plain_row(i: usize) -> El {
    div().h(10.).flex_shrink_0().flex_row().child(div().w(50.).h(10.).bg(rgb(0x202020 + i as u32)))
}

#[test]
fn a_long_list_gives_the_row_under_the_point() {
    let (mut ui, scroller) = rows_in_a_scroller(500, plain_row);
    let rows = ui.children(scroller);
    for offset in [0., 35., 1234.5, 4799.] {
        ui.scroll_to(scroller, offset);
        for y in [0., 4., 9.9, 10., 57., 199.] {
            let row = ((y + ui.scroll_y(scroller).unwrap()) / 10.) as usize;
            let target = ui.hit_test(point(60., y)).unwrap();
            assert_eq!(target, rows[row], "offset {offset}, y {y}: right of the cell, on the row");
            assert_eq!(
                ui.parent(ui.hit_test(point(20., y)).unwrap()),
                Some(rows[row]),
                "offset {offset}, y {y}: on the cell"
            );
        }
        sweep(&ui, point(0., -3.), point(310., 205.), 2.5, "scrolled list");
    }
}

#[test]
fn a_list_with_one_row_scaled_up_or_moved_away() {
    for transform in [
        Transform { scale: 5., translate: point(0., 0.), rotate: 0. },
        Transform { scale: 1., translate: point(100., 400.), rotate: 0. },
        Transform { scale: 0., translate: point(0., 0.), rotate: 0. },
        Transform { scale: -1., translate: point(0., 0.), rotate: 0. },
    ] {
        let (mut ui, scroller) = rows_in_a_scroller(300, plain_row);
        let rows = ui.children(scroller);
        ui.set_paint(rows[150], |p| p.transform = transform);
        ui.prepare();
        for offset in [0., 1000., 1450., 2800.] {
            ui.scroll_to(scroller, offset);
            sweep(&ui, point(0., 0.), point(310., 200.), 5., "one transformed row");
        }
    }
}

#[test]
fn a_transform_deep_in_a_row_reaches_beyond_the_row() {
    let (mut ui, scroller) = rows_in_a_scroller(200, |i| {
        if i == 40 {
            div().h(10.).flex_shrink_0().child(div().size(5.).scale(30.).translate(0., 2.))
        } else {
            plain_row(i)
        }
    });
    ui.scroll_to(scroller, 300.);
    let rows = ui.children(scroller);
    let big = ui.children(rows[40])[0];
    assert_eq!(ui.hit_test(point(2., 100.)), Some(big), "a node drawn thirty times as large covers the rows around it");
    sweep(&ui, point(0., 0.), point(310., 200.), 3., "a large child in a row");
}

#[test]
fn absolute_and_fixed_nodes_are_hit_outside_their_parent() {
    for fixed in [false, true] {
        let stray = Slot::default();
        let node = div().size(30.).left(250.).top(150.).slot(&stray);
        let node = if fixed { node.style(|s| s.position = style::Position::Fixed) } else { node.absolute() };
        let mut rows: Vec<El> = (0..100).map(|_| div().h(10.).w(100.).flex_shrink_0()).collect();
        rows[5] = div().h(10.).w(100.).flex_shrink_0().relative().child(div().h(2.).child(node));
        let ui = ui(div().size_full().flex_col().child(div().h(200.).w(300.).flex_col().children(rows)));
        let id = stray.get().unwrap();
        let b = ui.bounds(id).unwrap();
        assert!(b.x >= 250., "the node is laid out away from its parent (fixed: {fixed}): {b:?}");
        assert_eq!(
            ui.hit_test(point(b.x + 1., b.y + 1.)),
            Some(id),
            "the node is hit where it is drawn (fixed: {fixed})"
        );
        sweep(&ui, point(0., 0.), point(400., 300.), 2.5, "an absolute node outside its parent");
    }
}

#[test]
fn a_clipping_parent_hides_what_sticks_out() {
    let (mut ui, scroller) = rows_in_a_scroller(100, |i| {
        if i == 20 {
            div().h(10.).flex_shrink_0().overflow_hidden().child(div().size(30.).absolute().left(100.).top(0.))
        } else {
            plain_row(i)
        }
    });
    ui.scroll_to(scroller, 150.);
    sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "a clipped child");
}

#[test]
fn a_row_of_cells_is_searched_sideways() {
    let scroller = Slot::default();
    let page = div().size_full().child(
        div()
            .w(300.)
            .h(40.)
            .overflow_x_scroll()
            .flex_row()
            .slot(&scroller)
            .children((0..400).map(|i| div().w(10.).h(20.).flex_shrink_0().bg(rgb(0x100000 + i as u32)))),
    );
    let mut ui = ui(page);
    let scroller = scroller.get().unwrap();
    let cells = ui.children(scroller);
    for offset in [0., 77., 2500.] {
        ui.scroll_to_x(scroller, offset);
        let cell = ((105. + ui.scroll_x(scroller).unwrap()) / 10.) as usize;
        assert_eq!(ui.hit_test(point(105., 5.)), Some(cells[cell]));
        sweep(&ui, point(0., 0.), point(310., 45.), 2.5, "a row of cells");
    }
}

#[test]
fn wrapped_and_reversed_flex_containers() {
    for direction in [
        style::FlexDirection::Row,
        style::FlexDirection::RowReverse,
        style::FlexDirection::Column,
        style::FlexDirection::ColumnReverse,
    ] {
        for wrap in [style::FlexWrap::NoWrap, style::FlexWrap::Wrap, style::FlexWrap::WrapReverse] {
            let c = Slot::default();
            let page = div().size_full().child(
                div()
                    .w(300.)
                    .h(200.)
                    .flex()
                    .slot(&c)
                    .style(move |s| {
                        s.flex_direction = direction;
                        s.flex_wrap = wrap;
                    })
                    .children((0..80).map(|i| {
                        div().w(20. + (i % 3) as f32 * 5.).h(15. + (i % 4) as f32 * 4.).bg(rgb(0x100000 + i as u32))
                    })),
            );
            let ui = ui(page);
            sweep(&ui, point(0., 0.), point(310., 210.), 3., &format!("{direction:?} {wrap:?}"));
        }
    }
}

#[test]
fn negative_margins_overlap_siblings() {
    let (ui, _) =
        rows_in_a_scroller(200, |i| plain_row(i).style(|s| s.margin.top = style::LengthPercentageAuto::Length(-4.)));
    sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "rows pulled over each other");
    let (ui, _) = rows_in_a_scroller(200, |i| {
        if i % 7 == 0 {
            plain_row(i).style(|s| s.margin.top = style::LengthPercentageAuto::Length(-300.))
        } else {
            plain_row(i)
        }
    });
    sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "some rows pulled far up");
}

#[test]
fn sizes_and_scales_that_are_not_finite() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -5.] {
        let (mut ui, scroller) = rows_in_a_scroller(120, plain_row);
        let rows = ui.children(scroller);
        ui.set_style(rows[30], |s| s.size.height = style::Dimension::Length(value));
        ui.set_style(rows[60], |s| s.size.width = style::Dimension::Length(value));
        ui.set_paint(rows[90], |p| p.transform = Transform { scale: value, translate: point(0., 0.), rotate: 0. });
        ui.set_paint(rows[100], |p| p.transform = Transform { scale: 1., translate: point(value, 3.), rotate: 0. });
        for step in 0..2 {
            for offset in [0., 290., 590., 900.] {
                ui.scroll_to(scroller, offset);
                sweep(&ui, point(0., 0.), point(310., 200.), 7., &format!("value {value}, prepared {step}"));
            }
            ui.prepare();
        }
    }
}

#[test]
fn a_change_between_two_events_without_a_frame() {
    let (mut ui, scroller) = rows_in_a_scroller(200, plain_row);
    ui.scroll_to(scroller, 500.);
    let rows = ui.children(scroller);
    let check = |ui: &Ui, what: &str| sweep(ui, point(0., 0.), point(310., 200.), 6., what);
    check(&ui, "before a change");
    ui.set_paint(rows[52], |p| p.transform = Transform { scale: 4., translate: point(0., 0.), rotate: 0. });
    check(&ui, "a transform");
    ui.set_style(rows[53], |s| s.display = style::Display::None);
    check(&ui, "a hidden row");
    ui.set_style(scroller, |s| s.overflow = style::Point { x: style::Overflow::Visible, y: style::Overflow::Visible });
    check(&ui, "a scroller that stops clipping");
    ui.set_style(rows[54], |s| s.position = style::Position::Absolute);
    check(&ui, "a row that leaves the flow");
    ui.remove(rows[55]);
    check(&ui, "a row removed");
    ui.append(scroller, div().size(40.).absolute().left(100.).top(0.));
    check(&ui, "a node in a freed slot");
    ui.insert(scroller, 3, div().h(30.).w(100.));
    check(&ui, "a node inserted");
    ui.clear_children(rows[56]);
    check(&ui, "children cleared");
    ui.prepare();
    check(&ui, "after the frame");
    ui.set_paint(rows[52], |p| p.transform = Transform::IDENTITY);
    check(&ui, "a transform removed");
}

#[test]
fn a_box_that_grows_is_found_beyond_its_parent() {
    let (a, b) = (Slot::default(), Slot::default());
    let parent = div()
        .w(50.)
        .h(20.)
        .flex_row()
        .child(div().w(20.).h(20.).flex_shrink_0().slot(&a))
        .child(div().w(10.).h(10.).slot(&b));
    let mut ui = ui(div().size_full().child(parent).child(div().w(10.).h(10.)));
    let (a, b) = (a.get().unwrap(), b.get().unwrap());
    assert_ne!(ui.hit_test(point(100., 5.)), Some(a));
    ui.set_style(a, |s| s.size.width = style::Dimension::Length(200.));
    assert_ne!(ui.hit_test(point(100., 5.)), Some(a), "the layout has not run yet");
    ui.prepare();
    assert_eq!(ui.bounds(a).unwrap().x, 0., "the box grew in place");
    assert_eq!(ui.bounds(b).unwrap().x, 200., "and pushed its sibling away");
    assert_eq!(ui.hit_test(point(100., 5.)), Some(a));
    assert_same(&ui, point(100., 5.), "a box that grew");
}

#[test]
fn a_scroller_that_stops_clipping_keeps_its_offset_until_the_next_frame() {
    let scroller = Slot::default();
    let rows = (0..30).map(|i| div().h(10.).w(40. + (i % 3) as f32 * 20.).flex_shrink_0().bg(rgb(0x202020 + i)));
    let page = div()
        .size_full()
        .flex_col()
        .child(div().h(150.).w(100.))
        .child(div().h(100.).w(100.).overflow_y_scroll().flex_col().slot(&scroller).children(rows))
        .child(div().h(50.).w(100.));
    let mut ui = ui(page);
    let scroller = scroller.get().unwrap();
    ui.scroll_to(scroller, 120.);
    ui.set_style(scroller, |s| s.overflow = style::Point { x: style::Overflow::Visible, y: style::Overflow::Visible });
    assert_eq!(ui.scroll_y(scroller), Some(120.), "the offset stays until the clamp of the next layout");
    sweep(&ui, point(-5., 0.), point(110., 330.), 4., "before the frame");
    assert_eq!(
        ui.hit_test(point(10., 145.)),
        Some(ui.children(scroller)[11]),
        "a row drawn above the box that no longer clips it"
    );
    ui.prepare();
    sweep(&ui, point(-5., 0.), point(110., 330.), 4., "after the frame");
}

#[test]
fn rows_of_many_widths_and_a_row_drawn_over_the_others() {
    for at in [0, 120, 299] {
        let (mut ui, scroller) =
            rows_in_a_scroller(300, |i| div().h(10.).w(100.).flex_shrink_0().bg(rgb(0x202020 + i as u32)));
        let rows = ui.children(scroller);
        ui.set_paint(rows[at], |p| p.transform = Transform { scale: 6., translate: point(0., 0.), rotate: 0. });
        for offset in [0., 600., 1180., 2900.] {
            ui.scroll_to(scroller, offset);
            sweep(&ui, point(0., 0.), point(310., 200.), 3., "a row drawn over the others");
        }
    }
}

#[test]
fn a_list_with_a_hidden_row_and_a_row_that_ignores_the_pointer() {
    let (mut ui, scroller) = rows_in_a_scroller(400, |i| match i {
        150 => plain_row(i).hidden(),
        151 => plain_row(i).ignore_pointer(),
        0 => plain_row(i).ignore_pointer(),
        399 => plain_row(i).hidden(),
        _ => plain_row(i),
    });
    let rows = ui.children(scroller);
    assert!(ui.order_of_children(ui.resolve(scroller).unwrap()) != Order::Neither, "the list is searched");
    for offset in [0., 1300., 1480., 1495., 3900.] {
        ui.scroll_to(scroller, offset);
        sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "a list with skipped rows");
    }
    ui.scroll_to(scroller, 1460.);
    assert_eq!(ui.hit_test(point(60., 5.)), Some(rows[146]));
    ui.set_style(rows[153], |s| s.display = style::Display::None);
    sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "one more row hidden, before the frame");
    ui.prepare();
    sweep(&ui, point(0., 0.), point(310., 200.), 2.5, "after the frame");
}

#[test]
fn overlays_over_a_long_list() {
    let (mut ui, scroller) = rows_in_a_scroller(300, plain_row);
    let modal = ui.open_overlay(
        div().size(60.).absolute().left(20.).top(30.),
        Overlay { modal: true, on_dismiss: None, owner: None, anchor: None },
    );
    ui.prepare();
    sweep(&ui, point(0., 0.), point(310., 200.), 4., "a modal over the list");
    ui.close_overlay(modal);
    ui.scroll_to(scroller, 900.);
    ui.open_overlay(
        div().size(40.).absolute().left(200.).top(100.),
        Overlay { modal: false, on_dismiss: None, owner: None, anchor: None },
    );
    sweep(&ui, point(0., 0.), point(310., 200.), 4., "an overlay that is not modal");
}

#[test]
fn the_pointer_moves_over_a_long_list() {
    let (mut ui, scroller) = rows_in_a_scroller(400, |i| plain_row(i).hover_bg(rgb(0x303030)));
    let rows = ui.children(scroller);
    for (y, row) in [(5., 0), (95., 9), (199., 19)] {
        ui.dispatch(Event::MouseMove { pos: point(100., y) });
        assert_eq!(ui.hovered(), Some(rows[row]));
    }
    ui.dispatch(Event::Scroll { pos: point(100., 100.), delta: point(0., -400.) });
    ui.dispatch(Event::MouseMove { pos: point(100., 100.) });
    assert_eq!(ui.hovered(), ui.hit_test(point(100., 100.)));
    assert_eq!(ui.hovered(), walked(&ui, point(100., 100.)));
}

/// A flex column scroller as large as the page, in a flex column page, with rows that are flex rows of four texts.
fn flex_rows(count: usize) -> (Ui, NodeId) {
    let scroller = Slot::default();
    let row = |i: usize| {
        div()
            .h(20.)
            .flex()
            .items_center()
            .gap(4.)
            .children((0..4).map(move |k| text(format!("r{i} c{k}")).line_height(20.)))
    };
    let page = div()
        .size_full()
        .flex_col()
        .child(div().size_full().flex_col().overflow_y_scroll().slot(&scroller).children((0..count).map(row)));
    (ui(page), scroller.get().unwrap())
}

/// The nodes of the page that are out of date. The root is left out: a hit never asks for its extent.
fn out_of_date(ui: &Ui) -> Vec<u32> {
    let mut found = vec![];
    let mut todo = ui.nodes[ui.root as usize].children.clone();
    while let Some(n) = todo.pop() {
        found.extend(ui.kept(n).is_none().then_some(n));
        todo.extend(&ui.nodes[n as usize].children);
    }
    found
}

#[test]
fn a_wider_window_makes_the_rows_move_but_not_their_texts() {
    let (mut ui, scroller) = flex_rows(60);
    let at = point(100., 300.);
    ui.dispatch(Event::MouseMove { pos: at });
    ui.prepare();
    assert_eq!(out_of_date(&ui), [], "a prepared page keeps every extent");
    ui.set_viewport(size(900., 600.), 1.);
    ui.layout();
    let scroller = ui.resolve(scroller).unwrap();
    let rows: Vec<u32> = ui.nodes[scroller as usize].children.clone();
    assert!(rows.iter().all(|&r| ui.nodes[r as usize].layout.size.width == 900.), "the rows are wider");
    let stale = out_of_date(&ui);
    assert!(
        stale.iter().all(|n| !rows.contains(n) && !rows.iter().any(|&r| ui.nodes[r as usize].children.contains(n))),
        "a row, or a text, is out of date: {stale:?}"
    );
    assert_same(&ui, at, "after a wider window");
}

#[test]
fn a_taller_row_after_a_wider_window_leaves_the_other_rows_alone() {
    // The layout of the list asks again what it was asked before the window got wider, so that the rows are laid out
    // at the old width and at the new one, and end where they were.
    let (mut ui, scroller) = flex_rows(60);
    let at = point(100., 300.);
    ui.dispatch(Event::MouseMove { pos: at });
    ui.set_viewport(size(900., 600.), 1.);
    ui.prepare();
    let rows = ui.children(scroller);
    ui.set_style(rows[0], |s| s.size.height = style::Dimension::Length(30.));
    ui.layout();
    let scroller = ui.resolve(scroller).unwrap();
    let kids = ui.nodes[scroller as usize].children[1..].to_vec();
    let stale = out_of_date(&ui);
    assert!(
        stale.iter().all(|n| !kids.contains(n) && !kids.iter().any(|&r| ui.nodes[r as usize].children.contains(n))),
        "a row, or a text, is out of date: {stale:?}"
    );
    assert_same(&ui, at, "after a taller row");
    ui.prepare();
    assert_eq!(out_of_date(&ui), []);
}

#[test]
fn a_row_that_moves_makes_its_parent_out_of_date_and_not_itself() {
    let (mut ui, scroller) = flex_rows(60);
    ui.dispatch(Event::MouseMove { pos: point(100., 300.) });
    ui.prepare();
    let rows = ui.children(scroller);
    ui.set_style(rows[5], |s| s.size.height = style::Dimension::Length(30.));
    ui.layout();
    let (scroller, moved) = (ui.resolve(scroller).unwrap(), ui.resolve(rows[6]).unwrap());
    assert!(ui.kept(moved).is_some(), "a row that moved keeps its extent");
    assert!(ui.kept(scroller).is_none(), "its parent works the extent out again");
}

/// Points over the window and on the edges of some nodes, where a wrong skip shows.
fn probes(ui: &Ui, rng: &mut Rng) -> Vec<Point> {
    let (w, h) = (ui.viewport.w, ui.viewport.h);
    let mut out: Vec<Point> = (0..6)
        .map(|_| point(rng.below(w as usize + 40) as f32 - 20., rng.below(h as usize + 40) as f32 - 20.))
        .collect();
    let nodes = all_nodes(ui);
    for _ in 0..4 {
        let id = nodes[rng.below(nodes.len())];
        for r in [ui.bounds(id), ui.drawn_bounds(id)].into_iter().flatten() {
            let across = |rng: &mut Rng, from: f32, len: f32| {
                from + [-1., 0., 0.5, len / 2., len - 0.5, len, len + 1.][rng.below(7)]
            };
            for _ in 0..4 {
                out.push(point(across(rng, r.x, r.w), across(rng, r.y, r.h)));
            }
        }
    }
    let lists: Vec<NodeId> = nodes.iter().copied().filter(|&id| ui.children(id).len() >= SEARCH_MIN).collect();
    if !lists.is_empty() {
        let kids = ui.children(lists[rng.below(lists.len())]);
        for _ in 0..3 {
            let id = kids[rng.below(kids.len())];
            for r in [ui.bounds(id), ui.drawn_bounds(id)].into_iter().flatten() {
                for _ in 0..3 {
                    out.push(point(
                        r.x + [-1., 0., 0.5, r.w / 2., r.w - 0.5, r.w, r.w + 1.][rng.below(7)],
                        r.y + [-1., 0., 0.5, r.h / 2., r.h - 0.5, r.h, r.h + 1.][rng.below(7)],
                    ));
                }
            }
        }
    }
    out
}

fn random_value(rng: &mut Rng) -> f32 {
    [0., 1., 7., 20., 100., 400., f32::NAN, f32::INFINITY, -3., 1e9][rng.below(10)]
}

/// A list of children for a container that is searched. When `mixed`, some of them are out of the flow, scaled,
/// hidden or deep, and the list cannot be searched; when not, they are plain boxes of a few sizes.
fn many_children(rng: &mut Rng, mixed: bool) -> Vec<El> {
    let count = 16 + rng.below(40);
    let (width, height) = (5 + rng.below(40) as u32, 3 + rng.below(30) as u32);
    (0..count)
        .map(|_| {
            let mut c = div()
                .w(width as f32 + rng.below(3) as f32)
                .h(height as f32 + rng.below(3) as f32)
                .flex_shrink_0()
                .bg(rgb(rng.next() as u32 & 0xffffff));
            if rng.below(6) == 0 {
                c = c.col_span(1 + rng.below(3)).row_span(1 + rng.below(2));
            }
            if rng.below(8) == 0 {
                c = c.child(div().size(10.).absolute().left(rng.below(200) as f32).top(rng.below(200) as f32));
            }
            if rng.below(8) == 0 {
                c = c
                    .scale(1. + rng.below(12) as f32 / 4.)
                    .translate(rng.below(6) as f32 - 3., rng.below(6) as f32 - 3.);
            }
            if mixed {
                match rng.below(10) {
                    0 => c = c.absolute().left(rng.below(300) as f32).top(rng.below(300) as f32),
                    1 => {
                        c = c
                            .scale(0.2 + rng.below(40) as f32 / 4.)
                            .translate(rng.below(60) as f32 - 30., rng.below(60) as f32 - 30.)
                    }
                    2 => c = c.hidden(),
                    3 => c = c.ignore_pointer(),
                    4 => c = c.overflow_hidden().child(random_el(rng, 2)),
                    5 => c = c.child(random_el(rng, 2)),
                    _ => {}
                }
            }
            c
        })
        .collect()
}

/// A container of many children: a column, a row, or a wrapped row, scrolling or not.
fn a_list(rng: &mut Rng) -> El {
    let mixed = rng.below(3) == 0;
    let mut list =
        div().w(20. + rng.below(300) as f32).h(20. + rng.below(300) as f32).children(many_children(rng, mixed));
    list = match rng.below(4) {
        0 => list.flex_col(),
        1 => list.flex_row(),
        2 => list.flex().flex_wrap(),
        _ => list.grid_columns(grid_tracks(rng)),
    };
    match rng.below(4) {
        0 => list.overflow_y_scroll(),
        1 => list.overflow_x_scroll(),
        _ => list,
    }
}

/// Changes of every kind, with and without a frame between them: what the
/// pointer is over must stay what a walk of every node finds.
#[test]
fn incremental_hits_match_a_walk_of_every_node() {
    let seeds: u64 = std::env::var("ORGANZA_FUZZ_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let (mut targets, mut misses, mut searched) = (0, 0, 0);
    for seed in 1..=seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut angles = Rng(seed);
        let mut ui = ui(div().size_full().flex_col().child(random_el(&mut rng, 4)));
        let mut now = ui.now;
        for step in 0..40 {
            let nodes = all_nodes(&ui);
            let n = nodes[rng.below(nodes.len())];
            let op = rng.below(28);
            match op {
                0 => ui.set_style(n, |s| s.size.width = style::Dimension::Length(random_value(&mut rng))),
                1 => ui.set_style(n, |s| s.size.height = style::Dimension::Length(random_value(&mut rng))),
                2 => {
                    let m = style::LengthPercentageAuto::Length(rng.below(40) as f32 - 20.);
                    ui.set_style(n, |s| {
                        s.margin.top = m;
                        s.margin.left = m;
                    });
                }
                3 => {
                    let position = [
                        style::Position::Static,
                        style::Position::Relative,
                        style::Position::Absolute,
                        style::Position::Fixed,
                    ][rng.below(4)];
                    let (left, top) = (rng.below(300) as f32 - 50., rng.below(200) as f32 - 50.);
                    ui.set_style(n, |s| {
                        s.position = position;
                        s.inset.left = style::LengthPercentageAuto::Length(left);
                        s.inset.top = style::LengthPercentageAuto::Length(top);
                    });
                }
                4 => {
                    let axis = [
                        style::Overflow::Visible,
                        style::Overflow::Hidden,
                        style::Overflow::Scroll,
                        style::Overflow::Clip,
                    ];
                    let (x, y) = (axis[rng.below(4)], axis[rng.below(4)]);
                    ui.set_style(n, |s| s.overflow = style::Point { x, y });
                }
                5 if n != ui.root() => ui.set_style(n, |s| {
                    s.display =
                        if s.display == style::Display::None { style::Display::Flex } else { style::Display::None }
                }),
                6 => {
                    let direction = [
                        style::FlexDirection::Row,
                        style::FlexDirection::RowReverse,
                        style::FlexDirection::Column,
                        style::FlexDirection::ColumnReverse,
                    ][rng.below(4)];
                    let wrap =
                        [style::FlexWrap::NoWrap, style::FlexWrap::Wrap, style::FlexWrap::WrapReverse][rng.below(3)];
                    ui.set_style(n, |s| {
                        s.display = style::Display::Flex;
                        s.flex_direction = direction;
                        s.flex_wrap = wrap;
                    });
                }
                7 => {
                    let transform = Transform {
                        scale: [0.3, 1., 2., 6., 0., -1., f32::NAN, f32::INFINITY, 1e-3][rng.below(9)],
                        translate: point([0., 3., -40., 500., f32::NAN][rng.below(5)], [0., 9., -200.][rng.below(3)]),
                        rotate: [0., 0., 30., 180., -90., 1e9, f32::NAN][angles.below(7)],
                    };
                    ui.set_paint(n, move |p| p.transform = transform);
                }
                8 => {
                    ui.set_paint(n, |p| p.transform = Transform::IDENTITY);
                }
                9 | 24 | 25 | 26 => {
                    ui.append(n, a_list(&mut rng));
                }
                10 => {
                    let index = rng.below(ui.children(n).len() + 1);
                    ui.insert(n, index, random_el(&mut rng, 2));
                }
                11 if n != ui.root() => ui.remove(n),
                12 => ui.clear_children(n),
                13 => ui.scroll_to(n, rng.below(600) as f32),
                14 => ui.scroll_to_x(n, rng.below(600) as f32),
                27 => ui.set_grid_columns(n, grid_tracks(&mut rng)),
                15 => {
                    let at = point(rng.below(800) as f32, rng.below(600) as f32);
                    ui.dispatch(Event::Scroll {
                        pos: at,
                        delta: point(rng.below(100) as f32 - 50., rng.below(200) as f32 - 100.),
                    });
                }
                16 => {
                    let anchor = (rng.below(2) == 0).then(|| Anchor {
                        node: nodes[rng.below(nodes.len())],
                        gap: rng.below(12) as f32,
                        align: if rng.below(2) == 0 { AnchorAlign::Start } else { AnchorAlign::Center },
                        match_width: rng.below(2) == 0,
                    });
                    let options = Overlay { modal: rng.below(3) == 0, on_dismiss: None, owner: None, anchor };
                    let el = random_el(&mut rng, 3).absolute().left(rng.below(300) as f32).top(rng.below(200) as f32);
                    ui.open_overlay(el, options);
                }
                17 => {
                    let open = ui.overlays();
                    if !open.is_empty() {
                        ui.close_overlay(open[rng.below(open.len())]);
                    }
                }
                18 => {
                    let (w, h) = (200. + rng.below(700) as f32, 100. + rng.below(500) as f32);
                    let scale = ui.scale;
                    ui.set_viewport(size(w, h), scale);
                }
                19 => {
                    now += std::time::Duration::from_millis(rng.below(200) as u64);
                    ui.advance_to(now);
                }
                20 => {
                    let at = point(rng.below(800) as f32, rng.below(600) as f32);
                    ui.dispatch(Event::MouseMove { pos: at });
                }
                21 => ui.set_text(n, ["a", "bb", "gamma delta", " "][rng.below(4)]),
                22 => {
                    let transform = Transform {
                        scale: 0.5 + rng.below(10) as f32 / 4.,
                        translate: point(rng.below(9) as f32 - 4., 0.),
                        rotate: 0.,
                    };
                    ui.set_hover(n, move |h| {
                        h.scale = Some(transform.scale);
                        h.translate = Some(transform.translate);
                    });
                }
                _ => {
                    ui.append(
                        n,
                        div()
                            .h(10. + rng.below(40) as f32)
                            .w(10. + rng.below(100) as f32)
                            .relative()
                            .child(div().size(20.).absolute().left(rng.below(400) as f32).top(rng.below(300) as f32)),
                    );
                }
            }
            searched += (0..ui.nodes.len() as u32)
                .filter(|&i| {
                    ui.nodes[i as usize].live
                        && ui.nodes[i as usize].children.len() >= SEARCH_MIN
                        && ui.order_of_children(i) != Order::Neither
                })
                .count();
            for prepared in [false, true] {
                if prepared {
                    ui.prepare();
                }
                for i in 0..ui.nodes.len() {
                    if let Some(kept) = ui.nodes[i].live.then(|| ui.kept(i as u32)).flatten() {
                        assert_eq!(
                            kept,
                            walked_extent(&ui, i as u32).map(|e| e.map(f32::to_bits)),
                            "seed {seed} step {step} op {op} prepared {prepared}: the extent kept for node {i} is out of date"
                        );
                    }
                }
                for p in probes(&ui, &mut rng) {
                    let target = ui.hit_test(p);
                    assert_eq!(
                        target,
                        walked(&ui, p),
                        "seed {seed} step {step} op {op} prepared {prepared}: the target at {p:?}"
                    );
                    targets += target.is_some() as u32;
                    misses += target.is_none() as u32;
                }
                if rng.below(3) == 0 {
                    break;
                }
            }
        }
    }
    assert!(targets > 0 && misses > 0, "the probes must find nodes and miss them");
    assert!(searched > 0, "some containers must be searched");
}
