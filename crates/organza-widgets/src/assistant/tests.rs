//! The widgets of an assistant in use: by the pointer, the keyboard and a screen reader, on the way and at rest, with
//! reduced motion and in a view that draws them again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::scene::KIND_SHADER;
use organza::{AccessNode, EditCommand, El, Event, Key, Rect, View, div, point, text};

use crate::test_support::*;
use crate::{Attachment, Prompt, PromptBox, Theme, ThinkingSteps, Value, Voice};

const NAMES: [&str; 4] = ["Ready", "Listening", "Thinking", "Speaking"];

fn theme() -> Theme {
    Theme::light()
}

impl Film {
    /// What a screen reader finds under this name.
    fn heard(&self, label: &str) -> Option<AccessNode> {
        self.ui.access_tree().into_iter().find(|node| node.label == label)
    }

    fn place(&self, label: &str) -> Rect {
        self.heard(label).unwrap_or_else(|| panic!("no {label}")).bounds
    }

    fn click_the(&mut self, label: &str) {
        let r = self.place(label);
        let pos = point(r.x + r.w / 2., r.y + r.h / 2.);
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::MouseDown { pos });
        self.ui.dispatch(Event::MouseUp { pos });
        self.go(0.);
    }

    fn write(&mut self, words: &str) {
        assert!(self.ui.edit(EditCommand::Insert(words.to_string())));
        self.go(0.);
    }

    fn enter(&mut self) {
        self.ui.key(&Key { name: "enter".into(), ..Default::default() });
        self.go(0.);
    }

    /// The numbers that the ball is drawn with.
    fn ball(&self) -> Vec<String> {
        self.drawn(|i| i.kind >= KIND_SHADER).iter().map(|i| format!("{i:?}")).collect()
    }

    fn sleeps(&self) -> bool {
        !self.ui.wants_frame() && self.ui.next_wake().is_none()
    }
}

// The ball.

#[test]
fn a_ball_moves_with_the_voice_and_rests_when_idle() {
    let (voice, level) = (Value::new(Voice::Idle), Value::new(0.));
    let mut film = Film::of(theme().voice_bead(NAMES, &voice, &level));
    film.go(0.5);
    assert!(film.sleeps());
    let idle = film.ball();
    assert!(!idle.is_empty());
    voice.set(&mut film.ui, Voice::Listening);
    film.go(1.);
    assert!(film.heard("Listening").is_some());
    let quiet = film.ball();
    assert!(film.ui.wants_frame() && quiet != idle, "its colours flow");
    level.set(&mut film.ui, 1.);
    film.go(0.5);
    assert_ne!(film.ball(), quiet);
    voice.set(&mut film.ui, Voice::Idle);
    film.rest();
    assert!(film.sleeps());
}

#[test]
fn a_ball_stands_still_with_reduced_motion_and_tells_its_states_apart() {
    let (voice, level) = (Value::new(Voice::Idle), Value::new(0.));
    let mut film = Film::with_motion(theme().voice_bead(NAMES, &voice, &level), true);
    film.go(0.1);
    let mut looks = vec![film.ball()];
    for next in [Voice::Listening, Voice::Thinking, Voice::Speaking] {
        voice.set(&mut film.ui, next);
        film.go(0.1);
        assert!(film.sleeps(), "{next:?}");
        let look = film.ball();
        assert!(!looks.contains(&look), "{next:?}");
        looks.push(look);
        level.set(&mut film.ui, 0.9);
        film.go(0.1);
        assert_eq!(Some(&film.ball()), looks.last(), "it does not jump with the voice");
        level.set(&mut film.ui, 0.);
    }
}

#[test]
fn a_view_that_draws_a_ball_again_goes_on_with_it() {
    let view = View::new(Voice::Idle, |voice: &Voice, _: &View<_>| theme().voice_bead(NAMES, *voice, 0.5));
    let mut film = Film::of(view.el());
    film.go(0.2);
    let idle = film.ball();
    view.update(&mut film.ui, |voice| *voice = Voice::Speaking);
    film.go(0.);
    assert_eq!(film.ball(), idle, "it starts from what the user saw");
    film.go(1.);
    assert!(film.ui.wants_frame() && film.ball() != idle);
    assert!(film.heard("Speaking").is_some());
    view.update(&mut film.ui, |voice| *voice = Voice::Idle);
    film.rest();
    assert!(film.sleeps() && film.heard("Ready").is_some());
}

#[test]
fn a_level_that_is_no_number_is_silence() {
    let level = Value::new(f32::NAN);
    let mut film = Film::of(theme().voice_bead(NAMES, Voice::Speaking, &level));
    film.go(0.1);
    assert_eq!(level.get(), 0.);
    level.set(&mut film.ui, 7.);
    assert_eq!(level.get(), 1.);
}

// The box to write in.

type Sent = Rc<RefCell<Vec<Prompt>>>;

fn asking() -> (Film, PromptBox, Sent) {
    let sent = Sent::default();
    let log = sent.clone();
    let ask = theme().prompt_box("Ask", move |_, _, prompt| log.borrow_mut().push(prompt));
    let film = Film::of(div().w(360.).flex_col().child(ask.el()));
    (film, ask, sent)
}

