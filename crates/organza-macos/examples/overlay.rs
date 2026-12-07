//! A page of text rows with a modal dialog and a tooltip, written to a PNG:
//! `cargo run -p organza-macos --example overlay -- PATH.png`. The dialog has a
//! dimmed backdrop and a centred panel with a title and two buttons. The
//! tooltip is a small panel above one of the rows, and it is not modal.

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza::{Color, El, FONT_SEMIBOLD, Overlay, Slot, div, rgb, text};
    use organza_macos::WindowOptions;

    fn button(label: &str, primary: bool) -> El {
        let base = div().px(16.).py(8.).rounded(6.).text_size(16.);
        let styled = if primary {
            base.bg(rgb(0x2563eb)).text_color(rgb(0xffffff))
        } else {
            base.bg(rgb(0xe2e8f0)).text_color(rgb(0x0f172a))
        };
        styled.child(text(label))
    }

    fn row(i: usize, slot: Option<&Slot>) -> El {
        let bg = if i.is_multiple_of(2) { rgb(0xffffff) } else { rgb(0xf1f5f9) };
        let row = div()
            .w_full()
            .px(16.)
            .py(10.)
            .bg(bg)
            .text_size(16.)
            .text_color(rgb(0x0f172a))
            .child(text(format!("Row {}: the quick brown fox jumps over the lazy dog", i + 1)));
        match slot {
            Some(slot) => row.slot(slot),
            None => row,
        }
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: overlay PATH.png"));
    let options = WindowOptions {
        title: "Overlay".into(),
        width: 560.,
        height: 420.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
        let target = Slot::default();
        let rows: Vec<El> = (0..10).map(|i| row(i, (i == 4).then_some(&target))).collect();
        ui.append(ui.root(), div().size_full().bg(rgb(0xf8fafc)).p(24.).flex_col().gap(8.).children(rows));
        ui.prepare();
        let at = ui.bounds(target.get().expect("the row is mounted")).expect("the row is laid out");

        let panel = div()
            .w(360.)
            .p(24.)
            .flex_col()
            .gap(16.)
            .bg(rgb(0xffffff))
            .rounded(12.)
            .child(text("Delete this file?").text_size(20.).font_weight(FONT_SEMIBOLD).text_color(rgb(0x0f172a)))
            .child(text("This cannot be undone.").text_size(15.).text_color(rgb(0x475569)))
            .child(div().flex().gap(8.).justify_end().children([button("Cancel", false), button("Delete", true)]));
        let dialog =
            div().size_full().bg(Color::BLACK.opacity(0.4)).flex().items_center().justify_center().child(panel);
        ui.open_overlay(dialog, Overlay { modal: true, on_dismiss: None, ..Default::default() });

        let tip = div()
            .absolute()
            .left(at.x + 16.)
            .top(at.y - 34.)
            .px(10.)
            .py(6.)
            .rounded(6.)
            .bg(rgb(0x0f172a))
            .text_size(13.)
            .text_color(rgb(0xffffff))
            .child(text("Copy the row"));
        ui.open_overlay(tip, Overlay::default());
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
