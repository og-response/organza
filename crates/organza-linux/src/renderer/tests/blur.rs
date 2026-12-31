//! What is behind a box, blurred, and text in the colours of a gradient.

use organza::NodeId;
use organza::style::{Dimension, LengthPercentageAuto};
use std::time::{Duration, Instant};

use super::*;

/// What a Gaussian of `sigma` pixels makes of `row`, which goes on past its edges as in a mirror.
fn blurred(row: &[f32], sigma: f32) -> Vec<f32> {
    let (reach, len) = ((4. * sigma).ceil() as i32, row.len() as i32);
    let weight = |x: i32| (-((x * x) as f32) / (2. * sigma * sigma)).exp();
    let sum: f32 = (-reach..=reach).map(weight).sum();
    let at = |x: i32| {
        let x = x.rem_euclid(2 * len);
        row[(if x < len { x } else { 2 * len - 1 - x }) as usize]
    };
    (0..len).map(|x| (-reach..=reach).map(|by| at(x + by) * weight(by)).sum::<f32>() / sum).collect()
}

/// Black bars on white, `wide` each, and what lies over them.
fn bars(wide: f32) -> El {
    let bar = |n: u32| div().absolute().left(n as f32 * 2. * wide).top(0.).w(wide).h_full().bg(rgb(0x000000));
    (0..12).fold(div().size_full().bg(rgb(0xffffff)), |page, n| page.child(bar(n)))
}

fn glass(left: f32, top: f32, w: f32, h: f32, radius: f32) -> El {
    div().absolute().left(left).top(top).w(w).h(h).backdrop_blur(radius)
}

fn ui(page: El, w: f32, h: f32, scale: f32) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(w, h), scale, page);
    ui.prepare();
    ui
}

#[test]
fn what_is_behind_a_box_is_blurred_by_its_radius_at_every_scale_and_nothing_around_it() {
    for (scale, radius) in [(1., 2.), (1., 6.), (1., 20.), (1.5, 4.), (2., 4.), (3., 12.)] {
        let ui = ui(bars(12.).child(glass(30., 10., 80., 40., radius)), 160., 60., scale);
        let px = |v: f32| (v * scale) as usize;
        for software in [false, true] {
            let mut renderer = renderer_on(software, Redraw::Whole);
            let bytes = renderer.capture(&ui, px(160.), px(60.)).unwrap();
            let row = |y: f32| -> Vec<f32> {
                (0..px(160.)).map(|x| f32::from(pixel(&bytes, px(160.), x, px(y))[1])).collect()
            };
            let (sharp, inside) = (row(5.), row(30.));
            let expected = blurred(&sharp[px(30.)..px(110.)], radius * scale);
            for (x, (got, sharp)) in inside.iter().zip(&sharp).enumerate() {
                let is_in = (px(30.)..px(110.)).contains(&x);
                let (expected, most) = if is_in { (expected[x - px(30.)], 7.) } else { (*sharp, 0.) };
                assert!(
                    (got - expected).abs() <= most,
                    "software {software}, scale {scale}, radius {radius}, at {x}: {got} and not {expected}"
                );
            }
        }
    }
}

#[test]
fn a_blur_follows_the_corners_the_clip_and_the_opacity_and_lies_under_the_own_colour() {
    let half = || div().size_full().bg(rgb(0xffffff)).child(div().absolute().w(50.).h_full().bg(rgb(0x000000)));
    let draw = |page: El| {
        let ui = ui(page, 100., 60., 1.);
        let bytes = Renderer::new().unwrap().capture(&ui, 100, 60).unwrap();
        move |x: usize, y: usize| pixel(&bytes, 100, x, y)[1]
    };
    // The middle of the edge is black on the left and white on the right, and grey where it is blurred.
    let grey = |value: u8| (60..200).contains(&value);
    let round = draw(half().child(glass(20., 0., 60., 60., 10.).rounded(30.)));
    assert!(grey(round(48, 30)) && grey(round(52, 30)), "in the middle");
    assert_eq!((round(24, 3), round(75, 3)), (0, 255), "outside of the corners");
    let cut = div().absolute().left(0.).top(0.).w(100.).h(30.).overflow_hidden();
    let cut = draw(half().child(cut.child(glass(20., 0., 60., 60., 10.))));
    assert!(grey(cut(48, 15)));
    assert_eq!((cut(48, 45), cut(52, 45)), (0, 255), "below the clip");
    let faded = draw(half().child(glass(20., 0., 60., 60., 10.).opacity(0.5)));
    let full = draw(half().child(glass(20., 0., 60., 60., 10.)));
    assert!((i32::from(faded(48, 30)) - i32::from(full(48, 30)) / 2).abs() <= 1, "half of it over the black");
    let tinted = draw(half().child(glass(20., 0., 60., 60., 10.).bg(rgb(0xffffff).opacity(0.5))));
    assert!((i32::from(tinted(48, 30)) - (i32::from(full(48, 30)) + 255) / 2).abs() <= 1, "its own colour is over it");
    let covered = draw(half().child(glass(20., 0., 60., 60., 10.).child(div().size(60.).bg(rgb(0x808080)))));
    assert_eq!(covered(48, 30), 0x80, "a child is sharp");
}

