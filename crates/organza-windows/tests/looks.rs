//! The pixels of shadow lists, inset shadows and turned icons, as the Direct3D
//! renderer draws them with no window, at the display scales people use.
#![cfg(windows)]

use organza::{Color, El, Icon, Shadow, Ui, WindowOptions, div, icon, point, rgb};
use organza_windows::Headless;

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

/// The device pixels a line of `logical` pixels covers: rounded down, but at least one.
fn thickness(logical: f64, scale: f64) -> usize {
    ((logical * scale).floor() as usize).max(1)
}

#[test]
fn a_one_pixel_inset_line_is_sharp_at_every_scale() {
    for scale in SCALES {
        let line = Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset();
        let p = picture(scale, card().shadows(line));
        let (x, top) = (px(50., scale), px(20., scale));
        let thick = thickness(1., scale);
        for y in top..px(60., scale) {
            let expect = if y < top + thick { [255; 3] } else { [0x40; 3] };
            assert_eq!(p.at(x, y), expect, "scale {scale}, row {} of the box", y - top);
        }
        assert_eq!(p.at(x, top - 1), [0x20; 3], "scale {scale}: nothing above the box");
        // From edge to edge, with square corners.
        for x in [px(20., scale), px(80., scale) - 1] {
            assert_eq!(p.at(x, top), [255; 3], "scale {scale}");
        }
    }
}

#[test]
fn a_faint_inset_line_blends_over_the_fill() {
    for scale in SCALES {
        let line = Shadow::new(Color::WHITE.opacity(0.035), point(0., 1.), 0., 0.).inset();
        let p = picture(scale, card().shadows(line));
        let (x, top) = (px(50., scale), px(20., scale));
        // 0x40 + (255 - 0x40) * 0.035 = 70.7
        assert!((70..=71).contains(&p.at(x, top)[0]), "scale {scale}: {:?}", p.at(x, top));
        assert_eq!(p.at(x, top + thickness(1., scale)), [0x40; 3], "scale {scale}");
    }
}

#[test]
fn an_inset_line_follows_round_corners_and_stays_in_the_box() {
    for scale in SCALES {
        let line = Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset();
        let plain = picture(scale, card().rounded(12.));
        let lined = picture(scale, card().rounded(12.).shadows(line));
        for y in 0..plain.side {
            for x in 0..plain.side {
                if plain.at(x, y) == [0x20; 3] {
                    assert_eq!(lined.at(x, y), [0x20; 3], "scale {scale}: ({x}, {y}) is outside the box");
                }
            }
        }
        // On the diagonal of the corner the arc is 12 - 12 / sqrt 2 = 3.5 px in. The line is there, and not at the tip.
        let brightest = |from: f64, to: f64| {
            let x = px(23.5, scale);
            (px(from, scale)..px(to, scale)).map(|y| lined.at(x, y)[0]).max().unwrap()
        };
        assert!(brightest(22., 26.) > 0x80, "scale {scale}: the line turns with the corner");
        assert!(brightest(28., 59.) <= 0x41, "scale {scale}: and is thin");
        assert_eq!(lined.at(px(50., scale), px(57., scale)), [0x40; 3], "scale {scale}: none at the bottom");
    }
}

#[test]
fn an_inset_ring_is_inside_the_border_with_the_inner_radius() {
    for scale in SCALES {
        let ring = Shadow::new(rgb(0xff0000), point(0., 0.), 0., 2.).inset();
        let border = thickness(4., scale);
        let p = picture(scale, card().border(4.).border_color(rgb(0x0000ff)).shadows(ring));
        let y = px(40., scale);
        let left = px(20., scale);
        let ring = thickness(2., scale);
        assert_eq!(p.at(left + border - 1, y), [0, 0, 255], "scale {scale}: the border is not covered");
        assert_eq!(p.at(left + border, y), [255, 0, 0], "scale {scale}");
        assert_eq!(p.at(left + border + ring - 1, y), [255, 0, 0], "scale {scale}");
        assert_eq!(p.at(left + border + ring, y), [0x40; 3], "scale {scale}");
    }
}

