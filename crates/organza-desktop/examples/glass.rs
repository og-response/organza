//! A list that scrolls under a header and a card of frosted glass, with a heading in the colours of a gradient.
//! Run with `cargo run -p organza-desktop --example glass`. With `-- OUT.ppm` it shows no window and
//! writes the page as a binary PPM picture.

use organza::{El, Ui, WindowOptions, div, point, rgb, rgba, text};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (480., 560.);

fn main() {
    let options = WindowOptions { title: "Glass".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = std::env::args().nth(1) {
        return picture::write(&path, &options).expect("a picture");
    }
    organza_desktop::run(options, |ui| {
        page(ui);
        Box::new(())
    })
}

/// Adds the list and what lies over it to the root of `ui`.
fn page(ui: &mut Ui) {
    let ink = rgb(0x1b2a3a);
    let list = div().absolute().top(0.).left(0.).size_full().overflow_y_scroll().flex_col().gap(10.);
    let list = (0..30).map(row).fold(list.px(20.).pt(100.).pb(20.), El::child);
    let glass = |tint: u32| div().absolute().backdrop_blur(16.).bg(rgba(tint));
    let heading =
        text("Frosted glass").text_size(34.).font_weight(700).text_gradient(90., rgb(0x5b2be0), rgb(0xe0457b));
    let header = glass(0xffffff99).top(0.).left(0.).w_full().h(84.).px(20.).flex_col().items_start().justify_center();
    let card = glass(0xffffff66)
        .left(60.)
        .bottom(40.)
        .w(360.)
        .p(20.)
        .rounded(20.)
        .border(1.)
        .border_color(rgba(0xffffffb0))
        .shadow(rgba(0x1b2a3a40), point(0., 12.), 32., 0.)
        .flex_col()
        .gap(6.)
        .child(text("What is behind is blurred").text_size(17.).font_weight(700).text_color(ink))
        .child(text("Scroll the list: the card stays as it is, and the colours under it move.").text_color(ink));
    let page = div().size_full().relative().bg(rgb(0xf4f6fb));
    ui.append(ui.root(), page.child(list).child(header.child(heading)).child(card));
}

/// A row of the list.
fn row(number: u32) -> El {
    const COLOURS: [u32; 6] = [0xff6b6b, 0xffb84d, 0x2ec4b6, 0x4d7cff, 0x9b5de5, 0x43aa6b];
    let name = text(format!("Row {}", number + 1)).text_size(16.).text_color(rgb(0xffffff));
    let colour = rgb(COLOURS[number as usize % COLOURS.len()]);
    div().h(52.).flex_shrink_0().px(16.).rounded(10.).bg(colour).flex_row().items_center().child(name)
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod picture {
    use std::io::{self, Write};

    use organza::WindowOptions;
    use organza_desktop::Headless;

    /// Draws the page into the file at `path`, with two device pixels to a logical one.
    pub fn write(path: &str, options: &WindowOptions) -> io::Result<()> {
        let (width, height) = (options.width as usize * 2, options.height as usize * 2);
        let mut app = Headless::new(options, 2., |ui| {
            super::page(ui);
            Box::new(())
        })?;
        let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
        out.extend(app.pixels()?.as_chunks::<4>().0.iter().flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]));
        std::fs::File::create(path)?.write_all(&out)
    }
}
