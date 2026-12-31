use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::style;
use crate::text::FakeText;
use crate::tree::NONE;
use crate::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A page with `el` mounted and drawn once at the clock's start.
fn page(el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., el);
    ui.prepare();
    ui
}

fn shown(ui: &Ui, id: NodeId) -> Paint {
    let n = ui.resolve(id).unwrap();
    ui.shown_paint(n).into_owned()
}

/// The paint `id` shows at the clock `t`, without drawing a frame.
fn shown_at(ui: &mut Ui, id: NodeId, t: Instant) -> Paint {
    ui.now = t;
    shown(ui, id)
}

/// Draws a frame at the clock `t`.
fn frame(ui: &mut Ui, t: Instant) {
    ui.advance_to(t);
    ui.prepare();
}

#[test]
fn the_default_curve_is_out_and_a_duration_means_an_out_ease() {
    assert_eq!(Curve::default(), Curve::Out);
    assert_eq!(Timing::from(ms(120)), Timing::ease(ms(120), Curve::Out));
}

#[test]
fn the_named_curves_have_the_cubic_forms() {
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(close(Curve::Linear.at(0.3), 0.3));
    assert!(close(Curve::In.at(0.5), 0.125));
    assert!(close(Curve::Out.at(0.5), 0.875));
    assert!(close(Curve::InOut.at(0.25), 0.0625), "4t^3 below the middle");
    assert!(close(Curve::InOut.at(0.75), 0.9375), "1 - (2 - 2t)^3 / 2 above it");
}

#[test]
fn a_bezier_on_the_diagonal_is_the_identity_and_its_ends_are_exact() {
    let line = Curve::Bezier(1. / 3., 1. / 3., 2. / 3., 2. / 3.);
    assert!((line.at(0.3) - 0.3).abs() < 1e-3);
    assert_eq!(line.at(0.), 0.);
    assert_eq!(line.at(1.), 1.);
}

#[test]
fn a_bezier_is_right_where_its_time_curve_is_flat() {
    let steep = Curve::Bezier(1., 0., 0., 1.);
    assert!((steep.at(0.5) - 0.5).abs() < 1e-3, "was {}", steep.at(0.5));
}

#[test]
fn a_bezier_y_may_leave_the_range_but_x_is_kept_inside_it() {
    let overshoot = Curve::Bezier(0.5, 1.5, 0.5, 1.5);
    assert!(overshoot.at(0.5) > 1.2, "the middle is about 1.25");
    let clamped = Curve::Bezier(-1., 0., 2., 1.);
    assert!((clamped.at(0.4) - Curve::Bezier(0., 0., 1., 1.).at(0.4)).abs() < 1e-3);
}

