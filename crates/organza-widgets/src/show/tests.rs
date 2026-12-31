//! The widgets of this module in use: by the pointer, the keyboard and a screen reader, on the way and at rest, with
//! reduced motion and in a view that draws them again.

use std::cell::Cell;
use std::rc::Rc;

use organza::scene::KIND_QUAD;
use organza::style::{Dimension, Display, Overflow};
use organza::{
    AccessNode, AccessValue, El, Event, Key, NodeId, Overlay, Point, Rect, Role, Slot, Ui, View, div, point, rgb, text,
};

use crate::test_support::*;
use crate::{Theme, Value, Work};

fn theme() -> Theme {
    Theme::light()
}

impl Film {
    fn press(&mut self, at: Point) {
        self.ui.dispatch(Event::MouseMove { pos: at });
        self.ui.dispatch(Event::MouseDown { pos: at });
    }

    fn release(&mut self, at: Point) {
        self.ui.dispatch(Event::MouseUp { pos: at });
    }

    fn click(&mut self, at: Point) {
        self.press(at);
        self.release(at);
    }

    fn key(&mut self, name: &str) -> bool {
        self.ui.key(&Key { name: name.into(), ..Default::default() })
    }

    /// What a screen reader finds under this name.
    fn named(&self, label: &str) -> Option<AccessNode> {
        self.ui.access_tree().into_iter().find(|node| node.label == label)
    }

    fn at(&self, label: &str) -> Rect {
        self.named(label).unwrap_or_else(|| panic!("no {label}")).bounds
    }

    fn click_on(&mut self, label: &str) {
        let at = middle(self.at(label));
        self.click(at);
    }

    fn rests(&self) -> bool {
        !self.ui.wants_frame() && self.ui.next_wake().is_none()
    }

    /// All that is seen, in no order.
    fn seen(&self) -> Vec<String> {
        let mut seen: Vec<_> =
            self.drawn(|i| (i.color, i.border_color) != (0, 0)).iter().map(|i| format!("{i:?}")).collect();
        seen.sort();
        seen
    }

    /// Whether anything of this colour is drawn.
    fn shows(&self, color: organza::Color) -> bool {
        focus_drawn(&self.ui, color)
    }
}

