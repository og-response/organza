//! Files that the user gives: a place to drop them on, and a row for each that shows how it goes.

use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use organza::style::Display;
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, El, FONT_SEMIBOLD, FileDialog, Files, Lasting, Local, NodeId, Point,
    Rect, Role, Slot, Ui, canvas, div, point, text,
};

use crate::callback::Callback;
use crate::callout::{SIGN, Tone, sign};
use crate::effects::follow::{Moves, Spring, run};
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The least height of the place for files, and the side of its picture.
const HEIGHT: f32 = 148.;
const PICTURE: f32 = 40.;
/// The dashes of its border, and how fast they run while files are over it, in logical pixels a second.
const DASH: f32 = 7.;
const GAP: f32 = 5.;
const RUN: f32 = 24.;
/// The side of the page with the kind of a file, and the height of its bar.
const PAGE: f32 = 36.;
const BAR: f32 = 3.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.87;
/// How many of the files that are refused have their names in the place.
const MOST_NAMES: usize = 3;

/// What a [`Theme::file_drop`] says, and which files it takes.
#[derive(Clone, Debug, PartialEq)]
pub struct FileDropOptions {
    /// What it asks for: "Drop files here, or press to choose" by default.
    pub title: String,
    /// More words under it, such as "PNG or JPG, up to 10 MB". Empty by default.
    pub words: String,
    /// The extensions of the files that it takes, with or without the dot. Without any it takes all.
    pub extensions: Vec<String>,
    /// The name of these files in the dialog of the system, such as "Pictures".
    pub kind: String,
    /// What stands before the names of files that it does not take: "Not a file for this place:" by default.
    pub refused: String,
}

impl Default for FileDropOptions {
    fn default() -> FileDropOptions {
        FileDropOptions {
            title: "Drop files here, or press to choose".into(),
            words: String::new(),
            extensions: Vec::new(),
            kind: "Files".into(),
            refused: "Not a file for this place:".into(),
        }
    }
}

impl FileDropOptions {
    fn takes(&self, path: &Path) -> bool {
        let its = path.extension().map(|its| its.to_string_lossy());
        let is_it =
            |wanted: &String| its.as_ref().is_some_and(|its| its.eq_ignore_ascii_case(wanted.trim_start_matches('.')));
        self.extensions.is_empty() || self.extensions.iter().any(is_it)
    }

    fn dialog(&self) -> FileDialog {
        let extensions: Vec<&str> = self.extensions.iter().map(String::as_str).collect();
        let dialog = FileDialog::open_many();
        if extensions.is_empty() { dialog } else { dialog.filter(&*self.kind, &extensions) }
    }
}

struct Zone {
    theme: Given<Theme>,
    options: Given<FileDropOptions>,
    root: Slot,
    edge: Slot,
    picture: Slot,
    words: Slot,
    /// Whether files are held over it.
    is_over: Cell<bool>,
    /// How much of that shows, from 0 to 1, and how far the dashes have run.
    over: Cell<Spring>,
    ran: Cell<f32>,
    moves: Moves,
    /// The names of the files that it did not take the last time.
    refused: RefCell<String>,
    on_files: Callback<Vec<PathBuf>>,
}

impl Zone {
    /// Takes the files that it can, and names some of the others.
    fn take(&self, ui: &mut Ui, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let options = self.options.get();
        let (taken, refused): (Vec<_>, Vec<_>) = files.into_iter().partition(|path| options.takes(path));
        let names: Vec<_> = refused.iter().map(|path| name_of(path)).collect();
        self.refused.replace(some_of(&names));
        self.show_words(ui);
        if !taken.is_empty() {
            self.on_files.call(ui, taken);
        }
    }

    /// The words under the title, and their colour.
    fn words(&self) -> (String, Color) {
        let (theme, options, refused) = (self.theme.get(), self.options.get(), self.refused.borrow());
        if refused.is_empty() {
            (options.words.clone(), theme.muted)
        } else {
            (format!("{} {refused}", options.refused), theme.danger)
        }
    }

