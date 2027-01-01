//! Toasts: short messages that come in a corner of the window and go by themselves. Several lie on each other as a pile.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, Display};
use organza::{
    Canvas, Color, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, NodeId, Overlay, Role, Slot, Ui, canvas, div,
    point, text,
};

use crate::Theme;
use crate::callout::{SIGN, Tone, sign};
use crate::effects::follow::{Moves, Spring, run};

/// The space between the messages and the edges of the window.
const MARGIN: f32 = 24.;
/// The width of a message, where the window has room for it.
const WIDTH: f32 = 356.;
/// The most messages that go by themselves at a time, one more takes the place of the oldest, and how many the pile shows.
const MOST: usize = 3;
/// How far a message in the pile looks out over the one before it, and how much smaller it is.
const PEEK: f32 = 10.;
const SMALLER: f32 = 0.05;
/// The space between two messages when the pile is spread.
const APART: f32 = 10.;
/// How far below its place a message begins and ends.
const BELOW: f32 = 28.;
/// How far a message is pulled to the right until it goes.
const PULLED: f32 = 80.;
/// How long a message stays.
const STAY: Duration = Duration::from_secs(5);
/// How long a message with something to press stays.
const STAY_TO_PRESS: Duration = Duration::from_secs(10);
/// How long the oldest message stays after the pointer or the focus left the pile, and how much longer each next one does.
const LINGER: Duration = Duration::from_secs(2);
const LATER: Duration = Duration::from_millis(300);
/// How fast the messages move.
const QUICK: f32 = 15.;

type Act = Box<dyn FnOnce(&mut Ui)>;

/// A message for [`Toasts::add`]: what it says, and how long it stays.
///
/// ```
/// use organza_widgets::{Toast, Tone};
///
/// let toast = Toast::new("The build failed")
///     .words("Two tests of `parser` do not pass.")
///     .tone(Tone::Danger)
///     .action("Try again", |_| println!("again"))
///     .stays();
/// # let _ = toast;
/// ```
pub struct Toast {
    title: String,
    words: String,
    tone: Option<Tone>,
    act: Option<(String, Act)>,
    stays: bool,
}

impl Toast {
    /// A message that says `title`.
    pub fn new(title: impl Into<String>) -> Toast {
        Toast { title: title.into(), words: String::new(), tone: None, act: None, stays: false }
    }

    /// More words under the title, in the muted colour.
    pub fn words(mut self, words: impl Into<String>) -> Toast {
        self.words = words.into();
        self
    }

    /// Puts the sign of `tone` before it, such as a check mark for [`Tone::Success`].
    pub fn tone(mut self, tone: Tone) -> Toast {
        self.tone = Some(tone);
        self
    }

    /// A button with this `word` at its end, such as "Undo". A press on it calls `run` and lets the message go. The
    /// message stays for ten seconds and not for five.
    pub fn action(mut self, word: impl Into<String>, run: impl FnOnce(&mut Ui) + 'static) -> Toast {
        self.act = Some((word.into(), Box::new(run)));
        self
    }

    /// Keeps it until the user presses it, for what must not be missed. Without an action it takes the focus with Tab
    /// itself, and Enter lets it go.
    pub fn stays(mut self) -> Toast {
        self.stays = true;
        self
    }

    /// How long it stays. None for one that does not go by itself.
    fn stay(&self) -> Option<Duration> {
        let stay = if self.act.is_some() { STAY_TO_PRESS } else { STAY };
        (!self.stays).then_some(stay)
    }
}

/// What a screen reader says of a message.
fn said(title: &str, words: &str) -> String {
    if words.is_empty() { title.to_string() } else { format!("{title}. {words}") }
}

/// Shows short messages in the bottom right corner, such as "Saved". Make one
/// for a window with [`Theme::toasts`] and keep it: clones show their messages
/// in the same corner.
///
/// Several messages lie on each other, the newest in front. Under the pointer, or with the focus on one of them, the pile
/// spreads and none goes. At most three that go by themselves are there at a time. A press on a message lets it go, and so
/// does a pull to the right.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Theme, Toast, Tone};
///
/// let theme = Theme::light();
/// let toasts = theme.toasts();
/// let say = toasts.clone();
/// let page = div().child(theme.button("Save").on_click(move |ui, _| say.show(ui, "Saved")));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// toasts.show_with(&mut ui, "Message deleted", "Undo", |_| {});
/// let task = toasts.task(&mut ui, "Sending 3 photos");
/// task.say(&mut ui, "1 of 3");
/// task.end(&mut ui, Toast::new("3 photos are sent").tone(Tone::Success));
/// ```
#[derive(Clone)]
pub struct Toasts(Rc<Corner>);

