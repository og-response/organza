//! A node turned about its centre: what a frame of it costs, where it is
//! drawn, and that the pointer finds it there.

use std::time::Duration;

use crate::geom::{Point, Rect, point, size};
use crate::scene::{DrawItem, Instance};
use crate::tests::Rng;
use crate::text::FakeText;
use crate::{Color, Curve, El, Icon, NodeId, Slot, Timing, Transform, Ui, div, icon, rgb, text};

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
    ui.prepare();
    ui
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
}

fn assert_near(a: Point, b: Point) {
    assert!(near(a, b), "{a:?} is not {b:?}");
}

/// The box of an instance.
fn rect_of(i: &Instance) -> Rect {
    Rect::new(i.rect[0], i.rect[1], i.rect[2], i.rect[3])
}

/// Where the point `p` of the window lies in the layer of `item`.
fn to_layer(item: &DrawItem, p: Point) -> Point {
    let [cos, sin] = item.turn;
    let (x, y) = ((p.x - item.offset.x) / item.zoom, (p.y - item.offset.y) / item.zoom);
    point(x * cos + y * sin, y * cos - x * sin)
}

/// The colour of the topmost box drawn at `p`, from the draw calls alone.
fn colour_at(ui: &Ui, p: Point) -> Option<u32> {
    let mut top = None;
    for item in ui.plan().iter().filter(|item| item.clip.contains(p)) {
        let q = to_layer(item, p);
        if item.cut.is_some_and(|cut| !cut.contains(q)) {
            continue;
        }
        let calls = item.start as usize..(item.start + item.len) as usize;
        for i in &ui.layer_instances(item.layer).0[calls] {
            let [x0, y0, x1, y1] = i.clip;
            if rect_of(i).contains(q) && Rect::new(x0, y0, x1 - x0, y1 - y0).contains(q) {
                top = Some(i.color);
            }
        }
    }
    top
}

#[test]
fn a_quarter_turn_puts_the_top_left_corner_at_the_top_right() {
    let a = Slot::default();
    let ui = ui(div()
        .size_full()
        .child(div().absolute().left(100.).top(100.).w(40.).h(20.).bg(Color::BLACK).rotate(90.).slot(&a)));
    let item = *ui.plan().last().unwrap();
    let r = rect_of(&ui.layer_instances(item.layer).0[item.start as usize]);
    // The centre is (120, 110), and the box is 20 wide and 40 high once turned.
    assert_eq!(item.to_window(point(r.x, r.y)), point(130., 90.));
    assert_eq!(item.to_window(point(r.right(), r.bottom())), point(110., 130.));
    assert_eq!(ui.drawn_bounds(a.get().unwrap()), Some(Rect::new(110., 90., 20., 40.)));
    assert_eq!(ui.bounds(a.get().unwrap()), Some(Rect::new(100., 100., 40., 20.)), "layout does not move");
}

#[test]
fn a_scale_and_a_rotation_are_about_the_centre_and_the_move_comes_last() {
    let t = Transform { scale: 2., translate: point(5., 7.), rotate: 90. };
    let centre = point(10., 10.);
    assert_near(t.apply(centre, centre), point(15., 17.));
    assert_near(t.apply(centre, point(11., 10.)), point(15., 19.));
    for degrees in [0., 30., 90., 200., -45., 725.] {
        let t = Transform { rotate: degrees, ..t };
        assert_near(t.inverse(centre, t.apply(centre, point(3., 4.))).unwrap(), point(3., 4.));
    }
}

#[test]
fn whole_turns_are_no_turn() {
    for degrees in [0., 360., -360., 3600., 1e-30, -1e-30] {
        let t = Transform { rotate: degrees, ..Transform::IDENTITY };
        assert_near(t.apply(point(10., 10.), point(3., 4.)), point(3., 4.));
    }
}

#[test]
fn an_angle_that_is_not_finite_turns_nothing() {
    for degrees in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let a = Slot::default();
        let mut ui = ui(div().size_full().child(div().w(40.).h(20.).bg(Color::BLACK).rotate(degrees).slot(&a)));
        let id = a.get().unwrap();
        assert!(!ui.plan().iter().any(DrawItem::is_turned));
        ui.set_paint(id, |p| p.transform.rotate = degrees);
        ui.prepare();
        assert!(!ui.plan().iter().any(DrawItem::is_turned));
        assert_eq!(ui.drawn_bounds(id), Some(Rect::new(0., 0., 40., 20.)));
    }
}

