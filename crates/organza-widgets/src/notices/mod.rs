//! A pile of notifications that spreads to a list.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Canvas, Color, Cursor, DragEvent, DragPhase, El, FONT_MEDIUM, FONT_SEMIBOLD, Fit, IconId, ImageId, Key, Lasting,
    Local, NodeId, Point, Role, Shadow, Slot, Ui, View, canvas, div, icon, img, point, text,
};

use crate::Theme;
use crate::button::sign_on;
use crate::callback::Callback;
use crate::effects::follow::{Moves, Pace, Spring, run};
use crate::effects::part;
use crate::glance::{on_size, on_width};
use crate::outline::move_focus;

/// The space between two notifications of the list, and how far each of the pile looks out under the one on it.
const GAP: f32 = 10.;
const LOOK_OUT: f32 = 11.;
/// How much narrower each of the pile is than the one on it, and how many of them are seen.
const NARROWER: f32 = 0.06;
const SEEN: usize = 3;
/// The side of the sign before the words, and its corner radius.
const SIGN: f32 = 42.;
const SIGN_RADIUS: f32 = 13.;
/// The height of the row under the list with the button that takes all away.
const FOOT: f32 = 40.;
/// How fast they move, in radians a second, how much slower each is than the one above it, and how calm they are.
const QUICK: f32 = 17.;
const SLOWER: f32 = 1.1;
const SLOWEST: f32 = 9.;
const CALM: f32 = 0.78;
/// How far above its place a new one begins.
const ABOVE: f32 = 46.;
/// How long the pointer is away until the list is a pile again.
const LINGER: Duration = Duration::from_millis(260);
/// How far the pointer moves before a press is a drag, how much of its width a notification is dragged until it goes, and
/// how fast it goes however far, in logical pixels a second.
const SLOP: f32 = 4.;
const ENOUGH: f32 = 0.32;
const FAST: f32 = 600.;
/// How long the cross takes to show.
const SHOW: Duration = Duration::from_millis(140);

/// What stands before the words of a [`Notice`].
#[derive(Clone, Debug, PartialEq)]
enum Sign {
    None,
    /// An icon on a square of a colour.
    Icon(IconId, Color),
    Picture(ImageId),
}

/// A notification of a [`NoticePile`].
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// The app's number for it.
    pub key: u64,
    /// What it says first.
    pub title: String,
    /// More about it, on up to two lines.
    pub words: String,
    /// When it came, in a word or two.
    pub time: String,
    sign: Sign,
}

impl Notice {
    /// A notification with the app's number and its title, such as "Ada sent a photo".
    pub fn new(key: u64, title: impl Into<String>) -> Notice {
        Notice { key, title: title.into(), words: String::new(), time: String::new(), sign: Sign::None }
    }

    /// More about it under the title.
    pub fn words(mut self, words: impl Into<String>) -> Notice {
        self.words = words.into();
        self
    }

    /// When it came, such as "now" or "2 min".
    pub fn time(mut self, time: impl Into<String>) -> Notice {
        self.time = time.into();
        self
    }

    /// An icon before the words, on a square of `color`.
    pub fn icon(mut self, icon: IconId, color: Color) -> Notice {
        self.sign = Sign::Icon(icon, color);
        self
    }

    /// A picture before the words, such as that of who sent it.
    pub fn picture(mut self, picture: ImageId) -> Notice {
        self.sign = Sign::Picture(picture);
        self
    }
}

/// The words of a [`NoticePile`], for an app in another language.
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeOptions {
    /// What a screen reader calls the pile.
    pub name: String,
    /// The button that takes all away.
    pub clear: String,
    /// The name of the button that takes one away. The title of that follows it.
    pub remove: String,
}

impl Default for NoticeOptions {
    fn default() -> NoticeOptions {
        NoticeOptions {
            name: "Notifications".to_string(),
            clear: "Clear all".to_string(),
            remove: "Remove".to_string(),
        }
    }
}

/// Where a notification is and how it looks there.
#[derive(Clone, Copy)]
struct Motion {
    y: Spring,
    high: Spring,
    scale: Spring,
    /// How much it shows, and how much what is on it does.
    shows: Spring,
    words: Spring,
    /// How far it is dragged to a side.
    x: Spring,
}