fn middle(r: Rect) -> Point {
    point(r.x + r.w / 2., r.y + r.h / 2.)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

fn width(ui: &Ui, id: NodeId) -> f32 {
    ui.bounds(id).expect("laid out").w
}

/// A counter of calls.
fn counting() -> (Rc<Cell<usize>>, impl FnMut(&mut Ui, NodeId)) {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    (count, move |_: &mut Ui, _: NodeId| counted.set(counted.get() + 1))
}

// Before and after.

#[test]
fn the_line_between_two_pictures_follows_the_pointer_and_the_keys() {
    let (log, at) = (Log::default(), Value::new(0.5));
    let el = theme().before_after(div(), div(), &at, logging(&log)).access_label("Photo");
    let mut film = Film::of(div().flex_col().items_start().child(el.w(200.).h(100.)));
    film.press(point(60., 20.));
    assert_eq!(at.get(), 0.3, "a press brings the line under the pointer");
    film.ui.dispatch(Event::MouseMove { pos: point(400., 90.) });
    film.release(point(400., 90.));
    assert_eq!(*log.borrow(), [0.3, 1.], "no further than the edge");
    film.ui.focus_next();
    for (name, wanted) in [("left", 0.95), ("home", 0.), ("left", 0.), ("right", 0.05), ("end", 1.)] {
        film.key(name);
        assert!((at.get() - wanted).abs() < 1e-5, "{name}: {}", at.get());
    }
    assert!(!film.key("a"));
    assert_eq!(log.borrow().len(), 6, "a key that changes nothing says nothing");
    at.set(&mut film.ui, f32::NAN);
    film.go(0.5);
    assert_eq!(film.named("Photo").unwrap().value, AccessValue::Number { now: 0., min: 0., max: 1. });
    assert!(film.rests());
}

#[test]
fn both_pictures_keep_their_size_wherever_the_line_is() {
    let (one, two, at) = (Slot::default(), Slot::default(), Value::new(0.5));
    let el = theme().before_after(div().slot(&one), div().slot(&two), &at, |_, _| {}).w(200.).h(100.);
    let mut film = Film::of(div().flex_col().items_start().child(el));
    for share in [0.5, 0.01, 0.73, 1.] {
        at.set(&mut film.ui, share);
        film.go(0.);
        for picture in [&one, &two] {
            let b = film.ui.bounds(picture.get().unwrap()).unwrap();
            assert!(near(b.w, 200.) && near(b.h, 100.) && near(b.x, 0.), "{share}: {b:?}");
        }
    }
}

// The endless row.

const NEWS: [&str; 4] = ["One", "Two", "Three", "Four"];

/// Where the item `label` is drawn, from the left edge of the window.
fn left(film: &Film, label: &str) -> f32 {
    film.at(label).x
}

fn news(speed: f32) -> El {
    let t = theme();
    div().w(400.).flex_col().child(t.endless_row(NEWS.map(|name| t.button(name)), speed)).child(div().h(200.))
}

#[test]
fn a_row_without_an_end_goes_by_and_stands_under_the_pointer() {
    let mut film = Film::of(news(60.));
    let before = left(&film, "Four");
    film.go(1.);
    let went = before - left(&film, "Four");
    assert!((went - 60.).abs() < 3., "{went}");
    film.point_at(200., 10.);
    film.go(1.5);
    assert!(!film.ui.wants_frame(), "it asks for no frame while it stands");
    let stands = left(&film, "Four");
    film.go(0.5);
    assert_eq!(left(&film, "Four"), stands);
    film.point_at(200., 250.);
    film.go(1.);
    assert!(left(&film, "Four") < stands - 20., "it goes on");
}

#[test]
fn an_item_that_gets_the_focus_comes_into_view() {
    let mut film = Film::of(news(-80.));
    film.go(2.2);
    for name in NEWS {
        film.ui.focus_next();
        film.go(1.5);
        assert!(film.named(name).unwrap().focused);
        let b = film.at(name);
        assert!(b.x > -0.5 && b.x + b.w < 400.5, "{name} is at {b:?}");
    }
}

#[test]
fn a_row_nobody_sees_asks_for_no_frame() {
    let shown = Slot::default();
    let mut film = Film::of(div().child(news(60.).slot(&shown)));
    film.ui.set_style(shown.get().unwrap(), |s| s.display = Display::None);
    film.go(0.1);
    assert!(!film.ui.wants_frame());
    film.ui.set_style(shown.get().unwrap(), |s| s.display = Display::Flex);
    film.go(1.2);
    assert!(film.ui.wants_frame(), "it goes on when it is seen again");
}

#[test]
fn a_row_at_rest_is_moved_by_hand() {
    for (speed, reduced) in [(60., true), (0., false)] {
        let wide = || NEWS.map(|name| theme().button(name).w(150.));
        let row = theme().endless_row(wide(), speed);
        let mut film = Film::with_motion(div().w(400.).flex_col().child(row), reduced);
        film.go(0.5);
        assert!(film.rests());
        assert_eq!((left(&film, "One"), left(&film, "Two")), (6., 188.), "side by side");
        film.point_at(200., 10.);
        film.ui.dispatch(Event::Scroll { pos: point(200., 10.), delta: point(50., 5.) });
        film.go(0.5);
        assert!(near(left(&film, "Two"), 138.) && film.rests(), "{}", left(&film, "Two"));
    }
}

#[test]
fn a_row_at_rest_that_gets_another_width_has_its_items_in_it() {
    for (speed, reduced) in [(60., true), (0., false)] {
        let place = Slot::default();
        let row = theme().endless_row(NEWS.map(|name| theme().button(name).w(150.)), speed);
        let mut film = Film::with_motion(div().slot(&place).w(200.).flex_col().child(row), reduced);
        film.ui.dispatch(Event::Scroll { pos: point(100., 10.), delta: point(120., 0.) });
        film.go(0.5);
        for wide in [390., 260., 330.] {
            film.ui.set_style(place.get().unwrap(), |s| s.size.width = Dimension::Length(wide));
            film.go(0.);
            for name in NEWS {
                let at = film.at(name);
                let seen = (at.x + at.w).min(wide - 6.) - at.x.max(6.);
                let id = film.named(name).unwrap().id;
                let shows = film.ui.paint(film.ui.parent(id).unwrap()).unwrap().opacity;
                assert!(near(shows * 96., seen.clamp(0., 96.)), "{name} at {at:?} in {wide} shows by {shows}");
            }
            assert!(film.rests());
        }
    }
}

#[test]
fn a_row_at_rest_whose_items_get_another_width_is_put_anew() {
    for (speed, reduced) in [(60., true), (0., false)] {
        let view = View::new("", move |more: &&str, _: &View<&str>| {
            let items = NEWS.map(|name| theme().button(&format!("{name}{more}")).access_label(name));
            div().w(200.).flex_col().child(theme().endless_row(items, speed))
        });
        let mut film = Film::with_motion(view.el(), reduced);
        let push = |film: &mut Film, by| {
            film.ui.dispatch(Event::Scroll { pos: point(100., 10.), delta: point(by, 0.) });
            film.go(0.1);
        };
        push(&mut film, 70.);
        for more in [" and more words", ""] {
            view.update(&mut film.ui, |words| *words = more);
            film.go(0.);
            let places = NEWS.map(|name| left(&film, name));
            push(&mut film, 0.01);
            for (name, place) in NEWS.into_iter().zip(places) {
                assert!(near(left(&film, name), place), "{name} was at {place} and is at {}", left(&film, name));
            }
        }
    }
}

/// The box that cuts the items of a row. Each of them is a layer of its own.
fn cuts(film: &Film, item: &str) -> Rect {
    let mut at = film.named(item).unwrap().id;
    while film.ui.style(at).unwrap().overflow.x != Overflow::Hidden {
        at = film.ui.parent(at).unwrap();
    }
    film.ui.bounds(at).unwrap()
}

#[test]
fn an_item_with_the_focus_has_its_whole_ring_in_view() {
    for (speed, reduced) in [(60., false), (60., true), (0., false)] {
        let row = theme().endless_row(NEWS.map(|name| theme().button(name).w(150.)), speed);
        let page = div().size_full().p(10.).flex_col().child(div().w(300.).flex_col().child(row));
        let mut film = Film::with_motion(page, reduced);
        film.go(1.);
        for name in NEWS {
            film.ui.focus_next();
            film.go(1.5);
            let (item, cut) = (film.at(name), cuts(&film, name));
            assert!(film.shows(theme().focus), "{name}");
            let sides = cut.x <= item.x - 4. && item.x + item.w + 4. <= cut.x + cut.w;
            let ends = cut.y <= item.y - 4. && item.y + item.h + 4. <= cut.y + cut.h;
            assert!(sides && ends, "{name} at {item:?} in {cut:?}");
        }
    }
}

#[test]
fn a_row_leaves_the_place_around_it_to_others() {
    let (log, place) = (Log::default(), Slot::default());
    let button = |name: &'static str| {
        let log = log.clone();
        theme().button(name).on_click(move |_, _| log.borrow_mut().push(name))
    };
    let row = theme().endless_row(NEWS.map(|name| theme().button(name).w(150.)), 0.);
    let middle = div().flex_row().child(button("Left"));
    let middle = middle.child(div().slot(&place).w(200.).flex_col().child(row)).child(button("Right"));
    let page = div().flex_col().items_start().child(button("Above").w(300.)).child(middle);
    let mut film = Film::of(page.child(button("Below").w(300.)));
    let r = film.ui.bounds(place.get().unwrap()).unwrap();
    film.ui.dispatch(Event::Scroll { pos: point(r.x + 50., r.y + 20.), delta: point(40., 0.) });
    film.go(0.5);
    let (x, y) = (r.x + 100., r.y + r.h / 2.);
    for by_key in [false, true] {
        if by_key {
            film.ui.focus_visible(film.named("Two").unwrap().id);
            film.go(0.5);
        }
        assert_eq!(cuts(&film, "Two"), r, "nothing is drawn beside the row");
        for at in [point(x, r.y - 1.), point(x, r.y + r.h + 1.), point(r.x - 1., y), point(r.x + r.w + 1., y)] {
            film.click(at);
        }
        assert_eq!(std::mem::take(&mut *log.borrow_mut()), ["Above", "Below", "Left", "Right"]);
    }
}

