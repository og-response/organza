//! A node that stands in depth: where it is drawn, that the pointer finds it there, and what a frame of it costs.

use std::time::Duration;

use crate::geom::{Point, Rect, point, size};
use crate::scene::DrawItem;
use crate::tests::Rng;
use crate::text::FakeText;
use crate::tree::Transform;
use crate::{Color, Curve, El, NodeId, Pose, Slot, Timing, Ui, Warp, div, rgb};

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
    ui.prepare();
    ui
}

fn assert_near(a: Point, b: Point) {
    assert!((a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01, "{a:?} is not {b:?}");
}

fn turn_y(degrees: f32) -> Pose {
    Pose { turn_y: degrees, eye: 500., ..Pose::FLAT }
}

#[test]
fn the_edge_that_goes_away_from_the_eye_is_the_shorter_one() {
    let centre = point(200., 150.);
    let corner = |pose, x, y| Warp::of(Transform::IDENTITY, pose, centre).map(point(x, y)).unwrap();
    // The right edge goes away, so it is lower and nearer to the middle than the left one.
    let (left, right) = (corner(turn_y(60.), 100., 100.), corner(turn_y(60.), 300., 100.));
    assert!(right.y > left.y && right.x - 200. < 200. - left.x, "{left:?} {right:?}");
    // The top edge goes away, so it is narrower.
    let pose = Pose { turn_x: 60., eye: 500., ..Pose::FLAT };
    assert!(corner(pose, 100., 100.).x > corner(pose, 100., 200.).x);
    // A box as far before the page as the eye is half as far away is drawn twice as large.
    let near = Pose { z: 250., eye: 500., ..Pose::FLAT };
    assert_near(corner(near, 210., 140.), point(220., 130.));
    assert_near(corner(Pose { eye: 0., ..near }, 210., 140.), point(210., 140.));
}

#[test]
fn a_pose_undone_gives_the_point_back() {
    let centre = point(70., 40.);
    let transform = Transform { scale: 1.4, translate: point(12., -9.), rotate: 25. };
    for (x, y) in [(0., 0.), (50., 20.), (-70., 65.), (120., 0.), (0., 200.)] {
        let pose = Pose { turn_x: x, turn_y: y, z: -60., eye: 600. };
        let warp = Warp::of(transform, pose, centre);
        for p in [point(0., 0.), point(140., 80.), point(33., 61.)] {
            assert_near(warp.unmap(warp.map(p).expect("before the eye")).expect("seen"), p);
        }
    }
    let edge = Warp::of(Transform::IDENTITY, turn_y(90.), centre);
    assert_eq!(edge.unmap(point(70., 40.)), None, "seen from its edge");
    let behind = Warp::of(Transform::IDENTITY, Pose { z: 600., eye: 500., ..Pose::FLAT }, centre);
    assert_eq!((behind.map(centre), behind.around(Rect::new(0., 0., 9., 9.))), (None, None));
}

#[test]
fn a_flat_pose_is_no_pose() {
    let card = |el: El| div().size_full().child(el.w(40.).h(20.).bg(Color::BLACK));
    let (plain, flat) = (ui(card(div().scale(1.))), ui(card(div().pose(Pose { eye: 300., ..Pose::FLAT }))));
    assert_eq!(plain.plan(), flat.plan());
    let broken = Pose { turn_x: f32::NAN, turn_y: f32::INFINITY, z: f32::NEG_INFINITY, eye: f32::NAN };
    assert_eq!(ui(card(div().pose(broken))).plan(), plain.plan());
}

/// The colour of the topmost box drawn at `p`, from the draw calls alone.
fn colour_at(ui: &Ui, p: Point) -> Option<u32> {
    let mut top = None;
    for item in ui.plan().iter().filter(|item| item.clip.contains(p)) {
        let q = match item.warp {
            Some(warp) => warp.unmap(p),
            None => {
                let ([cos, sin], at) = (item.turn, (p - item.offset) * (1. / item.zoom));
                Some(point(at.x * cos + at.y * sin, at.y * cos - at.x * sin))
            }
        };
        let Some(q) = q.filter(|q| item.cut.is_none_or(|cut| cut.contains(*q))) else { continue };
        for i in &ui.layer_instances(item.layer).0[item.start as usize..(item.start + item.len) as usize] {
            let ([x, y, w, h], [x0, y0, x1, y1]) = (i.rect, i.clip);
            if Rect::new(x, y, w, h).contains(q) && Rect::new(x0, y0, x1 - x0, y1 - y0).contains(q) {
                top = Some(i.color);
            }
        }
    }
    top
}

/// A tree of boxes of one colour each, in poses, turned, moved, clipped and scrolled. A clipping box that is askew holds no
/// box with a pose or an angle: a cut that is askew in a layer is the box around it.
fn random_box(rng: &mut Rng, depth: usize, askew: bool, may_turn: bool, seen: &mut u32) -> El {
    *seen += 1;
    let mut el = div()
        .absolute()
        .left(rng.below(120) as f32)
        .top(rng.below(90) as f32)
        .w((20 + rng.below(160)) as f32)
        .h((20 + rng.below(120)) as f32)
        .bg(rgb(*seen));
    let posed = may_turn && rng.below(2) == 0;
    if posed {
        let angle = |rng: &mut Rng| [0., 30., -55., 80., 160.][rng.below(5)];
        el = el.pose(Pose { turn_x: angle(rng), turn_y: angle(rng), z: 20. - rng.below(90) as f32, eye: 700. });
    }
    let turned = may_turn && rng.below(3) == 0;
    if turned {
        el = el.rotate([90., 33., -71.5][rng.below(3)]);
    }
    if rng.below(4) == 0 {
        el = el.scale(0.5 + rng.below(4) as f32 / 4.).translate(rng.below(20) as f32, rng.below(9) as f32);
    }
    let clips = rng.below(3) == 0;
    if clips {
        el = if rng.below(2) == 0 { el.overflow_hidden() } else { el.overflow_y_scroll() };
    }
    let askew = askew || posed || turned;
    if depth > 0 {
        for _ in 0..1 + rng.below(3) {
            el = el.child(random_box(rng, depth - 1, askew, may_turn && !(askew && clips), seen));
        }
    }
    el
}

#[test]
fn the_pointer_finds_what_is_drawn_under_it() {
    let (mut posed, mut cut) = (0, 0);
    for seed in 1..200 {
        let mut rng = Rng(seed);
        let mut seen = 0;
        let page = div().size_full().children((0..3).map(|_| random_box(&mut rng, 2, false, true, &mut seen)));
        let mut ui = ui(page);
        for n in 0..ui.nodes.len() as u32 {
            ui.scroll_to(ui.id(n), rng.below(60) as f32);
        }
        ui.prepare();
        posed += ui.plan().iter().filter(|item| item.warp.is_some()).count();
        cut += ui.plan().iter().filter(|item| item.warp.is_some() && item.cut.is_some()).count();
        for _ in 0..200 {
            let p = point(rng.below(4000) as f32 / 10. + 0.037, rng.below(3000) as f32 / 10. + 0.053);
            let hit = ui.hit_test(p).filter(|id| *id != ui.root());
            let hit = hit.map(|id: NodeId| ui.paint(id).unwrap().bg.pack_premul());
            assert_eq!(hit, colour_at(&ui, p), "seed {seed} at {p:?}");
        }
    }
    assert!(posed > 500 && cut > 50, "{posed} calls in depth and {cut} cuts are too few to say much");
}

#[test]
fn a_box_in_a_turned_card_lies_on_the_card() {
    let (card, dot) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(100.)
            .top(50.)
            .w(200.)
            .h(200.)
            .bg(rgb(1))
            .pose(turn_y(50.))
            .slot(&card)
            .child(div().absolute().left(150.).top(20.).w(30.).h(30.).bg(rgb(2)).slot(&dot)),
    ));
    let warp = Warp::of(Transform::IDENTITY, turn_y(50.), point(200., 150.));
    let at = warp.map(point(265., 85.)).unwrap();
    assert_eq!(ui.hit_test(at), dot.get());
    assert_eq!(ui.drawn_bounds(dot.get().unwrap()), warp.around(Rect::new(250., 70., 30., 30.)));
}

