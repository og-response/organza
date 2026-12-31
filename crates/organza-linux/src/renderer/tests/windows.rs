//! The pictures of this renderer beside those of the renderer of Windows, pixel by pixel.

use organza::{canvas, hsla};

use super::*;

/// A page with every kind of instance but letters: fills, borders, gradients, shadows on
/// both sides, strokes, arcs and an image, some in a clip, faded, enlarged and turned.
fn page(degrees: f32) -> (El, Image) {
    let (red, blue) = (rgb(0xe03020), rgb(0x2060ff));
    let pixels: Vec<u8> =
        (0..64u32).flat_map(|i| [(i * 4) as u8, 255 - (i * 3) as u8, (i % 8 * 30) as u8, 255]).collect();
    let strokes = canvas(move |c| {
        c.line(point(10., 10.), point(150., 40.), 3., red);
        c.polyline(&[point(20., 60.), point(90., 45.), point(120., 70.)], 2., blue);
    });
    let at = |x: f32, y: f32| div().absolute().left(x).top(y).w(50.).h(30.).rotate(degrees);
    let shade = |inset: bool| {
        let shadow = organza::Shadow::new(hsla(0., 0., 0., 0.6), point(2., 4.), 8., 1.);
        if inset { shadow.inset() } else { shadow }
    };
    let page = div()
        .size_full()
        .bg(rgb(0xf4f2ee))
        .child(at(10., 14.).rounded(9.).border(3.).border_color(blue).bg(rgb(0xf0e0d0)))
        .child(at(75.5, 14.25).bg_gradient(45., red, blue).rounded(15.))
        .child(at(140., 14.).bg(rgb(0xffffff)).shadows(shade(false)))
        .child(at(10., 64.).bg(rgb(0xddeeff)).rounded(6.).shadows(shade(true)))
        .child(at(75., 64.).overflow_hidden().child(div().absolute().left(-9.5).top(6.3).w(90.).h(60.).bg(red)))
        .child(at(140., 64.).opacity(0.4).scale(1.2).bg(blue).child(div().size(12.).bg(red)))
        .child(strokes.absolute().left(20.).top(90.).w(160.).h(80.))
        .child(at(20., 100.).backdrop_blur(3.).rounded(8.).bg(rgb(0xffffff).opacity(0.2)))
        .child(at(60., 115.).backdrop_blur(9.).opacity(0.8));
    (page, Image::new(8, 8, pixels).unwrap())
}

fn ui(scale: f32, degrees: f32) -> Ui {
    let (page, picture) = page(degrees);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 180.), scale, page);
    let picture = ui.add_image(picture);
    ui.append(ui.root(), img(picture).absolute().left(150.).top(120.).w(40.).h(24.).rounded(5.).rotate(degrees));
    ui.prepare();
    ui
}

#[test]
fn the_pictures_are_those_of_the_renderer_of_windows() {
    let mut ours = Renderer::new().unwrap();
    let mut theirs = organza_windows::Renderer::new().unwrap();
    for scale in [1., 1.25, 2.] {
        let (w, h) = ((200. * scale) as usize, (180. * scale) as usize);
        for degrees in [0., 17., 90., 251.] {
            let ui = ui(scale, degrees);
            let (a, b) = (ours.capture(&ui, w, h).unwrap(), theirs.capture(&ui, w, h).unwrap());
            assert!(a.iter().any(|&byte| byte < 100), "a page with colours");
            let differ = far(&a, &b, w, 1);
            assert!(differ.is_empty(), "scale {scale}, {degrees} degrees: {:?}", &differ[..differ.len().min(8)]);
        }
    }
}
