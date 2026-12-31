//! A row of icons that grow near the pointer.

use std::cell::Cell;
use std::f32::consts::PI;
use std::rc::Rc;

use organza::{Canvas, Corners, Cursor, El, Key, Lasting, Local, Rect, Role, Slot, Ui, canvas, div, point, text};

use super::holds;
use crate::Theme;
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::theme::DISABLED;
use crate::value::Given;

/// The side of an icon at rest, the space between two, and that between them and the edge of the bar.
const SIDE: f32 = 48.;
const GAP: f32 = 8.;
const EDGE: f32 = 8.;
/// How much larger the icon under the pointer is, and how far from the pointer icons grow.
const LARGE: f32 = 1.7;
const REACH: f32 = 140.;
/// The corner radius of the bar.
const RADIUS: f32 = 18.;
/// The space between an icon and its name.
const OFF: f32 = 10.;
/// How fast an icon that was pressed jumps off, in logical pixels a second.
const JUMP: f32 = 420.;

/// Who holds the bar spread.
const POINTER: usize = 0;
const FOCUS: usize = 1;

/// Where the bar is spread from, and how much.
#[derive(Clone, Copy, Default)]
struct Spread {
    x: Spring,
    power: Spring,
}

struct Bar {
    names: Given<Vec<String>>,
    items: Given<Vec<Slot>>,
    /// How far each icon that was pressed is above its place.
    jumps: Given<Vec<Cell<Spring>>>,
    plate: Slot,
    /// The name of the icon under the pointer, and its words.
    label: [Slot; 2],
    named: Cell<Option<usize>>,
    spread: Cell<Spread>,
    /// Whether the pointer or the keyboard's focus is on the bar.
    on: [Cell<bool>; 2],
    /// The icon that Tab stops at: the one that had the focus last.
    stop: Cell<usize>,
    moves: Moves,
    on_launch: Callback<usize>,
}

/// The place that `x` of the bar at rest has when it is spread from `from` by `power`. It stays what it is at `from`, and
/// the places around it move away from there, the less the further they are.
fn spread(x: f32, from: f32, power: f32) -> f32 {
    let d = x - from;
    let near = d.clamp(-REACH, REACH);
    x + (LARGE - 1.) * power * (near / 2. + REACH / (2. * PI) * (PI * near / REACH).sin())
}

/// The left edge of the icon `index` at rest.
fn left(index: usize) -> f32 {
    EDGE + index as f32 * (SIDE + GAP)
}

fn middle(index: usize) -> f32 {
    left(index) + SIDE / 2.
}

/// The width of a bar with so many icons at rest.
fn width(count: usize) -> f32 {
    2. * EDGE + count as f32 * (SIDE + GAP) - if count > 0 { GAP } else { 0. }
}

impl Bar {
    /// Draws the bar as it is spread now.
    fn put(&self, ui: &mut Ui) {
        let (Spread { x, power }, items) = (self.spread.get(), self.items.get());
        let power = power.now.max(0.);
        for (index, (item, jump)) in items.iter().zip(self.jumps.get().iter()).enumerate() {
            let Some(item) = item.get() else { continue };
            let (from, to) = (spread(left(index), x.now, power), spread(left(index) + SIDE, x.now, power));
            let scale = (to - from) / SIDE;
            ui.set_paint(item, |p| {
                p.transform.scale = scale;
                // It grows from its lower edge.
                let up = (scale - 1.) * SIDE / 2. + jump.get().now;
                p.transform.translate = point((from + to) / 2. - left(index) - SIDE / 2., 0. - up);
            });
        }
        if let Some(plate) = self.plate.get() {
            ui.repaint(plate);
        }
        self.name(ui, x.now, power, items.len());
    }

    /// Shows the name of the icon that the bar is spread from.
    fn name(&self, ui: &mut Ui, x: f32, power: f32, count: usize) {
        let (Some(label), Some(words)) = (self.label[0].get(), self.label[1].get()) else { return };
        let at = ((x - EDGE + GAP / 2.) / (SIDE + GAP)).max(0.) as usize;
        if count > 0 && power > 0. {
            let at = at.min(count - 1);
            if self.named.replace(Some(at)) != Some(at) {
                ui.set_text(words, &self.names.get()[at]);
            }
            let middle = (spread(left(at), x, power) + spread(left(at) + SIDE, x, power)) / 2.;
            ui.set_paint(label, |p| p.transform.translate = point(middle, -(LARGE - 1.) * SIDE * power));
        } else if self.named.take().is_some() {
            ui.set_text(words, "");
            ui.set_paint(label, |p| p.transform.translate = point(0., 0.));
        }
        ui.set_opacity(label, (power * 1.6 - 0.6).clamp(0., 1.));
    }

