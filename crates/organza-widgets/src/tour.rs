//! A tour of the app: the page goes dark but for one part of it, and a panel beside that says what it is for.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    Canvas, Color, Corners, El, FONT_SEMIBOLD, Handler, Key, NodeId, Overlay, Rect, Role, Size, Slot, Ui, canvas, div,
    point, text,
};

use crate::Theme;
use crate::effects::follow::{Moves, Spring, run};
use crate::effects::{ease_out, is_shown, part};
use crate::glance::on_size;
use crate::outline::move_focus;

/// The room between a part of the page and the light around it, and the least radius of its corners.
const AROUND: f32 = 6.;
const ROUND: f32 = 10.;
/// How long a wave goes out from the light once it is there, in seconds, how much later the second one does, and how far.
const WAVE: f32 = 1.1;
const LATER: f32 = 0.38;
const OUT: f32 = 24.;
/// The width of the panel, its room to the part, and to the edges of the window.
const WIDTH: f32 = 320.;
const GAP: f32 = 16.;
const MARGIN: f32 = 16.;
/// The length and half the width of the tip of the panel, which points at the light.
const TIP: f32 = 9.;
const TIP_WIDE: f32 = 9.;
/// How dark the page gets.
const DARK: f32 = 0.55;
/// How fast the light goes from part to part, in radians a second.
const QUICK: f32 = 13.;
/// The dots of the steps: their radius, the length of the one of this step, and the room from one to the next.
const DOT: f32 = 3.;
const LONG: f32 = 16.;
const PITCH: f32 = 12.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.93;

/// A step of a [`Theme::open_tour`]: a title, a few words, and the part of the page that they are about.
#[derive(Clone, Debug)]
pub struct TourStep {
    title: String,
    words: String,
    at: Option<Slot>,
}

impl TourStep {
    /// A step with this title in the middle of the window, which is about no part of the page, such as the first one.
    pub fn new(title: impl Into<String>) -> TourStep {
        TourStep { title: title.into(), words: String::new(), at: None }
    }

    /// Lights the element with this slot. It is scrolled into view, and one that is not on the page is left out.
    pub fn at(mut self, slot: &Slot) -> TourStep {
        self.at = Some(slot.clone());
        self
    }

    /// What to say of it.
    pub fn words(mut self, words: impl Into<String>) -> TourStep {
        self.words = words.into();
        self
    }
}

/// The words on the buttons of a [`Theme::open_tour`]. They are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct TourOptions {
    /// Goes on: "Next".
    pub next: String,
    /// Goes back: "Back".
    pub back: String,
    /// Ends the tour at its last step: "Done".
    pub done: String,
    /// Ends it before that: "Skip".
    pub skip: String,
    /// What a screen reader says between the number of a step and the count of them: "of", as in "2 of 5".
    pub of: String,
}

impl Default for TourOptions {
    fn default() -> TourOptions {
        let [next, back, done, skip, of] = ["Next", "Back", "Done", "Skip", "of"].map(String::from);
        TourOptions { next, back, done, skip, of }
    }
}

/// What is lit, and how much of the tour is there.
#[derive(Clone, Copy, Default)]
struct Light {
    x: Spring,
    y: Spring,
    w: Spring,
    h: Spring,
    /// The place of the panel.
    left: Spring,
    top: Spring,
    /// How much of the tour shows, and how much of the words of this step.
    seen: Spring,
    said: Spring,
    /// The dot of this step.
    dot: Spring,
    /// The radius of the corners of the light.
    round: Spring,
}

impl Light {
    fn springs(&mut self) -> [&mut Spring; 10] {
        let Light { x, y, w, h, left, top, seen, said, dot, round } = self;
        [x, y, w, h, left, top, seen, said, dot, round]
    }

    fn aim(&mut self, hole: Rect) {
        (self.x.aim, self.y.aim, self.w.aim, self.h.aim) = (hole.x, hole.y, hole.w, hole.h);
    }

    fn hole(&self) -> Rect {
        Rect::new(self.x.now, self.y.now, self.w.now.max(0.), self.h.now.max(0.))
    }
}

