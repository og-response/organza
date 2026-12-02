//! `--auto`: every scenario measured over a fixed number of frames, then a
//! report in `gpui_perf`'s format. The scenarios, their order, the warm-up,
//! the frame count and the way CPU time is taken are `gpui_perf`'s.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::io::Write;
use std::time::Duration;

use weft::Ui;

use crate::clock::ClockHold;
use crate::metrics::{Cost, Sample, main_thread_cpu_time, main_thread_instructions};
use crate::workspace::QUOTES_PER_TICK;
use crate::showcase::{BUTTON_PAGE, Scroll, Showcase, list_page, table_page, workspace_page};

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

fn flag(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|arg| arg == name).and_then(|ix| args.get(ix + 1)).cloned()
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
}

impl AutoRun {
    pub fn new() -> Self {
        let only = flag("--only").map(|only| only.to_lowercase());
        let runs: Vec<Scenario> = SCENARIOS
            .into_iter()
            .filter(|s| only.as_deref().is_none_or(|only| format!("{s:?}").to_lowercase() == only))
            .collect();
        if runs.is_empty() {
            eprintln!("no scenario matches; `--auto --list` prints them");
        }
        AutoRun {
            runs,
            measured_frames: flag("--frames").and_then(|f| f.parse().ok()).unwrap_or(240),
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
        }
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
            let percentile =
                |p: f64| frame_cpu.get(((frame_cpu.len() as f64 - 1.) * p).round() as usize).copied().unwrap_or(0.);
            let mut frame_instructions = std::mem::take(&mut self.frame_instructions);
            frame_instructions.sort_unstable();
            let n = self.drawn.max(1) as f64;
            self.results.push(Result {
                scenario,
                cost,
                p50: percentile(0.5),
                p95: percentile(0.95),
                p99: percentile(0.99),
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
                "weft",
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
             memory: the process's footprint at the end. nodes: live nodes at the end. laid out: nodes \
             Taffy laid out per frame. encoded: instances encoded per frame (the rest are reused)."
        );
        if clock_held {
            let _ = writeln!(out, "Measured with a helper process holding the CPU's clock up; --no-hold-clock measures without it.");
        }
        let _ = out.flush();
    }
}
