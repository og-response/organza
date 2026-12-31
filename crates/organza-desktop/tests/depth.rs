//! What a node that stands in depth looks like, as the renderer of the system draws it with no window.

use organza::{Color, El, Pose, Ui, Warp, WindowOptions, div, img, point, rgb};
use organza_desktop::Headless;

const SIDE: f32 = 200.;
const BG: Color = rgb(0x000000);

struct Picture {
    side: usize,
    scale: f32,
    pixels: Vec<u8>,
}

impl Picture {
    /// Red, green and blue at a point in logical pixels.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let (x, y) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let i = (y * self.side + x) * 4;
        [self.pixels[i + 2], self.pixels[i + 1], self.pixels[i]]
    }

    /// How much of the row at `y` is coloured, in logical pixels, by the green channel.
    fn green_in_row(&self, y: f32) -> f32 {
        let row = (y * self.scale) as usize * self.side;
        let sum: u32 = (0..self.side).map(|x| u32::from(self.pixels[(row + x) * 4 + 1])).sum();
        sum as f32 / 255. / self.scale
    }
}

fn picture(scale: f32, build: impl FnOnce(&mut Ui) -> El) -> Picture {
    let options = WindowOptions { width: SIDE.into(), height: SIDE.into(), ..Default::default() };
    let mut app = Headless::new(&options, scale.into(), |ui| {
        ui.set_bg(ui.root(), BG);
        let el = build(ui);
        ui.append(ui.root(), el);
        Box::new(())
    })
    .expect("a headless app");
    Picture { side: (SIDE * scale) as usize, scale, pixels: app.pixels().expect("pixels") }
}

/// A box of 100 by 100 in the middle.
fn card() -> El {
    div().absolute().left(50.).top(50.).size(100.)
}

const LEAN: Pose = Pose { turn_x: 0., turn_y: 50., z: 0., eye: 260. };

fn lean() -> Warp {
    // The same map, from what the plan of a page says.
    let mut ui =
        Ui::new(Box::new(organza::text::FakeText::default()), organza::size(SIDE, SIDE), 1., div().size_full());
    ui.append(ui.root(), card().bg(rgb(0xffffff)).pose(LEAN));
    ui.prepare().iter().find_map(|item| item.warp).expect("a call in depth")
}

#[test]
fn a_card_in_depth_is_drawn_where_its_corners_land() {
    let warp = lean();
    for scale in [1., 1.5, 2.] {
        let p = picture(scale, |_| card().bg(rgb(0xffffff)).pose(LEAN));
        for y in [40., 60., 100., 140., 160.] {
            // Where the row crosses the card, from points of the card along its edges.
            let inside = (0..2000).filter(|x| {
                let q = warp.unmap(point(*x as f32 / 10. + 0.05, y + 0.5 / scale));
                q.is_some_and(|q| (50. ..150.).contains(&q.x) && (50. ..150.).contains(&q.y))
            });
            let (want, got) = (inside.count() as f32 / 10., p.green_in_row(y));
            assert!((want - got).abs() < 1.2, "scale {scale}, row {y}: {got} and not {want}");
        }
    }
}

#[test]
fn the_parts_of_a_picture_come_closer_as_they_go_away() {
    let warp = lean();
    let checks: Vec<u8> =
        (0..16).flat_map(|n| if (n + n / 4) % 2 == 0 { [255; 4] } else { [255, 0, 0, 255] }).collect();
    let p = picture(2., |ui| {
        let id = ui.add_image(organza::Image::new(4, 4, checks).unwrap());
        img(id).absolute().left(50.).top(50.).size(100.).pose(LEAN)
    });
    for row in 0..4 {
        for column in 0..4 {
            // The middle of a field of the picture. A flat mean of the corners would put it elsewhere.
            let at = warp.map(point(62.5 + 25. * column as f32, 62.5 + 25. * row as f32)).unwrap();
            let want = if (row + column) % 2 == 0 { [255; 3] } else { [255, 0, 0] };
            let got = p.at(at.x, at.y);
            let near = got.iter().zip(want).all(|(a, b): (&u8, u8)| a.abs_diff(b) < 40);
            assert!(near, "field {column}, {row}: {got:?} and not {want:?}");
        }
    }
}