#[test]
fn a_row_goes_on_when_the_item_with_the_focus_is_taken_away() {
    let view = View::new(4, |count: &usize, _: &View<usize>| {
        let items = NEWS[..*count].iter().map(|name| theme().button(name));
        div().w(400.).flex_col().child(theme().endless_row(items, 60.))
    });
    let mut film = Film::of(view.el());
    (0..4).for_each(|_| film.ui.focus_next());
    film.go(1.5);
    assert!(!film.ui.wants_frame(), "it stands for the focus");
    view.update(&mut film.ui, |count| *count = 4);
    film.go(1.);
    assert!(film.named("Four").unwrap().focused && !film.ui.wants_frame(), "and when it is drawn again");
    view.update(&mut film.ui, |count| *count = 3);
    film.go(1.);
    let before = left(&film, "One");
    film.go(0.2);
    assert!(film.ui.wants_frame() && left(&film, "One") != before);
}

// The busy card.

#[test]
fn the_light_of_a_busy_card_runs_only_while_it_is_busy() {
    let busy = Value::new(false);
    let mut film = Film::of(theme().busy_card(text("One"), &busy));
    film.go(0.1);
    assert!(film.rests());
    let quiet = film.drawn(|_| true).len();
    busy.set(&mut film.ui, true);
    film.go(3.);
    assert!(film.ui.wants_frame() && film.drawn(|_| true).len() > quiet);
    busy.set(&mut film.ui, false);
    film.rest();
    assert!(film.rests());
    assert_eq!(film.drawn(|_| true).len(), quiet);
}

#[test]
fn a_busy_card_shines_all_round_with_reduced_motion() {
    let mut film = Film::with_motion(theme().busy_card(text("One"), true), true);
    film.go(0.2);
    assert!(film.rests());
    film.ui.set_reduced_motion(false);
    film.go(0.5);
    assert!(film.ui.wants_frame(), "the light runs when motion is back");
    film.ui.set_reduced_motion(true);
    film.go(0.2);
    assert!(film.rests());
}

/// A card and a button in a view that has the state in itself, or in values that the app holds.
fn working(state: &(Work, u32), held: &Option<(Value<bool>, Value<Work>)>) -> El {
    let (t, never) = (theme(), |_: &mut Ui, _: NodeId| {});
    let (card, button) = match held {
        Some((busy, work)) => (t.busy_card(text("One"), busy), t.work_button(WORDS, work, never)),
        None => (t.busy_card(text("One"), state.0 == Work::Busy), t.work_button(WORDS, state.0, never)),
    };
    let rows = div().size_full().flex_col().items_start().child(card.w(200.)).child(button);
    rows.child(text(state.1.to_string()))
}

/// What is drawn tells more than what a screen reader hears: a widget may go on with a node that is gone.
#[test]
fn a_view_that_draws_work_again_shows_what_one_made_anew_does() {
    for (by_value, reduced) in [(false, false), (false, true), (true, false), (true, true)] {
        let held = by_value.then(|| (Value::new(false), Value::new(Work::Idle)));
        let kept = held.clone();
        let view = View::new((Work::Idle, 0), move |state: &(Work, u32), _: &View<_>| working(state, &kept));
        let mut film = Film::with_motion(view.el(), reduced);
        let steps = [Work::Busy, Work::Done, Work::Busy, Work::Failed, Work::Idle, Work::Busy, Work::Idle];
        for (step, work) in steps.into_iter().enumerate() {
            if let Some((busy, value)) = &held {
                busy.set(&mut film.ui, work == Work::Busy);
                value.set(&mut film.ui, work);
                film.go(0.1);
            }
            view.update(&mut film.ui, |state| *state = (work, step as u32));
            film.go(1.);
            let when = format!("{work:?} at step {step}, by a value: {by_value}, reduced: {reduced}");
            if work == Work::Busy && !reduced {
                let before = film.seen();
                film.go(0.1);
                assert!(film.ui.wants_frame() && before != film.seen(), "{when}");
                continue;
            }
            film.rest();
            let mut anew = Film::with_motion(working(&(work, step as u32), &None), reduced);
            anew.go(0.5);
            assert!(film.seen() == anew.seen(), "{when}: {:#?} and {:#?}", film.seen(), anew.seen());
        }
    }
}

// Confetti.

