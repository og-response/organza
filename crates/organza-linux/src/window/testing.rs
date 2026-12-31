//! A page in a real window, for the tests of both systems.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{App, Files, FrameInfo, NodeId, Slot, Ui, WindowOptions, div, rgb, text_input};

use super::{Host, Live, Program, on_main, on_window};
use crate::sys::poll::Wait;

/// The colours of the page and of what is in it, as red, green and blue.
pub const PAGE: u32 = 0x20_40_60;
pub const BAR: u32 = 0xe0_60_20;
pub const BUTTON: u32 = 0x20_c0_40;

/// Places in the page of [`Stage`], in points.
pub const ON_THE_BAR: (f32, f32) = (100., 15.);
pub const ON_THE_BUTTON: (f32, f32) = (380., 15.);
pub const ON_THE_INPUT: (f32, f32) = (100., 50.);
pub const ON_THE_TARGET: (f32, f32) = (100., 95.);
pub const ON_THE_LIST: (f32, f32) = (100., 160.);
pub const ON_THE_FILES: (f32, f32) = (370., 280.);
pub const EMPTY: (f32, f32) = (300., 200.);

/// The files that are dragged out of the page, which gives one more that is gone.
pub const FILES_OUT: [&str; 2] = ["/tmp/a file", "/tmp/other"];

/// What is dragged within the page.
struct Own;

/// What the page was told.
#[derive(Default)]
pub struct Log {
    pub frames: u32,
    pub clicks: u32,
    pub dropped: Vec<PathBuf>,
    /// How often the page's own files were let go over the place that takes files, and how often they went out.
    pub came_back: u32,
    pub went_out: u32,
    /// Whether files are held over the place that takes them.
    pub is_waited_for: bool,
    pub closings: u32,
    /// Whether every frame asks for the next one.
    pub animates: bool,
}

type SharedLog = Rc<RefCell<Log>>;

struct Page(SharedLog);

impl App for Page {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        let mut log = self.0.borrow_mut();
        log.frames += 1;
        if log.animates {
            ui.request_frame();
        }
    }

    fn closing(&mut self, _: &mut Ui) {
        self.0.borrow_mut().closings += 1;
    }
}

/// A window with its page: a bar of 30 points that moves the window, with a button of 40 points at its right end,
/// then a text input, 40 high and 200 wide, a place of 50 that takes files, and a list of 100 that scrolls. In the last
/// corner is a place of 60 by 40 that files are dragged from.
pub struct Stage {
    live: Live,
    pub log: SharedLog,
    input: NodeId,
    list: NodeId,
}

/// The window of most tests.
pub fn options() -> WindowOptions {
    WindowOptions { title: "A page \u{44f}".into(), width: 400., height: 300., ..Default::default() }
}

impl Stage {
    pub fn new(host: Rc<dyn Host>, options: WindowOptions) -> Stage {
        let (log, input, list) = (SharedLog::default(), Slot::default(), Slot::default());
        let build = |ui: &mut Ui| {
            let (clicks, dropped, over) = (log.clone(), log.clone(), log.clone());
            let button = div().absolute().right(0.).top(0.).w(40.).h(30.).bg(rgb(BUTTON));
            let button = button.on_click(move |_, _| clicks.borrow_mut().clicks += 1);
            let target = div().w(200.).h(50.).on_drop_over(move |_, _, is| over.borrow_mut().is_waited_for = is);
            let target = target.on_drop(move |_, _, files: &Files, _| {
                dropped.borrow_mut().dropped.extend_from_slice(&files.0);
            });
            let (back, out) = (log.clone(), log.clone());
            let target = target.on_drop(move |_, _, _: &Own, _| back.borrow_mut().came_back += 1);
            let source = div().absolute().right(0.).bottom(0.).w(60.).h(40.).drag_value(Own);
            let source = source.on_drag_out(move |ui, _| {
                out.borrow_mut().went_out += 1;
                FILES_OUT.iter().for_each(|file| std::fs::write(file, "").expect("a file"));
                let files = FILES_OUT.into_iter().chain(["/tmp/a file that is gone"]);
                assert!(ui.drag_files_out(files.map(PathBuf::from).collect()));
            });
            let bar = div().w_full().h(30.).bg(rgb(BAR)).window_drag().child(button);
            let rows = div().w(200.).h(100.).overflow_y_scroll().slot(&list).child(div().w(200.).h(5000.));
            let page = div().size_full().flex_col().bg(rgb(PAGE)).child(bar);
            let page = page.child(text_input("").w(200.).h(40.).slot(&input)).child(target).child(rows).child(source);
            ui.append(ui.root(), page);
            Box::new(Page(log.clone())) as Box<dyn App>
        };
        let live = Live::new(host, options, build).expect("a page in the window");
        let (input, list) = (input.get().expect("an input"), list.get().expect("a list"));
        let mut stage = Stage { live, log, input, list };
        stage.run_until("the first frame", |stage| stage.log.borrow().frames > 0);
        stage
    }

    /// The page.
    pub fn ui(&mut self) -> &mut Ui {
        self.live.shell.ui()
    }

    /// Has every frame ask for the next one.
    pub fn animate(&mut self) {
        self.log.borrow_mut().animates = true;
        self.live.shell.request_frame();
    }