struct Corner {
    /// The look of the messages to come.
    theme: RefCell<Rc<Theme>>,
    /// The pile that took the last message.
    pile: RefCell<Option<Rc<Pile>>>,
}

/// The messages in one overlay.
#[derive(Default)]
struct Pile {
    node: Slot,
    /// The newest is the first.
    messages: RefCell<Vec<Rc<Message>>>,
    is_hovered: Cell<bool>,
    is_focused: Cell<bool>,
    moves: Moves,
}

struct Message {
    theme: Rc<Theme>,
    frame: Slot,
    /// What is in the frame, with the height that it wants.
    content: Slot,
    words: Slot,
    title: RefCell<String>,
    place: Cell<Place>,
    /// How long it stays. None for one that does not go by itself.
    stay: Cell<Option<Duration>>,
    is_task: Cell<bool>,
    goes: Cell<bool>,
    /// Whether the pointer has pulled it, so that the click at the end does nothing.
    is_pulled: Cell<bool>,
}

/// A message and the pile that it is in.
type Placed = (Rc<Pile>, Rc<Message>);

/// Where a message is and how it looks.
#[derive(Clone, Copy, Default)]
struct Place {
    /// How far to the right it was pulled.
    x: Spring,
    /// How high its upper edge is over the bottom of the pile.
    top: Spring,
    height: Spring,
    scale: Spring,
    /// How much of it is seen, from 0 to 1.
    seen: Spring,
}

impl Place {
    fn each(&mut self, mut f: impl FnMut(&mut Spring, f32)) {
        let near = [(&mut self.x, 0.1), (&mut self.top, 0.1), (&mut self.height, 0.1)];
        near.into_iter().for_each(|(spring, near)| f(spring, near));
        [&mut self.scale, &mut self.seen].into_iter().for_each(|spring| f(spring, 0.002));
    }
}

impl Message {
    fn new(theme: Rc<Theme>, is_task: bool) -> Message {
        Message {
            theme,
            frame: Slot::default(),
            content: Slot::default(),
            words: Slot::default(),
            title: RefCell::default(),
            place: Cell::default(),
            stay: Cell::default(),
            is_task: Cell::new(is_task),
            goes: Cell::default(),
            is_pulled: Cell::default(),
        }
    }

    fn change(&self, f: impl FnOnce(&mut Place)) {
        let mut place = self.place.get();
        f(&mut place);
        self.place.set(place);
    }

    /// The height that it wants, with its border.
    fn wants(&self, ui: &Ui) -> f32 {
        self.content.get().and_then(|id| ui.layout_size(id)).map_or(0., |size| size.h + 2.)
    }

    /// Draws it where it is now.
    fn draw(&self, ui: &mut Ui) {
        let Some(frame) = self.frame.get() else { return };
        let place = self.place.get();
        let (height, scale) = (place.height.now, place.scale.now);
        if ui.style(frame).is_some_and(|s| s.size.height != Dimension::Length(height)) {
            ui.set_style(frame, |s| s.size.height = Dimension::Length(height));
        }
        ui.set_paint(frame, |p| {
            // Its lower edge lies at the bottom of the pile, and it gets smaller about its middle.
            p.transform.translate = point(place.x.now, height * (1. + scale) / 2. - place.top.now);
            p.transform.scale = scale;
            p.opacity = (place.seen.now * (1. - place.x.now.abs() / WIDTH)).clamp(0., 1.);
        });
    }
}

impl Pile {
    fn is_held(&self) -> bool {
        self.is_hovered.get() || self.is_focused.get()
    }

    /// The messages that stay, the newest first.
    fn staying(&self) -> Vec<Rc<Message>> {
        self.messages.borrow().iter().filter(|message| !message.goes.get()).cloned().collect()
    }

