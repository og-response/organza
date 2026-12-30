//! Cards, galleries and buttons that stand in depth: `cargo run -p organza-desktop --example depth`.
//! Drag the ring, the row and the pile, move the pointer over a card, and press one with two sides.

use std::time::Duration;

use organza::{El, Image, ImageId, Slot, Ui, div, img, rgb, size, text};
use organza_desktop::{WindowOptions, run};
use organza_widgets::{Theme, Value};

/// The size of the pictures, in pixels.
const PICTURE: (u32, u32) = (440, 560);

/// A place at a time of day: its name, the sky from the top down, the sun and the hills from the last to the nearest.
struct Place {
    name: &'static str,
    sky: [u32; 2],
    sun: u32,
    /// Where the sun stands, as shares of the picture, and how large it is.
    at: [f32; 3],
    hills: [u32; 2],
    /// Where the hills are cut out of their waves.
    seed: f32,
}

const PLACES: [Place; 8] = [
    place("First light", [0x1b1b4b, 0xf7a072], 0xfff1c9, [0.62, 0.46, 0.09], [0xc76b6b, 0x2a1638], 0.3),
    place("Salt flats", [0x0f4c81, 0xbfe6ee], 0xffffff, [0.3, 0.26, 0.06], [0x8fb8c9, 0x173a52], 1.7),
    place("Red canyon", [0xf0b27a, 0xf9e4b7], 0xffffff, [0.72, 0.3, 0.1], [0xd35f3a, 0x4d1420], 2.9),
    place("Night fjord", [0x030617, 0x21406b], 0xf4f7ff, [0.34, 0.22, 0.05], [0x284b70, 0x050b18], 4.1),
    place("Tea terraces", [0x7ed0c0, 0xf6f2c4], 0xfffbe0, [0.66, 0.24, 0.07], [0x6fb37a, 0x103d33], 5.6),
    place("Last heat", [0x3a0f4f, 0xff6a4d], 0xffd58a, [0.5, 0.52, 0.15], [0xa12a5e, 0x1c0828], 6.8),
    place("Lavender", [0x6d7ff2, 0xf7cfe4], 0xfff6fb, [0.26, 0.34, 0.08], [0x9a7bd6, 0x2c1a5c], 8.2),
    place("Cold morning", [0x9fb7c9, 0xf3efe9], 0xffffff, [0.7, 0.36, 0.06], [0x8ea1ad, 0x26333d], 9.9),
];

const fn place(name: &'static str, sky: [u32; 2], sun: u32, at: [f32; 3], hills: [u32; 2], seed: f32) -> Place {
    Place { name, sky, sun, at, hills, seed }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn parts(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|by| (color >> by & 0xff) as f32)
}

/// Draws the place pixel by pixel, so that the example needs no files.
fn draw(place: &Place) -> Image {
    const HILLS: usize = 6;
    let (w, h) = PICTURE;
    let (sky, hills, sun) = (place.sky.map(parts), place.hills.map(parts), parts(place.sun));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut color = mix(sky[0], sky[1], v / 0.72);
            let [sx, sy, r] = place.at;
            let far = ((u - sx) * w as f32 / h as f32).hypot(v - sy);
            color = mix(color, sun, 0.55 * (-(far - r).max(0.) * 7.).exp());
            color = mix(color, sun, (r - far) * h as f32 + 0.5);
            for i in 0..HILLS {
                let near = i as f32 / (HILLS - 1) as f32;
                let phase = place.seed * (1. + i as f32 * 1.9);
                let wave = (u * (3.1 + near * 1.7) + phase).sin() * 0.05
                    + (u * (8.3 - near * 2.) + phase * 2.3).sin() * 0.018
                    + (u * 21. + phase * 4.1).sin() * 0.004;
                let top = 0.55 + near * 0.33 + wave * (0.6 + near * 0.7);
                // Air lies between the hills, so each one is paler at its foot.
                let hill = mix(hills[0], hills[1], near.powf(0.8));
                let hill = mix(hill, sky[1], 0.3 * (1. - near) + ((v - top) * 1.7).min(0.34) * (1. - near * 0.7));
                color = mix(color, hill, (v - top) * h as f32 + 0.5);
            }
            // A grain finer than the steps of the colours, or the sky would show bands.
            let grain = ((x * 7919 + y * 104_729) % 97) as f32 / 97. - 0.5;
            pixels.extend(color.map(|c| (c + grain).round().clamp(0., 255.) as u8));
            pixels.push(255);
        }
    }
    Image::new(w, h, pixels).expect("as many pixels as the size says")
}

/// The theme of the page: near black with a warm accent.
pub fn theme() -> Theme {
    Theme {
        background: rgb(0x0a0b10),
        surface: rgb(0x14161f),
        border: rgb(0x2a2d3a),
        text: rgb(0xf4f4f6),
        muted: rgb(0x8b8fa3),
        accent: rgb(0xff7a45),
        on_accent: rgb(0x1f0d05),
        focus: rgb(0x7aa2ff),
        ..Theme::dark()
    }
}

