//! Draws a page of text headless and writes it as a binary PPM picture.
//! Run with `cargo run -p organza-desktop --example text -- OUT.ppm`. In a
//! browser and on a phone, where no app is headless, it shows the page.

use organza::{Icon, Ui, icon, rgb, text};

#[cfg(any(target_os = "wasi", target_os = "ios", target_os = "android"))]
fn main() {
    organza_desktop::run(organza::WindowOptions::default(), |ui| {
        page(ui);
        Box::new(())
    })
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
fn main() -> std::io::Result<()> {
    picture::write()
}

/// Adds the lines of the page to the root of `ui`.
fn page(ui: &mut Ui) {
    let root = ui.root();
    let lines = [
        ("Latin: The quick brown fox jumps over the lazy dog.", 20.),
        ("Cyrillic: \u{410}\u{411}\u{412}\u{413} \u{430}\u{431}\u{432}\u{433}", 20.),
        ("Greek: Ξεσκεπάζω την ψυχοφθόρα βδελυγμία.", 20.),
        ("Hebrew: \u{5E9}\u{5DC}\u{5D5}\u{5DD} \u{5E2}\u{5D5}\u{5DC}\u{5DD}", 22.),
        ("Arabic: \u{645}\u{631}\u{62D}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}", 22.),
        ("Hindi: \u{928}\u{92E}\u{938}\u{94D}\u{924}\u{947} \u{926}\u{941}\u{928}\u{093F}\u{092F}\u{093E}", 22.),
        ("Chinese: \u{4E2D}\u{6587}\u{6587}\u{672C}\u{6E32}\u{67D3}", 22.),
        ("Bold 700 and regular 400, light 300 and italic.", 18.),
        ("Tabular 1111 and 1000: 1111 1000 7777", 18.),
        ("Emoji: \u{1F600} \u{1F680} \u{1F1F7}\u{1F1FA} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", 28.),
    ];
    for (i, (line, size)) in lines.iter().enumerate() {
        let el = text(*line).text_size(*size).text_color(rgb(0x1b2a3a)).absolute().left(20.).top(16. + i as f32 * 44.);
        ui.append(root, el);
    }
    let heavy =
        text("Bold 700").font_weight(700).text_size(18.).text_color(rgb(0x1b2a3a)).absolute().left(20.).top(470.);
    let italic = text("Italic").italic().text_size(18.).text_color(rgb(0x1b2a3a)).absolute().left(160.).top(470.);
    let tabular =
        text("1111 1000").tabular_numbers().text_size(18.).text_color(rgb(0x1b2a3a)).absolute().left(260.).top(470.);
    ui.append(root, heavy);
    ui.append(root, italic);
    ui.append(root, tabular);
    let check = ui.add_icon(Icon::from_svg(organza::icons::CHECK).expect("an icon"));
    ui.append(root, icon(check).w(24.).h(24.).absolute().left(400.).top(466.));
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod picture {
    use std::io::{self, Write};

    use organza::WindowOptions;
    use organza_desktop::Headless;

    const WIDTH: f64 = 900.;
    const HEIGHT: f64 = 640.;

    /// Draws the page into the file that the command names.
    pub fn write() -> io::Result<()> {
        let path = std::env::args().nth(1).ok_or_else(|| io::Error::other("give the output path"))?;
        let options = WindowOptions { width: WIDTH, height: HEIGHT, ..Default::default() };
        let mut app = Headless::new(&options, 1., |ui| {
            super::page(ui);
            Box::new(())
        })?;
        let pixels = app.pixels()?;
        write_ppm(&path, WIDTH as usize, HEIGHT as usize, &pixels)
    }

    /// Writes BGRA pixels as a binary PPM (P6), dropping the alpha channel.
    fn write_ppm(path: &str, width: usize, height: usize, bgra: &[u8]) -> io::Result<()> {
        let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
        for pixel in bgra.as_chunks::<4>().0 {
            out.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
        std::fs::File::create(path)?.write_all(&out)
    }
}
