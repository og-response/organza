//! A pile of notifications in use: by the pointer, the keyboard and a screen reader, on the way and at rest, with reduced
//! motion, and in a view that draws its page again.

use organza::{Color, Rect, View, div, point, size};

use super::*;
use crate::test_support::*;

fn notice(key: u64, title: &str) -> Notice {
    Notice::new(key, title).words("More of it").time("now")
}

/// A pile of four that has come to rest, with the key 4 on top.
fn pile() -> (Film, NoticePile, Log<(&'static str, u64)>) {
    pile_with(false)
}

fn pile_with(reduced: bool) -> (Film, NoticePile, Log<(&'static str, u64)>) {
    let log = Log::default();
    let (pressed, removed) = (Rc::clone(&log), Rc::clone(&log));
    let pile = Theme::light().notice_pile(move |_, _, key| pressed.borrow_mut().push(("press", key)));
    let pile = pile.on_remove(move |_, _, key| removed.borrow_mut().push(("remove", key)));
    let mut film = Film::with_motion(div().w(300.).p(20.).flex_col().child(pile.el()), reduced);
    film.ui.set_viewport(size(400., 500.), 1.);
    for (key, title) in [(1, "One"), (2, "Two"), (3, "Six"), (4, "Ten")] {
        pile.push(&mut film.ui, notice(key, title));
    }
    film.go(0.05);
    film.rest();
    (film, pile, log)
}

fn card(film: &Film, title: &str) -> Rect {
    film.place(&format!("{title}, More of it, now"))
}

/// The room that the pile takes on the page.
fn high(film: &Film, pile: &NoticePile) -> f32 {
    film.ui.bounds(pile.state.root.get().unwrap()).unwrap().h
}

fn open(film: &mut Film) {
    let r = card(film, "Ten");
    film.point_at(r.center().x, r.y + 20.);
    film.go(0.);
    film.rest();
}

#[test]
fn they_lie_on_each_other_and_spread_under_the_pointer() {
    let (mut film, pile, _) = pile();
    assert!(film.sleeps() && !pile.is_open());
    let low = high(&film, &pile);
    let (top, second) = (card(&film, "Ten"), card(&film, "Six"));
    assert!(second.w < top.w && second.bottom() > top.bottom() && second.y < top.bottom());
    open(&mut film);
    assert!(pile.is_open() && high(&film, &pile) > low * 2.);
    let at = ["Ten", "Six", "Two", "One"].map(|title| card(&film, title));
    for (above, below) in at.iter().zip(&at[1..]) {
        assert!((below.y - above.bottom() - GAP).abs() < 1. && (below.w - above.w).abs() < 1.);
    }
    film.point_at(395., 495.);
    film.go(0.1);
    assert!(pile.is_open(), "it waits a little for the pointer to come back");
    film.go(0.3);
    assert!(!pile.is_open());
    film.rest();
    assert!((high(&film, &pile) - low).abs() < 0.5 && film.sleeps());
}

#[test]
fn a_new_one_falls_on_the_others() {
    let (mut film, pile, _) = pile();
    pile.push(&mut film.ui, notice(5, "New"));
    film.go(0.05);
    let first = card(&film, "New");
    film.rest();
    assert!(card(&film, "New").y > first.y + 5.);
    assert_eq!(pile.keys(), [5, 4, 3, 2, 1]);
    assert_eq!(film.ui.text(pile.state.count_words.get().unwrap()), Some("5"));
    pile.push(&mut film.ui, notice(3, "Other words"));
    film.go(0.1);
    assert_eq!(pile.keys(), [5, 4, 3, 2, 1], "one with a key that is there takes its place");
    assert!(film.heard("Other words, More of it, now").is_some());
}

#[test]
fn a_press_on_one_calls_the_app() {
    let (mut film, pile, log) = pile();
    open(&mut film);
    film.click_at(card(&film, "Two").center());
    assert_eq!(*log.borrow(), [("press", 2)]);
    film.click_the("Remove Two");
    assert_eq!(*log.borrow(), [("press", 2), ("remove", 2)]);
    film.rest();
    assert_eq!(pile.keys(), [4, 3, 1]);
    assert!(film.heard("Two, More of it, now").is_none());
}

#[test]
fn a_finger_spreads_them_with_its_first_tap() {
    let (mut film, pile, log) = pile();
    film.ui.set_pointer_is_finger(true);
    film.click_at(card(&film, "Ten").center());
    assert!(pile.is_open() && log.borrow().is_empty());
    film.rest();
    film.click_at(card(&film, "Ten").center());
    assert_eq!(*log.borrow(), [("press", 4)]);
}

#[test]
fn a_drag_to_a_side_throws_one_away() {
    let (mut film, pile, log) = pile();
    open(&mut film);
    let c = card(&film, "Six").center();
    film.drag(c, point(c.x + 30., c.y), 0.6);
    film.rest();
    assert!(log.borrow().is_empty(), "a short one comes back, and is no press");
    assert!((card(&film, "Six").center().x - c.x).abs() < 1.);
    film.drag(c, point(c.x + 130., c.y), 0.6);
    film.rest();
    open(&mut film);
    let c = card(&film, "Two").center();
    film.drag(c, point(c.x - 60., c.y), 0.05);
    assert_eq!(*log.borrow(), [("remove", 3), ("remove", 2)], "far, or fast");
    film.rest();
    assert_eq!(pile.keys(), [4, 1]);
    // The next press is one again.
    open(&mut film);
    film.click_at(card(&film, "One").center());
    assert_eq!(log.borrow().last(), Some(&("press", 1)));
}

#[test]
fn the_button_takes_all_away_and_the_pile_ends_at_nothing() {
    let (mut film, pile, log) = pile();
    open(&mut film);
    film.click_the("Clear all");
    assert_eq!(*log.borrow(), [("remove", 4), ("remove", 3), ("remove", 2), ("remove", 1)]);
    film.rest();
    assert!(pile.keys().is_empty() && high(&film, &pile) == 0.);
    film.point_at(395., 495.);
    film.go(0.5);
    assert!(film.sleeps());
    pile.push(&mut film.ui, notice(9, "Again"));
    film.go(0.1);
    film.rest();
    assert!(high(&film, &pile) > 40. && card(&film, "Again").w > 200.);
}

#[test]
fn keys_go_from_one_to_the_other_and_take_them_away() {
    let (mut film, pile, log) = pile();
    tab(&mut film.ui);
    film.rest();
    assert!(pile.is_open() && film.focused().starts_with("Ten"));
    for (name, to) in [("down", "Six"), ("end", "One"), ("up", "Two"), ("home", "Ten"), ("down", "Six")] {
        assert!(film.press_key(name));
        assert!(film.focused().starts_with(to), "{name}: {}", film.focused());
    }
    film.press_key("enter");
    film.press_key("delete");
    assert_eq!(*log.borrow(), [("press", 3), ("remove", 3)]);
    assert!(film.focused().starts_with("Two"), "the focus goes to the next one: {}", film.focused());
    film.rest();
    film.ui.blur();
    film.go(0.5);
    film.rest();
    assert!(!pile.is_open() && film.sleeps());
}

#[test]
fn with_reduced_motion_each_is_at_its_place_at_once() {
    let (mut film, pile, _) = pile_with(true);
    pile.push(&mut film.ui, notice(5, "New"));
    film.go(0.05);
    let at = card(&film, "New");
    assert!(film.sleeps() && at.h > 40.);
    pile.set_open(&mut film.ui, true);
    film.go(0.05);
    assert!(film.sleeps() && card(&film, "Ten").y > at.bottom());
    pile.clear(&mut film.ui);
    film.go(0.05);
    assert!(film.sleeps() && high(&film, &pile) == 0.);
}

#[test]
fn what_is_pushed_before_the_page_is_there_shows() {
    let pile = Theme::light().notice_pile(|_, _, _| {});
    let mut film = Film::of(div().w(10.));
    pile.push(&mut film.ui, notice(1, "One"));
    let root = film.ui.root();
    film.ui.append(root, div().w(300.).child(pile.el()));
    film.go(0.1);
    film.rest();
    assert!(card(&film, "One").h > 40. && high(&film, &pile) > 40.);
}

#[test]
fn a_view_that_draws_the_page_again_keeps_the_pile() {
    let pile = Theme::light().notice_pile(|_, _, _| {});
    let held = pile.clone();
    let view =
        View::new(0, move |n: &i32, _: &View<i32>| div().w(300.).flex_col().child(div().h(*n as f32)).child(held.el()));
    let mut film = Film::of(view.el());
    pile.push(&mut film.ui, notice(1, "One"));
    pile.push(&mut film.ui, notice(2, "Two"));
    film.go(0.1);
    film.rest();
    let before = card(&film, "Two");
    view.update(&mut film.ui, |n| *n = 10);
    film.go(0.);
    let now = card(&film, "Two");
    assert!((now.y - before.y - 10.).abs() < 1. && (now.h - before.h).abs() < 1.);
    film.rest();
    assert_eq!(pile.keys(), [2, 1]);
}

#[test]
fn words_that_take_more_lines_make_their_place_higher() {
    let (mut film, pile, _) = pile();
    pile.set_open(&mut film.ui, true);
    film.rest();
    let before = card(&film, "Six").y;
    pile.push(&mut film.ui, Notice::new(4, "Ten").words("Long words. ".repeat(12)).icon(an_icon(), Color::BLACK));
    film.go(0.05);
    film.rest();
    let now = card(&film, "Six").y;
    assert!(now > before, "{before} {now}");
}