/// A notification on the page, or on its way off it.
struct Card {
    notice: RefCell<Notice>,
    node: Slot,
    inner: Slot,
    motion: Cell<Motion>,
    /// Whether it has a place of its own to begin from.
    placed: Cell<bool>,
    /// To which side it goes away, or 0 for none.
    leaves: Cell<Option<f32>>,
}

impl Card {
    fn new(notice: Notice) -> Rc<Card> {
        let still = Spring::at(0.);
        Rc::new(Card {
            notice: RefCell::new(notice),
            node: Slot::default(),
            inner: Slot::default(),
            motion: Cell::new(Motion { y: still, high: still, scale: still, shows: still, words: still, x: still }),
            placed: Cell::new(false),
            leaves: Cell::new(None),
        })
    }

    fn key(&self) -> u64 {
        self.notice.borrow().key
    }

    fn stays(&self) -> bool {
        self.leaves.get().is_none()
    }
}

struct State {
    theme: Theme,
    options: NoticeOptions,
    /// The latest first.
    cards: RefCell<Vec<Rc<Card>>>,
    root: Slot,
    clock: Slot,
    foot: Slot,
    count: Slot,
    count_words: Slot,
    high: Cell<Spring>,
    /// How much the row under the list shows.
    foot_shows: Cell<Spring>,
    width: Cell<f32>,
    is_open: Cell<bool>,
    hovered: Cell<bool>,
    focused: Cell<bool>,
    moves: Moves,
    /// The card that is dragged, where the pointer pressed it, and whether it has moved.
    drag: Cell<Option<(u64, Point, bool)>>,
    pace: Cell<Pace>,
    /// Whether the click of a release is the end of a drag, and none.
    deaf: Cell<bool>,
    on_press: Callback<(NoticePile, u64)>,
    on_remove: RefCell<Option<Callback<(NoticePile, u64)>>>,
}

/// A pile of notifications. Make it with [`Theme::notice_pile`], put [`NoticePile::el`] on the page and keep it, as in the
/// state of a view: a clone is the same pile.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Notice, Theme};
///
/// let news = Theme::light().notice_pile(|ui, news, key| {
///     println!("notification {key}");
///     news.remove(ui, key);
/// });
/// let page = div().size_full().flex_col().p(24.).child(news.el());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
/// news.push(&mut ui, Notice::new(1, "Build finished").words("No errors, 214 tests").time("2 min"));
/// news.push(&mut ui, Notice::new(2, "Ada sent a photo").time("now"));
/// assert_eq!(news.keys(), [2, 1]);
/// ```
#[derive(Clone)]
pub struct NoticePile {
    state: Rc<State>,
    view: View<()>,
}

impl Theme {
    /// Notifications that lie on each other, the latest on top, and spread to a list under the pointer, for the focus and at
    /// a tap. [`NoticePile::push`] lets a new one fall on the others. A press on one calls `on_press` with the pile and the
    /// key of it. A drag to a side throws it away, as its cross and Delete do, and a button under the list takes all away.
    /// For short words that go by themselves there is [`Theme::toasts`]. A pile at rest asks for no frame. See
    /// [`NoticePile`].
    pub fn notice_pile(&self, on_press: impl FnMut(&mut Ui, &NoticePile, u64) + 'static) -> NoticePile {
        self.notice_pile_with(NoticeOptions::default(), on_press)
    }

    /// The same with other words, for an app in another language.
    pub fn notice_pile_with(
        &self,
        options: NoticeOptions,
        mut on_press: impl FnMut(&mut Ui, &NoticePile, u64) + 'static,
    ) -> NoticePile {
        let state = Rc::new(State {
            theme: self.clone(),
            options,
            cards: RefCell::default(),
            root: Slot::default(),
            clock: Slot::default(),
            foot: Slot::default(),
            count: Slot::default(),
            count_words: Slot::default(),
            high: Cell::default(),
            foot_shows: Cell::default(),
            width: Cell::new(0.),
            is_open: Cell::new(false),
            hovered: Cell::new(false),
            focused: Cell::new(false),
            moves: Moves::default(),
            drag: Cell::new(None),
            pace: Cell::default(),
            deaf: Cell::new(false),
            on_press: Callback::new(move |ui, (pile, key): (NoticePile, u64)| on_press(ui, &pile, key)),
            on_remove: RefCell::default(),
        });
        let drawn = state.clone();
        NoticePile { state, view: View::new((), move |(), view| drawn.draw(view)) }
    }
}

