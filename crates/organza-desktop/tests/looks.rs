//! The pixels of shadow lists, as
//! the wgpu renderer draws them with no window, at the display scales people use.

use organza::{Color, El, Shadow, Ui, WindowOptions, div, point, rgb};
use organza_desktop::Headless;

const SCALES: [f64; 6] = [0.64, 0.875, 1., 1.25, 1.5, 2.];
const SIDE: f64 = 100.;
const BG: Color = rgb(0x202020);

struct Picture {
    side: usize,
    pixels: Vec<u8>,
}

impl Picture {
    /// Red, green and blue at a device pixel.
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.side + x) * 4;
        [self.pixels[i + 2], self.pixels[i + 1], self.pixels[i]]
    }
}

fn app(scale: f64, build: impl FnOnce(&mut Ui)) -> Headless {
    let options = WindowOptions { width: SIDE, height: SIDE, ..Default::default() };
    Headless::new(&options, scale, |ui| {
        ui.set_bg(ui.root(), BG);
        build(ui);
        Box::new(())
    })
    .expect("a headless app")
}

fn capture(app: &mut Headless, scale: f64) -> Picture {
    Picture { side: (SIDE * scale).round() as usize, pixels: app.pixels().expect("pixels") }
}

fn picture(scale: f64, el: El) -> Picture {
    let mut app = app(scale, |ui| {
        ui.append(ui.root(), el);
    });
    capture(&mut app, scale)
}

/// A box from (20, 20) to (80, 60), whole device pixels at every scale here.
fn card() -> El {
    div().absolute().left(20.).top(20.).w(60.).h(40.).bg(rgb(0x404040))
}

fn px(logical: f64, scale: f64) -> usize {
    (logical * scale).round() as usize
}

#[test]
fn the_first_shadow_covers_the_second() {
    for scale in SCALES {
        let outer =
            [Shadow::new(rgb(0xff0000), point(0., 8.), 0., 0.), Shadow::new(rgb(0x00ff00), point(0., 16.), 0., 0.)];
        let p = picture(scale, card().shadows(outer));
        let row = |y: f64| p.at(px(50., scale), px(y, scale));
        assert_eq!((row(57.), row(64.), row(72.)), ([0x40; 3], [255, 0, 0], [0, 255, 0]), "scale {scale}");
    }
}

#[test]
fn a_blurred_shadow_fades_under_the_box_and_not_on_it() {
    for scale in SCALES {
        let p = picture(scale, card().shadows(Shadow::new(Color::BLACK, point(0., 8.), 16., -4.)));
        let (x, bottom) = (px(50., scale), px(60., scale));
        assert_eq!(p.at(x, px(40., scale)), [0x40; 3], "scale {scale}: the fill, with no shadow on it");
        let below: Vec<u8> = (bottom..p.side).map(|y| p.at(x, y)[0]).collect();
        assert!(below[0] < 0x14, "scale {scale}: dark under the box, was {}", below[0]);
        assert!(below.windows(2).all(|w| w[0] <= w[1]), "scale {scale}: it fades: {below:?}");
        assert!(*below.last().unwrap() >= 0x1f, "scale {scale}: to the background");
    }
}
