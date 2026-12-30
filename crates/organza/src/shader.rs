//! Fills that a shader of its own works out, pixel by pixel, and that move with the time: see [`El::bg_shader`].

use std::fmt;
use std::time::{Duration, Instant};

use crate::color::Color;
use crate::el::{El, finite_or};
use crate::geom::{Point, Rect};
use crate::scene::{Instance, KIND_SHADER, KIND_SHADER_MORE};
use crate::tree::{NodeId, Ui, mix};

/// How long the clock of a shader goes on at most in one frame. After a rest it goes on from where it was.
const LONGEST_STEP: Duration = Duration::from_millis(100);
/// The clock goes up for so many seconds and then down again. An `f32` holds it to a small part of a frame there, and
/// a picture that turns round once an hour shows no seam.
const TURN: f64 = 3600.;
/// How fast a shader's pointer comes after the real one, and how fast it is felt and forgotten: a share per second.
const FOLLOWS: f32 = 9.;
const FEELS: f32 = 5.;

/// The code of a fill, compiled for each of the systems. The shaders that Organza has ready are in `organza-shaders`,
/// where its README says how to write another one.
///
/// The code goes to the driver of the GPU as it is, and a driver may crash on what no compiler made. So it has to come
/// from one. A system whose code is empty draws nothing in its place, and the background of the element shows.
///
/// Two shaders are the same when they are one `static`.
pub struct Shader {
    /// A name for error messages.
    pub name: &'static str,
    /// For Vulkan: SPIR-V with the entry point `fill`.
    pub spirv: &'static [u8],
    /// For Direct3D 11: the bytecode of a pixel shader.
    pub dxbc: &'static [u8],
    /// For Metal: the source, with the function `fill`.
    pub metal: &'static str,
    /// For WebGPU: the source, with the entry point `fill`.
    pub wgsl: &'static str,
}

impl PartialEq for Shader {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for Shader {}

impl fmt::Debug for Shader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Shader({})", self.name)
    }
}

/// A shader with what it is told: its colours, its numbers, and how fast it goes. See [`El::bg_shader`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaderFill {
    /// What works the pixels out.
    pub shader: &'static Shader,
    /// The colours, whose places mean what the shader says.
    pub colors: [Color; 4],
    /// The numbers that [`ShaderFill::scale`], [`ShaderFill::strength`], [`ShaderFill::grain`] and
    /// [`ShaderFill::detail`] set, or whatever else the shader takes them for.
    pub params: [f32; 4],
    /// How fast the time of the shader goes: 1 is as its author meant it, and at 0 it stands still.
    pub speed: f32,
    /// The time in seconds at which the shader begins, and where it stays while motion is reduced.
    pub start: f32,
    /// Whether the shader is told where the pointer is.
    pub follows_pointer: bool,
    /// The most frames in a second. 0: as many as the display shows.
    pub max_fps: f32,
}

impl ShaderFill {
    /// A fill by `shader`, at speed 1 and from the time 0, that does not follow the pointer.
    pub const fn new(shader: &'static Shader, colors: [Color; 4], params: [f32; 4]) -> Self {
        Self { shader, colors, params, speed: 1., start: 0., follows_pointer: false, max_fps: 0. }
    }

    /// Other colours.
    pub const fn colors(mut self, colors: [Color; 4]) -> Self {
        self.colors = colors;
        self
    }

    /// How large its shapes are: 1 is as its author meant them, and 2 is twice as large.
    pub const fn scale(mut self, scale: f32) -> Self {
        self.params[0] = scale;
        self
    }

    /// How strong its effect is: 1 is as its author meant it.
    pub const fn strength(mut self, strength: f32) -> Self {
        self.params[1] = strength;
        self
    }

    /// How much film grain lies over it, from 0 to 1.
    pub const fn grain(mut self, grain: f32) -> Self {
        self.params[2] = grain;
        self
    }

    /// The number that each shader has a use of its own for, which it names.
    pub const fn detail(mut self, detail: f32) -> Self {
        self.params[3] = detail;
        self
    }

