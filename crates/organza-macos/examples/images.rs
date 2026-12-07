//! Images in every fit, a rounded card, a circular avatar, a half-opaque
//! image and a scaled one, on one page written to a PNG:
//! `cargo run -p organza-macos --example images -- PATH.png`. The photo is made
//! in code, with a red corner at the top left and a blue one at the bottom
//! right, so swapped colours, flips and wrong crops show. The card's copy went
//! through PNG encode and decode.

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Color, El, Fit, Image, div, img, rgb, text};
    use organza_macos::{WindowOptions, decode_image, encode_png};
    use std::path::PathBuf;

    /// A 240 by 120 gradient (2:1, so the 3:2 boxes show each fit) with a grid,
    /// a yellow disc at the centre and coloured corners, as premultiplied RGBA8.
    fn photo() -> Image {
        const W: u32 = 240;
        const H: u32 = 120;
        let mut pixels = Vec::with_capacity((W * H * 4) as usize);
        for y in 0..H {
            for x in 0..W {
                let t = (x as f32 / W as f32 + y as f32 / H as f32) / 2.;
                let mut c = mix([0xf5, 0x9e, 0x0b], [0x0e, 0xa5, 0xa4], t);
                if x % 20 == 0 || y % 20 == 0 {
                    c = mix(c, [255, 255, 255], 0.3);
                }
                if (x as f32 - 120.).hypot(y as f32 - 60.) < 26. {
                    c = [0xfa, 0xcc, 0x15];
                }
                if x < 40 && y < 40 {
                    c = [0xdc, 0x26, 0x26];
                }
                if x >= W - 40 && y >= H - 40 {
                    c = [0x25, 0x63, 0xeb];
                }
                pixels.extend([c[0], c[1], c[2], 255]);
            }
        }
        Image { width: W, height: H, pixels: pixels.into() }
    }

    fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
        std::array::from_fn(|i| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8)
    }

    fn captioned(node: El, label: &str) -> El {
        div().flex_col().gap(8.).child(node).child(text(label).text_sm().text_color(rgb(0x475569)))
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: images PATH.png"));
    let options = WindowOptions {
        title: "Images".into(),
        width: 660.,
        height: 400.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
        let original = photo();
        let round_trip = decode_image(&encode_png(&original).expect("encode")).expect("decode");
        let photo = ui.add_image(original);
        let card_image = ui.add_image(round_trip);
        let fitted =
            |fit: Fit, label: &str| captioned(img(photo).w(180.).h(120.).bg(rgb(0xcbd5e1)).object_fit(fit), label);
        let row_fits = div().flex().gap(20.).children([
            fitted(Fit::Fill, "Fill"),
            fitted(Fit::Contain, "Contain"),
            fitted(Fit::Cover, "Cover"),
        ]);
        let card = captioned(img(card_image).w(180.).h(120.).rounded(16.).object_fit(Fit::Cover), "Rounded card");
        let avatar = captioned(img(photo).w(96.).h(96.).rounded_full().object_fit(Fit::Cover), "Avatar");
        let half = captioned(img(photo).w(120.).h(80.).opacity(0.5), "50 % opacity");
        let scaled = captioned(img(photo).w(120.).h(80.).scale(1.1), "scale 1.1");
        let row_more = div().flex().gap(20.).children([card, avatar, half, scaled]);
        let page = div().size_full().bg(rgb(0xf8fafc)).p(24.).flex_col().gap(24.).children([row_fits, row_more]);
        ui.append(ui.root(), page);
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