    /// Moves the bar on by a step.
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut now = self.spread.get();
        let mut moves = false;
        for (spring, quick, near) in [(&mut now.x, 40., 0.05), (&mut now.power, 17., 0.002)] {
            match secs {
                Some(secs) => spring.step(secs, quick, 1.),
                None => spring.jump(),
            }
            moves |= !spring.rests(near);
        }
        self.spread.set(now);
        for jump in self.jumps.get().iter() {
            let mut now = jump.get();
            match secs {
                Some(secs) => now.step(secs, 15., 0.35),
                None => now.jump(),
            }
            now.bounce();
            moves |= !now.rests(0.1);
            jump.set(now);
        }
        self.put(ui);
        moves
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        let Some(plate) = self.plate.get() else { return };
        let bar = self.clone();
        run(ui, plate, &self.moves, move |ui, _, secs| bar.step(ui, secs));
    }

    /// Spreads the bar from `to`, or has it rest when that is `None`.
    fn aim(self: &Rc<Self>, ui: &mut Ui, to: Option<f32>) {
        let mut now = self.spread.get();
        if let Some(to) = to {
            now.x.aim = to;
            if now.power.now < 0.01 {
                now.x.jump();
            }
        }
        now.power.aim = if to.is_some() { 1. } else { 0. };
        self.spread.set(now);
        self.play(ui);
    }

    /// The pointer or the focus came to the bar, at `to`, or left it.
    fn turn(self: &Rc<Self>, ui: &mut Ui, by: usize, to: Option<f32>) {
        self.on[by].set(to.is_some());
        let [pointer, focus] = self.on.each_ref().map(Cell::get);
        if by == FOCUS && pointer {
            return;
        }
        // Where the pointer leaves, the icon with the focus is the large one again.
        self.aim(ui, to.or(focus.then(|| middle(self.stop.get()))));
    }

    fn launch(self: &Rc<Self>, ui: &mut Ui, index: usize) {
        self.stop_at(ui, index);
        if !ui.reduced_motion()
            && let Some(jump) = self.jumps.get().get(index)
        {
            let mut now = jump.get();
            now.push(JUMP);
            jump.set(now);
            self.play(ui);
        }
        self.on_launch.call(ui, index);
    }

    fn stop_at(&self, ui: &mut Ui, index: usize) {
        self.stop.set(index);
        for (at, item) in self.items.get().iter().enumerate() {
            if let Some(item) = item.get() {
                ui.set_tab_index(item, if at == index { 0 } else { -1 });
            }
        }
    }

    /// Moves the focus to another icon, past an end to the other one.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let (items, focused) = (self.items.get(), ui.focused());
        let Some(at) = items.iter().position(|i| focused.is_some() && i.get() == focused) else { return false };
        if key.modifiers() != Default::default() {
            return false;
        }
        let count = items.len();
        let to = match key.name.as_str() {
            "right" => (at + 1) % count,
            "left" => (at + count - 1) % count,
            "home" => 0,
            "end" => count - 1,
            _ => return false,
        };
        self.stop_at(ui, to);
        if let Some(item) = items[to].get() {
            ui.focus_visible(item);
        }
        true
    }
}

impl Lasting for Bar {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_launch.go_on(&next.on_launch);
        let more = self.items.get().len() != next.items.get().len();
        self.items.take(&next.items);
        self.names.take(&next.names);
        if more {
            self.jumps.take(&next.jumps);
            let last = self.items.get().len().saturating_sub(1);
            self.stop_at(ui, self.stop.get().min(last));
        }
        // An icon that was taken away with the focus does not say that it has left.
        let focused = |item| holds(ui, item, ui.focused());
        if self.on[FOCUS].get() && !self.items.get().iter().filter_map(Slot::get).any(focused) {
            self.turn(ui, FOCUS, None);
        }
        self.named.set(None);
        self.put(ui);
    }
}

