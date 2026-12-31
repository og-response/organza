//! The steps that an assistant thinks in, one after the other.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::style::LengthPercentageAuto;
use organza::{
    Canvas, Color, Corners, Cursor, El, FONT_SEMIBOLD, Lasting, Local, Rect, Role, Slot, Ui, View, canvas, div, point,
    text,
};

use crate::Theme;
use crate::effects::{ease_out, part};
use crate::select::chevron;
use crate::show::first_part;

/// The side of the mark before a step, and the space between two steps.
const MARK: f32 = 18.;
const APART: f32 = 12.;
/// The size of a note and of the time, as a share of the theme's.
const SMALL: f32 = 0.87;
/// How long the steps take to fold, a new one to come, and a check mark to be drawn.
const FOLD: Duration = Duration::from_millis(240);
const COME: Duration = Duration::from_millis(260);
const DRAWN: Duration = Duration::from_millis(320);
const SECOND: Duration = Duration::from_secs(1);
/// The turn of the arrow while the steps are folded, in degrees.
const FOLDED: f32 = -90.;

/// A step, and what is written under it.
#[derive(Clone, Default)]
struct Step {
    words: String,
    note: String,
}

/// What is drawn.
struct Look {
    title: String,
    steps: Vec<Step>,
    /// Whether it goes on.
    goes: bool,
    /// Whether the steps show, or are on the way to that.
    is_open: bool,
    /// Whether they are off the page. They are not while they fold.
    is_folded: bool,
}

struct State {
    theme: Theme,
    /// When it began, by the time of the frames. None before its first frame.
    began: Cell<Option<Instant>>,
    /// The seconds that show.
    seconds: Cell<u64>,
    /// The words with the time, which have the timer.
    time: Slot,
    /// The box that is as high as what shows of the steps, and what is in it.
    shutter: Slot,
    inner: Slot,
}

/// The steps that an assistant thinks in. Make them with [`Theme::thinking_steps`], put [`ThinkingSteps::el`] on the page and
/// keep them, as in the state of a view: a clone is the same steps.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::Theme;
///
/// let steps = Theme::light().thinking_steps("Thinking");
/// let page = div().size_full().flex_col().child(steps.el());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// steps.push(&mut ui, "Reading three files");
/// steps.push(&mut ui, "Looking for numbers");
/// steps.note(&mut ui, "The second file has a table.");
/// steps.finish(&mut ui, "Thought it through");
/// ```
#[derive(Clone)]
pub struct ThinkingSteps {
    state: Rc<State>,
    view: View<Look>,
}

impl Theme {
    /// The steps in which an assistant thinks, under a `title` such as "Thinking" with the time that it has taken. The app
    /// adds each step as it begins with [`ThinkingSteps::push`]: the one before gets a check mark, and a light runs over the
    /// words of the new one. [`ThinkingSteps::finish`] ends the last one and folds them all, and a press on the title opens
    /// and folds them. They need a frame only while they go on. See [`ThinkingSteps`].
    pub fn thinking_steps(&self, title: &str) -> ThinkingSteps {
        let state = Rc::new(State {
            theme: self.clone(),
            began: Cell::new(None),
            seconds: Cell::new(0),
            time: Slot::default(),
            shutter: Slot::default(),
            inner: Slot::default(),
        });
        let look = Look { title: title.to_string(), steps: Vec::new(), goes: true, is_open: true, is_folded: false };
        let drawn = state.clone();
        ThinkingSteps { state, view: View::new(look, move |look, view| drawn.draw(look, view)) }
    }
}

impl ThinkingSteps {
    /// The steps for the page, as wide as their parent. They have one place there.
    pub fn el(&self) -> El {
        div().local(&Local::of(&self.state)).flex_col().min_w_0().child(self.view.el())
    }

    /// Begins the next step, and marks the one before as done. A screen reader says it. After [`ThinkingSteps::finish`] it
    /// does nothing.
    pub fn push(&self, ui: &mut Ui, words: &str) {
        if self.view.read(|look| look.goes) {
            let step = Step { words: words.to_string(), note: String::new() };
            self.view.update(ui, |look| look.steps.push(step));
        }
    }

