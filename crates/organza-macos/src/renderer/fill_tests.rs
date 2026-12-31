//! Boxes that a shader of their own fills.

use organza::text::FakeText;
use organza::{El, Shader, ShaderFill, Ui, div, rgb, size};
use organza_shaders::{all, mosaic, satin};

use super::{Renderer, Shortcuts};

/// The bytes of the pixel at `x`, `y` of a picture `width` pixels wide.
fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    bytes[(y * width + x) * 4..][..4].try_into().unwrap()
}

/// The pixels of two pictures `width` pixels wide that differ by more than `most` in a channel.
fn far(a: &[u8], b: &[u8], width: usize, most: u8) -> Vec<(usize, usize)> {
    let pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).enumerate();
    let differs = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > most);
    pixels.filter(|(_, pair)| differs(*pair)).map(|(at, _)| (at % width, at / width)).collect()
}

fn ui(page: El, scale: f32) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(120., 80.), scale, page);
    ui.prepare();
    ui
}

fn picture(page: El, scale: f32) -> Vec<u8> {
    let ui = ui(page, scale);
    Renderer::new().unwrap().capture(&ui, (120. * scale) as usize, (80. * scale) as usize).unwrap()
}

/// A white page with a box of 80 by 40 at 20, 20.
fn page(style: impl FnOnce(El) -> El) -> El {
    div().size_full().bg(rgb(0xffffff)).child(style(div().absolute().left(20.).top(20.).w(80.).h(40.)))
}

/// Tiles of one colour, with no light on them, which is that colour everywhere.
fn plain(color: u32) -> ShaderFill {
    let color = rgb(color);
    ShaderFill { params: [1., 0., 0., 0.], ..mosaic() }.colors([color; 4])
}

const WHITE: [u8; 3] = [255; 3];

fn at(bytes: &[u8], x: usize, y: usize) -> [u8; 3] {
    let [b, g, r, _] = pixel(bytes, 120, x, y);
    [r, g, b]
}

#[test]
fn every_background_fills_its_box_and_nothing_else() {
    for (name, fill) in all() {
        let bytes = picture(page(|el| el.bg_shader(fill.start(5.))), 1.);
        assert_eq!(
            [at(&bytes, 19, 30), at(&bytes, 100, 30), at(&bytes, 50, 19), at(&bytes, 50, 60)],
            [WHITE; 4],
            "{name}"
        );
        let inside: Vec<_> =
            (20..100).flat_map(|x| (20..60).map(move |y| (x, y))).map(|(x, y)| at(&bytes, x, y)).collect();
        assert!(inside.iter().all(|&px| px != WHITE), "{name} leaves a hole");
        let first = inside[0];
        assert!(inside.iter().any(|px| px.iter().zip(first).any(|(a, b)| a.abs_diff(b) > 12)), "{name} is flat");
    }
}

#[test]
fn a_shader_keeps_to_the_corners_the_border_the_clip_and_the_opacity() {
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
    let red = [0xc0, 0x20, 0x20];
    let round = picture(page(|el| el.rounded(20.).bg_shader(plain(0xc02020))), 1.);
    assert!(near(at(&round, 60, 40), red) && near(at(&round, 22, 40), red), "{:?}", at(&round, 60, 40));
    assert_eq!([at(&round, 21, 21), at(&round, 98, 58)], [WHITE; 2], "outside of the corners");
    let framed = picture(page(|el| el.border(4.).border_color(rgb(0x0000ff)).bg_shader(plain(0xc02020))), 1.);
    assert_eq!([at(&framed, 21, 40), at(&framed, 97, 40)], [[0, 0, 255]; 2]);
    assert!(near(at(&framed, 24, 24), red));
    let cut =
        page(|el| el.overflow_hidden().child(div().absolute().left(-9.).top(9.).size(30.).bg_shader(plain(0xc02020))));
    let cut = picture(cut, 1.);
    assert!(near(at(&cut, 25, 40), red));
    assert_eq!([at(&cut, 19, 40), at(&cut, 25, 28), at(&cut, 42, 40)], [WHITE; 3]);
    let faded = picture(page(|el| el.opacity(0.5).bg_shader(plain(0x000000))), 1.);
    assert!(near(at(&faded, 60, 40), [128; 3]), "{:?}", at(&faded, 60, 40));
    let under = picture(page(|el| el.bg_shader(plain(0xc02020)).child(div().size(10.).bg(rgb(0x00ff00)))), 1.);
    assert_eq!(at(&under, 25, 25), [0, 255, 0], "a child lies over it");
}

