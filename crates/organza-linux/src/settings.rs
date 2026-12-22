//! What the desktop says of its looks, through the portal that every desktop has.

use std::io::{self, Read, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
#[cfg(target_os = "linux")]
use std::time::Duration;
use std::time::Instant;

use crate::dbus::{Bus, Message, Value};
use crate::title_bar::Buttons;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";

/// Where the settings are, and their names there.
const LOOKS: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");
const LAYOUT: (&str, &str) = ("org.gnome.desktop.wm.preferences", "button-layout");

/// The buttons of a title bar where nobody says which.
const USUAL_BUTTONS: &str = ":minimize,maximize,close";

/// How long the first answer is waited for. A desktop without a portal gives none.
#[cfg(target_os = "linux")]
const PATIENCE: Duration = Duration::from_millis(100);

/// What is known.
struct Known {
    dark: bool,
    buttons: Option<Arc<Buttons>>,
    /// Until when the first answer is waited for. `None`: it came, or nobody asked.
    until: Option<Instant>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known { dark: false, buttons: None, until: None });
static ANSWERED: Condvar = Condvar::new();

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the system shows dark windows. The first call asks the desktop, and waits for its answer for up to a tenth
/// of a second. From then on a thread hears of every change, after which the page gets a frame.
#[cfg(target_os = "linux")]
pub fn dark_appearance() -> bool {
    ask();
    answered().dark
}

/// The buttons of a title bar, as [`dark_appearance`].
#[cfg(target_os = "linux")]
pub(crate) fn title_buttons() -> Arc<Buttons> {
    ask();
    buttons_of(&mut answered())
}

/// Asks the desktop, if nobody did, and does not wait.
#[cfg(target_os = "linux")]
pub(crate) fn ask() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(follow);
}

fn buttons_of(known: &mut Known) -> Arc<Buttons> {
    known.buttons.get_or_insert_with(|| Arc::new(Buttons::read(USUAL_BUTTONS))).clone()
}

/// What is known once the first answer came, or was waited for long enough.
fn answered() -> MutexGuard<'static, Known> {
    let known = known();
    let Some(until) = known.until else { return known };
    let left = until.saturating_duration_since(Instant::now());
    ANSWERED.wait_timeout_while(known, left, |known| known.until.is_some()).unwrap_or_else(PoisonError::into_inner).0
}

/// A setting that the desktop has now.
#[derive(Debug, PartialEq)]
enum Told {
    Dark(bool),
    Buttons(String),
    /// All was told that there is.
    All,
}

/// Takes note of what was told. True when it changes what was known before.
fn note(told: Told) -> bool {
    let known = &mut *known();
    match told {
        Told::Dark(dark) => std::mem::replace(&mut known.dark, dark) != dark && known.until.is_none(),
        Told::Buttons(setting) => {
            let buttons = Arc::new(Buttons::read(&setting));
            known.buttons.replace(buttons.clone()) != Some(buttons) && known.until.is_none()
        }
        Told::All => {
            known.until = None;
            ANSWERED.notify_all();
            false
        }
    }
}

/// Asks the desktop and hears of every change, on a thread of its own.
#[cfg(target_os = "linux")]
fn follow() {
    known().until = Some(Instant::now() + PATIENCE);
    let tell = |told| {
        if note(told) {
            organza_shell::queue::push(Box::new(organza::Ui::request_frame));
        }
    };
    let listen = move || {
        // Without a bus or a portal the looks are the usual ones.
        let _ = crate::dbus::session().and_then(|mut bus| listen(&mut bus, tell));
        note(Told::All);
    };
    if std::thread::Builder::new().name("settings".into()).spawn(listen).is_err() {
        note(Told::All);
    }
}

/// What `value` says of the setting `name`. The older call of the portal wraps it twice.
fn told(name: (&str, &str), value: &Value) -> Option<Told> {
    const DARK: u32 = 1;
    match value {
        Value::Variant(value) => told(name, value),
        Value::U32(scheme) if name == LOOKS => Some(Told::Dark(*scheme == DARK)),
        Value::Text(layout) if name == LAYOUT => Some(Told::Buttons(layout.clone())),
        _ => None,
    }
}

