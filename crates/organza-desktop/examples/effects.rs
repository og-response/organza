//! Texts whose letters move, and effects that follow the pointer.
//! Run with `cargo run --release -p organza-desktop --example effects`. With `-- OUT.rgb` it shows no window: it moves a
//! pointer over the page by itself and writes the frames, 60 a second, as raw RGB pictures of 1920 by 1080, which
//! `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb effects.mp4` makes a film of.

use std::time::Duration;

use organza::{NodeId, Slot, Ui, WindowOptions, div, rgb, text};
use organza_widgets::{Reveal, Theme, Value};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (960., 540.);

const TITLES: [(&str, Reveal); 4] = [
    ("Letters with a life", Reveal::Rise),
    ("Words into focus", Reveal::Focus),
    ("Pop, one by one", Reveal::Pop),
    ("All come together", Reveal::Gather),
];
const STATES: [&str; 3] = ["ACCESS GRANTED", "BUILD 4F2A91C7", "ALL SYSTEMS GO"];
const CODE: [&str; 3] = [
    "fn greet() {\n    println!(\"Hello\");\n}\n",
    "fn greet(name: &str) {\n    println!(\"Hello, {name}\");\n}\n",
    "fn greet(names: &[&str]) {\n    for name in names {\n        println!(\"Hello, {name}\");\n    }\n}\n",
];
const ANSWER: &str = "Each new word comes into focus as the model writes it, so a long answer reads calmly instead of \
                      jumping on the page in lumps.";