    /// Stops the time of the messages while the pile is held, and starts it again after that.
    fn turn(self: &Rc<Self>, ui: &mut Ui) {
        for (i, message) in self.staying().iter().rev().enumerate() {
            let Some(frame) = message.frame.get() else { continue };
            if self.is_held() {
                ui.stop_timer(frame);
            } else if message.stay.get().is_some() {
                self.wait(ui, message, LINGER + LATER * i as u32);
            }
        }
        self.arrange(ui);
    }

    /// Lets the message go after `wait`.
    fn wait(self: &Rc<Self>, ui: &mut Ui, message: &Rc<Message>, wait: Duration) {
        let (pile, going) = (self.clone(), message.clone());
        message.frame.get().into_iter().for_each(|id| {
            let going = going.clone();
            let pile = pile.clone();
            ui.after(id, wait, move |ui, _| pile.dismiss(ui, &going));
        });
    }

    /// Lets a message go. It is gone once it is out of sight.
    fn dismiss(self: &Rc<Self>, ui: &mut Ui, message: &Rc<Message>) {
        if message.goes.replace(true) {
            return;
        }
        message.change(|place| {
            place.seen.aim = 0.;
            if place.x.now > 0. { place.x.aim = WIDTH } else { place.top.aim -= BELOW }
        });
        if let Some(frame) = message.frame.get() {
            ui.stop_timer(frame);
            ui.set_access(frame, |a| a.hidden = true);
        }
        self.arrange(ui);
    }

    /// Finds the place of each message and has them move there.
    fn arrange(self: &Rc<Self>, ui: &mut Ui) {
        let Some(node) = self.node.get().filter(|&id| ui.is_live(id)) else { return };
        ui.layout();
        let staying = self.staying();
        let front = staying.first().map_or(0., |first| first.wants(ui));
        let (mut below, is_spread) = (0., self.is_held());
        for (i, message) in staying.iter().enumerate() {
            let (height, back) = (message.wants(ui), i as f32);
            message.change(|place| {
                if is_spread {
                    place.top.aim = below + height;
                    (place.height.aim, place.scale.aim, place.seen.aim) = (height, 1., 1.);
                } else {
                    place.top.aim = front + back * PEEK;
                    (place.height.aim, place.scale.aim) = (height.min(front), 1. - back * SMALLER);
                    place.seen.aim = if i < MOST { 1. } else { 0. };
                }
            });
            below += height + APART;
        }
        let height = if is_spread {
            below - APART
        } else {
            front + staying.len().clamp(1, MOST).saturating_sub(1) as f32 * PEEK
        };
        // The pointer is over the pile between two messages too.
        ui.set_style(node, |s| s.size.height = Dimension::Length(height.max(0.)));
        let pile = self.clone();
        run(ui, node, &self.moves, move |ui, node, secs| pile.step(ui, node, secs));
    }

    fn step(&self, ui: &mut Ui, node: NodeId, secs: Option<f32>) -> bool {
        let mut moves = false;
        let messages = self.messages.borrow().clone();
        for message in &messages {
            let mut rests = true;
            message.change(|place| {
                place.each(|spring, near| {
                    match secs {
                        Some(secs) => spring.step(secs, QUICK, 1.),
                        None => spring.jump(),
                    }
                    rests &= spring.rests(near);
                });
            });
            message.draw(ui);
            if message.goes.get() && message.place.get().seen.now < 0.01 {
                self.messages.borrow_mut().retain(|other| !Rc::ptr_eq(other, message));
                message.frame.get().into_iter().for_each(|id| ui.remove(id));
            } else {
                moves |= !rests;
            }
        }
        if self.messages.borrow().is_empty() {
            ui.close_overlay(node);
            return false;
        }
        moves
    }

    /// The pointer pulls a message to the right, and it goes when it is far enough.
    fn pull(self: &Rc<Self>, ui: &mut Ui, message: &Rc<Message>, from: &Cell<f32>, event: DragEvent) {
        let x = event.pos.x - from.get();
        match event.phase {
            DragPhase::Start => {
                from.set(event.pos.x);
                message.is_pulled.set(false);
                message.content.get().into_iter().for_each(|id| ui.stop_timer(id));
            }
            DragPhase::Move => {
                message.is_pulled.set(message.is_pulled.get() || x.abs() > 4.);
                if message.is_pulled.get() {
                    // To the left it gives way only a little.
                    message.change(|place| place.x = Spring::at(if x < 0. { x / 8. } else { x }));
                    message.draw(ui);
                }
            }
            DragPhase::End if x > PULLED => self.dismiss(ui, message),
            DragPhase::End => {
                // The click that may follow comes at once. The timer of the frame is the time that it stays.
                let pulled = message.clone();
                message.content.get().into_iter().for_each(|id| {
                    let pulled = pulled.clone();
                    ui.after(id, Duration::ZERO, move |_, _| pulled.is_pulled.set(false));
                });
                message.change(|place| place.x.aim = 0.);
                self.arrange(ui);
            }
        }
    }
}