#[test]
fn confetti_flies_when_the_number_grows_and_lets_clicks_through() {
    let (bursts, (count, press)) = (Value::new(3), counting());
    let button = theme().button("Go").on_click(press);
    let mut film = Film::of(theme().confetti(div().size_full().flex_col().items_start().child(button), &bursts));
    film.go(0.1);
    assert!(film.rests(), "nothing flies for a number that was there");
    let quiet = film.drawn(|_| true).len();
    bursts.set(&mut film.ui, 4);
    film.go(0.5);
    assert!(film.drawn(|_| true).len() > quiet + 100);
    film.click_on("Go");
    assert_eq!(count.get(), 1);
    film.rest();
    assert_eq!(film.drawn(|_| true).len(), quiet);
    bursts.set(&mut film.ui, 0);
    film.go(0.);
    assert!(film.rests(), "nor for a smaller one");
}

#[test]
fn many_bursts_at_a_time_are_drawn_as_a_few_and_none_with_reduced_motion() {
    let bursts = Value::new(0);
    let mut film = Film::of(theme().confetti(div().size_full(), &bursts));
    for n in 1..=20 {
        bursts.set(&mut film.ui, n);
        film.go(0.);
    }
    assert!(film.drawn(|_| true).len() < 1300);
    film.ui.set_reduced_motion(true);
    film.go(0.1);
    assert_eq!((film.rests(), film.drawn(|_| true).len()), (true, 0));
    bursts.set(&mut film.ui, 21);
    film.go(0.1);
    assert!(film.rests());
}

// The button to hold.

/// A button to hold at the upper left of a page, and how often it was confirmed.
fn held(reduced: bool) -> (Film, Rc<Cell<usize>>, Point) {
    let (count, confirm) = counting();
    let button = theme().hold_button("Delete", confirm);
    let film = Film::with_motion(div().size_full().flex_col().items_start().child(button), reduced);
    (film, count, point(20., 15.))
}

/// Whether a button to hold is filled in part. Its words have the same colour.
fn fills(film: &Film) -> bool {
    !film.drawn(|i| i.kind == KIND_QUAD && i.color == theme().danger.pack_premul()).is_empty()
}

#[test]
fn a_button_to_hold_confirms_once_when_it_was_held_long_enough() {
    for reduced in [false, true] {
        let (mut film, count, at) = held(reduced);
        film.press(at);
        film.go(0.7);
        assert_eq!(count.get(), 0);
        assert!(fills(&film));
        film.go(0.4);
        assert_eq!(count.get(), 1, "reduced: {reduced}");
        film.go(2.);
        film.release(at);
        film.go(1.);
        assert_eq!(count.get(), 1, "the release is no press of its own");
        assert!(film.rests());
    }
}

#[test]
fn a_button_let_go_too_early_or_left_does_nothing() {
    for reduced in [false, true] {
        let (mut film, count, at) = held(reduced);
        film.press(at);
        film.go(0.5);
        film.release(at);
        film.go(1.);
        assert!(film.rests() && film.named("Delete").unwrap().value == AccessValue::None);
        film.press(at);
        film.go(0.5);
        film.point_at(300., 200.);
        film.go(2.);
        film.release(point(300., 200.));
        film.go(4.);
        assert_eq!(count.get(), 0, "reduced: {reduced}");
        assert!(film.rests());
    }
}

#[test]
fn a_button_to_hold_takes_two_presses_of_a_key_or_a_screen_reader() {
    for reduced in [false, true] {
        let (mut film, count, _) = held(reduced);
        film.ui.focus_next();
        assert!(film.key("enter"));
        film.go(0.5);
        film.key("enter");
        assert_eq!(count.get(), 0, "it is not full yet");
        film.go(0.6);
        assert_eq!(film.named("Delete").unwrap().value, AccessValue::Toggled(true));
        film.key("space");
        assert_eq!(count.get(), 1);
        film.go(1.);
        let id = film.named("Delete").unwrap().id;
        assert!(film.ui.access_press(id));
        film.go(1.1);
        assert!(film.ui.access_press(id));
        assert_eq!(count.get(), 2);
        film.go(1.);
        film.key("enter");
        film.go(1.1);
        film.go(3.2);
        assert_eq!(film.named("Delete").unwrap().value, AccessValue::None, "it waits three seconds");
        film.key("enter");
        film.go(0.2);
        assert!(film.key("escape"));
        film.go(4.);
        assert_eq!(count.get(), 2);
        assert!(film.rests());
    }
}

#[test]
fn a_key_held_down_confirms_once() {
    for reduced in [false, true] {
        let (mut film, count, _) = held(reduced);
        film.ui.focus_next();
        // A key comes again after half a second, and then 30 times in each.
        film.key("enter");
        film.go(0.5);
        for _ in 0..200 {
            film.key("enter");
            film.go(1. / 60.);
        }
        assert_eq!(count.get(), 1, "reduced: {reduced}");
        // The slowest one comes again after a second.
        for _ in 0..4 {
            film.go(1.);
            film.key("enter");
        }
        assert_eq!(count.get(), 1);
        film.go(1.3);
        assert!(film.rests());
        film.key("enter");
        film.go(1.);
        film.key("enter");
        assert_eq!(count.get(), 2, "it counts again when it was let go");
    }
}

