//! What the desktop says of its looks, through the portal that every desktop has.

use std::io::{self, Read, Write};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::dbus::{Bus, Message, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const LOOKS: &str = "org.freedesktop.appearance";
const SCHEME: &str = "color-scheme";

/// How long the first answer is waited for. A desktop without a portal gives none.
#[cfg(target_os = "linux")]
const PATIENCE: Duration = Duration::from_millis(100);

/// What is known of the looks.
struct Looks {
    dark: bool,
    /// Until when the first answer is waited for. `None`: it came, or nobody asked.
    until: Option<Instant>,
}

static LOOKS_NOW: Mutex<Looks> = Mutex::new(Looks { dark: false, until: None });
static ANSWERED: Condvar = Condvar::new();

/// Whether the system shows dark windows. The first call asks the desktop, and waits for its answer for up to a tenth
/// of a second. From then on a thread hears of every change.
#[cfg(target_os = "linux")]
pub fn dark_appearance() -> bool {
    static FOLLOWS: std::sync::Once = std::sync::Once::new();
    FOLLOWS.call_once(follow);
    is_dark_now()
}

/// The last answer, or the one that is waited for.
fn is_dark_now() -> bool {
    let looks = LOOKS_NOW.lock().unwrap_or_else(PoisonError::into_inner);
    let left = looks.until.map_or(Duration::ZERO, |until| until.saturating_duration_since(Instant::now()));
    let waits = |looks: &mut Looks| looks.until.is_some();
    ANSWERED.wait_timeout_while(looks, left, waits).unwrap_or_else(PoisonError::into_inner).0.dark
}

fn set(dark: Option<bool>) {
    let mut looks = LOOKS_NOW.lock().unwrap_or_else(PoisonError::into_inner);
    looks.dark = dark.unwrap_or(looks.dark);
    looks.until = None;
    ANSWERED.notify_all();
}

/// Asks the desktop for its looks and hears of every change, on a thread of its own.
#[cfg(target_os = "linux")]
fn follow() {
    LOOKS_NOW.lock().unwrap_or_else(PoisonError::into_inner).until = Some(Instant::now() + PATIENCE);
    let listen = || {
        // Without a bus or a portal the looks stay light.
        let _ = crate::dbus::session().and_then(|mut bus| listen(&mut bus, |dark| set(Some(dark))));
        set(None);
    };
    if std::thread::Builder::new().name("settings".into()).spawn(listen).is_err() {
        set(None);
    }
}

/// Whether a value says that windows are dark. The older call of the portal wraps it twice.
fn is_dark(value: &Value) -> bool {
    const DARK: u32 = 1;
    match value {
        Value::Variant(value) => is_dark(value),
        value => *value == Value::U32(DARK),
    }
}

/// Gives `tell` the looks, and again whenever they change, until the bus is gone.
fn listen<S: Read + Write>(bus: &mut Bus<S>, mut tell: impl FnMut(bool)) -> io::Result<()> {
    bus.listen(&format!("type='signal',interface='{SETTINGS}',member='SettingChanged',arg0='{LOOKS}'"))?;
    let ask =
        Message::call(PORTAL, OBJECT, SETTINGS, "Read", vec![Value::Text(LOOKS.into()), Value::Text(SCHEME.into())]);
    tell(bus.call(ask).is_ok_and(|answer| answer.first().is_some_and(is_dark)));
    loop {
        let message = bus.receive()?;
        if message.is_signal(SETTINGS, "SettingChanged")
            && let [Value::Text(looks), Value::Text(name), value] = message.body.as_slice()
            && looks == LOOKS
            && name == SCHEME
        {
            tell(is_dark(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dbus::testing::{Duplex, signal, text};

    fn number(number: u32) -> Value {
        Value::Variant(Box::new(Value::U32(number)))
    }

    #[test]
    fn the_looks_are_read_and_followed() {
        let (here, mut there) = Duplex::pair();
        let portal = std::thread::spawn(move || {
            there.answer_greeting();
            let rule = Message::read(&mut there).unwrap();
            there.answer(&rule, vec![]);
            let read = Message::read(&mut there).unwrap();
            assert_eq!((read.member.as_str(), &read.body), ("Read", &vec![text(LOOKS), text(SCHEME)]));
            there.answer(&read, vec![Value::Variant(Box::new(number(1)))]);
            let changes = [(LOOKS, SCHEME, 2), (LOOKS, "contrast", 1), ("other", SCHEME, 1), (LOOKS, SCHEME, 1)];
            for (looks, name, value) in changes {
                there.say(&signal(OBJECT, SETTINGS, "SettingChanged", vec![text(looks), text(name), number(value)]));
            }
        });
        let (mut bus, mut told) = (Bus::greet(here, 1000).unwrap(), Vec::new());
        assert!(listen(&mut bus, |dark| told.push(dark)).is_err(), "the portal ends the connection");
        portal.join().unwrap();
        assert_eq!(told, [true, false, true]);
    }

    #[test]
    fn who_asks_waits_for_the_first_answer_and_no_longer_than_that() {
        LOOKS_NOW.lock().unwrap().until = Some(Instant::now() + Duration::from_secs(60));
        let answer = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            set(Some(true));
        });
        assert!(is_dark_now(), "the answer that came while it waited");
        answer.join().unwrap();
        set(None);
        assert!(is_dark_now(), "no news is no change");
        LOOKS_NOW.lock().unwrap().until = Some(Instant::now() + Duration::from_millis(20));
        assert!(is_dark_now());
        set(Some(false));
        assert!(!is_dark_now());
    }
}
