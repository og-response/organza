//! Colours: a panel to choose one in, on the page or under a field.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::style::LengthPercentageAuto;
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, Gradient, Key, Lasting, Local, NodeId, Rect,
    Role, Slot, Ui, canvas, div, point, rgb, text,
};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of a panel the app does not size.
const PANEL: f32 = 232.;
/// The height of the area for the saturation and the brightness.
const AREA: f32 = 150.;
/// The height of a strip, for the hue or for the opacity.
const STRIP: f32 = 14.;
/// The side of a knob.
const KNOB: f32 = 18.;
/// The side of a ready colour.
const READY: f32 = 22.;
/// The width of the field of a colour picker the app does not size, and its height.
const FIELD: f32 = 140.;
/// The degrees of the hue, and the shares of the rest, that an arrow key goes by.
const DEGREES: f32 = 360.;
const SHARES: f32 = 100.;
/// How many steps an arrow with Shift goes, and Page Up and Page Down.
const MANY: f32 = 10.;

/// What a panel for a colour has in it. The default has no opacity and no ready colours, and its names are in English.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorOptions {
    /// Whether the user chooses the opacity too. Without it every colour is opaque.
    pub opacity: bool,
    /// Ready colours, which a press takes.
    pub ready: Vec<Color>,
    /// The names that a screen reader says: of the area for the saturation and the brightness, of the hue, of the
    /// opacity and of the field for the code.
    pub names: [String; 4],
}

impl Default for ColorOptions {
    fn default() -> ColorOptions {
        ColorOptions {
            opacity: false,
            ready: Vec::new(),
            names: ["Saturation and brightness", "Hue", "Opacity", "Colour code"].map(String::from),
        }
    }
}

/// A place in the panel. The hue stays there while the colour is a grey one, which has none.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    hue: f32,
    saturation: f32,
    brightness: f32,
    opacity: f32,
}

/// The pure colour of a hue from 0 to 1.
fn pure(hue: f32) -> Color {
    organza::hsla(hue, 1., 0.5, 1.)
}

impl Place {
    /// The colour there, one that its code says in full.
    fn color(self) -> Color {
        let pure = pure(self.hue);
        let channel = |c: f32| {
            let c = (1. - self.saturation * (1. - c)) * self.brightness;
            (c * 255.).round() / 255.
        };
        let opacity = (self.opacity * 255.).round() / 255.;
        Color { r: channel(pure.r), g: channel(pure.g), b: channel(pure.b), a: opacity }
    }

    /// The place of `color`. What the colour does not say, as the hue of a grey one, is as in `self`.
    fn of(self, color: Color) -> Place {
        let Color { r, g, b, a } = color;
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let range = most - least;
        let hue = if range <= 0. {
            self.hue
        } else {
            let sixths = if most == r {
                (g - b) / range
            } else if most == g {
                (b - r) / range + 2.
            } else {
                (r - g) / range + 4.
            };
            (sixths / 6.).rem_euclid(1.)
        };
        let saturation = if most > 0. { range / most } else { self.saturation };
        Place { hue, saturation, brightness: most, opacity: a }
    }
}

/// Each channel within its range, and 0 for NaN.
fn whole(color: Color) -> Color {
    let fit = |v: f32| if v.is_nan() { 0. } else { v.clamp(0., 1.) };
    Color { r: fit(color.r), g: fit(color.g), b: fit(color.b), a: fit(color.a) }
}

/// The same, for a panel without opacity.
fn opaque(color: Color) -> Color {
    Color { a: 1., ..whole(color) }
}

impl ColorOptions {
    fn clean(&self) -> fn(Color) -> Color {
        if self.opacity { whole } else { opaque }
    }
}

struct Panel {
    theme: Given<Theme>,
    options: Given<ColorOptions>,
    color: Value<Color>,
    at: Cell<Place>,
    area: Slot,
    area_knob: Slot,
    hue: Slot,
    hue_knob: Slot,
    opacity: Slot,
    opacity_knob: Slot,
    /// The part of the strip that goes from clear to the colour, and the end after it.
    fade: [Slot; 2],
    sample: Sample,
    code: Slot,
    ready: Vec<Slot>,
    on_change: Callback<Color>,
}

/// Which of the places a key or a drag changes.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Area,
    Hue,
    Opacity,
}

