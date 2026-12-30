//! `--auto`: every scenario measured over a fixed number of frames, then a
//! report in `gpui_perf`'s format. The scenarios, their order, the warm-up,
//! the frame count and the way CPU time is taken are `gpui_perf`'s.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::io::Write;
use std::time::Duration;

use organza::Ui;

use crate::clock::ClockHold;
use crate::metrics::{Cost, Sample, main_thread_cpu_time, main_thread_instructions, percentile};
use crate::showcase::{BUTTON_PAGE, Scroll, Showcase, list_page, table_page, workspace_page};
use crate::workspace::QUOTES_PER_TICK;

#[derive(Clone, Copy, Debug)]
pub enum Scenario {
    Spinner,
    ScrollSidebar,
    ScrollPage,
    ScrollTable,
    RefreshTable,
    ScrollList,
    WorkspaceQuotes,
    WorkspaceScroll,
    WorkspaceHover,
}

impl Scenario {
    fn description(self) -> &'static str {
        match self {
            Scenario::Spinner => "idle: nothing scrolls; a spinner in the toolbar animates",
            Scenario::ScrollSidebar => "scrolling the sidebar",
            Scenario::ScrollPage => "scrolling a page of components",
            Scenario::ScrollTable => "scrolling the data table",
            Scenario::RefreshTable => "refreshing the data table's rows every 33 ms",
            Scenario::ScrollList => "scrolling a list of messages",
            Scenario::WorkspaceQuotes => "workspace: quotes streaming, 16 every 16 ms, to every panel",
            Scenario::WorkspaceScroll => "workspace: scrolling the watchlist, with 8 quotes every 16 ms",
            Scenario::WorkspaceHover => "workspace: hovering rows of the watchlist, with 8 quotes every 16 ms",
        }
    }

    fn is_workspace(self) -> bool {
        matches!(self, Scenario::WorkspaceQuotes | Scenario::WorkspaceScroll | Scenario::WorkspaceHover)
    }
}

const SCENARIOS: [Scenario; 9] = [
    Scenario::Spinner,
    Scenario::ScrollSidebar,
    Scenario::ScrollPage,
    Scenario::ScrollTable,
    Scenario::RefreshTable,
    Scenario::ScrollList,
    Scenario::WorkspaceQuotes,
    Scenario::WorkspaceScroll,
    Scenario::WorkspaceHover,
];

const WARMUP_FRAMES: usize = 30;

pub fn list() {
    for scenario in SCENARIOS {
        println!("{:<16} {}", format!("{scenario:?}"), scenario.description());
    }
}

struct Result {
    scenario: Scenario,
    cost: Cost,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
    instructions_p50: Option<f64>,
    laid_out: f64,
    encoded: f64,
    nodes: usize,
}

pub struct AutoRun {
    runs: Vec<Scenario>,
    measured_frames: usize,
    index: usize,
    configured: bool,
    /// The frame number at the last tick: stats count once per frame drawn.
    last_drawn: u64,
    drawn: u64,
    frame: usize,
    started: Option<Sample>,
    frame_cpu: Vec<f64>,
    last_cpu: Option<Duration>,
    frame_instructions: Vec<u64>,
    last_instructions: Option<u64>,
    laid_out: u64,
    encoded: u64,
    results: Vec<Result>,
    clock: ClockHold,
    start: Option<Start>,
}

/// What it took to start, measured by the headless run.
#[derive(Clone, Copy)]
pub struct Start {
    /// From `main` to an app with a GPU device and the showcase built.
    pub build_ms: f64,
    /// The first frame: layout, text and encoding of the first page.
    pub first_frame_ms: f64,
    /// The process's memory after the first frame, in bytes.
    pub memory: Option<u64>,
}

