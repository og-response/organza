//! A drum with options, which turns under the finger.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{
    AccessValue, Cursor, DragEvent, DragPhase, El, Key, Lasting, Local, Point, Pose, Role, Slot, Ui, div, point, text,
};

use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The height of an option in front, and that of the whole drum.
const ROW: f32 = 36.;
const HEIGHT: f32 = 188.;
/// The width of a drum that the app does not size.
const WIDTH: f32 = 160.;
/// How far the drum turns from one option to the next, in degrees.
const TURN: f32 = 23.;
/// How far the eye is from the drum.
const EYE: f32 = 700.;
/// How many options are seen on each side of the one in front.
const SEEN: usize = 4;
/// How far the pointer moves before a press is a drag, in logical pixels.
const SLOP: f32 = 4.;
/// How far the drum goes on by itself when it is let go, in seconds at its speed then.
const COAST: f32 = 0.16;
/// How long the drum rests after a wheel before it goes on to a whole option.
const REST: Duration = Duration::from_millis(120);
/// How many options Page Up and Page Down go over.
const PAGE: usize = 5;

/// How the drum is held.
#[derive(Clone, Copy, Default)]
struct Held {
    down: bool,
    /// Where the pointer was, and how far it has gone.
    last: f32,
    gone: f32,
    /// How far the drum was turned at the last frame, and how fast it turns, in options a second.
    before: f32,
    speed: f32,
}

/// What turns.
struct Drum {
    rows: Given<Vec<Slot>>,
    drum: Slot,
    /// The option in front, with the way to the next one.
    at: Cell<Spring>,
    held: Cell<Held>,
    moves: Moves,
}

struct Picker {
    drum: Rc<Drum>,
    options: Given<Vec<String>>,
    root: Slot,
    chosen: Value<usize>,
    on_change: Callback<usize>,
}

/// How the option stands that is `off` options below the one in front: where, how it is turned and how much it shows.
fn place(off: f32) -> (Point, Pose, f32) {
    let turn = (off * TURN).clamp(-90., 90.);
    let radius = ROW / TURN.to_radians();
    let (sin, cos) = turn.to_radians().sin_cos();
    let pose = Pose { turn_x: -turn, z: radius * (cos - 1.), eye: EYE, ..Pose::FLAT };
    (point(0., radius * sin), pose, cos.max(0.).powf(1.6))
}

impl Drum {
    fn last(&self) -> usize {
        self.rows.get().len().saturating_sub(1)
    }

    fn put(&self, ui: &mut Ui) {
        let at = self.at.get().now;
        for (index, row) in self.rows.get().iter().enumerate() {
            let Some(row) = row.get() else { continue };
            let off = index as f32 - at;
            if off.abs() > SEEN as f32 {
                if ui.paint(row).is_some_and(|p| p.opacity > 0.) {
                    ui.set_opacity(row, 0.);
                }
                continue;
            }
            let (translate, pose, opacity) = place(off);
            ui.set_paint(row, |p| (p.transform.translate, p.pose, p.opacity) = (translate, pose, opacity));
        }
    }

    /// Moves the drum on by a step.
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut at, mut held) = (self.at.get(), self.held.get());
        let moves = if held.down {
            // The first frame of a turn only tells where it begins.
            let begins = secs == Some(0.);
            if let Some(secs) = secs.filter(|_| !begins) {
                let speed = (at.now - held.before) / secs;
                held.speed += (speed - held.speed) * (secs * 25.).min(1.);
            }
            held.before = at.now;
            self.held.set(held);
            begins || held.speed.abs() > 0.05
        } else {
            match secs {
                Some(secs) => at.step(secs, 13., 1.),
                None => at.jump(),
            }
            let rests = at.rests(0.002);
            self.at.set(at);
            !rests
        };
        self.put(ui);
        moves
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        let Some(id) = self.drum.get() else { return };
        let drum = self.clone();
        run(ui, id, &self.moves, move |ui, _, secs| drum.step(ui, secs));
    }

    /// Turns the drum by `by` options at once, past an end less and less.
    fn turn(self: &Rc<Self>, ui: &mut Ui, by: f32) {
        let now = self.at.get().now;
        let past = now < 0. || now > self.last() as f32;
        self.at.set(Spring::at(now + if past { by * 0.35 } else { by }));
        self.play(ui);
        self.put(ui);
    }
}

