//! Nodes with links and a plan by days in use: by the pointer, a finger, the keyboard and a screen reader, with reduced motion, with a value from
//! outside and in a view that draws them again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{
    AccessNode, AccessValue, El, Event, Key, KeyModifiers, Point, PointerButton, Rect, Role, View, div, point, text,
};

use crate::test_support::{Film, Log, logging};
use crate::{CalendarOptions, Date, GraphLayout, GraphLink, GraphNode, PlanSpan, PlanTask, Theme, Value};

fn theme() -> Theme {
    Theme::light()
}

fn heard(film: &Film, label: &str) -> Option<AccessNode> {
    film.ui.access_tree().into_iter().find(|node| node.label == label && node.role == Role::ListItem)
}

fn place(film: &Film, label: &str) -> Rect {
    heard(film, label).unwrap_or_else(|| panic!("no {label}")).bounds
}

fn value(film: &Film, label: &str) -> String {
    match heard(film, label).unwrap_or_else(|| panic!("no {label}")).value {
        AccessValue::Text(words) => words,
        _ => String::new(),
    }
}

/// The name of what has the focus.
fn focused(film: &Film) -> String {
    film.ui.access_tree().into_iter().find(|node| node.focused).map_or(String::new(), |node| node.label)
}

fn go_to(film: &mut Film, pos: Point) {
    film.ui.dispatch(Event::MouseMove { pos });
    film.go(0.);
}

fn take(film: &mut Film, pos: Point) {
    film.ui.dispatch(Event::MouseMove { pos });
    film.ui.dispatch(Event::MouseDown { pos });
    film.go(0.);
}

fn let_go(film: &mut Film, pos: Point) {
    film.ui.dispatch(Event::MouseUp { pos });
    film.go(0.);
}