    /// Writes `words` under the last step, in the place of those that were there: what the assistant says to itself. Call it
    /// with all of them each time that more come.
    pub fn note(&self, ui: &mut Ui, words: &str) {
        self.view.update(ui, |look| {
            if let Some(step) = look.steps.last_mut() {
                step.note = words.to_string();
            }
        });
    }

    /// Ends the last step, stops the time, and folds the steps under another title, such as "Thought it through".
    pub fn finish(&self, ui: &mut Ui, title: &str) {
        if self.view.read(|look| look.goes) {
            self.state.count(ui);
            self.view.update(ui, |look| (look.goes, look.title) = (false, title.to_string()));
            self.set_open(ui, false);
        }
    }

    /// Whether the steps show, and not the title alone.
    pub fn is_open(&self) -> bool {
        self.view.read(|look| look.is_open)
    }

    /// Opens or folds the steps, as a press on the title does.
    pub fn set_open(&self, ui: &mut Ui, is_open: bool) {
        self.state.fold(ui, &self.view, is_open);
    }
}

/// The time in minutes and seconds.
fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl State {
    /// Notes how long it has gone on by now, and shows that. Returns the time until the next second.
    fn count(&self, ui: &mut Ui) -> Duration {
        let now = ui.frame_time();
        let began = self.began.get().unwrap_or(now);
        self.began.set(Some(began));
        let gone = now.saturating_duration_since(began);
        if self.seconds.replace(gone.as_secs()) != gone.as_secs()
            && let Some(time) = self.time.get()
        {
            ui.set_text(time, &clock(gone.as_secs()));
        }
        SECOND - Duration::from_nanos(gone.subsec_nanos().into())
    }

    /// Counts the seconds for as long as it goes on.
    fn tick(self: Rc<Self>, ui: &mut Ui, view: View<Look>) {
        if view.read(|look| look.goes) {
            let wait = self.count(ui);
            if let Some(time) = self.time.get() {
                ui.after(time, wait, move |ui, _| self.tick(ui, view));
            }
        }
    }

    fn fold(&self, ui: &mut Ui, view: &View<Look>, is_open: bool) {
        if view.read(|look| look.is_open) == is_open {
            return;
        }
        view.update(ui, |look| {
            look.is_open = is_open;
            look.is_folded &= !is_open;
        });
        let (Some(shutter), inner) = (self.shutter.get(), self.inner.clone()) else {
            return view.update(ui, |look| look.is_folded = !is_open);
        };
        let from = ui.layout_size(shutter).map_or(0., |size| size.h);
        let high = |h| if h < 0. { LengthPercentageAuto::Auto } else { LengthPercentageAuto::Length(h) };
        ui.set_style(shutter, |s| s.max_size.height = high(from));
        let view = view.clone();
        ui.animate_own(shutter, FOLD, move |ui, shutter, t| {
            let all = inner.get().and_then(|inner| ui.layout_size(inner)).map_or(0., |size| size.h);
            let to = if is_open { all } else { 0. };
            let now = if t >= 1. && is_open { -1. } else { from + (to - from) * t };
            ui.set_style(shutter, |s| s.max_size.height = high(now));
            if t >= 1. && !is_open {
                view.update(ui, |look| look.is_folded = true);
            }
        });
    }

    fn draw(self: &Rc<Self>, look: &Look, view: &View<Look>) -> El {
        let theme = &self.theme;
        let small = theme.text_size * SMALL;
        let ink = theme.muted;
        let (state, pressed, is_open) = (self.clone(), view.clone(), look.is_open);
        let (ticks, ticked) = (self.clone(), view.clone());
        let time = text(clock(self.seconds.get()))
            .slot(&self.time)
            .flex_shrink_0()
            .tabular_numbers()
            .text_size(small)
            .text_color(ink)
            .animate_own(Duration::ZERO, move |ui, _, _| ticks.clone().tick(ui, ticked.clone()));
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink))
            .flex_shrink_0()
            .w(10.)
            .h(6.)
            .rotate(if is_open { 0. } else { FOLDED })
            .transition(FOLD);
        let title = text(&*look.title).min_w_0().text_size(theme.text_size).font_weight(FONT_SEMIBOLD);
        let head = div()
            .role(Role::Button)
            .access_expanded(is_open)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(10.)
            .px(8.)
            .py(8.)
            .rounded(theme.radius)
            .hover_bg(theme.hover)
            .focus_ring(theme.focus, 2., -2.)
            .child(title.text_color(theme.text))
            .child(time)
            .child(div().flex_1())
            .child(arrow)
            .on_click(move |ui, _| state.fold(ui, &pressed, !is_open));
        let last = look.steps.len().saturating_sub(1);
        let steps = look.steps.iter().enumerate();
        let steps = steps.map(|(i, step)| self.step(step, look.goes && i == last, i == last).key(i));
        let inner = div().slot(&self.inner).role(Role::List).flex_col().flex_shrink_0().px(8.).pt(8.).children(steps);
        let shutter = div().slot(&self.shutter).flex_col().overflow_hidden().child(inner);
        // It takes no room and draws nothing.
        let now = if look.goes { look.steps.last().map_or("", |step| &step.words) } else { &look.title };
        let said = text(now).role(Role::Status).absolute().size(1.).overflow_hidden().opacity(0.);
        let body = div().flex_col().when(look.is_folded, El::hidden).child(shutter);
        div().relative().flex_col().min_w_0().child(head).child(body).child(said)
    }

    /// A step that goes on `now`, or is done. The line under its mark goes to the next one, but not from the `last`.
    fn step(&self, step: &Step, now: bool, last: bool) -> El {
        let theme = &self.theme;
        let mark = if now {
            theme.spinner().size(MARK).access_hidden().key("spinner")
        } else {
            done(theme.accent, theme.on_accent).key("mark")
        };
        let words = if now {
            theme.shimmer_text_in(&*step.words, theme.muted, theme.text).key("now")
        } else {
            div().key("done").child(text(&*step.words).text_color(theme.muted))
        };
        let note = (!step.note.is_empty()).then(|| {
            let note = text(&*step.note).key("note").text_size(theme.text_size * SMALL);
            note.text_color(theme.muted.opacity(0.85)).pt(3.)
        });
        // The mark stands beside the middle of the first line.
        let line = theme.line();
        let way = div().flex_1().w(1.5).min_h(APART * 0.4).bg(theme.border).when(last, |way| way.opacity(0.));
        let marks = div().flex_col().flex_shrink_0().items_center().gap(4.).pt((line - MARK).max(0.) / 2.);
        div()
            .role(Role::ListItem)
            .access_label(&*step.words)
            .flex_row()
            .gap(11.)
            .enter_from(|p| (p.opacity, p.transform.translate) = (0., point(0., 8.)))
            .translate(0., 0.)
            .transition(COME)
            .child(marks.child(mark).child(way))
            .child(div().flex_1().min_w_0().flex_col().pb(APART).text_size(theme.text_size).child(words).children(note))
    }
}

/// A disc with a check mark, which is drawn from its start as the step is done.
fn done(fill: Color, ink: Color) -> El {
    let share = Local::new(0f32);
    let drawn = share.clone();
    canvas(move |c: &mut Canvas| {
        let (side, t) = (c.size.w, share.get());
        let grown = side * (0.4 + 0.6 * ease_out(part(t, 0., 0.6)));
        let edge = (side - grown) / 2.;
        c.rounded_rect(Rect::new(edge, edge, grown, grown), Corners::all(grown / 2.), fill);
        let at = |x: f32, y: f32| point(side * x, side * y);
        let mark = first_part([at(0.29, 0.52), at(0.44, 0.67), at(0.72, 0.35)], ease_out(part(t, 0.35, 1.)));
        c.polyline(&mark, 1.7, ink);
    })
    .local(&drawn.clone())
    .flex_shrink_0()
    .size(MARK)
    .access_hidden()
    .animate_own(DRAWN, move |ui, id, t| {
        drawn.set(t);
        ui.repaint(id);
    })
}

impl Lasting for State {
    /// Other steps have other words.
    fn fits(&self, next: &Self) -> bool {
        std::ptr::eq(self, next)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}