impl AutoRun {
    pub fn new() -> Self {
        let only = crate::flag_value("--only").map(|only| only.to_lowercase());
        let runs: Vec<Scenario> = SCENARIOS
            .into_iter()
            .filter(|s| only.as_deref().is_none_or(|only| format!("{s:?}").to_lowercase() == only))
            .collect();
        if runs.is_empty() {
            eprintln!("no scenario matches; `--auto --list` prints them");
        }
        AutoRun {
            runs,
            measured_frames: crate::flag_value("--frames").and_then(|f| f.parse().ok()).unwrap_or(240),
            index: 0,
            configured: false,
            last_drawn: 0,
            drawn: 0,
            frame: 0,
            started: None,
            frame_cpu: Vec::new(),
            last_cpu: None,
            frame_instructions: Vec::new(),
            last_instructions: None,
            laid_out: 0,
            encoded: 0,
            results: Vec::new(),
            clock: ClockHold::start(),
            start: None,
        }
    }

    /// The scenario that runs now and whether its warm-up is over, if any runs.
    pub fn measuring(&self) -> Option<(String, bool)> {
        self.runs.get(self.index).map(|s| (format!("{s:?}"), self.frame > WARMUP_FRAMES))
    }

    pub fn set_start(&mut self, start: Start) {
        self.start = Some(start);
    }

    /// Runs before each frame. Returns false once every scenario ran.
    pub fn step(&mut self, showcase: &mut Showcase, ui: &mut Ui) -> bool {
        let Some(&scenario) = self.runs.get(self.index) else {
            let held = self.clock.is_holding();
            self.clock.stop();
            self.report(held);
            return false;
        };
        if !self.configured {
            self.configured = true;
            configure(scenario, showcase, ui);
        }
        if matches!(scenario, Scenario::WorkspaceHover) {
            showcase.hover_watchlist(ui, self.frame);
        }

        // gpui_perf steps on every display tick, drawn or not, and samples
        // the CPU time between two ticks. So does this.
        ui.request_tick();
        let drawn = ui.frame_number() != self.last_drawn;
        self.last_drawn = ui.frame_number();
        let cpu = main_thread_cpu_time();
        let instructions = main_thread_instructions();
        let stats = ui.stats();
        if self.frame == WARMUP_FRAMES {
            self.started = Some(Sample::take(showcase.frames));
            self.frame_cpu.clear();
            self.frame_instructions.clear();
            self.laid_out = 0;
            self.encoded = 0;
            self.drawn = 0;
        } else if self.frame > WARMUP_FRAMES {
            if let Some(last) = self.last_cpu {
                self.frame_cpu.push((cpu - last).as_secs_f64() * 1e3);
            }
            if let Some((last, now)) = self.last_instructions.zip(instructions) {
                self.frame_instructions.push(now - last);
            }
            if drawn {
                self.laid_out += stats.nodes_laid_out as u64;
                self.encoded += stats.instances_encoded as u64;
                self.drawn += 1;
            }
        }
        self.last_cpu = Some(cpu);
        self.last_instructions = instructions;

        self.frame += 1;
        if self.frame > WARMUP_FRAMES + self.measured_frames {
            let cost = Cost::between(self.started.as_ref().unwrap(), &Sample::take(showcase.frames));
            let mut frame_cpu = std::mem::take(&mut self.frame_cpu);
            frame_cpu.sort_by(f64::total_cmp);
            let mut frame_instructions = std::mem::take(&mut self.frame_instructions);
            frame_instructions.sort_unstable();
            let n = self.drawn.max(1) as f64;
            self.results.push(Result {
                scenario,
                cost,
                p50: percentile(&frame_cpu, 0.5),
                p95: percentile(&frame_cpu, 0.95),
                p99: percentile(&frame_cpu, 0.99),
                max: frame_cpu.last().copied().unwrap_or(0.),
                instructions_p50: frame_instructions.get(frame_instructions.len() / 2).map(|&n| n as f64),
                laid_out: self.laid_out as f64 / n,
                encoded: self.encoded as f64 / n,
                nodes: ui.node_count(),
            });
            self.index += 1;
            self.frame = 0;
            self.configured = false;
            self.last_cpu = None;
            self.last_instructions = None;
        }
        true
    }

