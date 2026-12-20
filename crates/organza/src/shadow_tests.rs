use std::time::Duration;

use crate::scene::{Instance, KIND_INSET_SHADOW, KIND_QUAD, KIND_SHADOW, is_spare};
use crate::text::FakeText;
use crate::*;

const RED: Color = rgb(0xff0000);
const GREEN: Color = rgb(0x00ff00);
const BLUE: Color = rgb(0x0000ff);

fn ui_at(scale: f32, root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), scale, root);
    ui.prepare();
    ui
}

/// One box of 100 by 50 in the corner of the page.
fn boxed(style: impl FnOnce(El) -> El) -> Ui {
    ui_at(1., div().size_full().child(style(div().w(100.).h(50.).bg(Color::WHITE))))
}

fn the_box(ui: &Ui) -> NodeId {
    ui.children(ui.root())[0]
}

fn drawn(ui: &Ui) -> Vec<Instance> {
    let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
    layers.flat_map(|l| ui.layer_instances(l).0.iter().filter(|i| !is_spare(i)).copied().collect::<Vec<_>>()).collect()
}

/// The kind and the colour of every shadow that shows, and of the fills, from the bottom up.
fn stack(ui: &Ui) -> Vec<(u32, u32)> {
    drawn(ui).iter().filter(|i| i.color != 0).map(|i| (i.kind, i.color)).collect()
}

