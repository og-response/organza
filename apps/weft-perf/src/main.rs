//! The Weft showcase and its benchmark, a rebuild of `gpui_perf`'s.
//!
//! `weft-perf` opens the showcase; `weft-perf --auto` runs every scenario
//! and prints the report; `--only <scenario>` and `--frames <n>` narrow it.

mod auto;
mod clock;
mod metrics;
mod showcase;
mod theme;

#[cfg(target_os = "macos")]
fn main() {
    use weft::Ui;
    use weft_macos::{App, FrameInfo, WindowOptions};

    if std::env::args().any(|a| a == clock::HOLD_CLOCK_FLAG) {
        clock::hold();
    }
    let auto = std::env::args().any(|a| a == "--auto");
    if auto && std::env::args().any(|a| a == "--list") {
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
                && !run.step(&mut self.showcase, ui) {
                    std::process::exit(0);
                }
            self.showcase.frame(ui, self.auto.is_some());
        }

        fn key(&mut self, ui: &mut Ui, key: &str) {
            self.showcase.key(ui, key);
        }
    }

    let fps_flag = std::env::args().skip_while(|a| a != "--fps").nth(1).and_then(|f| f.parse::<f32>().ok());
    // gpui_perf measures at 60 frames a second; so does --auto, unless --fps says otherwise.
    let max_fps = fps_flag.or(auto.then_some(60.));
    let dark = weft_macos::dark_appearance();
    let theme = if dark { theme::Theme::dark() } else { theme::Theme::light() };
    let clear = theme.background;
    weft_macos::run(
        WindowOptions { title: "Weft showcase".into(), width: 1280., height: 820., clear, max_fps },
        move |ui| {
            let showcase = showcase::Showcase::new(ui, theme);
            Box::new(Perf { showcase, auto: auto.then(auto::AutoRun::new) })
        },
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("weft-perf runs on macOS for now");
}