struct Tour {
    theme: Theme,
    options: TourOptions,
    steps: Vec<TourStep>,
    at: Cell<usize>,
    light: Cell<Light>,
    /// The seconds since the light is there, or None while it is on its way or nothing is lit.
    wave: Cell<Option<f32>>,
    /// The size of the panel.
    size: Cell<Size>,
    root: Slot,
    shade: Slot,
    panel: Slot,
    content: Slot,
    title: Slot,
    words: Slot,
    dots: Slot,
    back: Slot,
    next: Slot,
    done: Slot,
    skip: Slot,
    moves: Moves,
    is_over: Cell<bool>,
    on_end: Cell<Option<End>>,
    me: Weak<Tour>,
}

/// What runs once at the end, with whether the last step was seen.
type End = Box<dyn FnOnce(&mut Ui, bool)>;

impl Tour {
    /// The part of the page that the step is about, with the light around it, and the radius of the corners of that.
    fn hole(&self, ui: &mut Ui) -> Option<(Rect, f32)> {
        let node = self.steps[self.at.get()].at.as_ref()?.get().filter(|&id| ui.is_live(id) && is_shown(ui, id))?;
        ui.reveal(node);
        ui.layout();
        let part = ui.drawn_bounds(node).filter(|part| part.w > 0. && part.h > 0.)?;
        let round = ui.paint(node).map_or(0., |p| p.radius.tl.max(p.radius.br)).min(part.w.min(part.h) / 2.);
        let hole = Rect::new(part.x - AROUND, part.y - AROUND, part.w + 2. * AROUND, part.h + 2. * AROUND);
        Some((hole, (round + AROUND).max(ROUND)))
    }

    /// Shows the step `at`. The light and the panel go to it, or are there at once.
    fn show(&self, ui: &mut Ui, at: usize) {
        self.at.set(at);
        let (step, last) = (&self.steps[at], self.steps.len() - 1);
        let set = |ui: &mut Ui, slot: &Slot, on: bool| {
            if let Some(id) = slot.get() {
                ui.set_style(id, |s| s.display = if on { Display::Flex } else { Display::None });
            }
        };
        for (slot, words) in [(&self.title, &step.title), (&self.words, &step.words)] {
            slot.get().into_iter().for_each(|id| ui.set_text(id, words));
        }
        // The buttons that go are focused no more, so the one to go on with takes the focus.
        let (next, done) = (at < last, at == last);
        let goes_on = if next { &self.next } else { &self.done };
        set(ui, goes_on, true);
        let focused = ui.focused();
        let is_going = |slot: &Slot, stays: bool| !stays && focused.is_some() && slot.get() == focused;
        if is_going(&self.back, at > 0) || is_going(&self.next, next) || is_going(&self.done, done) || focused.is_none()
        {
            goes_on.get().into_iter().for_each(|id| move_focus(ui, id));
        }
        for (slot, on) in [
            (&self.words, !step.words.is_empty()),
            (&self.back, at > 0),
            (&self.next, next),
            (&self.done, done),
            (&self.skip, next),
        ] {
            set(ui, slot, on);
        }
        if let Some(panel) = self.panel.get() {
            let label = format!("{}, {} {} {}", step.title, at + 1, self.options.of, last + 1);
            ui.set_access(panel, |a| a.label = Some(label));
        }
        let mut light = self.light.get();
        light.dot.aim = at as f32;
        light.said = Spring::from(0., 1.);
        self.light.set(light);
        self.wave.set(None);
        self.place(ui, false);
    }

    /// Finds the places of the light and of the panel.
    fn place(&self, ui: &mut Ui, at_once: bool) {
        let (hole, round) = self.hole(ui).unzip();
        ui.layout();
        let Some(size) = self.panel.get().and_then(|id| ui.layout_size(id)) else { return };
        self.size.set(size);
        let view = ui.viewport();
        let middle = Rect::new(view.w / 2., view.h / 2., 0., 0.);
        let (left, top) = beside(hole, (size.w, size.h), (view.w, view.h));
        let mut light = self.light.get();
        light.aim(hole.unwrap_or(middle));
        (light.left.aim, light.top.aim, light.round.aim) = (left, top, round.unwrap_or(ROUND));
        if at_once {
            [&mut light.x, &mut light.y, &mut light.w, &mut light.h, &mut light.round]
                .into_iter()
                .for_each(Spring::jump);
        }
        if at_once || light.seen.now == 0. {
            light.left.jump();
            light.top.jump();
        }
        self.light.set(light);
        self.start(ui);
    }

