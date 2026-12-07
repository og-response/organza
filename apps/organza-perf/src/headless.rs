//! `--headless --auto`: the same scenarios with no window, on Windows, Linux
//! and macOS, through `organza-desktop`'s wgpu renderer. Frames are paced at
//! 60 Hz of real time, so the showcase's timers fire as they would in a
//! window, and each frame lays out, shapes and encodes its instances. Left
//! out: GPU commands, atlas upload, present and the compositor. The GPU
//! device is made, so its memory is in the numbers.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Key, Ui, WindowOptions};

use crate::auto::{AutoRun, Start};
use crate::{metrics, showcase, theme};

struct Perf {
    showcase: showcase::Showcase,
    auto: AutoRun,
    done: Rc<Cell<bool>>,
    start: Rc<Cell<Option<Start>>>,
}

impl App for Perf {
    fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
        if self.done.get() {
            return;
        }
        if let Some(start) = self.start.take() {
            self.auto.set_start(start);
        }
        if !self.auto.step(&mut self.showcase, ui) {
            self.done.set(true);
            return;
        }
        self.showcase.frame(ui);
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        self.showcase.key(ui, &key.name)
    }
}

pub fn run(began: Instant) {
    let theme = if crate::has_flag("--dark") { theme::Theme::dark() } else { theme::Theme::light() };
    let scale = crate::flag_value("--scale").and_then(|s| s.parse::<f64>().ok()).unwrap_or(2.);
    let options = WindowOptions { title: "Organza showcase".into(), clear: theme.background, ..Default::default() };
    let done = Rc::new(Cell::new(false));
    let start = Rc::new(Cell::new(None));
    let (done_in, start_in) = (done.clone(), start.clone());
    let app = organza_desktop::Headless::new(&options, scale, move |ui| {
        let showcase = showcase::Showcase::new(ui, theme);
        Box::new(Perf { showcase, auto: AutoRun::new(), done: done_in, start: start_in })
    });
    let mut app = app.unwrap_or_else(|error| {
        eprintln!("organza-perf: could not start: {error}");
        std::process::exit(1)
    });
    let built = began.elapsed();

    // The first frame, before the run's own frames: its cost is the start's.
    let first = Instant::now();
    app.ui().request_frame();
    app.frame();
    start.set(Some(Start {
        build_ms: built.as_secs_f64() * 1e3,
        first_frame_ms: first.elapsed().as_secs_f64() * 1e3,
        memory: metrics::memory_footprint(),
    }));

    let period = Duration::from_secs_f64(1. / 60.);
    let mut next = Instant::now();
    while !done.get() {
        app.frame();
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}
