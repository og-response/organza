//! The terminal on the page. Only the rows in view are nodes. A text input without a text lies at the caret: it gives
//! the keys, the input methods and the clipboard to the terminal.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::process::{Command, ExitStatus};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use organza::style::{Dimension, LengthPercentage, LengthPercentageAuto, Rect, Size};
use organza::text::{FontSpec, TextStyle};
use organza::{
    Color, Cursor, DragEvent, DragPhase, EditCommand, El, GridShape, Key, KeyModifiers, Lasting, Local, Motion, NodeId,
    Point, PointerButton, PressEvent, Slot, Ui, VirtualGrid, WindowId, div, rich_text, span, text, text_input,
};
use organza_shell::queue;
use organza_widgets::{CODE_FONT, Theme};

use crate::colors::TerminalColors;
use crate::keys::{self, Act, Held};
use crate::process::Process;
use crate::row::{Cells, Painted, Shown};
use crate::screen::{Caret, Model, Mouse};
use crate::shells::{self, Shell};

/// The space at the left and the right of the text.
const PAD: f32 = 8.;
/// The space above the first row and below the last one.
const EDGE: f32 = 6.;
/// The height of a row, in text sizes.
const LINE: f32 = 1.2;
/// How long the page waits after it has shown output before it shows more. A frame takes longer.
const REST: Duration = Duration::from_millis(8);
/// How long a program may hold back a picture that it draws.
const HOLD: Duration = Duration::from_millis(150);
/// How often the text scrolls on while a selection is dragged past an edge.
const SCROLLS: Duration = Duration::from_millis(50);

/// How a terminal looks and what it keeps.
#[derive(Clone, Debug)]
pub struct TerminalOptions {
    /// How many rows are kept that scrolled away. A row takes about as many bytes as it has letters.
    pub scrollback: usize,
    /// The size of the letters, in logical pixels.
    pub text_size: f32,
    /// The font. It has one width for all letters.
    pub font: Rc<str>,
    /// The colours. Without them they follow the theme.
    pub colors: Option<TerminalColors>,
    /// Whether Option on macOS works as the Alt key of programs, and types no letters such as `ø`.
    pub option_is_alt: bool,
}

impl Default for TerminalOptions {
    fn default() -> TerminalOptions {
        TerminalOptions {
            scrollback: 10_000,
            text_size: 13.,
            font: CODE_FONT.into(),
            colors: None,
            option_is_alt: false,
        }
    }
}

/// What the app wants to hear of. It is taken out while it runs, so what it does itself is not told to it.
type Hear<A> = RefCell<Option<Box<dyn FnMut(&mut Ui, A)>>>;

/// The keys that the app hears of before the program does. It returns whether it used one.
type HearKeys = RefCell<Option<Box<dyn FnMut(&mut Ui, &Terminal, &Key) -> bool>>>;

fn tell<A>(hear: &Hear<A>, ui: &mut Ui, what: A) {
    let Some(mut f) = hear.borrow_mut().take() else { return };
    ui.changes_view(|ui| f(ui, what));
    hear.borrow_mut().get_or_insert(f);
}

/// What the page shares with the threads of the program.
struct Link {
    id: u64,
    model: Mutex<Model>,
    /// Whether the page knows that there is something new, and has not looked yet.
    told: AtomicBool,
    window: Mutex<Option<WindowId>>,
    ended: Mutex<Option<io::Result<ExitStatus>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Link {
    /// Tells the page that there is something new. While it knows, this does nothing.
    fn tell(&self) {
        if !self.told.swap(true, Ordering::AcqRel)
            && let Some(window) = *lock(&self.window)
        {
            let id = self.id;
            queue::push_to(window, Box::new(move |ui| wake(id, ui)));
        }
    }
}

thread_local! {
    /// The terminals of this thread by their numbers, which other threads can send.
    static ALL: RefCell<HashMap<u64, Weak<State>>> = RefCell::default();
}

fn wake(id: u64, ui: &mut Ui) {
    let state = ALL.with_borrow(|all| all.get(&id).and_then(Weak::upgrade));
    if let Some(state) = state {
        state.woken(ui);
    }
}

/// A place in the rows, by the number of its row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    row: u64,
    column: usize,
}

/// A selection that is dragged: letters, words or lines, starting with these.
#[derive(Clone)]
struct Drag {
    from: Range<Place>,
    count: u32,
    pos: Point,
}

/// What is known of a picture that a program holds back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    No,
    Waits,
    /// It took too long, so all shows.
    Over,
}

/// What the page keeps for a row.
#[derive(Default)]
struct Row {
    words: Slot,
    shown: Option<Shown>,
    /// The letters that have a node of their own.
    apart: Vec<NodeId>,
}

struct Rows {
    /// What the nodes stand in.
    body: NodeId,
    grid: VirtualGrid<Row>,
    /// The width of a letter with the space after it: whole pixels of the screen, so that lines and blocks that touch
    /// have no gap between them.
    letter: f32,
    /// The width of a letter in the font.
    own: f32,
    /// The pixels of the screen for one of the page, for which these widths are right.
    scale: f32,
    /// The space that is left below the rows.
    rest: f32,
}

struct State {
    link: Arc<Link>,
    theme: RefCell<Theme>,
    options: RefCell<TerminalOptions>,
    /// Whether a program runs in it, and not the app.
    runs: bool,
    /// The program, until the terminal has a size.
    command: RefCell<Option<Command>>,
    process: RefCell<Option<Process>>,
    /// The shell that runs, if it is one whose words are known.
    shell: Option<Shell>,
    /// Whether the user has begun to type a command.
    begun: Cell<bool>,
    rows: RefCell<Option<Rows>>,
    size: Cell<(usize, usize)>,
    root: Slot,
    view: Slot,
    body: Slot,
    caret: Slot,
    input: Slot,
    focused: Cell<bool>,
    /// Whether the last row stays in view when new ones come.
    follows: Cell<bool>,
    /// The number of the first row that can be shown.
    first: Cell<u64>,
    epoch: Cell<u64>,
    selection: RefCell<Option<Range<Place>>>,
    drag: RefCell<Option<Drag>>,
    /// Where the program last heard of the mouse with the button held.
    mouse: Cell<Option<(usize, usize)>>,
    /// What the wheel turned and was not a whole row yet.
    wheel: Cell<f32>,
    composing: RefCell<String>,
    /// Whether output was shown a moment ago, and whether there is more by now.
    rests: Cell<bool>,
    late: Cell<bool>,
    hold: Cell<Hold>,
    /// The widths of letters that are not in the font, or not as wide as their places.
    widths: RefCell<HashMap<(Box<str>, u8), f32>>,
    on_title: Hear<String>,
    on_bell: Hear<()>,
    on_exit: Hear<io::Result<ExitStatus>>,
    on_input: Hear<Vec<u8>>,
    on_resize: Hear<(usize, usize)>,
    on_key: HearKeys,
}

