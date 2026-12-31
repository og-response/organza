//! What is behind a box, blurred, and text in the colours of a gradient: what the core asks the renderer for.

use std::f32::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

use crate::scene::{
    DrawItem, Instance, KIND_BLUR, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT, KIND_GRADIENT_GLYPH, KIND_QUAD,
    KIND_SHADOW, is_spare,
};
use crate::text::FakeText;
use crate::*;

const RED: Color = rgb(0xff0000);
const BLUE: Color = rgb(0x0000ff);

fn ui_at(scale: f32, root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), scale, root);
    ui.prepare();
    ui
}

/// A red page with `over` on it.
fn page(over: El) -> Ui {
    ui_at(1., div().size_full().bg(RED).child(over))
}

/// A box of 100 by 50 at 20, 10 that blurs by 8.
fn glass() -> El {
    div().absolute().left(20.).top(10.).w(100.).h(50.).backdrop_blur(8.)
}

/// The calls of the plan: the blur and the kinds that each one draws.
fn calls(ui: &Ui) -> Vec<(Option<f32>, Vec<u32>)> {
    let kinds = |item: &DrawItem| {
        let drawn = &ui.layer_instances(item.layer).0[item.start as usize..][..item.len as usize];
        drawn.iter().filter(|i| !is_spare(i)).map(|i| i.kind).collect()
    };
    ui.plan().iter().map(|item| (item.blur, kinds(item))).collect()
}

fn blurs(ui: &Ui) -> Vec<(Rect, f32)> {
    ui.plan().iter().filter(|i| i.len == 0).filter_map(|i| Some((i.clip, i.blur?))).collect()
}

fn drawn(ui: &Ui) -> Vec<Instance> {
    let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
    layers.flat_map(|l| ui.layer_instances(l).0.iter().filter(|i| !is_spare(i)).copied().collect::<Vec<_>>()).collect()
}

#[test]
fn a_blur_is_asked_for_after_what_is_behind_and_drawn_under_the_own_paint() {
    let ui = page(glass().bg(BLUE).shadow(Color::BLACK, point(0., 2.), 4., 0.).child(div().size(9.).bg(RED)));
    let blur = Some(8.);
    let expected = [
        (None, vec![KIND_QUAD]),
        (blur, vec![]),
        (None, vec![KIND_SHADOW]),
        (blur, vec![KIND_BLUR]),
        (None, vec![KIND_QUAD, KIND_QUAD]),
    ];
    assert_eq!(calls(&ui), expected);
    assert_eq!(blurs(&ui), [(Rect::new(20., 10., 100., 50.), 8.)]);
}

#[test]
fn a_blur_has_the_corners_the_opacity_and_the_clip_of_its_box_and_the_zoom_of_its_parents() {
    let ui = page(div().absolute().w(90.).h(200.).overflow_hidden().child(glass().rounded(7.).opacity(0.5)));
    let blur = drawn(&ui).into_iter().find(|i| i.kind == KIND_BLUR).unwrap();
    assert_eq!((blur.data, blur.border), ([7.; 4], 8.));
    assert_eq!(blur.color, Color::WHITE.opacity(0.5).pack_premul());
    assert_eq!(blurs(&ui), [(Rect::new(20., 10., 70., 50.), 8.)], "cut at the edge of the parent");
    let ui = page(div().absolute().left(0.).top(0.).size(200.).scale(0.5).child(glass()));
    assert_eq!(blurs(&ui), [(Rect::new(60., 55., 50., 25.), 4.)], "at half the size");
    let ui = page(glass().rotate(90.));
    let (around, _) = blurs(&ui)[0];
    let inner = Rect::new(45., -15., 50., 100.);
    assert!(around.y <= 0. && around.x <= inner.x && around.right() >= inner.right() && around.w < 53., "{around:?}");
    assert!(around.bottom() >= inner.bottom() && around.bottom() < inner.bottom() + 3., "{around:?}");
}

