//! A ball of glass that moves with a voice.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{El, Lasting, Local, Role, ShaderFill, Slot, Ui, div};
use organza_shaders::bead;

use crate::effects::follow::{Moves, Spring};
use crate::show::roll;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The side of a ball that the app does not size. The ball itself takes six tenths of it, and its light the rest.
const SIDE: f32 = 220.;

/// What the one behind a [`Theme::voice_bead`] does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    /// Nothing: the ball lies still.
    #[default]
    Idle,
    /// It listens to the user, whose voice moves the ball.
    Listening,
    /// It thinks: the colours wind up, and go round faster.
    Thinking,
    /// It speaks, and its own voice moves the ball.
    Speaking,
}

/// The look of a state in a voice that is as loud as `level`: how strong the ball is, how much its colours are wound up,
/// how fast they flow, and how large it is.
fn look(voice: Voice, level: f32) -> [f32; 4] {
    match voice {
        Voice::Idle => [0., 0., 0., 0.92],
        Voice::Listening => [0.1 + 0.8 * level, 0., 0.8, 1.],
        Voice::Thinking => [0.22, 1., 1.9, 0.96],
        Voice::Speaking => [0.18 + 0.82 * level, 0.3, 1.3, 1.],
    }
}

/// How loud a state is with reduced motion, when the ball does not move with the voice.
const CALM: f32 = 0.35;
/// How quickly each part of the look goes to its aim.
const QUICK: [f32; 4] = [15., 3.5, 4., 6.];

struct Bead {
    names: Given<[String; 4]>,
    voice: Value<Voice>,
    level: Value<f32>,
    root: Slot,
    /// The node that the clock runs on, so that those of the root are left to the app.
    clock: Slot,
    now: Cell<[Spring; 4]>,
    moves: Moves,
    /// Itself, for the clock.
    me: Weak<Bead>,
}

fn put(fill: &mut ShaderFill, look: [f32; 4]) {
    let [strong, wound, speed, scale] = look;
    *fill = fill.strength(strong.max(0.)).detail(wound).speed(speed.max(0.)).scale(scale);
}

impl Bead {
    fn draw(&self, ui: &mut Ui) {
        let look = self.now.get().map(|part| part.now);
        if let Some(root) = self.root.get() {
            // The app may have given it other colours.
            ui.set_paint(root, |p| {
                if let Some(fill) = &mut p.shader {
                    put(fill, look);
                }
            });
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let level = if secs.is_some() { self.level.get() } else { CALM };
        let (mut now, mut moves) = (self.now.get(), false);
        for ((part, aim), quick) in now.iter_mut().zip(look(self.voice.get(), level)).zip(QUICK) {
            part.aim = aim;
            match secs {
                Some(secs) => part.step(secs, quick, 1.),
                None => part.jump(),
            }
            moves |= !part.rests(0.002);
        }
        self.now.set(now);
        self.draw(ui);
        moves
    }

    /// Moves on until it has the look of its state.
    fn wake(&self, ui: &mut Ui) {
        let (Some(clock), Some(bead)) = (self.clock.get(), self.me.upgrade()) else { return };
        roll(ui, clock, &self.moves, Rc::new(move |ui, _, secs| bead.step(ui, secs)));
    }
}

impl Lasting for Bead {
    fn fits(&self, next: &Self) -> bool {
        self.voice.fits(&next.voice) && self.level.fits(&next.level)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.names.take(&next.names);
        // What a view drew has the look of the new state already: it starts from what the user saw.
        self.draw(ui);
        self.voice.go_on(ui, self, &next.voice, false);
        self.level.go_on(ui, self, &next.level, false);
    }
}

impl Show<Voice> for Bead {
    fn show(&self, ui: &mut Ui, voice: Voice) {
        if let Some(root) = self.root.get() {
            let name = self.names.get()[voice as usize].clone();
            ui.set_access(root, |a| a.label = Some(name));
        }
        self.wake(ui);
    }
}

impl Show<f32> for Bead {
    fn show(&self, ui: &mut Ui, _: f32) {
        self.wake(ui);
    }
}

impl Theme {
    /// A ball of glass in which colours flow, for an assistant that one speaks with. `voice` is what it does now, and
    /// `level` is how loud it is there, from 0 to 1: the microphone while it listens, and its own voice while it speaks. Its
    /// skin ripples with that, it grows and it shines. Give both a [`Value`], and set the level as often as you measure it:
    /// the ball goes there softly. `names` are the words of a screen reader for each state of [`Voice`], in their order.
    /// It is 220 px wide unless the app sets a `size`. Its colours are those of `organza_shaders::bead`: chain
    /// `bg_shader(bead().colors(…))` for others. An idle one asks for no frame. With reduced motion it stands still, and
    /// only its light tells the states apart.
    ///
    /// ```
    /// use organza_widgets::{Theme, Value, Voice};
    ///
    /// let (theme, voice, level) = (Theme::dark(), Value::new(Voice::Listening), Value::new(0.));
    /// let ball = theme.voice_bead(["Ready", "Listening", "Thinking", "Speaking"], &voice, &level);
    /// # let _ = ball;
    /// ```
    pub fn voice_bead(&self, names: [&str; 4], voice: impl Into<Value<Voice>>, level: impl Into<Value<f32>>) -> El {
        let voice = voice.into();
        let level = level.into().cleaned(|level| if level.is_nan() { 0. } else { level.clamp(0., 1.) });
        let begins = look(voice.get(), level.get());
        let state = Rc::new_cyclic(|me| Bead {
            names: Given::new(names.map(str::to_string)),
            voice: voice.clone(),
            level: level.clone(),
            root: Slot::default(),
            clock: Slot::default(),
            now: Cell::new(begins.map(Spring::at)),
            moves: Moves::default(),
            me: me.clone(),
        });
        voice.shown_by(&state);
        level.shown_by(&state);
        let (root, clock) = (state.root.clone(), state.clock.clone());
        let state = Local::of(&state);
        let mut fill = bead();
        put(&mut fill, begins);
        let (started, held) = (state.clone(), state.clone());
        let clock = div()
            .slot(&clock)
            .absolute()
            .top(0.)
            .left(0.)
            .size_full()
            .ignore_pointer()
            .access_hidden()
            // The app may have given it another fill, and motion may be reduced.
            .animate_own(Duration::ZERO, move |ui, _, _| started.get().wake(ui))
            // It does not scroll, so this is never called. It keeps the state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &held);
        div()
            .local(&state)
            .slot(&root)
            .role(Role::Status)
            .access_label(names[voice.get() as usize])
            .relative()
            .flex_shrink_0()
            .size(SIDE)
            .bg_shader(fill)
            .child(clock)
    }
}