impl Theme {
    /// The messages of a window, with the look of this theme. See [`Toasts`].
    pub fn toasts(&self) -> Toasts {
        Toasts(Rc::new(Corner { theme: RefCell::new(Rc::new(self.clone())), pile: RefCell::default() }))
    }
}

impl Toasts {
    /// Gives the messages to come the look of `theme`, such as when the app goes from light to dark. Those that are on the
    /// page stay as they are.
    pub fn set_theme(&self, theme: &Theme) {
        self.0.theme.replace(Rc::new(theme.clone()));
    }

    /// Shows `message` for five seconds.
    pub fn show(&self, ui: &mut Ui, message: &str) {
        self.add(ui, Toast::new(message));
    }

    /// Shows `message` for ten seconds with a `word` to press after it, such as
    /// "Undo". A press on that word calls `run` and lets the message go.
    pub fn show_with(&self, ui: &mut Ui, message: &str, word: &str, run: impl FnOnce(&mut Ui) + 'static) {
        self.add(ui, Toast::new(message).action(word, run));
    }

    /// Shows `toast`, which may have a sign, a title with words under it and a button. See [`Toast`].
    pub fn add(&self, ui: &mut Ui, toast: Toast) {
        self.put(ui, toast, false);
    }

    /// Shows a message with a spinner for something that goes on, such as an upload. It stays until you
    /// [`end`](ToastTask::end) it with another message, which takes its place.
    pub fn task(&self, ui: &mut Ui, title: &str) -> ToastTask {
        ToastTask { toasts: self.clone(), at: Rc::new(RefCell::new(Some(self.put(ui, Toast::new(title), true)))) }
    }

    fn put(&self, ui: &mut Ui, toast: Toast, is_task: bool) -> Placed {
        let pile = self.pile(ui);
        let message = Rc::new(Message::new(self.0.theme.borrow().clone(), is_task));
        let passing = pile.staying().into_iter().filter(|old| old.stay.get().is_some()).skip(MOST - 1);
        if !is_task {
            passing.for_each(|old| pile.dismiss(ui, &old));
        }
        let frame = self.frame(&pile, &message);
        if let Some(frame) = pile.node.get().and_then(|node| ui.append(node, frame)) {
            self.fill(ui, &pile, &message, toast);
            ui.layout();
            let height = message.wants(ui);
            message.change(|place| {
                place.top = Spring::at(height - BELOW);
                (place.height, place.scale) = (Spring::at(height), Spring::at(1.));
            });
            message.draw(ui);
            pile.messages.borrow_mut().insert(0, message.clone());
            debug_assert!(ui.is_live(frame));
        }
        pile.arrange(ui);
        (pile, message)
    }

    /// The pile that takes the next message. It lies over a dialog that opened after the last one.
    fn pile(&self, ui: &mut Ui) -> Rc<Pile> {
        let last = ui.overlays().last().copied();
        if let Some(pile) = self.0.pile.borrow().as_ref().filter(|pile| last.is_some() && pile.node.get() == last) {
            return pile.clone();
        }
        let pile = Rc::new(Pile::default());
        let (hover, focus) = (pile.clone(), pile.clone());
        let el = div()
            .slot(&pile.node)
            .absolute()
            .right(MARGIN)
            .bottom(MARGIN)
            .w((ui.viewport().w - 2. * MARGIN).clamp(0., WIDTH))
            .on_hover(move |ui, _, on| {
                hover.is_hovered.set(on);
                hover.turn(ui);
            })
            .on_focus_visible(move |ui, _, on| {
                focus.is_focused.set(on);
                focus.turn(ui);
            });
        ui.open_overlay(el, Overlay::default());
        self.0.pile.replace(Some(pile.clone()));
        pile
    }