    fn report(&self, clock_held: bool) {
        if self.results.is_empty() {
            return;
        }
        let mut out = std::io::stdout().lock();
        let _ = writeln!(
            out,
            "\n{:<16} {:>9} {:>6} {:>9} {:>9} {:>9} {:>7} {:>7} {:>8} {:>9} {:>9} {:>7} {:>9} {:>9}",
            "scenario",
            "retention",
            "fps",
            "cpu p50",
            "cpu p95",
            "instr p50",
            "proc",
            "p-cores",
            "memory",
            "cpu p99",
            "cpu max",
            "nodes",
            "laid out",
            "encoded"
        );
        for r in &self.results {
            let c = &r.cost;
            let _ = writeln!(
                out,
                "{:<16} {:>9} {:>6.0} {:>7.2}ms {:>7.2}ms {:>9} {:>6.0}% {:>7} {:>8} {:>7.2}ms {:>7.2}ms {:>7} {:>9.1} {:>9.0}",
                format!("{:?}", r.scenario),
                "organza",
                c.fps,
                r.p50,
                r.p95,
                r.instructions_p50.map_or("-".to_string(), |n| format!("{:.1}M", n / 1e6)),
                c.process_cpu_percent,
                c.performance_core_percent.map_or("-".to_string(), |p| format!("{p:.0}%")),
                c.memory_mib.map_or("-".to_string(), |m| format!("{m:.0}MB")),
                r.p99,
                r.max,
                r.nodes,
                r.laid_out,
                r.encoded,
            );
        }
        let _ = writeln!(
            out,
            "\ncpu p50/p95/p99/max: main thread CPU per frame. instr p50: main thread instructions per frame. \
             proc: the whole process. p-cores: the share of the process's CPU time on performance cores. \
             memory: the process's footprint (macOS), resident set (Linux) or working set (Windows) at the end. nodes: live nodes at the end. laid out: nodes \
             laid out per frame. encoded: instances encoded per frame (the rest are reused)."
        );
        if clock_held {
            let _ = writeln!(
                out,
                "Measured with a helper process holding the CPU's clock up; --no-hold-clock measures without it."
            );
        }
        let mib =
            |bytes: Option<u64>| bytes.map_or("-".to_string(), |b| format!("{:.1} MiB", b as f64 / (1024. * 1024.)));
        if let Some(start) = &self.start {
            let _ = writeln!(
                out,
                "\nstart: {:.0} ms to a GPU device and the built showcase, then {:.1} ms for the first frame; memory after it {}",
                start.build_ms,
                start.first_frame_ms,
                mib(start.memory)
            );
        }
        let _ = writeln!(out, "peak memory: {}", mib(crate::metrics::peak_memory()));
        let _ = out.flush();
        if let Some(path) = crate::flag_value("--json")
            && let Err(error) = std::fs::write(&path, self.json())
        {
            eprintln!("organza-perf: could not write {path}: {error}");
            std::process::exit(1);
        }
    }

