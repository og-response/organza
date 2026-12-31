//! The moving backgrounds of organza-shaders, each over the whole window when its small picture is clicked. The left
//! and right keys go through them, and most of them feel the pointer.
//! Run with `cargo run -p organza-desktop --example backgrounds`. With `-- OUT.ppm [NAME] [SECONDS]` it shows no window
//! and writes the page with that background, at that time, as a binary PPM picture.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{App, Cursor, El, Key, Slot, Ui, WindowOptions, div, rgb, rgba, text};
use organza_shaders::all;

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1000., 640.);

/// How each background is told in one line, in the order of [`all`].
const LINES: [&str; 12] = [
    "Satin in slow folds, with light that runs over it",
    "Curtains of light over a night sky",
    "Four colours that flow into each other like ink in water",
    "Dots that waves run through, and that swell around the pointer",
    "Shafts of light with dust in them, that lean to the pointer",
    "A flight among the stars, past a nebula",
    "Liquid metal that mirrors a room of soft lamps",
    "The lines of a map whose hills rise and fall",
    "Threads of light that the pointer plucks",
    "Hills of sand, each lit along its ridge",
    "Sunlight on the floor of shallow water",
    "Tiles that light up as clouds pass under them",
];

fn main() {
    let options = WindowOptions {
        title: "Backgrounds".into(),
        width: SIZE.0,
        height: SIZE.1,
        clear: rgb(0x0b0b12),
        ..Default::default()
    };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = std::env::args().nth(1) {
        return picture::write(&path, &options).expect("a picture");
    }
    organza_desktop::run(options, |ui| Box::new(page(ui, 0, 0.)))
}

/// The page: which background shows, and what changes with it.
#[derive(Clone)]
struct Gallery {
    shown: Rc<Cell<usize>>,
    backgrounds: Rc<[Slot]>,
    names: Rc<[Slot]>,
    pictures: Rc<[Slot]>,
}

impl Gallery {
    fn show(&self, ui: &mut Ui, index: usize) {
        let before = self.shown.replace(index);
        for (at, opacity) in [(before, 0.), (index, 1.)] {
            for slots in [&self.backgrounds, &self.names] {
                ui.set_paint(slots[at].get().unwrap(), |paint| paint.opacity = opacity);
            }
            let ring = rgb(0xffffff).opacity(if opacity > 0. { 1. } else { 0.16 });
            ui.set_paint(self.pictures[at].get().unwrap(), |paint| paint.border_color = ring);
        }
    }
}

impl App for Gallery {
    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let count = self.backgrounds.len();
        let step = match key.name.as_str() {
            "right" => 1,
            "left" => count - 1,
            _ => return false,
        };
        self.show(ui, (self.shown.get() + step) % count);
        true
    }
}

/// Adds the page to the root of `ui`, with the background `shown` at the time `start`.
fn page(ui: &mut Ui, shown: usize, start: f32) -> Gallery {
    let fills = all().map(|(name, fill)| (name, fill.start(fill.start + start)));
    let slots = || fills.iter().map(|_| Slot::default()).collect::<Rc<[Slot]>>();
    let gallery = Gallery { shown: Rc::new(Cell::new(shown)), backgrounds: slots(), names: slots(), pictures: slots() };
    let fade =
        |el: El, index: usize| el.opacity(if index == shown { 1. } else { 0. }).transition(Duration::from_millis(500));

    let mut page = div().size_full().relative().overflow_hidden();
    // One that is clear is not drawn, and its clock stands still.
    for (index, (_, fill)) in fills.iter().enumerate() {
        let background = div().absolute().top(0.).left(0.).size_full().bg_shader(*fill);
        page = page.child(fade(background, index).slot(&gallery.backgrounds[index]));
    }
    // The words are white, and some of the backgrounds are light.
    let shade = div().absolute().top(0.).left(0.).w_full().h(300.);
    page = page.child(shade.bg_gradient(180., rgba(0x00000073), rgba(0x00000000)));
    for (index, (name, _)) in fills.iter().enumerate() {
        let title = name[..1].to_uppercase() + &name[1..];
        let white = |size: f32| move |words: &str| text(words).text_size(size).text_color(rgb(0xffffff));
        let words = div()
            .absolute()
            .left(48.)
            .top(44.)
            .flex_col()
            .gap(6.)
            .child(white(64.)(&title).font_weight(700).letter_spacing(-1.5))
            .child(white(19.)(LINES[index]));
        page = page.child(fade(words, index).slot(&gallery.names[index]));
    }

    let small = fills.iter().enumerate().map(|(index, (name, fill))| {
        let ring = rgb(0xffffff).opacity(if index == shown { 1. } else { 0.16 });
        let clicked = gallery.clone();
        let picture = div()
            .w_full()
            .h(46.)
            .rounded(10.)
            .border(2.)
            .border_color(ring)
            .bg_shader(fill.scale(0.4).max_fps(30.))
            .slot(&gallery.pictures[index]);
        div()
            .flex_1()
            .flex_col()
            .items_center()
            .gap(6.)
            .cursor(Cursor::Pointer)
            .on_click(move |ui, _| clicked.show(ui, index))
            .child(picture)
            .child(text(*name).text_size(12.).text_color(rgb(0xffffff).opacity(0.85)))
    });
    let dock = div()
        .absolute()
        .left(28.)
        .right(28.)
        .bottom(28.)
        .p(14.)
        .rounded(20.)
        .bg(rgba(0x0c0c1466))
        .border(1.)
        .border_color(rgba(0xffffff29))
        .backdrop_blur(18.)
        .flex_row()
        .gap(9.)
        .children(small);
    ui.append(ui.root(), page.child(dock));
    gallery
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod picture {
    use std::io::{self, Write};

    use organza::WindowOptions;
    use organza_desktop::Headless;

    /// Draws the page into the file at `path`, with two device pixels to a logical one.
    pub fn write(path: &str, options: &WindowOptions) -> io::Result<()> {
        let name = std::env::args().nth(2).unwrap_or_else(|| "satin".into());
        let seconds = std::env::args().nth(3).and_then(|seconds| seconds.parse().ok()).unwrap_or(4.);
        let unknown = || io::Error::new(io::ErrorKind::InvalidInput, format!("no background is called {name}"));
        let shown = organza_shaders::all().iter().position(|(known, _)| *known == name).ok_or_else(unknown)?;
        let (width, height) = (options.width as usize * 2, options.height as usize * 2);
        let mut app = Headless::new(options, 2., |ui| Box::new(super::page(ui, shown, seconds)))?;
        let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
        out.extend(app.pixels()?.as_chunks::<4>().0.iter().flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]));
        std::fs::File::create(path)?.write_all(&out)
    }
}