#[test]
fn an_icon_that_turns_every_frame_is_neither_laid_out_nor_encoded() {
    let a = Slot::default();
    let round = Timing::ease(Duration::from_millis(1000), Curve::Linear);
    let mark = text("x").size(16.).animate_loop(round, |ui, id, t| ui.set_paint(id, |p| p.transform.rotate = 360. * t));
    let mut ui = ui(div().size_full().children((0..50).map(|i| div().h(4.).bg(rgb(i)))).child(mark.slot(&a)));
    let start = ui.now;
    let step = |ui: &mut Ui, n: u64| {
        ui.advance_to(start + Duration::from_millis(100 * n));
        ui.prepare();
    };
    // The first turned frame gives the paint of the node calls of its own.
    step(&mut ui, 1);
    step(&mut ui, 2);
    let versions: Vec<u64> = (0..ui.layer_slots() as u32).map(|l| ui.layer_instances(l).1).collect();
    let mut turns = Vec::new();
    for n in 3..9 {
        step(&mut ui, n);
        let s = ui.stats();
        assert_eq!((s.layout_runs, s.layers_encoded, s.instances_encoded), (0, 0, 0), "frame {n}");
        turns.push(ui.plan().iter().find(|item| item.is_turned()).expect("the icon is turned").turn);
    }
    turns.dedup();
    assert_eq!(turns.len(), 6, "each frame has its own angle");
    let after: Vec<u64> = (0..ui.layer_slots() as u32).map(|l| ui.layer_instances(l).1).collect();
    assert_eq!(versions, after, "a turned frame uploads no instance");
}

#[test]
fn a_node_turned_back_shares_a_draw_call_again_once_its_layer_is_encoded() {
    let (a, last) = (Slot::default(), Slot::default());
    let page = || {
        div()
            .size_full()
            .child(div().h(10.).bg(rgb(1)))
            .child(div().h(10.).bg(rgb(2)).rotate(0.).slot(&a))
            .child(div().h(10.).bg(rgb(3)).slot(&last))
    };
    let mut ui = ui(page());
    let calls = ui.plan().to_vec();
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform.rotate = 20.);
    ui.prepare();
    let turned = ui.plan().len();
    assert!(turned > calls.len());
    for degrees in [0., 90., 0.] {
        ui.set_paint(id, |p| p.transform.rotate = degrees);
        ui.prepare();
        assert_eq!(ui.stats().instances_encoded, 0, "{degrees} degrees encodes nothing");
        assert_eq!(ui.plan().len(), turned, "{degrees} degrees keeps the calls");
    }
    assert!(ui.plan().iter().all(|item| !item.is_turned()));
    ui.remove(last.get().unwrap());
    ui.append(ui.root(), div().h(10.).bg(rgb(3)));
    ui.prepare();
    assert_eq!(ui.plan().len(), calls.len());
}

#[test]
fn a_transition_turns_through_the_angles_between() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(20.)
            .h(20.)
            .bg(rgb(1))
            .rotate(0.)
            .transition(Timing::ease(Duration::from_millis(100), Curve::Linear))
            .slot(&a),
    ));
    let (id, start) = (a.get().unwrap(), ui.now);
    ui.advance_to(start);
    ui.set_paint(id, |p| p.transform.rotate = 180.);
    ui.prepare();
    ui.advance_to(start + Duration::from_millis(50));
    ui.prepare();
    let item = *ui.plan().iter().find(|item| item.is_turned()).expect("half way");
    assert!((item.turn[0]).abs() < 0.2 && item.turn[1] > 0.9, "{:?}", item.turn);
    ui.advance_to(start + Duration::from_millis(200));
    ui.prepare();
    assert_eq!(ui.plan().iter().find(|item| item.is_turned()).unwrap().turn, [-1., 0.]);
}

#[test]
fn a_point_drawn_by_a_turned_box_hits_it_and_the_corner_of_its_old_place_does_not() {
    let a = Slot::default();
    let ui = ui(div()
        .size_full()
        .child(div().absolute().left(100.).top(100.).w(100.).h(20.).bg(rgb(1)).rotate(90.).slot(&a)));
    assert_eq!(ui.hit_test(point(150., 65.)), a.get());
    assert_ne!(ui.hit_test(point(105., 110.)), a.get());
}