    /// The report as JSON, for CI to keep and compare. Hand-written, so that
    /// the benchmark needs no serializer.
    fn json(&self) -> String {
        let num = |v: f64| if v.is_finite() { format!("{v:.4}") } else { "null".into() };
        let opt = |v: Option<f64>| v.map_or("null".to_string(), num);
        let bytes = |v: Option<u64>| v.map_or("null".to_string(), |b| b.to_string());
        let mut scenarios = Vec::new();
        for r in &self.results {
            let c = &r.cost;
            scenarios.push(format!(
                "    {{\"scenario\": \"{:?}\", \"fps\": {}, \"cpu_ms_p50\": {}, \"cpu_ms_p95\": {}, \"cpu_ms_p99\": {}, \"cpu_ms_max\": {},                  \"instructions_p50\": {}, \"process_cpu_percent\": {}, \"memory_mib\": {}, \"nodes\": {}, \"laid_out\": {}, \"encoded\": {}}}",
                r.scenario,
                num(c.fps),
                num(r.p50),
                num(r.p95),
                num(r.p99),
                num(r.max),
                opt(r.instructions_p50),
                num(c.process_cpu_percent),
                opt(c.memory_mib),
                r.nodes,
                num(r.laid_out),
                num(r.encoded),
            ));
        }
        let start = self.start.map_or("null".to_string(), |s| {
            format!(
                "{{\"build_ms\": {}, \"first_frame_ms\": {}, \"memory_bytes\": {}}}",
                num(s.build_ms),
                num(s.first_frame_ms),
                bytes(s.memory)
            )
        });
        format!(
            "{{\n  \"os\": \"{}\",\n  \"arch\": \"{}\",\n  \"mode\": \"{}\",\n  \"frames\": {},\n  \"start\": {},\n  \"peak_memory_bytes\": {},\n  \"scenarios\": [\n{}\n  ]\n}}\n",
            std::env::consts::OS,
            std::env::consts::ARCH,
            if self.start.is_some() { "headless" } else { "window" },
            self.measured_frames,
            start,
            bytes(crate::metrics::peak_memory()),
            scenarios.join(",\n")
        )
    }
}

/// Shows the page of a scenario and starts what moves in it.
fn configure(scenario: Scenario, showcase: &mut Showcase, ui: &mut Ui) {
    let (page, scroll) = match scenario {
        Scenario::Spinner => (BUTTON_PAGE, Scroll::Off),
        Scenario::ScrollSidebar => (BUTTON_PAGE, Scroll::Sidebar),
        Scenario::ScrollPage => (BUTTON_PAGE, Scroll::Page),
        Scenario::ScrollTable => (table_page(), Scroll::Table),
        Scenario::ScrollList => (list_page(), Scroll::List),
        Scenario::RefreshTable => (table_page(), Scroll::Off),
        Scenario::WorkspaceQuotes | Scenario::WorkspaceHover => (workspace_page(), Scroll::Off),
        Scenario::WorkspaceScroll => (workspace_page(), Scroll::Watchlist),
    };
    showcase.set_scroll(ui, scroll);
    showcase.set_spinning(ui, matches!(scenario, Scenario::Spinner));
    showcase.set_refreshing(ui, matches!(scenario, Scenario::RefreshTable));
    showcase.set_streaming(ui, scenario.is_workspace());
    showcase.set_quotes_per_tick(match scenario {
        Scenario::WorkspaceScroll | Scenario::WorkspaceHover => QUOTES_PER_TICK / 2,
        _ => QUOTES_PER_TICK,
    });
    showcase.select(ui, page);
    ui.request_frame();
}

/// `--scene NAME`: one scenario held as an app would show it, with nothing of the benchmark's own in
/// its frames, for a program outside to measure.
pub struct Hold {
    scenario: Scenario,
    frame: usize,
}

impl Hold {
    /// The scenario that `--scene` names, if one does.
    pub fn from_args() -> Option<Hold> {
        let name = crate::flag_value("--scene")?.to_lowercase();
        let scenario = SCENARIOS.into_iter().find(|s| format!("{s:?}").to_lowercase() == name)?;
        Some(Hold { scenario, frame: 0 })
    }

    /// What the scene does before each frame.
    pub fn step(&mut self, showcase: &mut Showcase, ui: &mut Ui) {
        if self.frame == 0 {
            configure(self.scenario, showcase, ui);
        }
        if matches!(self.scenario, Scenario::WorkspaceHover) {
            showcase.hover_watchlist(ui, self.frame);
            ui.request_tick();
        }
        self.frame += 1;
    }
}
