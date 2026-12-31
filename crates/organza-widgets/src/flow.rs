//! A menu of names in a row, as at the top of a site, with one panel that flows from name to name.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Anchor, AnchorAlign, Canvas, Color, El, FONT_SEMIBOLD, Handler, IconId, Key, Lasting, Local, NodeId, Overlay,
    Point, PointerButton, Rect, Role, Size, Slot, Transform, Ui, canvas, div, icon, point, size, text,
};

use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::glance::on_size;
use crate::outline::{focus_first, move_focus};
use crate::select::chevron;
use crate::tiles::toward;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The room between the names and the panel, and from the panel to the edges of the window.
const GAP: f32 = 10.;
const EDGE: f32 = 8.;
/// How long the pointer is on a name until its panel opens, until an open one goes there, and away from all of it until
/// it closes. The last is the time to get from the name to the panel.
const OPEN: Duration = Duration::from_millis(90);
const SWITCH: Duration = Duration::from_millis(50);
const CLOSE: Duration = Duration::from_millis(250);
/// How far the content comes from when the panel goes to another name.
const SLIDE: f32 = 64.;
/// How fast the panel flows, in radians a second, and how fast it comes and goes.
const QUICK: f32 = 19.;
const COMES: f32 = 22.;
/// How fast the content before makes room for the next one.
const GOES: f32 = 36.;
/// The mark that points from the panel to its name.
const TIP: (f32, f32) = (22., 9.);
/// The width of a link in a panel, and how many are in one column at most.
const WIDTH: f32 = 252.;
const COLUMN: usize = 4;
/// How long the chevron of a name takes to turn.
const TURN: Duration = Duration::from_millis(160);
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.93;

/// A name in a [`Theme::flow_menu`], and what it opens.
pub struct FlowItem {
    name: String,
    opens: Opens,
}

enum Opens {
    Panel(Box<dyn Fn() -> El>),
    Links(Vec<FlowLink>),
    Nothing(Callback<()>),
}

impl FlowItem {
    /// A name that opens a panel with what `content` makes, each time anew. The panel is as large as that is.
    pub fn new(name: impl Into<String>, content: impl Fn() -> El + 'static) -> FlowItem {
        FlowItem { name: name.into(), opens: Opens::Panel(Box::new(content)) }
    }

    /// A name that opens a panel with links, in two columns from five on where the window has the room. A press on one
    /// closes the panel.
    pub fn links(name: impl Into<String>, links: impl IntoIterator<Item = FlowLink>) -> FlowItem {
        FlowItem { name: name.into(), opens: Opens::Links(links.into_iter().collect()) }
    }

    /// A name that opens no panel, and calls `on_press` when it is pressed.
    pub fn link(name: impl Into<String>, mut on_press: impl FnMut(&mut Ui) + 'static) -> FlowItem {
        FlowItem { name: name.into(), opens: Opens::Nothing(Callback::new(move |ui, ()| on_press(ui))) }
    }
}

/// A link in a panel of a [`Theme::flow_menu`].
pub struct FlowLink {
    name: String,
    words: String,
    icon: Option<IconId>,
    on_press: Callback<()>,
}

impl FlowLink {
    /// A link with this name, which calls `on_press`.
    pub fn new(name: impl Into<String>, mut on_press: impl FnMut(&mut Ui) + 'static) -> FlowLink {
        let on_press = Callback::new(move |ui: &mut Ui, ()| on_press(ui));
        FlowLink { name: name.into(), words: String::new(), icon: None, on_press }
    }

    /// Says more about it, under its name.
    pub fn words(mut self, words: impl Into<String>) -> FlowLink {
        self.words = words.into();
        self
    }

    /// Puts an icon before it.
    pub fn icon(mut self, icon: IconId) -> FlowLink {
        self.icon = Some(icon);
        self
    }
}

/// The panel and the light behind a name, as they are drawn.
#[derive(Clone, Copy, Default)]
struct Look {
    /// The left edge of the panel, its size, and the middle of the tip, from the corner of the overlay on.
    x: Spring,
    w: Spring,
    h: Spring,
    tip: Spring,
    /// How much of the panel shows.
    seen: Spring,
    /// The light behind a name.
    light_x: Spring,
    light_w: Spring,
    light: Spring,
}

/// What a name has put on the panel.
struct Page {
    item: usize,
    sheet: Slot,
    body: Slot,
    links: Vec<Slot>,
    x: Cell<Spring>,
    seen: Cell<Spring>,
}

/// Who has opened the panel, and so what closes it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// It closes when the pointer goes away.
    Pointer,
    /// It closes when the focus goes away.
    Keyboard,
    /// A finger or the app. A press elsewhere closes it.
    Other,
}

struct Flow {
    theme: Given<Theme>,
    items: Given<Vec<FlowItem>>,
    open: Value<Option<usize>>,
    bar: Slot,
    /// The light behind a name. It has the timer and the clock of all that moves.
    light: Slot,
    names: Vec<[Slot; 2]>,
    overlay: Cell<Option<NodeId>>,
    panel: Slot,
    tip: Slot,
    pages: RefCell<Vec<Rc<Page>>>,
    look: Cell<Look>,
    /// Where the panel begins under the names or ends over them, and which of these it is.
    base: Cell<f32>,
    is_above: Cell<bool>,
    /// The size of the window that this place is for.
    view: Cell<Size>,
    /// The name under the pointer, and whether the pointer has come there and its panel is still to open.
    over: Cell<Option<usize>>,
    has_come: Cell<bool>,
    is_in_panel: Cell<bool>,
    /// Whether the last press began on the panel.
    is_grasped: Cell<bool>,
    /// Whether the focus shows on a name, and in the panel.
    has_focus: [Cell<bool>; 2],
    by: Cell<By>,
    /// Whether a press has opened the panel or kept it open, so that the next one closes it.
    was_pressed: Cell<bool>,
    /// The name that Tab goes to.
    current: Cell<usize>,
    moves: Moves,
    me: Weak<Self>,
}

impl Flow {
    fn has_panel(&self, item: usize) -> bool {
        self.items.get().get(item).is_some_and(|item| !matches!(item.opens, Opens::Nothing(_)))
    }

    fn shown(&self) -> Option<usize> {
        self.open.get().filter(|&item| self.has_panel(item))
    }

    fn is_live(&self, ui: &Ui) -> bool {
        self.overlay.get().is_some_and(|overlay| ui.is_live(overlay))
    }

    fn page(&self, item: usize) -> Option<Rc<Page>> {
        self.pages.borrow().iter().find(|page| page.item == item).cloned()
    }

    fn change(&self, f: impl FnOnce(&mut Look)) {
        let mut look = self.look.get();
        f(&mut look);
        self.look.set(look);
    }

    /// Opens the panel of a name, or closes the one that is open.
    fn turn_to(&self, ui: &mut Ui, item: Option<usize>, by: By) {
        if item.is_some() {
            self.hold(ui, by);
        } else {
            // A pointer that stays on a name does not open it again.
            self.has_come.set(false);
            self.light.get().into_iter().for_each(|light| ui.stop_timer(light));
        }
        if self.open.put(item) {
            self.show_open(ui);
        }
    }

    /// Says who holds the panel open from now on. One that came by itself under the pointer keeps no press from the page.
    fn hold(&self, ui: &mut Ui, by: By) {
        self.by.set(by);
        self.overlay.get().into_iter().for_each(|overlay| ui.let_press_through(overlay, by == By::Pointer));
    }