fn share(of: f32) -> String {
    format!("{:.0}%", of * SHARES)
}

/// Where a strip's knob is on its track.
fn left(ui: &mut Ui, knob: &Slot, at: f32) {
    if let Some(knob) = knob.get() {
        ui.set_style(knob, |s| s.inset.left = LengthPercentageAuto::Percent(at));
    }
}

fn fade(color: Color) -> Gradient {
    Gradient { angle: 90., from: color.opacity(0.), to: color }
}

impl Panel {
    /// Shows the place in everything but the field, where the user may be typing.
    fn draw(&self, ui: &mut Ui) {
        let (at, theme) = (self.at.get(), self.theme.get());
        let color = at.color();
        let solid = Color { a: 1., ..color };
        if let Some(area) = self.area.get() {
            ui.set_paint(area, |p| p.gradient = Some(Gradient { angle: 90., from: Color::WHITE, to: pure(at.hue) }));
            ui.set_access(area, |a| a.value = area_words(at));
        }
        if let Some(knob) = self.area_knob.get() {
            ui.set_style(knob, |s| {
                s.inset.left = LengthPercentageAuto::Percent(at.saturation);
                s.inset.top = LengthPercentageAuto::Percent(1. - at.brightness);
            });
            ui.set_bg(knob, solid);
        }
        left(ui, &self.hue_knob, at.hue);
        if let Some(knob) = self.hue_knob.get() {
            ui.set_bg(knob, pure(at.hue));
        }
        if let Some(hue) = self.hue.get() {
            ui.set_access(hue, |a| a.value = hue_value(at));
        }
        left(ui, &self.opacity_knob, at.opacity);
        if let Some(knob) = self.opacity_knob.get() {
            ui.set_bg(knob, solid);
        }
        if let Some(opacity) = self.opacity.get() {
            ui.set_access(opacity, |a| a.value = opacity_value(at));
        }
        if let [Some(strip), Some(end)] = self.fade.each_ref().map(Slot::get) {
            ui.set_paint(strip, |p| p.gradient = Some(fade(solid)));
            ui.set_bg(end, solid);
        }
        self.sample.show(ui, color, &theme);
        for (slot, ready) in self.ready.iter().zip(&self.options.get().ready) {
            if let Some(node) = slot.get() {
                let chosen = same(*ready, color);
                ui.set_paint(node, |p| p.border_color = if chosen { theme.text } else { Color::TRANSPARENT });
                ui.set_access(node, |a| a.value = AccessValue::Toggled(chosen));
            }
        }
    }

    /// Goes to `place` for the user.
    fn go(&self, ui: &mut Ui, place: Place) {
        self.at.set(place);
        let color = place.color();
        let other = self.color.put(color);
        self.draw(ui);
        self.write(ui, color);
        if other {
            self.color.tell(ui, &self.on_change, color);
        }
    }

    /// Takes `color` for the user.
    fn take(&self, ui: &mut Ui, color: Color) {
        let color = self.options.get().clean()(color);
        self.go(ui, self.at.get().of(color));
    }

    fn write(&self, ui: &mut Ui, color: Color) {
        let words = color.to_string();
        if let Some(code) = self.code.get()
            && ui.input_text(code) != Some(&words)
        {
            ui.set_input_text(code, &words);
        }
    }

    /// Takes the code in the field. Words that are none give way to the colour.
    fn read(&self, ui: &mut Ui) {
        let typed = self.code.get().and_then(|code| ui.input_text(code)).and_then(|words| words.parse().ok());
        match typed {
            Some(color) if !same(color, self.color.get()) => self.take(ui, color),
            _ => self.write(ui, self.color.get()),
        }
    }

    fn drag(&self, ui: &mut Ui, id: NodeId, part: Part, e: DragEvent) {
        let Some(size) = ui.layout_size(id).filter(|_| e.phase != DragPhase::End) else { return };
        let at = self.at.get();
        let of = |along: f32, whole: f32| if whole > 0. { (along / whole).clamp(0., 1.) } else { 0. };
        let along = of(e.local.x - KNOB / 2., size.w - KNOB);
        self.go(
            ui,
            match part {
                Part::Area => Place { saturation: of(e.local.x, size.w), brightness: 1. - of(e.local.y, size.h), ..at },
                Part::Hue => Place { hue: along, ..at },
                Part::Opacity => Place { opacity: along, ..at },
            },
        );
    }