#[test]
fn a_turned_blur_shows_what_is_behind_it_where_that_lies() {
    let page = |degrees| ui(bars(12.).child(glass(30., 10., 80., 40., 4.).rotate(degrees)), 160., 60., 1.);
    for software in [false, true] {
        let draw = |degrees| renderer_on(software, Redraw::Whole).capture(&page(degrees), 160, 60).unwrap();
        let (upright, turned) = (draw(0.), draw(180.));
        for x in 45..95 {
            // The region of a turned box is a pixel larger on each side, so it is halved at other pixels.
            let [a, b] = [&upright, &turned].map(|bytes| pixel(bytes, 160, x, 30)[1]);
            assert!(a.abs_diff(b) <= 7, "software {software}, at {x}: {a} and {b}");
        }
    }
}

#[test]
fn a_blur_over_a_blur_blurs_what_the_first_one_shows() {
    let page = || bars(8.).child(glass(10., 10., 80., 40., 4.).bg(rgb(0x2060ff).opacity(0.3)));
    let one = ui(page(), 120., 60., 1.);
    let two = ui(page().child(glass(40., 0., 60., 60., 6.)), 120., 60., 1.);
    let [below, bytes] = [one, two].map(|ui| Renderer::new().unwrap().capture(&ui, 120, 60).unwrap());
    let row = |bytes: &[u8]| -> Vec<f32> { (40..100).map(|x| f32::from(pixel(bytes, 120, x, 30)[2])).collect() };
    for (x, (got, expected)) in row(&bytes).into_iter().zip(blurred(&row(&below), 6.)).enumerate() {
        assert!((got - expected).abs() <= 8., "at {x}: {got} and not {expected}");
    }
}

#[test]
fn frames_with_blurs_drawn_over_the_damage_equal_whole_frames() {
    WAYS.into_iter().for_each(|way| {
        for scale in [1., 1.5] {
            frames_with_blurs_drawn_over_the_damage_equal_whole_frames_in(way, scale);
        }
    });
}

fn frames_with_blurs_drawn_over_the_damage_equal_whole_frames_in(way: Redraw, scale: f32) {
    let slots: [Slot; 5] = Default::default();
    let [square, first, second, far_away, list] = &slots;
    let rows = (0..20).map(|n| div().h(9.).bg(rgb(0x204060 + n * 0x030507)));
    let rows = rows.fold(div().absolute().left(230.).top(0.).w(60.).h(60.).overflow_y_scroll().slot(list), El::child);
    let page = bars(9.)
        .child(rows)
        .child(div().absolute().left(20.).top(20.).size(14.).bg(rgb(0xff0000)).slot(square))
        .child(glass(10., 10., 50., 50., 3.).rounded(8.).bg(rgb(0xffffff).opacity(0.3)).slot(first))
        .child(glass(45., 30., 50., 50., 5.).slot(second))
        .child(div().absolute().left(180.).top(90.).size(10.).bg(rgb(0x00a000)).slot(far_away));
    let mut ui = ui(page, 300., 120., scale);
    let (w, h) = ((300. * scale) as usize, (120. * scale) as usize);
    let [square, first, second, far_away, list] = slots.each_ref().map(|slot| slot.get().unwrap());
    let mut renderer = renderer_on(true, way);
    let left = |ui: &mut Ui, id: NodeId, to: f32| {
        ui.set_style(id, |s| s.inset.left = LengthPercentageAuto::Length(to));
    };
    for step in 0..16 {
        match step {
            1 => left(&mut ui, square, 50.),
            2 => left(&mut ui, square, 120.),
            3 => left(&mut ui, square, 88.),
            4 => ui.set_bg(far_away, rgb(0x0000ff)),
            5 => ui.set_paint(first, |p| p.backdrop_blur = 6.),
            6 => ui.set_paint(second, |p| p.opacity = 0.4),
            7 => left(&mut ui, second, 70.),
            8 => ui.scroll_to(list, 13.5),
            9 => left(&mut ui, second, 215.),
            10 => ui.scroll_to(list, 40.),
            11 => ui.set_paint(second, |p| p.transform.rotate = 30.),
            12 => ui.set_paint(first, |p| p.backdrop_blur = 0.),
            13 => ui.set_style(second, |s| s.size.width = Dimension::Length(30.)),
            14 => ui.set_paint(second, |p| p.backdrop_blur = 0.),
            15 => ui.set_paint(second, |p| p.backdrop_blur = 9.),
            _ => {}
        }
        ui.prepare();
        renderer.draw_offscreen(&ui, w, h).unwrap();
        let whole = renderer_on(true, Redraw::Whole).capture(&ui, w, h).unwrap();
        // The textures of the two have other sizes, so that a place between two texels may round another way.
        let differ = far(&last_frame(&mut renderer), &whole, w, 1);
        assert!(differ.is_empty(), "{way:?} scale {scale} step {step}: {:?}", &differ[..differ.len().min(8)]);
    }
    assert!(renderer.painter.partial_frames >= 8, "only {} frames were partial", renderer.painter.partial_frames);
}