#[test]
fn a_critical_spring_follows_its_closed_form() {
    let a = Slot::default();
    let mut ui =
        page(div().size_full().child(div().h(20.).transition(Timing::spring(Duration::from_secs(1), 0.)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    let w = TAU;
    for secs in [0.2f32, 0.5, 1.0, 1.5] {
        let t = Duration::from_secs_f32(secs);
        let expect = 100. * (1. - (1. + w * secs) * (-w * secs).exp());
        let got = shown_at(&mut ui, id, t0 + t).transform.translate.x;
        assert!((got - expect).abs() < 0.01, "at {secs} s: {got} vs {expect}");
    }
}

#[test]
fn a_spring_starts_at_rest_where_it_was_and_no_bounce_does_not_overshoot() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).transition(Timing::spring(ms(400), 0.)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    assert_eq!(shown(&ui, id).transform.translate.x, 0., "the first frame shows the start");
    for step in 1..=300 {
        let x = shown_at(&mut ui, id, t0 + ms(step * 10)).transform.translate.x;
        assert!(x <= 100. + 1e-3, "no overshoot at {} ms", step * 10);
    }
}

#[test]
fn a_bouncy_spring_passes_its_target() {
    let a = Slot::default();
    let mut ui =
        page(div().size_full().child(div().h(20.).transition(Timing::spring(Duration::from_secs(1), 0.5)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    let peak =
        (1..=300).map(|step| shown_at(&mut ui, id, t0 + ms(step * 10)).transform.translate.x).fold(f32::MIN, f32::max);
    // The peak of a damping ratio of 0.5 is about 16 % of the move.
    assert!(peak > 110., "the peak was {peak}");
}

#[test]
fn a_spring_position_does_not_depend_on_the_frames_drawn() {
    let a = Slot::default();
    let spring = Timing::spring(ms(500), 0.3);
    let mut stepped = page(div().size_full().child(div().h(20.).transition(spring).slot(&a)));
    let id = a.get().unwrap();
    let t0 = stepped.now;
    stepped.set_paint(id, |p| p.transform.translate = point(100., 0.));
    stepped.prepare();
    for step in 1..=70 {
        frame(&mut stepped, t0 + ms(step * 10));
    }
    let mut jumped = page(div().size_full().child(div().h(20.).transition(spring).slot(&a)));
    let t0 = jumped.now;
    jumped.set_paint(id, |p| p.transform.translate = point(100., 0.));
    jumped.prepare();
    frame(&mut jumped, t0 + ms(700));
    assert!((shown(&stepped, id).transform.translate.x - shown(&jumped, id).transform.translate.x).abs() < 1e-3);
}

#[test]
fn a_nan_bounce_is_no_bounce_and_a_bounce_above_0_9_is_0_9() {
    let at_150 = |bounce: f32| {
        let a = Slot::default();
        let mut ui = page(div().size_full().child(div().h(20.).transition(Timing::spring(ms(500), bounce)).slot(&a)));
        let id = a.get().unwrap();
        let t0 = ui.now;
        ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
        ui.prepare();
        shown_at(&mut ui, id, t0 + ms(150)).transform.translate.x
    };
    assert!((at_150(f32::NAN) - at_150(0.)).abs() < 1e-3);
    assert!((at_150(2.) - at_150(0.9)).abs() < 1e-3);
}

#[test]
fn a_zero_response_spring_ends_at_once() {
    let a = Slot::default();
    let mut ui = page(
        div()
            .size_full()
            .child(div().h(20.).bg(rgb(0xff0000)).transition(Timing::spring(Duration::ZERO, 0.4)).slot(&a)),
    );
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    assert_eq!(shown(&ui, a.get().unwrap()).bg, rgb(0x0000ff));
    assert!(!ui.wants_frame());
}

#[test]
fn a_spring_ends_on_its_target_exactly_and_wants_no_frame_after() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).transition(Timing::spring(ms(300), 0.2)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    assert!(ui.wants_frame());
    frame(&mut ui, t0 + Duration::from_secs(10));
    assert_eq!(shown(&ui, id).transform.translate, point(100., 0.));
    assert!(!ui.wants_frame());
}

#[test]
fn a_spring_past_its_target_keeps_opacity_and_radius_valid() {
    let a = Slot::default();
    let mut ui = page(
        div()
            .size_full()
            .child(div().h(20.).rounded(8.).opacity(0.).transition(Timing::spring(ms(400), 0.85)).slot(&a)),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| {
        p.opacity = 1.;
        p.radius = Corners::all(0.);
    });
    ui.prepare();
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for step in 1..=200 {
        let p = shown_at(&mut ui, id, t0 + ms(step * 5));
        assert!((0. ..=1.).contains(&p.opacity), "opacity {} at {} ms", p.opacity, step * 5);
        assert!(p.radius.tl >= 0., "radius below zero at {} ms", step * 5);
        low = low.min(p.radius.tl);
        high = high.max(p.radius.tl);
    }
    assert!(low == 0. && high <= 8. + 1e-3, "an undershoot below zero is cut to zero: {low} to {high}");
}

#[test]
fn a_translation_and_a_scale_do_pass_their_target_on_a_spring() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).transition(Timing::spring(ms(400), 0.8)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| {
        p.transform.translate = point(100., 0.);
        p.transform.scale = 2.;
    });
    ui.prepare();
    let passed = (1..=200).any(|step| {
        let t = shown_at(&mut ui, id, t0 + ms(step * 5)).transform;
        t.translate.x > 100. && t.scale > 2.
    });
    assert!(passed);
}

#[test]
fn an_interrupted_spring_keeps_the_speed_of_its_translation() {
    let a = Slot::default();
    let mut ui =
        page(div().size_full().child(div().h(20.).transition(Timing::spring(Duration::from_secs(1), 0.5)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    let mid = t0 + ms(300);
    let x = |ui: &mut Ui, t: Instant| shown_at(ui, id, t).transform.translate.x;
    let speed = (x(&mut ui, mid + ms(1)) - x(&mut ui, mid - ms(1))) / 0.002;
    assert!(speed.abs() > 10., "the spring is moving: {speed} px/s");
    frame(&mut ui, mid);
    let before = x(&mut ui, mid);
    ui.set_paint(id, |p| p.transform.translate = point(0., 0.));
    ui.prepare();
    let after = x(&mut ui, mid + ms(1));
    assert!((after - (before + speed * 0.001)).abs() < 0.01, "moved {} px, expected {}", after - before, speed * 0.001);
}

#[test]
fn an_ease_that_replaces_a_running_transition_starts_from_the_paint_shown() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).transition(Timing::ease(ms(400), Curve::Linear)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    frame(&mut ui, t0 + ms(100));
    let before = shown(&ui, id).transform.translate.x;
    ui.set_paint(id, |p| p.transform.translate = point(0., 0.));
    ui.prepare();
    let after = shown(&ui, id).transform.translate.x;
    assert!((after - before).abs() < 1e-3, "no jump");
}

#[test]
fn an_enter_shows_the_changed_paint_first_then_moves_to_its_own() {
    let mut ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().size_full().child(
            div()
                .h(20.)
                .bg(rgb(0x0000ff))
                .transition(Timing::ease(ms(200), Curve::Linear))
                .enter_from(|p| p.opacity = 0.),
        ),
    );
    let t0 = ui.now;
    let node = ui.children(ui.root())[0];
    frame(&mut ui, t0);
    assert_eq!(shown(&ui, node).opacity, 0., "the first frame shows the start");
    frame(&mut ui, t0 + ms(100));
    assert!((shown(&ui, node).opacity - 0.5).abs() < 1e-3, "linear: half way at half the time");
    frame(&mut ui, t0 + ms(200));
    assert_eq!(shown(&ui, node).opacity, 1.);
    assert!(!ui.wants_frame());
}

#[test]
fn an_enter_clock_starts_at_the_first_prepare_that_draws_the_node() {
    let mut ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().size_full().child(
            div()
                .h(20.)
                .bg(rgb(0x0000ff))
                .transition(Timing::ease(ms(200), Curve::Linear))
                .enter_from(|p| p.opacity = 0.),
        ),
    );
    let t0 = ui.now;
    let node = ui.children(ui.root())[0];
    frame(&mut ui, t0 + Duration::from_secs(5));
    assert_eq!(shown(&ui, node).opacity, 0.);
    frame(&mut ui, t0 + Duration::from_millis(5100));
    assert!((shown(&ui, node).opacity - 0.5).abs() < 1e-3, "the clock began at the draw, not at the build");
}

#[test]
fn an_enter_without_a_transition_changes_nothing() {
    let mut ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().size_full().child(div().h(20.).bg(rgb(0x0000ff)).enter_from(|p| p.opacity = 0.)),
    );
    ui.prepare();
    let node = ui.children(ui.root())[0];
    assert_eq!(shown(&ui, node).opacity, 1.);
    assert!(!ui.wants_frame());
}

#[test]
fn an_enter_ignores_an_image_change() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    let own = ui.add_image(Image { width: 2, height: 2, pixels: vec![255; 16].into() });
    let other = ui.add_image(Image { width: 1, height: 1, pixels: vec![255; 4].into() });
    let root = ui.root();
    let node = ui
        .append(
            root,
            img(own)
                .h(20.)
                .transition(ms(100))
                .enter_from(move |p| p.image = Some(ImageFill { id: other, fit: Fit::Fill, hole: None })),
        )
        .unwrap();
    ui.prepare();
    assert_eq!(shown(&ui, node).image.map(|f| f.id), Some(own));
}