    fn key(&self, ui: &mut Ui, part: Part, key: &Key) -> bool {
        if (Key { shift: false, ..key.clone() }).modifiers() != Default::default() {
            return false;
        }
        let at = self.at.get();
        let steps = if part == Part::Hue { DEGREES } else { SHARES };
        // To the nearest step, so that the steps add up to what a screen reader says.
        let step = |from: f32, by: f32| (((from * steps).round() + by) / steps).clamp(0., 1.);
        let by = if key.shift { MANY } else { 1. };
        let along = |by: f32| match part {
            Part::Area => Place { saturation: step(at.saturation, by), ..at },
            Part::Hue => Place { hue: step(at.hue, by), ..at },
            Part::Opacity => Place { opacity: step(at.opacity, by), ..at },
        };
        let up = |by: f32| match part {
            Part::Area => Place { brightness: step(at.brightness, by), ..at },
            _ => along(by),
        };
        let place = match key.name.as_str() {
            "left" => along(-by),
            "right" => along(by),
            "up" => up(by),
            "down" => up(-by),
            "pageup" => up(MANY),
            "pagedown" => up(-MANY),
            "home" => along(-steps),
            "end" => along(steps),
            _ => return false,
        };
        self.go(ui, place);
        true
    }
}

/// Whether both have one code.
fn same(a: Color, b: Color) -> bool {
    a.to_string() == b.to_string()
}

fn area_words(at: Place) -> AccessValue {
    AccessValue::Text(format!("{}, {}", share(at.saturation), share(at.brightness)))
}

fn hue_value(at: Place) -> AccessValue {
    AccessValue::Number { now: (at.hue * DEGREES).round(), min: 0., max: DEGREES }
}

fn opacity_value(at: Place) -> AccessValue {
    AccessValue::Number { now: (at.opacity * SHARES).round(), min: 0., max: SHARES }
}

impl Lasting for Panel {
    fn fits(&self, next: &Self) -> bool {
        let (now, next_options) = (self.options.get(), next.options.get());
        self.color.fits(&next.color)
            && now.opacity == next_options.opacity
            && now.ready.len() == next_options.ready.len()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.color.go_on(ui, self, &next.color, false);
        // The place may be another one than that of the colour that is described.
        self.draw(ui);
    }
}

impl Show<Color> for Panel {
    fn show(&self, ui: &mut Ui, color: Color) {
        if !same(self.at.get().color(), color) {
            self.at.set(self.at.get().of(color));
        }
        self.draw(ui);
        self.write(ui, color);
    }
}

/// The grey of the squares behind a colour that is not opaque.
const SQUARE: Color = rgb(0xCBD0D6);

/// Squares of white and grey, which show through a colour that is not opaque.
fn squares(c: &mut Canvas) {
    const SIDE: f32 = 5.;
    let (columns, rows) = ((c.size.w / SIDE).ceil() as usize, (c.size.h / SIDE).ceil() as usize);
    for row in 0..rows.min(64) {
        for column in (row % 2..columns.min(256)).step_by(2) {
            let (x, y) = (column as f32 * SIDE, row as f32 * SIDE);
            c.rect(Rect { x, y, w: SIDE.min(c.size.w - x), h: SIDE.min(c.size.h - y) }, SQUARE);
        }
    }
}

/// `el` over all of its parent but `x` at the left and the right and `y` above and below.
fn over(el: El, x: f32, y: f32) -> El {
    el.absolute().left(x).right(x).top(y).bottom(y)
}

/// The line around a sample, which keeps a colour like that of the page apart from it.
fn edge(color: Color, theme: &Theme) -> Color {
    color.lerp(theme.text, 0.15)
}

/// The nodes of a square that shows a colour.
#[derive(Default)]
struct Sample {
    fill: Slot,
    behind: Slot,
}

impl Sample {
    fn show(&self, ui: &mut Ui, color: Color, theme: &Theme) {
        if let [Some(fill), Some(behind)] = [&self.fill, &self.behind].map(Slot::get) {
            ui.set_bg(fill, color);
            ui.set_paint(fill, |p| p.border_color = edge(color, theme));
            ui.set_opacity(behind, if color.a < 1. { 1. } else { 0. });
        }
    }
}

