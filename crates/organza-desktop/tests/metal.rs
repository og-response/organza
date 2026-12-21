//! The wgpu renderer against Metal: the same page, drawn by both, must differ
//! by at most 4 of 255 in every channel of every pixel, at scales 1, 1.5 and 2.
#![cfg(target_os = "macos")]

use organza::text::FakeText;
use organza::{Image, Ui, canvas, div, hsla, img, point, rgb, size};

const WIDTH: f32 = 200.;
const HEIGHT: f32 = 160.;
const SCALES: [f32; 3] = [1., 1.5, 2.];
const LIMIT: i32 = 4;

/// The kinds a page can show: one per instance kind, and a mixed page.
const PAGES: [&str; 12] =
    ["quad", "shadow", "stroke", "polygon", "arc", "gradient", "image", "opacity", "clip", "scroll", "turned", "mixed"];

fn place(ui: &mut Ui, x: f32, y: f32, el: organza::El) {
    let root = ui.root();
    ui.append(root, el.absolute().left(x).top(y));
}

/// Adds the elements of `kind` to the root of `ui`.
fn page(ui: &mut Ui, kind: &str) {
    let red = rgb(0xe03020);
    let blue = rgb(0x2060ff);
    match kind {
        "quad" => {
            place(ui, 10., 10., div().w(80.).h(60.).bg(red).rounded(12.).border(4.).border_color(blue));
            place(ui, 110., 10., div().w(80.).h(60.).bg(red));
        }
        "shadow" => {
            place(
                ui,
                30.,
                30.,
                div().w(80.).h(60.).bg(rgb(0xdddddd)).shadow(hsla(0., 0., 0., 0.6), point(4., 6.), 12., 0.),
            );
        }
        "stroke" => {
            let stroke = canvas(move |c| {
                c.line(point(10., 10.), point(150., 120.), 3., red);
                c.polyline(&[point(20., 150.), point(90., 100.), point(190., 140.)], 2., blue);
            })
            .w(WIDTH)
            .h(HEIGHT);
            place(ui, 0., 0., stroke);
        }
        "polygon" => {
            let polygon = canvas(move |c| {
                c.triangle(point(10., 10.), point(90., 20.), point(40., 90.), red);
                c.quad([point(110., 20.), point(190., 30.), point(180., 90.), point(120., 80.)], blue);
            })
            .w(WIDTH)
            .h(HEIGHT);
            place(ui, 0., 0., polygon);
        }
        "arc" => {
            let arc = canvas(move |c| c.arc(point(100., 80.), 50., 0.3, 4., 10., red)).w(WIDTH).h(HEIGHT);
            place(ui, 0., 0., arc);
        }
        "gradient" => {
            place(ui, 20., 20., div().w(160.).h(60.).bg_gradient(45., red, blue).rounded(20.));
        }
        "image" => {
            let pixels: Vec<u8> = (0..16).flat_map(|i| [i * 16, 255 - i * 16, 128, 255]).collect();
            let id = ui.add_image(Image::new(4, 4, pixels).expect("a 4 by 4 image"));
            place(ui, 20., 20., img(id).w(60.).h(60.).rounded(10.));
        }
        "opacity" => {
            place(ui, 20., 20., div().w(60.).h(60.).bg(red).opacity(0.5));
        }
        "clip" => {
            place(ui, 20., 20., div().w(80.).h(40.).overflow_hidden().child(div().w(160.).h(80.).bg(blue)));
        }
        "scroll" => {
            place(ui, 20., 20., div().w(80.).h(40.).overflow_y_scroll().child(div().w(60.).h(200.).bg(red)));
        }
        "turned" => {
            let bordered = div().w(50.).h(34.).bg(red).rounded(8.).border(3.).border_color(blue);
            place(ui, 10., 14., bordered.shadow(hsla(0., 0., 0., 0.5), point(2., 4.), 8., 0.).rotate(30.));
            place(ui, 74., 14., div().w(50.).h(34.).bg_gradient(45., red, blue).rounded(6.).rotate(-70.));
            let pixels: Vec<u8> = (0..16).flat_map(|i| [i * 16, 255 - i * 16, 128, 255]).collect();
            let id = ui.add_image(Image::new(4, 4, pixels).expect("a 4 by 4 image"));
            place(ui, 138., 14., img(id).w(50.).h(34.).rounded(6.).rotate(200.));
            let cut = div().w(60.).h(40.).overflow_y_scroll().child(div().w(90.).h(200.).bg(blue));
            place(ui, 20., 90., cut.rotate(20.));
            // A cut of no width leaves nothing of what it holds, and a thin one little.
            for (x, w) in [(90., 0.), (40., 0.2)] {
                let thin = div().w(w).h(30.).overflow_hidden().child(div().w(30.).h(30.).bg(red));
                place(ui, x, 60., div().w(20.).h(30.).rotate(40.).child(thin));
            }
            place(
                ui,
                110.,
                90.,
                canvas(move |c| c.line(point(10., 10.), point(60., 30.), 3., red)).w(70.).h(40.).rotate(75.),
            );
        }
        "mixed" => {
            for kind in ["quad", "shadow", "stroke", "polygon", "arc", "gradient", "image", "opacity", "clip", "scroll"]
            {
                page(ui, kind);
            }
        }
        other => panic!("no page named {other}"),
    }
}

/// The largest difference of any channel, with the pixel and channel it is at.
fn largest_difference(metal: &[u8], desktop: &[u8], width: usize) -> (i32, usize, usize, usize) {
    let mut worst = (0, 0, 0, 0);
    for (i, (a, b)) in metal.iter().zip(desktop).enumerate() {
        let diff = (*a as i32 - *b as i32).abs();
        if diff > worst.0 {
            let pixel = i / 4;
            worst = (diff, pixel % width, pixel / width, i % 4);
        }
    }
    worst
}

fn compare(kind: &str, scale: f32) -> i32 {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(WIDTH, HEIGHT), scale, div().size_full());
    page(&mut ui, kind);
    ui.prepare();
    let (width, height) = ((WIDTH * scale).round() as usize, (HEIGHT * scale).round() as usize);
    let metal = organza_macos::Renderer::new().expect("a Metal renderer").capture(&ui, width, height);
    let desktop =
        organza_desktop::Renderer::new().expect("a wgpu renderer").capture(&ui, width, height).expect("a capture");
    assert_eq!(metal.len(), desktop.len());
    let (diff, x, y, channel) = largest_difference(&metal, &desktop, width);
    let drawn = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().filter(|p| p[..3] != [255, 255, 255]).count();
    eprintln!(
        "{kind:8} scale {scale:3}: pixels drawn {:6} metal, {:6} wgpu; largest difference {diff:3} at ({x}, {y}) channel {channel}",
        drawn(&metal),
        drawn(&desktop)
    );
    diff
}

#[test]
fn every_page_matches_metal_within_four_of_255_at_three_scales() {
    let mut failures = Vec::new();
    for kind in PAGES {
        for scale in SCALES {
            let diff = compare(kind, scale);
            if diff > LIMIT {
                failures.push(format!("{kind} at scale {scale}: {diff}"));
            }
        }
    }
    assert!(failures.is_empty(), "over {LIMIT}: {failures:?}");
}
