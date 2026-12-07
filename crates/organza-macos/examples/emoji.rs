//! Emoji in text, in inputs and in placeholders, on one page, written to a
//! PNG: `cargo run -p organza-macos --example emoji -- PATH.png`. Emoji at 14, 24
//! and 64 px in normal text, a family, a skin tone, a flag and a keycap, emoji
//! in red text and at half opacity, emoji under a 1.5 scale, a single-line
//! input with the caret after an emoji, and a placeholder with one.

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza::{Color, El, Slot, div, rgb, text, text_input};
    use organza_macos::WindowOptions;

    fn captioned(label: &str, node: El) -> El {
        div().flex_col().gap(6.).child(text(label).text_sm().text_color(rgb(0x475569))).child(node)
    }

    fn field(el: El) -> El {
        el.w(340.)
            .px(10.)
            .py(7.)
            .bg(rgb(0xffffff))
            .border(1.)
            .border_color(rgb(0xcbd5e1))
            .rounded(6.)
            .text_color(rgb(0x0f172a))
            .text_size(16.)
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: emoji PATH.png"));
    let options = WindowOptions {
        title: "Emoji".into(),
        width: 560.,
        height: 900.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
        let (typed, placeholder) = (Slot::default(), Slot::default());
        let sizes = [14., 24., 64.]
            .map(|size| text("Smile 😀 party 🎉 dog 🐶 and a heart ❤️").text_size(size).text_color(rgb(0x0f172a)));
        let sequences = text("Family 👨‍👩‍👧  skin tone 👍🏽  flag 🇫🇷  keycap 1️⃣").text_size(24.).text_color(rgb(0x0f172a));
        let colours = div().flex().gap(18.).items_center().children([
            text("Red 😀 🎉").text_size(24.).text_color(rgb(0xdc2626)),
            div().opacity(0.5).child(text("Half 😀 🎉").text_size(24.).text_color(rgb(0x0f172a))),
        ]);
        let scaled = div()
            .flex()
            .px(34.)
            .py(14.)
            .child(text("Scaled 😀 🎉").text_size(24.).text_color(rgb(0x0f172a)).scale(1.5));
        let items = [
            captioned("Sizes: 14, 24 and 64 px", div().flex_col().gap(4.).children(sizes)),
            captioned("Sequences: one picture each", sequences),
            captioned("Red text, and 50 % opacity", colours),
            captioned("Under scale(1.5)", scaled),
            captioned("Input with the caret after an emoji", field(text_input("Hi 😀").slot(&typed))),
            captioned("Placeholder with an emoji", field(text_input("").placeholder("Name 😀").slot(&placeholder))),
        ];
        ui.append(ui.root(), div().size_full().bg(rgb(0xf8fafc)).p(24.).flex_col().gap(18.).children(items));
        ui.focus(typed.get().expect("mounted"));
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
