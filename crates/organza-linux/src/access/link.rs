//! The thread that is on the bus of accessibility while somebody there wants to know what programs show.
//!
//! The bus of the session says whether anybody does. Until then the thread sleeps, and the window makes nothing for it.

use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::{env, thread};

use organza::{Ui, WindowId};
use organza_shell::queue;

use super::{Page, Tree};
use crate::dbus::{self, Bus, Kind, Message, Value};
use crate::sys::poll::{Wait, poll};
use crate::window::program;

type Socket = Bus<UnixStream>;

/// What the window and the thread have in common.
#[derive(Default)]
struct Shared {
    /// Whether somebody wants to know.
    is_wanted: AtomicBool,
    /// The newest page that the thread has not taken.
    page: Mutex<Option<Arc<Page>>>,
}

/// The window's end. The thread ends with it.
pub struct Link {
    shared: Arc<Shared>,
    bell: UnixStream,
}

impl Link {
    /// Tells them of the page of `window`, when somebody wants to know.
    pub fn start(window: WindowId) -> io::Result<Link> {
        let (bell, hears) = UnixStream::pair()?;
        let shared = Arc::new(Shared::default());
        let ears = Ears { window, shared: shared.clone(), bell: hears };
        // A desktop without the buses has nobody who asks.
        thread::Builder::new().name("accessibility".into()).spawn(move || drop(ears.live()))?;
        Ok(Link { shared, bell })
    }

    /// Whether the window should [`Link::show`] what it shows.
    pub fn is_wanted(&self) -> bool {
        self.shared.is_wanted.load(Ordering::Acquire)
    }

    /// Gives the thread the page as it is now.
    pub fn show(&self, page: Page) {
        let last = self.shared.page.lock().unwrap_or_else(PoisonError::into_inner).replace(Arc::new(page));
        if last.is_none() {
            // The thread has taken what was there, and with it the last byte. Without a thread nobody hears it.
            let _ = (&self.bell).write(&[0]);
        }
    }
}

/// The thread's end.
struct Ears {
    window: WindowId,
    shared: Arc<Shared>,
    bell: UnixStream,
}

/// Where the bus of accessibility is found.
const FINDER: (&str, &str) = ("org.a11y.Bus", "/org/a11y/bus");
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Who knows all programs there.
const REGISTRY: (&str, &str) = ("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root");

impl Ears {
    /// Sleeps until somebody wants to know, and tells them until nobody does, again and again. An error is the end of
    /// the session or of the window.
    fn live(&self) -> io::Result<()> {
        let mut session = dbus::session()?;
        session.listen(&format!(
            "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{}'",
            FINDER.0
        ))?;
        session.listen(&format!("type='signal',path='{}',interface='{PROPERTIES}'", FINDER.1))?;
        loop {
            if is_wanted(&mut session)? {
                // When that bus ends, this one says what comes in its place.
                let ended = self.tell(&mut session);
                self.shared.is_wanted.store(false, Ordering::Release);
                self.page();
                ended?;
            }
            self.sleep(&session, None)?;
            if session.has_early() || has_come(session.stream())? {
                session.receive()?;
            }
        }
    }

    /// Sleeps until a message comes on one of the buses, or a page. An error when the window has gone.
    fn sleep(&self, session: &Socket, other: Option<&Socket>) -> io::Result<()> {
        if session.has_early() || other.is_some_and(Socket::has_early) {
            return Ok(());
        }
        let files: Vec<_> = [Some(session), other].into_iter().flatten().map(|bus| bus.stream().as_raw_fd()).collect();
        if poll(self.bell.as_raw_fd(), false, &files, Wait::Forever)? && (&self.bell).read(&mut [0; 1])? == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }

    /// The page that the window has given since the last one.
    fn page(&self) -> Option<Arc<Page>> {
        self.shared.page.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Shows the page to those who want to know, until nobody does. An error when the session or the window ends.
    fn tell(&self, session: &mut Socket) -> io::Result<()> {
        self.shared.is_wanted.store(true, Ordering::Release);
        queue::push_to(self.window, Box::new(Ui::request_frame));
        // Nobody sees a program before it has something to show.
        let page = loop {
            if let Some(page) = self.page() {
                break page;
            }
            self.sleep(session, None)?;
            if (session.has_early() || has_come(session.stream())?) && !hears_on(session)? {
                return Ok(());
            }
        };
        let Ok((mut bus, mut tree)) = enter(session, page) else { return Ok(()) };
        loop {
            self.sleep(session, Some(&bus))?;
            if let Some(page) = self.page()
                && tree.show(page).into_iter().try_for_each(|signal| bus.send(signal).map(drop)).is_err()
            {
                return Ok(());
            }
            if (bus.has_early() || has_come(bus.stream())?) && self.answer(&mut bus, &mut tree).is_err() {
                return Ok(());
            }
            if (session.has_early() || has_come(session.stream())?) && !hears_on(session)? {
                return Ok(());
            }
        }
    }

    /// Takes a message of the bus, and answers it when it is a question.
    fn answer(&self, bus: &mut Socket, tree: &mut Tree<Arc<Page>>) -> io::Result<()> {
        let message = bus.receive()?;
        if message.kind == Kind::Call {
            let answer = tree.answer(&message, &|job| queue::push_to(self.window, job));
            if message.flags & Message::NO_ANSWER == 0 {
                bus.send(answer)?;
            }
        }
        Ok(())
    }
}

/// Whether there is something to read.
fn has_come(stream: &UnixStream) -> io::Result<bool> {
    poll(stream.as_raw_fd(), false, &[], Wait::Not)
}

/// Takes a message of the session, all of which are about who wants to know, and asks whether somebody still does.
fn hears_on(session: &mut Socket) -> io::Result<bool> {
    session.receive()?;
    is_wanted(session)
}

/// Whether a screen reader runs, or another program that wants to know. Nothing is started to find out.
fn is_wanted(session: &mut Socket) -> io::Result<bool> {
    for name in ["ScreenReaderEnabled", "IsEnabled"] {
        let body = vec![Value::Text("org.a11y.Status".into()), Value::Text(name.into())];
        let ask = Message::call(FINDER.0, FINDER.1, PROPERTIES, "Get", body);
        match session.call(Message { flags: Message::NO_START, ..ask }) {
            Ok(answer) => {
                if matches!(answer.as_slice(), [Value::Variant(is)] if **is == Value::Bool(true)) {
                    return Ok(true);
                }
            }
            // What the other program answers. One that does not run is answered for by the bus.
            Err(err) if err.kind() == io::ErrorKind::Other => {}
            Err(err) => return Err(err),
        }
    }
    Ok(false)
}

/// Goes on the bus of accessibility, and hangs the program from the desktop there.
fn enter(session: &mut Socket, page: Arc<Page>) -> io::Result<(Socket, Tree<Arc<Page>>)> {
    let address = session.call(Message::call(FINDER.0, FINDER.1, "org.a11y.Bus", "GetAddress", vec![]))?;
    let addresses = address.first().and_then(Value::as_text).map(dbus::addresses).unwrap_or_default();
    let none = || io::Error::new(io::ErrorKind::NotFound, "the bus of accessibility has no address");
    let mut bus = dbus::connect(addresses.first().ok_or_else(none)?)?;
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(|name| env::var(name).ok());
    let mut tree = Tree::new(bus.name(), program(), locale.unwrap_or_default(), page);
    let embed = Message::call(REGISTRY.0, REGISTRY.1, "org.a11y.atspi.Socket", "Embed", vec![tree.itself()]);
    let desktop = bus.call(embed)?;
    let [Value::Struct(desktop)] = desktop.as_slice() else { return Err(dbus::unexpected("Embed", &desktop)) };
    let [name, path] = desktop.as_slice() else { return Err(dbus::unexpected("Embed", desktop)) };
    tree.desktop = (name.as_text().unwrap_or_default().into(), path.as_text().unwrap_or_default().into());
    for signal in tree.greet() {
        bus.send(signal)?;
    }
    Ok((bus, tree))
}