    /// One turn of the loop, with a sleep of up to `longest`.
    pub fn turn(&mut self, longest: Duration) {
        let rest = self.live.step().expect("a window that goes on");
        let soon = Instant::now() + longest;
        let until = match rest {
            Wait::Until(at) => Wait::Until(at.min(soon)),
            Wait::Forever => Wait::Until(soon),
            Wait::Not => Wait::Not,
        };
        self.live.host.wait(&[], until).expect("a system that goes on");
    }

    /// Runs the loop until `done`, for no more than ten seconds.
    #[track_caller]
    pub fn run_until(&mut self, what: &str, mut done: impl FnMut(&mut Stage) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < end, "it never happened: {what}");
            self.turn(Duration::from_millis(5));
        }
    }

    /// Runs the loop for a while.
    pub fn run_for(&mut self, span: Duration) {
        let end = Instant::now() + span;
        while Instant::now() < end {
            self.turn(Duration::from_millis(5));
        }
    }

    pub fn frames(&self) -> u32 {
        self.log.borrow().frames
    }

    pub fn clicks(&self) -> u32 {
        self.log.borrow().clicks
    }

    pub fn typed(&mut self) -> String {
        let input = self.input;
        self.ui().input_text(input).unwrap_or_default().to_string()
    }

    /// The text that the input method composes in the input.
    pub fn is_composing(&mut self) -> bool {
        self.live.is_composing()
    }

    pub fn scrolled(&mut self) -> f32 {
        let list = self.list;
        self.ui().scroll_y(list).unwrap_or_default()
    }

    /// The size of the page in points, and its scale.
    pub fn size(&mut self) -> (f32, f32) {
        let size = self.ui().viewport();
        (size.w, size.h)
    }

    /// Whether a value of the page is dragged, over it or outside of it.
    pub fn is_dragging(&mut self) -> bool {
        self.ui().dragged().is_some()
    }

    /// Whether files are held over the place that takes them.
    pub fn is_waited_for(&self) -> bool {
        self.log.borrow().is_waited_for
    }

    pub fn is_closed(&self) -> bool {
        self.live.closed
    }

    pub fn is_seen(&self) -> bool {
        self.live.seen
    }
}

/// Runs the windows of `program` until `done`, for no more than ten seconds.
#[track_caller]
fn run_until(program: &mut Program, what: &str, mut done: impl FnMut(&mut Program) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done(program) {
        assert!(Instant::now() < end, "it never happened: {what}");
        let rest = program.step().expect("windows that go on");
        program.sleep(rest.sooner(Wait::Until(Instant::now() + Duration::from_millis(5)))).expect("a system");
    }
}

/// A page opens another window. Both draw and are told something from another thread, what one copied the other
/// pastes, and the program goes on until both are closed.
pub fn two_windows_share_the_program() {
    let logs = [SharedLog::default(), SharedLog::default()];
    let said = Rc::new(RefCell::new(Vec::new()));
    let [first_log, second_log] = logs.clone();
    let words = said.clone();
    let mut second = None;
    let mut program = Program::new().expect("a program");
    let build = |ui: &mut Ui| {
        let opened = ui.open_window(options(), move |ui| {
            ui.append(ui.root(), div().size_full().bg(rgb(BAR)));
            Box::new(Page(second_log))
        });
        ui.in_window(opened, move |ui| words.borrow_mut().push((ui.window_id(), "from the first")));
        second = Some(opened);
        Box::new(Page(first_log)) as Box<dyn App>
    };
    program.open(options(), build).expect("a window");
    let (first, second) = (program.windows[0].shell.page().window_id(), second.expect("another window"));
    let frames = |log: &SharedLog| log.borrow().frames;
    run_until(&mut program, "a frame of both", |_| logs.iter().all(|log| frames(log) > 0));
    assert_eq!(program.windows.len(), 2);
    assert_eq!(*said.borrow(), [(second, "from the first")]);

    // The compositor still places them, and asks each for a frame in its new place.
    let mut quiet = (0, Instant::now());
    run_until(&mut program, "windows at rest", |_| {
        let drawn = logs.iter().map(frames).sum();
        if quiet.0 != drawn {
            quiet = (drawn, Instant::now());
        }
        quiet.1.elapsed() > Duration::from_millis(300)
    });
    // Only the one that animates draws.
    let still = frames(&logs[0]);
    logs[1].borrow_mut().animates = true;
    std::thread::spawn(move || on_window(second, Ui::request_frame)).join().expect("a thread");
    let before = frames(&logs[1]);
    run_until(&mut program, "frames of the second", |_| frames(&logs[1]) > before + 10);
    assert_eq!(frames(&logs[0]), still, "the first one stands still");

    std::thread::spawn(move || {
        on_window(second, |ui| ui.copy_text("a word"));
        on_window(second, |ui| ui.close_window());
    });
    run_until(&mut program, "one window", |program| program.windows.len() == 1);
    assert_eq!((logs[0].borrow().closings, logs[1].borrow().closings), (0, 1));
    assert_eq!(program.windows[0].shell.page().window_id(), first);
    on_window(second, |_| panic!("the window has closed"));
    let pasted = program.windows[0].host.clipboard().read();
    assert_eq!(pasted.as_deref(), Some("a word"), "what the closed window copied is still there");

    // It opens a third one, in the place of the second, and closes itself.
    on_main(|ui| {
        ui.open_window(options(), |_| Box::new(()));
        ui.close_window();
    });
    run_until(&mut program, "the third window", |program| {
        program.windows.len() == 1 && program.windows[0].shell.page().window_id() != first
    });
    program.windows[0].shell.ui().close_window();
    run_until(&mut program, "the end", |program| program.windows.is_empty());
}
