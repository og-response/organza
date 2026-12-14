//! A Markdown answer with a part of it selected, written to a PNG without a window:
//! `cargo run -p organza-macos --example markdown -- PATH.png [dark]`.

#[cfg(target_os = "macos")]
const ANSWER: &str = "## What changed\n\nThe function `load` **does not fail** any more when there is no file, and returns an \
*empty* list. More in the [documentation](https://doc.rust-lang.org).\n\n1. Check the path\n2. Read the file\n   - \
at once, if it is small\n   - in parts, if it is large\n3. Return the lines\n\n```rust\n/// Reads the lines of a \
file.\nfn load(path: &Path) -> Vec<String> {\n    let Ok(text) = std::fs::read_to_string(path) else {\n        return \
Vec::new(); // no file\n    };\n    text.lines().map(String::from).take(100).collect()\n}\n```\n\n> Calls that exist \
need no change.\n\n| Case | Before | Now |\n|:--|:--|--:|\n| No file | error | 0 lines |\n| Empty file | 0 lines | 0 \
lines |\n\n```diff\n- let text = read(path)?;\n+ let text = read(path).unwrap_or_default();\n```\n";

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Event, Point, div};
    use organza_macos::{Headless, WindowOptions};
    use organza_markdown::{MarkdownStyle, MarkdownView};
    use organza_widgets::Theme;
    use std::path::PathBuf;

    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().expect("usage: markdown PATH.png [dark]"));
    let theme = if args.next().as_deref() == Some("dark") { Theme::dark() } else { Theme::light() };
    let options = WindowOptions { width: 680., height: 800., clear: theme.background, ..Default::default() };
    let mut app = Headless::new(&options, 2., |ui| {
        let mut view = MarkdownView::new(MarkdownStyle::new(&theme));
        ui.append(ui.root(), div().size_full().p(28.).child(view.build(ANSWER)));
        Box::new(())
    })
    .expect("a Metal device");
    app.frame();
    app.ui().dispatch(Event::MouseDown { pos: Point { x: 120., y: 85. } });
    app.ui().dispatch(Event::MouseMove { pos: Point { x: 330., y: 290. } });
    app.ui().dispatch(Event::MouseUp { pos: Point { x: 330., y: 290. } });
    app.frame();
    app.save(&path).expect("write the PNG");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