impl Drop for State {
    fn drop(&mut self) {
        // At the end of the thread the list may be gone.
        let _ = ALL.try_with(|all| all.borrow_mut().remove(&self.link.id));
    }
}

/// A terminal. Make one, keep it in the state of the app, and put its [`Terminal::el`] on the page, with a height. A
/// clone is the same terminal.
///
/// [`Terminal::run`] runs a program in it, such as [`shell`](crate::shell):
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_terminal::{Terminal, shell};
/// use organza_widgets::Theme;
///
/// let terminal = Terminal::run(&Theme::dark(), shell()).on_exit(|_, end| println!("{end:?}"));
/// let page = div().size_full().flex_col().child(terminal.el().flex_1());
/// ```
///
/// [`Terminal::new`] makes one without a program, which shows what the app gives it: the output of a build, or of a
/// computer far away.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_terminal::Terminal;
/// use organza_widgets::Theme;
///
/// let log = Terminal::new(&Theme::light());
/// let page = div().size_full().flex_col().child(log.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
/// ui.prepare();
/// log.feed(&mut ui, "\x1b[32mok\x1b[m built in 3 s\r\n");
/// assert_eq!(log.text(), "ok built in 3 s");
/// ```
#[derive(Clone)]
pub struct Terminal(Rc<State>);

impl Terminal {
    /// A terminal without a program. [`Terminal::feed`] writes on it, and [`Terminal::on_input`] hears what is typed.
    pub fn new(theme: &Theme) -> Terminal {
        Terminal::made(theme, None)
    }

    /// A terminal in which `command` runs. The program starts when the terminal is on the page and has a size, and ends
    /// when the last clone of the terminal is gone and it is not on the page any more. The browser, iOS and Android run
    /// no programs: there the terminal says so.
    pub fn run(theme: &Theme, command: Command) -> Terminal {
        Terminal::made(theme, Some(command))
    }

    fn made(theme: &Theme, command: Option<Command>) -> Terminal {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let options = TerminalOptions::default();
        let state = Rc::new(State {
            link: Arc::new(Link {
                id,
                model: Mutex::new(Model::new(24, 80, options.scrollback)),
                told: AtomicBool::new(false),
                window: Mutex::new(None),
                ended: Mutex::new(None),
            }),
            theme: RefCell::new(theme.clone()),
            options: RefCell::new(options),
            runs: command.is_some(),
            shell: command.as_ref().and_then(Shell::of),
            begun: Cell::new(false),
            command: RefCell::new(command),
            process: RefCell::new(None),
            rows: RefCell::new(None),
            size: Cell::new((80, 24)),
            root: Slot::default(),
            view: Slot::default(),
            body: Slot::default(),
            caret: Slot::default(),
            input: Slot::default(),
            focused: Cell::new(false),
            follows: Cell::new(true),
            first: Cell::new(0),
            epoch: Cell::new(0),
            selection: RefCell::new(None),
            drag: RefCell::new(None),
            mouse: Cell::new(None),
            wheel: Cell::new(0.),
            composing: RefCell::new(String::new()),
            rests: Cell::new(false),
            late: Cell::new(false),
            hold: Cell::new(Hold::No),
            widths: RefCell::default(),
            on_title: RefCell::new(None),
            on_bell: RefCell::new(None),
            on_exit: RefCell::new(None),
            on_input: RefCell::new(None),
            on_resize: RefCell::new(None),
            on_key: RefCell::new(None),
        });
        ALL.with_borrow_mut(|all| all.insert(id, Rc::downgrade(&state)));
        state.color();
        Terminal(state)
    }

    /// Changes how the terminal looks and what it keeps. Call it before the terminal is on the page.
    pub fn options(self, options: TerminalOptions) -> Terminal {
        self.0.model().screen.keep(options.scrollback);
        self.0.options.replace(options);
        self.0.color();
        self
    }

    /// Calls `f` when the program names what it does, such as a file or a folder. It is a line for the title of the
    /// window or of a tab. A program can write anything there, so do not take it for more than a text.
    pub fn on_title(self, f: impl FnMut(&mut Ui, String) + 'static) -> Terminal {
        self.0.on_title.replace(Some(Box::new(f)));
        self
    }

    /// Calls `f` when the program rings the bell of the terminal, which makes no sound by itself.
    pub fn on_bell(self, f: impl FnMut(&mut Ui, ()) + 'static) -> Terminal {
        self.0.on_bell.replace(Some(Box::new(f)));
        self
    }

    /// Calls `f` when the program has ended, or with an error when it could not start. Without it the terminal says so
    /// in a last line.
    pub fn on_exit(self, f: impl FnMut(&mut Ui, io::Result<ExitStatus>) + 'static) -> Terminal {
        self.0.on_exit.replace(Some(Box::new(f)));
        self
    }

    /// Calls `f` with what is typed into a terminal without a program, as the bytes that a program would get. The
    /// terminal does not show them by itself.
    pub fn on_input(self, f: impl FnMut(&mut Ui, Vec<u8>) + 'static) -> Terminal {
        self.0.on_input.replace(Some(Box::new(f)));
        self
    }

    /// Calls `f` with the number of columns and rows when the terminal gets another size. A program in it hears of that
    /// by itself: this is for one on another computer.
    pub fn on_resize(self, f: impl FnMut(&mut Ui, (usize, usize)) + 'static) -> Terminal {
        self.0.on_resize.replace(Some(Box::new(f)));
        self
    }