fn main() {
    let options = WindowOptions { title: "Effects".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = std::env::args().nth(1) {
        return film::write(&path, &options).expect("a film");
    }
    organza_desktop::run(options, |ui| {
        page(ui);
        Box::new(())
    })
}

/// The theme of the page: the dark one, with more colour in what moves.
fn theme() -> Theme {
    Theme {
        background: rgb(0x0a0a12),
        surface: rgb(0x13131f),
        border: rgb(0x26263a),
        focus: rgb(0x8b7bff),
        ..Theme::dark()
    }
}

/// What the page changes, and what the film presses.
#[derive(Clone, Default)]
struct Parts {
    next: Slot,
    lens: Slot,
    cards: [Slot; 3],
}

fn page(ui: &mut Ui) -> Parts {
    let (theme, parts) = (theme(), Parts::default());
    let state = Value::new(STATES[0].to_string());
    let (code, answer) = (Value::new(CODE[0].to_string()), Value::new(String::new()));

    let title = {
        let theme = theme.clone();
        move |k: usize| theme.reveal_text(TITLES[k].0, TITLES[k].1).text_size(46.).line_height(56.).font_weight(700)
    };
    let place = Slot::default();
    let titles = div().h(56.).slot(&place).child(title(0));
    let words = div()
        .flex_row()
        .items_center()
        .gap(28.)
        .child(theme.decode_text(&state).text_size(17.).font_weight(600).letter_spacing(1.5))
        .child(theme.shimmer_text("Thinking about it…").text_size(17.));
    let lens = theme.lens_text("Point at me").text_size(46.).line_height(56.).font_weight(700).slot(&parts.lens);
    let stream = theme.stream_text(&answer).text_size(16.).line_height(26.).text_color(theme.text);
    let left = div()
        .w(452.)
        .flex_col()
        .gap(24.)
        .text_color(theme.text)
        .child(titles)
        .child(words)
        .child(lens)
        .child(div().h(80.).child(stream));

    let lines = theme.morph_code("rust", &code).text_size(14.).line_height(24.).w_full();
    let morph = theme.card().w(372.).h(196.).flex_shrink_0().p(24.).child(lines);
    let step = std::cell::Cell::new(0);
    let next = theme.primary_button("Next").on_click(move |ui, _| {
        step.set(step.get() + 1);
        if let Some(place) = place.get() {
            ui.clear_children(place);
            ui.append(place, title(step.get() % TITLES.len()));
        }
        state.set(ui, STATES[step.get() % STATES.len()].into());
        code.set(ui, CODE[step.get() % CODE.len()].into());
    });
    let next = theme.magnetic(next.slot(&parts.next));
    let right = div().flex_col().gap(24.).items_start().child(morph).child(next);

    let card = |k: usize, name: &str, about: &str| {
        let words = div()
            .flex_col()
            .gap(6.)
            .child(text(name).text_size(17.).font_weight(600).text_color(theme.text))
            .child(text(about).text_size(14.).line_height(20.).text_color(theme.muted));
        theme.spotlight_card(words).slot(&parts.cards[k]).flex_1().h(118.)
    };
    let cards = div()
        .flex_row()
        .gap(20.)
        .child(card(0, "Light", "It follows the pointer over the card and its border."))
        .child(card(1, "Ring", "It frames each button that the pointer comes to."))
        .child(card(2, "Sparks", "Every click sends out a few of them."));

    let content = div()
        .size_full()
        .p(48.)
        .flex_col()
        .justify_between()
        .bg(theme.background)
        .child(div().flex_row().justify_between().child(left).child(right))
        .child(cards);
    let page = theme.pointer_ring(theme.click_sparks(theme.pointer_trail(content)));
    let id = ui.append(ui.root(), page).expect("the root takes the page");
    write_on(ui, id, answer, 0);
    parts
}

/// Writes the answer on, a few letters at a time, as it comes from a model, and begins again after a while.
fn write_on(ui: &mut Ui, id: NodeId, answer: Value<String>, at: usize) {
    let end = (at + 7).min(ANSWER.len());
    answer.set(ui, ANSWER[..end].into());
    let wait = if end == ANSWER.len() { 6000 } else { 90 };
    ui.after(id, Duration::from_millis(wait), move |ui, id| {
        write_on(ui, id, answer, if end == ANSWER.len() { 0 } else { end });
    });
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Event, Point, WindowOptions, point};
    use organza_desktop::Headless;

    /// Where the pointer goes: the second it gets there, and whether it clicks then.
    fn path(app: &mut Headless, parts: &super::Parts) -> Vec<(f32, Point, bool)> {
        let ui = app.ui();
        let at = |slot: &organza::Slot, x: f32, y: f32| {
            let b = ui.bounds(slot.get().expect("on the page")).expect("laid out");
            point(b.x + b.w * x, b.y + b.h * y)
        };
        let [a, b, c] = &parts.cards;
        vec![
            (1.6, point(700., 340.), false),
            (2.2, at(&parts.lens, 0.02, 0.5), false),
            (4., at(&parts.lens, 0.55, 0.45), false),
            (4.7, at(&parts.next, 0.6, 0.6), true),
            (6.6, at(&parts.next, 0.4, 0.4), true),
            (7.4, at(a, 0.2, 0.3), false),
            (8.6, at(b, 0.5, 0.6), false),
            (9.6, at(c, 0.8, 0.4), true),
            (10.4, at(&parts.next, 0.7, 0.5), true),
            (12.4, at(&parts.next, 0.5, 0.5), true),
            (14., point(480., 340.), false),
        ]
    }

    /// Writes the frames to the file at `path`, with two device pixels to a logical one.
    pub fn write(out: &str, options: &WindowOptions) -> io::Result<()> {
        let mut parts = super::Parts::default();
        let mut app = Headless::new(options, 2., |ui| {
            parts = super::page(ui);
            Box::new(())
        })?;
        let mut out = BufWriter::new(File::create(out)?);
        app.frame();
        let stops = path(&mut app, &parts);
        for frame in 0..14 * 60 {
            let now = frame as f32 / 60.;
            let next = stops.iter().position(|s| s.0 > now).unwrap_or(stops.len() - 1);
            if next > 0 {
                let (from, to) = (stops[next - 1], stops[next]);
                // It moves for the most of a second, along a bow, and then waits.
                let t = ((now - from.0) / (to.0 - from.0).min(1.8)).clamp(0., 1.);
                let t = t * t * (3. - 2. * t);
                let (dx, dy) = (to.1.x - from.1.x, to.1.y - from.1.y);
                let bow = (t * std::f32::consts::PI).sin() * 0.12;
                let pos = point(from.1.x + dx * t - dy * bow, from.1.y + dy * t + dx * bow);
                app.ui().dispatch(Event::MouseMove { pos });
                if to.2 && now + 1. / 60. >= to.0 {
                    app.ui().dispatch(Event::MouseDown { pos });
                    app.ui().dispatch(Event::MouseUp { pos });
                }
            }
            app.frame();
            for pixel in app.pixels()?.as_chunks::<4>().0 {
                out.write_all(&[pixel[2], pixel[1], pixel[0]])?;
            }
        }
        out.flush()
    }
}