    /// The box of a message, with nothing in it.
    fn frame(&self, pile: &Rc<Pile>, message: &Rc<Message>) -> El {
        let theme = &message.theme;
        let content = div().slot(&message.content).flex_shrink_0().flex_row().items_center().gap(12.).px(14.).py(12.);
        let (clicked, clicks) = (pile.clone(), message.clone());
        let (pulled, pulls, from) = (pile.clone(), message.clone(), Cell::new(0.));
        div()
            .slot(&message.frame)
            .role(Role::Status)
            .absolute()
            .left(0.)
            .right(0.)
            .bottom(0.)
            .flex_col()
            .overflow_hidden()
            .rounded(theme.radius + 4.)
            .border(1.)
            .border_color(theme.border)
            .bg(theme.surface)
            .shadow(Color::BLACK.opacity(0.16), point(0., 6.), 18., -2.)
            .text_size(theme.text_size)
            .text_color(theme.text)
            .opacity(0.)
            .focusable()
            .focus_ring(theme.focus, 2., 2.)
            .on_drag(move |ui, _, event| pulled.pull(ui, &pulls, &from, event))
            .on_click(move |ui, _| {
                if !clicks.is_pulled.take() && !clicks.is_task.get() {
                    clicked.dismiss(ui, &clicks);
                }
            })
            .child(content)
    }

    /// Has `message` say what `toast` does, and starts its time.
    fn fill(&self, ui: &mut Ui, pile: &Rc<Pile>, message: &Rc<Message>, toast: Toast) {
        let (Some(frame), Some(content)) = (message.frame.get(), message.content.get()) else { return };
        let theme = &message.theme;
        ui.clear_children(content);
        ui.set_access(frame, |a| a.label = Some(said(&toast.title, &toast.words)));
        ui.set_tab_index(frame, if toast.stays && toast.act.is_none() { 0 } else { -1 });
        message.title.replace(toast.title.clone());
        let stay = toast.stay().filter(|_| !message.is_task.get());
        let mark = if message.is_task.get() {
            Some(theme.spinner().access_hidden())
        } else {
            toast.tone.map(|tone| {
                let ink = theme.ink(tone);
                canvas(move |c: &mut Canvas| sign(c, tone, ink)).access_hidden().flex_shrink_0().size(SIGN + 2.)
            })
        };
        let title =
            text(toast.title).when(!toast.words.is_empty() || mark.is_some(), |el| el.font_weight(FONT_SEMIBOLD));
        let words = text(&*toast.words).slot(&message.words).text_size(theme.text_size * 0.87).text_color(theme.muted);
        let words = words.tabular_numbers().when(toast.words.is_empty(), El::hidden);
        let said = div().flex_1().min_w_0().flex_col().gap(2.).child(title).child(words);
        let act = toast.act.map(|(word, run)| {
            let (mut run, pile, message) = (Some(run), pile.clone(), message.clone());
            text(word)
                .role(Role::Button)
                .focusable()
                .cursor(Cursor::Pointer)
                .flex_shrink_0()
                .whitespace_nowrap()
                .font_weight(FONT_SEMIBOLD)
                .text_size(theme.text_size * 0.87)
                .px(10.)
                .py(4.)
                .rounded(theme.round())
                .bg(theme.main().0)
                .text_color(theme.main().1)
                .focus_ring(theme.focus, 2., 2.)
                .on_click(move |ui, _| {
                    if let Some(run) = run.take() {
                        run(ui);
                    }
                    pile.dismiss(ui, &message);
                })
        });
        for el in mark.into_iter().chain([said]).chain(act) {
            ui.append(content, el);
        }
        message.stay.set(stay);
        if let Some(stay) = stay.filter(|_| !pile.is_held()) {
            pile.wait(ui, message, stay);
        }
    }
}

/// The message of something that goes on, which [`Toasts::task`] shows. Clones are the same message.
#[derive(Clone)]
pub struct ToastTask {
    toasts: Toasts,
    /// The message, until the task has ended.
    at: Rc<RefCell<Option<Placed>>>,
}