#[test]
fn a_button_turned_off_or_hidden_while_it_is_held_confirms_nothing() {
    let off: [fn(&mut Ui, NodeId, bool); 2] = [
        |ui, id, off| ui.set_disabled(id, off),
        |ui, id, off| ui.set_style(id, |s| s.display = if off { Display::None } else { Display::Flex }),
    ];
    for (by, reduced) in [(0, false), (0, true), (1, false), (1, true)] {
        let ((count, confirm), place) = (counting(), Slot::default());
        let button = theme().hold_button("Delete", confirm);
        let place_el = div().slot(&place).flex_col().items_start().child(button);
        let mut film = Film::with_motion(div().size_full().child(place_el), reduced);
        let (at, place) = (point(20., 15.), place.get().unwrap());
        film.press(at);
        film.go(0.5);
        off[by](&mut film.ui, place, true);
        film.go(2.);
        assert_eq!(count.get(), 0, "by {by}, reduced: {reduced}");
        film.release(at);
        off[by](&mut film.ui, place, false);
        film.go(1.);
        assert!(film.rests() && !fills(&film), "it is empty again");
        film.press(at);
        film.go(1.2);
        assert_eq!(count.get(), 1, "it can be held again");
    }
}

#[test]
fn a_release_over_a_button_that_was_off_for_a_moment_is_no_press() {
    for reduced in [false, true] {
        let (mut film, count, at) = held(reduced);
        let id = film.named("Delete").unwrap().id;
        film.press(at);
        film.go(0.3);
        film.ui.set_disabled(id, true);
        film.go(0.3);
        film.ui.set_disabled(id, false);
        film.go(0.1);
        film.release(at);
        film.go(0.5);
        assert!(!fills(&film) && film.rests(), "nobody presses it");
        film.click(at);
        film.go(2.);
        assert_eq!(count.get(), 0, "a short press is none, reduced: {reduced}");
        assert!(film.ui.access_press(id));
        film.go(1.1);
        assert!(film.ui.access_press(id));
        assert_eq!(count.get(), 1, "one of a screen reader still is");
    }
}

/// No click comes of such a release, and the next one is a press by a screen reader.
#[test]
fn a_press_that_ends_over_a_button_that_is_off_or_covered_leaves_nothing() {
    for covered in [false, true] {
        let (mut film, count, at) = held(false);
        let id = film.named("Delete").unwrap().id;
        film.press(at);
        film.go(0.3);
        let overlay = Overlay { modal: true, ..Default::default() };
        let over = covered.then(|| film.ui.open_overlay(div().size_full(), overlay));
        film.ui.set_disabled(id, !covered);
        film.go(0.1);
        film.release(at);
        film.ui.set_disabled(id, false);
        over.into_iter().for_each(|over| film.ui.close_overlay(over));
        film.go(1.);
        assert!(film.rests() && !fills(&film));
        assert!(film.ui.access_press(id));
        film.go(1.1);
        assert!(film.ui.access_press(id));
        assert_eq!(count.get(), 1, "covered: {covered}");
    }
}

// The island.

fn island(open: impl Into<Value<bool>>, log: &Log<bool>) -> El {
    let more = div().w(260.).h(120.).child(theme().button("Pause").on_click(|_, _| {}));
    let more = more.child(theme().slider(0.5, |_, _| {}).access_label("Loud"));
    theme().island(div().w(60.).h(14.), more, open, logging(log)).access_label("Music")
}

#[test]
fn an_island_grows_to_what_it_holds_and_back() {
    let log = Log::default();
    let mut film = Film::of(div().w(400.).flex_col().child(island(false, &log)));
    let (small, large) = ((94., 34.), (262., 122.));
    let size = |film: &Film| (film.at("Music").w, film.at("Music").h);
    assert_eq!(size(&film), small);
    assert!(near(film.at("Music").x, (400. - 94.) / 2.), "in the middle");
    assert!(film.named("Pause").is_none());
    film.click_on("Music");
    film.go(0.1);
    let half = size(&film);
    assert!(half.0 > small.0 + 10. && half.0 < large.0 - 10., "{half:?}");
    film.rest();
    assert_eq!((size(&film), film.named("Music").unwrap().expanded), (large, Some(true)));
    for control in ["Pause", "Loud"] {
        film.click_on(control);
        film.rest();
        assert_eq!(size(&film), large, "a press on {control} does not close it");
    }
    film.key("escape");
    film.go(0.1);
    // On the way back it opens again from where it is.
    let half = size(&film);
    film.key("enter");
    film.go(0.);
    assert!((size(&film).0 - half.0).abs() < 25., "{half:?} {:?}", size(&film));
    film.key("space");
    film.rest();
    assert_eq!(size(&film), small);
    assert_eq!(*log.borrow(), [true, false, true, false]);
    assert!(film.rests());
}

#[test]
fn an_island_closed_by_escape_has_the_focus_itself() {
    for reduced in [false, true] {
        let mut film = Film::with_motion(div().w(400.).flex_col().child(island(true, &Log::default())), reduced);
        film.ui.focus_next();
        film.ui.focus_next();
        assert!(film.named("Pause").unwrap().focused);
        assert!(film.key("escape"));
        film.rest();
        assert!(film.named("Music").unwrap().focused && film.named("Pause").is_none());
        assert_eq!(film.at("Music").w, 94.);
    }
}

#[test]
fn an_island_in_a_view_grows_as_softly_as_one_alone() {
    let widths = |film: &mut Film| {
        film.click_on("Music");
        (0..40).map(|_| (film.go(0.), film.at("Music").w).1).collect::<Vec<_>>()
    };
    let alone = widths(&mut Film::of(div().w(400.).flex_col().child(island(false, &Log::default()))));
    let view = View::new(false, |open: &bool, view: &View<bool>| {
        let more = div().w(260.).h(120.).child(theme().button("Pause"));
        let turn = view.on_value(|open: &mut bool, now| *open = now);
        div().flex_col().child(theme().island(div().w(60.).h(14.), more, *open, turn).access_label("Music"))
    });
    let held = widths(&mut Film::of(view.el()));
    assert!(alone.iter().zip(&held).all(|(a, b)| near(*a, *b)), "{alone:?} {held:?}");
    assert!(view.read(|open| *open));
}

