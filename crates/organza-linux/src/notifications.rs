//! Notifications, which a service of the desktop shows. A thread is on the bus from the first one on: the service may
//! take them away when the program that sent them leaves the bus, and it says there which one was clicked.

use std::collections::HashMap;
use std::io::{self, Read, Write};
#[cfg(target_os = "linux")]
use std::{
    collections::VecDeque,
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use organza::{Notification, NotificationId};

use crate::dbus::{Bus, Message, Value, unexpected};
#[cfg(target_os = "linux")]
use crate::sys::poll::{Wait, poll};

const SERVICE: &str = "org.freedesktop.Notifications";
const OBJECT: &str = "/org/freedesktop/Notifications";

/// The action of a click on the notification itself.
const CLICK: &str = "default";

/// What the service says of a notification.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Told {
    /// The user clicked on it. With the token the window may come to the front.
    Clicked(NotificationId, Option<String>),
    /// It is gone.
    Gone(NotificationId),
}

/// The notifications that the service has of this program.
#[derive(Default)]
struct Shown {
    /// The name of the program, by which the desktop finds its icon.
    program: String,
    /// Whether the service reads the text as markup. `None`: it was not asked yet.
    markup: Option<bool>,
    /// Each by the number that the service gave it.
    all: HashMap<u32, (NotificationId, Option<String>)>,
    /// The token that came for a notification, whose click follows.
    token: Option<(u32, String)>,
}

impl Shown {
    /// Asks for what the service says of notifications.
    fn listen<S: Read + Write>(bus: &mut Bus<S>) -> io::Result<()> {
        bus.listen(&format!("type='signal',path='{OBJECT}',interface='{SERVICE}'"))
    }

    /// Has the service show `notification`, in the place of the last one with its tag.
    fn show<S: Read + Write>(
        &mut self,
        bus: &mut Bus<S>,
        id: NotificationId,
        notification: Notification,
    ) -> io::Result<()> {
        let Notification { title, text, tag } = notification;
        let text = if self.reads_markup(bus)? { escaped(&text) } else { text };
        let has_tag = |(_, other): &(NotificationId, Option<String>)| tag.is_some() && *other == tag;
        let last = self.all.iter().find(|(_, shown)| has_tag(shown)).map_or(0, |(number, _)| *number);
        let body = vec![
            Value::Text(self.program.clone()),
            Value::U32(last),
            Value::Text(String::new()),
            Value::Text(title),
            Value::Text(text),
            // The word for the click is for desktops that show a button for it.
            Value::texts([CLICK, "Open"]),
            Value::options([("desktop-entry", Value::Text(self.program.clone()))]),
            // How long it stays is up to the desktop.
            Value::I32(-1),
        ];
        let answer = bus.call(Message::call(SERVICE, OBJECT, SERVICE, "Notify", body))?;
        let [Value::U32(number)] = answer.as_slice() else { return Err(unexpected("Notify", &answer)) };
        self.all.remove(&last);
        self.all.insert(*number, (id, tag));
        Ok(())
    }

    fn reads_markup<S: Read + Write>(&mut self, bus: &mut Bus<S>) -> io::Result<bool> {
        if let Some(reads) = self.markup {
            return Ok(reads);
        }
        let answer = bus.call(Message::call(SERVICE, OBJECT, SERVICE, "GetCapabilities", Vec::new()))?;
        let [Value::Array(_, can)] = answer.as_slice() else { return Err(unexpected("GetCapabilities", &answer)) };
        let reads = can.iter().any(|can| can.as_text() == Some("body-markup"));
        self.markup = Some(reads);
        Ok(reads)
    }

    /// Takes a message of the bus. Something to tell the window when it is about a notification of this program.
    fn hear(&mut self, message: &Message) -> Option<Told> {
        if let ([Value::U32(number), Value::Text(token)], true) =
            (message.body.as_slice(), message.is_signal(SERVICE, "ActivationToken"))
        {
            self.token = Some((*number, token.clone()));
        }
        if let ([Value::U32(number), Value::Text(action)], true) =
            (message.body.as_slice(), message.is_signal(SERVICE, "ActionInvoked"))
        {
            let token = self.token.take_if(|(whose, _)| whose == number).map(|(_, token)| token);
            // It may stay, and be clicked again: that brings the window to the front again.
            let (id, _) = self.all.get(number).filter(|_| action == CLICK)?;
            return Some(Told::Clicked(*id, token));
        }
        if let ([Value::U32(number), Value::U32(_)], true) =
            (message.body.as_slice(), message.is_signal(SERVICE, "NotificationClosed"))
        {
            return self.all.remove(number).map(|(id, _)| Told::Gone(id));
        }
        None
    }
}

/// `text` as markup that shows it as it is.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The window's end. The thread ends with it.
#[cfg(target_os = "linux")]
pub(crate) struct Center {
    waiting: Arc<Mutex<VecDeque<(NotificationId, Notification)>>>,
    bell: UnixStream,
}

#[cfg(target_os = "linux")]
impl Center {
    /// Goes on the bus as the program with this name. `tell` gets what happens to the notifications, on another thread.
    pub fn start(program: String, tell: impl Fn(Told) + Send + 'static) -> io::Result<Center> {
        let (bell, hears) = UnixStream::pair()?;
        let waiting = Arc::new(Mutex::new(VecDeque::new()));
        let taken = waiting.clone();
        let live = move || {
            let take = || taken.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
            if let Err(err) = live(program, &hears, take, tell) {
                eprintln!("organza: notifications: {err}");
            }
        };
        thread::Builder::new().name("notifications".into()).spawn(live)?;
        Ok(Center { waiting, bell })
    }

    /// Shows a notification. An error when the thread has gone.
    pub fn show(&self, id: NotificationId, notification: Notification) -> io::Result<()> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).push_back((id, notification));
        (&self.bell).write_all(&[0])
    }
}

/// Shows what `take` gives when `bell` rings, and tells what the service says, until the window or the bus is gone.
#[cfg(target_os = "linux")]
fn live(
    program: String,
    mut bell: &UnixStream,
    take: impl Fn() -> Option<(NotificationId, Notification)>,
    tell: impl Fn(Told),
) -> io::Result<()> {
    let mut bus = crate::dbus::session()?;
    Shown::listen(&mut bus)?;
    let mut shown = Shown { program, ..Shown::default() };
    loop {
        while let Some((id, notification)) = take() {
            match shown.show(&mut bus, id, notification) {
                // The bus is there, and the service refuses or is not.
                Err(err) if err.kind() == io::ErrorKind::Other => {
                    eprintln!("organza: a notification: {err}");
                    tell(Told::Gone(id));
                }
                shown => shown?,
            }
        }
        while bus.has_early() || poll(bus.stream().as_raw_fd(), false, &[], Wait::Not)? {
            shown.hear(&bus.receive()?).into_iter().for_each(&tell);
        }
        let rings = poll(bell.as_raw_fd(), false, &[bus.stream().as_raw_fd()], Wait::Forever)?;
        if rings && bell.read(&mut [0; 16])? == 0 {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;
