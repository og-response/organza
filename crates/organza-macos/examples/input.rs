//! Text inputs in their states on one page, written to a PNG:
//! `cargo run -p organza-macos --example input -- PATH.png`. An empty input with
//! a placeholder, a selected word, a single line scrolled to its end, a
//! wrapped box with a selection over two lines, marked text with its
//! underline, and a plain input without the focus. Only one input has the
//! focus at a time, and losing it ends a composition, so the marked input is
//! focused last and keeps it, and the caret is shown only there.

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza::{Color, EditCommand, El, Motion, Slot, div, rgb, text, text_input};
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

    fn captioned(node: El, label: &str) -> El {
        div().flex_col().gap(6.).child(text(label).text_sm().text_color(rgb(0x475569))).child(node)
    }

    fn moves(ui: &mut organza::Ui, steps: &[(Motion, bool)]) {
        for &(motion, extend) in steps {
            ui.edit(EditCommand::Move(motion, extend));
        }
    }

    let path = PathBuf::from(std::env::args().nth(1).expect("usage: input PATH.png"));
    let options = WindowOptions {
        title: "Inputs".into(),
        width: 400.,
        height: 640.,
        clear: Color::WHITE,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
        let (empty, short, word, long, boxed, marked) =
            (Slot::default(), Slot::default(), Slot::default(), Slot::default(), Slot::default(), Slot::default());
        let items = [
            captioned(field(text_input("").placeholder("Name")).slot(&empty), "Empty, with a placeholder"),
            captioned(field(text_input("Hello brave world")).slot(&word), "Selected word"),
            captioned(
                field(text_input("The quick brown fox jumps over the lazy dog, again and again and again")).slot(&long),
                "Scrolled to the caret at the end",
            ),
            captioned(
                field(
                    text_input("The first line wraps onto a second line and a third one.\nA short line.").multiline(),
                )
                .slot(&boxed),
                "Wrapped, with a selection over two lines",
            ),
            captioned(field(text_input("")).slot(&marked), "Marked text, underlined"),
            captioned(field(text_input("Ada")).slot(&short), "Not focused, so no caret"),
        ];
        ui.append(ui.root(), div().size_full().bg(rgb(0xf8fafc)).p(20.).flex_col().gap(18.).children(items));
        let id = |slot: &Slot| slot.get().expect("mounted");

        ui.focus(id(&word));
        moves(
            ui,
            &[
                (Motion::Start, false),
                (Motion::Right, false),
                (Motion::Right, false),
                (Motion::Right, false),
                (Motion::Right, false),
                (Motion::Right, false),
                (Motion::Right, false),
            ],
        );
        moves(ui, &[(Motion::WordRight, true)]);

        ui.focus(id(&long));
        moves(ui, &[(Motion::End, false)]);

        ui.focus(id(&boxed));
        moves(ui, &[(Motion::Start, false)]);
        moves(ui, &[(Motion::Right, false); 30]);
        moves(ui, &[(Motion::Right, true); 25]);

        ui.focus(id(&marked));
        ui.edit(EditCommand::Mark { text: "nihao".into(), selected: 5..5 });
        Box::new(())
    })
    .expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
