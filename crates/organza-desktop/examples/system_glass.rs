//! A window with the system's glass: its back shows what is behind it, and the sidebar is a glass panel. The rows make
//! the glass dark or light, and take it away. macOS and Windows 11 have such glass.
//! Run with `cargo run -p organza-desktop --example system_glass`. With `-- --bare` the window has no title bar.

use organza::{Color, El, FONT_SEMIBOLD, Glass, Ui, WindowOptions, div, rgb, rgba, text};

/// What a row of the sidebar changes.
#[derive(Clone, Copy)]
struct Look {
    dark: bool,
    glass: bool,
}

fn main() {
    if let Some(which) = std::env::args().find_map(|word| word.strip_prefix("--trick=").map(String::from)) {
        // SAFETY: no other thread runs yet.
        unsafe { std::env::set_var("ORGANZA_TRICK", which) };
    }
    let bare = std::env::args().any(|word| word == "--bare");
    let dark = organza_desktop::dark_appearance();
    let clear = if dark { rgb(0x1e1e1e) } else { Color::WHITE };
    let title = "System glass".into();
    let options = WindowOptions { title, width: 720., height: 440., clear, decorations: !bare, ..Default::default() };
    organza_desktop::run(options, move |ui| {
        show(ui, Look { dark, glass: true });
        Box::new(())
    });
}

/// Fills the window with the page of this look.
fn show(ui: &mut Ui, look: Look) {
    ui.set_dark_glass(look.dark);
    let root = ui.root();
    ui.clear_children(root);
    ui.append(root, page(look, ui.has_glass()));
}

fn page(look: Look, has_glass: bool) -> El {
    let (ink, below) = if look.dark { (rgb(0xf8fafc), rgb(0x1e1e1e)) } else { (rgb(0x0f172a), rgb(0xf4f5f7)) };
    let row = |label: &str, to: Look| {
        div()
            .px(12.)
            .py(8.)
            .rounded(8.)
            .hover_bg(rgba(0x7f7f7f33))
            .on_click(move |ui, _| show(ui, to))
            .child(text(label).text_sm().text_color(ink))
    };
    let rows = [
        row("Dark", Look { dark: true, ..look }),
        row("Light", Look { dark: false, ..look }),
        row("With glass", Look { glass: true, ..look }),
        row("Without glass", Look { glass: false, ..look }),
    ];
    let sidebar = div().w(200.).h_full().p(12.).flex_col().gap(4.).rounded(18.).bg(rgba(0x7f7f7f22)).children(rows);
    let says = match (has_glass, look.glass) {
        (false, _) => "This system has none, so the page has a colour of its own.",
        (true, true) => "The panel and the back of the window are the system's own material.",
        (true, false) => "The page has a colour of its own.",
    };
    let main = div().flex_1().p(24.).flex_col().gap(8.).children([
        text("System glass").text_xl().font_weight(FONT_SEMIBOLD).text_color(ink),
        text(says).text_color(ink),
    ]);
    let page = div().size_full().flex().p(12.).gap(12.).bg(below);
    if look.glass {
        page.glass(Glass::Window).child(sidebar.glass(Glass::Panel)).child(main)
    } else {
        page.child(sidebar).child(main)
    }
}
