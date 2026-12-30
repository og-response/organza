//! Notifications, which the system shows for a program in an app bundle. The user is asked at the first one whether
//! they want them.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use organza::{Notification, NotificationId, Ui, WindowId};
use organza_shell::queue;

use crate::sys::block::{Block, BlockPointer};
use crate::sys::foundation::{NSBundle, NSObject, NSString};
use crate::sys::runtime::{Bool, ObjectType};
use crate::sys::user_notifications::{
    self, NOT_ALLOWED, UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
};
use crate::sys::{Object, Retained};
use crate::{messages, subclass};

/// A notification with the name that the system knows it by.
struct Named {
    name: String,
    title: String,
    text: String,
}

/// Whether the user said that they want notifications.
enum Leave {
    /// Nobody asked them.
    Unasked,
    /// They are asked now. What came meanwhile waits for the answer.
    Asked(Vec<Named>),
    /// They answered, whatever it was. The system drops what they do not want.
    Answered,
}

struct State {
    leave: Leave,
    /// The notifications that a click may come for and the windows they are of, by their names.
    ids: HashMap<String, (WindowId, NotificationId)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Whether notifications go to the list alone, for which nobody is asked.
static QUIET: AtomicBool = AtomicBool::new(false);

/// Runs `f` with the state. The system calls from its own threads.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut state: MutexGuard<'_, Option<State>> = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    f(state.get_or_insert_with(|| State { leave: Leave::Unasked, ids: HashMap::new() }))
}

thread_local! {
    /// The center does not keep who hears of the clicks.
    static HEARS: OnceCell<Retained<OrganzaNotices>> = const { OnceCell::new() };
}

/// Shows the next notifications without asking the user, in the list and not as banners. For tests.
pub(crate) fn be_quiet() {
    QUIET.store(true, Ordering::Relaxed);
}

/// Shows a notification of the page in `window`, once the user agrees to have any. False when this program can show
/// none.
pub(crate) fn show(window: WindowId, id: NotificationId, notification: Notification) -> bool {
    let Some(center) = center() else { return false };
    let Notification { title, text, tag } = notification;
    let asks = with_state(|state| {
        let name = name_of(tag);
        state.ids.insert(name.clone(), (window, id));
        let named = Named { name, title, text };
        match &mut state.leave {
            Leave::Answered => add(&center, &named),
            Leave::Asked(waiting) => waiting.push(named),
            Leave::Unasked => {
                state.leave = Leave::Asked(vec![named]);
                return true;
            }
        }
        false
    });
    if asks {
        ask(&center);
    }
    true
}

/// What the system knows a notification by: a new one with the same name takes the place of the last.
fn name_of(tag: Option<String>) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    tag.map(|tag| format!("tag {tag}")).unwrap_or_else(|| {
        // The time, as the list may still have those of the last run of the program.
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        format!("{:x} {}", time.as_nanos(), COUNT.fetch_add(1, Ordering::Relaxed))
    })
}

/// The center, when this program can have one: the system throws an exception for a program without a bundle.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    let bundle = NSBundle::main();
    if bundle.identifier().is_none() || !bundle.path().to_string().ends_with(".app") || !user_notifications::load() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            eprintln!("organza: macOS shows notifications only of a program in an app bundle");
        }
        return None;
    }
    let center = UNUserNotificationCenter::current();
    HEARS.with(|hears| {
        let hears = hears.get_or_init(|| OrganzaNotices::with_state(()));
        // SAFETY: the class has the methods of the protocol, which the tests compare with the system's.
        unsafe { center.set_delegate(Some(hears.as_object())) };
    });
    Some(center)
}

/// Asks the user, and shows what waited once they answered.
fn ask(center: &UNUserNotificationCenter) {
    let quiet = QUIET.load(Ordering::Relaxed);
    let options = if quiet { UNAuthorizationOptions::PROVISIONAL.0 } else { 0 } | UNAuthorizationOptions::ALERT.0;
    let answered = Block::new_pair(|_granted: Bool, _error: *const Object| {
        let center = UNUserNotificationCenter::current();
        let last = with_state(|state| std::mem::replace(&mut state.leave, Leave::Answered));
        if let Leave::Asked(waiting) = last {
            waiting.iter().for_each(|named| add(&center, named));
        }
    });
    center.ask(UNAuthorizationOptions(options), &answered);
}