#[test]
fn an_enter_with_a_transform_roots_its_own_layer() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    let root = ui.root();
    let node = ui.append(root, div().h(20.).transition(ms(100)).enter_from(|p| p.transform.scale = 0.5)).unwrap();
    ui.prepare();
    assert!(ui.nodes[ui.resolve(node).unwrap() as usize].own_layer != NONE);
}

#[test]
fn a_reduced_motion_enter_shows_its_own_paint_at_once() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    ui.set_reduced_motion(true);
    let root = ui.root();
    let node = ui.append(root, div().h(20.).transition(ms(200)).enter_from(|p| p.opacity = 0.)).unwrap();
    ui.prepare();
    assert_eq!(shown(&ui, node).opacity, 1.);
    assert!(!ui.wants_frame());
}

#[test]
fn a_timed_animation_is_called_once_per_prepare_from_zero_and_ends_on_one() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate(id, Timing::ease(ms(100), Curve::Linear), move |ui, id, t| {
        log.borrow_mut().push(t);
        ui.set_opacity(id, t);
    });
    frame(&mut ui, t0);
    assert_eq!(*calls.borrow(), [0.]);
    assert!(ui.wants_frame(), "a running animation wants a frame");
    frame(&mut ui, t0 + ms(50));
    assert_eq!(*calls.borrow(), [0., 0.5]);
    assert_eq!(shown(&ui, id).opacity, 0.5, "the frame shows what the call set");
    frame(&mut ui, t0 + ms(300));
    assert_eq!(*calls.borrow(), [0., 0.5, 1.]);
    assert!(!ui.wants_frame());
    frame(&mut ui, t0 + ms(400));
    assert_eq!(calls.borrow().len(), 3, "an ended animation is not called again");
}

#[test]
fn a_timed_spring_ends_with_a_call_on_one() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let last = Rc::new(RefCell::new(0.));
    let log = last.clone();
    ui.animate(a.get().unwrap(), Timing::spring(ms(300), 0.3), move |_, _, t| *log.borrow_mut() = t);
    frame(&mut ui, t0);
    frame(&mut ui, t0 + Duration::from_secs(5));
    assert_eq!(*last.borrow(), 1.);
    assert!(!ui.wants_frame());
}

#[test]
fn a_late_frame_calls_a_timed_animation_once_with_its_exact_position() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate(a.get().unwrap(), Timing::ease(ms(100), Curve::Linear), move |_, _, t| log.borrow_mut().push(t));
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(70));
    assert_eq!(calls.borrow().len(), 2);
    assert!((calls.borrow()[1] - 0.7).abs() < 1e-3);
}

#[test]
fn a_loop_starts_over_and_goes_on_until_stopped() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate_loop(id, Timing::ease(ms(100), Curve::Linear), move |_, _, t| log.borrow_mut().push(t));
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(250));
    let last = *calls.borrow().last().unwrap();
    assert!((last - 0.5).abs() < 1e-3, "250 ms is half way through the third round, was {last}");
    assert_eq!(calls.borrow().len(), 2, "one call for a late frame");
    frame(&mut ui, t0 + Duration::from_secs(10));
    assert!(ui.wants_frame());
    ui.stop_animation(id);
    frame(&mut ui, t0 + Duration::from_secs(11));
    assert!(!ui.wants_frame());
    assert_eq!(calls.borrow().len(), 3);
}

#[test]
fn a_loop_with_no_length_calls_once_with_one_and_ends() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate_loop(a.get().unwrap(), Duration::ZERO, move |_, _, t| log.borrow_mut().push(t));
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(10));
    assert_eq!(*calls.borrow(), [1.]);
    assert!(!ui.wants_frame());
}

#[test]
fn a_node_has_one_timed_animation_and_a_new_one_replaces_it() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let first = Rc::new(RefCell::new(0));
    let second = Rc::new(RefCell::new(0));
    let (f, s) = (first.clone(), second.clone());
    ui.animate(a.get().unwrap(), ms(100), move |_, _, _| *f.borrow_mut() += 1);
    ui.animate(a.get().unwrap(), ms(100), move |_, _, _| *s.borrow_mut() += 1);
    frame(&mut ui, t0);
    assert_eq!((*first.borrow(), *second.borrow()), (0, 1));
}