    /// Calls `f` with each key before the program gets it. When it returns true the program does not hear of the key. This
    /// is for the few keys that an app keeps for itself. `f` gets the terminal too, as one that it owned would never end.
    pub fn on_key(self, f: impl FnMut(&mut Ui, &Terminal, &Key) -> bool + 'static) -> Terminal {
        self.0.on_key.replace(Some(Box::new(f)));
        self
    }

    /// The terminal for the page. It has one place there, and the app gives it a height.
    pub fn el(&self) -> El {
        let (state, shared) = (&self.0, Local::of(&self.0));
        let theme = state.theme.borrow();
        let (rows, scroll, wheel) = (shared.clone(), shared.clone(), shared.clone());
        let (press, drag) = (shared.clone(), shared.clone());
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .cursor(Cursor::Text)
            .on_scroll_metrics(move |ui, _, _| rows.get().update(ui))
            .on_scroll(move |ui, id| scroll.get().scrolled(ui, id))
            .on_wheel(move |ui, _, by| wheel.get().turn(ui, by))
            .on_press(move |ui, _, e| press.get().press(ui, e))
            .on_drag(move |ui, _, e| drag.get().drag(ui, e))
            .child(div().slot(&state.body).relative().flex_shrink_0().w_full().keep_children());
        div()
            .local(&shared)
            .slot(&state.root)
            .flex_row()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(state.colors().background)
            .border(1.)
            .border_color(theme.edge())
            .rounded(theme.frame_radius())
            .py(EDGE)
            .child(theme.thumbed(&state.view, view).flex_1().min_w_0().min_h_0())
    }

    /// Writes `bytes` on the terminal, as the output of a program. A line ends with `\r\n`: a newline alone goes down
    /// and stays in its column.
    pub fn feed(&self, ui: &mut Ui, bytes: impl AsRef<[u8]>) {
        let answers = {
            let mut model = self.0.model();
            model.write(bytes.as_ref());
            std::mem::take(&mut model.screen.answers)
        };
        self.0.refresh(ui);
        if !answers.is_empty() {
            self.0.send(ui, answers);
        }
    }

    /// Gives `bytes` to the program as if they were typed. A line that a shell should run ends with `\r`.
    pub fn send(&self, ui: &mut Ui, bytes: impl Into<Vec<u8>>) {
        let bytes = bytes.into();
        self.0.note(&bytes);
        self.0.send(ui, bytes);
    }

    /// Pastes `text`, as the key for it does with the clipboard. Control characters are left out, and a program that
    /// asked for it is told where the text starts and ends, so that a shell does not run its lines.
    pub fn paste(&self, ui: &mut Ui, text: &str) {
        let marks = self.0.model().screen.modes.paste_marks;
        self.0.typed(ui, keys::pasted(text, marks));
    }

    /// All the text, with a newline between the lines. A line that went on in the next row is one.
    pub fn text(&self) -> String {
        self.0.slice(&self.0.all())
    }

    /// The selected text. It is empty when nothing is selected.
    pub fn selected_text(&self) -> String {
        self.0.selection.borrow().as_ref().map_or_else(String::new, |range| self.0.slice(range))
    }

    /// Forgets the rows that scrolled away.
    pub fn clear(&self, ui: &mut Ui) {
        self.0.model().screen.forget();
        self.0.follows.set(true);
        self.0.refresh(ui);
    }

    /// What the program last named itself. See [`Terminal::on_title`].
    pub fn title(&self) -> String {
        self.0.model().screen.title.clone()
    }

    /// The number of columns and rows. It is 80 and 24 until the terminal is on the page.
    pub fn size(&self) -> (usize, usize) {
        self.0.size.get()
    }

    /// Whether the program runs, or will once the terminal is on the page.
    pub fn is_running(&self) -> bool {
        self.0.process.borrow().is_some() || self.0.command.borrow().is_some()
    }

    /// Whether the shell waits for a command of which nothing is typed yet. It is false while a program runs in it, in
    /// the middle of a command of several lines, and for a shell that does not show it: one that takes whole lines from
    /// the system, such as `dash`, and on Windows any but that of [`shell`](crate::shell).
    pub fn waits_for_command(&self) -> bool {
        self.0.waits_for_command()
    }

    /// Whether the shell runs a program, which would end with the terminal. On Windows only that of
    /// [`shell`](crate::shell) tells.
    pub fn runs_program(&self) -> bool {
        self.0.runs_program()
    }

    /// Has the shell go to `folder`, as if the user had typed that, and returns whether it was told to. It is not while
    /// [`Terminal::waits_for_command`] is false, when the shell is not a known one, and when the path has characters
    /// that press keys.
    pub fn go_to_folder(&self, ui: &mut Ui, folder: &std::path::Path) -> bool {
        let command = self.0.shell.and_then(|shell| shell.go_to(folder));
        let Some(command) = command.filter(|_| self.waits_for_command()) else { return false };
        self.send(ui, command);
        true
    }

    /// Gives the terminal the keyboard.
    pub fn focus(&self, ui: &mut Ui) {
        ui.layout();
        self.0.update(ui);
        if let Some(input) = self.0.input.get() {
            ui.focus(input);
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.runs == next.runs
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        if !Rc::ptr_eq(self, next) {
            fn take<A>(this: &Hear<A>, next: &Hear<A>) {
                if let Some(f) = next.take() {
                    this.replace(Some(f));
                }
            }
            take(&self.on_title, &next.on_title);
            take(&self.on_bell, &next.on_bell);
            take(&self.on_exit, &next.on_exit);
            take(&self.on_input, &next.on_input);
            take(&self.on_resize, &next.on_resize);
            if let Some(f) = next.on_key.take() {
                self.on_key.replace(Some(f));
            }
            self.theme.replace(next.theme.borrow().clone());
            let options = next.options.borrow().clone();
            self.model().screen.keep(options.scrollback);
            self.options.replace(options);
            self.color();
            self.renew(ui);
        }
        self.refresh(ui);
    }
}

/// The keys that are held, as programs count them.
fn held(modifiers: KeyModifiers) -> Held {
    // Elsewhere than on macOS an app gets Control as its main key.
    let control = if cfg!(target_vendor = "apple") { modifiers.control } else { modifiers.command };
    Held { shift: modifiers.shift, alt: modifiers.option, control }
}

impl State {
    fn model(&self) -> MutexGuard<'_, Model> {
        lock(&self.link.model)
    }