#[test]
fn a_scrolling_box_turns_with_its_rows_and_its_cut() {
    let (list, row) = (Slot::default(), Slot::default());
    let rows = (0..20).map(|i| if i == 2 { div().h(20.).bg(rgb(i)).slot(&row) } else { div().h(20.).bg(rgb(i)) });
    let mut ui = ui(div().size_full().child(
        div().absolute().left(100.).top(100.).w(100.).h(40.).overflow_y_scroll().rotate(90.).slot(&list).children(rows),
    ));
    ui.scroll_to(list.get().unwrap(), 40.);
    ui.prepare();
    // The box is drawn at x 130..170 and y 70..170. Its first row shown is at the right.
    assert_eq!(ui.hit_test(point(165., 100.)), row.get());
    assert_eq!(colour_at(&ui, point(165., 100.)), Some(rgb(2).pack_premul()));
    assert_eq!(colour_at(&ui, point(175., 100.)), None, "the rows above are cut");
    assert_eq!(colour_at(&ui, point(125., 100.)), None, "the rows below are cut");
}

/// A tree of boxes of one colour each, turned, scaled, moved, clipped and
/// scrolled. A clipping box that lies askew holds no turned box: a cut that is
/// askew in a layer is the box around it.
fn random_box(rng: &mut Rng, depth: usize, askew: bool, may_turn: bool, seen: &mut u32) -> El {
    *seen += 1;
    let mut el = div()
        .absolute()
        .left(rng.below(120) as f32)
        .top(rng.below(90) as f32)
        .w(20. + rng.below(160) as f32)
        .h(20. + rng.below(120) as f32)
        .bg(rgb(*seen));
    let turned = may_turn && rng.below(2) == 0;
    let askew = askew || turned;
    if turned {
        el = el.rotate([90., 180., 33., -71.5, 400.][rng.below(5)]);
    }
    if rng.below(4) == 0 {
        el = el.scale(0.5 + rng.below(4) as f32 / 4.).translate(rng.below(20) as f32, rng.below(9) as f32);
    }
    let clips = rng.below(3) == 0;
    if clips {
        el = if rng.below(2) == 0 { el.overflow_hidden() } else { el.overflow_y_scroll() };
    }
    if depth > 0 {
        for _ in 0..1 + rng.below(3) {
            el = el.child(random_box(rng, depth - 1, askew, may_turn && !(askew && clips), seen));
        }
    }
    el
}

#[test]
fn the_pointer_finds_what_is_drawn_under_it() {
    let (mut turned, mut cut) = (0, 0);
    for seed in 1..300 {
        let mut rng = Rng(seed);
        let mut seen = 0;
        let page = div().size_full().children((0..3).map(|_| random_box(&mut rng, 2, false, true, &mut seen)));
        let mut ui = ui(page);
        for n in 0..ui.nodes.len() as u32 {
            ui.scroll_to(ui.id(n), rng.below(60) as f32);
        }
        ui.prepare();
        turned += ui.plan().iter().filter(|item| item.is_turned()).count();
        cut += ui.plan().iter().filter(|item| item.cut.is_some()).count();
        for _ in 0..200 {
            let p = point(rng.below(4000) as f32 / 10. + 0.037, rng.below(3000) as f32 / 10. + 0.053);
            let hit = ui.hit_test(p).filter(|id| *id != ui.root());
            let hit = hit.map(|id: NodeId| ui.paint(id).unwrap().bg.pack_premul());
            assert_eq!(hit, colour_at(&ui, p), "seed {seed} at {p:?}");
        }
    }
    assert!(turned > 500 && cut > 100, "{turned} turned calls and {cut} cuts are too few to say much");
}

/// Where the middle of the only thing drawn lands, in device pixels.
fn middle_drawn(ui: &Ui) -> Point {
    let item = ui.plan().iter().find(|item| item.len > 0).expect("something is drawn");
    let p = item.to_window(rect_of(&ui.layer_instances(item.layer).0[item.start as usize]).center());
    point(p.x * ui.scale(), p.y * ui.scale())
}