impl Picker {
    /// Goes to the option `index` for the user, from where the drum is.
    fn choose(self: &Rc<Self>, ui: &mut Ui, index: f32) {
        if self.options.get().is_empty() {
            return;
        }
        let index = index.round().clamp(0., self.drum.last() as f32) as usize;
        if self.chosen.put(index) {
            self.show(ui, index);
            self.chosen.tell(ui, &self.on_change, index);
        } else {
            self.show(ui, index);
        }
    }

    fn drag(self: &Rc<Self>, ui: &mut Ui, event: &DragEvent) {
        let (mut held, at) = (self.drum.held.get(), self.drum.at.get());
        match event.phase {
            DragPhase::Start => {
                if let Some(id) = self.drum.drum.get() {
                    ui.stop_timer(id);
                }
                self.drum.at.set(Spring::at(at.now));
                self.drum.held.set(Held { down: true, last: event.pos.y, before: at.now, ..Held::default() });
            }
            DragPhase::Move => {
                let by = event.pos.y - held.last;
                (held.last, held.gone) = (event.pos.y, held.gone + by.abs());
                self.drum.held.set(held);
                if held.gone > SLOP {
                    self.drum.turn(ui, -by / ROW);
                }
            }
            DragPhase::End => {
                self.drum.held.set(Held::default());
                if held.gone > SLOP {
                    let mut at = at;
                    at.push(held.speed);
                    self.drum.at.set(at);
                    return self.choose(ui, at.now + held.speed * COAST);
                }
                // A press on another option brings it to the front.
                let radius = ROW / TURN.to_radians();
                let off = ((event.local.y - HEIGHT / 2.) / radius).clamp(-1., 1.).asin().to_degrees() / TURN;
                self.choose(ui, at.now + off);
            }
        }
    }

    /// Turns the drum by a wheel, and has it rest at a whole option soon. Returns whether it can turn that way.
    fn wheel(self: &Rc<Self>, ui: &mut Ui, by: f32) -> bool {
        let (at, last) = (self.drum.at.get().now, self.drum.last() as f32);
        let turns = if by > 0. { at < last } else { by < 0. && at > 0. };
        if let Some(id) = self.drum.drum.get().filter(|_| turns && !self.drum.held.get().down) {
            self.drum.at.set(Spring::at((at + (by / ROW).clamp(-3., 3.)).clamp(0., last)));
            self.drum.put(ui);
            let picker = self.clone();
            ui.after(id, REST, move |ui, _| picker.choose(ui, picker.drum.at.get().now));
        }
        turns
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let (now, last) = (self.chosen.get().min(self.drum.last()), self.drum.last());
        let to = match key.name.as_str() {
            "down" | "right" => now + 1,
            "up" | "left" => now.saturating_sub(1),
            "pagedown" => now + PAGE,
            "pageup" => now.saturating_sub(PAGE),
            "home" => 0,
            "end" => last,
            _ => return false,
        };
        if key.modifiers() != Default::default() {
            return false;
        }
        self.choose(ui, to as f32);
        true
    }
}

impl Lasting for Picker {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let anew = self.options.go_on(&next.options);
        self.drum.rows.take(&next.drum.rows);
        self.chosen.go_on(ui, self, &next.chosen, false);
        if anew {
            self.show(ui, self.chosen.get());
        }
        self.drum.put(ui);
    }
}

