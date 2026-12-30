use std::thread;

use organza::text::FakeText;
use organza::{Ui, div, size};

use super::*;
use crate::dbus::testing::{Duplex, signal, text};

/// Three notifications as the window gives them: two with a tag, and one without.
fn asked() -> Vec<(NotificationId, Notification)> {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    let mut asked = Vec::new();
    for notification in [
        Notification::new("1 of 2").text("<a> & b").tag("copy"),
        Notification::new("New mail"),
        Notification::new("2 of 2").tag("copy"),
    ] {
        ui.notify(notification);
        asked.extend(ui.take_notification());
    }
    asked
}

/// Shows all of [`asked`] on a bus whose service can do what `can` says and numbers them from 41 on, or gives a
/// notification its old number. Gives what it was called with.
fn show(can: &'static [&'static str]) -> (Shown, Vec<Message>) {
    let (here, mut there) = Duplex::pair();
    let service = thread::spawn(move || {
        there.answer_greeting();
        let (mut calls, mut next) = (Vec::new(), 41);
        while calls.len() < 5 {
            let call = Message::read(&mut there).unwrap();
            let body = match (call.member.as_str(), call.body.get(1)) {
                ("GetCapabilities", _) => vec![Value::texts(can.iter().copied())],
                ("Notify", Some(Value::U32(0))) => {
                    next += 1;
                    vec![Value::U32(next - 1)]
                }
                ("Notify", Some(last)) => vec![last.clone()],
                _ => vec![],
            };
            there.answer(&call, body);
            calls.push(call);
        }
        calls
    });
    let mut bus = Bus::greet(here, 1000).unwrap();
    Shown::listen(&mut bus).unwrap();
    let mut shown = Shown { program: "mail".into(), ..Shown::default() };
    for (id, notification) in asked() {
        shown.show(&mut bus, id, notification).unwrap();
    }
    (shown, service.join().unwrap())
}

fn told(member: &str, body: Vec<Value>) -> Message {
    signal(OBJECT, SERVICE, member, body)
}

#[test]
fn the_service_is_asked_once_what_it_can_do_and_then_for_each_notification() {
    let (_, calls) = show(&["actions", "body", "body-markup"]);
    let members: Vec<&str> = calls.iter().map(|call| call.member.as_str()).collect();
    assert_eq!(members, ["AddMatch", "GetCapabilities", "Notify", "Notify", "Notify"]);
    let parts: Vec<_> = calls[2..].iter().map(|call| [1, 3, 4].map(|at| call.body[at].clone())).collect();
    let part = |last, title: &str, words: &str| [Value::U32(last), text(title), text(words)];
    let first = part(0, "1 of 2", "&lt;a&gt; &amp; b");
    assert_eq!(parts, [first, part(0, "New mail", ""), part(41, "2 of 2", "")], "the third takes the first's place");
    let last = &calls[4].body;
    assert_eq!((&last[0], last[6].option("desktop-entry")), (&text("mail"), Some(&text("mail"))));
    assert_eq!(last[5], Value::texts(["default", "Open"]));
}

#[test]
fn a_service_that_reads_no_markup_gets_the_text_as_it_is() {
    let (_, calls) = show(&["body"]);
    assert_eq!(calls[2].body[4], text("<a> & b"));
}

#[test]
fn a_click_comes_with_its_token_and_only_for_notifications_of_this_program() {
    let (mut shown, _) = show(&[]);
    let ids: Vec<NotificationId> = asked().into_iter().map(|(id, _)| id).collect();
    let click = |number, action: &str| told("ActionInvoked", vec![Value::U32(number), text(action)]);
    assert_eq!(shown.hear(&click(7, "default")), None, "it belongs to another program");
    assert_eq!(shown.hear(&click(41, "reply")), None, "nobody asked for this action");
    assert_eq!(shown.hear(&told("ActivationToken", vec![Value::U32(42), text("for-42")])), None);
    assert_eq!(shown.hear(&click(41, "default")), Some(Told::Clicked(ids[2], None)), "the token is another one's");
    assert_eq!(shown.hear(&click(42, "default")), Some(Told::Clicked(ids[1], Some("for-42".into()))));
    assert_eq!(shown.hear(&click(42, "default")), Some(Told::Clicked(ids[1], None)), "a token is good for one click");
    let closed = |number| told("NotificationClosed", vec![Value::U32(number), Value::U32(2)]);
    assert_eq!(shown.hear(&closed(42)), Some(Told::Gone(ids[1])));
    assert_eq!((shown.hear(&closed(42)), shown.hear(&click(42, "default"))), (None, None));
}

#[test]
fn a_message_of_a_wrong_form_is_no_news() {
    let (mut shown, _) = show(&[]);
    for (member, body) in [
        ("ActionInvoked", vec![Value::U32(41)]),
        ("ActionInvoked", vec![text("41"), text("default")]),
        ("NotificationClosed", vec![]),
        ("ActivationToken", vec![Value::U32(41)]),
        ("Another", vec![Value::U32(41), text("default")]),
    ] {
        assert_eq!(shown.hear(&told(member, body)), None, "{member}");
    }
}