    fn show_words(&self, ui: &mut Ui) {
        let Some(node) = self.words.get() else { return };
        let (words, ink) = self.words();
        ui.set_text(node, &words);
        ui.set_text_color(node, ink);
        ui.set_style(node, |s| s.display = if words.is_empty() { Display::None } else { Display::Block });
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.help = Some(words).filter(|words| !words.is_empty()));
        }
    }

    fn turn(self: &Rc<Self>, ui: &mut Ui, on: bool) {
        self.is_over.set(on);
        let mut over = self.over.get();
        over.aim = f32::from(on);
        self.over.set(over);
        let (Some(edge), zone) = (self.edge.get(), self.clone()) else { return };
        roll(ui, edge, &self.moves, Rc::new(move |ui, _, secs| zone.step(ui, secs)));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut over = self.over.get();
        match secs {
            Some(secs) => {
                over.step(secs, 16., 0.55);
                self.ran.set((self.ran.get() + RUN * secs) % (DASH + GAP));
            }
            None => over.jump(),
        }
        let rests = over.rests(0.002);
        self.over.set(over);
        [&self.edge, &self.picture].into_iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
        // The dashes run for as long as files are over it.
        secs.is_some() && (self.is_over.get() || !rests)
    }

    fn paint_edge(&self, c: &mut Canvas) {
        let (theme, over) = (self.theme.get(), self.over.get().now.clamp(0., 1.));
        let round = theme.radius + 6.;
        let all = Rect::new(0., 0., c.size.w, c.size.h);
        c.rounded_rect(all, Corners::all(round), theme.accent.opacity(0.07 * over));
        // Its dashes are drawn in pieces, which would show through each other.
        let color = resting(&theme).lerp(theme.accent, over);
        dashes(c, round, 1.5, self.ran.get(), color);
    }

    /// A tray with an arrow over it, which goes down into it while files are held.
    fn paint_picture(&self, c: &mut Canvas) {
        let (theme, over) = (self.theme.get(), self.over.get().now);
        let ink = theme.muted.lerp(theme.accent, over.clamp(0., 1.));
        let (w, h) = (c.size.w, c.size.h);
        let at = |x: f32, y: f32| point(w * x, h * y);
        c.polyline(&[at(0.12, 0.6), at(0.12, 0.84), at(0.88, 0.84), at(0.88, 0.6)], 2., ink);
        let down = 0.13 * over;
        c.line(at(0.5, 0.1 + down), at(0.5, 0.54 + down), 2., ink);
        c.polyline(&[at(0.33, 0.37 + down), at(0.5, 0.54 + down), at(0.67, 0.37 + down)], 2., ink);
    }
}

impl Lasting for Zone {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_files.go_on(&next.on_files);
        if self.theme.go_on(&next.theme) | self.options.go_on(&next.options) {
            self.show_words(ui);
            [&self.edge, &self.picture].into_iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
        }
    }
}

/// The colour of the border while no files are over it.
fn resting(theme: &Theme) -> Color {
    theme.border.lerp(theme.muted, 0.6)
}

/// The first three names, and how many more there are.
fn some_of(names: &[String]) -> String {
    let more = names.len().saturating_sub(MOST_NAMES);
    let more = (more > 0).then(|| format!("+{more}"));
    names.iter().take(MOST_NAMES).cloned().chain(more).collect::<Vec<_>>().join(", ")
}

/// The name of the file at `path`.
fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// A dashed line just inside of the edge of the canvas, with round corners, `ran` px on its way round.
fn dashes(c: &mut Canvas, round: f32, width: f32, ran: f32, color: Color) {
    let inset = width / 2.;
    let (w, h) = (c.size.w - width, c.size.h - width);
    let r = round.min(w / 2.).min(h / 2.).max(0.);
    if w <= 0. || h <= 0. {
        return;
    }
    let (across, down, turn) = (w - 2. * r, h - 2. * r, r * FRAC_PI_2);
    let around = 2. * (across + down) + 4. * turn;
    // The place at `way` px from the left end of the upper edge.
    let place = |way: f32| -> Point {
        let mut way = way.rem_euclid(around);
        // Each side with the corner after it: where it begins, which way it goes, and how long it is.
        for (x, y, angle, long) in
            [(r, 0., 0., across), (w, r, FRAC_PI_2, down), (w - r, h, PI, across), (0., h - r, -FRAC_PI_2, down)]
        {
            let (dx, dy) = (f32::cos(angle), f32::sin(angle));
            if way <= long {
                return point(inset + x + dx * way, inset + y + dy * way);
            }
            way -= long;
            if way <= turn {
                let turned = way / r.max(1e-3);
                let (forward, side) = (r * turned.sin(), r * (1. - turned.cos()));
                let (x, y) = (x + dx * long, y + dy * long);
                return point(inset + x + dx * forward - dy * side, inset + y + dy * forward + dx * side);
            }
            way -= turn;
        }
        point(inset + r, inset)
    };
    // A whole number of dashes goes round, so that none is cut.
    let count = (around / (DASH + GAP)).round().max(1.);
    let (pitch, dash) = (around / count, DASH * around / count / (DASH + GAP));
    for i in 0..count as usize {
        let from = ran + i as f32 * pitch;
        let points = [0., 0.33, 0.67, 1.].map(|share| place(from + dash * share));
        c.polyline(&points, width, color);
    }
}