// The launch bar.

fn bar(log: &Log<usize>) -> El {
    let icons = ["Mail", "Music", "Notes"].map(|name| (name, div().bg(rgb(0xff0000))));
    div().size_full().pt(120.).pl(100.).flex_col().items_start().child(theme().launch_bar(icons, logging(log)))
}

#[test]
fn icons_grow_near_the_pointer_and_rest_when_it_leaves() {
    let mut film = Film::of(bar(&Log::default()));
    let rest = ["Mail", "Music", "Notes"].map(|name| film.at(name));
    assert!(rest.iter().all(|r| r.w == 48.));
    let over = middle(rest[1]);
    film.point_at(over.x, over.y);
    film.rest();
    let [mail, music, notes] = ["Mail", "Music", "Notes"].map(|name| film.at(name));
    assert!(music.w > 75. && mail.w > 50. && mail.w < music.w && near(mail.w, notes.w), "{mail:?} {music:?} {notes:?}");
    assert!(near(middle(music).x, over.x), "it stays under the pointer");
    assert!(mail.x + mail.w < music.x && music.x + music.w < notes.x, "none lies on another");
    assert!(near(music.y + music.h, rest[1].y + 48.), "they grow from their lower edge");
    film.point_at(5., 5.);
    film.rest();
    assert_eq!(["Mail", "Music", "Notes"].map(|name| film.at(name)), rest);
    assert!(film.rests());
}

#[test]
fn a_launch_bar_is_one_stop_for_tab_and_the_arrows_go_through_it() {
    for reduced in [false, true] {
        let log = Log::default();
        let mut film = Film::with_motion(bar(&log), reduced);
        let music = middle(film.at("Music"));
        film.ui.focus_next();
        assert!(film.named("Mail").unwrap().focused);
        film.rest();
        assert!(film.at("Mail").w > 75., "the icon with the focus is the large one");
        for (name, wanted) in [("right", "Music"), ("end", "Notes"), ("right", "Mail"), ("left", "Notes")] {
            film.key(name);
            film.rest();
            assert!(film.named(wanted).unwrap().focused && film.at(wanted).w > 75., "{wanted}");
        }
        film.key("enter");
        film.rest();
        film.click(music);
        film.rest();
        assert_eq!(*log.borrow(), [2, 1], "the icon at the pointer is the one that stands there at rest");
        film.point_at(5., 5.);
        film.ui.blur();
        film.ui.focus_next();
        assert!(film.named("Music").unwrap().focused, "Tab comes back to the last one");
        film.rest();
        assert!(film.rests());
    }
}

#[test]
fn a_launch_bar_drawn_again_with_fewer_icons_goes_on() {
    let view = View::new(3, |count: &usize, _: &View<usize>| {
        let icons = ["Mail", "Music", "Notes"].iter().take(*count).map(|&name| (name, div()));
        div().p(100.).flex_col().items_start().child(theme().launch_bar(icons, |_, _| {}))
    });
    let mut film = Film::of(view.el());
    film.ui.focus_next();
    film.key("end");
    film.go(0.1);
    view.update(&mut film.ui, |count| *count = 1);
    film.rest();
    film.ui.focus_next();
    film.rest();
    assert!(film.named("Mail").unwrap().focused && film.named("Notes").is_none());
    view.update(&mut film.ui, |count| *count = 0);
    film.rest();
    film.point_at(105., 105.);
    film.rest();
}

#[test]
fn a_launch_bar_rests_when_the_icon_with_the_focus_is_taken_away() {
    for reduced in [false, true] {
        let view = View::new(3, |count: &usize, _: &View<usize>| {
            let icons = ["Mail", "Music", "Notes"].iter().take(*count).map(|&name| (name, div()));
            div().p(100.).flex_col().items_start().child(theme().launch_bar(icons, |_, _| {}))
        });
        let mut film = Film::with_motion(view.el(), reduced);
        let rest = ["Mail", "Music"].map(|name| film.at(name).w);
        film.ui.focus_next();
        film.key("end");
        film.rest();
        assert!(film.at("Music").w > 60.);
        view.update(&mut film.ui, |count| *count = 2);
        film.rest();
        assert_eq!(["Mail", "Music"].map(|name| film.at(name).w), rest, "reduced: {reduced}");
        film.ui.focus_next();
        film.rest();
        view.update(&mut film.ui, |count| *count = 3);
        film.rest();
        assert!(film.named("Music").unwrap().focused && film.at("Music").w > 75., "one that is there keeps it");
    }
}

// The card that opens.

struct Story {
    film: Film,
    open: Value<bool>,
    log: Log<bool>,
}

fn story(reduced: bool) -> Story {
    let (open, log) = (Value::new(false), Log::default());
    let page = || div().flex_col().child(div().h(100.)).child(theme().button("Done"));
    let card = theme().opening_card("The sea", || div().child(text("Sea")), page, &open, logging(&log));
    let next = theme().button("Next");
    let el = div().size_full().p(20.).flex_col().items_start().gap(10.).child(card.w(100.).h(80.)).child(next);
    Story { film: Film::with_motion(el, reduced), open, log }
}

/// The panel of the open page.
fn panel(ui: &Ui) -> Option<Rect> {
    ui.access_tree().into_iter().find(|node| node.role == Role::Dialog).map(|node| node.bounds)
}