    fn colors(&self) -> TerminalColors {
        self.options.borrow().colors.unwrap_or_else(|| TerminalColors::of(&self.theme.borrow()))
    }

    /// Tells the screen its colours, for the programs that ask.
    fn color(&self) {
        let colors = self.colors();
        let bytes = |c: Color| [c.r, c.g, c.b].map(|part| (part * 255.).round() as u8);
        self.model().screen.colors = [bytes(colors.text), bytes(colors.background)];
    }

    /// The height of a row.
    fn line(&self) -> f32 {
        (self.options.borrow().text_size * LINE).round()
    }

    /// Makes the nodes in the text: the caret, where it is not a full block, and the input.
    fn furnish(self: &Rc<Self>, ui: &mut Ui) -> Option<Rows> {
        let body = self.body.get()?;
        let line = self.line();
        let (text_size, font) = {
            let options = self.options.borrow();
            (options.text_size, options.font.clone())
        };
        let caret = div().slot(&self.caret).absolute().w(1.).h(line).ignore_pointer();
        let (edits, key, focus) = (self.clone(), self.clone(), self.clone());
        let input = text_input("")
            .slot(&self.input)
            .absolute()
            .right(0.)
            .h(line)
            .line_height(line)
            .text_size(text_size)
            .font_family(&font)
            .text_color(Color::TRANSPARENT)
            .caret_color(Color::TRANSPARENT)
            .ignore_pointer()
            .access_label("Terminal")
            .keys_first()
            .on_key(move |ui, _, press| key.key(ui, press))
            .on_edit(move |ui, _, edit| edits.edit(ui, edit))
            .on_focus_visible(move |ui, _, on| focus.focus_moved(ui, on));
        ui.append(body, caret)?;
        ui.append(body, input)?;
        // One letter is not measured to more than a part of a pixel.
        let own = ui.text_width(&"0".repeat(64), &self.style(0)) / 64.;
        let scale = ui.scale();
        let letter = (own * scale).round().max(1.) / scale;
        self.widths.borrow_mut().clear();
        self.rests.set(false);
        Some(Rows { body, grid: VirtualGrid::new(body, GridShape::rows(line)), letter, own, scale, rest: 0. })
    }

    /// The look of letters with the marks `marks`, for measuring them.
    fn style(&self, marks: u8) -> TextStyle {
        let options = self.options.borrow();
        let look = crate::line::Look { marks, ..Default::default() };
        let weight = if look.has(crate::line::Look::BOLD) { 700 } else { 400 };
        let italic = look.has(crate::line::Look::ITALIC);
        let font = FontSpec { family: Some(options.font.clone()), weight, italic, ..FontSpec::default() };
        TextStyle { font, size: options.text_size, ..TextStyle::default() }
    }

    /// Makes the nodes in the text anew, in another look.
    fn renew(self: &Rc<Self>, ui: &mut Ui) {
        let focused = self.input.get().is_some_and(|input| ui.focused() == Some(input));
        self.rows.replace(None);
        if let Some(body) = self.body.get() {
            ui.clear_children(body);
        }
        self.update(ui);
        if let Some(input) = self.input.get().filter(|_| focused) {
            ui.focus(input);
        }
    }

    /// Brings the rows in line with the output, the scroll and the size of the view.
    fn update(self: &Rc<Self>, ui: &mut Ui) {
        {
            // While the rows change, the view tells of its new size once more.
            let Ok(mut rows) = self.rows.try_borrow_mut() else { return };
            if rows.as_ref().is_none_or(|rows| self.body.get() != Some(rows.body)) {
                // Also when it was taken from the page and put there again.
                *rows = self.furnish(ui);
            }
            let Some(rows) = rows.as_mut() else { return };
            *lock(&self.link.window) = Some(ui.window_id());
            let sized = self.fit(ui, rows);
            self.draw(ui, rows);
            sized
        }
        .then(|| tell(&self.on_resize, ui, self.size.get()));
        self.tell(ui);
    }

    /// Shows what is new, if the terminal is on the page, and tells the app of the rest.
    fn refresh(self: &Rc<Self>, ui: &mut Ui) {
        self.link.told.store(false, Ordering::Release);
        if self.may_show(ui)
            && let Ok(mut rows) = self.rows.try_borrow_mut()
            && let Some(rows) = rows.as_mut()
        {
            self.draw(ui, rows);
        }
        self.tell(ui);
    }

    /// Whether the picture is whole: a program can say that it is in the middle of one.
    fn may_show(self: &Rc<Self>, ui: &mut Ui) -> bool {
        let holds = self.model().screen.modes.hold;
        match (holds, self.hold.get()) {
            (false, _) => self.hold.set(Hold::No),
            (true, Hold::Over) => {}
            (true, Hold::Waits) => return false,
            (true, Hold::No) => {
                let Some(caret) = self.caret.get().filter(|&caret| ui.is_live(caret)) else { return true };
                self.hold.set(Hold::Waits);
                let state = self.clone();
                ui.after(caret, HOLD, move |ui, _| {
                    if state.hold.get() == Hold::Waits {
                        state.hold.set(Hold::Over);
                        state.refresh(ui);
                    }
                });
                return false;
            }
        }
        true
    }

    /// The program has written, or has ended. The page shows it at once, and what comes right after it a moment later:
    /// a program can write more often than anyone can see.
    fn woken(self: &Rc<Self>, ui: &mut Ui) {
        let body = self.body.get().filter(|&body| ui.is_live(body));
        if self.rests.get() && body.is_some() {
            return self.late.set(true);
        }
        self.refresh(ui);
        if let Some(body) = body {
            self.rests.set(true);
            let state = self.clone();
            ui.after(body, REST, move |ui, _| {
                state.rests.set(false);
                if state.late.take() {
                    state.woken(ui);
                }
            });
        }
    }