impl Theme {
    /// A bar of icons that grow as the pointer comes near them, and push the others aside, with the name of the one under
    /// the pointer over it: for the few apps, tools or places that are used all the time. `items` are the names, which
    /// screen readers say, with the icons, which fill squares of 48 px. A press on an icon, Enter or Space calls
    /// `on_launch` with its index, and it jumps. Tab stops at the icon that had the focus last, and the arrow keys, Home
    /// and End move it. Grown icons stand out over the bar, which does not change the layout: leave 80 px free above it,
    /// and 50 px on each side. With reduced motion they grow at once and nothing jumps.
    ///
    /// ```
    /// use organza::{div, rgb};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let apps = [("Mail", 0x3b82f6), ("Music", 0xec4899), ("Notes", 0xf59e0b)];
    /// let icons = apps.map(|(name, color)| (name, div().rounded(12.).bg(rgb(color))));
    /// let bar = theme.launch_bar(icons, move |_, app| println!("open {}", apps[app].0));
    /// # let _ = bar;
    /// ```
    pub fn launch_bar<'a>(
        &self,
        items: impl IntoIterator<Item = (&'a str, El)>,
        on_launch: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let (names, icons): (Vec<&str>, Vec<El>) = items.into_iter().unzip();
        let count = names.len();
        let bar = Rc::new(Bar {
            names: Given::new(names.iter().map(|name| name.to_string()).collect()),
            items: Given::new(names.iter().map(|_| Slot::default()).collect()),
            jumps: Given::new(names.iter().map(|_| Cell::default()).collect()),
            plate: Slot::default(),
            label: Default::default(),
            named: Cell::new(None),
            spread: Cell::default(),
            on: Default::default(),
            stop: Cell::new(0),
            moves: Moves::default(),
            on_launch: Callback::new(on_launch),
        });
        let shared = Local::of(&bar);
        let slots = bar.items.get();
        let icons = icons.into_iter().enumerate().map(|(index, icon)| {
            let (pressed, focused) = (shared.clone(), shared.clone());
            div()
                .slot(&slots[index])
                .role(Role::Button)
                .access_label(names[index])
                .focusable()
                .tab_index(if index == 0 { 0 } else { -1 })
                .cursor(Cursor::Pointer)
                .flex_shrink_0()
                .size(SIDE)
                .rounded(12.)
                .focus_ring(self.focus, 2., 2.)
                .child(icon.size_full())
                .on_click(move |ui, _| pressed.get().launch(ui, index))
                .on_focus_visible(move |ui, _, on| {
                    focused.get().turn(ui, FOCUS, on.then(|| middle(index)));
                })
        });
        let icons: Vec<El> = icons.collect();
        let (drawn, fill, edge) = (shared.clone(), self.surface, self.border);
        let plate = canvas(move |c: &mut Canvas| {
            let Spread { x, power } = drawn.get().spread.get();
            let (from, to) = (spread(0., x.now, power.now.max(0.)), spread(c.size.w, x.now, power.now.max(0.)));
            let (r, radii) = (Rect::new(from, 0., to - from, c.size.h), Corners::all(RADIUS));
            c.rounded_rect(r, radii, fill);
            c.outline(r, radii, 1., edge);
        });
        let plate = plate.slot(&bar.plate).absolute().left(0.).top(0.).size_full();
        let words = text("").slot(&bar.label[1]).whitespace_nowrap().text_size(self.text_size * 0.9);
        let label = div()
            .flex_shrink_0()
            .px(10.)
            .py(4.)
            .rounded(self.radius)
            .bg(self.text)
            .child(words.text_color(self.background));
        // Without a width of its own, so that its middle is at its place.
        let label = div()
            .slot(&bar.label[0])
            .absolute()
            .left(0.)
            .w(0.)
            .flex_row()
            .justify_center()
            .bottom(SIDE + EDGE + OFF)
            .opacity(0.)
            .ignore_pointer()
            .access_hidden()
            .child(label);
        let (moved, left_by, keys) = (shared.clone(), shared.clone(), shared.clone());
        div()
            .local(&shared)
            .role(Role::Group)
            .relative()
            .layer()
            .flex_row()
            .flex_shrink_0()
            .gap(GAP)
            .p(EDGE)
            .w(width(count))
            .disabled_opacity(DISABLED)
            .child(plate)
            .children(icons)
            .child(label)
            .on_move(move |ui, _, at| moved.get().turn(ui, POINTER, Some(at.x)))
            .on_hover(move |ui, _, inside| {
                if !inside {
                    left_by.get().turn(ui, POINTER, None);
                }
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