#[test]
fn removing_a_node_ends_its_timed_animation() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(0));
    let log = calls.clone();
    ui.animate_loop(a.get().unwrap(), ms(100), move |_, _, _| *log.borrow_mut() += 1);
    frame(&mut ui, t0);
    ui.remove(a.get().unwrap());
    frame(&mut ui, t0 + ms(10));
    assert_eq!(*calls.borrow(), 1);
    assert!(!ui.wants_frame());
}

#[test]
fn a_timed_animation_that_removes_a_later_node_does_not_call_it() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)).child(div().h(20.).slot(&b)));
    let t0 = ui.now;
    let (first, second) = (a.get().unwrap(), b.get().unwrap());
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate_loop(first, ms(100), move |ui, _, _| {
        log.borrow_mut().push("first");
        ui.remove(second);
    });
    let log = calls.clone();
    ui.animate_loop(second, ms(100), move |_, _, _| log.borrow_mut().push("second"));
    frame(&mut ui, t0);
    assert_eq!(*calls.borrow(), ["first"]);
}

#[test]
fn an_animation_started_in_a_call_first_runs_at_the_next_prepare() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)).child(div().h(20.).slot(&b)));
    let t0 = ui.now;
    let second = b.get().unwrap();
    let calls = Rc::new(RefCell::new(0));
    let count = calls.clone();
    ui.animate(a.get().unwrap(), ms(100), move |ui, _, t| {
        if t == 0. {
            let count = count.clone();
            ui.animate(second, ms(100), move |_, _, _| *count.borrow_mut() += 1);
        }
    });
    frame(&mut ui, t0);
    assert_eq!(*calls.borrow(), 0);
    frame(&mut ui, t0 + ms(10));
    assert_eq!(*calls.borrow(), 1);
}

#[test]
fn timed_animations_are_called_in_the_order_they_started() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)).child(div().h(20.).slot(&b)));
    let t0 = ui.now;
    let order = Rc::new(RefCell::new(Vec::new()));
    let (first, second) = (a.get().unwrap(), b.get().unwrap());
    let log = order.clone();
    ui.animate_loop(second, ms(100), move |_, _, _| log.borrow_mut().push(2));
    let log = order.clone();
    ui.animate_loop(first, ms(100), move |_, _, _| log.borrow_mut().push(1));
    frame(&mut ui, t0);
    assert_eq!(*order.borrow(), [2, 1]);
}

#[test]
fn reduced_motion_is_off_at_the_start_and_can_be_set() {
    let mut ui = page(div().size_full());
    assert!(!ui.reduced_motion());
    ui.set_reduced_motion(true);
    assert!(ui.reduced_motion());
}

#[test]
fn reduced_motion_shows_a_paint_change_at_once() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(ms(200)).slot(&a)));
    ui.set_reduced_motion(true);
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    assert_eq!(shown(&ui, a.get().unwrap()).bg, rgb(0x0000ff));
    assert!(!ui.wants_frame());
}

#[test]
fn reduced_motion_ends_a_running_transition_at_the_next_prepare() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(ms(200)).slot(&a)));
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    ui.set_reduced_motion(true);
    ui.prepare();
    assert_eq!(shown(&ui, a.get().unwrap()).bg, rgb(0x0000ff));
    assert!(!ui.wants_frame());
}

#[test]
fn reduced_motion_calls_an_animation_with_one_and_ends_it() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate(a.get().unwrap(), ms(300), move |_, _, t| log.borrow_mut().push(t));
    ui.set_reduced_motion(true);
    frame(&mut ui, t0 + ms(10));
    assert_eq!(*calls.borrow(), [1.]);
    assert!(!ui.wants_frame());
}

#[test]
fn reduced_motion_rests_a_loop_at_zero_and_it_starts_over_when_turned_off() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate_loop(a.get().unwrap(), ms(100), move |_, _, t| log.borrow_mut().push(t));
    ui.set_reduced_motion(true);
    frame(&mut ui, t0 + ms(30));
    frame(&mut ui, t0 + ms(60));
    assert_eq!(*calls.borrow(), [0.], "one call with zero, then rest");
    assert!(!ui.wants_frame(), "a resting loop wants no frame");
    ui.set_reduced_motion(false);
    assert!(ui.wants_frame(), "turning it off asks for a frame");
    frame(&mut ui, t0 + ms(1000));
    assert_eq!(*calls.borrow(), [0., 0.], "the loop starts from its start again");
}

#[test]
fn an_idle_page_with_nothing_running_wants_no_frame() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(ms(200)).slot(&a)));
    let t0 = ui.now;
    frame(&mut ui, t0 + ms(10));
    assert!(!ui.wants_frame());
}

#[test]
fn a_spring_frame_equals_a_full_encode_of_the_same_state() {
    let a = Slot::default();
    let mut ui = page(
        div()
            .size_full()
            .child(div().h(20.).bg(rgb(0xff0000)).transition(Timing::spring(ms(400), 0.4)).slot(&a))
            .child(div().h(20.)),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(60., 0.));
    let mut step = 0;
    for t in [30, 90, 200] {
        step += t;
        frame(&mut ui, t0 + ms(step));
        let incremental = ui.layer_instances(0).0.to_vec();
        ui.invalidate_all_layout();
        ui.mark_all_for_encode();
        ui.prepare();
        assert_eq!(incremental, ui.layer_instances(0).0.to_vec(), "at {step} ms");
    }
}