    /// Brings what shows in line with which panel is open.
    fn show_open(&self, ui: &mut Ui) {
        let item = self.shown();
        self.mark(ui);
        self.aim_light(ui);
        let last = self.pages.borrow().iter().find(|page| page.seen.get().aim > 0.).map(|page| page.item);
        // What has the focus on the page of a name takes no more keys once that is gone.
        let had_focus = item != last && ui.focused().is_some_and(|id| self.is_in_overlay(ui, id));
        if let Some(name) = item.or(last).filter(|_| had_focus) {
            self.go_to_name(ui, name);
        }
        let Some(item) = item else {
            self.was_pressed.set(false);
            self.is_in_panel.set(false);
            self.change(|look| look.seen.aim = 0.);
            // On its way out it takes no more presses.
            self.panel.get().into_iter().for_each(|panel| ui.set_disabled(panel, true));
            return self.start(ui);
        };
        if !self.is_live(ui) {
            self.open_overlay(ui);
        }
        self.panel.get().into_iter().for_each(|panel| ui.set_disabled(panel, false));
        let is_new = self.look.get().seen.now < 0.01;
        let last = last.unwrap_or(item);
        let side = if is_new || item == last { 0. } else { (item as f32 - last as f32).signum() * SLIDE };
        if self.page(item).is_none() {
            let page = Rc::new(self.make_page(item));
            page.x.set(Spring::from(side, 0.));
            page.seen.set(Spring::from(f32::from(is_new), 1.));
            let el = self.sheet(ui, &page);
            self.pages.borrow_mut().push(page);
            if let Some(panel) = self.panel.get() {
                ui.append(panel, el);
            }
        }
        for page in &*self.pages.borrow() {
            let (mut x, mut seen, is_this) = (page.x.get(), page.seen.get(), page.item == item);
            (x.aim, seen.aim) = if is_this { (0., 1.) } else { (-side, 0.) };
            page.x.set(x);
            page.seen.set(seen);
            page.sheet.get().into_iter().for_each(|sheet| ui.set_disabled(sheet, !is_this));
        }
        self.change(|look| look.seen.aim = 1.);
        ui.layout();
        self.place(ui, is_new);
    }

    /// Finds the place of the panel for what is on it.
    fn place(&self, ui: &mut Ui, at_once: bool) {
        let Some((item, page)) = self.shown().and_then(|item| Some((item, self.page(item)?))) else { return };
        let bounds = |ui: &Ui, slot: &Slot| slot.get().and_then(|id| ui.drawn_bounds(id));
        let origin = self.overlay.get().and_then(|overlay| ui.drawn_bounds(overlay));
        let (Some(bar), Some(name), Some(origin)) = (bounds(ui, &self.bar), bounds(ui, &self.names[item][0]), origin)
        else {
            return;
        };
        let (Some(body), view) = (page.body.get(), ui.viewport()) else { return };
        self.view.set(view);
        // As high as it likes to be, at first, and then as high as there is room.
        ui.set_style(body, |s| s.max_size.height = LengthPercentageAuto::Auto);
        ui.layout();
        // The edge of the panel is around it.
        let Some(size) = ui.layout_size(body).map(|body| size(body.w + 2., body.h + 2.)) else { return };
        let (under, over) = (view.h - bar.bottom() - GAP - EDGE, bar.y - GAP - EDGE);
        let is_above = size.h > under && over > under;
        let room = if is_above { over } else { under }.max(40.);
        if size.h > room {
            ui.set_style(body, |s| s.max_size.height = LengthPercentageAuto::Length(room - 2.));
        }
        self.is_above.set(is_above);
        self.base.set(if is_above { bar.y - GAP } else { bar.bottom() + GAP } - origin.y);
        let middle = name.x + name.w / 2.;
        let x = (middle - size.w / 2.).min(view.w - EDGE - size.w).max(EDGE);
        self.change(|look| {
            (look.x.aim, look.w.aim, look.h.aim) = (x - origin.x, size.w, size.h.min(room));
            look.tip.aim = middle.clamp(x + TIP.0, (x + size.w - TIP.0).max(x + TIP.0)) - origin.x;
            if at_once {
                [&mut look.x, &mut look.w, &mut look.h, &mut look.tip].into_iter().for_each(Spring::jump);
            }
        });
        self.start(ui);
    }

    /// Has the light go behind the name under the pointer, or that of the open panel.
    fn aim_light(&self, ui: &mut Ui) {
        let name = self.over.get().or(self.shown()).and_then(|item| self.names.get(item)?[0].get());
        let place =
            name.and_then(|name| ui.drawn_bounds(name)).zip(self.bar.get().and_then(|bar| ui.drawn_bounds(bar)));
        self.change(|look| {
            look.light.aim = f32::from(place.is_some());
            if let Some((name, bar)) = place {
                (look.light_x.aim, look.light_w.aim) = (name.x - bar.x, name.w);
                if look.light.now < 0.01 {
                    look.light_x.jump();
                    look.light_w.jump();
                }
            }
        });
        self.start(ui);
    }

    fn start(&self, ui: &mut Ui) {
        let (Some(light), Some(me)) = (self.light.get(), self.me.upgrade()) else { return };
        run(ui, light, &self.moves, move |ui, _, secs| {
            let mut look = me.look.get();
            let Look { x, w, h, tip, seen, light_x, light_w, light } = &mut look;
            let mut rests = true;
            let mut go = |spring: &mut Spring, quick: f32, calm: f32, near: f32| {
                match secs {
                    Some(secs) => spring.step(secs, quick, calm),
                    None => spring.jump(),
                }
                rests &= spring.rests(near);
            };
            [x, w, h, tip, light_x, light_w].into_iter().for_each(|spring| go(spring, QUICK, 0.9, 0.1));
            [seen, light].into_iter().for_each(|spring| go(spring, COMES, 1., 0.004));
            for page in &*me.pages.borrow() {
                let (mut x, mut seen) = (page.x.get(), page.seen.get());
                go(&mut x, QUICK, 1., 0.1);
                let quick = if seen.aim > 0. { COMES } else { GOES };
                go(&mut seen, quick, 1., 0.004);
                page.x.set(x);
                page.seen.set(seen);
            }
            me.look.set(look);
            me.draw(ui);
            if look.seen == Spring::at(0.) {
                me.close_now(ui);
            }
            !rests
        });
    }

    fn draw(&self, ui: &mut Ui) {
        let look = self.look.get();
        if let Some(light) = self.light.get() {
            let seen = look.light.now.clamp(0., 1.);
            let (x, w) = if seen > 0. { (look.light_x.now, look.light_w.now.max(0.)) } else { (0., 0.) };
            ui.set_style(light, |s| s.size.width = Dimension::Length(half(w)));
            ui.set_paint(light, |p| {
                p.opacity = seen;
                p.transform.translate = point(x, 0.);
            });
        }
        let (Some(panel), Some(tip)) = (self.panel.get(), self.tip.get()) else { return };
        let (w, h, seen) = (half(look.w.now.max(0.)), half(look.h.now.max(0.)), look.seen.now.clamp(0., 1.));
        ui.set_style(panel, |s| (s.size.width, s.size.height) = (Dimension::Length(w), Dimension::Length(h)));
        let is_above = self.is_above.get();
        let comes = if is_above { 6. } else { -6. } * (1. - seen);
        let top = self.base.get() - if is_above { h } else { 0. } + comes;
        ui.set_paint(panel, |p| {
            p.opacity = seen;
            p.transform.translate = point(look.x.now, top);
        });
        ui.set_paint(tip, |p| {
            p.opacity = seen;
            // Its last pixel lies over the edge of the panel.
            let y = if is_above { top + h - 1. } else { top + 1. - TIP.1 };
            let rotate = if is_above { 180. } else { 0. };
            p.transform = Transform { translate: point(look.tip.now - TIP.0 / 2., y), rotate, ..Transform::default() };
        });
        let mut pages = self.pages.borrow_mut();
        pages.retain(|page| {
            let Some(sheet) = page.sheet.get() else { return false };
            let is_gone = page.seen.get() == Spring::at(0.);
            if is_gone {
                ui.remove(sheet);
            } else {
                ui.set_paint(sheet, |p| {
                    p.opacity = page.seen.get().now.clamp(0., 1.);
                    p.transform.translate = point(page.x.get().now, 0.);
                });
            }
            !is_gone
        });
    }