/// Gives `tell` the settings, and each again whenever it changes, until the bus is gone.
fn listen<S: Read + Write>(bus: &mut Bus<S>, mut tell: impl FnMut(Told)) -> io::Result<()> {
    let text = |text: &str| Value::Text(text.into());
    for name in [LOOKS, LAYOUT] {
        let place = name.0;
        bus.listen(&format!("type='signal',interface='{SETTINGS}',member='SettingChanged',arg0='{place}'"))?;
        let ask = Message::call(PORTAL, OBJECT, SETTINGS, "Read", vec![text(name.0), text(name.1)]);
        // A desktop may have none of this name.
        if let Ok(answer) = bus.call(ask) {
            answer.first().and_then(|value| told(name, value)).into_iter().for_each(&mut tell);
        }
    }
    tell(Told::All);
    loop {
        let message = bus.receive()?;
        if message.is_signal(SETTINGS, "SettingChanged")
            && let [Value::Text(place), Value::Text(name), value] = message.body.as_slice()
        {
            told((place, name), value).into_iter().for_each(&mut tell);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::dbus::testing::{Duplex, signal, text};

    fn wrapped(value: Value) -> Value {
        Value::Variant(Box::new(value))
    }

    #[test]
    fn the_settings_are_read_and_followed() {
        let (here, mut there) = Duplex::pair();
        let portal = thread::spawn(move || {
            there.answer_greeting();
            for (name, value) in [(LOOKS, Value::U32(1)), (LAYOUT, text(":close"))] {
                let rule = Message::read(&mut there).unwrap();
                there.answer(&rule, vec![]);
                let read = Message::read(&mut there).unwrap();
                assert_eq!((read.member.as_str(), &read.body), ("Read", &vec![text(name.0), text(name.1)]));
                there.answer(&read, vec![wrapped(wrapped(value))]);
            }
            let changes = [
                (LOOKS, Value::U32(2)),
                ((LOOKS.0, "contrast"), Value::U32(1)),
                (("other", LOOKS.1), Value::U32(1)),
                (LAYOUT, text("close:")),
                (LOOKS, Value::U32(1)),
            ];
            for ((place, name), value) in changes {
                let body = vec![text(place), text(name), wrapped(value)];
                there.say(&signal(OBJECT, SETTINGS, "SettingChanged", body));
            }
        });
        let (mut bus, mut all) = (Bus::greet(here, 1000).unwrap(), Vec::new());
        assert!(listen(&mut bus, |told| all.push(told)).is_err(), "the portal ends the connection");
        portal.join().unwrap();
        let buttons = |setting: &str| Told::Buttons(setting.into());
        let first = [Told::Dark(true), buttons(":close"), Told::All];
        let changes = [Told::Dark(false), buttons("close:"), Told::Dark(true)];
        assert_eq!(all, first.into_iter().chain(changes).collect::<Vec<_>>());
    }

    #[test]
    fn who_asks_waits_for_the_first_answer_and_no_longer_than_that() {
        known().until = Some(Instant::now() + Duration::from_secs(60));
        let answer = thread::spawn(|| {
            thread::sleep(Duration::from_millis(20));
            assert!(!note(Told::Dark(true)), "the first answer is no change");
            note(Told::All);
        });
        assert!(answered().dark, "the answer that came while it waited");
        answer.join().unwrap();
        known().until = Some(Instant::now() + Duration::from_millis(20));
        assert!(answered().dark);
        note(Told::All);
        assert!(note(Told::Dark(false)) && !note(Told::Dark(false)));
        assert_eq!(*buttons_of(&mut known()), Buttons::read(USUAL_BUTTONS));
        assert!(note(Told::Buttons("close:".into())) && !note(Told::Buttons("close:".into())));
        assert_eq!(*buttons_of(&mut known()), Buttons::read("close:"));
    }
}