    /// Tells the app of a new title, of the bell and of the end of the program.
    fn tell(self: &Rc<Self>, ui: &mut Ui) {
        let news = std::mem::take(&mut self.model().screen.news);
        if news.title {
            let title = self.model().screen.title.clone();
            tell(&self.on_title, ui, title);
        }
        if news.bell {
            tell(&self.on_bell, ui, ());
        }
        let ended = lock(&self.link.ended).take();
        if let Some(end) = ended {
            self.process.replace(None);
            if self.on_exit.borrow().is_some() {
                self.refresh(ui);
                return tell(&self.on_exit, ui, end);
            }
            let words = match end {
                Ok(status) => format!("The program has ended ({status})"),
                Err(error) => format!("The program did not run: {error}"),
            };
            {
                let mut model = self.model();
                let line = if model.screen.caret_at().1 > 0 { "\r\n" } else { "" };
                model.write(format!("\x1b[m{line}{words}").as_bytes());
            }
            self.refresh(ui);
        }
    }

    /// Gives the screen as many columns and rows as the view has room for, and starts the program once that is known.
    /// Returns whether the size is another one.
    fn fit(self: &Rc<Self>, ui: &mut Ui, rows: &mut Rows) -> bool {
        let Some(view) = self.view.get().and_then(|view| ui.scroll_metrics(view)).map(|m| m.view) else { return false };
        let line = self.line();
        if view.w <= 2. * PAD || view.h <= 0. {
            return false;
        }
        // A size that is a whole number of letters must not lose one to rounding.
        let count = |room: f32, each: f32, least: usize| ((room / each + 0.01) as usize).clamp(least, 1000);
        let size = (count(view.w - 2. * PAD, rows.letter, 2), count(view.h, line, 1));
        let rest = (view.h - size.1 as f32 * line).max(0.);
        if rest != rows.rest {
            rows.rest = rest;
            rows.grid.set_shape(GridShape::rows(line).padding(0., 0., rest));
        }
        let other = size != self.size.replace(size);
        self.model().screen.resize(size.1, size.0);
        if other && let Some(process) = &*self.process.borrow() {
            process.resize(size);
        }
        let command = self.command.take();
        if let Some(command) = command {
            self.start(command, size);
        }
        other
    }

    fn start(self: &Rc<Self>, command: Command, size: (usize, usize)) {
        let (reads, ends) = (self.link.clone(), self.link.clone());
        let heard = move |bytes: &[u8]| {
            let mut model = lock(&reads.model);
            model.write(bytes);
            let answers = std::mem::take(&mut model.screen.answers);
            drop(model);
            reads.tell();
            answers
        };
        let ended = move |end| {
            *lock(&ends.ended) = Some(end);
            ends.tell();
        };
        match Process::start(command, size, heard, ended) {
            Ok(process) => drop(self.process.replace(Some(process))),
            Err(error) => *lock(&self.link.ended) = Some(Err(error)),
        }
    }

    fn draw(self: &Rc<Self>, ui: &mut Ui, rows: &mut Rows) {
        if rows.scale != ui.scale()
            && let Some(root) = self.root.get().filter(|&root| ui.is_live(root))
        {
            // The window is on another screen. The nodes are not made anew here, where one of them may be the caller.
            let state = self.clone();
            ui.after(root, Duration::ZERO, move |ui, _| state.renew(ui));
        }
        let (colors, line, letter, own) = (self.colors(), self.line(), rows.letter, rows.own);
        // A hair more, so that the sum of many does not end just before the pixel.
        let spacing = letter - own + 1e-4;
        let (text_size, font) = {
            let options = self.options.borrow();
            (options.text_size, options.font.clone())
        };
        let mut model = self.model();
        let screen = &mut model.screen;
        if self.epoch.replace(screen.epoch) != screen.epoch {
            // The rows have other numbers now.
            self.selection.replace(None);
            self.drag.replace(None);
        }
        let numbers = screen.numbers();
        let gone = numbers.start.saturating_sub(self.first.replace(numbers.start));
        rows.grid.set_count((numbers.end - numbers.start) as usize);
        if self.follows.get() {
            rows.grid.scroll_to(ui, f32::MAX);
        } else if gone > 0 {
            // What the user reads stays where it is.
            let to = rows.grid.offset(ui) - gone as f32 * line;
            rows.grid.scroll_to(ui, to);
        }
        let (row, column) = screen.caret_at();
        let ended = self.runs && self.process.borrow().is_none();
        let caret_shown = screen.modes.caret_shown && !ended;
        let wide = if screen.line(row).wide_at(column) { 2 } else { 1 };
        let block = caret_shown && self.focused.get() && screen.caret == Caret::Block;
        let selection = self.selection.borrow().clone();
        let composing = self.composing.borrow().clone();
        let shown = |index: usize| {
            let number = numbers.start + index as u64;
            let here = number == row;
            Shown {
                line: screen.line(number),
                selected: selection.as_ref().map_or(0..0, |range| in_row(range, number)),
                caret: (here && block && composing.is_empty()).then_some(column),
                composing: if here { Some((column, composing.clone())) } else { None }.filter(|(_, c)| !c.is_empty()),
            }
        };
        rows.grid.update(
            ui,
            &mut |_| {
                let row = Row::default();
                let words = rich_text([span("")])
                    .slot(&row.words)
                    .text_size(text_size)
                    .font_family(&font)
                    .letter_spacing(spacing)
                    .line_height(line)
                    .whitespace_nowrap()
                    .text_color(colors.text);
                (div().relative().h(line).pl(PAD).child(words), row)
            },
            &mut |ui, cell| {
                let shown = shown(cell.index);
                let row = &mut cell.state;
                if row.shown.as_ref() == Some(&shown) {
                    return;
                }
                let Painted { spans, apart } =
                    shown.paint(&colors, &mut |letters, marks, wide| self.width(ui, letters, marks, wide, own));
                if let Some(words) = row.words.get() {
                    ui.set_rich_text(words, spans);
                }
                row.apart.drain(..).for_each(|node| ui.remove(node));
                for a in apart {
                    let room = a.wide as f32 * letter;
                    let el = text(a.letters)
                        .absolute()
                        .left(PAD + a.column as f32 * letter + (room - a.width) / 2.)
                        .top(0.)
                        .text_size(text_size)
                        .font_family(&font)
                        .font_weight(if a.bold { 700 } else { 400 })
                        .line_height(line)
                        .whitespace_nowrap()
                        .text_color(a.ink)
                        .ignore_pointer();
                    row.apart.extend(ui.append(cell.node, el));
                }
                row.shown = Some(shown);
            },
        );
        let at = (PAD + column as f32 * letter, (row - numbers.start) as f32 * line);
        let shape = (caret_shown && !block && composing.is_empty()).then_some(screen.caret);
        drop(model);
        self.place_caret(ui, at, shape, (wide as f32 * letter, line), colors.caret);
    }