#[test]
fn a_spring_on_a_large_subtree_changes_no_instance_for_its_opacity() {
    let a = Slot::default();
    let rows: Vec<El> = (0..40).map(|_| div().h(4.).bg(rgb(0x335577))).collect();
    let mut ui = page(
        div().size_full().child(
            div()
                .w(300.)
                .h(300.)
                .flex_col()
                .bg(rgb(0x335577))
                .transition(Timing::spring(ms(300), 0.2))
                .slot(&a)
                .children(rows),
        ),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_opacity(id, 0.);
    ui.prepare();
    frame(&mut ui, t0 + ms(50));
    let stats = ui.stats();
    assert_eq!((stats.layers_encoded, stats.instances_encoded), (0, 0));
}

#[test]
fn a_spring_loop_starts_over_when_the_spring_has_settled() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    let spring = Timing::spring(ms(300), 0.2);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    ui.animate_loop(id, spring, move |_, _, t| log.borrow_mut().push(t));
    let round = spring.length();
    frame(&mut ui, t0);
    frame(&mut ui, t0 + Duration::from_secs_f32(round + 0.01));
    let again = *calls.borrow().last().unwrap();
    assert!(again < 0.5, "a new round starts near zero, was {again}");
    assert!((again - spring.position(0.01)).abs() < 1e-3, "the new round is 10 ms in");
}

#[test]
fn a_timed_animation_stopped_in_its_own_call_is_not_called_again() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    let calls = Rc::new(RefCell::new(0));
    let log = calls.clone();
    ui.animate(id, ms(100), move |ui, id, t| {
        *log.borrow_mut() += 1;
        if t >= 0.5 {
            ui.stop_animation(id);
        }
    });
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(60));
    frame(&mut ui, t0 + ms(80));
    frame(&mut ui, t0 + ms(90));
    assert_eq!(*calls.borrow(), 2, "stopped at half way, not called again");
    assert!(!ui.wants_frame());
}

#[test]
fn a_spring_colour_stays_a_colour_while_it_overshoots() {
    let a = Slot::default();
    let mut ui = page(
        div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(Timing::spring(ms(400), 0.85)).slot(&a)),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_bg(id, rgb(0x0000ff));
    ui.prepare();
    for step in 1..=200 {
        let c = shown_at(&mut ui, id, t0 + ms(step * 5)).bg;
        for v in [c.r, c.g, c.b, c.a] {
            assert!((0. ..=1.).contains(&v), "channel {v} at {} ms", step * 5);
        }
    }
}

#[test]
fn a_moving_node_leaves_the_instances_of_its_subtree_unchanged() {
    let a = Slot::default();
    let rows: Vec<El> = (0..40).map(|_| div().h(4.).bg(rgb(0x335577))).collect();
    let mut ui = page(
        div().size_full().child(
            div()
                .w(300.)
                .h(300.)
                .flex_col()
                .bg(rgb(0x335577))
                .transition(Timing::spring(ms(300), 0.2))
                .slot(&a)
                .children(rows),
        ),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(40., 0.));
    ui.prepare();
    frame(&mut ui, t0 + ms(50));
    let stats = ui.stats();
    assert_eq!((stats.layers_encoded, stats.instances_encoded), (0, 0));
    assert!(stats.patches > 0, "the node's own instances were patched");
}

#[test]
fn a_loop_keeps_its_phase_after_a_very_long_run() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    let last = Rc::new(RefCell::new(f32::NAN));
    let log = last.clone();
    ui.animate_loop(a.get().unwrap(), Timing::ease(Duration::from_secs(1), Curve::Linear), move |_, _, t| {
        *log.borrow_mut() = t
    });
    frame(&mut ui, t0);
    frame(&mut ui, t0 + Duration::from_secs(100_000) + ms(300));
    assert!((*last.borrow() - 0.3).abs() < 1e-3, "300 ms into a round, was {}", *last.borrow());
}

#[test]
fn a_spring_sent_to_the_place_it_is_passing_keeps_its_speed() {
    let a = Slot::default();
    let mut ui =
        page(div().size_full().child(div().h(20.).transition(Timing::spring(Duration::from_secs(1), 0.5)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, |p| p.transform.translate = point(100., 0.));
    ui.prepare();
    let mid = t0 + ms(300);
    let x_at = |ui: &mut Ui, t: Instant| shown_at(ui, id, t).transform.translate.x;
    let here = x_at(&mut ui, mid);
    let speed = (x_at(&mut ui, mid + ms(1)) - x_at(&mut ui, mid - ms(1))) / 0.002;
    assert!(speed.abs() > 10., "the spring is moving: {speed} px/s");
    frame(&mut ui, mid);
    ui.set_paint(id, |p| p.transform.translate = point(here, 0.));
    ui.prepare();
    let after = x_at(&mut ui, mid + ms(1));
    assert!((after - here - speed * 0.001).abs() < 0.01, "moved {} px, expected {}", after - here, speed * 0.001);
}

#[test]
fn a_spring_whose_opacity_is_moving_by_speed_alone_encodes_its_children_again() {
    let a = Slot::default();
    let rows: Vec<El> = (0..2).map(|_| div().h(4.).bg(rgb(0x335577))).collect();
    let mut ui = page(
        div().size_full().child(
            div()
                .w(300.)
                .h(20.)
                .flex_col()
                .bg(rgb(0x335577))
                .transition(Timing::spring(ms(300), 0.5))
                .slot(&a)
                .children(rows),
        ),
    );
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_opacity(id, 0.);
    ui.prepare();
    frame(&mut ui, t0 + ms(100));
    let here = shown_at(&mut ui, id, t0 + ms(100)).opacity;
    ui.set_opacity(id, here);
    ui.prepare();
    frame(&mut ui, t0 + ms(101));
    let incremental = ui.layer_instances(0).0.to_vec();
    ui.invalidate_all_layout();
    ui.mark_all_for_encode();
    ui.prepare();
    assert_eq!(incremental, ui.layer_instances(0).0.to_vec(), "the children follow the opacity that still moves");
}

#[test]
fn a_removed_entering_node_leaves_the_queue_and_a_rebuilt_one_is_queued_once() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    let root = ui.root();
    let kept: Vec<NodeId> = (0..3)
        .map(|_| ui.append(root, div().h(20.).transition(ms(100)).enter_from(|p| p.opacity = 0.)).unwrap())
        .collect();
    let gone = ui.append(root, div().h(20.).transition(ms(100)).enter_from(|p| p.opacity = 0.)).unwrap();
    let gone_at = ui.resolve(gone).unwrap();
    ui.remove(gone);
    let queued = |ui: &Ui, id: NodeId| ui.animating.iter().filter(|&&n| n == ui.resolve(id).unwrap()).count();
    assert_eq!(ui.animating.iter().filter(|&&n| n == gone_at).count(), 0, "a removed node is not queued");
    let again = ui.append(root, div().h(20.).transition(ms(100)).enter_from(|p| p.opacity = 0.)).unwrap();
    assert_eq!(queued(&ui, again), 1, "a rebuilt node is queued once");
    for id in kept {
        assert_eq!(queued(&ui, id), 1);
    }
}

#[test]
fn a_change_that_shows_at_once_leaves_the_queue() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(ms(200)).slot(&a)));
    let idx = ui.resolve(a.get().unwrap()).unwrap();
    let t0 = ui.now;
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    assert!(ui.animating.contains(&idx));
    ui.set_reduced_motion(true);
    ui.set_bg(a.get().unwrap(), rgb(0x00ff00));
    assert!(!ui.animating.contains(&idx), "a node with no running change is not queued");
    frame(&mut ui, t0 + ms(10));
    assert_eq!(shown(&ui, a.get().unwrap()).bg, rgb(0x00ff00));
}

