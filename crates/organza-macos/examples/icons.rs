//! Every icon in `organza::icons::ALL` at 16, 24 and 48 logical pixels, in three
//! colours, on a light and a dark background, written to a PNG:
//! `cargo run -p organza-macos --example icons -- PATH.png`.

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza::{Color, El, Icon, IconId, Ui, div, icon, rgb, text};
    use organza_macos::WindowOptions;

    const SIZES: [f32; 3] = [16., 24., 48.];

    /// Colours of one background: the label's and the three icon tints.
    struct Theme {
        background: Color,
        label: Color,
        inks: [Color; 3],
    }

    fn row(name: &str, id: IconId, theme: &Theme) -> El {
        let mut row = div().flex().items_center().gap(28.).child(text(name).text_sm().text_color(theme.label).w(120.));
        for ink in theme.inks {
            let sizes = SIZES.map(|s| icon(id).w(s).h(s).text_color(ink));
            row = row.child(div().flex().items_center().gap(12.).children(sizes));
        }
        row
    }

    fn panel(icons: &[(&str, IconId)], theme: &Theme) -> El {
        let rows = icons.iter().map(|(name, id)| row(name, *id, theme));
        div().flex_col().gap(14.).p(20.).rounded(12.).bg(theme.background).children(rows)
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: icons PATH.png"));
    let options = WindowOptions {
        title: "Icons".into(),
        width: 1260.,
        height: 1340.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui: &mut Ui| {
        let icons: Vec<(&str, IconId)> = organza::icons::ALL
            .iter()
            .map(|(name, svg)| (*name, ui.add_icon(Icon::from_svg(svg).expect("the set reads"))))
            .collect();
        let light = Theme {
            background: rgb(0xf8fafc),
            label: rgb(0x475569),
            inks: [rgb(0x0f172a), rgb(0x2563eb), rgb(0xdc2626)],
        };
        let dark = Theme {
            background: rgb(0x0f172a),
            label: rgb(0x94a3b8),
            inks: [rgb(0xe2e8f0), rgb(0x60a5fa), rgb(0xf87171)],
        };
        let page = div()
            .size_full()
            .bg(rgb(0xffffff))
            .p(24.)
            .flex()
            .gap(24.)
            .children([panel(&icons, &light), panel(&icons, &dark)]);
        ui.append(ui.root(), page);
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
