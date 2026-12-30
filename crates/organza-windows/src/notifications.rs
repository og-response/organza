//! Notifications. Windows shows one for an icon beside the clock, so each has an icon there for as long as it shows.
//! That needs no installed app and no entry in the registry.

use std::collections::VecDeque;
use std::{io, ptr};

use organza::{Notification, NotificationId};

use crate::icon::Icon;
use crate::messages::WM_NOTICE;
use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// How many show at once. The oldest ends for one more.
const MOST: usize = 5;

/// What the user did with a notification, as the page is told.
#[derive(Debug, PartialEq)]
pub(crate) enum Heard {
    Clicked(NotificationId),
    /// It is gone without a click.
    Gone(NotificationId),
}

struct Shown {
    /// The number of its icon.
    number: u32,
    id: NotificationId,
    tag: Option<String>,
}

/// The notifications of a window that show now, the oldest first.
#[derive(Default)]
pub(crate) struct Notices {
    shown: VecDeque<Shown>,
    /// How many there were.
    count: u32,
    /// The icon of the program, when the window has none.
    icon: Option<Icon>,
}

impl Notices {
    /// Shows `notification` for `window`, in the place of the one with its tag. Returns the ones that ended for it.
    pub(crate) fn show(
        &mut self,
        window: Hwnd,
        id: NotificationId,
        notification: &Notification,
    ) -> io::Result<Vec<NotificationId>> {
        let same = |shown: &Shown| shown.tag.is_some() && shown.tag == notification.tag;
        let last = self.shown.iter().position(same).and_then(|at| self.shown.remove(at));
        let mut ended: Vec<_> = last.iter().map(|last| last.id).collect();
        while self.shown.len() >= MOST {
            ended.extend(self.shown.pop_front().inspect(|oldest| take_away(window, oldest.number)).map(|gone| gone.id));
        }
        let number = last.as_ref().map_or_else(
            || {
                self.count += 1;
                self.count
            },
            |last| last.number,
        );
        let data = NOTIFYICONDATAW {
            flags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO,
            message: WM_NOTICE,
            icon: self.icon_of(window),
            ..of(window, number)
        };
        let data = with_words(data, notification);
        let how = if last.is_some() { NIM_MODIFY } else { NIM_ADD };
        if tell(how, &data) {
            self.shown.push_back(Shown { number, id, tag: notification.tag.clone() });
            return Ok(ended);
        }
        let why = io::Error::last_os_error();
        if last.is_some() {
            take_away(window, number);
        }
        Err(io::Error::new(why.kind(), format!("Windows does not show a notification: {why}")))
    }

    /// The system says `what` of the icon `number`.
    pub(crate) fn hear(&mut self, window: Hwnd, number: u32, what: u32) -> Option<Heard> {
        let clicked = match what {
            NIN_BALLOONUSERCLICK | WM_LBUTTONUP => true,
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => false,
            _ => return None,
        };
        let at = self.shown.iter().position(|shown| shown.number == number)?;
        let shown = self.shown.remove(at)?;
        take_away(window, number);
        Some(if clicked { Heard::Clicked(shown.id) } else { Heard::Gone(shown.id) })
    }

    /// Takes all of them away, as the window closes. The system would keep the icons until the pointer is over them.
    pub(crate) fn end(&mut self, window: Hwnd) {
        for shown in self.shown.drain(..) {
            take_away(window, shown.number);
        }
    }

    fn icon_of(&mut self, window: Hwnd) -> Handle {
        // SAFETY: the message has the size of the icon, and no pointer.
        let own = unsafe { SendMessageW(window, WM_GETICON, ICON_BIG, 0) };
        if own != 0 {
            return own as Handle;
        }
        if self.icon.is_none() {
            self.icon = Icon::of_program();
        }
        self.icon.as_ref().map_or_else(standard_icon, Icon::handle)
    }
}