#[test]
fn a_critical_spring_has_settled_after_13_radians_of_its_frequency() {
    let spring = Timing::spring(Duration::from_secs(1), 0.);
    let u = 13f32;
    assert!((spring.length() - u / TAU).abs() < 1e-3, "settles at {} s", spring.length());
    let at_end = 100. * (1. - (1. + u) * (-u).exp());
    assert!((100. - at_end).abs() < 0.01, "a move of 100 px is within 0.01 px: {at_end}");
}

fn entering() -> El {
    div().h(20.).bg(rgb(0x0000ff)).transition(Timing::ease(ms(200), Curve::Linear)).enter_from(|p| {
        p.opacity = 0.2;
        p.transform.translate = point(80., 0.);
    })
}

/// Checks that the node waits while it is not drawn, and that its clock starts
/// at the first frame after `reveal` draws it.
fn assert_enter_waits_to_be_drawn(mut ui: Ui, node: NodeId, reveal: impl FnOnce(&mut Ui)) {
    let t0 = ui.now;
    ui.prepare();
    frame(&mut ui, t0 + Duration::from_secs(2));
    assert!(!ui.wants_frame(), "a node that is not drawn wants no frame");
    reveal(&mut ui);
    frame(&mut ui, t0 + Duration::from_secs(3));
    let start = shown(&ui, node);
    assert_eq!(
        (start.opacity, start.transform.translate.x),
        (0.2, 80.),
        "the first frame that draws it shows the start"
    );
    assert!(ui.wants_frame());
    frame(&mut ui, t0 + Duration::from_secs(3) + ms(100));
    let half = shown(&ui, node);
    assert!(
        (half.opacity - 0.6).abs() < 1e-3 && (half.transform.translate.x - 40.).abs() < 1e-3,
        "half way at half the time"
    );
}

fn show(ui: &mut Ui, parent: NodeId) {
    ui.set_style(parent, |s| s.display = style::Display::Block);
}

#[test]
fn an_enter_under_a_hidden_node_waits_for_the_node_to_show() {
    let (parent, node) = (Slot::default(), Slot::default());
    let ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div()
            .size_full()
            .child(div().hidden().slot(&parent).child(div().overflow_y_scroll().child(entering().slot(&node)))),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| show(ui, parent.get().unwrap()));
}

#[test]
fn an_enter_in_a_layer_or_under_a_transform_under_a_hidden_node_waits_for_the_node_to_show() {
    let (parent, node) = (Slot::default(), Slot::default());
    let ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div()
            .size_full()
            .child(div().hidden().slot(&parent).child(div().layer().translate(4., 4.).child(entering().slot(&node)))),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| show(ui, parent.get().unwrap()));
}

#[test]
fn an_enter_that_is_hidden_itself_waits_for_itself_to_show() {
    let node = Slot::default();
    let ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().size_full().child(entering().hidden().slot(&node)),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| show(ui, node.get().unwrap()));
}

#[test]
fn an_enter_in_a_hidden_overlay_waits_for_the_overlay_to_show() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    let node = Slot::default();
    let overlay = ui.open_overlay(
        div().hidden().child(div().overflow_y_scroll().child(entering().slot(&node))),
        Overlay::default(),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| show(ui, overlay));
}

#[test]
fn an_enter_under_a_parent_with_no_opacity_waits_for_it_to_show() {
    let (parent, node) = (Slot::default(), Slot::default());
    let ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div()
            .size_full()
            .child(div().opacity(0.).slot(&parent).child(div().overflow_y_scroll().child(entering().slot(&node)))),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| ui.set_opacity(parent.get().unwrap(), 1.));
}