#[test]
fn a_card_opens_to_its_page_and_closes_to_where_it_is() {
    let Story { mut film, open, log } = story(false);
    let card = film.at("The sea");
    film.click(middle(card));
    film.go(0.);
    let first = panel(&film.ui).expect("it is open");
    assert!((first.x - card.x).abs() < 12. && (first.w - card.w).abs() < 40., "{first:?} comes from {card:?}");
    film.go(0.1);
    let half = panel(&film.ui).unwrap();
    assert!(half.w > first.w && half.w < 330., "{half:?}");
    film.rest();
    let whole = panel(&film.ui).unwrap();
    assert!(near(whole.w, 352.) && near(whole.x, 24.) && near(middle(whole).y, 150.), "{whole:?}");
    assert!(film.named("Done").unwrap().focused, "the focus is on the page");
    film.key("escape");
    film.go(0.1);
    let back = panel(&film.ui).unwrap();
    assert!(back.w < whole.w && back.w > card.w, "{back:?}");
    film.rest();
    assert!(panel(&film.ui).is_none() && film.ui.overlays().is_empty());
    assert!(film.named("The sea").unwrap().focused, "the focus is back");
    assert_eq!((open.get(), log.borrow().clone(), film.rests()), (false, vec![true, false], true));
}

#[test]
fn the_page_of_a_card_closes_by_its_button_and_by_a_press_beside_it() {
    for reduced in [false, true] {
        let Story { mut film, open, log } = story(reduced);
        film.ui.focus_next();
        film.key("enter");
        film.rest();
        assert!(open.get() && film.named("The sea").is_some());
        open.set(&mut film.ui, false);
        film.rest();
        assert!(panel(&film.ui).is_none());
        assert_eq!(*log.borrow(), [true], "what the app does itself is not said to it");
        film.key("space");
        film.rest();
        film.click(middle(panel(&film.ui).unwrap()));
        film.rest();
        assert!(open.get(), "a press on the page leaves it open");
        film.click(point(5., 5.));
        film.rest();
        assert_eq!((open.get(), log.borrow().clone(), film.rests()), (false, vec![true, true, false], true));
    }
}

#[test]
fn a_card_turned_over_on_the_way_goes_on_from_where_it_is() {
    let Story { mut film, open, .. } = story(false);
    film.click_on("The sea");
    film.go(0.12);
    let half = panel(&film.ui).unwrap();
    film.key("escape");
    film.go(0.);
    assert!((panel(&film.ui).unwrap().w - half.w).abs() < 30.);
    film.go(0.05);
    open.set(&mut film.ui, true);
    film.go(0.);
    assert_eq!(film.ui.overlays().len(), 1, "it is the same page");
    film.rest();
    assert!(near(panel(&film.ui).unwrap().w, 352.));
}

#[test]
fn the_page_of_a_card_that_is_taken_away_goes_too() {
    let page = || div().h(50.);
    let view = View::new(true, move |shown: &bool, _: &View<bool>| {
        let card = theme().opening_card("The sea", div, page, true, |_, _| {}).w(100.).h(80.);
        div().size_full().when(*shown, |el| el.child(card))
    });
    let mut film = Film::of(view.el());
    film.rest();
    assert!(panel(&film.ui).is_some(), "one that is open from the start opens by itself");
    view.update(&mut film.ui, |shown| *shown = false);
    film.rest();
    assert!(film.ui.overlays().is_empty() && film.rests());
}

#[test]
fn a_card_that_a_view_opens_is_not_seen_under_its_page() {
    let color = rgb(0x123456);
    let view = View::new((false, 0), move |state: &(bool, u32), view: &View<(bool, u32)>| {
        let turn = view.on_value(|state: &mut (bool, u32), now| state.0 = now);
        let card = theme().opening_card("The sea", move || div().bg(color), || div().h(50.), state.0, turn);
        let page = div().size_full().p(20.).flex_col().items_start().child(card.w(100.).h(80.));
        page.child(text(state.1.to_string()))
    });
    let mut film = Film::of(view.el());
    let drawn = |film: &Film| film.drawn(|i| i.color == color.pack_premul()).len();
    for by_the_user in [true, false, true] {
        assert_eq!(drawn(&film), 1);
        if by_the_user {
            film.click_on("The sea")
        } else {
            view.update(&mut film.ui, |state| state.0 = true)
        }
        film.rest();
        assert_eq!((film.ui.overlays().len(), drawn(&film)), (1, 0), "by the user: {by_the_user}");
        view.update(&mut film.ui, |state| state.1 += 1);
        film.rest();
        assert_eq!((film.ui.overlays().len(), drawn(&film)), (1, 0), "drawn again");
        film.key("escape");
        film.rest();
        assert!(film.ui.overlays().is_empty() && !view.read(|state| state.0));
    }
}

// The drum.

const SIZES: [&str; 6] = ["Tiny", "Small", "Medium", "Large", "Huge", "Vast"];

fn drum(chosen: impl Into<Value<usize>>, log: &Log<usize>) -> El {
    let el = theme().wheel_picker(&SIZES, chosen, logging(log)).access_label("Size");
    div().size_full().flex_col().items_start().child(el)
}

fn says(film: &Film) -> AccessValue {
    film.named("Size").unwrap().value
}

#[test]
fn a_drum_turns_by_the_keys_and_says_its_option() {
    let log = Log::default();
    let mut film = Film::of(drum(1, &log));
    assert_eq!(says(&film), AccessValue::Text("Small".into()));
    film.ui.focus_next();
    for name in ["down", "right", "up", "end", "pagedown", "home", "home"] {
        assert!(film.key(name));
        film.go(0.05);
    }
    assert_eq!(*log.borrow(), [2, 3, 2, 5, 0], "a key that changes nothing says nothing");
    film.rest();
    assert_eq!(says(&film), AccessValue::Text("Tiny".into()));
    let id = film.named("Size").unwrap().id;
    assert!(film.ui.access_adjust(id, true));
    assert_eq!(log.borrow().last(), Some(&1));
    film.rest();
    assert!(film.rests());
}