    /// How fast it goes: 1 is as its author meant it, 0.5 half as fast, and at 0 it stands still.
    pub const fn speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }

    /// Begins at `seconds` of the shader's time, so that two of a kind on one page differ.
    pub const fn start(mut self, seconds: f32) -> Self {
        self.start = seconds;
        self
    }

    /// Whether it answers to the pointer, if its shader can.
    pub const fn follow_pointer(mut self, follows: bool) -> Self {
        self.follows_pointer = follows;
        self
    }

    /// Draws at most `fps` frames in a second. A slow background looks the same at 30, for half the work of the GPU or less.
    pub const fn max_fps(mut self, fps: f32) -> Self {
        self.max_fps = fps;
        self
    }

    /// The sum of its numbers, which is not finite when one of them is not.
    pub(crate) fn sum(&self) -> f32 {
        self.params.iter().sum::<f32>() + self.speed + self.start + self.max_fps
    }

    /// The fill with 0 for each number that is not finite.
    pub(crate) fn repaired(self) -> Self {
        let whole = |v: f32| finite_or(v, 0.);
        Self {
            params: self.params.map(whole),
            speed: whole(self.speed),
            start: whole(self.start),
            max_fps: whole(self.max_fps),
            ..self
        }
    }

    /// The fill a fraction `t` of the way to `to`: the colours and numbers ease when both have one shader.
    pub(crate) fn lerp(&self, to: &Self, t: f32) -> Self {
        if self.shader != to.shader {
            return *to;
        }
        Self {
            colors: std::array::from_fn(|k| self.colors[k].lerp(to.colors[k], t)),
            params: std::array::from_fn(|k| mix(self.params[k], to.params[k], t)),
            ..*to
        }
    }
}

/// Where a shader is in its time, and what it knows of the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moment {
    /// The seconds since it began, times its speed.
    pub clock: f64,
    /// The pointer in the box, in logical pixels from its corner, and how much it is felt, from 0 to 1.
    pub pointer: Point,
    pub near: f32,
}

/// A node with a shader.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moving {
    pub node: NodeId,
    pub moment: Moment,
    /// The frame it moved in last. `None`: it rests, and goes on from here.
    last: Option<Instant>,
}

/// The number of the shader's clock: up for [`TURN`] seconds, and then down.
pub(crate) fn turned_clock(clock: f64) -> f32 {
    let round = clock.rem_euclid(2. * TURN);
    (if round > TURN { 2. * TURN - round } else { round }) as f32
}

/// The two instances of a fill in the box `rect` with the corner radius `radius`: see [`KIND_SHADER`].
pub(crate) fn instances(
    fill: &ShaderFill,
    moment: Moment,
    rect: Rect,
    radius: f32,
    alpha: f32,
    clip: [f32; 4],
) -> [Instance; 2] {
    let [a, b, c, d] = fill.colors.map(Color::pack);
    let near_and_alpha = (moment.near.clamp(0., 1.) * 255.).floor() + alpha.clamp(0., 1.) * 0.5;
    let time = fill.start + turned_clock(moment.clock);
    let rect = [rect.x, rect.y, rect.w, rect.h];
    let first = Instance {
        rect,
        data: [time, moment.pointer.x, moment.pointer.y, near_and_alpha],
        clip,
        color: a,
        border_color: b,
        border: radius,
        kind: KIND_SHADER,
    };
    [first, Instance { data: fill.params, color: c, border_color: d, border: 1., kind: KIND_SHADER_MORE, ..first }]
}

impl El {
    /// Fills the element with what a shader draws, over its background and under its border and what is in it, cut to
    /// its rounded corners. `organza-shaders` has some that are ready, such as satin and northern lights:
    ///
    /// ```ignore
    /// div().size_full().bg_shader(organza_shaders::satin().speed(0.6)).child(page)
    /// ```
    ///
    /// It moves by itself: a frame is drawn for it as long as any of it is seen, and none while it is hidden, scrolled
    /// away or in a window that nobody sees. Under reduced motion it stands still. It takes the place of an image.
    pub fn bg_shader(mut self, fill: ShaderFill) -> Self {
        self.0.paint.shader = Some(Box::new(if fill.sum().is_finite() { fill } else { fill.repaired() }));
        self
    }
}

impl Ui {
    /// Notes whether node `n` has a shader that has to move.
    pub(crate) fn note_shader(&mut self, n: u32) {
        let id = self.id(n);
        let known = self.moving.iter().position(|m| m.node == id);
        match (self.nodes[n as usize].paint.shader.is_some(), known) {
            (true, None) => self.moving.push(Moving { node: id, moment: Moment::default(), last: None }),
            (false, Some(at)) => drop(self.moving.swap_remove(at)),
            _ => {}
        }
    }