#[test]
fn an_enter_under_a_parent_with_no_scale_waits_for_it_to_show() {
    let (parent, node) = (Slot::default(), Slot::default());
    let ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div()
            .size_full()
            .child(div().scale(0.).slot(&parent).child(div().overflow_y_scroll().child(entering().slot(&node)))),
    );
    assert_enter_waits_to_be_drawn(ui, node.get().unwrap(), |ui| {
        ui.set_paint(parent.get().unwrap(), |p| p.transform.scale = 1.)
    });
}

#[test]
fn an_enter_with_its_own_opacity_at_zero_still_starts_when_drawn() {
    let node = Slot::default();
    let mut ui = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().size_full().child(entering().enter_from(|p| p.opacity = 0.).slot(&node)),
    );
    let t0 = ui.now;
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(100));
    assert!((shown(&ui, node.get().unwrap()).opacity - 0.5).abs() < 1e-3);
}

#[test]
fn a_change_before_the_first_frame_keeps_the_enter_waiting() {
    let mut ui = page(div().size_full());
    let t0 = ui.now;
    let root = ui.root();
    let node = ui
        .append(
            root,
            div()
                .h(20.)
                .bg(rgb(0xff0000))
                .transition(Timing::ease(ms(160), Curve::Linear))
                .enter_from(|p| p.transform.translate = point(100., 0.)),
        )
        .unwrap();
    ui.set_bg(node, rgb(0x00ff00));
    frame(&mut ui, t0 + ms(50));
    assert_eq!(shown(&ui, node).transform.translate.x, 100., "the first frame shows the start");
    frame(&mut ui, t0 + ms(130));
    assert!((shown(&ui, node).transform.translate.x - 50.).abs() < 1e-3, "the clock began at the first frame");
    assert_eq!(ui.paint(node).unwrap().bg, rgb(0x00ff00));
}

#[test]
fn a_focus_before_the_first_frame_keeps_the_enter_waiting() {
    let mut ui = page(div().size_full());
    let t0 = ui.now;
    let root = ui.root();
    let node = ui
        .append(
            root,
            div()
                .h(20.)
                .focusable()
                .focus_bg(rgb(0x00ff00))
                .transition(Timing::ease(ms(160), Curve::Linear))
                .enter_from(|p| p.transform.translate = point(100., 0.)),
        )
        .unwrap();
    ui.focus_visible(node);
    frame(&mut ui, t0 + ms(50));
    assert_eq!(shown(&ui, node).transform.translate.x, 100.);
    frame(&mut ui, t0 + ms(130));
    assert!((shown(&ui, node).transform.translate.x - 50.).abs() < 1e-3);
}

#[test]
fn a_loop_of_a_length_that_f32_cannot_hold_keeps_its_phase_for_a_year() {
    for secs in [86_400u64, 31_536_000] {
        let a = Slot::default();
        let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
        let t0 = ui.now;
        let last = Rc::new(RefCell::new(f32::NAN));
        let log = last.clone();
        ui.animate_loop(a.get().unwrap(), Timing::ease(ms(1800), Curve::Linear), move |_, _, t| *log.borrow_mut() = t);
        frame(&mut ui, t0);
        frame(&mut ui, t0 + Duration::from_secs(secs) + ms(900));
        assert!((*last.borrow() - 0.5).abs() < 1e-4, "after {secs} s the round was at {}", *last.borrow());
    }
}

/// A node that runs `change` over 100 ms: no frame is wanted after the frame that ends it,
/// also when the end draws other instances than the steps before it.
fn assert_no_frame_after_the_last_step(node: El, change: impl FnOnce(&mut Paint)) {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(node.h(20.).transition(Timing::ease(ms(100), Curve::Linear)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.set_paint(id, change);
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(50));
    assert!(ui.wants_frame(), "it is still running");
    frame(&mut ui, t0 + ms(100));
    assert!(!ui.wants_frame(), "the last step asks for no frame");
    let drawn = ui.layer_instances(0).0.to_vec();
    ui.invalidate_all_layout();
    ui.mark_all_for_encode();
    ui.prepare();
    assert_eq!(drawn, ui.layer_instances(0).0.to_vec());
}

#[test]
fn the_last_step_that_drops_a_shadow_asks_for_no_frame() {
    assert_no_frame_after_the_last_step(div().bg(rgb(0xff0000)).shadow(Color::BLACK, point(2., 2.), 4., 0.), |p| {
        p.shadows = Default::default()
    });
}

#[test]
fn the_last_step_that_drops_a_gradient_asks_for_no_frame() {
    assert_no_frame_after_the_last_step(div().bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)), |p| p.gradient = None);
}

#[test]
fn the_last_step_that_reaches_no_opacity_asks_for_no_frame() {
    assert_no_frame_after_the_last_step(div().bg(rgb(0xff0000)), |p| p.opacity = 0.);
}

#[test]
fn the_last_step_that_leaves_no_opacity_asks_for_no_frame() {
    assert_no_frame_after_the_last_step(div().bg(rgb(0xff0000)).opacity(0.), |p| p.opacity = 1.);
}

#[test]
fn a_frame_requested_in_a_timed_call_is_not_lost() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(div().h(20.).slot(&a)));
    let t0 = ui.now;
    ui.animate(a.get().unwrap(), Timing::ease(ms(50), Curve::Linear), |ui, _, t| {
        if t == 1. {
            ui.request_frame();
        }
    });
    frame(&mut ui, t0);
    frame(&mut ui, t0 + ms(60));
    assert!(ui.wants_frame(), "the call asked for one more frame");
    frame(&mut ui, t0 + ms(70));
    assert!(!ui.wants_frame());
}