impl NoticePile {
    /// Calls `f` with the pile and the key of each notification that the user takes away.
    pub fn on_remove(self, mut f: impl FnMut(&mut Ui, &NoticePile, u64) + 'static) -> NoticePile {
        *self.state.on_remove.borrow_mut() =
            Some(Callback::new(move |ui, (pile, key): (NoticePile, u64)| f(ui, &pile, key)));
        self
    }

    /// The pile for the page, as wide as its parent and as high as what shows of it. It has one place there.
    pub fn el(&self) -> El {
        div().local(&Local::of(&self.state)).flex_col().flex_shrink_0().min_w_0().child(self.view.el())
    }

    /// Puts a notification on top of the others. One with a key that is there already takes the place of that.
    pub fn push(&self, ui: &mut Ui, notice: Notice) {
        let had = self.state.cards.borrow().iter().find(|card| card.stays() && card.key() == notice.key).cloned();
        match had {
            Some(card) => _ = card.notice.replace(notice),
            None => self.state.cards.borrow_mut().insert(0, Card::new(notice)),
        }
        self.redraw(ui);
    }

    /// Takes the notification with this key away. It does not call `on_remove`, which tells of what the user does.
    pub fn remove(&self, ui: &mut Ui, key: u64) {
        self.take(ui, key, 0.);
    }

    /// Takes all away.
    pub fn clear(&self, ui: &mut Ui) {
        for card in self.state.cards.borrow().iter().filter(|card| card.stays()) {
            card.leaves.set(Some(0.));
        }
        self.redraw(ui);
    }

    /// The keys of those that are there, the latest first.
    pub fn keys(&self) -> Vec<u64> {
        self.state.cards.borrow().iter().filter(|card| card.stays()).map(|card| card.key()).collect()
    }

    /// Whether they lie side by side as a list, and not on each other.
    pub fn is_open(&self) -> bool {
        self.state.is_open.get()
    }

    /// Spreads them to a list, or puts them on each other again.
    pub fn set_open(&self, ui: &mut Ui, is_open: bool) {
        if self.state.is_open.replace(is_open) != is_open {
            self.redraw(ui);
        }
    }

    /// Draws the notifications again, and has them go to their places.
    fn redraw(&self, ui: &mut Ui) {
        self.view.update(ui, |()| ());
        self.wake(ui);
    }

    /// Runs until all are at their places. The nodes of new ones are there from the next frame on.
    fn wake(&self, ui: &mut Ui) {
        let (Some(clock), pile) = (self.state.clock.get(), self.clone()) else { return };
        if ui.reduced_motion() {
            // What came just now has no node yet.
            self.state.moves.0.set(false);
            ui.stop_own_animation(clock);
            return ui.after(clock, Duration::ZERO, move |ui, _| {
                if pile.step(ui, None) {
                    pile.wake(ui);
                }
            });
        }
        run(ui, clock, &self.state.moves, move |ui, _, secs| pile.step(ui, secs));
    }

    fn fit(&self, ui: &mut Ui, width: f32) {
        if self.state.width.replace(width) != width {
            self.wake(ui);
        }
    }

    /// Has a card go away to a side.
    fn take(&self, ui: &mut Ui, key: u64, side: f32) -> bool {
        let state = &self.state;
        let cards = state.cards.borrow().clone();
        let left: Vec<_> = cards.iter().filter(|card| card.stays()).collect();
        let Some(at) = left.iter().position(|card| card.key() == key) else { return false };
        // The focus goes to the one that takes its place.
        let has_focus = left[at].node.get().is_some_and(|node| holds(ui, node, ui.focused()));
        if has_focus && let Some(next) = left.get(at + 1).or(at.checked_sub(1).map(|at| &left[at])) {
            next.node.get().into_iter().for_each(|node| move_focus(ui, node));
        }
        left[at].leaves.set(Some(side));
        self.redraw(ui);
        true
    }

    /// The same for the user.
    fn take_for_user(&self, ui: &mut Ui, key: u64, side: f32) {
        if self.take(ui, key, side) {
            self.told(ui, key);
        }
    }

    fn told(&self, ui: &mut Ui, key: u64) {
        if let Some(on_remove) = &*self.state.on_remove.borrow() {
            on_remove.call(ui, (self.clone(), key));
        }
    }

    fn clear_for_user(&self, ui: &mut Ui) {
        let keys = self.keys();
        self.clear(ui);
        keys.into_iter().for_each(|key| self.told(ui, key));
    }