/// How it goes with a file, for the `state` of a [`Theme::file_row`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum FileState {
    /// It has not begun.
    #[default]
    Waiting,
    /// So much of it has gone, from 0 to 1.
    Sending(f32),
    /// It is there.
    Done,
    /// It did not work, for this reason, such as "No connection".
    Failed(String),
}

/// What the user wants to do with a file in a [`Theme::file_row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAct {
    /// Take it out of the list, and stop to send it.
    Remove,
    /// Send it again, after it failed.
    Again,
}

/// The words of a [`Theme::file_row`]. They are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRowOptions {
    /// What it says of a file that waits, and of one that is there.
    pub waiting: String,
    /// See `waiting`.
    pub done: String,
    /// The names of its two buttons, before the name of the file: "Remove" and "Try again".
    pub remove: String,
    /// See `remove`.
    pub again: String,
}

impl Default for FileRowOptions {
    fn default() -> FileRowOptions {
        let [waiting, done, remove, again] = ["Waiting", "Done", "Remove", "Try again"].map(String::from);
        FileRowOptions { waiting, done, remove, again }
    }
}

struct Row {
    theme: Given<Theme>,
    options: Given<FileRowOptions>,
    bytes: Cell<u64>,
    state: Value<FileState>,
    root: Slot,
    words: Slot,
    sign: Slot,
    again: Slot,
    bar: Slot,
    /// How long the bar is, and how much of it shows.
    share: Cell<Spring>,
    seen: Cell<Spring>,
    moves: Moves,
    on_act: Callback<FileAct>,
}

fn clean(state: FileState) -> FileState {
    match state {
        FileState::Sending(share) => FileState::Sending(if share.is_nan() { 0. } else { share.clamp(0., 1.) }),
        other => other,
    }
}

/// A size as people read it, such as "2.4 MB".
fn size_of(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64;
    let mut unit = "";
    for next in ["KB", "MB", "GB", "TB"] {
        // What would be written as 1000 has the next unit.
        if size < 999.5 {
            break;
        }
        (size, unit) = (size / 1000., next);
    }
    if size < 9.95 { format!("{size:.1} {unit}") } else { format!("{size:.0} {unit}") }
}

/// The length of the bar in a state, and whether it shows.
fn bar_of(state: &FileState) -> (Option<f32>, bool) {
    match state {
        FileState::Waiting => (Some(0.), false),
        FileState::Sending(share) => (Some(*share), true),
        FileState::Done => (Some(1.), false),
        FileState::Failed(_) => (None, true),
    }
}

impl Row {
    fn words(&self) -> String {
        let options = self.options.get();
        let now = match self.state.get() {
            FileState::Waiting => options.waiting.clone(),
            FileState::Sending(share) => format!("{:.0}%", share * 100.),
            FileState::Done => options.done.clone(),
            FileState::Failed(why) => why,
        };
        format!("{} · {now}", size_of(self.bytes.get()))
    }

    fn ink(&self) -> Color {
        let theme = self.theme.get();
        if matches!(self.state.get(), FileState::Failed(_)) { theme.danger } else { theme.muted }
    }