#[test]
fn enter_sends_the_words_and_shift_enter_starts_a_line() {
    let (mut film, ask, sent) = asking();
    ask.focus(&mut film.ui);
    film.ui.edit(EditCommand::Enter);
    film.write("  ");
    film.ui.edit(EditCommand::Enter);
    assert!(sent.borrow().is_empty(), "there is nothing to send");
    film.write("One");
    film.ui.edit(EditCommand::LineBreak);
    film.write("two ");
    assert_eq!(ask.words(), "  One\ntwo ");
    film.ui.edit(EditCommand::Enter);
    assert_eq!(*sent.borrow(), [Prompt { words: "One\ntwo".into(), attachments: vec![] }]);
    assert_eq!(ask.words(), "");
    film.write("More");
    assert_eq!(ask.words(), "More", "the focus stays in the box");
    film.click_the("Send");
    assert_eq!(sent.borrow().len(), 2);
}

#[test]
fn what_is_attached_goes_with_the_words_and_can_be_taken_away() {
    let (mut film, ask, sent) = asking();
    let height = |film: &Film| film.ui.bounds(widget(&film.ui)).map(|b| b.h);
    let low = height(&film);
    ask.attach(&mut film.ui, Attachment::new(1, "report.pdf").note("1 MB"));
    ask.attach(&mut film.ui, Attachment::new(2, "notes.txt"));
    ask.attach(&mut film.ui, Attachment::new(1, "report.pdf").note("2 MB"));
    film.go(0.5);
    assert!(height(&film) > low);
    assert_eq!(ask.attachments().len(), 2);
    assert!(film.heard("report.pdf, 2 MB").is_some());
    film.click_the("Remove notes.txt");
    assert_eq!(ask.attachments(), [Attachment::new(1, "report.pdf").note("2 MB")]);
    film.click_the("Send");
    assert_eq!(
        sent.borrow()[0],
        Prompt { words: "".into(), attachments: vec![Attachment::new(1, "report.pdf").note("2 MB")] }
    );
    film.go(0.5);
    assert!(ask.attachments().is_empty() && height(&film) == low);
}

#[test]
fn a_box_that_is_busy_sends_nothing_and_can_be_stopped() {
    let (sent, stopped) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (sends, stops) = (sent.clone(), stopped.clone());
    let ask = theme().prompt_box("Ask", move |_, _, _| sends.set(sends.get() + 1));
    let ask = ask.on_stop(move |_, _| stops.set(stops.get() + 1));
    let mut film = Film::of(div().w(360.).flex_col().child(ask.el()));
    film.go(0.5);
    ask.set_words(&mut film.ui, "One");
    ask.set_busy(&mut film.ui, true);
    ask.focus(&mut film.ui);
    film.go(0.5);
    assert!(film.ui.wants_frame() && film.heard("Send").is_none(), "the light runs");
    film.ui.edit(EditCommand::Enter);
    film.click_the("Stop");
    assert_eq!((sent.get(), stopped.get(), &*ask.words()), (0, 1, "One"));
    ask.set_busy(&mut film.ui, false);
    film.rest();
    assert!(film.heard("Stop").is_none());
    film.click_the("Send");
    assert_eq!((sent.get(), stopped.get()), (1, 1));
}

#[test]
fn files_dropped_on_the_box_come_to_the_app() {
    let files = Rc::new(RefCell::new(Vec::new()));
    let log = files.clone();
    let ask = theme().prompt_box("Ask", |_, _, _| {}).on_files(move |_, _, files| log.borrow_mut().extend(files));
    let mut film = Film::of(div().w(360.).flex_col().child(ask.el()));
    let pos = point(100., 20.);
    let dropped = vec!["a.txt".into()];
    assert!(film.ui.files_over(pos, &dropped));
    film.go(0.3);
    let color = theme().focus;
    assert!(focus_drawn(&film.ui, color), "the border says that it takes them");
    film.ui.files_drop(pos, dropped);
    film.go(0.3);
    assert_eq!(files.borrow().len(), 1);
}

#[test]
fn a_box_in_a_view_that_is_drawn_again_keeps_its_words() {
    let ask = theme().prompt_box("Ask", |_, _, _| {});
    let kept = ask.clone();
    let view = View::new(0, move |n: &u32, _: &View<_>| div().w(360.).child(kept.el()).child(text(n.to_string())));
    let mut film = Film::of(view.el());
    ask.focus(&mut film.ui);
    film.write("One");
    view.update(&mut film.ui, |n| *n += 1);
    film.go(0.1);
    film.write(" two");
    assert_eq!(ask.words(), "One two");
    ask.attach(&mut film.ui, Attachment::new(1, "a.txt"));
    view.update(&mut film.ui, |n| *n += 1);
    film.go(0.1);
    assert!(film.heard("a.txt").is_some());
}