#[test]
fn a_frame_requested_in_a_handler_during_prepare_is_not_lost() {
    let a = Slot::default();
    let mut ui = page(div().size_full().child(
        div().h(50.).overflow_y_scroll().on_scroll_metrics(|ui, _, _| ui.request_frame()).child(div().h(200.).slot(&a)),
    ));
    let t0 = ui.now;
    ui.set_style(a.get().unwrap(), |s| s.size.height = style::Dimension::Length(300.));
    frame(&mut ui, t0 + ms(10));
    assert!(ui.wants_frame(), "the metrics handler asked for one more frame");
}

#[test]
fn a_paint_between_equal_opacities_keeps_them_exactly() {
    let paint = Paint::default();
    for k in 0..=3000 {
        let t = k as f32 / 1000. - 1.;
        assert_eq!(paint.lerp(&paint, t).opacity, 1., "at {t}");
    }
}

#[test]
fn a_timer_is_called_once_at_its_time_and_no_frame_runs_before_it() {
    let mut ui = page(div());
    let (id, t0) = (ui.root(), ui.now);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let c = calls.clone();
    ui.after(id, ms(500), move |ui, id| {
        c.borrow_mut().push(id);
        ui.set_bg(id, rgb(0xff0000));
    });
    ui.prepare();
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, Some(t0 + ms(500))));
    ui.start_frame(t0 + ms(499));
    assert!(!ui.wants_frame());
    frame(&mut ui, t0 + ms(499));
    assert!(calls.borrow().is_empty());
    ui.start_frame(t0 + ms(500));
    assert!(ui.wants_frame(), "its frame is drawn");
    ui.prepare();
    assert_eq!(*calls.borrow(), [id]);
    assert_eq!(shown(&ui, id).bg, rgb(0xff0000), "what it changes shows in that frame");
    frame(&mut ui, t0 + ms(2000));
    assert_eq!((calls.borrow().len(), ui.wants_frame(), ui.next_wake()), (1, false, None));
}

#[test]
fn a_node_has_one_timer_and_it_ends_with_the_node() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().child(div().slot(&a)).child(div().slot(&b)));
    let (a, b, t0) = (a.get().unwrap(), b.get().unwrap(), ui.now);
    let log = Rc::new(RefCell::new(Vec::new()));
    let say = |what: &'static str| {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId| log.borrow_mut().push(what)
    };
    ui.after(a, ms(10), say("replaced"));
    ui.after(a, ms(30), say("a"));
    ui.after(b, ms(20), say("b"));
    frame(&mut ui, t0 + ms(40));
    assert_eq!(*log.borrow(), ["b", "a"], "the earliest first");
    ui.after(a, ms(10), say("stopped"));
    ui.stop_timer(a);
    ui.after(b, ms(10), say("removed"));
    ui.remove(b);
    assert_eq!(ui.next_wake(), None, "a node that is gone wakes nothing");
    ui.after(b, ms(10), say("stale"));
    frame(&mut ui, t0 + ms(100));
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn a_timer_may_start_itself_again_and_may_remove_a_node_whose_timer_is_due() {
    fn again(ui: &mut Ui, id: NodeId) {
        ui.set_opacity(id, ui.paint(id).unwrap().opacity / 2.);
        ui.after(id, Duration::from_millis(100), again);
    }
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().child(div().slot(&a)).child(div().slot(&b)));
    let (a, b, t0) = (a.get().unwrap(), b.get().unwrap(), ui.now);
    ui.after(a, ms(0), again);
    for n in 0..3 {
        frame(&mut ui, t0 + ms(100 * n));
    }
    assert_eq!(shown(&ui, a).opacity, 0.125, "once a frame, not over and over in one");
    ui.after(a, ms(0), move |ui, _| ui.remove(b));
    ui.after(b, ms(1), |_, _| panic!("its node is gone"));
    frame(&mut ui, t0 + ms(300));
    assert!(!ui.is_live(b));
}

#[test]
fn reduced_motion_does_not_shorten_a_timer() {
    let mut ui = page(div());
    let (id, t0) = (ui.root(), ui.now);
    ui.set_reduced_motion(true);
    ui.after(id, ms(500), |ui, id| ui.set_opacity(id, 0.));
    frame(&mut ui, t0 + ms(100));
    assert_eq!(shown(&ui, id).opacity, 1.);
}

#[test]
fn the_animation_of_a_widget_and_that_of_the_app_run_beside_each_other() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = |name: &'static str| {
        let seen = seen.clone();
        move |_: &mut Ui, _: NodeId, _: f32| seen.borrow_mut().push(name)
    };
    let slow = Duration::from_secs(1);
    let el = div().animate_own(slow, log("own")).animate(slow, log("app"));
    let mut ui = Ui::new(Box::new(crate::text::FakeText::default()), size(100., 100.), 1., div().child(el));
    let id = ui.children(ui.root())[0];
    let frame = |ui: &mut Ui| {
        ui.prepare();
        let mut names = seen.take();
        names.sort_unstable();
        names
    };
    assert_eq!(frame(&mut ui), ["app", "own"]);
    ui.animate(id, slow, log("next"));
    assert_eq!(frame(&mut ui), ["next", "own"]);
    ui.animate_own_loop(id, slow, log("loop"));
    ui.stop_animation(id);
    assert_eq!(frame(&mut ui), ["loop"]);
    ui.animate(id, slow, log("app"));
    ui.stop_own_animation(id);
    assert_eq!(frame(&mut ui), ["app"]);
}
