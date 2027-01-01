//! A button that shows how its work goes.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Canvas, Color, Corners, Cursor, El, Lasting, Local, NodeId, Point, Rect, Role, Slot, Ui, canvas, div, point, text,
};

use super::roll;
use crate::button::ink_on;
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring};
use crate::effects::{ease_out, part};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The side of the mark beside the words, and the width of its stroke.
const MARK: f32 = 14.;
const STROKE: f32 = 2.;
/// How fast the arc of a busy button turns, in degrees a second, and how much of a circle it is at the least and the most.
const SPIN: f32 = 400.;
const ARC: (f32, f32) = (40., 250.);
/// How many seconds the arc takes to get longer and shorter again, and a mark to be drawn.
const BREATH: f32 = 1.5;
const DRAWN: f32 = 0.32;
/// How far words come up from, in logical pixels.
const RISE: f32 = 7.;

/// How the work of a [`Theme::work_button`] goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Work {
    /// It has not begun: the button waits for a press.
    #[default]
    Idle,
    /// It goes on. The button takes no press.
    Busy,
    /// It is done.
    Done,
    /// It did not succeed. The button can be pressed again.
    Failed,
}

const ALL: [Work; 4] = [Work::Idle, Work::Busy, Work::Done, Work::Failed];

/// How the button looks now.
#[derive(Clone, Copy)]
struct Look {
    /// 1 when the button is as wide as its place, and 0 when it is a circle.
    wide: Spring,
    /// How much each of the states shows.
    shows: [Spring; 4],
    /// How long ago the state changed, in seconds, up to what a mark takes.
    since: f32,
    /// How long it has been busy.
    busy: f32,
}

impl Look {
    fn at(work: Work) -> Look {
        let share = |on: bool| Spring::at(if on { 1. } else { 0. });
        Look { wide: share(work != Work::Busy), shows: ALL.map(|w| share(w == work)), since: DRAWN, busy: 0. }
    }
}

/// What is drawn.
struct Drawn {
    theme: Given<Theme>,
    look: Cell<Look>,
    work: Cell<Work>,
    over: Cell<bool>,
    fill: Slot,
    rows: [Slot; 4],
    /// The marks of a button that is done, and of one that failed.
    marks: [Slot; 2],
    moves: Moves,
}

struct Button {
    drawn: Rc<Drawn>,
    names: Given<[String; 4]>,
    root: Slot,
    work: Value<Work>,
    on_press: Callback<NodeId>,
}

/// The words of a state that shows by `share`: how much they are seen and how far they are below their place.
fn words(share: f32) -> (f32, f32) {
    (part(share, 0.35, 1.), (1. - share.clamp(0., 1.)) * RISE)
}

