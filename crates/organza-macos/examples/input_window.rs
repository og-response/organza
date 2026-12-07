//! A window with three text inputs to try by hand:
//! `cargo run -p organza-macos --example input_window`. The last box holds several
//! lines and scrolls when they do not fit.

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Color, El, div, rgb, text_input};
    use organza_macos::WindowOptions;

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

    let options = WindowOptions {
        title: "Inputs".into(),
        width: 420.,
        height: 330.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::run(options, |ui| {
        let lines = "A box of several lines.\nType past its bottom edge,\nand the text scrolls to the caret.\nThird line.\nFourth line.";
        let items = [
            field(text_input("").placeholder("Name")),
            field(text_input("Hello")),
            field(text_input(lines).multiline().h(90.)),
        ];
        ui.append(ui.root(), div().size_full().bg(rgb(0xf8fafc)).p(20.).flex_col().gap(16.).children(items));
        Box::new(())
    })
}

#[cfg(not(target_os = "macos"))]
fn main() {}
