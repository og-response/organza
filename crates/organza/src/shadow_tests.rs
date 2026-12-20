use std::time::Duration;

use crate::scene::{Instance, KIND_QUAD, KIND_SHADOW, is_spare};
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
fn numbers_that_are_not_finite_are_dropped_from_every_shadow() {
    let mut ui = boxed(|el| el.shadows([outer(RED), Shadow::new(RED, point(f32::NAN, 1.), f32::INFINITY, 0.)]));
    let n = the_box(&ui);
    ui.set_paint(n, |p| p.shadows[0].spread = f32::NAN);
    ui.prepare();
    assert!(drawn(&ui).iter().all(|i| i.rect.iter().chain(&i.data).all(|v| v.is_finite())));
}

#[test]
fn the_first_shadow_is_on_top() {
    let ui = boxed(|el| el.shadows([outer(RED), outer(GREEN), outer(BLUE)]));
    let expect = [(KIND_SHADOW, BLUE), (KIND_SHADOW, GREEN), (KIND_SHADOW, RED), (KIND_QUAD, Color::WHITE)];
    assert_eq!(stack(&ui), expect.map(|(kind, color)| (kind, color.pack_premul())));
}

#[test]
fn a_hover_with_more_shadows_patches_in_place() {
    let mut ui = boxed(|el| el.shadow(RED, point(0., 1.), 2., 0.).hover_shadows([outer(RED), outer(BLUE)]));
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 0, "a hover is a patch");
    assert_eq!(stack(&ui).len(), 3);
}

#[test]
fn each_shadow_moves_to_the_one_at_its_place() {
    let at = |color, y: f32| Shadow::new(color, point(0., y), y, 0.);
    let a = Paint { shadows: [at(RED, 2.)].into(), ..Paint::default() };
    let b = Paint { shadows: [at(RED, 4.), at(RED, 8.)].into(), ..Paint::default() };
    let seen = |p: Paint| p.shadows.iter().map(|s| (s.offset.y, s.blur, s.color.a)).collect::<Vec<_>>();
    assert_eq!(seen(a.lerp(&b, 0.5)), [(3., 3., 1.), (8., 8., 0.5)], "the new one fades in");
    assert_eq!(seen(b.lerp(&a, 0.5)), [(3., 3., 1.), (8., 8., 0.5)], "and the old one out");
}

#[test]
fn a_hover_eases_the_whole_list() {
    let mut ui = boxed(|el| {
        el.transition(Timing::ease(ms(100), Curve::Linear))
            .shadows([outer(RED), outer(RED)])
            .hover_shadows([outer(BLUE), outer(BLUE)])
    });
    let start = ui.now;
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    ui.advance_to(start + ms(50));
    ui.prepare();
    let half = RED.lerp(BLUE, 0.5).pack_premul();
    assert_eq!(drawn(&ui).iter().filter(|i| i.kind == KIND_SHADOW && i.color == half).count(), 2);
}