/// The part `share` of the line through `points`, from its start.
pub(crate) fn first_part(points: [Point; 3], share: f32) -> [Point; 3] {
    let [a, b, c] = points;
    let between = |a: Point, b: Point, t: f32| point(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    let long = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    let turn = long(a, b) / (long(a, b) + long(b, c));
    let middle = between(a, b, (share / turn).min(1.));
    [a, middle, if share > turn { between(b, c, (share - turn) / (1. - turn)) } else { middle }]
}

impl Drawn {
    /// How much of the mark is drawn.
    fn mark(&self) -> f32 {
        ease_out(self.look.get().since / DRAWN)
    }

    fn color(&self, work: Work) -> Color {
        let theme = self.theme.get();
        match work {
            Work::Idle | Work::Busy => theme.main().0,
            Work::Done => theme.success,
            Work::Failed => theme.danger,
        }
    }

    /// Draws the box of the button, and the arc while it is busy.
    fn paint(&self, c: &mut Canvas) {
        let (look, theme) = (self.look.get(), self.theme.get());
        let (w, h) = (c.size.w, c.size.h);
        let wide = look.wide.now;
        let side = ((w - h) / 2. * (1. - wide)).min((w - h) / 2.).max(0.);
        let all: f32 = look.shows.iter().map(|s| s.now.max(0.)).sum::<f32>().max(1e-3);
        let mut fill = Color::TRANSPARENT;
        for (work, show) in ALL.into_iter().zip(look.shows) {
            let (color, share) = (self.color(work), show.now.max(0.) / all);
            fill.r += color.r * share;
            fill.g += color.g * share;
            fill.b += color.b * share;
            fill.a += color.a * share;
        }
        if self.over.get() && self.work.get() != Work::Busy {
            fill = fill.opacity(0.85);
        }
        let radius = h / 2. + (theme.round().min(h / 2.) - h / 2.) * wide.clamp(0., 1.);
        c.rounded_rect(Rect::new(side, 0., w - 2. * side, h), Corners::all(radius), fill);
        let busy = part(look.shows[Work::Busy as usize].now, 0.3, 1.);
        let breath = 0.5 - 0.5 * (look.busy / BREATH * std::f32::consts::TAU).cos();
        let sweep = ARC.0 + (ARC.1 - ARC.0) * breath;
        let start = look.busy * SPIN - sweep / 2.;
        let arc = (start.to_radians(), sweep.to_radians());
        c.arc(point(w / 2., h / 2.), h * 0.27, arc.0, arc.1, 2.5, theme.main().1.opacity(busy));
    }

    /// Shows the look that the button has now.
    fn put(&self, ui: &mut Ui) {
        let look = self.look.get();
        for (row, show) in self.rows.iter().zip(look.shows) {
            let (opacity, below) = words(show.now);
            if let Some(row) = row.get() {
                ui.set_paint(row, |p| (p.opacity, p.transform.translate) = (opacity, point(0., below)));
            }
        }
        [&self.fill, &self.marks[0], &self.marks[1]].into_iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
    }

    /// Moves on by a step.
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut look, busy) = (self.look.get(), self.work.get() == Work::Busy);
        let mut moves = busy || look.since < DRAWN;
        let Look { wide, shows, .. } = &mut look;
        for (spring, calm) in std::iter::once((wide, 0.72)).chain(shows.iter_mut().map(|show| (show, 1.))) {
            match secs {
                Some(secs) => spring.step(secs, 17., calm),
                None => spring.jump(),
            }
            moves |= !spring.rests(0.002);
        }
        match secs {
            Some(secs) => {
                look.since = (look.since + secs).min(DRAWN);
                // Less than an hour of it is enough to count, and both the arc and its turn go round in it.
                look.busy = (look.busy + secs) % 3600.;
            }
            None => (look.since, look.busy) = (DRAWN, BREATH / 2.),
        }
        self.look.set(look);
        self.put(ui);
        moves
    }

    /// Goes to the look of `work`.
    fn go(self: &Rc<Self>, ui: &mut Ui, work: Work) {
        let mut look = self.look.get();
        look.wide.aim = if work == Work::Busy { 0. } else { 1. };
        for (show, other) in look.shows.iter_mut().zip(ALL) {
            show.aim = if other == work { 1. } else { 0. };
        }
        if self.work.replace(work) != work {
            look.since = 0.;
            if work == Work::Busy {
                look.busy = 0.;
            }
        }
        self.look.set(look);
        // A view may have drawn it in its new look already: it starts from what the user saw.
        self.put(ui);
        self.play(ui);
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(id) = self.fill.get() {
            let drawn = self.clone();
            roll(ui, id, &self.moves, Rc::new(move |ui, _, secs| drawn.step(ui, secs)));
        }
    }
}

impl Lasting for Button {
    fn fits(&self, next: &Self) -> bool {
        self.work.fits(&next.work)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_press.go_on(&next.on_press);
        self.names.take(&next.names);
        self.drawn.theme.take(&next.drawn.theme);
        self.work.go_on(ui, self, &next.work, false);
        self.drawn.put(ui);
    }
}

impl Show<Work> for Button {
    fn show(&self, ui: &mut Ui, work: Work) {
        if let Some(root) = self.root.get() {
            let name = self.names.get()[work as usize].clone();
            ui.set_access(root, |a| (a.label, a.disabled) = (Some(name), work == Work::Busy));
        }
        self.drawn.go(ui, work);
    }
}

