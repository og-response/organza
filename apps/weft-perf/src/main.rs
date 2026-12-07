//! The Weft showcase and its benchmark, a rebuild of `gpui_perf`'s.
//!
//! `weft-perf` opens the showcase; `weft-perf --auto` runs every scenario
//! and prints the report; `--only <scenario>` and `--frames <n>` narrow it.
//! `--demo` scrolls the sidebar, a page, the table and the list in turn.
//!
//! `weft-perf --gallery` opens a landing page drawn by Weft. With `--shoot
//! PATH` it writes a PNG instead (`--light` or `--dark`, `--hover TARGET`,
//! `--scale S`); with `--auto` it measures the page (`--frames N`); `--plain`
//! draws it with flat colours and no transitions.
//!
//! `weft-perf --headless --auto` runs the scenarios with no window, through
//! the wgpu renderer; it is the only mode on Windows and Linux. `--json PATH`
//! also writes the report as JSON.
//!
//! `weft-perf --bench-icons` times the icon rasterizer against Core Graphics.
//!
//! `weft-perf --shoot PATH` writes a PNG of the showcase and exits, with no
//! window. `--page NAME` picks a page by name, ignoring case (exit 2 if none
//! matches); `--light` or `--dark` set the theme, else the system's is used;
//! `--stream` starts the trading workspace's quote stream; `--scale S`
//! (default 2) sets the pixel scale; `--frames N` (default 30) sets the
//! frames run before the capture.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

mod auto;
mod clock;
#[cfg(target_os = "macos")]
mod gallery;
mod headless;
#[cfg(target_os = "macos")]
mod icon_bench;
mod metrics;
mod showcase;
mod theme;
mod workspace;

fn flag_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn has_flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

/// `--light` or `--dark`, else the system's appearance.
#[cfg(target_os = "macos")]
fn dark_flag() -> bool {
    if has_flag("--light") {
        false
    } else if has_flag("--dark") {
        true
    } else {
        weft_macos::dark_appearance()
    }
}

#[cfg(target_os = "macos")]
fn scale_flag() -> f64 {
    flag_value("--scale").and_then(|s| s.parse::<f64>().ok()).unwrap_or(2.)
}

#[cfg(target_os = "macos")]
fn window(title: &str, clear: weft::Color) -> weft_macos::WindowOptions {
    weft_macos::WindowOptions { title: title.into(), clear, ..Default::default() }
}

/// Exits with 1 when the snapshot could not be written.
#[cfg(target_os = "macos")]
fn written(path: &str, result: std::io::Result<()>) {
    if let Err(error) = result {
        eprintln!("weft-perf: could not write {path}: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "macos")]
fn main() {
    use weft::{Key, Ui};
    use weft_macos::{App, FrameInfo, WindowOptions};

    let began = std::time::Instant::now();
    if has_flag(clock::HOLD_CLOCK_FLAG) {
        clock::hold();
    }
    if has_flag("--headless") {
        if has_flag("--list") {
            auto::list();
        } else {
            headless::run(began);
        }
        return;
    }
    if has_flag("--gallery") {
        gallery::run();
        return;
    }
    if has_flag("--bench-icons") {
        icon_bench::run();
        return;
    }
    let auto = has_flag("--auto");
    let demo = has_flag("--demo");
    if auto && has_flag("--list") {
        auto::list();
        return;
    }

    struct Perf {
        showcase: showcase::Showcase,
        auto: Option<auto::AutoRun>,
    }

    impl App for Perf {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            if let Some(run) = &mut self.auto
                && !run.step(&mut self.showcase, ui)
            {
                std::process::exit(0);
            }
            self.showcase.frame(ui);
        }

        fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
            self.showcase.key(ui, &key.name)
        }
    }

    if let Some(path) = flag_value("--shoot") {
        let page = flag_value("--page").map(|name| {
            showcase::page_named(&name).unwrap_or_else(|| {
                eprintln!("weft-perf: no page named \"{name}\"");
                std::process::exit(2)
            })
        });
        let theme = if dark_flag() { theme::Theme::dark() } else { theme::Theme::light() };
        let clear = theme.background;
        let frames = flag_value("--frames").and_then(|f| f.parse::<u64>().ok()).unwrap_or(30);
        let stream = has_flag("--stream");
        let result = weft_macos::snapshot(
            &window("Weft showcase", clear),
            scale_flag(),
            frames,
            std::path::Path::new(&path),
            move |ui| {
                let mut showcase = showcase::Showcase::new(ui, theme);
                if let Some(page) = page {
                    showcase.select(ui, page);
                }
                if stream {
                    showcase.set_streaming(ui, true);
                }
                Box::new(Perf { showcase, auto: None })
            },
        );
        written(&path, result);
        return;
    }

    // Like gpui_perf, --auto runs at the display's rate unless --fps caps it.
    let max_fps = flag_value("--fps").and_then(|f| f.parse::<f32>().ok());
    let theme = if weft_macos::dark_appearance() { theme::Theme::dark() } else { theme::Theme::light() };
    let clear = theme.background;
    weft_macos::run(WindowOptions { max_fps, ..window("Weft showcase", clear) }, move |ui| {
        let mut showcase = showcase::Showcase::new(ui, theme);
        if demo {
            showcase.start_demo();
        }
        Box::new(Perf { showcase, auto: auto.then(auto::AutoRun::new) })
    });
}

/// Windows and Linux: the scenarios with no window, as `--headless --auto`.
#[cfg(not(target_os = "macos"))]
fn main() {
    let began = std::time::Instant::now();
    if has_flag(clock::HOLD_CLOCK_FLAG) {
        clock::hold();
    }
    if has_flag("--list") {
        auto::list();
    } else if has_flag("--auto") {
        headless::run(began);
    } else {
        eprintln!("weft-perf opens no window here yet: run it with --headless --auto (or --list)");
        std::process::exit(2);
    }
}