#[test]
fn a_drum_is_dragged_to_a_whole_option_and_goes_on_when_it_is_thrown() {
    let go = |frames: usize, holds: f32| {
        let log = Log::default();
        let mut film = Film::of(drum(5, &log));
        film.press(point(80., 60.));
        for step in 1..=10 {
            film.point_at(80., 60. + 7.2 * step as f32);
            film.go(frames as f32 / 60.);
        }
        film.go(holds);
        film.release(point(80., 132.));
        film.rest();
        assert_eq!(log.borrow().len(), 1, "the option is said once");
        assert!(film.rests());
        log.borrow()[0]
    };
    let slow = go(4, 0.6);
    assert_eq!(slow, 3, "72 px are two options");
    assert!(go(0, 0.) < slow, "a quick one goes on by itself");
}

#[test]
fn a_press_and_a_wheel_turn_a_drum_too() {
    let (log, chosen) = (Log::default(), Value::new(2));
    let mut film = Film::of(drum(&chosen, &log));
    film.click(point(80., 94. + 34.));
    film.rest();
    assert_eq!(*log.borrow(), [3], "the option under the one in front");
    film.point_at(80., 94.);
    for _ in 0..6 {
        film.ui.dispatch(Event::Scroll { pos: point(80., 94.), delta: point(0., -12.) });
        film.go(0.);
    }
    film.go(1.);
    assert_eq!(*log.borrow(), [3, 1]);
    chosen.set(&mut film.ui, 9);
    film.rest();
    assert_eq!(says(&film), AccessValue::Text("Vast".into()));
    film.click(point(80., 94.));
    film.rest();
    assert!(film.rests());
}

#[test]
fn a_value_set_just_after_a_wheel_stays() {
    let (log, chosen) = (Log::default(), Value::new(0));
    let mut film = Film::of(drum(&chosen, &log));
    film.ui.dispatch(Event::Scroll { pos: point(80., 94.), delta: point(0., 40.) });
    film.go(0.05);
    chosen.set(&mut film.ui, 5);
    film.rest();
    film.go(0.5);
    assert_eq!((chosen.get(), says(&film), log.borrow().len()), (5, AccessValue::Text("Vast".into()), 0));
}

#[test]
fn a_drum_without_options_takes_all_that_it_gets() {
    let empty = theme().wheel_picker(&[], 3, |_, _| panic!("there is nothing to choose")).access_label("Size");
    let mut film = Film::of(div().flex_col().items_start().child(empty));
    film.ui.focus_next();
    ["down", "end", "home"].into_iter().for_each(|name| _ = film.key(name));
    film.click(point(80., 94.));
    film.ui.dispatch(Event::Scroll { pos: point(80., 94.), delta: point(0., 12.) });
    film.go(1.);
    assert!(film.rests());
}

// The button that shows its work.

const WORDS: [&str; 4] = ["Save", "Saving", "Saved", "Try again"];

#[test]
fn a_work_button_shows_each_state_and_takes_no_press_while_it_is_busy() {
    for reduced in [false, true] {
        let (work, (count, mut press)) = (Value::new(Work::Idle), counting());
        let begins = work.clone();
        let el = theme().work_button(WORDS, &work, move |ui, id| {
            press(ui, id);
            begins.set(ui, Work::Busy);
        });
        let mut film = Film::with_motion(div().size_full().flex_col().items_start().child(el), reduced);
        let id = film.named("Save").unwrap().id;
        let wide = width(&film.ui, id);
        film.click_on("Save");
        film.go(1.);
        assert!(film.named("Saving").unwrap().disabled);
        assert_eq!(film.ui.wants_frame(), !reduced, "the arc turns, but not with reduced motion");
        film.click(middle(film.at("Saving")));
        film.key("enter");
        assert_eq!(count.get(), 1);
        for (state, words, color) in
            [(Work::Done, "Saved", theme().success), (Work::Failed, "Try again", theme().danger)]
        {
            work.set(&mut film.ui, state);
            film.point_at(300., 200.);
            film.rest();
            assert!(!film.named(words).unwrap().disabled && film.shows(color), "{words}");
            assert!(film.rests());
        }
        assert_eq!(width(&film.ui, id), wide, "nothing beside it moves");
        film.key("enter");
        assert_eq!((count.get(), work.get()), (2, Work::Busy), "it can be tried again");
    }
}

#[test]
fn a_work_button_that_is_busy_from_the_start_turns() {
    let mut film = Film::of(theme().work_button(WORDS, Work::Busy, |_, _| {}));
    film.go(2.);
    assert!(film.ui.wants_frame());
    film.ui.set_reduced_motion(true);
    film.go(0.2);
    assert!(film.rests());
}

#[test]
fn disabled_ones_take_nothing() {
    let t = theme();
    let never = || |_: &mut Ui, _: NodeId| panic!("it is disabled");
    let page = div()
        .size_full()
        .flex_col()
        .items_start()
        .child(t.hold_button("One", never()).disabled(true))
        .child(t.work_button(WORDS, Work::Idle, never()).disabled(true))
        .child(t.launch_bar([("Two", div())], |_, _| panic!("it is disabled")).disabled(true))
        .child(t.island(text("Six"), div(), false, |_, _| panic!("it is disabled")).disabled(true));
    let mut film = Film::of(page);
    for (x, y) in [(20., 15.), (20., 50.), (30., 110.), (200., 160.)] {
        film.click(point(x, y));
        film.go(1.);
    }
    film.ui.focus_next();
    assert_eq!(film.ui.focused(), None);
}
