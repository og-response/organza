//! Rich paragraphs on one light page, written to a PNG without a window:
//! `cargo run -p organza-macos --example rich_text -- PATH.png`.

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Color, FONT_BOLD, div, rgb, rich_text, span};
    use organza_macos::WindowOptions;
    use std::path::PathBuf;

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: rich_text PATH.png"));
    let ink = rgb(0x0f172a);
    let wrapped = rich_text([
        span("A paragraph with "),
        span("bold").font_weight(FONT_BOLD),
        span(", "),
        span("italic").italic(),
        span(", "),
        span("coloured").text_color(rgb(0x2563eb)),
        span(", "),
        span("underlined").underline(),
        span(", "),
        span("struck through").line_through(),
        span(" and "),
        span("highlighted").bg(rgb(0xfde68a)),
        span(" words that wraps over several lines when its box is narrow."),
    ])
    .text_size(16.)
    .text_color(ink)
    .line_height(24.)
    .w(420.);
    let centred =
        rich_text([span("Centred, with "), span("one bold word").font_weight(FONT_BOLD), span(" in the middle.")])
            .text_size(16.)
            .text_color(ink)
            .text_center()
            .w(420.);
    let cut = rich_text([
        span("Cut at two lines: "),
        span("a long run of text in bold").font_weight(FONT_BOLD),
        span(" that goes on for longer than the two lines it is given, so the end is an ellipsis."),
    ])
    .text_size(16.)
    .text_color(ink)
    .line_clamp(2)
    .w(420.);
    let code = rich_text([
        span("Call "),
        span("set_rich_text").font_family("Menlo").bg(rgb(0xe2e8f0)),
        span(" with the spans, and "),
        span("set_text").font_family("Menlo").bg(rgb(0xe2e8f0)),
        span(" to make the text plain again."),
    ])
    .text_size(16.)
    .text_color(ink)
    .line_height(24.)
    .w(420.);
    let page = div().size_full().bg(Color::WHITE).p(32.).flex_col().gap(24.).children([wrapped, centred, cut, code]);
    let options = WindowOptions {
        title: "Rich text".into(),
        width: 520.,
        height: 420.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
        ui.append(ui.root(), page);
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