/// The state of a colour picker.
struct Picker {
    theme: Given<Theme>,
    options: Given<ColorOptions>,
    color: Value<Color>,
    /// The colour of the open panel.
    inner: Value<Color>,
    sample: Sample,
    label: Slot,
    on_change: Callback<Color>,
    open: RefCell<Option<NodeId>>,
}

impl Picker {
    fn open(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        if self.open.borrow().is_some_and(|panel| ui.is_live(panel)) {
            return;
        }
        let picker = self.clone();
        self.inner.put(self.color.get());
        let panel = self.theme.get().color_panel(&self.inner, &self.options.get(), move |ui, color| {
            if picker.color.put(color) {
                picker.show(ui, color);
                picker.color.tell(ui, &picker.on_change, color);
            }
        });
        let panel = self.theme.get().open_popover(ui, field, panel);
        *self.open.borrow_mut() = Some(panel);
    }
}

impl Lasting for Picker {
    fn fits(&self, next: &Self) -> bool {
        self.color.fits(&next.color)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.color.go_on(ui, self, &next.color, true);
    }
}

impl Show<Color> for Picker {
    fn show(&self, ui: &mut Ui, color: Color) {
        self.sample.show(ui, color, &self.theme.get());
        if let Some(label) = self.label.get() {
            ui.set_text(label, &color.to_string());
        }
        if self.open.borrow().is_some_and(|panel| ui.is_live(panel)) {
            self.inner.set(ui, color);
        }
    }
}