/// Adds the pictures to the window.
pub fn pictures(ui: &mut Ui) -> Vec<(&'static str, ImageId)> {
    PLACES.iter().map(|place| (place.name, ui.add_image(draw(place)))).collect()
}

/// A picture with its name on it.
fn picture(name: &'static str, id: ImageId) -> El {
    let words = text(name).text_size(17.).font_weight(600).text_color(rgb(0xffffff));
    div()
        .relative()
        .child(img(id).absolute().left(0.).top(0.).size_full().rounded(16.))
        .child(div().absolute().left(18.).bottom(16.).child(words))
}

fn cards(pictures: &[(&'static str, ImageId)]) -> impl Iterator<Item = (&'static str, El)> {
    pictures.iter().map(|&(name, id)| (name, picture(name, id)))
}

fn titled(theme: &Theme, title: &str, what: &str, el: El) -> El {
    let words = div()
        .flex_col()
        .items_center()
        .gap(6.)
        .child(text(title).text_size(24.).font_weight(700).text_color(theme.text))
        .child(text(what).text_size(14.).text_color(theme.muted));
    div().w_full().flex_col().items_center().gap(10.).child(words).child(el)
}

/// The ring of pictures.
pub fn ring(theme: &Theme, pictures: &[(&'static str, ImageId)]) -> El {
    let ring = theme.card_ring(cards(pictures), size(220., 280.), 0, |_, _| {});
    titled(theme, "Ring", "Drag it, turn it with the wheel or use the arrow keys", ring.access_label("Places"))
}

/// The row whose sides lean away.
pub fn flow(theme: &Theme, pictures: &[(&'static str, ImageId)]) -> El {
    let row = theme.card_flow(cards(pictures), size(240., 300.), 3, |_, _| {});
    titled(theme, "Flow", "The chosen one stands in front, the others lean away", row.access_label("Places"))
}

/// The pile, the card that leans and the one with two sides.
pub fn trio(theme: &Theme, pictures: &[(&'static str, ImageId)]) -> El {
    let column = |title: &str, what: &str, el: El| titled(theme, title, what, el).flex_1().min_w_0();
    let pile = theme.card_pile(cards(pictures), size(220., 280.), 0, |_, _| {}).access_label("Places");
    let (name, id) = pictures[5];
    let tilt = theme.tilt_card(picture(name, id)).w(220.).h(280.);
    let side = |fill: [u32; 2], ink: u32, big: &str, small: &str| {
        div()
            .bg_gradient(155., rgb(fill[0]), rgb(fill[1]))
            .p(22.)
            .flex_col()
            .justify_end()
            .gap(6.)
            .child(text(big).text_size(28.).font_weight(700).text_color(rgb(ink)))
            .child(text(small).text_size(14.).text_color(rgb(ink)))
    };
    let front = side([0xffb36b, 0xff5e62], 0x2b0d0d, "la lune", "Press to turn it over");
    let back = side([0x3a4cff, 0x7a2bff], 0xffffff, "the moon", "noun, feminine");
    let flip = theme.flip_card(front, back, false, |_, _| {}).access_label("la lune").w(220.).h(280.);
    let still = |el: El| div().h(386.).flex_col().justify_center().child(el);
    div()
        .w_full()
        .flex_row()
        .gap(10.)
        .child(column("Pile", "Throw the top card aside", pile))
        .child(column("Tilt", "It leans to the pointer", still(tilt)))
        .child(column("Flip", "Two sides", still(flip)))
}

/// The page with all of them, below a loading screen that opens by itself.
pub fn page(ui: &mut Ui) -> El {
    let theme = theme();
    let pictures = pictures(ui);
    let done = Value::new(0.);
    let load = {
        let done = done.clone();
        move |ui: &mut Ui, _, t: f32| done.set(ui, t)
    };
    let again = {
        let done = done.clone();
        let load = load.clone();
        theme.raised_button("Load it again").on_click(move |ui, id| {
            done.set(ui, 0.);
            ui.animate(id, Duration::from_millis(2600), load.clone());
        })
    };
    let all = div()
        .size_full()
        .overflow_y_scroll()
        .flex_col()
        .items_center()
        .gap(56.)
        .py(48.)
        .child(ring(&theme, &pictures))
        .child(flow(&theme, &pictures))
        .child(trio(&theme, &pictures))
        .child(again);
    let cover = theme.loading_screen("Developing the pictures", &done, |_| {});
    let start = div().slot(&Slot::default()).animate(Duration::from_millis(2600), load);
    div().size_full().relative().bg(theme.background).child(all).child(start).child(cover)
}

fn main() {
    let options = WindowOptions {
        title: "Depth".into(),
        width: 1080.,
        height: 820.,
        clear: theme().background,
        ..Default::default()
    };
    run(options, |ui| {
        let (root, page) = (ui.root(), page(ui));
        ui.append(root, page);
        Box::new(())
    })
}