    /// Takes the panel away without a move.
    fn close_now(&self, ui: &mut Ui) {
        self.pages.borrow_mut().clear();
        // Nobody hears that these end with a panel that is gone.
        [&self.is_in_panel, &self.is_grasped, &self.has_focus[1]].into_iter().for_each(|is_so| is_so.set(false));
        self.change(|look| look.seen = Spring::at(0.));
        self.overlay.take().into_iter().for_each(|overlay| ui.close_overlay(overlay));
    }

    /// Says to screen readers which name is open, and turns its chevron.
    fn mark(&self, ui: &mut Ui) {
        let shown = self.shown();
        for (i, [name, turns]) in self.names.iter().enumerate() {
            let is_open = shown == Some(i);
            if let Some(turns) = turns.get() {
                ui.set_paint(turns, |p| p.transform.rotate = if is_open { 180. } else { 0. });
            }
            if let Some(name) = name.get() {
                let expanded = self.has_panel(i).then_some(is_open);
                ui.set_access(name, |a| a.expanded = expanded);
                ui.set_tab_index(name, if i == self.current.get() { 0 } else { -1 });
            }
        }
    }

    /// The pointer came to a name or left it.
    fn hover(&self, ui: &mut Ui, item: usize, on: bool) {
        // A finger rests on nothing, but the mouse has left the name once there is one.
        if on && ui.pointer_is_finger() {
            return;
        }
        if on {
            self.over.set(Some(item));
            self.has_come.set(true);
            self.wait(ui, if self.shown().is_some() { SWITCH } else { OPEN });
        } else if self.over.get() == Some(item) {
            self.over.set(None);
            self.wait(ui, CLOSE);
        }
        self.aim_light(ui);
    }

    /// Opens or closes after a while what is to be open then.
    fn wait(&self, ui: &mut Ui, wait: Duration) {
        let me = self.me.clone();
        if let Some(light) = self.light.get() {
            ui.after(light, wait, move |ui, _| me.upgrade().into_iter().for_each(|me| me.settle(ui)));
        }
    }

    fn settle(&self, ui: &mut Ui) {
        if self.is_grasped.get() && ui.is_button_down() {
            // The hand holds something on the panel, such as the knob of a slider, wherever it is now. Nobody says when
            // it lets go.
            return self.wait(ui, CLOSE);
        }
        let over = self.over.get();
        if let Some(item) = over.filter(|_| self.has_come.take()) {
            let item = Some(item).filter(|&item| self.has_panel(item));
            if item != self.shown() {
                self.was_pressed.set(false);
                self.turn_to(ui, item, By::Pointer);
            }
            return;
        }
        let [on_names, on_panel] = [0, 1].map(|i| self.has_focus[i].get());
        let is_held = match self.by.get() {
            By::Pointer => over.is_some() || self.is_in_panel.get() || on_panel,
            By::Keyboard => self.is_in_panel.get() || on_panel || on_names,
            By::Other => true,
        };
        if is_held || self.shown().is_none() {
            return;
        }
        if self.has_opened_more(ui) {
            // Nobody says when that closes.
            return self.wait(ui, CLOSE);
        }
        self.turn_to(ui, None, By::Pointer);
    }

    /// Whether something is open that was opened from the panel, such as the list of a select.
    fn has_opened_more(&self, ui: &Ui) -> bool {
        ui.overlays().into_iter().any(|mut overlay| {
            while let Some(owner) = ui.overlay_owner(overlay) {
                overlay = root_of(ui, owner);
                if self.overlay.get() == Some(overlay) {
                    return true;
                }
            }
            false
        })
    }

    /// A name is pressed, or Enter on it.
    fn press(&self, ui: &mut Ui, item: usize) {
        self.current.set(item);
        self.mark(ui);
        let items = self.items.get();
        let Some(FlowItem { opens, .. }) = items.get(item) else { return };
        if let Opens::Nothing(on_press) = opens {
            self.turn_to(ui, None, By::Other);
            on_press.call(ui, ());
            return;
        }
        let was_open = self.shown() == Some(item);
        if ui.used_keyboard() {
            self.turn_to(ui, Some(item), By::Keyboard);
            let goes_in = self.page(item).and_then(|page| page.body.get()).is_some_and(|body| focus_first(ui, body));
            if was_open && !goes_in {
                self.turn_to(ui, None, By::Keyboard);
            }
            return;
        }
        // The first press on a name that the pointer has opened keeps it open.
        if was_open && self.was_pressed.replace(true) {
            return self.turn_to(ui, None, By::Pointer);
        }
        let by = if ui.pointer_is_finger() { By::Other } else { By::Pointer };
        self.turn_to(ui, Some(item), by);
        self.was_pressed.set(true);
    }

    /// Closes the panel, and gives the focus in it back to its name.
    fn escape(&self, ui: &mut Ui) -> bool {
        let is_open = self.shown().is_some();
        if is_open {
            self.turn_to(ui, None, By::Keyboard);
        }
        is_open
    }

    fn is_in_overlay(&self, ui: &Ui, id: NodeId) -> bool {
        self.overlay.get() == Some(root_of(ui, id))
    }

    fn go_to_name(&self, ui: &mut Ui, item: usize) {
        self.current.set(item);
        self.mark(ui);
        self.names[item][0].get().into_iter().for_each(|name| move_focus(ui, name));
    }