    fn start(&self, ui: &mut Ui) {
        if let (Some(root), Some(me)) = (self.root.get(), self.me.upgrade()) {
            run(ui, root, &self.moves, move |ui, _, secs| me.step(ui, secs));
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut light = self.light.get();
        let mut rests = true;
        for (i, spring) in light.springs().into_iter().enumerate() {
            match secs {
                Some(secs) => spring.step(secs, if i < 6 { QUICK } else { 16. }, if i < 6 { 0.85 } else { 1. }),
                None => spring.jump(),
            }
            rests &= spring.rests(if i < 6 { 0.1 } else { 0.003 });
        }
        self.light.set(light);
        rests &= self.goes_out(&light, secs);
        let seen = light.seen.now.clamp(0., 1.);
        for slot in [&self.shade, &self.dots] {
            slot.get().into_iter().for_each(|id| ui.repaint(id));
        }
        if let Some(panel) = self.panel.get() {
            ui.set_paint(panel, |p| {
                p.opacity = seen;
                p.transform.translate = point(light.left.now, light.top.now + 8. * (1. - seen));
            });
        }
        self.content.get().into_iter().for_each(|id| ui.set_opacity(id, light.said.now.clamp(0., 1.)));
        if rests && self.is_over.get() {
            self.root.get().into_iter().for_each(|root| ui.close_overlay(root));
        }
        !rests
    }

    /// Has two waves go out from the light once it is nearly there. Returns whether they are gone.
    fn goes_out(&self, light: &Light, secs: Option<f32>) -> bool {
        let is_lit = light.w.aim > 0. && !self.is_over.get();
        let far =
            [light.x, light.y, light.w, light.h].iter().map(|part| (part.aim - part.now).abs()).fold(0., f32::max);
        let wave = match (self.wave.get(), secs) {
            _ if !is_lit => None,
            (_, None) => Some(WAVE + LATER),
            (Some(wave), Some(secs)) => Some(wave + secs),
            (None, _) => (far < 6.).then_some(0.),
        };
        self.wave.set(wave);
        !is_lit || wave.is_some_and(|wave| wave >= WAVE + LATER)
    }

    fn paint_shade(&self, c: &mut Canvas) {
        let light = self.light.get();
        let (hole, seen) = (light.hole(), light.seen.now.clamp(0., 1.));
        // So wide a border that it covers the window wherever the hole is.
        let far = c.size.w + c.size.h + hole.x.abs() + hole.y.abs();
        let round = light.round.now.min(hole.w / 2.).min(hole.h / 2.);
        let around = |by: f32| Rect::new(hole.x - by, hole.y - by, hole.w + 2. * by, hole.h + 2. * by);
        c.outline(around(far), Corners::all(round + far), far, Color::BLACK.opacity(DARK * seen));
        if round <= 0. {
            return;
        }
        let ink = self.theme.focus;
        for later in [0., LATER] {
            let t = part(self.wave.get().unwrap_or(0.) - later, 0., WAVE);
            if t > 0. && t < 1. {
                let by = OUT * ease_out(t);
                c.outline(around(by), Corners::all(round + by), 2., ink.opacity(0.75 * (1. - t) * seen));
            }
        }
        c.outline(around(2.), Corners::all(round + 2.), 2., ink.opacity(seen));
        self.paint_tip(c, &light, hole);
    }

    /// The tip of the panel on the side where the light is. While they pass each other it has none.
    fn paint_tip(&self, c: &mut Canvas, light: &Light, hole: Rect) {
        let (size, seen) = (self.size.get(), light.seen.now.clamp(0., 1.));
        let panel = Rect::new(light.left.now, light.top.now + 8. * (1. - seen), size.w, size.h);
        let near = self.theme.radius + 6. + TIP_WIDE;
        let along = |v: f32, from: f32, to: f32| if from < to { v.clamp(from, to) } else { (from + to) / 2. };
        let x = along(hole.center().x, panel.x + near, panel.right() - near);
        let y = along(hole.center().y, panel.y + near, panel.bottom() - near);
        // The point of the tip, and the way from there to the panel.
        let (tip, dx, dy) = match () {
            () if hole.bottom() <= panel.y => (point(x, panel.y - TIP), 0., 1.),
            () if hole.y >= panel.bottom() => (point(x, panel.bottom() + TIP), 0., -1.),
            () if hole.right() <= panel.x => (point(panel.x - TIP, y), 1., 0.),
            () if hole.x >= panel.right() => (point(panel.right() + TIP, y), -1., 0.),
            () => return,
        };
        // It goes a little under the panel, whose edge would show between them.
        let foot = |side: f32| {
            point(tip.x + dx * (TIP + 1.) - dy * side * TIP_WIDE, tip.y + dy * (TIP + 1.) + dx * side * TIP_WIDE)
        };
        c.triangle(tip, foot(1.), foot(-1.), self.theme.surface.opacity(seen));
    }

    fn paint_dots(&self, c: &mut Canvas) {
        let (at, y) = (self.light.get().dot.now, c.size.h / 2.);
        let mut x = 0.;
        for i in 0..self.steps.len() {
            let near = (1. - (i as f32 - at).abs()).max(0.);
            let long = 2. * DOT + (LONG - 2. * DOT) * near;
            let ink = self.theme.border.lerp(self.theme.accent, near);
            c.rounded_rect(Rect::new(x, y - DOT, long, 2. * DOT), Corners::all(DOT), ink);
            x += long + PITCH - 2. * DOT;
        }
    }

    fn go(&self, ui: &mut Ui, by: isize) {
        let to = self.at.get().checked_add_signed(by).filter(|&to| to < self.steps.len());
        if let Some(to) = to.filter(|_| !self.is_over.get()) {
            self.show(ui, to);
        }
    }

    /// Ends the tour: the light opens to the whole page.
    fn end(&self, ui: &mut Ui, is_done: bool) {
        if self.is_over.replace(true) {
            return;
        }
        let mut light = self.light.get();
        light.aim(whole(ui));
        light.seen.aim = 0.;
        self.light.set(light);
        self.start(ui);
        if let Some(on_end) = self.on_end.take() {
            on_end(ui, is_done);
        }
    }

    /// A press on the part that is lit goes on, as many try what they are shown. One in the dark does nothing.
    fn press(&self, ui: &mut Ui) {
        let hole = self.light.get().hole();
        if ui.pointer().is_some_and(|p| hole.contains(p)) && self.wave.get().is_some() {
            if self.at.get() + 1 < self.steps.len() { self.go(ui, 1) } else { self.end(ui, true) }
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        match key.name.as_str() {
            "right" => self.go(ui, 1),
            "left" => self.go(ui, -1),
            _ => return false,
        }
        true
    }
}

/// The whole window and more, so that no edge of the light is in it.
fn whole(ui: &Ui) -> Rect {
    let view = ui.viewport();
    Rect::new(-2. * ROUND, -2. * ROUND, view.w + 4. * ROUND, view.h + 4. * ROUND)
}

/// Where a panel of this size goes for `hole`: under it, over it or at a side of it, where there is room, or else at the
/// bottom of the window. What stands high at a side of the window, such as a list, has it beside it if there is room. Without
/// a hole it is in the middle.
fn beside(hole: Option<Rect>, (w, h): (f32, f32), (wide, high): (f32, f32)) -> (f32, f32) {
    let keep = |at: f32, long: f32, room: f32| at.min(room - MARGIN - long).max(MARGIN);
    let Some(hole) = hole else { return (keep((wide - w) / 2., w, wide), keep((high - h) / 2., h, high)) };
    let across = keep(hole.x + (hole.w - w) / 2., w, wide);
    let down = keep(hole.y + (hole.h - h) / 2., h, high);
    let under = (hole.bottom() + GAP + h + MARGIN <= high).then_some((across, hole.bottom() + GAP));
    let over = (hole.y - GAP - h >= MARGIN).then_some((across, hole.y - GAP - h));
    let right = (hole.right() + GAP + w + MARGIN <= wide).then_some((hole.right() + GAP, down));
    let left = (hole.x - GAP - w >= MARGIN).then_some((hole.x - GAP - w, down));
    let is_high = hole.h > hole.w * 1.2 || hole.h > h * 0.6;
    let first = match () {
        () if is_high && hole.right() < wide * 0.4 => right,
        () if is_high && hole.x > wide * 0.6 => left,
        () => None,
    };
    first.or(under).or(over).or(right).or(left).unwrap_or((across, high - MARGIN - h))
}

impl Theme {
    /// Opens a tour of the page over it, and returns that overlay. The page goes dark but for the part that the first of
    /// `steps` is about, and a panel beside it has its title, its words, and buttons to go on and back. At each step the
    /// light glides to the next part, which is scrolled into view, and two waves go out from it there. The right and the left
    /// arrow key go on and back too, a press on the part that is lit goes on, and Escape ends the tour. `on_end` is then called with whether the user has seen it to its last step. Without a
    /// step nothing opens but `on_end` is called.
    ///
    /// ```
    /// use organza::text::FakeText;
    /// use organza::{Slot, Ui, div, size};
    /// use organza_widgets::{Theme, TourOptions, TourStep};
    ///
    /// let (theme, find) = (Theme::light(), Slot::default());
    /// let page = div().child(theme.button("Search").slot(&find));
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(600., 400.), 1., page);
    /// let steps = [
    ///     TourStep::new("Welcome").words("Two things to know before you begin."),
    ///     TourStep::new("Search").words("It finds notes, people and settings.").at(&find),
    /// ];
    /// theme.open_tour(&mut ui, steps, &TourOptions::default(), |_, is_done| println!("{is_done}"));
    /// ```
    pub fn open_tour(
        &self,
        ui: &mut Ui,
        steps: impl IntoIterator<Item = TourStep>,
        options: &TourOptions,
        on_end: impl FnOnce(&mut Ui, bool) + 'static,
    ) -> Option<NodeId> {
        let steps: Vec<TourStep> = steps.into_iter().collect();
        if steps.is_empty() {
            on_end(ui, true);
            return None;
        }
        let mut light = Light::default();
        light.aim(whole(ui));
        light.springs().into_iter().for_each(Spring::jump);
        light.seen.aim = 1.;
        let tour = Rc::new_cyclic(|me| Tour {
            theme: self.clone(),
            options: options.clone(),
            steps,
            at: Cell::new(0),
            light: Cell::new(light),
            wave: Cell::new(None),
            size: Cell::default(),
            root: Slot::default(),
            shade: Slot::default(),
            panel: Slot::default(),
            content: Slot::default(),
            title: Slot::default(),
            words: Slot::default(),
            dots: Slot::default(),
            back: Slot::default(),
            next: Slot::default(),
            done: Slot::default(),
            skip: Slot::default(),
            moves: Moves::default(),
            is_over: Cell::new(false),
            on_end: Cell::new(Some(Box::new(on_end))),
            me: me.clone(),
        });
        let (painted, keys, sized, ended) = (tour.clone(), tour.clone(), tour.clone(), tour.clone());
        let pressed = tour.clone();
        let shade = canvas(move |c: &mut Canvas| painted.paint_shade(c)).slot(&tour.shade).access_hidden();
        let root = div()
            .slot(&tour.root)
            .size_full()
            .overflow_hidden()
            .on_key(move |ui, _, key| keys.key(ui, key))
            .on_click(move |ui, _| pressed.press(ui))
            .child(shade.absolute().left(0.).top(0.).size_full())
            .child(self.tour_panel(&tour))
            // A window of another size has everything at another place.
            .child(on_size(move |ui, _| {
                if !sized.is_over.get() {
                    sized.place(ui, sized.light.get().seen.now > 0.);
                }
            }));
        let on_dismiss: Handler = Box::new(move |ui: &mut Ui, _| ended.end(ui, false));
        let id = ui.open_overlay(root, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() });
        tour.show(ui, 0);
        Some(id)
    }

