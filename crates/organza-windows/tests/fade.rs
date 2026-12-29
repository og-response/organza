//! A fade group faded after it was built draws the same picture as the same
//! page built with that opacity: quads, borders, gradients, shadows, an icon,
//! a picture and a stroke must match within 3 of 255 in every
//! channel of every pixel. The Direct3D renderer draws both.
#![cfg(windows)]

use organza::{Icon, Image, NodeId, Ui, canvas, div, hsla, icon, img, point, rgb, size};
use organza_windows::{Renderer, Text};

const WIDTH: f32 = 240.;
const HEIGHT: f32 = 200.;
const LIMIT: i32 = 3;

/// The box with every kind of instance, at `opacity`. Forty small boxes
/// make its subtree large enough to be a fade group.
fn page(ui: &mut Ui, opacity: f32) -> NodeId {
    let (red, blue) = (rgb(0xe03020), rgb(0x2060ff));
    let root = ui.root();
    let pixels: Vec<u8> = (0..16).flat_map(|i| [i * 16, 255 - i * 16, 128, 255]).collect();
    let picture = ui.add_image(Image::new(4, 4, pixels).expect("a 4 by 4 image"));
    let stroke = canvas(move |c| {
        c.line(point(10., 10.), point(150., 40.), 3., red);
        c.polyline(&[point(20., 60.), point(90., 45.), point(120., 70.)], 2., blue);
    })
    .w(WIDTH)
    .h(HEIGHT);
    let mut group = div().w(WIDTH).h(HEIGHT).opacity(opacity);
    group = group
        .child(div().absolute().left(10.).top(80.).w(80.).h(40.).bg(red).rounded(12.).border(4.).border_color(blue));
    group = group.child(div().absolute().left(100.).top(80.).w(120.).h(30.).bg_gradient(45., red, blue).rounded(15.));
    group = group.child(div().absolute().left(20.).top(130.).w(80.).h(40.).bg(rgb(0xdddddd)).shadow(
        hsla(0., 0., 0., 0.6),
        point(4., 6.),
        12.,
        0.,
    ));
    let disc = r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="11"/></svg>"#;
    let disc = ui.add_icon(Icon::from_svg(disc).expect("an icon"));
    group = group.child(icon(disc).absolute().left(120.).top(130.).size(18.).text_color(blue));
    group = group.child(img(picture).absolute().left(150.).top(170.).w(40.).h(20.).rounded(6.));
    group = group.child(stroke.absolute().left(0.).top(0.));
    for i in 0..40 {
        group = group.child(div().absolute().left(i as f32 * 3.).top(0.).w(1.).h(1.).bg(rgb(0x404040)));
    }
    let id = ui.append(root, group).expect("the root takes the box");
    ui.set_bg(root, rgb(0xffffff));
    id
}

fn largest_difference(a: &[u8], b: &[u8]) -> i32 {
    a.iter().zip(b).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap_or(0)
}

#[test]
fn a_faded_group_matches_the_same_page_built_with_its_opacity() {
    for scale in [1., 2.] {
        let (width, height) = ((WIDTH * scale) as usize, (HEIGHT * scale) as usize);
        // A renderer draws one Ui for its whole life, so each page has its own.
        let mut built_renderer = Renderer::new().expect("a renderer");
        let mut built = Ui::new(Box::new(Text::new(&built_renderer)), size(WIDTH, HEIGHT), scale, div().size_full());
        page(&mut built, 0.5);
        built.prepare();
        let reference = built_renderer.capture(&built, width, height).expect("a capture");

        let mut faded_renderer = Renderer::new().expect("a renderer");
        let mut faded = Ui::new(Box::new(Text::new(&faded_renderer)), size(WIDTH, HEIGHT), scale, div().size_full());
        let group = page(&mut faded, 1.);
        faded.prepare();
        faded.set_opacity(group, 0.4);
        faded.prepare();
        faded.set_opacity(group, 0.5);
        faded.prepare();
        assert_eq!(faded.stats().layers_encoded, 0, "a later fade is not an encode");
        assert!(faded.plan().iter().any(|d| d.opacity == 0.5), "the group is drawn at 0.5");
        let picture = faded_renderer.capture(&faded, width, height).expect("a capture");

        let diff = largest_difference(&reference, &picture);
        assert!(diff <= LIMIT, "scale {scale}: the faded group differs by {diff} of 255");
    }
}