impl Show<usize> for Picker {
    fn show(&self, ui: &mut Ui, chosen: usize) {
        let chosen = chosen.min(self.drum.last());
        if let (Some(root), Some(option)) = (self.root.get(), self.options.get().get(chosen)) {
            ui.set_access(root, |a| a.value = AccessValue::Text(option.clone()));
        }
        // Where a wheel has left the drum counts no more.
        if let Some(id) = self.drum.drum.get() {
            ui.stop_timer(id);
        }
        let mut at = self.drum.at.get();
        at.aim = chosen as f32;
        self.drum.at.set(at);
        // A view may have drawn it at its new place already: it starts from where the user saw it.
        self.drum.put(ui);
        self.drum.play(ui);
    }
}

impl Theme {
    /// A drum with `options`, of which the one in front is chosen: for an hour, a size or a country, where a list would
    /// take too much of a small window. A drag turns it, and it goes on a little when it is let go. A wheel, a press on
    /// another option, the arrow keys, Page Up, Page Down, Home and End turn it too. It always stops at a whole option, and
    /// `on_change` is called once with its index. It is 160 px wide unless the app sets a width, and has one stop for Tab.
    /// Put some side by side for a date. Give it an `access_label`, and a [`Value`] to read and set the option from
    /// outside. For a time of day use [`Theme::time_field`], which is quicker to type in.
    ///
    /// ```
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let sizes = ["Small", "Medium", "Large", "Extra large"];
    /// let size = theme.wheel_picker(&sizes, 1, |_, size| println!("size {size}")).access_label("Size");
    /// # let _ = size;
    /// ```
    pub fn wheel_picker(
        &self,
        options: &[&str],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let held = chosen.into();
        let chosen = held.get().min(options.len().saturating_sub(1));
        let drum = Rc::new(Drum {
            rows: Given::new(options.iter().map(|_| Slot::default()).collect()),
            drum: Slot::default(),
            at: Cell::new(Spring::at(chosen as f32)),
            held: Cell::default(),
            moves: Moves::default(),
        });
        let picker = Rc::new(Picker {
            drum: drum.clone(),
            options: Given::new(options.iter().map(|option| option.to_string()).collect()),
            root: Slot::default(),
            chosen: held,
            on_change: Callback::new(on_change),
        });
        picker.chosen.shown_by(&picker);
        let slots = drum.rows.get();
        let rows = options.iter().enumerate().map(|(index, option)| {
            let off = index as f32 - chosen as f32;
            let (at, pose, opacity) = place(off);
            let words = text(*option).truncate().min_w_0().text_size(self.text_size + 2.).text_color(self.text);
            div()
                .slot(&slots[index])
                .absolute()
                .left(0.)
                .right(0.)
                .top((HEIGHT - ROW) / 2.)
                .h(ROW)
                .px(12.)
                .flex_row()
                .items_center()
                .justify_center()
                .translate(at.x, at.y)
                .pose(pose)
                .opacity(if off.abs() > SEEN as f32 { 0. } else { opacity })
                .child(words)
        });
        let rows: Vec<El> = rows.collect();
        let band =
            div().absolute().left(6.).right(6.).top((HEIGHT - ROW) / 2.).h(ROW).rounded(self.radius).bg(self.hover);
        let turning = div().slot(&drum.drum).absolute().left(0.).top(0.).size_full().layer().children(rows);
        let (root, value) = (picker.root.clone(), options.get(chosen).map_or(String::new(), |o| o.to_string()));
        let picker = Local::of(&picker);
        let (drag, wheel, keys) = (picker.clone(), picker.clone(), picker.clone());
        div()
            .local(&picker)
            .slot(&root)
            .role(Role::Slider)
            .access_value(AccessValue::Text(value))
            .focusable()
            .cursor(Cursor::Grab)
            .relative()
            .flex_shrink_0()
            .w(WIDTH)
            .h(HEIGHT)
            .overflow_hidden()
            .rounded(self.radius + 4.)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(band)
            .child(turning)
            .on_drag(move |ui, _, event| drag.get().drag(ui, &event))
            .on_wheel(move |ui, _, delta| wheel.get().wheel(ui, delta.y))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