    fn tone(&self) -> Option<Tone> {
        match self.state.get() {
            FileState::Done => Some(Tone::Success),
            FileState::Failed(_) => Some(Tone::Danger),
            _ => None,
        }
    }

    fn paint_bar(&self, c: &mut Canvas) {
        let theme = self.theme.get();
        let color = match self.state.get() {
            FileState::Done => theme.success,
            FileState::Failed(_) => theme.danger,
            _ => theme.accent,
        };
        let seen = self.seen.get().now.clamp(0., 1.);
        c.rect(Rect::new(0., 0., c.size.w * self.share.get().now.clamp(0., 1.), c.size.h), color.opacity(seen));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut rests = true;
        for (spring, quick) in [(&self.share, 12.), (&self.seen, 7.)] {
            let mut now = spring.get();
            match secs {
                Some(secs) => now.step(secs, quick, 1.),
                None => now.jump(),
            }
            rests &= now.rests(0.001);
            spring.set(now);
        }
        self.bar.get().into_iter().for_each(|id| ui.repaint(id));
        !rests
    }
}

/// The row as what shows its state, which has to start its own animation.
struct Shown(Rc<Row>);

impl Lasting for Shown {
    fn fits(&self, next: &Self) -> bool {
        self.0.state.fits(&next.0.state)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let (row, next) = (&self.0, &next.0);
        row.on_act.go_on(&next.on_act);
        let anew = row.theme.go_on(&next.theme) | row.options.go_on(&next.options);
        let anew = anew | (row.bytes.replace(next.bytes.get()) != next.bytes.get());
        row.state.go_on(ui, self, &next.state, false);
        if anew {
            self.show(ui, row.state.get());
        }
    }
}

impl Show<FileState> for Shown {
    fn show(&self, ui: &mut Ui, state: FileState) {
        let row = &self.0;
        let words = row.words();
        if let Some(node) = row.words.get() {
            ui.set_text(node, &words);
            ui.set_text_color(node, row.ink());
        }
        if let Some(root) = row.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Text(words));
        }
        let show = |ui: &mut Ui, slot: &Slot, on: Option<Display>| {
            if let Some(id) = slot.get() {
                ui.set_style(id, |s| s.display = on.unwrap_or(Display::None));
            }
        };
        show(ui, &row.sign, row.tone().map(|_| Display::Block));
        show(ui, &row.again, matches!(state, FileState::Failed(_)).then_some(Display::Flex));
        row.sign.get().into_iter().for_each(|id| ui.repaint(id));
        let (share, is_seen) = bar_of(&state);
        let aim = |spring: &Cell<Spring>, aim: f32| {
            let mut to = spring.get();
            to.aim = aim;
            spring.set(to);
        };
        share.into_iter().for_each(|share| aim(&row.share, share));
        aim(&row.seen, f32::from(is_seen));
        if let Some(bar) = row.bar.get() {
            let row = row.clone();
            run(ui, bar, &row.moves.clone(), move |ui, _, secs| row.step(ui, secs));
        }
    }
}