impl Theme {
    /// A panel in which the user chooses a colour: an area for its saturation, from left to right, and its brightness,
    /// from below to above, a strip for its hue, one for its opacity when the options have it, and a field for its
    /// code, such as `#2f6fed`. A press or a drag goes to a place, and so do the arrow keys, by one hundredth or one
    /// degree, and by ten with Shift. The field takes a code at Enter and when the user leaves it, and words that are
    /// none give way to the colour. `on_change` is called at each change, with a colour that has such a code. Give it
    /// a [`Value`] to read and set the colour from outside.
    pub fn color_panel(
        &self,
        color: impl Into<Value<Color>>,
        options: &ColorOptions,
        on_change: impl FnMut(&mut Ui, Color) + 'static,
    ) -> El {
        let color = color.into().cleaned(options.clean());
        let first = Place { hue: 0., saturation: 0., brightness: 0., opacity: 1. }.of(color.get());
        let state = Rc::new(Panel {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            color,
            at: Cell::new(first),
            area: Slot::default(),
            area_knob: Slot::default(),
            hue: Slot::default(),
            hue_knob: Slot::default(),
            opacity: Slot::default(),
            opacity_knob: Slot::default(),
            fade: Default::default(),
            sample: Sample::default(),
            code: Slot::default(),
            ready: options.ready.iter().map(|_| Slot::default()).collect(),
            on_change: Callback::new(on_change),
        });
        state.color.shown_by(&state);
        let color = state.color.get();
        let solid = Color { a: 1., ..color };
        let shared = Local::of(&state);
        let knob = |slot: &Slot, fill: Color| {
            div()
                .slot(slot)
                .absolute()
                .size(KNOB)
                .rounded_full()
                .bg(fill)
                .border(2.)
                .border_color(Color::WHITE)
                .shadow(Color::BLACK.opacity(0.45), point(0., 0.), 3., 0.)
                .style(|s| s.margin.left = LengthPercentageAuto::Length(-KNOB / 2.))
        };
        let part = |slot: &Slot, part: Part, name: usize, value: AccessValue| {
            let (drag, keys) = (shared.clone(), shared.clone());
            div()
                .slot(slot)
                .role(Role::Slider)
                .access_label(options.names[name].clone())
                .access_value(value)
                .relative()
                .focusable()
                .focus_ring(self.focus, 2., 2.)
                .on_drag(move |ui, id, e| drag.get().drag(ui, id, part, e))
                .on_key(move |ui, _, key| keys.get().key(ui, part, key))
        };
        let area = part(&state.area, Part::Area, 0, area_words(first))
            .cursor(Cursor::Crosshair)
            .h(AREA)
            .rounded(self.radius)
            .bg_gradient(90., Color::WHITE, pure(first.hue))
            .child(over(div(), 0., 0.).rounded(self.radius).bg_gradient(180., Color::BLACK.opacity(0.), Color::BLACK))
            .child(
                knob(&state.area_knob, solid).style(|s| s.margin.top = LengthPercentageAuto::Length(-KNOB / 2.)).style(
                    move |s| {
                        s.inset.left = LengthPercentageAuto::Percent(first.saturation);
                        s.inset.top = LengthPercentageAuto::Percent(1. - first.brightness);
                    },
                ),
            );
        // The colours of a strip reach from the middle of the knob at one end to that at the other.
        let strip = |el: El, rail: El, slot: &Slot, fill: Color, at: f32| {
            let above = (STRIP - KNOB) / 2.;
            let knob = knob(slot, fill).top(above).style(move |s| s.inset.left = LengthPercentageAuto::Percent(at));
            el.h(STRIP)
                .rounded_full()
                .cursor(Cursor::Pointer)
                .child(over(rail, 0., 0.).rounded_full().overflow_hidden())
                .child(over(div(), KNOB / 2., 0.).child(knob))
        };
        let sixths = (0..6).map(|i| {
            let [from, to] = [i, i + 1].map(|i| pure(i as f32 / 6.));
            div().flex_1().bg_gradient(90., from, to)
        });
        let rail = div().bg(pure(0.)).child(over(div(), KNOB / 2., 0.).flex_row().children(sixths));
        let hue = part(&state.hue, Part::Hue, 1, hue_value(first));
        let hue = strip(hue, rail, &state.hue_knob, pure(first.hue), first.hue);
        let opacity = options.opacity.then(|| {
            let [slot, end] = &state.fade;
            let half = STRIP / 2.;
            let round = Corners { tr: half, br: half, ..Corners::all(0.) };
            let end = div().slot(end).absolute().right(0.).w(KNOB / 2.).h(STRIP).rounded_corners(round).bg(solid);
            // Half white and half grey, as the squares are.
            let round = Corners { tl: half, bl: half, ..Corners::all(0.) };
            let mixed = Color::WHITE.lerp(SQUARE, 0.5);
            let start = div().absolute().left(0.).w(KNOB / 2.).h(STRIP).rounded_corners(round).bg(mixed);
            let rail = div()
                .bg(Color::WHITE)
                .child(over(canvas(squares), KNOB / 2., 0.))
                .child(over(div(), KNOB / 2., 0.).slot(slot).bg_gradient(90., solid.opacity(0.), solid))
                .children([start, end]);
            let opacity = part(&state.opacity, Part::Opacity, 2, opacity_value(first));
            strip(opacity, rail, &state.opacity_knob, solid, first.opacity)
        });
        let (submit, leave) = (shared.clone(), shared.clone());
        let code = self
            .text_field(&color.to_string())
            .slot(&state.code)
            .access_label(options.names[3].clone())
            .tabular_numbers()
            .flex_1()
            .min_w_0()
            .on_submit(move |ui, _| submit.get().read(ui))
            .on_focus_visible(move |ui, _, on| {
                if !on {
                    leave.get().read(ui);
                }
            });
        let last = div()
            .flex_row()
            .items_center()
            .gap(10.)
            .child(self.sample(&state.sample, color, self.control_height()))
            .child(code);
        let ready = (!options.ready.is_empty()).then(|| {
            let all = options.ready.iter().zip(&state.ready).map(|(&ready, slot)| {
                let press = shared.clone();
                let chosen = same(ready, color);
                div()
                    .slot(slot)
                    .role(Role::RadioButton)
                    .access_label(ready.to_string())
                    .access_value(AccessValue::Toggled(chosen))
                    .focusable()
                    .cursor(Cursor::Pointer)
                    .size(READY)
                    .p(2.)
                    .rounded(self.radius)
                    .border(1.5)
                    .border_color(if chosen { self.text } else { Color::TRANSPARENT })
                    .focus_ring(self.focus, 2., 0.)
                    .child(self.sample(&Sample::default(), ready, READY - 7.))
                    .on_click(move |ui, _| press.get().take(ui, ready))
            });
            div().flex_row().flex_wrap().gap(4.).children(all)
        });
        div()
            .local(&shared)
            .w(PANEL)
            .flex_col()
            .gap(12.)
            .disabled_opacity(DISABLED)
            .child(area)
            .child(hue)
            .children(opacity)
            .child(last)
            .children(ready)
    }