#[test]
fn an_inset_line_starts_where_the_border_ends() {
    for scale in SCALES {
        let line = Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset();
        let p = picture(scale, card().border(1.).border_color(rgb(0x0000ff)).shadows(line));
        let (x, top) = (px(50., scale), px(20., scale));
        let thick = thickness(1., scale);
        let rows: Vec<[u8; 3]> = (top..top + 2 * thick + 1).map(|y| p.at(x, y)).collect();
        let mut expect = vec![[0, 0, 255]; thick];
        expect.extend(vec![[255; 3]; thick]);
        expect.push([0x40; 3]);
        assert_eq!(rows, expect, "scale {scale}: the border, the line, the fill, and no mix of two");
        assert_eq!(p.at(x, px(60., scale) - 1), [0, 0, 255], "scale {scale}: the border at the bottom");
    }
}

#[test]
fn a_blurred_inset_shadow_fades_inwards() {
    for scale in SCALES {
        let p =
            picture(scale, card().bg(Color::WHITE).shadows(Shadow::new(Color::BLACK, point(0., 0.), 12., 0.).inset()));
        let y = px(40., scale);
        let row: Vec<u8> = (px(20., scale)..px(50., scale)).map(|x| p.at(x, y)[0]).collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "scale {scale}: {row:?}");
        assert!((110..=150).contains(&row[0]), "scale {scale}: about half at the edge, was {}", row[0]);
        assert!(*row.last().unwrap() >= 254, "scale {scale}: none in the middle");
    }
}

#[test]
fn the_first_shadow_covers_the_second() {
    for scale in SCALES {
        let lines = |a: Color, b: Color| [a, b].map(|c| Shadow::new(c, point(0., 6.), 0., 0.).inset());
        let p = picture(scale, card().shadows(lines(rgb(0xff0000), rgb(0x00ff00))));
        assert_eq!(p.at(px(50., scale), px(20., scale)), [255, 0, 0], "scale {scale}");
        let outer =
            [Shadow::new(rgb(0xff0000), point(0., 8.), 0., 0.), Shadow::new(rgb(0x00ff00), point(0., 16.), 0., 0.)];
        let p = picture(scale, card().shadows(outer));
        let row = |y: f64| p.at(px(50., scale), px(y, scale));
        assert_eq!((row(57.), row(64.), row(72.)), ([0x40; 3], [255, 0, 0], [0, 255, 0]), "scale {scale}");
    }
}

#[test]
fn a_card_shows_its_inset_line_its_fill_and_its_blurred_shadow_together() {
    for scale in SCALES {
        let list = [
            Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset(),
            Shadow::new(Color::BLACK, point(0., 8.), 16., -4.),
        ];
        let p = picture(scale, card().shadows(list));
        let (x, top, bottom) = (px(50., scale), px(20., scale), px(60., scale));
        assert_eq!(p.at(x, top), [255; 3], "scale {scale}: the line");
        assert_eq!(p.at(x, px(40., scale)), [0x40; 3], "scale {scale}: the fill, with no shadow on it");
        let below: Vec<u8> = (bottom..p.side).map(|y| p.at(x, y)[0]).collect();
        assert!(below[0] < 0x14, "scale {scale}: dark under the box, was {}", below[0]);
        assert!(below.windows(2).all(|w| w[0] <= w[1]), "scale {scale}: it fades: {below:?}");
        assert!(*below.last().unwrap() >= 0x1f, "scale {scale}: to the background");
    }
}

/// A card with a list of shadows, in a page of `side` window pixels.
fn zoomed_page(side: f64, scale: f64, zoom: f32) -> Headless {
    let options = WindowOptions { width: side, height: side, ..Default::default() };
    Headless::new(&options, scale, |ui| {
        ui.set_bg(ui.root(), BG);
        ui.set_zoom(zoom);
        let shadows = [
            Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset(),
            Shadow::new(Color::BLACK.opacity(0.5), point(0., 2.), 6., 1.).inset(),
            Shadow::new(Color::BLACK, point(0., 8.), 16., -4.),
            Shadow::new(rgb(0xff0000), point(0., 0.), 0., 1.),
        ];
        ui.append(ui.root(), card().rounded(8.).shadows(shadows));
        Box::new(())
    })
    .expect("a headless app")
}