    fn tour_panel(&self, tour: &Rc<Tour>) -> El {
        let options = &tour.options;
        let on = |button: El, slot: &Slot, act: fn(&Tour, &mut Ui)| {
            let tour = tour.clone();
            button.slot(slot).on_click(move |ui, _| act(&tour, ui))
        };
        let title = text("").slot(&tour.title).text_size(self.text_size * 1.1).font_weight(FONT_SEMIBOLD);
        let words = text("").slot(&tour.words).text_size(self.text_size * SMALL).text_color(self.muted);
        let content = div().slot(&tour.content).w_full().min_w_0().flex_col().gap(4.).child(title).child(words);
        let wide = LONG + (tour.steps.len() as f32 - 1.) * PITCH;
        let painted = tour.clone();
        let dots = canvas(move |c: &mut Canvas| painted.paint_dots(c));
        let dots = dots.slot(&tour.dots).access_hidden().flex_shrink_0().w(wide).h(2. * DOT);
        let quiet = |word: &str| {
            let button = self.button(word).bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT);
            button.text_color(self.muted)
        };
        let buttons = div()
            .w_full()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(8.)
            .child(dots.when(tour.steps.len() == 1, El::hidden))
            .child(div().flex_1())
            .child(on(quiet(&options.skip), &tour.skip, |tour, ui| tour.end(ui, false)))
            .child(on(self.button(&options.back), &tour.back, |tour, ui| tour.go(ui, -1)))
            .child(on(self.primary_button(&options.next), &tour.next, |tour, ui| tour.go(ui, 1)))
            .child(on(self.primary_button(&options.done), &tour.done, |tour, ui| tour.end(ui, true)));
        div()
            .slot(&tour.panel)
            .role(Role::Dialog)
            .absolute()
            .left(0.)
            .top(0.)
            .w(WIDTH)
            .style(|s| s.max_size.width = LengthPercentageAuto::Percent(0.92))
            .p(16.)
            .flex_col()
            .gap(14.)
            .rounded(self.radius + 6.)
            .border(1.)
            .border_color(self.border)
            .bg(self.surface)
            .text_size(self.text_size)
            .text_color(self.text)
            .shadow(Color::BLACK.opacity(0.25), point(0., 10.), 30., -4.)
            .opacity(0.)
            // A press on it is none beside it.
            .on_click(|_, _| {})
            .child(content)
            .child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use organza::size;