    /// A field that shows `color` and its code, and opens a [`Theme::color_panel`] under it. It opens by a press,
    /// Enter, Space or Down. The colour changes while the user chooses. Escape and a press outside close the panel.
    pub fn color_picker(
        &self,
        color: impl Into<Value<Color>>,
        options: &ColorOptions,
        on_change: impl FnMut(&mut Ui, Color) + 'static,
    ) -> El {
        let color = color.into().cleaned(options.clean());
        let now = color.get();
        let state = Rc::new(Picker {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            color,
            inner: Value::new(now),
            sample: Sample::default(),
            label: Slot::default(),
            on_change: Callback::new(on_change),
            open: RefCell::new(None),
        });
        state.color.shown_by(&state);
        let label = text(now.to_string())
            .slot(&state.label)
            .truncate()
            .tabular_numbers()
            .flex_1()
            .min_w_0()
            .text_size(self.text_size)
            .text_color(self.text);
        let sample = self.sample(&state.sample, now, 20.);
        let state = Local::of(&state);
        let (press, keys) = (state.clone(), state.clone());
        div()
            .local(&state)
            .role(Role::PopUpButton)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .gap(8.)
            .min_w_0()
            .w(FIELD)
            .h(self.control_height())
            .min_h(self.control_height())
            .px(8.)
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(sample)
            .child(label)
            .on_click(move |ui, field| press.get().open(ui, field))
            .on_key(move |ui, field, key| {
                let down = key.name == "down" && key.modifiers() == Default::default();
                if down {
                    keys.get().open(ui, field);
                }
                down
            })
    }

    /// A square of `color`, with squares behind it that show through.
    fn sample(&self, sample: &Sample, color: Color, side: f32) -> El {
        let round = self.radius.min(side / 4.);
        // The squares have no round corners, so they end before those of the sample.
        let inset = (round * 0.3).ceil();
        div()
            .relative()
            .flex_shrink_0()
            .size(side)
            .child(
                over(div(), 0., 0.)
                    .slot(&sample.behind)
                    .rounded(round)
                    .bg(Color::WHITE)
                    .opacity(if color.a < 1. { 1. } else { 0. })
                    .child(over(canvas(squares), inset, inset)),
            )
            .child(
                over(div(), 0., 0.)
                    .slot(&sample.fill)
                    .rounded(round)
                    .bg(color)
                    .border(1.)
                    .border_color(edge(color, self)),
            )
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, Color, EditCommand, Event, NodeId, Role, Ui, View, div, point, rgb, rgba};

    use super::{ColorOptions, Place};
    use crate::test_support::*;
    use crate::{Theme, Value};

    /// The nodes of a panel: the area, the strips, the field and the ready colours.
    fn stops(ui: &Ui, id: NodeId, into: &mut Vec<NodeId>) {
        for child in ui.children(id) {
            let role = ui.access(child).and_then(|a| a.role);
            if matches!(role, Some(Role::Slider | Role::RadioButton)) || ui.input_text(child).is_some() {
                into.push(child);
            }
            stops(ui, child, into);
        }
    }

    fn parts(ui: &Ui) -> Vec<NodeId> {
        let mut found = Vec::new();
        stops(ui, widget(ui), &mut found);
        found
    }

    fn all() -> ColorOptions {
        ColorOptions { opacity: true, ready: vec![rgb(0xff0000), rgb(0x00ff00)], ..Default::default() }
    }

    fn shown(ui: &Ui, field: NodeId) -> String {
        ui.input_text(field).expect("the field").to_string()
    }