    /// A key on the names.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        let (at, last) = (self.current.get(), self.names.len().saturating_sub(1));
        let to = match key.name.as_str() {
            "left" => at.saturating_sub(1),
            "right" => (at + 1).min(last),
            "home" => 0,
            "end" => last,
            "down" if self.has_panel(at) => {
                self.turn_to(ui, Some(at), By::Keyboard);
                if let Some(body) = self.page(at).and_then(|page| page.body.get()) {
                    focus_first(ui, body);
                }
                return true;
            }
            "escape" => return self.escape(ui),
            _ => return false,
        };
        self.go_to_name(ui, to);
        if self.shown().is_some() {
            self.turn_to(ui, Some(to).filter(|&to| self.has_panel(to)), By::Keyboard);
        }
        true
    }

    /// A key in the panel. The arrow keys go from link to link, and up from the first ones to the name.
    fn panel_key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        if key.name == "escape" {
            return self.escape(ui);
        }
        let Some((item, page)) = self.shown().and_then(|item| Some((item, self.page(item)?))) else { return false };
        let links: Vec<NodeId> = page.links.iter().filter_map(Slot::get).collect();
        let Some(at) = links.iter().position(|&link| Some(link) == ui.focused()) else { return false };
        let boxes: Vec<Rect> = links.iter().filter_map(|&link| ui.drawn_bounds(link)).collect();
        let to = match key.name.as_str() {
            "home" => Some(0),
            "end" => Some(links.len() - 1),
            name @ ("left" | "right" | "up" | "down") if boxes.len() == links.len() => toward(&boxes, at, name),
            _ => return false,
        };
        match to {
            Some(to) => ui.focus_visible(links[to]),
            None if key.name == "up" => self.go_to_name(ui, item),
            None => {}
        }
        true
    }

    /// A press beside the panel, Escape without the focus here, or another size of the window.
    fn dismiss(&self, ui: &mut Ui) {
        if ui.viewport() != self.view.get() {
            // It was made for the size before, and goes at once.
            self.turn_to(ui, None, By::Other);
            return self.close_now(ui);
        }
        let at = ui.pointer().filter(|_| !ui.used_keyboard());
        let is_on = |ui: &Ui, p: Point, [name, _]: &[Slot; 2]| {
            name.get().and_then(|name| ui.drawn_bounds(name)).is_some_and(|b| b.contains(p))
        };
        match at.and_then(|p| self.names.iter().position(|name| is_on(ui, p, name))) {
            // The name hears of it by itself.
            Some(_) if self.by.get() == By::Pointer => {}
            // A press on another name goes there. One of another button is a press elsewhere.
            Some(item) if ui.is_button_down() => self.press(ui, item),
            _ => self.turn_to(ui, None, By::Other),
        }
    }

    fn open_overlay(&self, ui: &mut Ui) {
        let (Some(bar), Some(me)) = (self.bar.get(), self.me.upgrade()) else { return };
        self.close_now(ui);
        let theme = self.theme.get();
        let (keys, hovered, focused, dismissed) = (me.clone(), me.clone(), me.clone(), me.clone());
        let grasped = me;
        let panel = div()
            .slot(&self.panel)
            .role(Role::Group)
            .absolute()
            .left(0.)
            .top(0.)
            .overflow_hidden()
            .bg(theme.surface)
            .border(1.)
            .border_color(theme.border)
            .rounded(theme.radius + 6.)
            .shadow(Color::BLACK.opacity(0.18), point(0., 10.), 30., -4.)
            .text_size(theme.text_size)
            .text_color(theme.text)
            .on_hover(move |ui, _, on| {
                hovered.is_in_panel.set(on && !ui.pointer_is_finger());
                if on && ui.pointer_is_finger() {
                    hovered.hold(ui, By::Other);
                }
                if !on {
                    hovered.wait(ui, CLOSE);
                }
            })
            .on_focus_visible(move |ui, _, on| {
                focused.has_focus[1].set(on);
                focused.wait(ui, CLOSE);
            })
            .on_key(move |ui, _, key| keys.panel_key(ui, key))
            .on_any_press(move |_, _, press| grasped.is_grasped.set(press.button == PointerButton::Primary))
            // A press on the panel is not one on the page.
            .on_click(|_, _| {});
        let (fill, edge) = (theme.surface, theme.border);
        let tip = canvas(move |c: &mut Canvas| paint_tip(c, fill, edge));
        let tip = tip.slot(&self.tip).access_hidden().ignore_pointer().absolute().left(0.).top(0.).w(TIP.0).h(TIP.1);
        // It has no size, so nothing of the page is under it but what the panel covers.
        let root = div().child(panel).child(tip);
        let on_dismiss: Option<Handler> = Some(Box::new(move |ui: &mut Ui, _| dismissed.dismiss(ui)));
        let anchor = Anchor { node: bar, gap: 0., align: AnchorAlign::Start, match_width: false };
        let overlay = Overlay { owner: Some(bar), anchor: Some(anchor), on_dismiss, ..Default::default() };
        let overlay = ui.open_overlay(root, overlay);
        ui.dismiss_on_resize(overlay);
        self.overlay.set(Some(overlay));
        self.hold(ui, self.by.get());
    }

    fn make_page(&self, item: usize) -> Page {
        let count = links_of(&self.items.get(), item).len();
        Page {
            item,
            sheet: Slot::default(),
            body: Slot::default(),
            links: (0..count).map(|_| Slot::default()).collect(),
            x: Cell::default(),
            seen: Cell::default(),
        }
    }

    /// What a name puts on the panel. It lies on a sheet as wide as the window, so that its lines do not break anew while
    /// the panel changes its size.
    fn sheet(&self, ui: &Ui, page: &Page) -> El {
        let (theme, items) = (self.theme.get(), self.items.get());
        let FlowItem { name, opens } = &items[page.item];
        let wide = (ui.viewport().w - 2. * EDGE - 2.).max(0.);
        let content = match opens {
            Opens::Panel(content) => div().p(16.).child(content()),
            Opens::Links(_) => self.links(&theme, page, &items, wide),
            Opens::Nothing(_) => div(),
        };
        let me = self.me.clone();
        let body = div()
            .slot(&page.body)
            .role(Role::Group)
            .access_label(&**name)
            .relative()
            .flex_shrink_0()
            .max_w(wide)
            .overflow_y_scroll()
            .child(content)
            .child(on_size(move |ui, _| me.upgrade().into_iter().for_each(|me| me.fit(ui))));
        div().slot(&page.sheet).absolute().left(0.).top(0.).w(wide).flex_row().items_start().child(body)
    }

    /// The content has another size than the panel goes to.
    fn fit(&self, ui: &mut Ui) {
        let size = self.shown().and_then(|item| self.page(item)?.body.get()).and_then(|body| ui.layout_size(body));
        let look = self.look.get();
        if size.is_some_and(|size| (size.w + 2. - look.w.aim).abs() > 0.6 || (size.h + 2. - look.h.aim).abs() > 0.6) {
            self.place(ui, false);
        }
    }

    /// The links of a name, in one column where the panel can not be `wide` enough for two.
    fn links(&self, theme: &Theme, page: &Page, items: &Rc<Vec<FlowItem>>, wide: f32) -> El {
        const AROUND: f32 = 8.;
        const BETWEEN: f32 = 4.;
        let links = links_of(items, page.item);
        let has_two = links.len() > COLUMN && 2. * (WIDTH + AROUND) + BETWEEN <= wide;
        let columns = if has_two { 2 } else { 1 };
        let rows = links.len().div_ceil(columns).max(1);
        let clear = Color::TRANSPARENT;
        let link = |i: usize| {
            let (me, item, shown, link) = (self.me.clone(), page.item, items.clone(), &links[i]);
            // What it is known by after a redraw: its name, and which one of that name it is.
            let nth = links[..i].iter().filter(|other| other.name == link.name).count();
            let known = link.name.clone();
            let sign = link.icon.map(|id| {
                let sign = icon(id).w(18.).h(18.).text_color(theme.text);
                let edge =
                    div().flex_shrink_0().w(36.).h(36.).rounded(theme.radius).border(1.).border_color(theme.border);
                edge.flex_row().items_center().justify_center().bg(theme.background).child(sign)
            });
            let name = text(&*link.name).font_weight(FONT_SEMIBOLD);
            let words = (!link.words.is_empty())
                .then(|| text(&*link.words).text_size(theme.text_size * SMALL).text_color(theme.muted));
            let words = div().flex_1().min_w_0().flex_col().gap(1.).child(name).children(words);
            theme
                .pressable(clear, theme.hover, theme.pressed, clear)
                .slot(&page.links[i])
                .role(Role::Link)
                .access_label(&*link.name)
                .when(!link.words.is_empty(), |el| el.access_help(&*link.words))
                .w(WIDTH.min(wide - 2. * AROUND).max(0.))
                .items_start()
                .gap(12.)
                .p(10.)
                .on_click(move |ui, _| {
                    let Some(me) = me.upgrade() else { return };
                    me.escape(ui);
                    // An open panel shows the links that there were. One without a new link of its name, as when that
                    // has a number in it, still does what it did.
                    let now = me.items.get();
                    let link = links_of(&now, item).iter().filter(|link| link.name == known).nth(nth);
                    link.unwrap_or(&links_of(&shown, item)[i]).on_press.call(ui, ());
                })
                .children(sign)
                .child(words)
        };
        let column = |column: usize| {
            let links = (column * rows..((column + 1) * rows).min(links.len())).map(link);
            div().flex_col().gap(2.).children(links.collect::<Vec<_>>())
        };
        div().p(AROUND).flex_row().items_start().gap(BETWEEN).children((0..columns).map(column).collect::<Vec<_>>())
    }
}

/// The links that a name opens.
fn links_of(items: &[FlowItem], item: usize) -> &[FlowLink] {
    match items.get(item) {
        Some(FlowItem { opens: Opens::Links(links), .. }) => links,
        _ => &[],
    }
}

/// The page or the overlay that a node is in.
fn root_of(ui: &Ui, mut id: NodeId) -> NodeId {
    while let Some(parent) = ui.parent(id) {
        id = parent;
    }
    id
}

/// A small roof that joins the panel to its name.
fn paint_tip(c: &mut Canvas, fill: Color, edge: Color) {
    let (w, h) = (c.size.w, c.size.h);
    c.triangle(point(2., h), point(w / 2., 1.), point(w - 2., h), fill);
    c.polyline(&[point(2., h - 0.5), point(w / 2., 1.), point(w - 2., h - 0.5)], 1., edge);
}

fn half(length: f32) -> f32 {
    (length * 2.).round() / 2.
}

