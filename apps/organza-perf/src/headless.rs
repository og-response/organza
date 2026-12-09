//! `--headless --auto`: the same scenarios with no window, on Windows, Linux
//! and macOS, through `organza-desktop`'s wgpu renderer. Frames are paced at
//! 60 Hz of real time, so the showcase's timers fire as they would in a
//! window, and each frame lays out, shapes and encodes its instances. Left
//! out: GPU commands, atlas upload, present and the compositor. The GPU
//! device is made, so its memory is in the numbers.
//!
//! `--gpu` also draws each frame into a texture and times it to the GPU's
//! end. On macOS `--gpu --metal` draws with `organza-macos`'s Metal renderer
//! instead, and also prints the GPU's own time per frame: from the command
//! buffer's start to its end on the GPU.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Key, Ui, WindowOptions};

use crate::auto::{AutoRun, Start};
use crate::{metrics, showcase, theme};

struct Perf {
    showcase: showcase::Showcase,
    auto: AutoRun,
    measuring: Rc<Cell<Option<(&'static str, bool)>>>,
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
        self.measuring.set(self.auto.measuring().map(|(name, on)| (&*name.leak(), on)));
        self.showcase.frame(ui);
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        self.showcase.key(ui, &key.name)
    }
}

/// An app with no window: the wgpu one, or on macOS the Metal one.
trait Target {
    fn ui(&mut self) -> &mut Ui;
    fn frame(&mut self);
    /// Draws the frame and waits for the GPU. The GPU's own time in seconds
    /// when the renderer can tell it.
    fn draw(&mut self) -> Result<Option<f64>, String>;
}

impl Target for organza_desktop::Headless {
    fn ui(&mut self) -> &mut Ui {
        organza_desktop::Headless::ui(self)
    }
    fn frame(&mut self) {
        organza_desktop::Headless::frame(self)
    }
    fn draw(&mut self) -> Result<Option<f64>, String> {
        organza_desktop::Headless::draw(self).map(|()| None).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "macos")]
impl Target for organza_macos::Headless {
    fn ui(&mut self) -> &mut Ui {
        organza_macos::Headless::ui(self)
    }
    fn frame(&mut self) {
        organza_macos::Headless::frame(self)
    }
    fn draw(&mut self) -> Result<Option<f64>, String> {
        organza_macos::Headless::draw(self).map(Some).ok_or_else(|| "Metal gave no texture or command buffer".into())
    }
}

/// The p50 and p95 of `times`, which it sorts.
fn quantiles(times: &mut [f64]) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.95))
}

pub fn run(began: Instant) {
    let theme = if crate::has_flag("--dark") { theme::Theme::dark() } else { theme::Theme::light() };
    let scale = crate::flag_value("--scale").and_then(|s| s.parse::<f64>().ok()).unwrap_or(2.);
    let options = WindowOptions { title: "Organza showcase".into(), clear: theme.background, ..Default::default() };
    let done = Rc::new(Cell::new(false));
    let start = Rc::new(Cell::new(None));
    let measuring = Rc::new(Cell::new(None));
    let (done_in, start_in, measuring_in) = (done.clone(), start.clone(), measuring.clone());
    // --gpu: also draw each frame on the GPU, into a texture, and time it to
    // the GPU's end. On Mesa's software Vulkan that is the rasterizer's work.
    let gpu = crate::has_flag("--gpu");
    // Per scenario: wall times to the GPU's end, and the GPU's own times, in ms.
    let mut gpu_times: Vec<(&'static str, Vec<f64>, Vec<f64>)> = Vec::new();
    let build = move |ui: &mut Ui| -> Box<dyn App> {
        let showcase = showcase::Showcase::new(ui, theme);
        Box::new(Perf { showcase, auto: AutoRun::new(), measuring: measuring_in, done: done_in, start: start_in })
    };
    #[cfg(target_os = "macos")]
    let app: std::io::Result<Box<dyn Target>> = if crate::has_flag("--metal") {
        organza_macos::Headless::new(&options, scale, build).map(|a| Box::new(a) as Box<dyn Target>)
    } else {
        organza_desktop::Headless::new(&options, scale, build).map(|a| Box::new(a) as Box<dyn Target>)
    };
    #[cfg(not(target_os = "macos"))]
    let app = organza_desktop::Headless::new(&options, scale, build).map(|a| Box::new(a) as Box<dyn Target>);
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
        if gpu && !done.get() {
            let began = Instant::now();
            let own = app.draw().unwrap_or_else(|error| {
                eprintln!("organza-perf: the GPU draw failed: {error}");
                std::process::exit(1)
            });
            let ms = began.elapsed().as_secs_f64() * 1e3;
            if let Some((name, true)) = measuring.get() {
                if gpu_times.last().is_none_or(|(last, _, _)| *last != name) {
                    gpu_times.push((name, Vec::new(), Vec::new()));
                }
                let (_, wall, gpu_own) = gpu_times.last_mut().expect("pushed above");
                wall.push(ms);
                gpu_own.extend(own.map(|s| s * 1e3));
            }
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
    if gpu {
        let own = gpu_times.iter().all(|(_, _, own)| !own.is_empty());
        if own {
            println!("\nGPU draw to the GPU's end, then the GPU's own time, ms per frame (p50 / p95):");
        } else {
            println!("\nGPU draw to the GPU's end, ms per frame (p50 / p95):");
        }
        for (name, mut wall, mut gpu_own) in gpu_times {
            let (p50, p95) = quantiles(&mut wall);
            if own {
                let (g50, g95) = quantiles(&mut gpu_own);
                println!("{name:<16} {p50:>7.2} {p95:>7.2}   {g50:>7.3} {g95:>7.3}");
            } else {
                println!("{name:<16} {p50:>7.2} {p95:>7.2}");
            }
        }
    }
}