#[test]
fn a_pose_that_changes_every_frame_encodes_nothing_after_the_first() {
    let a = Slot::default();
    let sway = Timing::ease(Duration::from_millis(1000), Curve::Linear);
    let card = div().size(40.).bg(rgb(9)).child(div().size(9.).bg(rgb(8)));
    let card = card.animate_loop(sway, |ui, id, t| ui.set_paint(id, |p| p.pose.turn_y = 80. * t)).slot(&a);
    let mut ui = ui(div().size_full().child(div().h(4.).bg(rgb(1))).child(card));
    let start = ui.now;
    for n in 1..9 {
        ui.advance_to(start + Duration::from_millis(100 * n));
        ui.prepare();
        let s = ui.stats();
        if n > 2 {
            assert_eq!((s.layout_runs, s.layers_encoded, s.instances_encoded), (0, 0, 0), "frame {n}");
        }
        assert_eq!(ui.plan().iter().filter(|item| item.warp.is_some()).count(), 2, "its own paint and its child");
    }
}

#[test]
fn a_transition_eases_a_pose_and_a_hover_shows_its_own() {
    let a = Slot::default();
    let ease = Timing::ease(Duration::from_millis(100), Curve::Linear);
    let el = div().size(100.).bg(rgb(1)).pose(Pose::FLAT).transition(ease).slot(&a);
    let mut ui = ui(div().size_full().child(el.hover_pose(turn_y(20.))));
    let (id, start) = (a.get().unwrap(), ui.now);
    let shown = |ui: &Ui| ui.shown_paint(id.idx).pose;
    ui.set_paint(id, |p| p.pose = turn_y(40.));
    ui.prepare();
    ui.advance_to(start + Duration::from_millis(50));
    ui.prepare();
    assert_eq!(shown(&ui).eye, 500., "a flat end takes the eye of the other");
    assert!((shown(&ui).turn_y - 20.).abs() < 1., "{:?}", shown(&ui));
    ui.advance_to(start + Duration::from_millis(200));
    ui.prepare();
    ui.dispatch(crate::Event::MouseMove { pos: point(50., 50.) });
    ui.prepare();
    ui.advance_to(start + Duration::from_millis(400));
    ui.prepare();
    assert_eq!(shown(&ui), turn_y(20.));
}

#[test]
fn a_card_behind_the_eye_or_seen_from_its_edge_draws_nothing() {
    let shown = |pose: Pose| {
        let ui = ui(div().size_full().child(div().size(100.).bg(rgb(1)).pose(pose).child(div().size(20.).bg(rgb(2)))));
        ui.plan().iter().filter(|item: &&DrawItem| !item.clip.is_empty()).count()
    };
    assert_eq!(shown(turn_y(90.)), 0);
    assert_eq!(shown(turn_y(89.)), 2);
    let near = Pose { z: 499.9, ..turn_y(0.) };
    assert!(shown(near) <= 2, "all of it is finite");
}