impl Lasting for Flow {
    fn fits(&self, next: &Self) -> bool {
        self.names.len() == next.names.len() && self.open.fits(&next.open)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        // An open panel stays as it is. The next one is made anew.
        self.theme.take(&next.theme);
        self.items.take(&next.items);
        self.open.go_on(ui, self, &next.open, false);
        if self.shown().is_none() && self.look.get().seen.aim > 0. {
            self.show_open(ui);
        }
        self.mark(ui);
        self.draw(ui);
    }

    fn leave(&self, ui: &mut Ui) {
        self.close_now(ui);
    }
}

impl Show<Option<usize>> for Flow {
    fn show(&self, ui: &mut Ui, _: Option<usize>) {
        self.hold(ui, By::Other);
        self.show_open(ui);
    }
}

impl Theme {
    /// Names in a row, as at the top of a site, that open a panel each: when the pointer comes to one, or by a press. It is
    /// one panel for all of them. When the pointer goes on to another name, the panel flows there, takes the size of what
    /// belongs to that, and its content slides along. A light behind the names goes with the pointer. The panel closes when
    /// the pointer leaves both, by a press elsewhere, by Escape, and when the window gets another size. A list that is
    /// opened from the panel, such as that of a select, belongs to it. The panel opens over the names where there is no
    /// room under them, and is never wider than the window.
    ///
    /// The names are one stop of Tab. The left and right arrow keys go from one to another, Enter and the down arrow key
    /// open the panel and go into it, and Escape goes back. `open` says which name is open, `None` at first; give it a
    /// [`Value`] to close the panel from what is in it, such as a button: the focus goes back to the name then too. A
    /// redraw changes nothing in an open panel. Give the menu an `access_label`, such as "Main".
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{FlowItem, FlowLink, Theme};
    ///
    /// let menu = Theme::light().flow_menu(
    ///     [
    ///         FlowItem::links(
    ///             "Products",
    ///             [
    ///                 FlowLink::new("Boards", |_| {}).words("Plan the week with cards"),
    ///                 FlowLink::new("Notes", |_| {}).words("Write it down together"),
    ///             ],
    ///         ),
    ///         FlowItem::new("Help", || text("Write to us: help@example.com")),
    ///         FlowItem::link("Prices", |_| println!("to the prices")),
    ///     ],
    ///     None,
    /// );
    /// # let _ = menu;
    /// ```
    pub fn flow_menu(&self, items: impl IntoIterator<Item = FlowItem>, open: impl Into<Value<Option<usize>>>) -> El {
        let (items, open): (Vec<FlowItem>, _) = (items.into_iter().collect(), open.into());
        let count = items.len();
        let flow = Rc::new_cyclic(|me| Flow {
            theme: Given::new(self.clone()),
            items: Given::new(items),
            open: open.clone(),
            bar: Slot::default(),
            light: Slot::default(),
            names: (0..count).map(|_| Default::default()).collect(),
            overlay: Cell::new(None),
            panel: Slot::default(),
            tip: Slot::default(),
            pages: RefCell::default(),
            look: Cell::default(),
            base: Cell::new(0.),
            is_above: Cell::new(false),
            view: Cell::default(),
            over: Cell::new(None),
            has_come: Cell::new(false),
            is_in_panel: Cell::new(false),
            is_grasped: Cell::new(false),
            has_focus: Default::default(),
            by: Cell::new(By::Other),
            was_pressed: Cell::new(false),
            current: Cell::new(0),
            moves: Moves::default(),
            me: me.clone(),
        });
        open.shown_by(&flow);
        let shared = Local::of(&flow);
        let items = flow.items.get();
        let clear = Color::TRANSPARENT;
        let names = items.iter().zip(&flow.names).enumerate().map(|(i, (item, [name, turns]))| {
            let (hovered, pressed, has_panel) = (shared.clone(), shared.clone(), flow.has_panel(i));
            let ink = self.muted;
            let turns = has_panel.then(|| {
                let turns = canvas(move |c: &mut Canvas| chevron(c, ink)).slot(turns).w(9.).h(6.);
                turns.access_hidden().transition(TURN)
            });
            self.pressable(clear, clear, self.pressed, clear)
                .slot(name)
                .role(if has_panel { Role::PopUpButton } else { Role::Link })
                .access_label(&*item.name)
                .when(has_panel, |el| el.access_expanded(false))
                .tab_index(if i == 0 { 0 } else { -1 })
                .px(12.)
                .py(7.)
                .gap(6.)
                .on_hover(move |ui, _, on| hovered.get().hover(ui, i, on))
                .on_click(move |ui, _| pressed.get().press(ui, i))
                .child(text(&*item.name).whitespace_nowrap().access_hidden())
                .children(turns)
        });
        let light = div()
            .slot(&flow.light)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .left(0.)
            .top(0.)
            .bottom(0.)
            .w(0.)
            .rounded(self.radius)
            .bg(self.hover)
            .opacity(0.);
        let (keys, focused, sized) = (shared.clone(), shared.clone(), shared.clone());
        div()
            .local(&shared)
            .slot(&flow.bar)
            .role(Role::Group)
            .relative()
            .flex_row()
            .items_center()
            .gap(2.)
            .text_size(self.text_size)
            .text_color(self.text)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, on| {
                let flow = focused.get();
                flow.has_focus[0].set(on);
                if !on {
                    flow.wait(ui, CLOSE);
                }
            })
            .child(light)
            .children(names.collect::<Vec<_>>())
            .child(on_size(move |ui, _| {
                let flow = sized.get();
                if flow.shown().is_some() && !flow.is_live(ui) {
                    flow.show_open(ui);
                } else {
                    flow.place(ui, false);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use organza::View;

    use super::*;
    use crate::test_support::*;

    /// Two names with links, one with a button, and one without a panel. `log` hears of what is pressed.
    fn items(theme: &Theme, log: &Log<String>) -> Vec<FlowItem> {
        let says = |name: &str| {
            let (log, name) = (log.clone(), name.to_string());
            move |_: &mut Ui| log.borrow_mut().push(name.clone())
        };
        let link = |name: &str| FlowLink::new(name, says(name)).words("What it is for");
        let (button, theme) = (log.clone(), theme.clone());
        let news = move || {
            let log = button.clone();
            div().w(120.).h(60.).child(theme.button("Read").on_click(move |_, _| log.borrow_mut().push("Read".into())))
        };
        vec![
            FlowItem::links("Products", ["Boards", "Notes", "Files", "Status", "Plans"].map(link)),
            FlowItem::links("Company", [link("Jobs")]),
            FlowItem::new("News", news),
            FlowItem::link("Prices", says("Prices")),
        ]
    }

    type Parts = (Film, Value<Option<usize>>, Log<String>);

    /// The menu at the top of a page of 700 by 400 px, or near its bottom.
    fn film_at(top: f32) -> Parts {
        film_of(top, 700., items)
    }

    /// A menu of other names on a page that is `wide`, in which all else is a button.
    fn film_of(top: f32, wide: f32, items: impl Fn(&Theme, &Log<String>) -> Vec<FlowItem>) -> Parts {
        film_with(Value::new(None), top, wide, items)
    }

    fn film_with(
        open: Value<Option<usize>>,
        top: f32,
        wide: f32,
        items: impl Fn(&Theme, &Log<String>) -> Vec<FlowItem>,
    ) -> Parts {
        let (theme, log) = (Theme::light(), Log::default());
        let menu = theme.flow_menu(items(&theme, &log), &open).access_label("Main");
        let pressed = log.clone();
        let page = div().w(wide).h(400.).p(20.).pt(top).flex_col().items_start().child(menu);
        let mut film = Film::of(page.on_click(move |_, _| pressed.borrow_mut().push("Page".into())));
        film.ui.set_viewport(organza::size(wide, 400.), 1.);
        film.rest();
        (film, open, log)
    }

    fn film() -> Parts {
        film_at(20.)
    }

    /// Two names whose panels have a button for the next panel and one that closes them, and one without a panel.
    fn film_that_turns() -> Parts {
        let open = Value::new(None);
        let turned = open.clone();
        film_with(open, 20., 700., move |theme, log| {
            let panel = |name: &str| {
                let (theme, open) = (theme.clone(), turned.clone());
                FlowItem::new(name, move || {
                    let button = |name: &str, to: Option<usize>| {
                        let open = open.clone();
                        theme.button(name).access_label(name).on_click(move |ui, _| open.set(ui, to))
                    };
                    div().w(160.).flex_col().children([button("Next", Some(1)), button("Close", None)])
                })
            };
            let log = log.clone();
            vec![panel("One"), panel("Two"), FlowItem::link("Go", move |_| log.borrow_mut().push("Go".into()))]
        })
    }

    fn find(ui: &Ui, name: &str) -> Option<NodeId> {
        ui.access_tree().into_iter().find(|n| n.label == name && n.role != Role::Group).map(|n| n.id)
    }

    fn on(film: &Film, name: &str) -> Point {
        film.ui.drawn_bounds(find(&film.ui, name).expect(name)).unwrap().center()
    }

    fn point_to(film: &mut Film, name: &str) {
        let at = on(film, name);
        move_to(&mut film.ui, at);
    }

    /// The panel, as it is drawn.
    fn panel(ui: &Ui) -> Option<Rect> {
        ui.overlays().first().and_then(|&overlay| ui.drawn_bounds(child(ui, overlay, 0)))
    }

    const AWAY: Point = Point { x: 650., y: 380. };

    #[test]
    fn it_opens_under_the_name_and_not_for_a_pointer_that_passes() {
        let (mut film, open, _) = film();
        point_to(&mut film, "Company");
        film.go(0.04);
        move_to(&mut film.ui, AWAY);
        film.go(0.5);
        assert_eq!((open.get(), panel(&film.ui)), (None, None));
        point_to(&mut film, "Company");
        film.go(0.3);
        film.rest();
        let (panel, name) =
            (panel(&film.ui).unwrap(), film.ui.drawn_bounds(find(&film.ui, "Company").unwrap()).unwrap());
        assert_eq!(open.get(), Some(1));
        assert!((panel.y - name.bottom() - GAP).abs() < 1., "{panel:?} {name:?}");
        assert!((panel.center().x - name.center().x).abs() < 1.);
        assert!((panel.w - (WIDTH + 18.)).abs() < 1., "{panel:?}");
    }

    #[test]
    fn one_panel_flows_from_name_to_name_and_leaves_nothing_behind() {
        let (mut film, open, _) = film();
        point_to(&mut film, "Company");
        film.go(0.5);
        let from = panel(&film.ui).unwrap();
        let overlay = film.ui.overlays()[0];
        point_to(&mut film, "News");
        film.go(0.1);
        let between = panel(&film.ui).unwrap();
        film.rest();
        let to = panel(&film.ui).unwrap();
        assert_eq!((open.get(), film.ui.overlays()), (Some(2), vec![overlay]));
        assert!(from.w > between.w && between.w > to.w, "{from:?} {between:?} {to:?}");
        assert!(from.x < between.x && between.x < to.x, "{from:?} {between:?} {to:?}");
        assert!((to.w - (120. + 32. + 2.)).abs() < 1. && (to.h - (60. + 32. + 2.)).abs() < 1., "{to:?}");
        assert_eq!(film.ui.children(child(&film.ui, overlay, 0)).len(), 1, "the content before it is gone");
        // To and back again before the first has gone.
        point_to(&mut film, "Company");
        film.go(0.08);
        point_to(&mut film, "News");
        film.rest();
        assert_eq!(film.ui.children(child(&film.ui, overlay, 0)).len(), 1);
        let read = on(&film, "Read");
        assert!(panel(&film.ui).unwrap().contains(read));
    }

    #[test]
    fn it_stays_while_the_pointer_is_in_the_panel_and_closes_when_it_leaves() {
        let (mut film, open, log) = film();
        point_to(&mut film, "News");
        film.go(0.5);
        let read = on(&film, "Read");
        move_to(&mut film.ui, read);
        film.go(1.);
        click(&mut film.ui, read);
        assert_eq!((open.get(), &*log.borrow()), (Some(2), &vec!["Read".to_string()]));
        move_to(&mut film.ui, AWAY);
        film.go(0.1);
        assert_eq!(open.get(), Some(2), "there is time to come back");
        film.go(0.6);
        assert_eq!((open.get(), film.ui.overlays().len()), (None, 0));
        assert_eq!((film.ui.wants_frame(), film.ui.next_wake()), (false, None));
    }

    #[test]
    fn a_link_closes_the_panel_and_a_name_without_one_too() {
        let (mut film, open, log) = film();
        point_to(&mut film, "Products");
        film.go(0.5);
        let plans = on(&film, "Plans");
        assert!(plans.x > on(&film, "Boards").x + 200., "from five on there are two columns");
        move_to(&mut film.ui, plans);
        click(&mut film.ui, plans);
        assert_eq!((open.get(), &*log.borrow()), (None, &vec!["Plans".to_string()]));
        film.rest();
        point_to(&mut film, "Products");
        film.go(0.5);
        let prices = on(&film, "Prices");
        move_to(&mut film.ui, prices);
        click(&mut film.ui, prices);
        assert_eq!((open.get(), log.borrow().len()), (None, 2));
        film.rest();
        assert!(film.ui.overlays().is_empty());
    }

    #[test]
    fn the_first_press_keeps_the_panel_and_the_second_closes_it() {
        let (mut film, open, _) = film();
        let at = on(&film, "Company");
        move_to(&mut film.ui, at);
        film.go(0.3);
        click(&mut film.ui, at);
        assert_eq!(open.get(), Some(1));
        click(&mut film.ui, at);
        film.go(1.);
        assert_eq!(open.get(), None, "and it stays closed while the pointer is there");
        click(&mut film.ui, at);
        assert_eq!(open.get(), Some(1), "a press opens it at once");
    }

    #[test]
    fn a_finger_opens_it_by_a_press_and_closes_it_by_one_elsewhere() {
        let (mut film, open, log) = film();
        film.ui.set_pointer_is_finger(true);
        let (company, news) = (on(&film, "Company"), on(&film, "News"));
        click(&mut film.ui, company);
        film.go(2.);
        assert_eq!(open.get(), Some(1));
        click(&mut film.ui, news);
        film.go(1.);
        assert_eq!(open.get(), Some(2), "a press on another name goes there");
        click(&mut film.ui, AWAY);
        film.rest();
        assert_eq!((open.get(), film.ui.overlays().len(), log.borrow().len()), (None, 0, 0));
    }

    #[test]
    fn a_finger_closes_a_panel_that_the_mouse_has_opened() {
        let (mut film, open, _) = film();
        for goes_on in [false, true] {
            film.ui.set_pointer_is_finger(false);
            point_to(&mut film, "Company");
            film.go(0.5);
            assert_eq!(open.get(), Some(1));
            film.ui.set_pointer_is_finger(true);
            if goes_on {
                let news = on(&film, "News");
                click(&mut film.ui, news);
                film.go(1.);
                assert_eq!(open.get(), Some(2), "the finger holds it now, and rests nowhere");
            }
            click(&mut film.ui, AWAY);
            film.rest();
            assert_eq!((open.get(), film.ui.overlays().len()), (None, 0));
        }
        // One in the panel keeps it open.
        film.ui.set_pointer_is_finger(false);
        point_to(&mut film, "News");
        film.go(0.5);
        film.ui.set_pointer_is_finger(true);
        let read = on(&film, "Read");
        click(&mut film.ui, read);
        film.go(1.);
        assert_eq!(open.get(), Some(2));
    }

    #[test]
    fn escape_and_a_press_elsewhere_close_a_panel_under_the_pointer() {
        let (mut film, open, log) = film();
        point_to(&mut film, "Company");
        film.go(0.5);
        assert!(key(&mut film.ui, "escape"));
        film.go(1.);
        assert_eq!((open.get(), film.ui.overlays().len()), (None, 0), "nothing has the focus");
        move_to(&mut film.ui, AWAY);
        point_to(&mut film, "Company");
        film.go(0.5);
        assert_eq!(open.get(), Some(1), "the pointer has come anew");
        click(&mut film.ui, AWAY);
        assert_eq!((open.get(), &*log.borrow()), (None, &vec!["Page".to_string()]), "the page hears the press too");
        film.rest();
        // With the focus in it, and the pointer on the name still.
        tab(&mut film.ui);
        point_to(&mut film, "Products");
        film.go(0.5);
        key(&mut film.ui, "enter");
        assert_eq!(film.ui.focused(), find(&film.ui, "Boards"));
        key(&mut film.ui, "escape");
        film.go(1.);
        assert_eq!((open.get(), film.ui.focused()), (None, find(&film.ui, "Products")));
    }

    #[test]
    fn one_click_on_a_name_is_one_after_the_app_has_turned_the_panel() {
        for (name, opens, says) in [("Go", None, 1), ("One", Some(0), 0)] {
            let (mut film, open, log) = film_that_turns();
            point_to(&mut film, "One");
            film.go(0.5);
            let next = on(&film, "Next");
            move_to(&mut film.ui, next);
            click(&mut film.ui, next);
            film.go(0.5);
            assert_eq!(open.get(), Some(1));
            let at = on(&film, name);
            click(&mut film.ui, at);
            assert_eq!((open.get(), log.borrow().len()), (opens, says), "{name}");
        }
    }

    #[test]
    fn a_press_of_another_button_on_a_name_closes_the_panel_and_presses_nothing() {
        let (mut film, open, log) = film_that_turns();
        for name in ["Go", "Two"] {
            open.set(&mut film.ui, Some(0));
            film.go(0.5);
            let (pos, button) = (on(&film, name), PointerButton::Secondary);
            film.ui.dispatch(organza::Event::ButtonDown { pos, button });
            film.go(0.02);
            assert_eq!((open.get(), log.borrow().len()), (None, 0), "{name}");
        }
    }

    #[test]
    fn a_hand_that_holds_something_on_the_panel_keeps_it_open_wherever_it_goes() {
        let level = Value::new(0.2);
        let (mut film, open, _) = film_of(20., 700., |theme, _| {
            let (theme, level) = (theme.clone(), level.clone());
            let slider = move || div().w(200.).child(theme.slider(&level, |_, _| {}).access_label("Level"));
            vec![FlowItem::new("One", slider), FlowItem::links("Two", [FlowLink::new("Six", |_| {})])]
        });
        point_to(&mut film, "One");
        film.go(0.5);
        let knob = on(&film, "Level");
        move_to(&mut film.ui, knob);
        press(&mut film.ui, knob);
        move_to(&mut film.ui, point(knob.x + 20., knob.y + 200.));
        film.go(2.);
        let was = level.get();
        move_to(&mut film.ui, point(knob.x + 50., knob.y + 200.));
        assert!(open.get() == Some(0) && level.get() > was + 0.1, "it goes on: {was} {}", level.get());
        point_to(&mut film, "Two");
        film.go(1.);
        assert_eq!(open.get(), Some(0), "nor does another panel open meanwhile");
        move_to(&mut film.ui, AWAY);
        film.go(1.);
        release(&mut film.ui, AWAY);
        film.go(1.);
        assert_eq!((open.get(), film.ui.overlays().len()), (None, 0), "it closes once the hand lets go");
        film.rest();
        assert_eq!(film.ui.next_wake(), None);
    }

    #[test]
    fn the_focus_goes_back_to_the_name_however_the_panel_closes() {
        for how in ["button", "resize", "next"] {
            let (mut film, open, _) = film_that_turns();
            tab(&mut film.ui);
            key(&mut film.ui, "enter");
            film.go(0.5);
            assert_eq!(film.ui.focused(), find(&film.ui, "Next"));
            let (now, name) = match how {
                "button" => {
                    tab(&mut film.ui);
                    key(&mut film.ui, "enter");
                    (None, "One")
                }
                "resize" => {
                    film.ui.set_viewport(organza::size(690., 400.), 1.);
                    (None, "One")
                }
                _ => {
                    key(&mut film.ui, "enter");
                    (Some(1), "Two")
                }
            };
            film.go(1.);
            assert_eq!((open.get(), film.ui.focused()), (now, find(&film.ui, name)), "{how}");
        }
    }

    #[test]
    fn after_another_size_of_the_window_a_panel_closes_when_the_pointer_leaves() {
        let (mut film, open, _) = film_that_turns();
        tab(&mut film.ui);
        key(&mut film.ui, "enter");
        film.go(0.5);
        film.ui.set_viewport(organza::size(690., 400.), 1.);
        film.go(1.);
        assert_eq!(open.get(), None);
        point_to(&mut film, "Two");
        film.go(0.5);
        assert_eq!(open.get(), Some(1));
        move_to(&mut film.ui, AWAY);
        film.go(1.);
        assert_eq!(open.get(), None, "the focus is no longer in a panel");
    }

    #[test]
    fn it_closes_when_the_focus_goes_on_though_the_pointer_rests_on_a_name() {
        for name in ["Go", "Two", "One"] {
            let (mut film, open, _) = film_that_turns();
            point_to(&mut film, name);
            film.go(0.5);
            key(&mut film.ui, "escape");
            film.go(0.5);
            tab(&mut film.ui);
            key(&mut film.ui, "enter");
            film.go(1.);
            assert_eq!((open.get(), film.ui.focused()), (Some(0), find(&film.ui, "Next")), "{name}");
            film.ui.blur();
            film.go(1.);
            assert_eq!(open.get(), None, "{name}");
        }
    }

    #[test]
    fn a_link_does_what_it_says_after_the_app_has_put_others_there() {
        let log = Log::<String>::default();
        let view = View::new(vec!["Report", "Plan"], {
            let log = log.clone();
            move |files: &Vec<&'static str>, _: &View<Vec<&'static str>>| {
                let links = files.iter().map(|&name| {
                    let log = log.clone();
                    FlowLink::new(name, move |_| log.borrow_mut().push(name.into()))
                });
                div().p(20.).child(Theme::light().flow_menu([FlowItem::links("Files", links)], None))
            }
        });
        let mut film = Film::of(view.el());
        film.rest();
        let choose = |film: &mut Film, files: &[&'static str], name: &str| {
            view.update(&mut film.ui, |now| *now = vec!["Report", "Plan"]);
            film.rest();
            move_to(&mut film.ui, point(390., 290.));
            point_to(film, "Files");
            film.go(0.5);
            view.update(&mut film.ui, |now| *now = files.to_vec());
            film.go(0.1);
            let at = on(film, name);
            move_to(&mut film.ui, at);
            click(&mut film.ui, at);
            film.rest();
            std::mem::take(&mut *log.borrow_mut())
        };
        assert_eq!(choose(&mut film, &["Letter", "Report", "Plan"], "Report"), ["Report"]);
        assert_eq!(choose(&mut film, &["Letter"], "Report"), ["Report"], "it still says so");
    }

    #[test]
    fn a_link_with_a_number_in_its_name_is_pressed_while_that_changes() {
        let log = Log::<u32>::default();
        let view = View::new(3, {
            let log = log.clone();
            move |&letters: &u32, _: &View<u32>| {
                let log = log.clone();
                let inbox = FlowLink::new(format!("Inbox ({letters})"), move |_| log.borrow_mut().push(letters));
                let links = [inbox, FlowLink::new("Sent", |_| {})];
                div().p(20.).child(Theme::light().flow_menu([FlowItem::links("Mail", links)], None))
            }
        });
        let mut film = Film::of(view.el());
        film.rest();
        point_to(&mut film, "Mail");
        film.go(0.5);
        view.update(&mut film.ui, |letters| *letters = 4);
        film.go(0.1);
        let at = on(&film, "Inbox (3)");
        move_to(&mut film.ui, at);
        click(&mut film.ui, at);
        film.rest();
        assert_eq!(*log.borrow(), [3], "as the link that is on the panel");
        // The next panel has the name of now.
        move_to(&mut film.ui, point(390., 290.));
        point_to(&mut film, "Mail");
        film.go(0.5);
        let at = on(&film, "Inbox (4)");
        move_to(&mut film.ui, at);
        click(&mut film.ui, at);
        assert_eq!(*log.borrow(), [3, 4]);
    }

    #[test]
    fn another_size_of_the_window_closes_the_panel_and_presses_nothing() {
        let (mut film, open, log) = film();
        let prices = on(&film, "Prices");
        move_to(&mut film.ui, prices);
        click(&mut film.ui, prices);
        open.set(&mut film.ui, Some(1));
        film.go(0.5);
        film.ui.set_viewport(organza::size(690., 400.), 1.);
        film.go(0.5);
        assert_eq!((open.get(), film.ui.overlays().len()), (None, 0));
        assert_eq!(*log.borrow(), ["Prices"], "pressed once, by the user");
    }

    #[test]
    fn the_list_of_a_select_belongs_to_the_panel() {
        let chosen = Value::new(0);
        let (mut film, open, _) = film_of(20., 700., |theme, _| {
            let (theme, chosen) = (theme.clone(), chosen.clone());
            let names = ["Asia", "Africa", "Europe", "America", "Oceania", "All"];
            vec![FlowItem::new("Region", move || {
                theme.select(&names, &chosen, |_, _| {}).access_label("Where").w(120.)
            })]
        });
        point_to(&mut film, "Region");
        film.go(0.5);
        let field = on(&film, "Where");
        move_to(&mut film.ui, field);
        click(&mut film.ui, field);
        film.go(0.5);
        let last = on(&film, "All");
        assert!(!panel(&film.ui).unwrap().contains(last), "the list goes past the panel");
        move_to(&mut film.ui, last);
        film.go(2.);
        assert_eq!((open.get(), film.ui.overlays().len()), (Some(0), 2));
        click(&mut film.ui, last);
        assert_eq!(chosen.get(), 5);
        film.go(1.);
        assert_eq!((open.get(), film.ui.overlays().len()), (None, 0), "the pointer is not in the panel now");
        film.rest();
        assert_eq!(film.ui.next_wake(), None);
    }

    #[test]
    fn the_panel_is_never_wider_than_the_window() {
        let long = "One who reads this on a small screen wants to see all of what it says, and not only how it begins.";
        for (wide, w) in [(400., WIDTH + 18.), (240., 240. - 2. * EDGE)] {
            let (mut film, _, _) = film_of(20., wide, |theme, log| {
                let mut items = items(theme, log);
                items.truncate(1);
                items.push(FlowItem::new("Words", move || text(long)));
                items
            });
            point_to(&mut film, "Products");
            film.go(1.);
            let links = panel(&film.ui).unwrap();
            assert!((links.w - w).abs() < 1. && links.right() <= wide - EDGE + 0.5, "{links:?}");
            let (first, last) = (on(&film, "Boards"), on(&film, "Plans"));
            assert!(first.x == last.x && last.y > first.y, "there is no room for two columns");
            point_to(&mut film, "Words");
            film.go(1.);
            let words = panel(&film.ui).unwrap();
            assert!((words.w - (wide - 2. * EDGE)).abs() < 1. && words.h > 60., "the text breaks: {words:?}");
        }
    }

    #[test]
    fn the_keys_go_along_the_names_into_the_panel_and_back() {
        let (mut film, open, log) = film();
        tab(&mut film.ui);
        assert_eq!(film.ui.focused(), find(&film.ui, "Products"));
        film.go(0.5);
        assert_eq!(open.get(), None, "the focus alone opens nothing");
        key(&mut film.ui, "enter");
        assert_eq!(film.ui.focused(), find(&film.ui, "Boards"));
        film.go(1.);
        for (name, to) in
            [("down", "Notes"), ("right", "Plans"), ("left", "Notes"), ("up", "Boards"), ("up", "Products")]
        {
            key(&mut film.ui, name);
            film.go(0.4);
            assert_eq!((film.ui.focused(), open.get()), (find(&film.ui, to), Some(0)), "{name}");
        }
        key(&mut film.ui, "right");
        assert_eq!(open.get(), Some(1), "an open panel goes along");
        key(&mut film.ui, "down");
        film.go(0.5);
        assert_eq!(film.ui.focused(), find(&film.ui, "Jobs"));
        key(&mut film.ui, "escape");
        assert_eq!((film.ui.focused(), open.get()), (find(&film.ui, "Company"), None));
        key(&mut film.ui, "end");
        key(&mut film.ui, "enter");
        assert_eq!(*log.borrow(), ["Prices"]);
        film.rest();
        assert!(film.ui.overlays().is_empty());
    }

    #[test]
    fn it_closes_when_the_focus_goes_on_and_stays_for_one_who_came_back() {
        let (mut film, open, _) = film();
        tab(&mut film.ui);
        key(&mut film.ui, "end");
        key(&mut film.ui, "left");
        key(&mut film.ui, "down");
        film.go(1.);
        assert_eq!((film.ui.focused(), open.get()), (find(&film.ui, "Read"), Some(2)));
        // From the last thing in the panel Tab goes to the first one of the page, and then into the panel again.
        tab(&mut film.ui);
        film.go(1.);
        assert_eq!((film.ui.focused(), open.get()), (find(&film.ui, "News"), Some(2)));
        film.ui.blur();
        film.go(1.);
        assert_eq!(open.get(), None);
    }

    #[test]
    fn it_opens_over_names_at_the_bottom_and_never_past_the_window() {
        let (mut film, _, _) = film_at(330.);
        point_to(&mut film, "Company");
        film.go(1.);
        let (over, name) =
            (panel(&film.ui).unwrap(), film.ui.drawn_bounds(find(&film.ui, "Company").unwrap()).unwrap());
        assert!((over.bottom() - (name.y - GAP)).abs() < 1., "{over:?} {name:?}");
        let (mut film, _, _) = film_at(20.);
        point_to(&mut film, "Products");
        film.go(1.);
        let wide = panel(&film.ui).unwrap();
        assert!((wide.x - EDGE).abs() < 1. && wide.right() < 700. - EDGE, "{wide:?}");
    }

    #[test]
    fn the_app_opens_and_closes_it() {
        let (mut film, open, _) = film();
        open.set(&mut film.ui, Some(1));
        film.go(1.);
        let expanded = |film: &Film| film.ui.access(find(&film.ui, "Company").unwrap()).unwrap().expanded;
        assert_eq!((panel(&film.ui).is_some(), expanded(&film)), (true, Some(true)));
        open.set(&mut film.ui, None);
        film.rest();
        assert_eq!((film.ui.overlays().len(), expanded(&film)), (0, Some(false)));
        open.set(&mut film.ui, Some(3));
        film.rest();
        assert!(film.ui.overlays().is_empty(), "a name without a panel opens none");
    }

    #[test]
    fn a_redraw_keeps_the_open_panel_and_leaving_the_page_closes_it() {
        let log = Log::default();
        let view = View::new((true, false), {
            let log = log.clone();
            move |&(shows, dark): &(bool, bool), _: &View<(bool, bool)>| {
                let theme = if dark { Theme::dark() } else { Theme::light() };
                div().p(20.).children(shows.then(|| theme.flow_menu(items(&theme, &log), Some(1))))
            }
        });
        let mut film = Film::of(view.el());
        film.rest();
        let open = film.ui.overlays();
        assert_eq!(open.len(), 1, "one that is open from the start");
        view.update(&mut film.ui, |state| state.1 = true);
        film.rest();
        assert_eq!(film.ui.overlays(), open);
        view.update(&mut film.ui, |state| state.0 = false);
        film.rest();
        assert!(film.ui.overlays().is_empty());
    }
}
