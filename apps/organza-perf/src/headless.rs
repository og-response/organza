//! `--headless --auto`: the same scenarios with no window, on Windows, Linux
//! and macOS, through `organza-desktop`'s renderer. Frames are paced at
//! 60 Hz of real time, so the showcase's timers fire as they would in a
//! window, and each frame lays out, shapes and encodes its instances. Left
//! out: GPU commands, atlas upload, present and the compositor. The GPU
//! device is made, so its memory is in the numbers.
//!
//! `--gpu` also draws each frame into a texture and times it to the GPU's
//! end. On macOS it also prints the GPU's own time per frame: from the
//! command buffer's start to its end on the GPU.
//!
//! `--headless --scene NAME --seconds N` holds one scenario instead, at 120
//! turns a second and one pixel for a point, draws each changed frame into a
//! texture and prints how many it drew. It measures nothing itself: it is for
//! a program outside that compares it with another framework (`bench/blood`).

use std::cell::Cell;
use std::io;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Key, Ui, WindowOptions};
use organza_desktop::Headless;

use crate::auto::{AutoRun, Hold, Start};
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

/// Draws the frame and waits for the GPU. The GPU's own time in seconds when
/// the renderer can tell it.
fn draw(app: &mut Headless) -> io::Result<Option<f64>> {
    #[cfg(target_os = "macos")]
    return app.draw_timed().map(Some);
    #[cfg(not(target_os = "macos"))]
    app.draw().map(|()| None)
}

/// The p50 and p95 of `times`, which it sorts.
fn quantiles(times: &mut [f64]) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.95))
}

/// `--scene`: the scenario for `--seconds` (3 without it), after 60 turns to warm up.
fn hold(hold: Hold) -> io::Result<()> {
    struct Held {
        showcase: showcase::Showcase,
        hold: Hold,
    }
    impl App for Held {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            self.hold.step(&mut self.showcase, ui);
            self.showcase.frame(ui);
        }
    }
    const WARMUP: u32 = 60;
    let theme = theme::Theme::dark();
    let options = WindowOptions { title: "Organza showcase".into(), clear: theme.background, ..Default::default() };
    let mut app =
        Headless::new(&options, 1., move |ui| Box::new(Held { showcase: showcase::Showcase::new(ui, theme), hold }))?;
    let seconds = crate::flag_value("--seconds").and_then(|s| s.parse().ok()).unwrap_or(3.);
    let period = Duration::from_secs(1) / 120;
    let mut next = Instant::now();
    let (mut turns, mut drawn, mut from) = (0, 0, next);
    while turns <= WARMUP || from.elapsed().as_secs_f64() < seconds {
        next = (next + period).max(Instant::now());
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        turns += 1;
        drawn += u32::from(app.turn(Instant::now())?);
        if turns == WARMUP {
            (drawn, from) = (0, Instant::now());
        }
    }
    let took = from.elapsed().as_secs_f64();
    let fps = f64::from(drawn) / took;
    eprintln!("drawn {drawn} seconds {took:.3} fps {fps:.1} nodes {}", app.ui().node_count());
    Ok(())
}

pub fn run(began: Instant) {
    if crate::has_flag("--scene") {
        let Some(scene) = Hold::from_args() else {
            eprintln!("organza-perf: no such scene; `--auto --list` prints them");
            std::process::exit(2)
        };
        if let Err(error) = hold(scene) {
            eprintln!("organza-perf: {error}");
            std::process::exit(1)
        }
        return;
    }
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
    let mut app = Headless::new(&options, scale, build).unwrap_or_else(|error| {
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
            let own = draw(&mut app).unwrap_or_else(|error| {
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