impl Theme {
    /// A place for files with a dashed border. The user drops files of the system on it, or presses it, or Enter while it
    /// has the focus, and chooses them in the dialog of the system. `on_files` is called with those that it takes; the
    /// others are named in it. While files are over it, its border runs and the arrow goes down into the tray. It is as
    /// wide as its parent. Show each file with a [`Theme::file_row`]. In a browser no files come.
    ///
    /// ```
    /// use organza_widgets::{FileDropOptions, Theme};
    ///
    /// let pictures = FileDropOptions {
    ///     words: "PNG or JPG".into(),
    ///     extensions: vec!["png".into(), "jpg".into()],
    ///     ..Default::default()
    /// };
    /// let zone = Theme::light().file_drop(&pictures, |_, files| println!("{files:?}"));
    /// # let _ = zone;
    /// ```
    pub fn file_drop(&self, options: &FileDropOptions, on_files: impl FnMut(&mut Ui, Vec<PathBuf>) + 'static) -> El {
        let zone = Rc::new(Zone {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            root: Slot::default(),
            edge: Slot::default(),
            picture: Slot::default(),
            words: Slot::default(),
            is_over: Cell::new(false),
            over: Cell::default(),
            ran: Cell::new(0.),
            moves: Moves::default(),
            refused: RefCell::default(),
            on_files: Callback::new(on_files),
        });
        let shared = Local::of(&zone);
        let painted = |slot: &Slot, paint: fn(&Zone, &mut Canvas)| {
            let shared = shared.clone();
            canvas(move |c: &mut Canvas| paint(&shared.get(), c)).slot(slot).access_hidden().ignore_pointer()
        };
        let edge = painted(&zone.edge, Zone::paint_edge).absolute().left(0.).top(0.).size_full();
        let picture = painted(&zone.picture, Zone::paint_picture).flex_shrink_0().size(PICTURE);
        let title = text(&*options.title).font_weight(FONT_SEMIBOLD).text_color(self.text).text_center();
        let words = text(&*options.words)
            .slot(&zone.words)
            .text_size(self.text_size * SMALL)
            .text_color(self.muted)
            .text_center()
            .when(options.words.is_empty(), El::hidden);
        let (pressed, dropped, over) = (shared.clone(), shared.clone(), shared.clone());
        div()
            .local(&shared)
            .slot(&zone.root)
            .role(Role::Button)
            .access_label(&*options.title)
            .when(!options.words.is_empty(), |zone| zone.access_help(&*options.words))
            .relative()
            .w_full()
            .min_h(HEIGHT)
            .p(16.)
            .flex_col()
            .items_center()
            .justify_center()
            .gap(6.)
            .text_size(self.text_size)
            .rounded(self.radius + 6.)
            .cursor(Cursor::Pointer)
            .hover_bg(self.hover)
            .focusable()
            .focus_ring(self.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .child(edge)
            .child(picture)
            .child(title)
            .child(words)
            .on_click(move |ui, _| {
                let dialog = pressed.get().options.get().dialog();
                let pressed = pressed.clone();
                ui.choose_files(dialog, move |ui, files| pressed.get().take(ui, files));
            })
            .on_drop::<Files>(move |ui, _, files, _| dropped.get().take(ui, files.0.clone()))
            .on_drop_over(move |ui, _, on| over.get().turn(ui, on))
    }

    /// The row of a file with its `name`, its size in `bytes` and how it goes with it: a bar that fills while it is sent,
    /// then a check mark, or in red what went wrong with a button to try again. Give it a [`Value`] and set that as the
    /// work goes on. The cross and that button call `on_act`. It is as wide as its parent: put rows under each other in a
    /// [`Role::List`].
    ///
    /// ```
    /// use organza_widgets::{FileRowOptions, FileState, Theme, Value};
    ///
    /// let state = Value::new(FileState::Sending(0.4));
    /// let row = Theme::light().file_row("harbour.jpg", 2_400_000, &state, &FileRowOptions::default(), |_, act| {
    ///     println!("{act:?}");
    /// });
    /// # let _ = row;
    /// ```
    pub fn file_row(
        &self,
        name: &str,
        bytes: u64,
        state: impl Into<Value<FileState>>,
        options: &FileRowOptions,
        on_act: impl FnMut(&mut Ui, FileAct) + 'static,
    ) -> El {
        let state = state.into().cleaned(clean);
        let (share, is_seen) = bar_of(&state.get());
        let row = Rc::new(Row {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            bytes: Cell::new(bytes),
            state: state.clone(),
            root: Slot::default(),
            words: Slot::default(),
            sign: Slot::default(),
            again: Slot::default(),
            bar: Slot::default(),
            share: Cell::new(Spring::at(share.unwrap_or(1.))),
            seen: Cell::new(Spring::at(f32::from(is_seen))),
            moves: Moves::default(),
            on_act: Callback::new(on_act),
        });
        let shown = Rc::new(Shown(row.clone()));
        state.shown_by(&shown);
        let shared = Local::of(&shown);
        let (barred, signed) = (shared.clone(), shared.clone());
        let small = self.text_size * SMALL;
        let title = text(name).truncate_middle().font_weight(FONT_SEMIBOLD).text_color(self.text);
        let words = row.words();
        let line = text(&*words).slot(&row.words).truncate().tabular_numbers().text_size(small).text_color(row.ink());
        let mark = canvas(move |c: &mut Canvas| {
            let shown = signed.get();
            if let Some(tone) = shown.0.tone() {
                sign(c, tone, shown.0.theme.get().ink(tone));
            }
        });
        let mark = mark.slot(&row.sign).access_hidden().flex_shrink_0().size(SIGN + 2.);
        let has_failed = matches!(state.get(), FileState::Failed(_));
        let again = self.file_button(&shared, &options.again, name, FileAct::Again, paint_again);
        let bar = canvas(move |c: &mut Canvas| barred.get().0.paint_bar(c)).slot(&row.bar).access_hidden();
        div()
            .local(&shared)
            .slot(&row.root)
            .role(Role::ListItem)
            .access_label(name)
            .access_value(AccessValue::Text(words))
            .relative()
            .w_full()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(12.)
            .px(12.)
            .py(10.)
            .overflow_hidden()
            .rounded(self.radius)
            .border(1.)
            .border_color(self.edge())
            .bg(self.surface)
            .text_size(self.text_size)
            .disabled_opacity(DISABLED)
            .child(self.file_page(name))
            .child(div().flex_1().min_w_0().flex_col().gap(1.).child(title).child(line))
            .child(mark.when(row.tone().is_none(), El::hidden))
            .child(again.slot(&row.again).when(!has_failed, El::hidden))
            .child(self.file_button(&shared, &options.remove, name, FileAct::Remove, paint_cross))
            .child(bar.absolute().left(0.).right(0.).bottom(0.).h(BAR))
    }

    /// A page with a folded corner and the kind of the file on it.
    fn file_page(&self, name: &str) -> El {
        let kind = Path::new(name).extension().map(|kind| kind.to_string_lossy().to_uppercase()).unwrap_or_default();
        let kind: String = kind.chars().take(4).collect();
        let (paper, edge) = (self.hover, self.border);
        let page = canvas(move |c: &mut Canvas| {
            let (w, h, fold) = (c.size.w, c.size.h, c.size.w * 0.3);
            c.rounded_rect(Rect::new(0., 0., w - fold, h), Corners { tl: 4., bl: 4., ..Corners::default() }, paper);
            c.rounded_rect(Rect::new(w - fold, fold, fold, h - fold), Corners { br: 4., ..Corners::default() }, paper);
            c.triangle(point(w - fold, 0.), point(w - fold, fold), point(w, fold), edge);
        });
        div()
            .access_hidden()
            .relative()
            .flex_shrink_0()
            .w(PAGE * 0.84)
            .h(PAGE)
            .flex()
            .items_end()
            .justify_center()
            .pb(5.)
            .child(page.absolute().left(0.).top(0.).size_full())
            .child(
                text(kind).text_size(9.).font_weight(700).line_height(11.).whitespace_nowrap().text_color(self.muted),
            )
    }

    fn file_button(
        &self,
        shared: &Local<Rc<Shown>>,
        word: &str,
        name: &str,
        act: FileAct,
        paint: fn(&mut Canvas, Color),
    ) -> El {
        let (pressed, ink) = (shared.clone(), self.muted);
        div()
            .role(Role::Button)
            .access_label(format!("{word} {name}"))
            .focusable()
            .focus_ring(self.focus, 2., 0.)
            .cursor(Cursor::Pointer)
            .flex_shrink_0()
            .size(28.)
            .flex()
            .items_center()
            .justify_center()
            .rounded(self.radius)
            .hover_bg(self.hover)
            .active_bg(self.pressed)
            .child(canvas(move |c: &mut Canvas| paint(c, ink)).size(12.))
            .on_click(move |ui: &mut Ui, _: NodeId| {
                pressed.get().0.on_act.call(ui, act);
            })
    }
}

fn paint_cross(c: &mut Canvas, ink: Color) {
    let (w, h) = (c.size.w, c.size.h);
    c.line(point(1., 1.), point(w - 1., h - 1.), 1.6, ink);
    c.line(point(w - 1., 1.), point(1., h - 1.), 1.6, ink);
}

/// An arrow that goes round.
fn paint_again(c: &mut Canvas, ink: Color) {
    let (middle, r) = (point(c.size.w / 2., c.size.h / 2.), c.size.w / 2. - 0.8);
    c.arc(middle, r, 0.9, 5., 1.6, ink);
    let (x, y) = (c.size.w - 1.2, 0.8);
    c.polyline(&[point(x, y), point(x, y + 4.), point(x - 4., y + 4.)], 1.6, ink);
}

#[cfg(test)]
mod tests {
    use organza::{AccessNode, AccessValue, Role, Ui, div, point};

