//! The widgets for data that lives in use: by the pointer, a finger, the keyboard and a screen reader, on the way and at
//! rest, with reduced motion and in a view that draws them again.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{AccessValue, El, Event, Key, Point, View, div, point, rgb, text};

use crate::test_support::*;
use crate::{CalendarOptions, Date, DayHeatmap, FlowRibbons, Globe, GlobePlace, Theme};

const INK: u32 = 0xf6511d;

fn theme() -> Theme {
    Theme::light()
}

impl Film {
    /// What a screen reader says of the widget.
    fn says(&self) -> String {
        match self.ui.access(widget(&self.ui)).map(|access| access.value.clone()) {
            Some(AccessValue::Text(words)) => words,
            _ => String::new(),
        }
    }

    fn press_key(&mut self, name: &str) -> bool {
        let used = self.ui.key(&Key { name: name.into(), ..Default::default() });
        self.go(0.);
        used
    }

    /// How many shapes there are of exactly this colour.
    fn count_of(&self, ink: organza::Color) -> usize {
        self.drawn(|i| i.color == ink.pack_premul()).len()
    }

    fn hovers(&mut self, p: Point) {
        self.point_at(p.x, p.y);
        self.go(0.);
    }

    fn drags(&mut self, from: Point, to: Point) {
        self.ui.dispatch(Event::MouseMove { pos: from });
        self.ui.dispatch(Event::MouseDown { pos: from });
        for step in 1..=6 {
            let t = step as f32 / 6.;
            self.point_at(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            self.go(0.);
        }
        self.ui.dispatch(Event::MouseUp { pos: to });
        self.go(0.);
    }

    fn picture(&self) -> Vec<String> {
        all_drawn(&self.ui)
    }
}

// The globe.

/// A globe of 300 px that looks at the place in its middle, and does not turn.
fn globe() -> Globe {
    let places = [
        GlobePlace::new("Middle", 0., 0.).note("12 here"),
        GlobePlace::new("East", 0., 40.),
        GlobePlace::new("Behind", 0., 180.),
    ];
    theme().globe(places).spin(0.).facing(0., 0.).color(rgb(INK))
}

fn on_page(globe: &Globe) -> Film {
    Film::of(div().w(300.).h(300.).child(globe.el().size(300.)))
}

const MIDDLE: Point = Point { x: 150., y: 150. };

#[test]
fn a_globe_turns_by_itself_and_rests_when_it_is_not_to() {
    let mut still = Film::of(globe().el());
    still.go(0.2);
    assert!(still.sleeps());
    let mut turning = Film::of(globe().spin(8.).el());
    turning.go(1.);
    let before = turning.picture();
    turning.go(1.);
    assert!(turning.ui.wants_frame() && turning.picture() != before);
}

#[test]
fn the_pointer_on_a_place_shows_its_words_and_a_press_picks_it() {
    let picked = Rc::new(RefCell::new(Vec::new()));
    let globe = globe().on_pick(logging(&picked));
    let mut film = Film::of(globe.el().size(300.));
    film.go(0.1);
    film.hovers(MIDDLE);
    assert_eq!(film.says(), "Middle: 12 here");
    film.ui.dispatch(Event::MouseDown { pos: MIDDLE });
    film.ui.dispatch(Event::MouseUp { pos: MIDDLE });
    assert_eq!(*picked.borrow(), [0]);
    film.hovers(point(150., 60.));
    assert_eq!(film.says(), "", "there is no place");
    film.ui.dispatch(Event::MouseDown { pos: point(150., 60.) });
    film.ui.dispatch(Event::MouseUp { pos: point(150., 60.) });
    film.hovers(point(390., 290.));
    film.rest();
    assert!(film.sleeps());
    assert_eq!(picked.borrow().len(), 1);
}

#[test]
fn a_drag_turns_the_globe_and_picks_nothing() {
    let picked = Rc::new(RefCell::new(Vec::new()));
    let globe = globe().on_pick(logging(&picked));
    let mut film = Film::of(globe.el().size(300.));
    film.go(0.1);
    film.drags(MIDDLE, point(210., 150.));
    film.hovers(point(390., 290.));
    film.rest();
    assert!(picked.borrow().is_empty() && film.sleeps());
    film.hovers(MIDDLE);
    assert_ne!(film.says(), "Middle: 12 here", "the place went on with the pointer, and a little more");
}

#[test]
fn the_keys_go_through_the_places_and_turn_the_globe_to_them() {
    let globe = globe();
    let mut film = on_page(&globe);
    film.go(0.1);
    film.ui.focus_next();
    film.go(0.1);
    let root = film.ui.focused().expect("the globe");
    let says = |film: &Film| match film.ui.access(root).map(|access| access.value.clone()) {
        Some(AccessValue::Text(words)) => words,
        _ => String::new(),
    };
    assert_eq!(says(&film), "Middle: 12 here");
    assert!(film.press_key("end"));
    assert_eq!(says(&film), "Behind");
    film.go(2.);
    film.hovers(MIDDLE);
    assert_eq!(says(&film), "Behind", "it is in the middle now");
    assert!(film.press_key("left"));
    assert_eq!(says(&film), "East");
    assert!(film.press_key("escape"));
    assert_eq!(says(&film), "");
}

#[test]
fn a_light_flies_to_a_place_and_is_gone_after_its_wave() {
    let globe = globe();
    let mut film = on_page(&globe);
    film.go(0.1);
    let before = film.picture();
    globe.send(&mut film.ui, 1, 0);
    globe.send(&mut film.ui, 1, 9);
    globe.send(&mut film.ui, 1, 1);
    film.go(0.8);
    assert!(film.ui.wants_frame() && film.picture() != before);
    film.rest();
    assert!(film.sleeps());
    assert_eq!(film.picture(), before);
}

#[test]
fn a_globe_stands_still_with_reduced_motion_and_shows_its_ways() {
    let globe = globe().spin(20.).ways([(0, 1), (0, 7)]);
    let mut film = Film::with_motion(div().child(globe.el().size(300.)), true);
    film.go(0.1);
    assert!(film.sleeps());
    let before = film.picture();
    globe.send(&mut film.ui, 0, 1);
    film.go(0.1);
    assert!(film.sleeps() && film.picture() == before);
    globe.turn_to(&mut film.ui, 1);
    film.go(0.1);
    assert!(film.sleeps() && film.picture() != before, "it is there at once");
}

#[test]
fn a_globe_with_other_places_or_none_goes_on() {
    let globe = globe().ways([(0, 1)]);
    let mut film = on_page(&globe);
    film.go(0.5);
    film.hovers(MIDDLE);
    globe.send(&mut film.ui, 0, 2);
    globe.set(&mut film.ui, [], []);
    film.go(0.1);
    film.hovers(MIDDLE);
    film.ui.focus_next();
    film.go(0.1);
    assert!(!film.press_key("right"));
    globe.set(&mut film.ui, [GlobePlace::new("New", f64::NAN, 1e9).size(f32::NAN)], [(0, 0)]);
    film.go(0.5);
    let is_finite = |i: &organza::scene::Instance| i.rect.iter().all(|v| v.is_finite());
    assert!(film.drawn(|_| true).iter().all(is_finite));
}

// The days.

fn year() -> DayHeatmap {
    let first = Date::new(2026, 1, 1).expect("a day");
    let values = (0..365).map(|day| if day == 364 { f64::NAN } else { f64::from(day % 5) });
    theme().day_heatmap(first, values).color(rgb(INK)).legend("", "")
}

/// Where the day `at` of a year from 2026 on is, in a film where the days are 10 px apart.
fn day(film: &Film, at: usize) -> Point {
    let root = widget(&film.ui);
    let area = child(&film.ui, child(&film.ui, root, 0), 1);
    let b = film.ui.bounds(area).expect("laid out");
    // The year began with a Thursday, and the last weeks are those that show.
    let (place, room) = (at + 3, ((b.w / 10. + 0.01) as usize).min(53));
    point(b.x + ((place / 7 + room - 53) * 10) as f32 + 4., b.y + 22. + (place % 7 * 10) as f32 + 4.)
}

#[test]
fn the_days_come_in_and_rest() {
    let mut film = Film::of(year().el());
    film.go(0.2);
    assert!(film.ui.wants_frame());
    film.rest();
    assert!(film.sleeps());
    assert!(film.count_of(rgb(INK)) > 20, "each fifth day is as strong as can be");
}

#[test]
fn the_pointer_and_the_keys_read_the_days() {
    let picked = Rc::new(RefCell::new(Vec::new()));
    let year = year().format(|day, value| format!("{day} has {value}")).on_pick(logging(&picked));
    let mut film = Film::of(year.el());
    film.rest();
    let at = day(&film, 300);
    film.hovers(at);
    assert_eq!(film.says(), "2026-10-28 has 0");
    film.ui.dispatch(Event::MouseDown { pos: at });
    film.ui.dispatch(Event::MouseUp { pos: at });
    assert_eq!(*picked.borrow(), [Date::new(2026, 10, 28).unwrap()]);
    assert!(film.press_key("right") && film.says() == "2026-11-04 has 2");
    assert!(film.press_key("up") && film.says() == "2026-11-03 has 1");
    assert!(film.press_key("end") && film.says() == "2026-12-30 has 3", "the last day has no value");
    assert!(film.press_key("down") && film.says() == "2026-12-30 has 3");
    film.press_key("enter");
    assert_eq!(picked.borrow().len(), 2);
    let last = day(&film, 364);
    film.hovers(last);
    assert_eq!(film.says(), "");
    film.hovers(point(390., 290.));
    film.rest();
    assert!(film.sleeps());
}

#[test]
fn a_day_has_words_of_its_own() {
    let mut film = Film::of(year().el());
    film.rest();
    let at = day(&film, 300);
    film.hovers(at);
    assert_eq!(film.says(), "28 October 2026: 0");
}

#[test]
fn other_values_change_the_days_that_they_are_of() {
    let year = year();
    let mut film = Film::of(year.el());
    film.rest();
    let first = Date::new(2026, 1, 1).unwrap();
    // One day later, with the same values for the same days: nothing that shows changes its colour on the way.
    let strong = film.count_of(rgb(INK));
    year.set(&mut film.ui, first.plus_days(5), (5..364).map(|day| f64::from(day % 5)));
    film.go(0.1);
    assert!(film.count_of(rgb(INK)).abs_diff(strong) <= 1);
    year.set(&mut film.ui, first, (0..364).map(|_| 0.));
    film.go(0.1);
    film.rest();
    assert_eq!(film.count_of(rgb(INK)), 0);
    year.set(&mut film.ui, first, []);
    film.rest();
    assert!(film.sleeps());
}

#[test]
fn a_narrow_place_shows_the_last_weeks() {
    for width in [60., 200., 390.] {
        let mut film = Film::of(div().w(width).flex_col().child(year().el()));
        film.rest();
        let inside = |i: &organza::scene::Instance| i.color == rgb(INK).pack_premul();
        let right = film.drawn(inside).iter().map(|i| i.rect[0] + i.rect[2]).fold(0., f32::max);
        assert!(right > width - 40. && right <= width + 0.5, "{right} in {width}");
    }
}

#[test]
fn the_most_and_the_words_can_be_given() {
    let first = Date::new(2026, 1, 5).unwrap();
    let options = CalendarOptions { today: Some(first), weekdays: ["A"; 7].map(String::from), ..Default::default() };
    let make = |most: f64| theme().day_heatmap(first, [1., 2., 100.]).color(rgb(INK)).legend("", "").most(most);
    for (most, strong) in [(100., 1), (2., 2), (f64::NAN, 1)] {
        let mut film = Film::of(make(most).options(&options).el());
        film.rest();
        assert_eq!(film.count_of(rgb(INK)), strong, "{most}");
    }
}

// The ribbons.

fn money() -> FlowRibbons {
    let flows = [("Pay", "All", 60.), ("Gifts", "All", 40.), ("All", "Home", 75.), ("All", "Fun", 25.)];
    theme().flow_ribbons(flows).format(|amount| format!("${amount}"))
}

fn ribbons(ribbons: &FlowRibbons) -> Film {
    let mut film = Film::of(ribbons.el().h(200.));
    film.go(1.5);
    film
}

#[test]
fn light_runs_along_the_ribbons_unless_they_are_still() {
    let mut film = ribbons(&money());
    let before = film.picture();
    film.go(0.3);
    assert!(film.ui.wants_frame() && film.picture() != before);
    let film = ribbons(&money().still());
    assert!(film.sleeps());
    let mut film = Film::with_motion(money().el(), true);
    film.go(0.1);
    assert!(film.sleeps());
}

#[test]
fn the_keys_go_through_the_places_with_what_goes_out_of_them() {
    let mut film = ribbons(&money());
    film.ui.focus_next();
    film.go(0.1);
    let mut heard = vec![film.says()];
    for _ in 0..8 {
        assert!(film.press_key("right"));
        heard.push(film.says());
    }
    let wanted = [
        "Pay: $60",
        "Pay → All: $60, 100 %",
        "Gifts: $40",
        "Gifts → All: $40, 100 %",
        "All: $100",
        "All → Home: $75, 75 %",
        "All → Fun: $25, 25 %",
        "Home: $75",
        "Fun: $25",
    ];
    assert_eq!(heard, wanted);
    assert!(film.press_key("home") && film.says() == "Pay: $60");
    assert!(film.press_key("escape") && film.says().is_empty());
}

#[test]
fn the_pointer_reads_a_ribbon_and_leaves_it() {
    let mut film = ribbons(&money().still());
    let plot = film.ui.bounds(child(&film.ui, widget(&film.ui), 1)).expect("laid out");
    // The first bar begins at the left edge of the plot, and the ribbon out of it beside that.
    film.hovers(point(plot.x + 4., 60.));
    assert_eq!(film.says(), "Pay: $60");
    film.hovers(point(plot.x + 24., 60.));
    assert_eq!(film.says(), "Pay → All: $60, 100 %");
    film.hovers(point(390., 290.));
    film.rest();
    assert!(film.says().is_empty() && film.sleeps());
}

#[test]
fn a_finger_marks_a_ribbon_and_puts_the_mark_away() {
    let mut film = ribbons(&money().still());
    let plot = film.ui.bounds(child(&film.ui, widget(&film.ui), 1)).expect("laid out");
    let tap = |film: &mut Film| {
        let pos = point(plot.x + 24., 60.);
        film.ui.set_pointer_is_finger(true);
        film.ui.dispatch(Event::MouseMove { pos });
        film.ui.dispatch(Event::MouseDown { pos });
        film.ui.dispatch(Event::MouseUp { pos });
        film.ui.dispatch(Event::MouseExit);
        film.go(0.1);
    };
    tap(&mut film);
    assert_eq!(film.says(), "Pay → All: $60, 100 %");
    tap(&mut film);
    assert_eq!(film.says(), "");
}

#[test]
fn ribbons_go_to_other_amounts_and_to_other_places() {
    let money = money().still();
    let mut film = ribbons(&money);
    let before = film.picture();
    money.set(&mut film.ui, [("Pay", "All", 90.), ("Gifts", "All", 10.), ("All", "Home", 75.), ("All", "Fun", 25.)]);
    film.go(0.);
    let first = film.picture();
    film.go(0.2);
    assert_ne!(film.picture(), first);
    film.rest();
    assert!(film.sleeps() && film.picture() != before);
    money.set(&mut film.ui, [("Sun", "Tree", 1.)]);
    film.rest();
    film.ui.focus_next();
    film.go(0.1);
    assert_eq!(film.says(), "Sun: $1");
    money.set(&mut film.ui, Vec::<(String, String, f64)>::new());
    film.rest();
    assert!(film.sleeps() && !film.press_key("right"));
}

// In a view.

#[test]
fn a_view_that_draws_them_again_goes_on_with_them() {
    let kept = globe().spin(8.);
    let handle = kept.clone();
    let view = View::new(0, move |n: &u32, _: &View<_>| -> El {
        div()
            .flex_col()
            .child(kept.el().size(100.))
            .child(year().el())
            .child(money().still().el().h(60.))
            .child(text(n.to_string()))
    });
    let mut film = Film::of(view.el());
    film.go(3.);
    let count = film.ui.node_count();
    view.update(&mut film.ui, |n| *n += 1);
    film.go(0.);
    assert_eq!(film.ui.node_count(), count);
    let ways = film.drawn(|_| true).len();
    handle.send(&mut film.ui, 0, 1);
    film.go(0.5);
    assert!(film.ui.wants_frame() && film.drawn(|_| true).len() >= ways, "the handle has the one that shows");
}
