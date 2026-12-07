//! Shadows, a gradient header, gradient strips and a gradient button with a
//! border, on one light page written to a PNG:
//! `cargo run -p organza-macos --example effects -- PATH.png`.

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Color, El, FONT_SEMIBOLD, div, point, rgb, rgba, text};
    use organza_macos::WindowOptions;
    use std::path::PathBuf;

    fn card(label: &str, shadow: impl FnOnce(El) -> El) -> El {
        shadow(div().w(180.).h(120.).bg(Color::WHITE).rounded(14.).p(16.))
            .child(text(label).text_sm().text_color(rgb(0x475569)))
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: effects PATH.png"));
    let header = div()
        .w_full()
        .h(140.)
        .rounded(18.)
        .bg_gradient(90., rgb(0x6366f1), rgb(0xec4899))
        .p(24.)
        .child(text("Gradient header").text_lg().text_color(Color::WHITE).font_weight(FONT_SEMIBOLD));
    let cards = div().flex().gap(32.).children([
        card("Negative spread", |c| c.shadow(rgba(0x0000001f), point(0., 8.), 24., -4.)),
        card("Tight", |c| c.shadow(rgba(0x00000040), point(0., 2.), 4., 0.)),
        card("Glow", |c| c.shadow(rgba(0x6366f166), point(0., 0.), 20., 6.)),
    ]);
    let row = div().flex().items_center().gap(24.).children([
        div()
            .w(200.)
            .h(48.)
            .rounded(12.)
            .bg_gradient(135., rgb(0x22c55e), rgb(0x0ea5e9))
            .border(1.)
            .border_color(rgb(0x0f172a))
            .shadow(rgba(0x0f172a33), point(0., 4.), 10., 0.),
        div()
            .w(120.)
            .h(48.)
            .rounded(8.)
            .bg_gradient(0., Color::BLACK, Color::WHITE)
            .border(1.)
            .border_color(rgb(0x94a3b8)),
        div().w(120.).h(48.).rounded(8.).bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)),
    ]);
    let page = div().size_full().bg(rgb(0xf1f5f9)).p(40.).flex_col().gap(28.).children([header, cards, row]);
    let options = WindowOptions {
        title: "Effects".into(),
        width: 640.,
        height: 380.,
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