fn outer(color: Color) -> Shadow {
    Shadow::new(color, point(0., 2.), 4., 0.)
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn the_first_shadow_is_on_top_and_inset_ones_lie_on_the_fill() {
    let ui = boxed(|el| el.shadows([outer(RED).inset(), outer(GREEN), outer(BLUE).inset(), outer(BLUE)]));
    let expect = [
        (KIND_SHADOW, BLUE),
        (KIND_SHADOW, GREEN),
        (KIND_QUAD, Color::WHITE),
        (KIND_INSET_SHADOW, BLUE),
        (KIND_INSET_SHADOW, RED),
    ];
    assert_eq!(stack(&ui), expect.map(|(kind, color)| (kind, color.pack_premul())));
}

#[test]
fn a_box_without_shadows_draws_its_fill_alone() {
    assert_eq!(drawn(&boxed(|el| el)).len(), 1);
    assert_eq!(drawn(&boxed(|el| el.shadows([]))).len(), 1);
    assert_eq!(std::mem::size_of::<Shadows>(), std::mem::size_of::<usize>());
}

#[test]
fn shadow_sets_the_whole_list() {
    let ui = boxed(|el| el.shadows([outer(RED), outer(GREEN)]).shadow(BLUE, point(0., 1.), 2., 0.));
    assert_eq!(ui.paint(the_box(&ui)).unwrap().shadows.len(), 1);
}

#[test]
fn hover_pressed_and_focus_each_replace_the_list() {
    let mut ui = boxed(|el| {
        el.focusable()
            .shadows([outer(RED), outer(GREEN).inset()])
            .hover_shadows([outer(GREEN)])
            .active_shadows([outer(BLUE).inset(), outer(BLUE)])
            .focus_shadows([])
    });
    let shadows = |ui: &Ui| -> Vec<(u32, u32)> { stack(ui).into_iter().filter(|s| s.0 != KIND_QUAD).collect() };
    let is = |list: &[(u32, Color)]| list.iter().map(|(k, c)| (*k, c.pack_premul())).collect::<Vec<_>>();
    let base = is(&[(KIND_SHADOW, RED), (KIND_INSET_SHADOW, GREEN)]);
    assert_eq!(shadows(&ui), base);
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(shadows(&ui), is(&[(KIND_SHADOW, GREEN)]));
    ui.dispatch(Event::MouseDown { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(shadows(&ui), is(&[(KIND_SHADOW, BLUE), (KIND_INSET_SHADOW, BLUE)]));
    ui.dispatch(Event::MouseUp { pos: point(10., 10.) });
    ui.dispatch(Event::MouseMove { pos: point(190., 190.) });
    ui.blur();
    ui.prepare();
    assert_eq!(shadows(&ui), base);
    ui.focus_next();
    ui.prepare();
    assert_eq!(shadows(&ui), []);
}

#[test]
fn a_hover_with_more_shadows_patches_in_place() {
    let mut ui = boxed(|el| el.shadow(RED, point(0., 1.), 2., 0.).hover_shadows([outer(RED), outer(BLUE).inset()]));
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 0, "a hover is a patch");
    assert_eq!(stack(&ui).len(), 3);
}

#[test]
fn each_shadow_moves_to_the_one_at_its_place_among_its_kind() {
    let at = |color, y: f32| Shadow::new(color, point(0., y), y, 0.);
    let a = Paint { shadows: [at(RED, 2.), at(RED, 10.).inset()].into(), ..Paint::default() };
    let b = Paint { shadows: [at(RED, 20.).inset(), at(RED, 4.), at(RED, 8.)].into(), ..Paint::default() };
    let mid = a.lerp(&b, 0.5);
    let seen: Vec<_> = mid.shadows.iter().map(|s| (s.inset, s.offset.y, s.blur, s.color.a)).collect();
    assert_eq!(seen, [(true, 15., 15., 1.), (false, 3., 3., 1.), (false, 8., 8., 0.5)], "the new one fades in");
    let back = b.lerp(&a, 0.5);
    let seen: Vec<_> = back.shadows.iter().map(|s| (s.inset, s.offset.y, s.color.a)).collect();
    assert_eq!(seen, [(false, 3., 1.), (true, 15., 1.), (false, 8., 0.5)], "and the old one out");
}

#[test]
fn a_hover_eases_the_whole_list() {
    let mut ui = boxed(|el| {
        el.transition(Timing::ease(ms(100), Curve::Linear))
            .shadows([outer(RED), Shadow::new(RED, point(0., 2.), 0., 0.).inset()])
            .hover_shadows([outer(BLUE), Shadow::new(BLUE, point(0., 4.), 0., 0.).inset()])
    });
    let start = ui.now;
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    ui.advance_to(start + ms(50));
    ui.prepare();
    let half = RED.lerp(BLUE, 0.5).pack_premul();
    let shadows: Vec<_> = drawn(&ui).into_iter().filter(|i| i.kind != KIND_QUAD).collect();
    assert!(shadows.iter().all(|i| i.color == half), "both are half way");
    assert_eq!(shadows[1].data[1], 3., "and so is the offset of the inset one");
}

#[test]
fn an_inset_line_covers_whole_device_pixels_at_every_scale() {
    for (scale, px) in [(1., 1.), (1.25, 1.), (1.5, 1.), (2., 2.), (3., 3.)] {
        let line = Shadow::new(RED, point(0., 1.), 0., 0.).inset();
        let ui = ui_at(scale, div().size_full().child(div().w(100.).h(50.).shadows(line)));
        let i = drawn(&ui)[0];
        assert!((i.data[1] * scale - px).abs() < 1e-4, "scale {scale}: {}", i.data[1] * scale);
    }
}

#[test]
fn an_inset_shadow_starts_inside_the_border() {
    let ui = boxed(|el| el.border(3.).border_color(BLUE).rounded(8.).shadows(outer(RED).inset()));
    let i = drawn(&ui).into_iter().find(|i| i.kind == KIND_INSET_SHADOW).unwrap();
    assert_eq!((i.rect, i.border), ([3., 3., 94., 44.], 5.));
}

#[test]
fn numbers_that_are_not_finite_are_dropped_from_every_shadow() {
    let mut ui = boxed(|el| el.shadows([outer(RED), Shadow::new(RED, point(f32::NAN, 1.), f32::INFINITY, 0.).inset()]));
    let n = the_box(&ui);
    ui.set_paint(n, |p| p.shadows[0].spread = f32::NAN);
    ui.prepare();
    assert!(drawn(&ui).iter().all(|i| i.rect.iter().chain(&i.data).all(|v| v.is_finite())));
}

#[test]
fn a_paint_can_go_to_another_thread() {
    fn shared<T: Send + Sync>() {}
    shared::<(Shadows, Paint, Refine)>();
}