    use super::*;
    use crate::test_support::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|name| Path::new("/home/ada").join(name)).collect()
    }

    fn pictures() -> FileDropOptions {
        FileDropOptions {
            words: "PNG or JPG".into(),
            extensions: vec![".png".into(), "jpg".into()],
            kind: "Pictures".into(),
            ..Default::default()
        }
    }

    fn node(ui: &Ui, role: Role) -> AccessNode {
        ui.access_tree().into_iter().find(|n| n.role == role).expect("it is listed")
    }

    #[test]
    fn it_takes_the_files_of_its_kinds_and_names_the_others() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().file_drop(&pictures(), logging(&log)));
        let at = centre(&ui, widget(&ui));
        assert!(ui.files_drop(at, paths(&["a.PNG", "notes.txt", "b.jpg", "folder"])));
        assert_eq!(log.borrow().as_slice(), [paths(&["a.PNG", "b.jpg"])]);
        assert_eq!(node(&ui, Role::Button).help, "Not a file for this place: notes.txt, folder");
        ui.files_drop(at, paths(&["notes.txt"]));
        assert_eq!(log.borrow().len(), 1, "it tells of nothing when it takes none");
        ui.files_drop(at, paths(&["c.jpg"]));
        assert_eq!(node(&ui, Role::Button).help, "PNG or JPG", "the names go with the next files");
    }

    #[test]
    fn it_names_three_of_many_and_says_how_many_more_there_are() {
        let mut ui = ui_with(Theme::light().file_drop(&pictures(), |_, _| {}));
        let at = centre(&ui, widget(&ui));
        let names: Vec<_> = (1..=40).map(|i| format!("{i}.txt")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        for (count, wanted) in [(3, "1.txt, 2.txt, 3.txt"), (40, "1.txt, 2.txt, 3.txt, +37")] {
            ui.files_drop(at, paths(&names[..count]));
            assert_eq!(node(&ui, Role::Button).help, format!("Not a file for this place: {wanted}"));
        }
    }

    #[test]
    fn it_takes_no_files_while_it_is_turned_off() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().file_drop(&pictures(), logging(&log)));
        let zone = widget(&ui);
        let at = centre(&ui, zone);
        ui.files_over(at, &paths(&["a.png"]));
        ui.set_disabled(zone, true);
        ui.prepare();
        assert!(!ui.files_drop(at, paths(&["a.png"])));
        assert!(!ui.files_over(at, &paths(&["a.png"])) && !ui.files_drop(at, paths(&["a.png"])));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_press_and_enter_open_the_dialog_of_the_system() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().file_drop(&pictures(), logging(&log)));
        let zone = widget(&ui);
        click_on(&mut ui, zone);
        let (id, dialog) = ui.take_file_dialog().unwrap();
        assert_eq!(dialog, FileDialog::open_many().filter("Pictures", &[".png", "jpg"]));
        ui.answer_file_dialog(id, Vec::new());
        assert!(log.borrow().is_empty(), "nothing was chosen");
        tab(&mut ui);
        key(&mut ui, "enter");
        let (id, _) = ui.take_file_dialog().unwrap();
        ui.answer_file_dialog(id, paths(&["a.png"]));
        assert_eq!(log.borrow().len(), 1);
        let mut ui = ui_with(Theme::light().file_drop(&FileDropOptions::default(), |_, _| {}));
        let zone = widget(&ui);
        click_on(&mut ui, zone);
        assert_eq!(ui.take_file_dialog().unwrap().1, FileDialog::open_many(), "it takes all");
    }

    #[test]
    fn the_border_runs_while_files_are_over_it_and_rests_after_that() {
        for reduced in [false, true] {
            let mut film = Film::with_motion(Theme::light().file_drop(&pictures(), |_, _| {}), reduced);
            assert_eq!(film.rest(), 0);
            let muted = resting(&Theme::light()).pack_premul();
            let dashes = |film: &Film| film.drawn(|i| i.color == muted).len();
            assert!(dashes(&film) > 60);
            let at = centre(&film.ui, widget(&film.ui));
            film.ui.files_over(at, &paths(&["a.png"]));
            film.go(2.);
            assert_eq!((film.ui.wants_frame(), dashes(&film)), (!reduced, 0));
            film.ui.files_exit();
            film.rest();
            assert!(dashes(&film) > 60);
        }
    }

    #[test]
    fn dashes_go_round_without_leaving_the_box() {
        for (w, h, round) in [(300., 148., 12.), (40., 200., 60.), (5., 5., 0.), (1., 9., 3.)] {
            let edge = canvas(move |c: &mut Canvas| dashes(c, round, 1.5, 3., Color::BLACK)).w(w).h(h);
            let film = Film::of(div().items_start().child(edge));
            let drawn = film.drawn(|i| i.color == Color::BLACK.pack_premul());
            assert!(!drawn.is_empty() || w < 1.5);
            for i in drawn {
                assert!(i.rect.iter().all(|v| v.is_finite()) && i.rect[0] >= -9. && i.rect[1] >= -9., "{i:?}");
            }
        }
    }

    #[test]
    fn a_size_is_written_as_people_read_it() {
        let sizes = [0, 999, 1000, 2_449_000, 9_960_000, 999_600, 128_000_000, 3_000_000_000_000_000];
        assert_eq!(sizes.map(size_of), ["0 B", "999 B", "1.0 KB", "2.4 MB", "10 MB", "1.0 MB", "128 MB", "3000 TB"]);
    }

    fn said(ui: &Ui) -> String {
        match node(ui, Role::ListItem).value {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    fn buttons(ui: &Ui) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Button).map(|n| n.label).collect()
    }

    #[test]
    fn a_row_shows_how_it_goes_and_its_bar_glides() {
        let theme = Theme::light();
        let state = Value::new(FileState::Waiting);
        let mut film = Film::of(theme.file_row("a.jpg", 2_400_000, &state, &FileRowOptions::default(), |_, _| {}));
        let bar = |film: &Film, color: Color| {
            film.drawn(|i| i.color == color.pack_premul() && i.rect[3] == BAR).first().map(|i| i.rect[2])
        };
        assert_eq!((said(&film.ui).as_str(), film.rest()), ("2.4 MB · Waiting", 0));
        state.set(&mut film.ui, FileState::Sending(0.5));
        film.go(0.1);
        assert_eq!(said(&film.ui), "2.4 MB · 50%");
        assert!(film.rest() > 5);
        assert_eq!(bar(&film, theme.accent), Some(0.5 * 398.));
        state.set(&mut film.ui, FileState::Failed("No connection".into()));
        film.rest();
        assert_eq!((said(&film.ui).as_str(), bar(&film, theme.danger)), ("2.4 MB · No connection", Some(199.)));
        assert_eq!(buttons(&film.ui), ["Try again a.jpg", "Remove a.jpg"]);
        state.set(&mut film.ui, FileState::Done);
        film.rest();
        assert_eq!((said(&film.ui).as_str(), bar(&film, theme.success)), ("2.4 MB · Done", None));
        assert_eq!(buttons(&film.ui), ["Remove a.jpg"]);
        assert!(!film.drawn(|i| i.color == theme.success.pack_premul()).is_empty(), "it has a check mark");
        state.set(&mut film.ui, FileState::Sending(f32::NAN));
        assert_eq!(state.get(), FileState::Sending(0.));
    }

    #[test]
    fn its_buttons_tell_what_to_do_with_the_file() {
        let log = Log::default();
        let failed = FileState::Failed("No connection".into());
        let row = Theme::light().file_row("a.jpg", 1, failed, &FileRowOptions::default(), logging(&log));
        let mut ui = ui_with(row);
        for _ in 0..2 {
            tab(&mut ui);
            key(&mut ui, "enter");
        }
        assert_eq!(log.borrow().as_slice(), [FileAct::Again, FileAct::Remove]);
        click(&mut ui, point(60., 20.));
        assert_eq!(log.borrow().len(), 2, "a press on the row itself does nothing");
    }
}