    /// Where the shader of node `n` is in its time.
    pub(crate) fn shader_moment(&self, n: u32) -> Moment {
        self.moving.iter().find(|m| m.node.idx == n && self.is_live(m.node)).map_or_else(Moment::default, |m| m.moment)
    }

    /// Moves the shaders that are seen to the time of this frame, and asks for the next one.
    pub(crate) fn step_shaders(&mut self) {
        if self.moving.is_empty() {
            return;
        }
        let mut moving = std::mem::take(&mut self.moving);
        moving.retain(|m| self.is_live(m.node));
        for m in &mut moving {
            self.step_shader(m);
        }
        self.moving = moving;
    }

    fn step_shader(&mut self, m: &mut Moving) {
        let n = m.node.idx;
        let Some(fill) = self.nodes[n as usize].paint.shader.as_deref().copied() else { return };
        let moves = fill.speed != 0. || fill.follows_pointer;
        if !moves || self.reduced || !self.sees_shader(m.node) {
            m.last = None;
            return;
        }
        let since = m.last.map_or(Duration::ZERO, |last| self.now.saturating_duration_since(last));
        // The time from one frame to the next that it asks for. 0: as soon as the display has one.
        let wait = if fill.max_fps > 0. { (1. / fill.max_fps).min(3600.) } else { 0. };
        let wait = Duration::from_secs_f32(wait);
        // Half a millisecond early is in time: a display does not tick to the nanosecond.
        if m.last.is_some() && since + Duration::from_micros(500) < wait {
            self.redraw_at(self.now + (wait - since));
            return;
        }
        m.last = Some(self.now);
        let before = m.moment;
        let step = since.min(wait + LONGEST_STEP).as_secs_f32();
        m.moment.clock += f64::from(step) * f64::from(fill.speed);
        if fill.follows_pointer {
            self.follow_pointer(m, step);
        }
        if m.moment != before {
            self.queue_paint(n);
        }
        // One that stands still and only follows the pointer rests until that moves: an event asks for a frame.
        if fill.speed != 0. || m.moment != before {
            match wait {
                Duration::ZERO => self.requested = true,
                _ => self.redraw_at(self.now + wait),
            }
        }
    }

    /// Whether any of a node with a shader is on the screen.
    fn sees_shader(&self, id: NodeId) -> bool {
        self.shown_paint(id.idx).opacity > 0. && self.is_drawn(id.idx) && self.seen_bounds(id).is_some()
    }

    /// The pointer moved or left: a shader that follows it, and rests, goes on if it is seen.
    pub(crate) fn wake_shaders(&mut self) {
        let follows = |m: &Moving| {
            let fill = self.is_live(m.node).then(|| self.nodes[m.node.idx as usize].paint.shader.as_ref()).flatten();
            fill.is_some_and(|fill| fill.follows_pointer) && self.sees_shader(m.node)
        };
        if !self.reduced && self.moving.iter().any(follows) {
            self.request_frame();
        }
    }

    /// Brings the pointer that the shader knows nearer to the real one.
    fn follow_pointer(&self, m: &mut Moving, step: f32) {
        let size = self.nodes[m.node.idx as usize].layout.size;
        let inside = self
            .pointer
            .and_then(|p| self.local_point(m.node.idx, p))
            .filter(|p| p.x >= 0. && p.y >= 0. && p.x < size.width && p.y < size.height);
        let Moment { pointer, near, .. } = &mut m.moment;
        if let Some(to) = inside {
            // Where it comes in it is at once, and from there it glides.
            let share = if *near < 0.01 { 1. } else { 1. - (-FOLLOWS * step).exp() };
            *pointer = Point { x: glide(pointer.x, to.x, share, 0.05), y: glide(pointer.y, to.y, share, 0.05) };
        }
        *near = glide(*near, f32::from(u8::from(inside.is_some())), 1. - (-FEELS * step).exp(), 0.002);
    }
}

/// `from` moved by a share of the way to `to`, which it reaches once it is nearer than `end`.
fn glide(from: f32, to: f32, share: f32, end: f32) -> f32 {
    let at = from + (to - from) * share;
    if (to - at).abs() < end { to } else { at }
}