#[test]
fn a_blur_in_depth_is_as_wide_as_the_box_is_near_and_not_less_when_it_leans() {
    let place = |pose: Pose| *blurs(&page(glass().pose(pose))).first().expect("a blur");
    let near = |radius: f32, expected: f32| assert!((radius - expected).abs() < 0.01, "{radius} and not {expected}");
    for degrees in [20., 60., 85.] {
        let (around, radius) = place(Pose { turn_y: degrees, eye: 0., ..Pose::FLAT });
        near(radius, 8.);
        let wide = 100. * degrees.to_radians().cos();
        assert!((around.w - wide - 2.).abs() < 0.01 && (around.h - 52.).abs() < 0.01, "{around:?}");
    }
    near(place(Pose { z: 250., eye: 500., ..Pose::FLAT }).1, 16.);
    // Turned so far that a part is behind the eye: it may reach anywhere, so all that is behind it is blurred.
    let (around, radius) = place(Pose { turn_y: 80., eye: 30., ..Pose::FLAT });
    assert_eq!(around, Rect::new(0., 0., 200., 200.));
    assert!(radius.is_finite() && radius > 0.);
}

#[test]
fn nothing_is_blurred_with_no_radius_no_opacity_and_out_of_view() {
    let absent = [
        glass().backdrop_blur(0.),
        glass().backdrop_blur(-4.),
        glass().backdrop_blur(f32::NAN),
        glass().opacity(0.),
        glass().w(0.),
        glass().left(300.),
        glass().top(-60.),
    ];
    for (case, el) in absent.into_iter().enumerate() {
        let ui = page(el);
        assert!(ui.plan().iter().all(|item| item.blur.is_none() && item.len > 0), "case {case}");
    }
}

#[test]
fn a_radius_moves_with_its_transition_and_a_box_at_rest_asks_for_no_frame() {
    let slot = Slot::default();
    let mut ui = page(glass().backdrop_blur(0.).transition(Duration::from_millis(100)).slot(&slot));
    let mut now = Instant::now();
    ui.start_frame(now);
    ui.set_paint(slot.get().unwrap(), |p| p.backdrop_blur = 10.);
    let mut seen = Vec::new();
    while ui.wants_frame() && seen.len() < 100 {
        now += Duration::from_millis(16);
        ui.start_frame(now);
        ui.prepare();
        seen.extend(blurs(&ui).first().map(|&(_, radius)| radius));
    }
    assert!(seen.len() > 3 && seen.is_sorted() && seen[0] < 9., "{seen:?}");
    assert_eq!(seen.last(), Some(&10.));
}

#[test]
fn what_moves_behind_a_blur_leaves_its_call_as_it_is() {
    let slot = Slot::default();
    let under = div().absolute().left(30.).top(20.).size(10.).bg(BLUE).layer().slot(&slot);
    let mut ui = ui_at(1., div().size_full().bg(RED).child(under).child(glass()));
    let before = blurs(&ui);
    ui.set_paint(slot.get().unwrap(), |p| p.transform.translate.x = 20.);
    ui.prepare();
    assert_eq!(blurs(&ui), before);
}

#[test]
fn the_letters_of_a_text_share_the_gradient_of_its_box() {
    let ui = page(text("aaaaaaaaaa").absolute().left(20.).top(10.).w(100.).text_gradient(90., RED, BLUE));
    let letters: Vec<_> = drawn(&ui).into_iter().filter(|i| i.kind != KIND_QUAD).collect();
    assert!(letters.len() == 10 && letters.iter().all(|i| i.kind == KIND_GRADIENT_GLYPH && i.border == FRAC_PI_2));
    let channel = |color: u32, shift: u32| (color >> shift & 0xff) as f32;
    for i in &letters {
        for (x, color) in [(i.rect[0], i.color), (i.rect[0] + i.rect[2], i.border_color)] {
            let along = ((x - 20.) / 100.).clamp(0., 1.) * 255.;
            assert!((channel(color, 16) - along).abs() <= 1. && (channel(color, 0) + along - 255.).abs() <= 1.);
        }
    }
}

#[test]
fn a_gradient_fills_the_own_text_only_and_what_has_no_colour_of_its_own() {
    let spans = [span("red ").text_color(RED), span("under").underline(), span(" \u{1f600}")];
    let ui = page(rich_text(spans).text_gradient(0., BLUE, Color::WHITE));
    let kinds: Vec<u32> = drawn(&ui).iter().skip(1).map(|i| i.kind).collect();
    let count = |kind| kinds.iter().filter(|&&k| k == kind).count();
    assert_eq!((count(KIND_GLYPH), count(KIND_GRADIENT_GLYPH), count(KIND_COLOR_GLYPH)), (3, 5, 1), "{kinds:?}");
    assert_eq!(count(KIND_GRADIENT), 1, "the line under a word");
    let ui = page(div().text_gradient(0., BLUE, RED).child(text("inside")));
    assert!(drawn(&ui).iter().all(|i| i.kind != KIND_GRADIENT_GLYPH), "it is not inherited");
}