fn add(center: &UNUserNotificationCenter, named: &Named) {
    let added = Block::new(|error: *const Object| {
        // SAFETY: the system passes nil or an error.
        if let Some(error) = unsafe { user_notifications::error(error) }
            && error.code() != NOT_ALLOWED
        {
            eprintln!("organza: a notification: {}", error.localized_description());
        }
    });
    center.add(&request(named), Some(&added));
}

fn request(named: &Named) -> Retained<UNNotificationRequest> {
    let content = UNMutableNotificationContent::new();
    content.set_title(&NSString::from_text(&named.title));
    content.set_body(&NSString::from_text(&named.text));
    UNNotificationRequest::named(&NSString::from_text(&named.name), &content, None)
}

/// The user clicked on the notification with this name. One of an earlier run of the program has no id.
fn clicked(name: &str) {
    match with_state(|state| state.ids.get(name).copied()) {
        Some((window, id)) => queue::push_to(
            window,
            Box::new(move |ui: &mut Ui| {
                ui.bring_window_to_front();
                ui.click_notification(id);
            }),
        ),
        None => queue::push(Box::new(|ui: &mut Ui| ui.bring_window_to_front())),
    }
}

subclass! {
    /// Hears of clicks on the notifications of the program.
    pub(crate) struct OrganzaNotices: NSObject, state: (), protocols: ["UNUserNotificationCenterDelegate"];
    /// What the tests ask the runtime about.
    const NOTICES_METHODS;

    /// The program is in front. The system shows nothing then unless it is told to.
    override "userNotificationCenter:willPresentNotification:withCompletionHandler:" fn will_present(
        &self,
        _center: &UNUserNotificationCenter,
        _notification: &UNNotification,
        answer: BlockPointer,
    ) {
        // SAFETY: the system passes a block that takes these options.
        unsafe { answer.run_with(UNNotificationPresentationOptions::LIST_AND_BANNER) };
    }

    override "userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:" fn did_receive(
        &self,
        _center: &UNUserNotificationCenter,
        response: &UNNotificationResponse,
        done: BlockPointer,
    ) {
        clicked(&response.notification().request().name().to_string());
        // SAFETY: the system passes a block that takes nothing.
        unsafe { done.run() };
    }
}

messages! {
    const NOTICES_SENT;

    impl OrganzaNotices {
        super_init with_state() -> Retained<OrganzaNotices> = "init";
    }
}

#[cfg(test)]
mod tests {
    use organza::Size;
    use organza::text::FakeText;

    use super::*;

    #[test]
    fn a_request_has_the_name_and_the_words_of_the_notification() {
        assert!(user_notifications::load());
        let named = Named { name: name_of(Some("chat".into())), title: "Ada".into(), text: "Lunch? <b>".into() };
        let request = request(&named);
        assert_eq!(request.name().to_string(), "tag chat");
        assert_eq!(request.content().title().to_string(), "Ada");
        assert_eq!(request.content().body().to_string(), "Lunch? <b>");
    }

    #[test]
    fn only_notifications_with_the_same_tag_have_the_same_name() {
        assert_eq!(name_of(Some("a".into())), name_of(Some("a".into())));
        assert_ne!(name_of(Some("a".into())), name_of(Some("b".into())));
        assert_ne!(name_of(None), name_of(None));
    }

    /// The system throws an exception for such a program, and that would end it.
    #[test]
    fn a_program_without_a_bundle_shows_none_and_goes_on() {
        let mut ui = Ui::new(Box::new(FakeText::default()), Size { w: 9., h: 9. }, 1., organza::div());
        ui.notify(Notification::new("Ada"));
        let (id, notification) = ui.take_notification().expect("the one that the page asked for");
        assert!(!show(ui.window_id(), id, notification));
    }
}