impl ToastTask {
    /// Shows `words` under the title, such as "2 of 3".
    pub fn say(&self, ui: &mut Ui, words: &str) {
        let Some((pile, message)) = self.at.borrow().clone() else { return };
        let Some(node) = message.words.get().filter(|&id| ui.is_live(id)) else { return };
        ui.set_text(node, words);
        if let Some(frame) = message.frame.get() {
            ui.set_access(frame, |a| a.label = Some(said(&message.title.borrow(), words)));
        }
        let is_hidden = ui.style(node).is_some_and(|s| s.display == Display::None);
        if is_hidden != words.is_empty() {
            let display = if words.is_empty() { Display::None } else { Display::Block };
            ui.set_style(node, |s| s.display = display);
            pile.arrange(ui);
        }
    }

    /// Ends the task: `toast` takes the place of its message, and goes as any other one does. Once it has ended, this does
    /// nothing.
    pub fn end(&self, ui: &mut Ui, toast: Toast) {
        let Some((pile, message)) = self.at.borrow_mut().take() else { return };
        message.is_task.set(false);
        if message.goes.get() || message.frame.get().is_none_or(|id| !ui.is_live(id)) {
            // The user has pulled it away, or its overlay was closed from outside.
            return self.toasts.add(ui, toast);
        }
        self.toasts.fill(ui, &pile, &message, toast);
        pile.arrange(ui);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::Role;

    use super::*;
    use crate::test_support::*;

    /// Runs the frames that the platform would until `to`: those that are asked for, and those that wait for their time.
    fn run_until(ui: &mut Ui, from: &mut Instant, to: Instant) {
        while *from < to {
            let next = if ui.wants_frame() { Some(*from + Duration::from_millis(50)) } else { ui.next_wake() };
            *from = next.map_or(to, |at| at.min(to));
            ui.start_frame(*from);
            ui.prepare();
        }
    }

    fn messages(ui: &Ui) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Status).map(|n| n.label).collect()
    }

    fn started() -> (Ui, Toasts, Instant) {
        let mut ui = ui_with(div().size_full());
        let now = Instant::now();
        ui.start_frame(now);
        (ui, Theme::light().toasts(), now)
    }

    #[test]
    fn a_message_goes_by_itself_and_nothing_runs_while_it_stays() {
        let (mut ui, toasts, start) = started();
        toasts.show(&mut ui, "Saved");
        let mut now = start;
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        assert_eq!(messages(&ui), ["Saved"]);
        assert!(!ui.wants_frame(), "it has come and rests");
        assert_eq!(ui.next_wake(), Some(start + STAY), "nothing wakes the program before its time is over");
        run_until(&mut ui, &mut now, start + STAY + Duration::from_secs(1));
        assert!(messages(&ui).is_empty() && ui.overlays().is_empty());
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn it_stays_under_the_pointer_and_goes_two_seconds_after_it() {
        let (mut ui, toasts, start) = started();
        toasts.show(&mut ui, "Saved");
        let mut now = start;
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let toast = ui.children(ui.overlays()[0])[0];
        let over = centre(&ui, toast);
        move_to(&mut ui, over);
        run_until(&mut ui, &mut now, start + STAY * 4);
        assert_eq!(messages(&ui), ["Saved"]);
        move_to(&mut ui, point(5., 5.));
        run_until(&mut ui, &mut now, start + STAY * 4 + LINGER + Duration::from_secs(1));
        assert!(messages(&ui).is_empty());
    }

    #[test]
    fn a_fourth_message_takes_the_place_of_the_oldest() {
        let (mut ui, toasts, _) = started();
        for message in ["one", "two", "three", "four"] {
            toasts.show(&mut ui, message);
        }
        ui.prepare();
        assert_eq!(messages(&ui), ["two", "three", "four"]);
        let column = ui.bounds(ui.overlays()[0]).unwrap();
        assert_eq!((column.x + column.w, column.y + column.h), (400. - MARGIN, 300. - MARGIN));
    }

    #[test]
    fn its_word_runs_once_and_lets_it_go() {
        let (mut ui, toasts, start) = started();
        let log = Log::default();
        let l = log.clone();
        toasts.show_with(&mut ui, "Deleted", "Undo", move |_| l.borrow_mut().push("undo"));
        let mut now = start;
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let undo = ui.access_tree().into_iter().find(|n| n.role == Role::Button).expect("it is listed");
        assert_eq!(undo.label, "Undo");
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(undo.id), "Tab reaches it");
        run_until(&mut ui, &mut now, start + STAY_TO_PRESS * 2);
        assert!(ui.is_live(undo.id), "it stays while it has the focus");
        key(&mut ui, "enter");
        key(&mut ui, "enter");
        assert_eq!(*log.borrow(), ["undo"]);
        let end = now + Duration::from_secs(1);
        run_until(&mut ui, &mut now, end);
        assert!(!ui.is_live(undo.id));
    }

    #[test]
    fn it_comes_over_a_dialog_and_leaves_the_dialog_open() {
        let (mut ui, toasts, start) = started();
        toasts.show(&mut ui, "Before");
        let dialog = Theme::light().open_dialog(&mut ui, div().h(20.));
        toasts.show(&mut ui, "Saved");
        ui.prepare();
        assert_eq!(messages(&ui), ["Saved"], "what lies under a dialog is not heard");
        let mut now = start;
        run_until(&mut ui, &mut now, start + STAY + Duration::from_secs(1));
        assert_eq!(ui.overlays(), [dialog]);
    }

    #[test]
    fn with_reduced_motion_it_stays_as_long() {
        let (mut ui, toasts, start) = started();
        ui.set_reduced_motion(true);
        toasts.show(&mut ui, "Saved");
        ui.prepare();
        let mut now = start;
        run_until(&mut ui, &mut now, start + STAY - Duration::from_millis(10));
        assert_eq!(messages(&ui), ["Saved"]);
        run_until(&mut ui, &mut now, start + STAY + Duration::from_millis(100));
        assert!(messages(&ui).is_empty());
    }

    /// Where the messages are drawn, the oldest first.
    fn drawn(ui: &Ui) -> Vec<organza::Rect> {
        let frames = ui.children(ui.overlays()[0]);
        frames.into_iter().map(|id| ui.drawn_bounds(id).unwrap()).collect()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.6
    }

    #[test]
    fn messages_lie_on_each_other_and_spread_under_the_pointer() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        toasts.add(&mut ui, Toast::new("One").words("with words, so that it is higher than the others"));
        toasts.show(&mut ui, "Two");
        toasts.show(&mut ui, "Three");
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let [one, two, three] = drawn(&ui)[..] else { panic!("three messages") };
        assert!(near(two.y, three.y - PEEK) && near(one.y, three.y - 2. * PEEK), "{one:?} {two:?} {three:?}");
        assert!(one.w < two.w && two.w < three.w);
        assert!(one.y + one.h < three.y + three.h, "a higher one does not look out below");
        move_to(&mut ui, point(three.x + 20., three.y + 10.));
        run_until(&mut ui, &mut now, start + Duration::from_secs(2));
        let [one, two, three] = drawn(&ui)[..] else { panic!("three messages") };
        assert!(near(two.y + two.h, three.y - APART) && near(one.y + one.h, two.y - APART));
        assert!(near(one.w, three.w) && one.h > three.h);
        assert!(!ui.wants_frame(), "it rests while it is spread");
        // Between two messages the pointer is over the pile.
        move_to(&mut ui, point(three.x + 20., three.y - APART / 2.));
        run_until(&mut ui, &mut now, start + STAY * 3);
        assert_eq!(messages(&ui).len(), 3);
        move_to(&mut ui, point(5., 5.));
        let left = now;
        run_until(&mut ui, &mut now, left + LINGER + LATER / 2);
        assert_eq!(messages(&ui).len(), 2, "the oldest goes first");
        run_until(&mut ui, &mut now, left + LINGER + LATER * 4);
        assert!(messages(&ui).is_empty());
    }

    #[test]
    fn a_task_stays_until_its_end_and_then_goes_as_any_other() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        let task = toasts.task(&mut ui, "Sending");
        for message in ["one", "two", "three", "four"] {
            toasts.show(&mut ui, message);
        }
        task.say(&mut ui, "2 of 3");
        run_until(&mut ui, &mut now, start + STAY * 3);
        assert_eq!(messages(&ui), ["Sending. 2 of 3"]);
        let frame = ui.children(ui.overlays()[0])[0];
        click_on(&mut ui, frame);
        move_to(&mut ui, point(5., 5.));
        assert_eq!(messages(&ui).len(), 1, "a press does not hide what goes on");
        task.end(&mut ui, Toast::new("Sent").tone(Tone::Success));
        task.end(&mut ui, Toast::new("Twice"));
        task.say(&mut ui, "3 of 3");
        ui.prepare();
        assert_eq!(messages(&ui), ["Sent"]);
        assert_eq!(ui.children(ui.overlays()[0]), [frame], "it is the same message");
        let ended = now;
        run_until(&mut ui, &mut now, ended + STAY + Duration::from_secs(1));
        assert!(ui.overlays().is_empty());
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_new_theme_is_for_the_messages_to_come() {
        let (mut ui, toasts, _) = started();
        let task = toasts.task(&mut ui, "Sending");
        toasts.set_theme(&Theme::dark());
        toasts.show_with(&mut ui, "Night", "Undo", |_| {});
        ui.prepare();
        let look = |ui: &Ui, said: &str| {
            let frame = ui.access_tree().into_iter().find(|node| node.label == said).unwrap().id;
            let act = child(ui, child(ui, frame, 0), 1);
            [frame, act].map(|id| ui.paint(id).unwrap().bg)
        };
        let (light, dark) = (Theme::light(), Theme::dark());
        assert_eq!(look(&ui, "Night"), [dark.surface, dark.accent]);
        // The end of a task is as readable on its message as its beginning was.
        task.end(&mut ui, Toast::new("Sent").action("Undo", |_| {}));
        ui.prepare();
        assert_eq!(look(&ui, "Sent"), [light.surface, light.accent]);
    }

    #[test]
    fn a_pull_to_the_right_lets_a_message_go_and_a_short_one_does_not() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        toasts.show(&mut ui, "Saved");
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let at = centre(&ui, ui.children(ui.overlays()[0])[0]);
        for (by, stays) in [(PULLED / 2., 1), (PULLED + 10., 0)] {
            press(&mut ui, at);
            move_to(&mut ui, point(at.x + by, at.y));
            assert!(near(drawn(&ui)[0].x, MARGIN + by), "it follows the pointer: {:?}", drawn(&ui));
            release(&mut ui, point(at.x + by, at.y));
            assert_eq!(messages(&ui).len(), stays);
            let later = now + Duration::from_secs(1);
            run_until(&mut ui, &mut now, later);
        }
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_task_that_ends_while_its_message_is_pulled_away_shows_its_end() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        let task = toasts.task(&mut ui, "Sending");
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let at = centre(&ui, ui.children(ui.overlays()[0])[0]);
        press(&mut ui, at);
        move_to(&mut ui, point(at.x + PULLED + 10., at.y));
        release(&mut ui, point(at.x + PULLED + 10., at.y));
        let soon = now + Duration::from_millis(50);
        run_until(&mut ui, &mut now, soon);
        task.end(&mut ui, Toast::new("Sent").stays());
        let later = now + Duration::from_secs(1);
        run_until(&mut ui, &mut now, later);
        assert_eq!(messages(&ui), ["Sent"]);
    }

    #[test]
    fn a_short_pull_that_ends_beside_the_message_leaves_enter_as_it_was() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        toasts.add(&mut ui, Toast::new("No room").stays());
        run_until(&mut ui, &mut now, start + Duration::from_secs(1));
        let at = centre(&ui, ui.children(ui.overlays()[0])[0]);
        press(&mut ui, at);
        move_to(&mut ui, point(at.x + PULLED / 2., 5.));
        release(&mut ui, point(at.x + PULLED / 2., 5.));
        let later = now + Duration::from_secs(1);
        run_until(&mut ui, &mut now, later);
        assert_eq!((messages(&ui).len(), ui.next_wake()), (1, None));
        key(&mut ui, "enter");
        let later = now + Duration::from_secs(1);
        run_until(&mut ui, &mut now, later);
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn one_that_stays_goes_with_enter_and_not_for_a_newer_one() {
        let (mut ui, toasts, start) = started();
        let mut now = start;
        toasts.add(&mut ui, Toast::new("No room").tone(Tone::Warning).stays());
        for message in ["one", "two", "three"] {
            toasts.show(&mut ui, message);
        }
        run_until(&mut ui, &mut now, start + STAY * 4);
        assert_eq!(messages(&ui), ["No room"]);
        tab(&mut ui);
        key(&mut ui, "enter");
        let later = now + Duration::from_secs(1);
        run_until(&mut ui, &mut now, later);
        assert!(ui.overlays().is_empty());
    }
}