#[test]
fn shadows_under_a_page_zoom_are_those_of_the_scale_it_makes() {
    const PIXELS: f64 = 140.;
    for zoom in [0.64f32, 0.875] {
        for display in [1., 1.25, 1.5, 2.] {
            let whole = f64::from(zoom) * display;
            let expect = zoomed_page(PIXELS / whole, whole, 1.).pixels().expect("pixels");
            let mut page = zoomed_page(PIXELS / display, display, zoom);
            assert!(page.pixels().expect("pixels") == expect, "zoom {zoom} at scale {display}");
            // The same when the zoom changes on a page that was drawn already.
            let mut later = zoomed_page(PIXELS / display, display, 1.);
            assert!(later.pixels().expect("pixels") != expect, "zoom {zoom} at scale {display}: the zoom shows");
            later.ui().set_zoom(zoom);
            later.frame();
            assert!(later.pixels().expect("pixels") == expect, "zoom {zoom} at scale {display}, set later");
        }
    }
}

#[test]
fn a_one_pixel_inset_line_is_sharp_under_a_page_zoom() {
    for zoom in [0.64, 0.875] {
        let line = Shadow::new(Color::WHITE, point(0., 1.), 0., 0.).inset();
        let mut app = app(1., |ui| {
            ui.set_zoom(zoom);
            ui.append(ui.root(), card().shadows(line));
        });
        let p = capture(&mut app, 1.);
        let at = |y: f64| px(y, f64::from(zoom));
        let (x, top, bottom) = (at(50.), at(20.), at(60.));
        let column: Vec<u8> = (top - 1..=bottom).map(|y| p.at(x, y)[0]).collect();
        let mut expect = vec![0x40; column.len()];
        (expect[0], expect[1], expect[column.len() - 1]) = (0x20, 255, 0x20);
        assert_eq!(column, expect, "zoom {zoom}: the page, one white row, the fill, the page");
    }
}

/// An arrow in a square, as an icon: pointing up, or already turned to the right.
fn arrow(turned: bool, degrees: f32) -> Picture {
    let up = r#"<svg viewBox="0 0 24 24"><path d="M12 2 L20 12 H15 V22 H9 V12 H4 Z"/></svg>"#;
    let right = r#"<svg viewBox="0 0 24 24"><path d="M22 12 L12 20 V15 H2 V9 H12 V4 Z"/></svg>"#;
    let mut app = app(1., |ui| {
        let id = ui.add_icon(Icon::from_svg(if turned { right } else { up }).expect("an icon"));
        let el = icon(id).size(48.).text_color(rgb(0xffffff));
        ui.append(ui.root(), el.absolute().left(26.).top(26.).rotate(degrees));
    });
    capture(&mut app, 1.)
}

#[test]
fn an_icon_turned_by_90_degrees_is_the_icon_drawn_turned() {
    let (turned, drawn, upright) = (arrow(false, 90.), arrow(true, 0.), arrow(false, 0.));
    let off = |a: &Picture, b: &Picture| {
        let pixels = (0..a.side * a.side).map(|i| (i % a.side, i / a.side));
        pixels.filter(|&(x, y)| a.at(x, y)[0].abs_diff(b.at(x, y)[0]) > 24).count()
    };
    assert_eq!(off(&turned, &drawn), 0);
    assert!(off(&upright, &drawn) > 200, "the two arrows differ");
}

#[test]
fn a_turning_icon_does_not_wobble() {
    let disc = r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="11"/></svg>"#;
    for (scale, at) in [(1., 10.45), (1.25, 10.), (1.5, 10.3), (2., 10.3)] {
        let middle = |degrees: f32| {
            let mut app = app(scale, |ui| {
                let id = ui.add_icon(Icon::from_svg(disc).expect("an icon"));
                let el = icon(id).size(16.).text_color(rgb(0xffffff)).absolute().left(at).top(at);
                ui.append(ui.root(), el.rotate(degrees));
            });
            let p = capture(&mut app, scale);
            let (mut x, mut y, mut ink) = (0., 0., 0.);
            for i in 0..p.side * p.side {
                let (px, py) = (i % p.side, i / p.side);
                let v = f64::from(p.at(px, py)[0] - 0x20);
                (x, y, ink) = (x + v * px as f64, y + v * py as f64, ink + v);
            }
            (x / ink, y / ink)
        };
        let rest = middle(0.);
        for eighth in 1..8 {
            let now = middle(45. * eighth as f32);
            let off = (now.0 - rest.0).hypot(now.1 - rest.1);
            assert!(off < 0.1, "scale {scale} at {at}, eighth {eighth}: the ink moved by {off} pixels");
        }
    }
}