#[test]
fn tab_goes_from_the_words_to_the_buttons() {
    let (mut film, ask, sent) = asking();
    ask.focus(&mut film.ui);
    film.write("One");
    let words = film.ui.focused();
    assert!(film.ui.key(&Key { name: "tab".into(), ..Default::default() }), "it leaves no Tab to the text");
    film.go(0.);
    assert_ne!(film.ui.focused(), words);
    film.enter();
    assert_eq!(sent.borrow().len(), 1);
    assert_eq!(film.ui.focused(), words, "the user writes on");
}

#[test]
fn what_the_app_does_with_the_box_in_its_handlers_shows() {
    let ask = theme().prompt_box("Ask", |ui, ask, _| {
        ask.attach(ui, Attachment::new(1, "answer.txt"));
        ask.set_busy(ui, true);
    });
    let ask = ask.on_stop(|ui, ask| ask.set_busy(ui, false)).tools(|ask| {
        let ask = ask.clone();
        theme().button("Attach").on_click(move |ui, _| ask.attach(ui, Attachment::new(2, "a.txt")))
    });
    let mut film = Film::of(div().w(360.).flex_col().child(ask.el()));
    film.go(0.3);
    film.click_the("Attach");
    film.go(0.3);
    film.click_the("Send");
    film.go(0.3);
    assert!(ask.is_busy());
    assert_eq!(ask.attachments(), [Attachment::new(1, "answer.txt")]);
    film.click_the("Stop");
    assert!(!ask.is_busy());
}

// The steps.

fn thinking(reduced: bool) -> (Film, ThinkingSteps) {
    let steps = theme().thinking_steps("Thinking");
    let film = Film::with_motion(div().w(360.).flex_col().child(steps.el()), reduced);
    (film, steps)
}

fn high(film: &Film) -> f32 {
    film.ui.bounds(widget(&film.ui)).expect("laid out").h
}

#[test]
fn steps_come_one_by_one_and_fold_at_the_end() {
    for reduced in [false, true] {
        let (mut film, steps) = thinking(reduced);
        film.go(0.5);
        let title = high(&film);
        steps.push(&mut film.ui, "Read");
        film.go(0.5);
        let one = high(&film);
        steps.push(&mut film.ui, "Count");
        steps.note(&mut film.ui, "There are three.");
        film.go(0.5);
        let two = high(&film);
        assert!(title < one && one < two, "{title}, {one}, {two}");
        assert!(film.heard("Read").is_some() && film.heard("Count").is_some());
        steps.finish(&mut film.ui, "Done");
        steps.push(&mut film.ui, "Late");
        film.go(1.);
        assert!(!steps.is_open() && film.sleeps());
        assert!(high(&film) <= title);
        assert!(film.heard("Count").is_none(), "folded steps are not there for a screen reader");
        steps.set_open(&mut film.ui, true);
        film.go(1.);
        assert!(film.sleeps() && film.heard("Count").is_some() && film.heard("Late").is_none());
        assert_eq!(high(&film), two);
    }
}

#[test]
fn the_time_counts_while_it_thinks() {
    let (mut film, steps) = thinking(false);
    let shows = |film: &Film, time: &str| film.ui.access_tree().iter().any(|node| node.label.contains(time));
    film.go(2.3);
    assert!(shows(&film, "0:02"));
    film.go(60.);
    assert!(shows(&film, "1:02"));
    steps.finish(&mut film.ui, "Done");
    film.go(3.);
    assert!(shows(&film, "1:02") && film.sleeps());
}

#[test]
fn a_fold_can_turn_round_on_the_way() {
    let (mut film, steps) = thinking(false);
    steps.push(&mut film.ui, "Read");
    film.go(0.5);
    let open = high(&film);
    steps.set_open(&mut film.ui, false);
    film.go(0.1);
    let on_the_way = high(&film);
    assert!(on_the_way < open);
    steps.set_open(&mut film.ui, true);
    film.go(0.);
    assert!((high(&film) - on_the_way).abs() < 8., "{} and {on_the_way}", high(&film));
    film.go(1.);
    assert_eq!(high(&film), open);
}

#[test]
fn a_key_folds_the_steps() {
    let (mut film, steps) = thinking(false);
    steps.push(&mut film.ui, "Read");
    film.go(0.5);
    film.ui.focus_next();
    film.enter();
    film.go(0.5);
    assert!(!steps.is_open());
    film.enter();
    assert!(steps.is_open());
}

#[test]
fn steps_in_a_view_that_is_drawn_again_go_on() {
    let steps = theme().thinking_steps("Thinking");
    let kept = steps.clone();
    let view = View::new(0, move |n: &u32, _: &View<_>| -> El {
        div().w(360.).flex_col().child(kept.el()).child(text(n.to_string()))
    });
    let mut film = Film::of(view.el());
    steps.push(&mut film.ui, "Read");
    film.go(1.5);
    view.update(&mut film.ui, |n| *n += 1);
    film.go(1.);
    assert!(film.heard("Read").is_some());
    assert!(film.ui.access_tree().iter().any(|node| node.label.contains("0:02")), "the time goes on");
    steps.finish(&mut film.ui, "Done");
    view.update(&mut film.ui, |n| *n += 1);
    film.go(1.);
    assert!(film.sleeps() && film.heard("Read").is_none());
}