    use super::*;
    use crate::test_support::*;

    /// A page with three parts, the last of them far down in a view that scrolls.
    fn page() -> (Film, [Slot; 3]) {
        let slots = [Slot::default(), Slot::default(), Slot::default()];
        let part = |slot: &Slot, w: f32, h: f32| div().slot(slot).flex_shrink_0().w(w).h(h);
        let view = div().h(80.).w(300.).flex_col().overflow_y_scroll();
        let view = view.child(div().flex_shrink_0().h(400.)).child(part(&slots[2], 50., 20.));
        let page = div().flex_col().items_start().child(part(&slots[0], 100., 30.)).child(part(&slots[1], 60., 10.));
        let mut film = Film::of(page.child(view));
        film.ui.set_viewport(size(500., 400.), 1.);
        (film, slots)
    }

    fn open(film: &mut Film, slots: &[Slot; 3], log: &Log<bool>) -> NodeId {
        let steps = [
            TourStep::new("Welcome").words("Four steps"),
            TourStep::new("First").at(&slots[0]).words("Words"),
            TourStep::new("Second").at(&slots[1]),
            TourStep::new("Third").at(&slots[2]).words("Words"),
        ];
        let mut ended = logging(log);
        let theme = Theme::light();
        theme.open_tour(&mut film.ui, steps, &TourOptions::default(), move |ui, done| ended(ui, done)).unwrap()
    }