#[test]
fn what_is_drawn_stays_in_its_place_while_it_turns() {
    for scale in [1., 1.25, 1.5, 2.] {
        for at in [10., 10.3, 10.45, 10.8] {
            for (moved, zoomed) in [(0., 1.), (3.4, 1.), (3.4, 1.7)] {
                for what in ["icon", "padded icon", "box", "child"] {
                    let a = Slot::default();
                    let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), scale, div().size_full());
                    let square = r#"<svg viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20"/></svg>"#;
                    let id = ui.add_icon(Icon::from_svg(square).expect("an icon"));
                    // With how far the middle of what is drawn is laid out from that of the box.
                    let (el, off) = match what {
                        "icon" => (icon(id).size(16.), point(0., 0.)),
                        "padded icon" => (icon(id).size(23.).pl(3.3).pt(1.6), point(1.65, 0.8)),
                        "box" => (div().size(16.3).bg(rgb(1)), point(0., 0.)),
                        _ => (div().size(16.3).child(icon(id).size_full()), point(0., 0.)),
                    };
                    let off = point(off.x * zoomed * scale, off.y * zoomed * scale);
                    let el = el.absolute().left(at).top(at + 0.15).translate(moved, -moved).scale(zoomed);
                    ui.append(ui.root(), el.rotate(0.).slot(&a));
                    ui.prepare();
                    let rest = middle_drawn(&ui);
                    for eighth in 1..=8 {
                        ui.set_paint(a.get().unwrap(), |p| p.transform.rotate = 45. * eighth as f32);
                        ui.prepare();
                        let now = middle_drawn(&ui);
                        let (sin, cos) = f32::to_radians(45. * eighth as f32).sin_cos();
                        let want = point(
                            rest.x - off.x + off.x * cos - off.y * sin,
                            rest.y - off.y + off.x * sin + off.y * cos,
                        );
                        assert!(
                            (now.x - want.x).abs() < 1e-3 && (now.y - want.y).abs() < 1e-3,
                            "{what} at {at}, scale {scale}, moved {moved}, zoomed {zoomed}, eighth {eighth}: {want:?} to {now:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn an_icon_with_uneven_padding_turns_about_its_box_as_its_hits_do() {
    for scale in [1., 1.25, 2.] {
        let a = Slot::default();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), scale, div().size_full());
        let square = r#"<svg viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20"/></svg>"#;
        let id = ui.add_icon(Icon::from_svg(square).expect("an icon"));
        let el = icon(id).w(56.).h(16.).pl(40.).bg(rgb(1)).absolute().left(100.3).top(100.).rotate(0.);
        ui.append(ui.root(), el.slot(&a));
        let node = a.get().unwrap();
        for degrees in [0., 30., 90., 180., 270.] {
            ui.set_paint(node, |p| p.transform.rotate = degrees);
            ui.prepare();
            let item = ui.plan().iter().find(|item| item.len == 2).expect("the fill and the icon");
            let fill = rect_of(&ui.layer_instances(item.layer).0[item.start as usize]);
            let drawn = Rect::around(fill.corners().map(|p| item.to_window(p)));
            let said = ui.drawn_bounds(node).unwrap();
            for (a, b) in [(drawn.x, said.x), (drawn.y, said.y), (drawn.w, said.w), (drawn.h, said.h)] {
                assert!((a - b).abs() <= 1.5 / scale, "scale {scale}, {degrees} degrees: {drawn:?} and not {said:?}");
            }
            // Near both ends of the fill as it is drawn.
            for x in [fill.x + 3., fill.x + fill.w - 3.] {
                let p = item.to_window(point(x, fill.y + 8.));
                assert_eq!(ui.hit_test(p), Some(node), "scale {scale}, {degrees} degrees, at {p:?}");
            }
        }
    }
}

#[test]
fn an_empty_cut_of_a_turned_box_leaves_nothing_of_a_node_with_a_transform_of_its_own() {
    let inks: [fn(El) -> El; 3] =
        [|el| el.rotate(30.), |el| el.scale(1.3).translate(3.3, 1.7), |el| el.rotate(30.).scale(0.7)];
    for (w, h) in [(0., 40.), (40., 0.), (0., 0.)] {
        for degrees in [17., 45., 90., 123.] {
            for (at, transformed) in inks.iter().enumerate() {
                for own in [true, false] {
                    let ink = div().absolute().left(-10.).top(-10.).size(60.).bg(rgb(0x123456));
                    let held = if own { transformed(ink) } else { transformed(div().size(20.)).child(ink) };
                    let cut = div().absolute().left(31.3).top(12.7).w(w).h(h).overflow_hidden().child(held);
                    let page = div().absolute().left(80.).top(60.).size(90.).rotate(degrees).child(cut);
                    let ui = ui(div().size_full().child(page));
                    let ink = rgb(0x123456).pack_premul();
                    let drawn = ui.plan().iter().filter(|item| !item.clip.is_empty()).any(|item| {
                        let calls = item.start as usize..(item.start + item.len) as usize;
                        ui.layer_instances(item.layer).0[calls].iter().any(|i| {
                            let cut = item.cut.unwrap_or(Rect::new(-1e7, -1e7, 2e7, 2e7));
                            let [x0, y0, x1, y1] = i.clip;
                            let left = Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(&cut).intersect(&rect_of(i));
                            i.color == ink && !left.is_empty()
                        })
                    });
                    assert!(!drawn, "{w} by {h}, {degrees} degrees, transform {at}, own paint {own}");
                }
            }
        }
    }
}