    #[test]
    fn every_colour_is_at_its_place_and_the_place_gives_it_back() {
        let start = Place { hue: 0.4, saturation: 0.6, brightness: 0., opacity: 1. };
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(5) {
                    let color = rgba(r << 24 | g << 16 | b << 8 | 0x80);
                    let place = start.of(color);
                    let within = [place.hue, place.saturation, place.brightness].iter().all(|v| (0. ..=1.).contains(v));
                    assert!(within, "{color} {place:?}");
                    assert_eq!(place.color().to_string(), color.to_string());
                }
            }
        }
    }

    #[test]
    fn a_grey_colour_keeps_the_hue_that_was_chosen() {
        let color = Value::new(rgb(0x0000ff));
        let mut ui = ui_with(Theme::light().color_panel(&color, &ColorOptions::default(), |_, _| {}));
        tab(&mut ui);
        key(&mut ui, "home");
        assert_eq!(color.get(), Color::WHITE);
        key(&mut ui, "end");
        assert_eq!(color.get(), rgb(0x0000ff));
        let down = organza::Key { name: "pagedown".into(), ..Default::default() };
        (0..10).for_each(|_| _ = ui.key(&down));
        assert_eq!(color.get(), Color::BLACK);
        key(&mut ui, "pageup");
        assert_eq!(color.get(), rgb(0x00001a));
    }

    #[test]
    fn a_press_and_a_drag_go_to_the_colour_under_the_pointer() {
        let log = Log::default();
        let page = div().p(20.).child(Theme::light().color_panel(rgb(0xff0000), &all(), logging(&log)));
        let mut ui = ui_with(page);
        let [area, hue, opacity, field, ..] = parts(&ui)[..] else { panic!("four parts") };
        let box_of = |ui: &Ui, id| ui.bounds(id).expect("laid out");
        let a = box_of(&ui, area);
        press(&mut ui, point(a.x + a.w - 0.1, a.y + a.h / 2.));
        assert_eq!(log.borrow().last(), Some(&rgb(0x800000)), "half as bright");
        ui.dispatch(Event::MouseMove { pos: point(a.x - 50., a.y - 50.) });
        release(&mut ui, point(a.x - 50., a.y - 50.));
        assert_eq!(log.borrow().last(), Some(&Color::WHITE), "a drag past the corner is at it");
        click(&mut ui, point(a.x + a.w - 0.1, a.y));
        let h = box_of(&ui, hue);
        click(&mut ui, point(h.x + h.w / 2., h.y + 5.));
        assert_eq!(log.borrow().last(), Some(&rgb(0x00ffff)), "the middle of the hues");
        let o = box_of(&ui, opacity);
        click(&mut ui, point(o.x, o.y + 5.));
        assert_eq!(log.borrow().last(), Some(&rgba(0x00ffff00)));
        assert_eq!(shown(&ui, field), "#00ffff00");
    }

    #[test]
    fn the_keys_go_by_a_hundredth_a_degree_and_ten_with_shift() {
        let color = Value::new(rgb(0xff0000));
        let mut ui = ui_with(Theme::light().color_panel(&color, &all(), |_, _| {}));
        let [area, hue, opacity, ..] = parts(&ui)[..] else { panic!("three parts") };
        let value = |ui: &Ui, id| ui.access(id).unwrap().value.clone();
        tab(&mut ui);
        key(&mut ui, "left");
        assert!(ui.key(&organza::Key { name: "down".into(), shift: true, ..Default::default() }));
        assert_eq!(value(&ui, area), AccessValue::Text("99%, 90%".into()));
        assert_eq!(color.get().to_string(), "#e60202");
        tab(&mut ui);
        key(&mut ui, "right");
        key(&mut ui, "pageup");
        assert_eq!(value(&ui, hue), AccessValue::Number { now: 11., min: 0., max: 360. });
        tab(&mut ui);
        key(&mut ui, "home");
        assert_eq!(value(&ui, opacity), AccessValue::Number { now: 0., min: 0., max: 100. });
        assert_eq!(color.get().a, 0.);
        assert!(!ui.key(&organza::Key { name: "left".into(), command: true, ..Default::default() }), "not its key");
    }

    #[test]
    fn the_field_takes_a_code_and_gives_way_when_it_is_none() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().color_panel(rgb(0xff0000), &all(), logging(&log)));
        let field = parts(&ui)[3];
        ui.focus(field);
        ui.set_input_text(field, "0F08");
        ui.edit(EditCommand::Enter);
        assert_eq!((shown(&ui, field), log.borrow().clone()), ("#00ff0088".into(), vec![rgba(0x00ff0088)]));
        ui.prepare();
        ui.set_input_text(field, "green");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((shown(&ui, field), log.borrow().len()), ("#00ff0088".into(), 1));
    }

    #[test]
    fn a_panel_without_opacity_has_only_opaque_colours() {
        let color = Value::new(rgba(0x00ff0088));
        let mut ui = ui_with(Theme::light().color_panel(&color, &ColorOptions::default(), |_, _| {}));
        assert_eq!((color.get(), parts(&ui).len()), (rgb(0x00ff00), 3));
        let field = parts(&ui)[2];
        ui.focus(field);
        ui.set_input_text(field, "#0000ff10");
        ui.edit(EditCommand::Enter);
        assert_eq!((color.get(), shown(&ui, field)), (rgb(0x0000ff), "#0000ff".into()));
        color.set(&mut ui, Color { r: f32::NAN, g: 2., b: -1., a: 0. });
        assert_eq!((color.get(), shown(&ui, field)), (rgb(0x00ff00), "#00ff00".into()));
    }

    #[test]
    fn a_page_drawn_again_shows_the_colour_of_the_state_and_keeps_the_hue() {
        let view = View::new(rgb(0xff0000), |color: &Color, view: &View<Color>| {
            Theme::light().color_panel(*color, &all(), view.on_value(|s: &mut Color, color| *s = color))
        });
        let mut ui = ui_with(view.el());
        let [area, hue, _, field, red, green] = parts(&ui)[..] else { panic!("six parts") };
        let marked = |ui: &Ui, id: NodeId| ui.access(id).unwrap().value == AccessValue::Toggled(true);
        let degrees = |ui: &Ui| ui.access(hue).unwrap().value.clone();
        view.update(&mut ui, |color| *color = rgb(0x00ff00));
        ui.prepare();
        assert_eq!((shown(&ui, field), marked(&ui, red), marked(&ui, green)), ("#00ff00".into(), false, true));
        assert_eq!(degrees(&ui), AccessValue::Number { now: 120., min: 0., max: 360. });
        ui.focus(area);
        key(&mut ui, "home");
        assert_eq!((view.read(|color| *color), shown(&ui, field)), (Color::WHITE, "#ffffff".into()));
        assert_eq!(degrees(&ui), AccessValue::Number { now: 120., min: 0., max: 360. });
        view.update(&mut ui, |color| *color = rgb(0x808080));
        ui.prepare();
        assert_eq!((shown(&ui, field), ui.focused()), ("#808080".into(), Some(area)));
        assert_eq!(degrees(&ui), AccessValue::Number { now: 120., min: 0., max: 360. });
    }

    #[test]
    fn a_ready_colour_is_taken_by_a_press_and_marked() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().color_panel(rgb(0xff0000), &all(), logging(&log)));
        let ready = [parts(&ui)[4], parts(&ui)[5]];
        let marked = |ui: &Ui| ready.map(|id| ui.access(id).unwrap().value == AccessValue::Toggled(true));
        assert_eq!(marked(&ui), [true, false]);
        click_on(&mut ui, ready[1]);
        assert_eq!((marked(&ui), log.borrow().clone()), ([false, true], vec![rgb(0x00ff00)]));
        click_on(&mut ui, ready[1]);
        assert_eq!(log.borrow().len(), 1, "it is the colour already");
    }

    #[test]
    fn a_picker_opens_its_panel_and_both_show_one_colour() {
        let log = Log::default();
        let color = Value::new(rgb(0xff0000));
        let mut ui = ui_with(Theme::light().color_picker(&color, &ColorOptions::default(), logging(&log)));
        let label = |ui: &Ui| ui.text(child(ui, widget(ui), 1)).map(String::from);
        assert_eq!(label(&ui).as_deref(), Some("#ff0000"));
        tab(&mut ui);
        key(&mut ui, "down");
        let panel = ui.overlays()[0];
        settle(&mut ui);
        let mut found = Vec::new();
        stops(&ui, panel, &mut found);
        assert_eq!(ui.focused(), Some(found[0]), "the area has the focus");
        key(&mut ui, "home");
        assert_eq!((label(&ui).as_deref(), color.get()), (Some("#ffffff"), Color::WHITE));
        assert_eq!(*log.borrow(), [Color::WHITE]);
        color.set(&mut ui, rgb(0x123456));
        assert_eq!((label(&ui).as_deref(), shown(&ui, found[2])), (Some("#123456"), "#123456".into()));
        assert_eq!(log.borrow().len(), 1, "on_change is for the user's changes");
        key(&mut ui, "escape");
        assert!(ui.overlays().is_empty());
        assert_eq!(ui.focused(), Some(widget(&ui)));
    }
}
