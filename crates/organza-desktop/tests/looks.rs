//! The pixels of shadow lists, inset shadows, letter spacing and the hover text colour, as
//! the renderer of the system draws them with no window, at the display scales people use.

use std::time::Duration;

use organza::{
    Color, Curve, El, Event, Icon, Shadow, Slot, Timing, Ui, WindowOptions, div, icon, point, rgb, text, text_input,
};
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

    /// The columns with more ink than the one before them, and no less than the one after: the
    /// stems of letters, which may be so near that what is between them has ink too.
    fn stems(&self) -> Vec<usize> {
        let ink = |x: usize| (0..self.side).map(|y| u32::from(self.at(x, y)[1]) - 0x20).sum::<u32>();
        let columns: Vec<u32> = (0..self.side).map(ink).collect();
        (1..self.side - 1).filter(|&x| columns[x] > columns[x - 1] && columns[x] >= columns[x + 1]).collect()
    }

    /// The columns that hold a pixel other than the background.
    fn inked_columns(&self) -> Vec<usize> {
        (0..self.side).filter(|&x| (0..self.side).any(|y| self.at(x, y) != [0x20; 3])).collect()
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

#[test]
fn letter_spacing_moves_the_drawn_letters_apart() {
    for scale in SCALES {
        let word = |spacing: f32| {
            let el = text("lll").text_size(20.).text_color(Color::WHITE).letter_spacing(spacing);
            picture(scale, el.absolute().left(5.).top(5.)).stems()
        };
        let (plain, spaced) = (word(0.), word(8.));
        assert_eq!((plain.len(), spaced.len()), (3, 3), "scale {scale}: three letters");
        for (i, (a, b)) in plain.iter().zip(&spaced).enumerate() {
            let moved = (b - a) as f64;
            assert!((moved - i as f64 * 8. * scale).abs() <= 1., "scale {scale}: letter {i} moved {moved}");
        }
    }
}

#[test]
fn an_accent_stays_over_its_letter_in_spaced_text() {
    let word = |s: &str| {
        let el = text(s).font_family("Calibri").text_size(20.).text_color(Color::WHITE).letter_spacing(8.);
        picture(1., el.absolute().left(5.).top(5.))
    };
    let (alone, inside) = (word("x\u{302}"), word("x\u{302}yz"));
    let end = *alone.inked_columns().last().unwrap() + 4;
    for x in 0..end {
        for y in 0..alone.side {
            assert_eq!(alone.at(x, y), inside.at(x, y), "({x}, {y})");
        }
    }
}

/// The device pixels, as left, top, right and bottom, where `channel` has ink on a black page.
fn ink_box(app: &mut Headless, size: (f64, f64), scale: f64, channel: usize) -> [f64; 4] {
    let (w, h) = (px(size.0, scale), px(size.1, scale));
    let pixels = app.pixels().expect("pixels");
    let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate().take(w * h) {
        if p[channel] > 24 {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            ink = [ink[0].min(x), ink[1].min(y), ink[2].max(x + 1.), ink[3].max(y + 1.)];
        }
    }
    assert!(ink[0] < ink[2], "scale {scale}: the text is drawn");
    ink
}

#[test]
fn spaced_text_stays_in_its_box_and_off_its_neighbour() {
    const SIZE: (f64, f64) = (240., 160.);
    const BLUE: usize = 0;
    const RED: usize = 2;
    let long = "Field notes \u{418}\u{43d}\u{432}\u{435}\u{43d}\u{442}\u{430}\u{440}\u{44c} 12 840.50 office affluent";
    type Scene = fn(El, El) -> El;
    let scenes: [(&str, &str, Scene); 4] = [
        ("side by side", "ITEMS", |a, b| div().flex_row().child(a).child(b)),
        ("cut short", long, |a, b| {
            div().flex_row().w(150.).child(div().flex_1().min_w(0.).child(a.truncate())).child(b)
        }),
        ("wrapped", long, |a, b| div().flex_col().w(110.).child(a).child(b)),
        ("centred in a button", "SELL ALL", |a, b| {
            div().flex_col().items_start().child(div().px(8.).border(1.).child(a.text_center())).child(b)
        }),
    ];
    for scale in SCALES {
        let options = WindowOptions { width: SIZE.0, height: SIZE.1, ..Default::default() };
        let mut app = Headless::new(&options, scale, |ui| {
            ui.set_bg(ui.root(), Color::BLACK);
            Box::new(())
        })
        .expect("a headless app");
        for spacing in [-0.5, 0.88, 2., 6.] {
            for (name, words, scene) in scenes {
                let (first, second) = (Slot::default(), Slot::default());
                let word = |s: &str, c: u32| text(s).text_size(11.).text_color(rgb(c)).letter_spacing(spacing);
                let both = scene(word(words, 0xff0000).slot(&first), word("HIM", 0x0000ff).slot(&second));
                let root = app.ui().root();
                app.ui().clear_children(root);
                app.ui().append(root, div().absolute().left(10.).top(10.).child(both));
                let case = format!("{name}, scale {scale}, spacing {spacing}");
                let mut boxes = Vec::new();
                for (slot, channel) in [(&first, RED), (&second, BLUE)] {
                    let ink = ink_box(&mut app, SIZE, scale, channel);
                    let r = app.ui().bounds(slot.get().unwrap()).expect("bounds");
                    let of = [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| f64::from(v) * scale);
                    // Anti-aliasing and the rounding of a glyph to a pixel reach at most one pixel out. Negative
                    // spacing also pulls the end of the box under the last letter, as in CSS.
                    let right = 1. + f64::from(-spacing).max(0.) * scale;
                    let inside =
                        ink[0] >= of[0] - 1. && ink[1] >= of[1] - 1. && ink[2] <= of[2] + right && ink[3] <= of[3] + 1.;
                    assert!(inside, "{case}: ink {ink:?} in the box {of:?}");
                    boxes.push(ink);
                }
                let (a, b) = (boxes[0], boxes[1]);
                assert!(a[2] <= b[0] || a[3] <= b[1], "{case}: {a:?} overlaps {b:?}");
            }
        }
    }
}

#[test]
fn the_caret_stands_after_the_spacing_of_the_last_letter() {
    let caret = |spacing: f32| {
        let input = Slot::default();
        let mut app = app(1., |ui| {
            ui.append(ui.root(), text_input("lll").text_size(20.).letter_spacing(spacing).w(90.).slot(&input));
            ui.focus(input.get().unwrap());
        });
        app.frame();
        app.ui().caret_rect(input.get().unwrap()).expect("a caret").x
    };
    assert!((caret(4.) - caret(0.) - 12.).abs() < 0.01);
}

#[test]
fn a_hover_eases_the_drawn_colour_of_the_text_inside() {
    let timing = Timing::ease(Duration::from_millis(200), Curve::Linear);
    let word = text("\u{2588}\u{2588}").text_size(30.);
    let row = card().bg(BG).text_color(rgb(0x00ff00)).hover_text_color(rgb(0xff0000)).transition(timing).child(word);
    let mut app = app(1., |ui| {
        ui.append(ui.root(), row);
    });
    // The fullest pixel of the text, which is a solid block.
    let ink = |app: &mut Headless| {
        let p = capture(app, 1.);
        let all = (0..p.side * p.side).map(|i| p.at(i % p.side, i / p.side));
        all.max_by_key(|c| c[0].max(c[1]) as i32 - c[2] as i32).unwrap()
    };
    app.frame();
    assert_eq!(ink(&mut app), [0, 255, 0]);
    app.ui().dispatch(Event::MouseMove { pos: point(50., 40.) });
    app.frame();
    for _ in 0..6 {
        app.frame();
    }
    let [r, g, b] = ink(&mut app);
    assert!(r > 60 && g > 60 && b < 20, "between the two after 100 ms: {:?}", [r, g, b]);
    for _ in 0..12 {
        app.frame();
    }
    assert_eq!(ink(&mut app), [255, 0, 0]);
}

/// A card with a list of shadows and spaced text on it, in a page of `side` window pixels.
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
        let words = text("SPACED words in a card").text_size(11.).text_color(Color::WHITE).letter_spacing(0.88);
        ui.append(ui.root(), card().rounded(8.).shadows(shadows).child(words));
        Box::new(())
    })
    .expect("a headless app")
}

#[test]
fn shadows_and_spacing_under_a_page_zoom_are_those_of_the_scale_it_makes() {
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
fn a_turned_text_keeps_its_ink_inside_its_turned_box() {
    let words = |degrees: f32| {
        let label = text("Turned").text_size(16.).text_color(rgb(0xffffff));
        picture(2., div().absolute().left(20.).top(38.).w(60.).h(24.).rotate(degrees).child(label))
    };
    let ink =
        |p: &Picture| -> u64 { (0..p.side * p.side).map(|i| u64::from(p.at(i % p.side, i / p.side)[0] - 0x20)).sum() };
    let (upright, turned) = (words(0.), words(90.));
    let columns = turned.inked_columns();
    // The box is 24 wide once turned, from 38 to 62.
    assert!(columns[0] >= 76 && *columns.last().unwrap() < 124, "{columns:?}");
    let share = ink(&turned) as f64 / ink(&upright) as f64;
    assert!((0.97..1.03).contains(&share), "the turned text has {share} of the ink");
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
