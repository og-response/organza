//! A window with a title bar of its own: drag it, press it twice, use its
//! buttons, resize it by the edges, and zoom the page.
//! Run with `cargo run -p organza-windows --example chrome -- [FONT.ttf] [maximized]`.
//! FONT.ttf is loaded as a font the app ships, and the page is drawn with it.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::borrow::Cow;

    use organza::{El, Icon, IconId, NodeId, Slot, Ui, div, icon, icons, rgb, text};
    use organza_widgets::Theme;
    use organza_windows::{App, FrameInfo, WindowIcon, WindowOptions, run};

    const MINIMIZE: &str =
        r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M5 12H19"/></svg>"#;
    const MAXIMIZE: &str =
        r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M6 6H18V18H6Z"/></svg>"#;
    const RESTORE: &str = r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M5 9H15V19H5ZM9 9V5H19V15H15"/></svg>"#;

    /// What the page shows of its window, and the last of it that was shown.
    struct Chrome {
        status: Slot,
        /// The picture of the maximize button while the window has its own size, and while it is maximized.
        states: [Slot; 2],
        shown: Option<(bool, f32, f32, f32)>,
    }

    impl App for Chrome {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            let (maximized, zoom, size) = (ui.window_maximized(), ui.zoom(), ui.viewport());
            let now = Some((maximized, zoom, size.w, size.h));
            if self.shown == now {
                return;
            }
            self.shown = now;
            let state = if maximized { "maximized" } else { "its own size" };
            let line = format!("Window: {state}. Zoom: {zoom}. Page: {:.0} by {:.0}.", size.w, size.h);
            if let Some(id) = self.status.get() {
                ui.set_text(id, &line);
            }
            for (slot, shows) in self.states.iter().zip([!maximized, maximized]) {
                if let Some(id) = slot.get() {
                    ui.set_opacity(id, if shows { 1. } else { 0. });
                }
            }
        }

        fn closing(&mut self, _: &mut Ui) {
            println!("closing");
        }
    }

    /// A square of 64 by 64 in the accent colour, clear at its corners.
    fn window_icon() -> Option<WindowIcon> {
        let pixel = |i: i32| {
            let (x, y) = (i % 64 - 32, i / 64 - 32);
            if x * x + y * y < 31 * 31 { [0x25, 0x63, 0xeb, 0xff] } else { [0; 4] }
        };
        WindowIcon::new(64, 64, (0..64 * 64).flat_map(pixel).collect())
    }

    fn add_icon(ui: &mut Ui, svg: &str) -> IconId {
        ui.add_icon(Icon::from_svg(svg).expect("a valid icon"))
    }

    /// A button of the title bar.
    fn caption(theme: &Theme, label: &str, run: impl FnMut(&mut Ui, NodeId) + 'static) -> El {
        let (hover, pressed) = (theme.hover, theme.pressed);
        div().w(44.).h_full().hover_bg(hover).active_bg(pressed).access_label(label).on_click(run)
    }

    fn centred(id: IconId, theme: &Theme) -> El {
        icon(id).size(16.).absolute().left(14.).top(10.).text_color(theme.text)
    }

    fn build(ui: &mut Ui, theme: &Theme, family: Option<String>) -> Chrome {
        let chrome = Chrome { status: Slot::default(), states: Default::default(), shown: None };
        let [own, full] = &chrome.states;
        let [minimize, maximize, restore, close] =
            [MINIMIZE, MAXIMIZE, RESTORE, icons::CLOSE].map(|svg| add_icon(ui, svg));
        let bar = div()
            .window_drag()
            .w_full()
            .h(36.)
            .flex_shrink_0()
            .bg(theme.surface)
            .flex_row()
            .items_center()
            .child(text("Chrome").px(12.).flex_1().text_color(theme.text))
            .child(caption(theme, "Minimize", |ui, _| ui.minimize_window()).child(centred(minimize, theme)))
            .child(
                caption(theme, "Maximize", |ui, _| ui.toggle_maximize_window())
                    .child(centred(maximize, theme).slot(own))
                    .child(centred(restore, theme).slot(full)),
            )
            .child(
                caption(theme, "Close", |ui, _| ui.close_window()).hover_bg(rgb(0xe81123)).child(centred(close, theme)),
            );
        let zooms = [0.875, 1., 1.25]
            .map(|zoom: f32| theme.button(&format!("{} %", zoom * 100.)).on_click(move |ui, _| ui.set_zoom(zoom)));
        let body = div()
            .flex_1()
            .min_h(0.)
            .overflow_y_scroll()
            .p(20.)
            .flex_col()
            .gap(12.)
            .child(text("").slot(&chrome.status).text_color(theme.text))
            .child(div().flex_row().gap(8.).children(zooms))
            .child(theme.text_field("Type here").w(220.))
            .child(text("Latin, Кириллица, 中文字体, \u{1F600}").text_size(20.).text_color(theme.text));
        let page = div().size_full().flex_col().bg(theme.background).border(1.).border_color(theme.border);
        let page = match family {
            Some(family) => page.font_family(&family),
            None => page,
        };
        ui.append(ui.root(), page.child(bar).child(body));
        chrome
    }

    let mut fonts = Vec::new();
    let mut family = None;
    let mut maximized = false;
    for arg in std::env::args().skip(1) {
        if arg == "maximized" {
            maximized = true;
        } else {
            let name = std::path::Path::new(&arg).file_stem().and_then(|stem| stem.to_str());
            family = name.and_then(|name| name.split('-').next()).map(String::from);
            fonts.push(Cow::Owned(std::fs::read(&arg)?));
        }
    }
    let theme = Theme::light();
    let options = WindowOptions {
        title: "Chrome".into(),
        width: 560.,
        height: 320.,
        clear: theme.background,
        decorations: false,
        min_size: Some((420., 240.)),
        icon: window_icon(),
        maximized,
        fonts,
        ..Default::default()
    };
    run(options, move |ui| Box::new(build(ui, &theme, family)))
}

#[cfg(not(windows))]
fn main() {}