/// A press at `from`, a way to `to` and a release there, after which all comes to rest.
fn carry(film: &mut Film, from: Point, to: Point) {
    take(film, from);
    for step in 1..=6 {
        let t = step as f32 / 6.;
        go_to(film, point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
    }
    let_go(film, to);
    film.rest();
}

/// Presses a key, with the modifiers before its name, such as `alt-left`.
fn key(film: &mut Film, keys: &str) -> bool {
    let used = film.ui.key(&keys.parse::<Key>().expect("a key"));
    film.go(0.);
    used
}

fn on(film: &Film, label: &str) -> Point {
    place(film, label).center()
}

const HOUR: &str = "Hour";

fn nodes() -> Vec<GraphNode> {
    let content = || div().w(48.).h(16.);
    vec![
        GraphNode::new(1, "Mail", content()).inputs(0),
        GraphNode::new(2, HOUR, content()).removable(),
        GraphNode::new(3, "Sum", content()).inputs(2).outputs(0),
    ]
}

/// The nodes are 80 by 40, and the ground is not scaled.
fn flow() -> GraphLayout {
    let places = [(1, point(0., 0.)), (2, point(120., 80.)), (3, point(240., 0.))];
    GraphLayout::new(places).links([GraphLink::new(1, 2)])
}

fn graph(layout: impl Into<Value<GraphLayout>>, log: &Log<GraphLayout>) -> El {
    theme().node_graph(nodes(), layout, &Default::default(), logging(log)).w(400.).h(300.)
}

fn port(film: &Film, name: &str, is_output: bool, share: f32) -> Point {
    let r = place(film, name);
    point(if is_output { r.right() } else { r.x }, r.y + r.h * share)
}

#[test]
fn all_nodes_are_in_view_at_first_and_go_where_they_are_carried() {
    let log = Log::default();
    let mut film = Film::of(graph(flow(), &log));
    film.rest();
    let (mail, sum) = (place(&film, "Mail"), place(&film, "Sum"));
    assert_eq!((mail.w, mail.h), (80., 40.));
    assert_eq!((mail.x, sum.right()), (40., 360.), "they are in the middle");
    assert_eq!(value(&film, "Mail"), "\u{2192} Hour");
    let hour = on(&film, HOUR);
    carry(&mut film, hour, point(hour.x - 31., hour.y + 20.));
    let moved = log.borrow()[0].clone();
    assert_eq!(moved.place(2), Some(point(89., 100.)));
    assert_eq!(moved.links, flow().links);
    assert_eq!(on(&film, HOUR), point(hour.x - 31., hour.y + 20.), "the ground stays where it is");
}

#[test]
fn a_link_is_drawn_from_port_to_port_and_goes_back_from_nowhere() {
    let log = Log::default();
    let mut film = Film::of(graph(flow(), &log));
    let out = port(&film, HOUR, true, 0.5);
    carry(&mut film, out, point(out.x + 10., out.y + 60.));
    assert!(log.borrow().is_empty(), "there is nothing there");
    // Near the port, or on the node, is near enough.
    let below = port(&film, "Sum", false, 2. / 3.);
    carry(&mut film, out, point(below.x - 12., below.y + 8.));
    assert_eq!(log.borrow()[0].links, [GraphLink::new(1, 2), GraphLink::new(2, 3).input(1)]);
    // From an input that is free it goes the other way.
    let above = port(&film, "Sum", false, 1. / 3.);
    let mail = on(&film, "Mail");
    carry(&mut film, above, mail);
    assert_eq!(log.borrow()[1].links[2], GraphLink::new(1, 3));
    // Not to itself, and not twice.
    let out = port(&film, HOUR, true, 0.5);
    let hour = on(&film, HOUR);
    carry(&mut film, out, hour);
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn an_end_that_is_pulled_off_goes_elsewhere_or_away() {
    let log = Log::default();
    let mut film = Film::of(graph(flow(), &log));
    let input = port(&film, HOUR, false, 0.5);
    // Back on its own port nothing has changed.
    carry(&mut film, input, point(input.x + 6., input.y));
    assert!(log.borrow().is_empty());
    take(&mut film, input);
    go_to(&mut film, point(input.x, input.y + 80.));
    assert!(key(&mut film, "escape"));
    let_go(&mut film, point(input.x, input.y + 80.));
    film.rest();
    assert!(log.borrow().is_empty());
    let sum = port(&film, "Sum", false, 1. / 3.);
    carry(&mut film, input, sum);
    assert_eq!(log.borrow()[0].links, [GraphLink::new(1, 3)]);
    carry(&mut film, sum, point(input.x, input.y + 80.));
    assert_eq!(log.borrow()[1].links, []);
}

#[test]
fn the_button_on_a_link_takes_it_away() {
    let log = Log::default();
    let mut film = Film::of(graph(flow(), &log));
    let (from, to) = (port(&film, "Mail", true, 0.5), port(&film, HOUR, false, 0.5));
    let middle = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    go_to(&mut film, middle);
    take(&mut film, middle);
    let_go(&mut film, middle);
    film.rest();
    assert_eq!(log.borrow()[0].links, []);
}

#[test]
fn the_ground_moves_and_comes_nearer_at_the_pointer() {
    let mut film = Film::of(graph(flow(), &Log::default()));
    let (mail, hour) = (on(&film, "Mail"), on(&film, HOUR));
    carry(&mut film, point(20., 280.), point(50., 290.));
    assert_eq!(on(&film, "Mail"), point(mail.x + 30., mail.y + 10.));
    film.ui.dispatch(Event::Scroll { pos: point(20., 280.), delta: point(30., 10.) });
    film.rest();
    assert_eq!(on(&film, "Mail"), mail);
    film.point_at(mail.x, mail.y);
    film.ui.set_modifiers(KeyModifiers { command: true, ..Default::default() });
    film.ui.dispatch(Event::Scroll { pos: mail, delta: point(0., -120.) });
    film.ui.set_modifiers(KeyModifiers::default());
    film.rest();
    let now = on(&film, "Mail");
    assert!((now.x - mail.x).abs() < 0.6 && (now.y - mail.y).abs() < 0.6, "what is at the pointer stays there");
    assert!(on(&film, HOUR).x > hour.x + 20.);
    for _ in 0..2 {
        take(&mut film, point(20., 280.));
        let_go(&mut film, point(20., 280.));
    }
    film.rest();
    assert_eq!(on(&film, HOUR), hour, "a double press shows all");
}

#[test]
fn the_keys_move_link_and_remove_the_nodes() {
    let log = Log::default();
    let mut film = Film::of(graph(flow(), &log));
    film.ui.focus_next();
    assert_eq!(focused(&film), "Mail");
    key(&mut film, "right");
    assert_eq!(focused(&film), HOUR);
    key(&mut film, "alt-down");
    assert_eq!(log.borrow()[0].place(2), Some(point(120., 102.)));
    // The menu: "Connect to", and there the first one.
    key(&mut film, "space");
    for keys in ["right", "enter"] {
        key(&mut film, keys);
    }
    film.rest();
    assert_eq!(log.borrow()[1].links, [GraphLink::new(1, 2), GraphLink::new(2, 3)]);
    assert_eq!(focused(&film), HOUR);
    key(&mut film, "delete");
    film.rest();
    assert_eq!(log.borrow()[2].links, []);
    assert!(heard(&film, HOUR).is_none());
    assert_eq!(focused(&film), "Mail");
    assert!(!key(&mut film, "delete"), "this one stays");
}

#[test]
fn the_secondary_button_opens_the_menu_of_a_node() {
    let mut film = Film::of(graph(flow(), &Log::default()));
    let hour = on(&film, HOUR);
    film.ui.dispatch(Event::ButtonDown { pos: hour, button: PointerButton::Secondary });
    film.rest();
    let named = |name: &str| film.ui.access_tree().iter().any(|node| node.label == name);
    for name in ["Connect to", "Disconnect", "Remove", "Show all"] {
        assert!(named(name), "{name}");
    }
}

#[test]
fn light_runs_along_a_link_only_while_something_flows() {
    let flows = Rc::new(Cell::new(false));
    let (moved, runs) = (Value::new(flow()), flows.clone());
    let view = View::new((), move |(), _: &View<()>| {
        let nodes = nodes().into_iter().map(|node| node.flows(runs.get()));
        theme().node_graph(nodes, &moved, &Default::default(), |_, _| {}).w(400.).h(300.)
    });
    let mut film = Film::of(view.el());
    film.rest();
    flows.set(true);
    view.update(&mut film.ui, |()| {});
    film.go(3.);
    assert!(film.ui.wants_frame());
    film.ui.set_reduced_motion(true);
    film.rest();
    film.ui.set_reduced_motion(false);
    flows.set(false);
    view.update(&mut film.ui, |()| {});
    film.go(0.1);
    film.rest();
}

// The plan.

fn day(day: i64) -> Date {
    Date::new(2027, 1, 4).expect("a Monday").plus_days(day)
}

/// Ten days of 40.
fn plan(tasks: Vec<PlanTask>, spans: impl Into<Value<Vec<PlanSpan>>>, log: &Log<Vec<PlanSpan>>) -> El {
    let options = CalendarOptions { today: Some(day(2)), ..Default::default() };
    theme().day_plan(day(0), 10, tasks, spans, &options, logging(log)).w(400.).h(280.)
}

fn tasks() -> Vec<PlanTask> {
    let [draw, build, tell, rest] =
        [(1, "Draw"), (2, "Build"), (3, "Tell"), (4, "Rest")].map(|(id, name)| PlanTask::new(id, name));
    vec![draw, build.after(1), tell.after(2), rest]
}

fn work() -> Vec<PlanSpan> {
    vec![PlanSpan::new(1, day(0), 2), PlanSpan::new(2, day(2), 3), PlanSpan::new(3, day(6), 1)]
}

/// The first and the last day of each span.
fn days(spans: &[PlanSpan]) -> Vec<(u64, i64, i64)> {
    spans.iter().map(|span| (span.task, span.first.days() - day(0).days(), span.last.days() - day(0).days())).collect()
}

#[test]
fn a_bar_is_carried_by_whole_days_and_those_after_it_go_along() {
    let log = Log::default();
    let mut film = Film::of(plan(tasks(), work(), &log));
    let draw = on(&film, "Draw");
    assert_eq!(place(&film, "Draw").w, 74.);
    assert_eq!(value(&film, "Build"), "6 \u{2013} 8 January");
    carry(&mut film, draw, point(draw.x + 95., draw.y));
    assert_eq!(days(&log.borrow()[0]), [(1, 2, 3), (2, 4, 6), (3, 7, 7)]);
    assert_eq!(on(&film, "Draw").x, draw.x + 80.);
    carry(&mut film, point(draw.x + 80., draw.y), draw);
    assert_eq!(days(&log.borrow()[1]), [(1, 0, 1), (2, 4, 6), (3, 7, 7)], "nothing pulls the others back");
    // It cannot begin before the one that it comes after has ended.
    let build = on(&film, "Build");
    carry(&mut film, build, point(5., build.y));
    assert_eq!(days(&log.borrow()[2])[1], (2, 2, 4));
}

#[test]
fn an_end_is_pulled_and_escape_leaves_it() {
    let log = Log::default();
    let mut film = Film::of(plan(tasks(), work(), &log));
    let r = place(&film, "Draw");
    let end = point(r.right() - 4., r.y + 10.);
    take(&mut film, end);
    go_to(&mut film, point(end.x + 200., end.y));
    film.rest();
    assert!(place(&film, "Build").x > 270., "the others show where they would come");
    assert!(key(&mut film, "escape"));
    let_go(&mut film, point(end.x + 200., end.y));
    film.rest();
    assert_eq!(place(&film, "Draw"), r);
    assert!(log.borrow().is_empty());
    carry(&mut film, end, point(end.x + 42., end.y));
    assert_eq!(days(&log.borrow()[0]), [(1, 0, 2), (2, 3, 5), (3, 6, 6)]);
    let r = place(&film, "Draw");
    carry(&mut film, point(r.x + 4., r.y + 10.), point(r.x + 400., r.y + 10.));
    assert_eq!(days(&log.borrow()[1])[0], (1, 2, 2), "a day is left at least");
}

#[test]
fn a_drag_over_an_empty_row_gives_a_task_its_days() {
    let log = Log::default();
    let mut film = Film::of(plan(tasks(), work(), &log));
    let row = on(&film, "Rest");
    carry(&mut film, point(110., row.y), point(210., row.y));
    assert_eq!(days(&log.borrow()[0])[3], (4, 2, 5));
    assert_eq!(value(&film, "Rest"), "6 \u{2013} 9 January");
    assert_eq!(place(&film, "Rest").w, 154.);
}

#[test]
fn the_keys_go_from_task_to_task_and_change_their_days() {
    let log = Log::default();
    let mut film = Film::of(plan(tasks(), work(), &log));
    film.ui.focus_next();
    assert_eq!(focused(&film), "Draw");
    assert!(key(&mut film, "alt-left"), "it is at the edge, so it stays there");
    assert!(log.borrow().is_empty());
    key(&mut film, "shift-right");
    assert_eq!(days(&log.borrow()[0]), [(1, 0, 2), (2, 3, 5), (3, 6, 6)]);
    key(&mut film, "end");
    assert_eq!(focused(&film), "Rest");
    assert!(key(&mut film, "enter"));
    assert_eq!(days(&log.borrow()[1])[3], (4, 2, 2), "it begins today");
    assert_eq!(focused(&film), "Rest", "the bar has the focus of the row");
    key(&mut film, "alt-right");
    assert_eq!(days(&log.borrow()[2])[3], (4, 3, 3));
    key(&mut film, "up");
    assert_eq!(focused(&film), "Tell");
}

#[test]
fn a_task_never_comes_after_itself() {
    let round = vec![
        PlanTask::new(1, "One").after(3).after(1),
        PlanTask::new(2, "Two").after(1),
        PlanTask::new(3, "Three").after(2),
    ];
    let log = Log::default();
    let spans = vec![PlanSpan::new(1, day(0), 1), PlanSpan::new(2, day(1), 1), PlanSpan::new(3, day(2), 1)];
    let mut film = Film::of(plan(round, spans, &log));
    let two = on(&film, "Two");
    carry(&mut film, two, point(two.x + 80., two.y));
    // Of the round the first link counts, and the one that would close it does not.
    let moved = days(&log.borrow()[0]);
    assert_eq!(moved.len(), 3);
    assert!(moved.iter().all(|(_, first, last)| (0..10).contains(first) && (0..10).contains(last)), "{moved:?}");
}

#[test]
fn a_plan_that_is_wider_than_its_view_starts_at_today() {
    let options = CalendarOptions { today: Some(day(40)), ..Default::default() };
    let spans = vec![PlanSpan::new(1, day(40), 2)];
    let mut film = Film::of(theme().day_plan(day(0), 90, tasks(), spans, &options, |_, _| {}).w(400.).h(280.));
    film.rest();
    let bar = place(&film, "Draw");
    assert!((90. ..120.).contains(&bar.x), "{bar:?}");
}

#[test]
fn a_view_draws_them_again_while_something_is_carried() {
    let state = RefCell::new((flow(), work()));
    let shared = Rc::new(state);
    let held = shared.clone();
    let view = View::new(0, move |count: &i32, _: &View<i32>| {
        let (layout, spans) = held.borrow().clone();
        let [one, two] = [held.clone(), held.clone()];
        let options = CalendarOptions::default();
        div().flex_col().child(text(count.to_string()).h(10.)).children([
            theme().node_graph(nodes(), layout, &Default::default(), move |_, l| one.borrow_mut().0 = l).w(400.).h(80.),
            theme().day_plan(day(0), 10, tasks(), spans, &options, move |_, s| two.borrow_mut().1 = s).w(400.).h(120.),
        ])
    });
    let mut film = Film::of(view.el());
    film.rest();
    let again = |film: &mut Film| {
        view.update(&mut film.ui, |count| *count += 1);
        film.go(0.);
    };
    let ways = [("Mail", point(20., 10.)), ("Draw", point(80., 0.))];
    for (name, by) in ways {
        let from = on(&film, name);
        take(&mut film, from);
        again(&mut film);
        go_to(&mut film, point(from.x + by.x / 2., from.y + by.y / 2.));
        again(&mut film);
        go_to(&mut film, point(from.x + by.x, from.y + by.y));
        again(&mut film);
        let_go(&mut film, point(from.x + by.x, from.y + by.y));
        again(&mut film);
        film.rest();
    }
    let (layout, spans) = shared.borrow().clone();
    assert_ne!(layout.place(1), flow().place(1));
    assert_eq!(days(&spans)[0], (1, 2, 3));
}