#[test]
fn a_card_in_depth_cuts_what_it_holds_along_its_own_edges() {
    let warp = lean();
    let p = picture(2., |_| {
        let held = div().absolute().left(-50.).top(20.).w(300.).h(300.).bg(rgb(0x00ff00));
        card().bg(rgb(0xff0000)).overflow_hidden().pose(LEAN).child(held)
    });
    let seen = |x: f32, y: f32| {
        let at = warp.map(point(x, y)).unwrap();
        p.at(at.x, at.y)
    };
    assert_eq!((seen(52., 52.), seen(148., 68.)), ([255, 0, 0], [255, 0, 0]));
    assert_eq!((seen(52., 72.), seen(148., 148.)), ([0, 255, 0], [0, 255, 0]));
    assert_eq!((seen(47., 100.), seen(154., 100.), seen(100., 153.)), ([0; 3], [0; 3], [0; 3]));
}

#[test]
fn an_edge_far_away_is_as_soft_as_one_near_by() {
    // The card is drawn from 0.6 to 1.7 times as large. An edge that is half a pixel of the screen
    // soft has at most two pixels between the colours on the way across it.
    for turn_y in [-72., 0., 72.] {
        let pose = Pose { turn_x: 20., turn_y, z: 0., eye: 200. };
        let p = picture(1., |_| card().bg(rgb(0xffffff)).pose(pose));
        for y in 60..140 {
            let row: Vec<u8> = (0..200).map(|x| p.at(x as f32, y as f32)[1]).collect();
            let between = row.iter().filter(|v| !matches!(v, 0..=3 | 252..=255)).count();
            assert!(between <= 6, "{turn_y} degrees, row {y}: {between} pixels are neither");
        }
    }
}

#[test]
fn a_card_of_glass_in_depth_blurs_what_is_straight_behind_it() {
    // The left half of the page is red and the right one is blue. The card leans, and what is behind it does not.
    let glass = |pose: Pose| {
        picture(2., move |_| {
            let half = |left: f32, colour: u32| div().absolute().left(left).top(0.).w(100.).h(SIDE).bg(rgb(colour));
            let page = div().size_full().relative().child(half(0., 0xff0000)).child(half(100., 0x0000ff));
            page.child(card().backdrop_blur(6.).pose(pose))
        })
    };
    let (flat, lean) = (glass(Pose::FLAT), glass(LEAN));
    // As large as before along its axis in the middle, so as blurred there. The page lies under it at the same places.
    for x in [84., 92., 100., 108., 116.] {
        for y in [90., 110.] {
            let (a, b) = (flat.at(x, y), lean.at(x, y));
            assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6), "{x}, {y}: {b:?} and not {a:?}");
        }
    }
    assert!(lean.at(97., 100.)[2] > 60 && lean.at(103., 100.)[0] > 60, "it is blurred");
    assert_eq!((lean.at(97., 20.), lean.at(103., 20.)), ([255, 0, 0], [0, 0, 255]), "and only it");
}

#[test]
fn letters_with_a_gradient_stand_in_depth_with_their_card() {
    let warp = lean();
    let words = |plain: bool| {
        picture(2., move |_| {
            let words = organza::text("MMMMMMMM").text_size(20.).text_color(rgb(0xffffff));
            let words = if plain { words } else { words.text_gradient(90., rgb(0xff0000), rgb(0x0000ff)) };
            card().flex_col().justify_center().pose(LEAN).child(words)
        })
    };
    let (plain, coloured) = (words(true), words(false));
    let mut seen = 0;
    for (n, white) in plain.pixels.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| p[1] > 200) {
        let at = point((n % plain.side) as f32 / 2. + 0.25, (n / plain.side) as f32 / 2. + 0.25);
        let along = (warp.unmap(at).unwrap().x - 50.) / 100.;
        let [blue, _, red] = [0, 1, 2].map(|c| coloured.pixels[n * 4 + c]);
        // As much of the pixel is covered, and the colour is that of its place on the card.
        assert!((i32::from(red) + i32::from(blue) - i32::from(white[1])).abs() < 12, "{red} {blue} {white:?}");
        assert!(along < 0.8 || blue > red, "{along}: {red} {blue}");
        assert!(along > 0.2 || red > blue, "{along}: {red} {blue}");
        seen += 1;
    }
    assert!(seen > 200, "{seen} pixels of letters");
}
