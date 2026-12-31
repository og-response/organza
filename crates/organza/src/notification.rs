//! Notifications: short messages that the system shows outside of the window.
//! A handler asks with [`Ui::notify`], the platform shows them and says which one
//! was clicked with [`Ui::click_notification`].

use std::collections::VecDeque;

use crate::tree::Ui;

/// How many notifications are kept with what a click on them does. A system may keep one for days, and does not say
/// when it is gone. A click on an older one only shows the window.
const KEPT: usize = 100;

/// A message that the system shows outside of the window, and keeps in its list of them.
///
/// ```
/// use organza::Notification;
/// let done = Notification::new("The build is done").text("It took 4 minutes.").tag("build");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// What it is about, in a few words.
    pub title: String,
    /// The rest, in a line or two. It may be empty.
    pub text: String,
    /// Names what it is about for the program. A new notification takes the place of the last one with the same tag.
    pub tag: Option<String>,
}

impl Notification {
    /// A notification with this title and no text.
    pub fn new(title: impl Into<String>) -> Notification {
        Notification { title: title.into(), text: String::new(), tag: None }
    }

    /// Sets the text under the title.
    pub fn text(mut self, text: impl Into<String>) -> Notification {
        self.text = text.into();
        self
    }

    /// Takes the place of the last notification with this tag, if that is still there. Use it for news about one
    /// thing, such as "3 of 5 files", of which only the last matters.
    pub fn tag(mut self, tag: impl Into<String>) -> Notification {
        self.tag = Some(tag.into());
        self
    }
}

/// The number of a notification that the page asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NotificationId(u64);

type Clicked = Box<dyn FnOnce(&mut Ui)>;

/// One that was given to the platform, with what a click does.
struct Shown {
    id: NotificationId,
    tag: Option<String>,
    clicked: Clicked,
}

/// The notifications the page asked for.
#[derive(Default)]
pub(crate) struct Notifications {
    asked: u64,
    waiting: VecDeque<(NotificationId, Notification)>,
    shown: VecDeque<Shown>,
}

impl Ui {
    /// Has the system show a notification. A click on it brings the window to the front.
    ///
    /// The user decides whether the system shows it: macOS asks them at the first one, and every system has a setting
    /// for it. So say nothing in a notification alone. macOS shows them only for a program in an app bundle, as
    /// [the guide](https://github.com/og-response/organza/blob/main/docs/GUIDE.md#notifications) tells. In a headless run
    /// the test takes them, see [`Ui::take_notification`].
    pub fn notify(&mut self, notification: Notification) {
        let center = self.window.notifications.get_or_insert_default();
        center.asked += 1;
        if let Some(tag) = &notification.tag {
            center.waiting.retain(|(_, other)| other.tag.as_ref() != Some(tag));
            center.shown.retain(|other| other.tag.as_ref() != Some(tag));
        }
        center.waiting.push_back((NotificationId(center.asked), notification));
    }

    /// Like [`Ui::notify`], and runs `clicked` when the user clicks on it, once the window is in front. Nothing runs
    /// when they never do, or do so after the program ended.
    pub fn notify_with(&mut self, notification: Notification, clicked: impl FnOnce(&mut Ui) + 'static) {
        let tag = notification.tag.clone();
        self.notify(notification);
        let center = self.window.notifications.get_or_insert_default();
        let id = NotificationId(center.asked);
        if center.shown.len() == KEPT {
            center.shown.pop_front();
        }
        center.shown.push_back(Shown { id, tag, clicked: Box::new(clicked) });
    }

    /// For a platform crate: the next notification to show.
    pub fn take_notification(&mut self) -> Option<(NotificationId, Notification)> {
        self.window.notifications.as_deref_mut()?.waiting.pop_front()
    }

    /// For a platform crate: the user clicked on the notification `id`. The window is in front already.
    pub fn click_notification(&mut self, id: NotificationId) {
        if let Some(shown) = self.take_shown(id) {
            (shown.clicked)(self);
        }
    }

    /// For a platform crate: the notification `id` is gone, and nobody will click on it.
    pub fn end_notification(&mut self, id: NotificationId) {
        self.take_shown(id);
    }

    fn take_shown(&mut self, id: NotificationId) -> Option<Shown> {
        let shown = &mut self.window.notifications.as_deref_mut()?.shown;
        let at = shown.iter().position(|shown| shown.id == id)?;
        shown.remove(at)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::text::FakeText;
    use crate::{div, size};

    fn window() -> Ui {
        Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div())
    }

    #[test]
    fn a_click_runs_the_handler_of_its_notification_once() {
        let mut ui = window();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hear = |name: &'static str| {
            let heard = heard.clone();
            move |_: &mut Ui| heard.borrow_mut().push(name)
        };
        assert!(ui.take_notification().is_none());
        ui.notify_with(Notification::new("One").text("First"), hear("one"));
        ui.notify(Notification::new("Two"));
        ui.notify_with(Notification::new("Three"), hear("three"));
        let mut taken: Vec<_> = std::iter::from_fn(|| ui.take_notification()).collect();
        assert_eq!(taken.iter().map(|(_, n)| n.title.as_str()).collect::<Vec<_>>(), ["One", "Two", "Three"]);
        assert_eq!(taken.remove(0).1.text, "First");
        ui.end_notification(NotificationId(1));
        for id in [1, 2, 3, 3] {
            ui.click_notification(NotificationId(id));
        }
        assert_eq!(*heard.borrow(), ["three"], "the first one was gone, and the second has no handler");
    }

    #[test]
    fn a_new_one_takes_the_place_of_the_last_one_with_its_tag() {
        let mut ui = window();
        let heard = Rc::new(RefCell::new(Vec::new()));
        for (done, tag) in [(1, "copy"), (2, "copy"), (3, "mail")] {
            let heard = heard.clone();
            let about = Notification::new(format!("{done} of 3")).tag(tag);
            ui.notify_with(about, move |_| heard.borrow_mut().push(done));
        }
        let taken: Vec<_> = std::iter::from_fn(|| ui.take_notification()).collect();
        assert_eq!(taken.iter().map(|(_, n)| n.title.as_str()).collect::<Vec<_>>(), ["2 of 3", "3 of 3"]);
        ui.notify(Notification::new("Done").tag("copy"));
        (1..=4).for_each(|id| ui.click_notification(NotificationId(id)));
        assert_eq!(*heard.borrow(), [3], "the one without a handler took the place of the second");
    }

    #[test]
    fn only_so_many_handlers_are_kept_and_the_oldest_goes_first() {
        let mut ui = window();
        let heard = Rc::new(RefCell::new(Vec::new()));
        for number in 0..=KEPT {
            let heard = heard.clone();
            ui.notify_with(Notification::new("Mail"), move |_| heard.borrow_mut().push(number));
        }
        (1..=KEPT as u64 + 1).for_each(|id| ui.click_notification(NotificationId(id)));
        assert_eq!(*heard.borrow(), (1..=KEPT).collect::<Vec<_>>());
    }
}