    /// Spreads them while the pointer or the focus is there, and closes them a little later.
    fn held(&self, ui: &mut Ui) {
        let (state, pile) = (&self.state, self.clone());
        let Some(root) = state.root.get() else { return };
        ui.stop_timer(root);
        if state.hovered.get() || state.focused.get() {
            self.set_open(ui, true);
        } else if self.is_open() {
            ui.after(root, LINGER, move |ui, _| pile.set_open(ui, false));
        }
    }

    fn press(&self, ui: &mut Ui, key: u64) {
        if self.state.deaf.get() {
            return;
        }
        // A finger rests over nothing, so its first tap spreads them.
        if !self.is_open() && self.keys().len() > 1 {
            return self.set_open(ui, true);
        }
        self.state.on_press.call(ui, (self.clone(), key));
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let focused = ui.focused();
        let cards = self.state.cards.borrow().clone();
        let cards: Vec<_> = cards.iter().filter(|card| card.stays()).collect();
        let at = cards.iter().position(|card| focused.is_some() && card.node.get() == focused);
        let Some(at) = at.filter(|_| key.modifiers() == Default::default()) else { return false };
        let to = match key.name.as_str() {
            "down" => (at + 1).min(cards.len() - 1),
            "up" => at.saturating_sub(1),
            "home" => 0,
            "end" => cards.len() - 1,
            "delete" | "backspace" => {
                self.take_for_user(ui, cards[at].key(), 1.);
                return true;
            }
            _ => return false,
        };
        if let Some(node) = cards[to].node.get() {
            ui.focus_visible(node);
        }
        true
    }

    fn drag(&self, ui: &mut Ui, key: u64, event: &DragEvent) {
        let state = &self.state;
        if event.phase == DragPhase::Start {
            state.deaf.set(false);
            state.pace.set(Pace::default());
            state.drag.set(Some((key, event.pos, false)));
        }
        let card = state.cards.borrow().iter().find(|card| card.stays() && card.key() == key).cloned();
        let (Some((_, from, moved)), Some(card)) = (state.drag.get(), card) else { return };
        let mut pace = state.pace.get();
        let mut motion = card.motion.get();
        let by = event.pos.x - from.x;
        match event.phase {
            DragPhase::Start => {}
            DragPhase::Move => {
                pace.note(ui, event.pos);
                state.pace.set(pace);
                if moved || by.abs() > SLOP {
                    state.drag.set(Some((key, from, true)));
                    state.deaf.set(true);
                    motion.x = Spring::at(by);
                    card.motion.set(motion);
                    self.wake(ui);
                }
            }
            DragPhase::End => {
                state.drag.set(None);
                if !moved {
                    return;
                }
                let fast = pace.speed(ui).x;
                // The click of this release comes before the next frame.
                if let (Some(foot), deaf) = (state.foot.get(), self.clone()) {
                    ui.after(foot, Duration::ZERO, move |_, _| deaf.state.deaf.set(false));
                }
                motion.x.push(fast);
                card.motion.set(motion);
                if by.abs() > state.width.get() * ENOUGH || fast.abs() > FAST && fast * by > 0. {
                    return self.take_for_user(ui, key, by.signum());
                }
                self.wake(ui);
            }
        }
    }

    /// Moves all on, and takes those away that are gone.
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let state = &self.state;
        let moves = state.step(ui, secs);
        let is_gone = |card: &Rc<Card>| !card.stays() && card.motion.get().shows == Spring::at(0.);
        if state.cards.borrow().iter().any(is_gone) {
            state.cards.borrow_mut().retain(|card| !is_gone(card));
            self.view.update(ui, |()| ());
        }
        moves
    }
}

/// Whether `at` is the node `id`, or one in it.
fn holds(ui: &Ui, id: NodeId, mut at: Option<NodeId>) -> bool {
    while at.is_some_and(|at| at != id) {
        at = at.and_then(|at| ui.parent(at));
    }
    at.is_some()
}

/// Makes a node so high, and lays the page out again only if it was not.
fn tall(ui: &mut Ui, id: NodeId, high: f32) {
    let high = Dimension::Length(high);
    if ui.style(id).is_some_and(|s| s.size.height != high) {
        ui.set_style(id, |s| s.size.height = high);
    }
}