    /// Puts the caret, when a node draws it, and the input at `at` in the body.
    fn place_caret(&self, ui: &mut Ui, at: (f32, f32), shape: Option<Caret>, (w, h): (f32, f32), color: Color) {
        let (Some(caret), Some(input)) = (self.caret.get(), self.input.get()) else { return };
        let length = LengthPercentageAuto::Length;
        ui.set_style(input, |s| (s.inset.left, s.inset.top) = (length(at.0), length(at.1)));
        let focused = self.focused.get();
        let thick = 2.;
        // Without the keyboard it is a frame, whatever it is with it.
        let (y, w, h) = match shape {
            Some(Caret::Bar) if focused => (at.1, thick, h),
            Some(Caret::Underline) if focused => (at.1 + h - thick, w, thick),
            _ => (at.1, w, h),
        };
        ui.set_style(caret, |s| {
            (s.inset.left, s.inset.top) = (length(at.0), length(y));
            s.size = Size { width: Dimension::Length(w), height: Dimension::Length(h) };
            let border = if focused { 0. } else { 1. };
            s.border = Rect::all(LengthPercentage::Length(border));
        });
        let (fill, frame) = match shape {
            None => (Color::TRANSPARENT, Color::TRANSPARENT),
            Some(_) if focused => (color, Color::TRANSPARENT),
            Some(_) => (Color::TRANSPARENT, color.opacity(0.6)),
        };
        ui.set_bg(caret, fill);
        ui.set_paint(caret, |p| p.border_color = frame);
    }

    /// The width of `letters` that a text cannot put in their `wide` places, as they come from another font than those
    /// of the width `own`.
    fn width(&self, ui: &mut Ui, letters: &str, marks: u8, wide: usize, own: f32) -> Option<f32> {
        if letters.is_ascii() {
            return None;
        }
        let known = self.widths.borrow().get(&(letters.into(), marks)).copied();
        let width = known.unwrap_or_else(|| {
            let width = ui.text_width(letters, &self.style(marks));
            let mut widths = self.widths.borrow_mut();
            if widths.len() >= 10_000 {
                widths.clear();
            }
            widths.insert((letters.into(), marks), width);
            width
        });
        (wide != 1 || (width - own).abs() > 0.02).then_some(width)
    }

    /// The view was scrolled. At the end it follows the output again.
    fn scrolled(&self, ui: &mut Ui, view: NodeId) {
        if let Some(m) = ui.scroll_metrics(view) {
            self.follows.set(m.offset.y + m.view.h >= m.content.h - 1.);
        }
    }

    /// All rows up to the last one with a text.
    fn all(&self) -> Range<Place> {
        let model = self.model();
        let numbers = model.screen.numbers();
        let last = numbers.clone().rev().find(|&row| !model.screen.line(row).text.is_empty());
        let end = last.map(|row| Place { row, column: usize::MAX });
        let start = Place { row: numbers.start, column: 0 };
        start..end.unwrap_or(start)
    }

    /// What is in `range`, as a text.
    fn slice(&self, range: &Range<Place>) -> String {
        let model = self.model();
        let numbers = model.screen.numbers();
        let mut out = String::new();
        for number in range.start.row.max(numbers.start)..=range.end.row.min(numbers.end - 1) {
            let line = model.screen.line(number);
            let part = in_row(range, number);
            let letters = Cells::of(&line).filter(|c| part.contains(&c.column)).map(|c| c.letters);
            let from = out.len();
            out.extend(letters);
            if !line.goes_on {
                let end = out[from..].trim_end_matches(' ').len();
                out.truncate(from + end);
                if number < range.end.row {
                    out.push('\n');
                }
            }
        }
        out
    }

    /// Gives `bytes` to the program, or to the app.
    fn send(&self, ui: &mut Ui, bytes: Vec<u8>) {
        if self.runs {
            if let Some(process) = &*self.process.borrow() {
                process.write(bytes);
            }
        } else {
            tell(&self.on_input, ui, bytes);
        }
    }

    /// Remembers whether a command is begun after `bytes` were typed.
    fn note(&self, bytes: &[u8]) {
        let Some(&last) = bytes.last() else { return };
        // What a program gets is not for the shell.
        self.begun.set(!matches!(last, b'\r' | b'\n' | 0x03) && !self.runs_program());
        if bytes.contains(&b'\r')
            && let Some(prompt) = &mut self.model().screen.prompt
        {
            *prompt = false;
        }
    }

    fn runs_program(&self) -> bool {
        let process = self.process.borrow();
        let Some(process) = &*process else { return false };
        match process.is_in_front() {
            Some(in_front) => !in_front,
            None => self.model().screen.prompt == Some(false),
        }
    }

    fn waits_for_command(&self) -> bool {
        let process = self.process.borrow();
        let Some(process) = process.as_ref().filter(|_| !self.begun.get()) else { return false };
        let in_front = process.is_in_front();
        if in_front == Some(false) {
            return false;
        }
        let model = self.model();
        let screen = &model.screen;
        !screen.is_over()
            && screen.prompt.unwrap_or_else(|| {
                in_front == Some(true) && process.takes_letters() && shells::is_first_prompt(&screen.before_caret())
            })
    }

    /// The same for what the user types: the caret comes into view, and the selection goes.
    fn typed(self: &Rc<Self>, ui: &mut Ui, bytes: Vec<u8>) {
        let selected = self.selection.take().is_some();
        if selected || !self.follows.replace(true) {
            self.refresh(ui);
        }
        if !bytes.is_empty() {
            self.note(&bytes);
            self.send(ui, bytes);
        }
    }

    fn copy(&self, ui: &mut Ui) {
        let text = self.selection.borrow().as_ref().map(|range| self.slice(range)).unwrap_or_default();
        if !text.is_empty() {
            ui.copy_text(&text);
        }
    }

    fn paste(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(text) = ui.copied_text() {
            Terminal(self.clone()).paste(ui, &text);
        }
    }