#[test]
fn a_blur_follows_the_size_of_the_window_and_its_scale() {
    let mut ui = ui(bars(10.).child(div().absolute().left(0.).top(0.).size_full().backdrop_blur(5.)), 100., 60., 1.);
    let mut renderer = renderer_on(true, WAYS[0]);
    for (w, h, scale) in [(100., 60., 1.), (180., 90., 1.), (180., 90., 2.), (70., 40., 1.5), (100., 60., 1.)] {
        ui.set_window(size(w, h), scale);
        ui.prepare();
        let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
        renderer.draw_offscreen(&ui, pw, ph).unwrap();
        let drawn = last_frame(&mut renderer);
        let whole = renderer_on(true, Redraw::Whole).capture(&ui, pw, ph).unwrap();
        assert!(far(&drawn, &whole, pw, 1).is_empty(), "{w} by {h} at {scale}");
        let (first, second) = (pixel(&drawn, pw, 0, ph / 2)[1], pixel(&drawn, pw, (10. * scale) as usize, ph / 2)[1]);
        assert!(first > 2 && (90..170).contains(&second), "{w} by {h} at {scale}: {first}, {second}");
    }
}

#[test]
fn only_a_page_with_a_blur_has_textures_for_it_and_one_at_rest_draws_nothing() {
    let slot = Slot::default();
    let mut ui = ui(
        bars(10.).child(glass(10., 10., 50., 30., 0.).transition(Duration::from_millis(100)).slot(&slot)),
        200.,
        100.,
        1.,
    );
    let glass = slot.get().unwrap();
    let mut renderer = renderer_on(true, WAYS[0]);
    let mut frame = |ui: &mut Ui| {
        ui.prepare();
        renderer.draw_offscreen(ui, 200, 100).unwrap();
        renderer.painter.blurs.are_ready()
    };
    assert!(!frame(&mut ui), "a radius of 0 is no blur");
    let mut now = Instant::now();
    let mut next = |ui: &mut Ui| {
        now += Duration::from_millis(16);
        ui.start_frame(now);
    };
    next(&mut ui);
    ui.set_paint(glass, |p| p.backdrop_blur = 8.);
    let mut frames = 0;
    while ui.wants_frame() {
        next(&mut ui);
        frame(&mut ui);
        frames += 1;
        assert!(frames < 100, "the radius never arrives");
    }
    assert!(frames > 3 && frame(&mut ui), "a radius that moves asks for frames until it is there");
    assert!(!ui.wants_frame(), "a blur at rest asks for none");
    ui.set_paint(glass, |p| p.opacity = 0.);
    while ui.wants_frame() {
        next(&mut ui);
        frame(&mut ui);
    }
    assert!(!frame(&mut ui), "what is not shown is not blurred");
}

#[test]
fn a_text_has_the_colours_of_its_gradient_from_one_side_of_its_box_to_the_other() {
    let colours = (rgb(0xff0000), rgb(0x0000ff));
    for software in [false, true] {
        let mut renderer = renderer_on(software, Redraw::Whole);
        let page = div().size_full().bg(rgb(0xffffff));
        let mut ui = Ui::new(Box::new(Text::new(&renderer)), size(100., 40.), 1., page);
        let words = text("aaaaaaaaaaaaaaaa\u{1f600}").absolute().left(10.).top(10.).w(80.).text_size(10.);
        ui.append(ui.root(), words.text_gradient(90., colours.0, colours.1));
        ui.prepare();
        let bytes = renderer.capture(&ui, 100, 40).unwrap();
        // The middle of each letter, which its atlas covers whole.
        let solid = |x: usize| (10..24).map(|y| pixel(&bytes, 100, x, y)).find(|p| p[1] == 0);
        let found: Vec<(usize, [u8; 4])> = (0..100).filter_map(|x| Some((x, solid(x)?))).collect();
        assert!(found.len() > 20, "software {software}: {found:?}");
        for (x, [blue, _, red, _]) in found {
            let along = (x as f32 + 0.5 - 10.) / 80. * 255.;
            assert!((f32::from(blue) - along).abs() < 4. && (f32::from(red) + along - 255.).abs() < 4., "at {x}");
        }
        assert!(bytes.chunks(4).any(|p| p == [0, 180, 250, 255]), "an emoji keeps its colours");
    }
}