impl State {
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (cards, open, dragged) = (self.cards.borrow().clone(), self.is_open.get(), self.drag.get());
        let count = cards.iter().filter(|card| card.stays()).count();
        if cards.iter().any(|card| !card.placed.get()) {
            ui.layout();
        }
        let own = |ui: &Ui, card: &Card| card.inner.get().and_then(|inner| ui.layout_size(inner)).map(|size| size.h);
        let front = cards.iter().find(|card| card.stays()).and_then(|card| own(ui, card)).unwrap_or(0.);
        // Where the next one of the list is, and how far below the top the pile ends.
        let (mut below, mut end, mut moves, mut index) = (0., 0f32, false, 0);
        for card in &cards {
            let Some(high) = own(ui, card).filter(|high| *high > 0.) else {
                // The node of one that came just now is there from the next frame on. A hidden page has no sizes.
                moves |= card.node.get().is_none();
                continue;
            };
            let mut m = card.motion.get();
            match card.leaves.get() {
                None => {
                    let depth = index as f32;
                    let (y, tall, scale, shows, words) = if open {
                        (below, high, 1., 1., 1.)
                    } else {
                        // Each is narrower about its middle, and still looks out at the bottom.
                        let scale = 1. - NARROWER * depth;
                        let y = depth * LOOK_OUT + front * (1. - scale) / 2.;
                        (y, front, scale, f32::from(index < SEEN), f32::from(index == 0))
                    };
                    (m.y.aim, m.high.aim, m.scale.aim) = (y, tall, scale);
                    (m.shows.aim, m.words.aim) = (shows, words);
                    if !dragged.is_some_and(|(key, _, moved)| moved && key == card.key()) {
                        m.x.aim = 0.;
                    }
                    if !card.placed.replace(true) {
                        m = Motion {
                            y: Spring::from(y - ABOVE, y),
                            high: Spring::at(tall),
                            scale: Spring::from(scale * 0.96, scale),
                            shows: Spring::from(0., shows),
                            words: Spring::at(words),
                            x: Spring::at(0.),
                        };
                    }
                    end = end.max(if open { below + high } else { front + depth.min(SEEN as f32 - 1.) * LOOK_OUT });
                    below += high + GAP;
                    index += 1;
                }
                Some(side) => {
                    (m.shows.aim, m.x.aim) = (0., side * self.width.get() * 1.1);
                    if side == 0. {
                        m.scale.aim = 0.9;
                    }
                }
            }
            let quick = (QUICK - SLOWER * index.saturating_sub(1) as f32).max(SLOWEST);
            let parts = [
                (&mut m.y, quick, CALM, 0.05),
                (&mut m.high, quick, 1., 0.05),
                (&mut m.scale, quick, CALM, 0.0005),
                (&mut m.shows, if card.stays() { 26. } else { 16. }, 1., 0.004),
                (&mut m.words, 18., 1., 0.004),
                (&mut m.x, 15., 0.9, 0.05),
            ];
            for (part, quick, calm, near) in parts {
                match secs {
                    Some(secs) => part.step(secs, quick, calm),
                    None => part.jump(),
                }
                moves |= !part.rests(near);
            }
            card.motion.set(m);
            self.put(ui, card, &m);
        }
        let foot = open && count > 1;
        let (mut high, mut shows) = (self.high.get(), self.foot_shows.get());
        high.aim = end + if foot { FOOT } else { 0. };
        shows.aim = f32::from(foot);
        for (part, quick, near) in [(&mut high, QUICK, 0.05), (&mut shows, 14., 0.004)] {
            match secs {
                Some(secs) => part.step(secs, quick, 1.),
                None => part.jump(),
            }
            moves |= !part.rests(near);
        }
        self.high.set(high);
        self.foot_shows.set(shows);
        self.frame(ui, count, foot);
        moves
    }

    /// Draws the pile as high as it is, the row under the list, and the number of those that lie on each other.
    fn frame(&self, ui: &mut Ui, count: usize, foot: bool) {
        let (high, shows) = (self.high.get().now.max(0.), self.foot_shows.get().now.clamp(0., 1.));
        if let Some(root) = self.root.get() {
            tall(ui, root, high);
        }
        if let Some(node) = self.foot.get() {
            ui.set_opacity(node, shows);
            if ui.disabled(node) == foot {
                ui.set_disabled(node, !foot);
            }
        }
        if let (Some(node), Some(words)) = (self.count.get(), self.count_words.get()) {
            ui.set_paint(node, |p| {
                let more = if count > SEEN { 1. - part(shows, 0., 0.5) } else { 0. };
                (p.opacity, p.transform.scale) = (more, 0.6 + 0.4 * more);
            });
            let now = count.to_string();
            if ui.text(words) != Some(&now) {
                ui.set_text(words, &now);
            }
        }
    }

    fn put(&self, ui: &mut Ui, card: &Card, m: &Motion) {
        let (Some(node), Some(inner)) = (card.node.get(), card.inner.get()) else { return };
        let high = m.high.now.max(0.);
        tall(ui, node, high);
        // One that is thrown to a side fades and turns a little on its way.
        let out = (m.x.now / self.width.get().max(1.)).clamp(-1.2, 1.2);
        let shows = m.shows.now.clamp(0., 1.) * (1. - 0.8 * part(out.abs(), 0.3, 1.));
        ui.set_paint(node, |p| {
            p.opacity = shows;
            p.transform.scale = m.scale.now.max(0.);
            p.transform.translate = point(m.x.now, m.y.now);
            p.transform.rotate = out * 4.;
        });
        ui.set_opacity(inner, m.words.now.clamp(0., 1.));
    }

    fn draw(self: &Rc<Self>, view: &View<()>) -> El {
        let pile = NoticePile { state: self.clone(), view: view.clone() };
        let theme = &self.theme;
        let cards = self.cards.borrow();
        let count = cards.iter().filter(|card| card.stays()).count();
        let drawn: Vec<El> = cards.iter().enumerate().map(|(index, card)| self.card(card, index, &pile)).collect();
        let (over, focus, keys, clears, sized) = (pile.clone(), pile.clone(), pile.clone(), pile.clone(), pile.clone());
        let clear = text(&*self.options.clear)
            .role(Role::Button)
            .focusable()
            .cursor(Cursor::Pointer)
            .whitespace_nowrap()
            .px(12.)
            .py(5.)
            .rounded_full()
            .text_size(theme.text_size * 0.87)
            .font_weight(FONT_MEDIUM)
            .text_color(theme.muted)
            .hover_bg(theme.pressed)
            .hover_text_color(theme.text)
            .focus_ring(theme.focus, 2., 0.)
            .on_click(move |ui, _| clears.clear_for_user(ui));
        let foot = div()
            .key("foot")
            .slot(&self.foot)
            .absolute()
            .left(0.)
            .right(0.)
            .bottom(0.)
            .flex_row()
            .justify_center()
            .opacity(0.)
            .disabled(true)
            .child(clear);
        let number = text(count.to_string()).slot(&self.count_words).tabular_numbers().font_weight(FONT_SEMIBOLD);
        let number = div()
            .key("count")
            .slot(&self.count)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .top(-8.)
            .right(-6.)
            .z_index(i16::MAX)
            .min_w(24.)
            .h(24.)
            .px(7.)
            .flex_row()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.accent)
            .opacity(0.)
            .child(number.text_size(theme.text_size * 0.8).text_color(theme.on_accent));
        let clock = div().key("clock").slot(&self.clock).absolute().size(0.);
        let started = pile.clone();
        div()
            .slot(&self.root)
            .role(Role::List)
            .access_label(&*self.options.name)
            .relative()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .h(0.)
            // Those that were there before the page show in its first frame.
            .child(clock.animate_own(Duration::ZERO, move |ui, _, _| started.wake(ui)))
            .child(on_width(move |ui, width| sized.fit(ui, width)).key("width"))
            .children(drawn)
            .child(foot)
            .child(number)
            .on_hover(move |ui, _, is_over| {
                over.state.hovered.set(is_over && !ui.pointer_is_finger());
                over.held(ui);
            })
            .on_focus_visible(move |ui, _, shows| {
                focus.state.focused.set(shows);
                focus.held(ui);
            })
            .on_key(move |ui, _, key| keys.key(ui, key))
    }

    fn card(&self, card: &Rc<Card>, index: usize, pile: &NoticePile) -> El {
        let theme = &self.theme;
        let notice = card.notice.borrow();
        let key = notice.key;
        let sign = match &notice.sign {
            Sign::None => None,
            Sign::Icon(id, color) => {
                let ink = sign_on(*color);
                let square = div().flex_row().items_center().justify_center().bg(*color);
                Some(square.child(icon(*id).size(SIGN * 0.5).text_color(ink)))
            }
            Sign::Picture(id) => Some(img(*id).object_fit(Fit::Cover)),
        };
        let sign = sign.map(|el| el.size(SIGN).flex_shrink_0().rounded(SIGN_RADIUS).access_hidden());
        let small = theme.text_size * 0.87;
        let title = text(&*notice.title).truncate().font_weight(FONT_SEMIBOLD).text_color(theme.text);
        let words = (!notice.words.is_empty())
            .then(|| text(&*notice.words).line_clamp(2).text_size(small).text_color(theme.muted));
        let words = div().flex_1().min_w_0().flex_col().gap(2.).child(title).children(words);
        let (time_slot, cross_slot) = (Slot::default(), Slot::default());
        let time = text(&*notice.time).slot(&time_slot).flex_shrink_0().whitespace_nowrap().text_size(small);
        let time = time.text_color(theme.muted).transition(SHOW);
        let ink = theme.muted;
        let cross = canvas(move |c: &mut Canvas| {
            let (near, far) = (c.size.w * 0.34, c.size.w * 0.66);
            c.line(point(near, near), point(far, far), 1.6, ink);
            c.line(point(far, near), point(near, far), 1.6, ink);
        });
        let (taken, pressed, dragged, sized) = (pile.clone(), pile.clone(), pile.clone(), pile.clone());
        let cross = cross
            .slot(&cross_slot)
            .role(Role::Button)
            .access_label(format!("{} {}", self.options.remove, notice.title))
            .cursor(Cursor::Pointer)
            .absolute()
            .right(10.)
            .style(|s| {
                s.inset.top = LengthPercentageAuto::Percent(0.5);
                s.margin.top = LengthPercentageAuto::Length(-14.);
            })
            .size(28.)
            .rounded_full()
            .hover_bg(theme.pressed)
            .opacity(0.)
            .transition(SHOW)
            .on_click(move |ui, _| {
                // It shows under a pointer alone. A finger throws the notification away.
                if ui.pointer_is_finger() { taken.press(ui, key) } else { taken.take_for_user(ui, key, 1.) }
            });
        let swap = move |ui: &mut Ui, shows: bool| {
            if let (Some(time), Some(cross)) = (time_slot.get(), cross_slot.get()) {
                ui.set_opacity(time, if shows { 0. } else { 1. });
                ui.set_opacity(cross, if shows { 1. } else { 0. });
            }
        };
        let heard = [&notice.title, &notice.words, &notice.time].map(|s| s.as_str());
        let heard: Vec<&str> = heard.into_iter().filter(|s| !s.is_empty()).collect();
        let inner = div()
            .slot(&card.inner)
            .absolute()
            .left(0.)
            .right(0.)
            .top(0.)
            .flex_row()
            .items_center()
            .gap(13.)
            .min_h(SIGN + 24.)
            .px(14.)
            .py(12.)
            .children(sign)
            .child(words)
            .child(time)
            .child(cross)
            // Other words may take more lines.
            .child(on_size(move |ui, _| sized.wake(ui)));
        let shadow = |share, y, blur, spread| Shadow::new(Color::BLACK.opacity(share), point(0., y), blur, spread);
        // On a dark page no shadow tells one from the next.
        let edge = Shadow::new(theme.border.opacity(0.7), point(0., 0.), 0., 1.);
        div()
            .key(Rc::as_ptr(card) as usize)
            .slot(&card.node)
            .role(Role::ListItem)
            .access_label(heard.join(", "))
            .focusable()
            // Tab stops at the latest one, and the arrow keys go to the others.
            .tab_index(if index == 0 { 0 } else { -1 })
            .cursor(Cursor::Pointer)
            .absolute()
            .left(0.)
            .right(0.)
            .top(0.)
            .h(0.)
            // The later ones lie under the earlier ones.
            .z_index(-(index.min(1000) as i16))
            .rounded(theme.radius + 12.)
            .overflow_hidden()
            .bg(theme.surface)
            .text_size(theme.text_size)
            .shadows([edge, shadow(0.05, 2., 4., 0.), shadow(0.1, 12., 28., -10.)])
            .focus_ring(theme.focus, 2., 2.)
            .opacity(0.)
            .child(inner)
            .on_hover(move |ui, _, over| swap(ui, over))
            .on_click(move |ui, _| pressed.press(ui, key))
            .on_drag(move |ui, _, event| dragged.drag(ui, key, &event))
    }
}

impl Lasting for State {
    /// Another pile has other notifications.
    fn fits(&self, next: &Self) -> bool {
        std::ptr::eq(self, next)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}