/// The icon that the system has for a program without one.
fn standard_icon() -> Handle {
    // SAFETY: the number takes the place of a name, for an icon of the system.
    unsafe { LoadIconW(ptr::null_mut(), ptr::without_provenance(IDI_APPLICATION)) }
}

fn of(window: Hwnd, number: u32) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { size: size_of::<NOTIFYICONDATAW>() as u32, window, number, ..NOTIFYICONDATAW::EMPTY }
}

fn with_words(mut data: NOTIFYICONDATAW, notification: &Notification) -> NOTIFYICONDATAW {
    let Notification { title, text, .. } = notification;
    write(&mut data.tip, title);
    // A notification without a text would be none at all.
    if text.is_empty() {
        write(&mut data.text, title);
    } else {
        write(&mut data.title, title);
        write(&mut data.text, text);
    }
    data.kind = NIIF_USER | NIIF_LARGE_ICON | NIIF_RESPECT_QUIET_TIME;
    data
}

/// Writes `text` with a zero at its end. What is too long ends with an ellipsis, and no character is cut in half.
fn write(place: &mut [u16], text: &str) {
    let room = place.len() - 1;
    let long = text.encode_utf16().count() > room;
    let mut length = 0;
    for letter in text.chars() {
        if length + letter.len_utf16() > room - usize::from(long) {
            break;
        }
        length += letter.encode_utf16(&mut place[length..]).len();
    }
    if long {
        place[length] = '…' as u16;
        length += 1;
    }
    place[length..].fill(0);
}

fn take_away(window: Hwnd, number: u32) {
    tell(NIM_DELETE, &of(window, number));
}

/// Tells the taskbar. Whether it did as it was asked.
#[cfg(not(test))]
fn tell(how: u32, data: &NOTIFYICONDATAW) -> bool {
    // SAFETY: the data has its size, and its texts end with a zero.
    unsafe { Shell_NotifyIconW(how, data) != 0 }
}

#[cfg(test)]
use tests::tell;

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        /// What the taskbar was told by this thread. The tests show the user nothing.
        static TOLD: RefCell<Vec<Told>> = const { RefCell::new(Vec::new()) };
    }

    #[derive(Debug, PartialEq)]
    pub(crate) struct Told {
        pub(crate) how: u32,
        pub(crate) number: u32,
        pub(crate) title: String,
        pub(crate) text: String,
    }

    pub(super) fn tell(how: u32, data: &NOTIFYICONDATAW) -> bool {
        assert_eq!(data.size as usize, size_of::<NOTIFYICONDATAW>());
        assert_eq!(data.icon.is_null(), how == NIM_DELETE);
        let (number, title, text) = (data.number, words(&data.title), words(&data.text));
        TOLD.with_borrow_mut(|told| told.push(Told { how, number, title, text }));
        true
    }

    /// What the taskbar was told since the last time.
    pub(crate) fn told() -> Vec<Told> {
        TOLD.take()
    }

    fn words(place: &[u16]) -> String {
        let end = place.iter().position(|unit| *unit == 0).expect("a zero ends it");
        String::from_utf16(&place[..end]).expect("whole characters")
    }

    #[test]
    fn a_long_text_ends_with_an_ellipsis_and_no_half_of_a_character() {
        let written = |text: &str| {
            let mut place = [7; 6];
            write(&mut place, text);
            words(&place)
        };
        assert_eq!(written(""), "");
        assert_eq!(written("abcde"), "abcde");
        assert_eq!(written("abcdef"), "abcd…");
        assert_eq!(written("abc🦀de"), "abc…");
        assert_eq!(written("abc🦀"), "abc🦀");
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_data_is_laid_out_as_the_system_reads_it() {
        assert_eq!(size_of::<NOTIFYICONDATAW>(), 976);
        assert_eq!(std::mem::offset_of!(NOTIFYICONDATAW, title), 820);
        assert_eq!(std::mem::offset_of!(NOTIFYICONDATAW, balloon_icon), 968);
    }
}