#[test]
fn a_shader_without_code_or_with_wrong_code_shows_the_background() {
    static EMPTY: Shader = Shader { name: "empty", spirv: &[], dxbc: &[], metal: "", wgsl: "" };
    static WRONG: Shader = Shader { metal: "fragment", name: "wrong", ..EMPTY };
    for shader in [&EMPTY, &WRONG] {
        let fill = ShaderFill { shader, ..satin() };
        let bytes = picture(page(|el| el.bg(rgb(0x00ff00)).bg_shader(fill)), 1.);
        assert_eq!(at(&bytes, 60, 40), [0, 255, 0], "{shader:?}");
    }
}

#[test]
fn a_box_that_is_turned_or_scaled_shows_the_same_picture_in_its_place() {
    let fill = || satin().start(3.);
    for scale in [1., 2.] {
        let width = (120. * scale) as usize;
        let upright = picture(page(|el| el.bg_shader(fill())), scale);
        // So little that no pixel moves, and the calls are turned all the same.
        let turned = picture(page(|el| el.rotate(1e-4).bg_shader(fill())), scale);
        assert_eq!(far(&upright, &turned, width, 2), [], "at {scale}");
        let half = picture(page(|el| el.rotate(180.).bg_shader(fill())), scale);
        for (x, y) in [(30, 30), (60, 41), (90, 25), (25, 55)] {
            let (x, y) = ((x as f32 * scale) as usize, (y as f32 * scale) as usize);
            let other = pixel(&half, width, width - 1 - x, (80. * scale) as usize - 1 - y);
            let same = pixel(&upright, width, x, y).iter().zip(other).all(|(a, b)| a.abs_diff(b) <= 3);
            assert!(same, "at {x}, {y}");
        }
    }
    // Twice as large by a transform is twice as many pixels to each of the box.
    let zoomed = page(|el| el.w(40.).h(20.).left(40.).top(30.).scale(2.).bg_shader(fill()));
    let small =
        div().size_full().bg(rgb(0xffffff)).child(div().absolute().left(20.).top(10.).w(40.).h(20.).bg_shader(fill()));
    assert_eq!(far(&picture(zoomed, 1.), &crop(&picture(small, 2.)), 120, 3), []);
}

/// The part of a page at scale 2 that shows 60 by 40 from its corner, moved so that both show the box at 20, 20.
fn crop(bytes: &[u8]) -> Vec<u8> {
    let rows = (0..80).map(|y: usize| {
        (0..120).flat_map(move |x: usize| {
            let (x, y) = (x + 20, y);
            pixel(bytes, 240, x, y)
        })
    });
    rows.flatten().collect()
}

#[test]
fn the_solid_pass_changes_no_pixel_of_a_shader() {
    // An opaque box under the shader and one over a part of it, both large enough for the solid pass.
    let over = || div().absolute().left(100.).top(100.).size(200.).bg(rgb(0x204060));
    let shaded = || div().absolute().left(40.).top(40.).size(300.).rounded(30.).bg_shader(satin().start(2.));
    let root = || div().size_full().bg(rgb(0xffffff)).child(div().size_full().bg(rgb(0xeeeeee)));
    let draw = |solids: bool| {
        let page = root().child(shaded()).child(over());
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., page);
        ui.prepare();
        let mut renderer = Renderer::new().unwrap();
        renderer.shortcuts = Shortcuts { solids, ..renderer.shortcuts };
        renderer.capture(&ui, 400, 400).unwrap()
    };
    let bytes = draw(true);
    assert_eq!(far(&bytes, &draw(false), 400, 0), []);
    assert_eq!(
        [pixel(&bytes, 400, 200, 200), pixel(&bytes, 400, 20, 20)],
        [[0x60, 0x40, 0x20, 255], [0xee, 0xee, 0xee, 255]]
    );
    assert_ne!(pixel(&bytes, 400, 70, 70), [0xee, 0xee, 0xee, 255]);
}