    /// The keys that a program hears of by a code. The others type their letters, which come as an edit.
    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let first = self.on_key.take();
        if let Some(mut f) = first {
            let mut used = false;
            ui.changes_view(|ui| used = f(ui, &Terminal(self.clone()), key));
            self.on_key.borrow_mut().get_or_insert(f);
            if used {
                return true;
            }
        }
        let apple = cfg!(target_vendor = "apple");
        let name = key.name.to_lowercase();
        let held = held(key.modifiers());
        if held.shift && !held.alt && !held.control && matches!(name.as_str(), "pageup" | "pagedown") {
            self.scroll_page(ui, name == "pagedown");
            return true;
        }
        // On macOS the clipboard has the Command key, and comes as an edit.
        if !apple && held.control && held.shift && !held.alt {
            match name.as_str() {
                "c" => self.copy(ui),
                "v" => self.paste(ui),
                // The others are free for the app.
                _ => return false,
            }
            return true;
        }
        let bytes = if apple && key.command {
            // As in the text of other apps, in the keys that shells know.
            match name.as_str() {
                "left" => Some(b"\x01".to_vec()),
                "right" => Some(b"\x05".to_vec()),
                "backspace" => Some(b"\x15".to_vec()),
                _ => None,
            }
        } else if apple && held == (Held { alt: true, ..Held::default() }) && matches!(name.as_str(), "left" | "right")
        {
            Some(if name == "left" { b"\x1bb".to_vec() } else { b"\x1bf".to_vec() })
        } else if apple
            && held.alt
            && !held.control
            && !self.options.borrow().option_is_alt
            && (name.chars().count() == 1 || name == "space")
        {
            None
        } else {
            let app_arrows = self.model().screen.modes.app_arrows;
            keys::key(&key.name, held, app_arrows)
        };
        bytes.map(|bytes| self.typed(ui, bytes)).is_some()
    }

    /// What the keyboard of the screen, an input method or the clipboard does. Returns whether the input leaves it.
    fn edit(self: &Rc<Self>, ui: &mut Ui, edit: &EditCommand) -> bool {
        match edit {
            EditCommand::Mark { text, .. } => {
                self.composing.replace(text.clone());
                self.refresh(ui);
                // The input marks the text too, so that the system knows where it is.
                return false;
            }
            EditCommand::Insert(text) => {
                self.compose_none(ui);
                self.typed(ui, text.replace('\n', "\r").into_bytes());
            }
            EditCommand::Unmark => {
                let text = self.compose_none(ui);
                self.typed(ui, text.into_bytes());
            }
            EditCommand::Enter | EditCommand::LineBreak => self.typed(ui, b"\r".to_vec()),
            EditCommand::Delete(_) => self.typed(ui, b"\x7f".to_vec()),
            EditCommand::Move(motion, _) => {
                let name = match motion {
                    Motion::Left => "left",
                    Motion::Right => "right",
                    Motion::Up => "up",
                    Motion::Down => "down",
                    _ => return true,
                };
                let app_arrows = self.model().screen.modes.app_arrows;
                self.typed(ui, keys::key(name, Held::default(), app_arrows).unwrap_or_default());
            }
            EditCommand::SelectAll => {
                let all = self.all();
                self.select(ui, all);
            }
            EditCommand::Copy | EditCommand::Cut => self.copy(ui),
            EditCommand::Paste => self.paste(ui),
            _ => {}
        }
        true
    }

    /// Ends what an input method composes, and returns it.
    fn compose_none(self: &Rc<Self>, ui: &mut Ui) -> String {
        let text = self.composing.take();
        if !text.is_empty() {
            if let Some(input) = self.input.get() {
                ui.set_input_text(input, "");
            }
            self.refresh(ui);
        }
        text
    }

    /// The input got the focus, or lost it. What an input method composed is typed then.
    fn focus_moved(self: &Rc<Self>, ui: &mut Ui, on: bool) {
        self.focused.set(on);
        let theme = self.theme.borrow().clone();
        if let Some(root) = self.root.get() {
            let border = if on { theme.focus } else { theme.edge() };
            ui.set_paint(root, |p| p.border_color = border);
        }
        let text = if on { String::new() } else { self.compose_none(ui) };
        if !text.is_empty() {
            self.typed(ui, text.into_bytes());
        }
        if self.model().screen.modes.focus {
            self.send(ui, if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() });
        }
        self.refresh(ui);
    }

    fn scroll_page(&self, ui: &mut Ui, down: bool) {
        let by = self.rows.borrow().as_ref().map_or(0., |rows| rows.grid.rows_in_view() as f32 * self.line());
        if let Some(view) = self.view.get() {
            let to = ui.scroll_y(view).unwrap_or(0.) + if down { by } else { -by };
            ui.scroll_to(view, to);
        }
    }

    /// Where `pos`, a point of the window, is in the rows: the number of the row, and columns from its start.
    fn point(&self, ui: &Ui, pos: Point) -> Option<(u64, f32)> {
        let body = ui.bounds(self.body.get()?)?;
        let letter = self.rows.try_borrow().ok()?.as_ref()?.letter;
        let numbers = self.model().screen.numbers();
        let row = ((pos.y - body.y) / self.line()).max(0.) as u64;
        let column = ((pos.x - body.x - PAD) / letter).clamp(0., self.size.get().0 as f32);
        Some(((numbers.start + row).min(numbers.end - 1), column))
    }

    /// The cell of the screen at `pos`, for a program that hears of the mouse.
    fn cell(&self, ui: &Ui, pos: Point) -> Option<(usize, usize)> {
        let (number, column) = self.point(ui, pos)?;
        let (columns, rows) = self.size.get();
        let top = self.model().screen.numbers().end - rows as u64;
        Some(((column as usize).min(columns - 1), number.saturating_sub(top) as usize))
    }

    /// Tells the program of the mouse, when it wants to hear of it. With Shift the mouse is the terminal's own.
    fn tell_mouse(&self, ui: &mut Ui, button: u8, act: Act, cell: (usize, usize)) -> bool {
        let modes = self.model().screen.modes;
        let held = held(ui.modifiers());
        let wants = if act == Act::Drag { Mouse::Drags } else { Mouse::Presses };
        if modes.mouse < Mouse::Presses || held.shift && act == Act::Press {
            return false;
        }
        if modes.mouse >= wants {
            let bytes = keys::mouse(button, act, held, cell, modes.mouse_numbers);
            if !bytes.is_empty() {
                self.send(ui, bytes);
            }
        }
        true
    }

    /// The wheel turned. A program that fills the screen gets it, and else the view scrolls.
    fn turn(&self, ui: &mut Ui, by: Point) -> bool {
        let modes = self.model().screen.modes;
        let over = self.model().screen.is_over();
        let shift = ui.modifiers().shift;
        let hears = modes.mouse > Mouse::None && !shift;
        if !hears && !(over && modes.wheel_arrows) {
            return false;
        }
        let line = self.line();
        let turned = self.wheel.get() + by.y;
        let count = (turned / line).trunc();
        self.wheel.set(turned - count * line);
        let cell = ui.pointer().and_then(|pos| self.cell(ui, pos)).unwrap_or_default();
        for _ in 0..count.abs().min(100.) as usize {
            if hears {
                self.tell_mouse(ui, if count < 0. { keys::WHEEL_UP } else { keys::WHEEL_DOWN }, Act::Press, cell);
            } else {
                let name = if count < 0. { "up" } else { "down" };
                self.send(ui, keys::key(name, Held::default(), modes.app_arrows).unwrap_or_default());
            }
        }
        true
    }

    /// A press starts a selection. A second one takes the word, and a third one the line.
    fn press(self: &Rc<Self>, ui: &mut Ui, e: PressEvent) -> bool {
        if let Some(input) = self.input.get() {
            ui.focus(input);
        }
        let button = match e.button {
            PointerButton::Primary => keys::LEFT,
            PointerButton::Middle => keys::MIDDLE,
            _ => keys::RIGHT,
        };
        if let Some(cell) = self.cell(ui, e.pos)
            && self.tell_mouse(ui, button, Act::Press, cell)
        {
            if button == keys::LEFT {
                self.mouse.set(Some(cell));
            } else {
                self.tell_mouse(ui, button, Act::Release, cell);
            }
            return true;
        }
        let Some(at) = self.point(ui, e.pos).filter(|_| button == keys::LEFT) else { return false };
        let unit = self.unit(at, e.count);
        let before = self.drag.take().map(|drag| drag.from).filter(|_| e.modifiers.shift && e.count == 1);
        let from = before.unwrap_or_else(|| unit.clone());
        self.drag.replace(Some(Drag { from: from.clone(), count: e.count, pos: e.pos }));
        self.select(ui, from.start.min(unit.start)..from.end.max(unit.end));
        true
    }

    fn select(self: &Rc<Self>, ui: &mut Ui, range: Range<Place>) {
        let range = Some(range).filter(|range| range.start < range.end);
        if *self.selection.borrow() != range {
            self.selection.replace(range);
            self.refresh(ui);
        }
    }

    /// What a press takes: a place between two letters, a word, or a line with all its rows.
    fn unit(&self, (row, x): (u64, f32), count: u32) -> Range<Place> {
        let place = |row: u64, column: usize| Place { row, column };
        let model = self.model();
        let line = model.screen.line(row);
        match count {
            0 | 1 => {
                let at = place(row, x.round() as usize);
                at..at
            }
            2 => {
                let word = Cells::word(&line, x as usize);
                place(row, word.start)..place(row, word.end)
            }
            _ => {
                let numbers = model.screen.numbers();
                let goes_on = |row: u64| model.screen.line(row).goes_on;
                let first = (numbers.start..row).rev().take_while(|&row| goes_on(row)).last().unwrap_or(row);
                let last = (row..numbers.end - 1).find(|&row| !goes_on(row)).unwrap_or(numbers.end - 1);
                place(first, 0)..place(last, usize::MAX)
            }
        }
    }

    fn drag(self: &Rc<Self>, ui: &mut Ui, e: DragEvent) {
        if let Some(before) = self.mouse.get() {
            let Some(cell) = self.cell(ui, e.pos) else { return };
            match e.phase {
                DragPhase::Start => {}
                DragPhase::Move if cell != before => {
                    self.mouse.set(Some(cell));
                    self.tell_mouse(ui, keys::LEFT, Act::Drag, cell);
                }
                DragPhase::Move => {}
                DragPhase::End => {
                    self.mouse.set(None);
                    self.tell_mouse(ui, keys::LEFT, Act::Release, cell);
                }
            }
            return;
        }
        match e.phase {
            DragPhase::Start => {}
            DragPhase::Move => {
                if let Some(drag) = &mut *self.drag.borrow_mut() {
                    drag.pos = e.pos;
                }
                self.drag_on(ui);
            }
            DragPhase::End => {
                if let Some(view) = self.view.get() {
                    ui.stop_timer(view);
                }
            }
        }
    }

    /// Selects up to the pointer. While it is past an edge of the view, the text scrolls there.
    fn drag_on(self: &Rc<Self>, ui: &mut Ui) {
        let Some(Drag { from, count, pos }) = self.drag.borrow().clone() else { return };
        let (Some(at), Some(view)) = (self.point(ui, pos), self.view.get()) else { return };
        let to = self.unit(at, count);
        self.select(ui, from.start.min(to.start)..from.end.max(to.end));
        let Some(bounds) = ui.bounds(view) else { return };
        let line = self.line();
        let by = if pos.y < bounds.y {
            -line
        } else if pos.y > bounds.bottom() {
            line
        } else {
            return ui.stop_timer(view);
        };
        let state = self.clone();
        ui.after(view, SCROLLS, move |ui, view| {
            let to = ui.scroll_y(view).unwrap_or(0.) + by;
            ui.scroll_to(view, to);
            state.drag_on(ui);
        });
    }
}

/// The columns of the row `number` that are in `range`. Up to the end of the row, with its end, they have no last one.
fn in_row(range: &Range<Place>, number: u64) -> Range<usize> {
    if !(range.start.row..=range.end.row).contains(&number) {
        return 0..0;
    }
    let from = if number == range.start.row { range.start.column } else { 0 };
    let to = if number == range.end.row { range.end.column } else { usize::MAX };
    from..to
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
