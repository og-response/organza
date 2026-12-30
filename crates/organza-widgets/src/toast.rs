//! Toasts: short messages that come in a corner of the window and go by themselves.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Color, Cursor, El, NodeId, Overlay, Role, Ui, div, point, text};

use crate::Theme;

/// The space between the messages and the edges of the window.
const MARGIN: f32 = 24.;
/// The most messages at a time. One more takes the place of the oldest.
const MOST: usize = 3;
/// How long a message stays.
const STAY: Duration = Duration::from_secs(5);
/// How long a message with something to press stays.
const STAY_TO_PRESS: Duration = Duration::from_secs(10);
/// How long a message stays after the pointer or the focus left it.
const LINGER: Duration = Duration::from_secs(2);
/// How long a message takes to come and to go.
const FADE: Duration = Duration::from_millis(160);

/// Shows short messages in the bottom right corner, such as "Saved". Make one
/// for a window with [`Theme::toasts`] and keep it: clones show their messages
/// in the same corner.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::Theme;
///
/// let theme = Theme::light();
/// let toasts = theme.toasts();
/// let say = toasts.clone();
/// let page = div().child(theme.button("Save").on_click(move |ui, _| say.show(ui, "Saved")));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// toasts.show_with(&mut ui, "Message deleted", "Undo", |_| {});
/// ```
#[derive(Clone)]
pub struct Toasts(Rc<Corner>);

struct Corner {
    theme: Theme,
    /// The overlay that holds the messages, while there are any.
    column: Cell<Option<NodeId>>,
}

/// What keeps a message from going.
#[derive(Default)]
struct Held {
    hovered: Cell<bool>,
    focused: Cell<bool>,
}

impl Held {
    /// Stops the time of the message while it is held, and starts it again after that.
    fn turn(&self, ui: &mut Ui, id: NodeId) {
        if self.hovered.get() || self.focused.get() {
            ui.stop_timer(id);
        } else {
            ui.after(id, LINGER, dismiss);
        }
    }
}

impl Theme {
    /// The messages of a window, with the look of this theme. See [`Toasts`].
    pub fn toasts(&self) -> Toasts {
        Toasts(Rc::new(Corner { theme: self.clone(), column: Cell::new(None) }))
    }
}

impl Toasts {
    /// Shows `message` for five seconds. It does not go while the pointer is over
    /// it, and a press on it lets it go. There are at most three at a time.
    pub fn show(&self, ui: &mut Ui, message: &str) {
        self.add(ui, message, None, STAY);
    }

    /// Shows `message` for ten seconds with a word to press after it, such as
    /// "Undo". A press on that word calls `run` and lets the message go.
    pub fn show_with(&self, ui: &mut Ui, message: &str, word: &str, run: impl FnOnce(&mut Ui) + 'static) {
        let mut run = Some(run);
        let act = text(word)
            .role(Role::Button)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_shrink_0()
            .whitespace_nowrap()
            .underline()
            .rounded(2.)
            .focus_ring(self.0.theme.focus, 2., 2.)
            .on_click(move |ui, word| {
                if let Some(run) = run.take() {
                    run(ui);
                }
                if let Some(toast) = ui.parent(word) {
                    dismiss(ui, toast);
                }
            });
        self.add(ui, message, Some(act), STAY_TO_PRESS);
    }

    fn add(&self, ui: &mut Ui, message: &str, act: Option<El>, stay: Duration) {
        let theme = &self.0.theme;
        let held = Rc::new(Held::default());
        let (hover, focus) = (held.clone(), held);
        let toast = div()
            .role(Role::Status)
            .flex_row()
            .items_center()
            .gap(16.)
            .max_w((ui.viewport().w - 2. * MARGIN).clamp(0., 360.))
            .px(14.)
            .py(10.)
            .rounded(theme.radius)
            .bg(theme.text)
            .text_size(theme.text_size)
            .text_color(theme.background)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .transition(FADE)
            .enter_from(|p| {
                p.opacity = 0.;
                p.transform.translate = point(0., 12.);
            })
            .on_hover(move |ui, id, over| {
                hover.hovered.set(over);
                hover.turn(ui, id);
            })
            .on_focus_visible(move |ui, id, on| {
                focus.focused.set(on);
                focus.turn(ui, id);
            })
            .on_click(dismiss)
            .child(text(message).min_w_0())
            .children(act);
        let column = self.column(ui);
        let older = ui.children(column);
        for &old in older.iter().take((older.len() + 1).saturating_sub(MOST)) {
            ui.remove(old);
        }
        if let Some(id) = ui.append(column, toast) {
            ui.after(id, stay, dismiss);
        }
    }

    /// The column that takes the next message. It lies over a dialog that opened after the last one.
    fn column(&self, ui: &mut Ui) -> NodeId {
        if let Some(id) = self.0.column.get().filter(|id| ui.overlays().last() == Some(id)) {
            return id;
        }
        let column = div().absolute().right(MARGIN).bottom(MARGIN).flex_col().items_end().gap(8.);
        let id = ui.open_overlay(column, Overlay::default());
        self.0.column.set(Some(id));
        id
    }
}

/// Lets a message fade, and then removes it.
fn dismiss(ui: &mut Ui, toast: NodeId) {
    ui.set_opacity(toast, 0.);
    let wait = if ui.reduced_motion() { Duration::ZERO } else { FADE };
    ui.after(toast, wait, |ui, toast| {
        let column = ui.parent(toast);
        ui.remove(toast);
        if let Some(column) = column.filter(|&c| ui.children(c).is_empty()) {
            ui.close_overlay(column);
        }
    });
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
}