    fn label(ui: &Ui) -> String {
        ui.access_tree().into_iter().find(|n| n.role == Role::Dialog).map(|n| n.label).unwrap_or_default()
    }

    fn buttons(ui: &Ui) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Button).map(|n| n.label).collect()
    }

    fn press_on(film: &mut Film, name: &str) {
        let tree = film.ui.access_tree();
        let button = tree.into_iter().find(|n| n.role == Role::Button && n.label == name).expect("the button").id;
        let at = film.ui.drawn_bounds(button).unwrap();
        click(&mut film.ui, point(at.x + at.w / 2., at.y + at.h / 2.));
        film.rest();
    }

    /// The part that is lit, by the border of the shade around it.
    fn lit(film: &Film) -> Rect {
        let shade = film.drawn(|i| i.border > 300.)[0];
        let [x, y, w, h] = shade.rect;
        Rect::new(x + shade.border, y + shade.border, w - 2. * shade.border, h - 2. * shade.border)
    }

    fn around(film: &Film, slot: &Slot) -> Rect {
        let part = film.ui.drawn_bounds(slot.get().unwrap()).unwrap();
        Rect::new(part.x - AROUND, part.y - AROUND, part.w + 2. * AROUND, part.h + 2. * AROUND)
    }

    fn same(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 0.2)
    }

    #[test]
    fn the_light_goes_from_part_to_part_and_the_words_with_it() {
        let ((mut film, slots), log) = (page(), Log::default());
        open(&mut film, &slots, &log);
        assert!(film.rest() > 5);
        assert_eq!(
            (label(&film.ui).as_str(), buttons(&film.ui)),
            ("Welcome, 1 of 4", vec!["Skip".into(), "Next".into()])
        );
        assert!(same(lit(&film), Rect::new(250., 200., 0., 0.)), "nothing is lit");
        press_on(&mut film, "Next");
        assert_eq!(label(&film.ui), "First, 2 of 4");
        assert!(same(lit(&film), around(&film, &slots[0])));
        assert!(film.ui.access_tree().iter().any(|n| n.label == "Words"));
        press_on(&mut film, "Next");
        assert!(same(lit(&film), around(&film, &slots[1])));
        assert_eq!(buttons(&film.ui), ["Skip", "Back", "Next"]);
        key(&mut film.ui, "right");
        film.rest();
        let far = around(&film, &slots[2]);
        assert!(same(lit(&film), far) && far.y < 200., "it was scrolled into view: {far:?}");
        assert_eq!(buttons(&film.ui), ["Back", "Done"]);
        key(&mut film.ui, "right");
        key(&mut film.ui, "left");
        film.rest();
        assert_eq!(label(&film.ui), "Second, 3 of 4");
        assert!(log.borrow().is_empty() && !film.ui.wants_frame());
    }

    #[test]
    fn two_waves_go_out_from_the_light_and_it_rests() {
        let ((mut film, slots), log) = (page(), Log::default());
        let ink = Theme::light().focus;
        open(&mut film, &slots, &log);
        assert!(film.rest() < 60, "a step that lights nothing has none");
        key(&mut film.ui, "right");
        let part = around(&film, &slots[0]);
        let mut most = 0;
        while film.ui.wants_frame() {
            film.go(0.);
            let is_wave = |r: [f32; 4]| r[2] > part.w + 5. && r[2] < part.w + 2. * OUT + 1.;
            most = most.max(film.drawn(|i| i.border == 2. && is_wave(i.rect)).len());
        }
        assert_eq!(most, 2);
        assert!(focus_drawn(&film.ui, ink));
    }

    #[test]
    fn a_press_on_the_lit_part_goes_on_and_one_in_the_dark_does_nothing() {
        let ((mut film, slots), log) = (page(), Log::default());
        let id = open(&mut film, &slots, &log);
        film.rest();
        click(&mut film.ui, point(250., 200.));
        press_on(&mut film, "Next");
        click(&mut film.ui, point(490., 390.));
        assert_eq!(label(&film.ui), "First, 2 of 4");
        for next in ["Second, 3 of 4", "Third, 4 of 4"] {
            let lit = lit(&film).center();
            click(&mut film.ui, lit);
            film.rest();
            assert_eq!(label(&film.ui), next);
        }
        let last = lit(&film).center();
        click(&mut film.ui, last);
        film.rest();
        assert_eq!((film.ui.is_live(id), log.borrow().as_slice()), (false, [true].as_slice()));
    }

    #[test]
    fn it_ends_with_done_with_skip_and_with_escape() {
        for (name, is_done) in [("Done", true), ("Skip", false), ("escape", false)] {
            let ((mut film, slots), log) = (page(), Log::default());
            let id = open(&mut film, &slots, &log);
            film.rest();
            match name {
                "Done" => (0..3).chain(3..4).for_each(|i| press_on(&mut film, if i < 3 { "Next" } else { "Done" })),
                "Skip" => press_on(&mut film, "Skip"),
                _ => {
                    key(&mut film.ui, "escape");
                    key(&mut film.ui, "escape");
                    assert!(film.ui.is_live(id), "it fades");
                    film.rest();
                }
            }
            assert_eq!((film.ui.is_live(id), log.borrow().as_slice()), (false, [is_done].as_slice()));
        }
    }

    #[test]
    fn enter_goes_on_and_the_focus_stays_in_the_panel() {
        let ((mut film, slots), log) = (page(), Log::default());
        tab(&mut film.ui);
        let id = open(&mut film, &slots, &log);
        for _ in 0..4 {
            assert!(film.ui.focused().is_some());
            key(&mut film.ui, "enter");
            film.rest();
        }
        assert_eq!((film.ui.is_live(id), log.borrow().as_slice()), (false, [true].as_slice()));
    }

    #[test]
    fn with_reduced_motion_each_step_is_there_at_once() {
        let ((mut film, slots), log) = (page(), Log::default());
        film.ui.set_reduced_motion(true);
        let id = open(&mut film, &slots, &log);
        key(&mut film.ui, "right");
        film.ui.prepare();
        assert!(same(lit(&film), around(&film, &slots[0])) && !film.ui.wants_frame());
        key(&mut film.ui, "escape");
        assert!(!film.ui.is_live(id));
    }

    #[test]
    fn a_part_that_is_gone_lights_nothing_and_another_window_has_it_elsewhere() {
        let ((mut film, slots), log) = (page(), Log::default());
        film.ui.remove(slots[0].get().unwrap());
        open(&mut film, &slots, &log);
        key(&mut film.ui, "right");
        film.rest();
        assert!(same(lit(&film), Rect::new(250., 200., 0., 0.)));
        film.ui.set_viewport(size(700., 600.), 1.);
        film.rest();
        assert!(same(lit(&film), Rect::new(350., 300., 0., 0.)));
    }

    #[test]
    fn no_steps_open_nothing() {
        let ((mut film, _), log) = (page(), Log::default());
        let mut ended = logging(&log);
        let none = Theme::light().open_tour(&mut film.ui, [], &TourOptions::default(), move |ui, done| ended(ui, done));
        assert_eq!((none, film.ui.overlays().len(), log.borrow().as_slice()), (None, 0, [true].as_slice()));
    }

    #[test]
    fn the_panel_goes_where_there_is_room() {
        let at = |x, y, w, h| beside(Some(Rect::new(x, y, w, h)), (300., 100.), (800., 600.));
        assert_eq!(at(300., 50., 200., 40.), (250., 90. + GAP), "under it");
        assert_eq!(at(300., 500., 200., 60.), (250., 400. - GAP), "over it");
        assert_eq!(at(0., 0., 200., 600.), (200. + GAP, 250.), "at its right");
        assert_eq!(at(600., 0., 200., 600.), (300. - GAP, 250.), "at its left");
        assert_eq!(at(0., 0., 800., 600.), (250., 500. - MARGIN), "over the lower part of it");
        assert_eq!(at(0., 50., 60., 40.).0, MARGIN);
        assert_eq!(at(0., 50., 150., 300.), (150. + GAP, 150.), "beside a list, though there is room under it");
        assert_eq!(at(650., 50., 150., 300.), (350. - GAP, 150.));
        assert_eq!(beside(None, (300., 100.), (800., 600.)), (250., 250.));
    }
}