impl Theme {
    /// A button in the accent colour that shows how the work goes which it starts: it closes to a circle with a turning arc
    /// while that is busy, and opens again in the colour of success with a check mark, or in that of danger with a cross.
    /// `labels` are its words for each state of [`Work`], in their order. The words for a busy button are for a screen reader
    /// alone. A press, Enter or Space calls `on_press`, but not while it is busy. The app holds the state in a [`Value`]: set
    /// it to `Busy` in `on_press`, to `Done` or `Failed` when the work ends, and to `Idle` when the button is to be pressed
    /// anew. It is as wide as its longest words, so nothing beside it moves. With reduced motion the arc stands still.
    ///
    /// ```
    /// use organza_widgets::{Theme, Value, Work};
    ///
    /// let (theme, work) = (Theme::light(), Value::new(Work::Idle));
    /// let words = ["Save", "Saving", "Saved", "Try again"];
    /// let save = theme.work_button(words, &work, {
    ///     let work = work.clone();
    ///     move |ui, _| work.set(ui, Work::Busy)
    /// });
    /// # let _ = save;
    /// ```
    pub fn work_button(
        &self,
        labels: [&str; 4],
        work: impl Into<Value<Work>>,
        on_press: impl FnMut(&mut Ui, NodeId) + 'static,
    ) -> El {
        let held = work.into();
        let work = held.get();
        let look = Look::at(work);
        let drawn = Rc::new(Drawn {
            theme: Given::new(self.clone()),
            look: Cell::new(look),
            work: Cell::new(work),
            over: Cell::new(false),
            fill: Slot::default(),
            rows: Default::default(),
            marks: Default::default(),
            moves: Moves::default(),
        });
        let button = Rc::new(Button {
            drawn: drawn.clone(),
            names: Given::new(labels.map(str::to_string)),
            root: Slot::default(),
            work: held.clone(),
            on_press: Callback::new(on_press),
        });
        held.shown_by(&button);
        let button_root = button.root.clone();
        let button = Local::of(&button);
        let rows = ALL.map(|of| {
            let on = [self.main().0, self.main().0, self.success, self.danger][of as usize];
            let ink = if of == Work::Idle { self.main().1 } else { ink_on(on, [self.on_accent, self.text]) };
            let mark = |mark: usize| {
                let button = button.clone();
                let mark_el = canvas(move |c: &mut Canvas| {
                    let (s, share) = (c.size.w, button.get().drawn.mark());
                    let at = |x: f32, y: f32| point(s * x, s * y);
                    if mark == 0 {
                        c.polyline(&first_part([at(0.1, 0.55), at(0.4, 0.84), at(0.94, 0.2)], share), STROKE, ink);
                    } else {
                        let one = first_part([at(0.15, 0.15), at(0.5, 0.5), at(0.85, 0.85)], (share * 2.).min(1.));
                        let two = first_part([at(0.85, 0.15), at(0.5, 0.5), at(0.15, 0.85)], part(share, 0.5, 1.));
                        c.polyline(&one, STROKE, ink);
                        c.polyline(&two, STROKE, ink);
                    }
                });
                mark_el.slot(&drawn.marks[mark]).flex_shrink_0().size(MARK)
            };
            let (opacity, below) = words(look.shows[of as usize].now);
            let label = text(labels[of as usize]).whitespace_nowrap().text_size(self.text_size).text_color(ink);
            // Without a height, the rows lie on each other, and the button is as wide as the widest.
            let row = div()
                .slot(&drawn.rows[of as usize])
                .h(0.)
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(8.)
                .opacity(opacity)
                .translate(0., below);
            match of {
                Work::Idle => row.child(label),
                Work::Busy => row,
                Work::Done => row.child(mark(0)).child(label),
                Work::Failed => row.child(mark(1)).child(label),
            }
        });
        let painted = button.clone();
        let fill = canvas(move |c: &mut Canvas| painted.get().drawn.paint(c)).slot(&drawn.fill).absolute();
        let (started, over, press) = (button.clone(), button.clone(), button.clone());
        // One that is not busy has it too: a view takes the node away whose own animation comes or goes.
        let fill = fill.left(0.).top(0.).size_full().animate_own(Duration::ZERO, move |ui, _, _| {
            let drawn = &started.get().drawn;
            if drawn.work.get() == Work::Busy {
                drawn.play(ui);
            }
        });
        let height = self.control_height();
        div()
            .local(&button)
            .slot(&button_root)
            .role(Role::Button)
            .access_label(labels[work as usize])
            .when(work == Work::Busy, |el| el.access_disabled())
            .focusable()
            .cursor(Cursor::Pointer)
            .relative()
            .flex_shrink_0()
            .flex_col()
            .items_center()
            .h(height)
            .pt(height / 2.)
            .px(18.)
            .rounded(self.round())
            .active_scale(0.97)
            .focus_ring(self.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .child(fill)
            .children(rows)
            .on_hover(move |ui, _, inside| {
                let drawn = &over.get().drawn;
                drawn.over.set(inside && !ui.pointer_is_finger());
                drawn.put(ui);
            })
            .on_click(move |ui, id| {
                let button = press.get();
                if button.work.get() != Work::Busy {
                    button.on_press.call(ui, id);
                }
            })
    }
}
