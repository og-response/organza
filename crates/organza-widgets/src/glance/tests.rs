use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{AccessValue, Color, Event, NodeId, Role, Ui, View, div, point};

use crate::test_support::*;
use crate::{CalendarOptions, Date, RoutePlan, Theme, Value};

/// All instances that are drawn, as their boxes and their colours.
fn drawn(ui: &Ui) -> Vec<([f32; 4], u32)> {
    (0..ui.layer_slots() as u32)
        .filter(|&layer| ui.layer_live(layer))
        .flat_map(|layer| ui.layer_instances(layer).0.iter().map(|i| (i.rect, i.color)).collect::<Vec<_>>())
        .collect()
}

fn count_of(ui: &Ui, color: Color) -> usize {
    drawn(ui).iter().filter(|(_, c)| *c == color.pack_premul()).count()
}

/// Runs frames for `time` from `start`, 60 a second, and gives the time after the last one.
fn run(ui: &mut Ui, start: Instant, time: f32) -> Instant {
    let mut now = start;
    for _ in 0..(time * 60.).round() as u32 {
        now += Duration::from_micros(16_667);
        ui.start_frame(now);
        ui.prepare();
    }
    now
}

fn number(ui: &Ui, id: NodeId) -> f32 {
    match ui.access(id).expect("a node").value {
        AccessValue::Number { now, .. } => now,
        ref other => panic!("not a number: {other:?}"),
    }
}

/// The highest box of `color`.
fn height_of(ui: &Ui, color: Color) -> f32 {
    drawn(ui).iter().filter(|(_, c)| *c == color.pack_premul()).map(|(rect, _)| rect[3]).fold(0., f32::max)
}

#[test]
fn a_level_goes_where_the_hand_is_and_says_its_value() {
    let theme = Theme::light();
    let log = Log::default();
    let mut ui = ui_with(div().flex_row().child(theme.level(an_icon(), 0., logging(&log))));
    let level = child(&ui, widget(&ui), 0);
    assert_eq!(ui.access(level).unwrap().role, Some(Role::Slider));
    assert_eq!(height_of(&ui, theme.accent), 46., "at 0 the fill is a circle around the icon");
    press(&mut ui, point(28., 28.));
    settle(&mut ui);
    assert_eq!((log.borrow().as_slice(), number(&ui, level)), ([1.].as_slice(), 1.));
    ui.dispatch(Event::MouseMove { pos: point(28., 74.) });
    release(&mut ui, point(28., 74.));
    settle(&mut ui);
    assert!((number(&ui, level) - 0.5).abs() < 0.01 && log.borrow().len() == 2);
    assert!((height_of(&ui, theme.accent) - 92.).abs() < 0.5);
    tab(&mut ui);
    assert!(key(&mut ui, "home") && key(&mut ui, "up"));
    assert!((number(&ui, level) - 0.05).abs() < 1e-5);
}

#[test]
fn a_dial_stops_at_whole_steps_and_at_its_ends() {
    let log = Log::default();
    let value = Value::new(21.2);
    let mut ui = ui_with(div().flex_row().child(Theme::light().dial(&value, 14. ..=28., 0.5, logging(&log))));
    let dial = child(&ui, widget(&ui), 0);
    assert_eq!((value.get(), number(&ui, dial)), (21., 21.));
    tab(&mut ui);
    key(&mut ui, "right");
    key(&mut ui, "end");
    key(&mut ui, "right");
    key(&mut ui, "left");
    assert_eq!(*log.borrow(), [21.5, 28., 27.5]);
    // A turn from the left over the top to the right.
    press(&mut ui, point(10., 84.));
    let low = value.get();
    move_to(&mut ui, point(84., 10.));
    assert_eq!((low, value.get()), (16.5, 21.));
    move_to(&mut ui, point(84., 84.));
    assert_eq!(value.get(), 21., "in the middle it stays");
    release(&mut ui, point(84., 84.));
    value.set(&mut ui, 99.);
    assert_eq!((value.get(), number(&ui, dial), log.borrow().len()), (28., 28., 5));
}

#[test]
fn what_is_set_at_every_frame_moves_at_every_frame() {
    let theme = Theme::light();
    let value = Value::new(0.);
    let mut ui = ui_with(theme.level(an_icon(), &value, |_, _| {}).h(1046.));
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    let mut now = start;
    let mut last = height_of(&ui, theme.accent);
    // Large steps, each before the one before it has come to its end.
    for step in 1..=20 {
        value.set(&mut ui, step as f32 / 20.);
        now = run(&mut ui, now, 1. / 60.);
        let high = height_of(&ui, theme.accent);
        assert!(high > last, "step {step}: {high} after {last}");
        last = high;
    }
    run(&mut ui, now, 1.);
    assert_eq!(height_of(&ui, theme.accent), 1036.);
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
}

#[test]
fn a_wave_is_played_up_to_its_place_and_a_press_goes_to_another() {
    let theme = Theme::light();
    let log = Log::default();
    let place = Value::new(0.);
    let mut ui = ui_with(theme.waveform([0.5; 300], &place, logging(&log)).w(298.));
    let played = |ui: &Ui| count_of(ui, theme.accent);
    assert_eq!(played(&ui), 0);
    press(&mut ui, point(149., 18.));
    release(&mut ui, point(149., 18.));
    settle(&mut ui);
    assert_eq!((log.borrow().as_slice(), played(&ui)), ([0.5].as_slice(), 30));
    place.set(&mut ui, 1.);
    settle(&mut ui);
    assert_eq!((log.borrow().len(), played(&ui)), (1, 60));
}

#[test]
fn a_line_and_columns_take_other_values_also_when_there_are_more() {
    let theme = Theme::light();
    let values = Value::new(vec![1., 3., 2.]);
    let mut ui = ui_with(theme.dot_columns(&values, 1..2).w(30.).h(70.));
    // Ten rows: the column with 3 has ten dots, and the first a third of them.
    assert_eq!(count_of(&ui, theme.accent), 10);
    let all = drawn(&ui).len();
    assert_eq!(all, 4 + 10 + 7);
    values.set(&mut ui, vec![0., 0., 0., 5.]);
    settle(&mut ui);
    assert_eq!((count_of(&ui, theme.accent), drawn(&ui).len()), (1, 1 + 1 + 1 + 10));
    let values = Value::new(Vec::new());
    let mut ui = ui_with(theme.sparkline(&values));
    values.set(&mut ui, vec![1., f32::NAN, 4., 2.]);
    settle(&mut ui);
    values.set(&mut ui, vec![7.]);
    settle(&mut ui);
    assert!(!ui.wants_frame());
}

#[test]
fn a_press_on_a_bar_picks_it() {
    // An accent that no text has.
    let theme = Theme { accent: organza::rgb(0xff5500), ..Theme::light() };
    let log = Log::default();
    let bars = [("Mo", 2.), ("Tu", 4.), ("We", f32::NAN)];
    let mut ui = ui_with(theme.pick_bars(&bars, 0, logging(&log)).w(200.));
    assert!((height_of(&ui, theme.accent) - 51.).abs() < 0.5);
    click(&mut ui, point(100., 40.));
    settle(&mut ui);
    assert_eq!((log.borrow().as_slice(), height_of(&ui, theme.accent)), ([1].as_slice(), 96.));
    tab(&mut ui);
    key(&mut ui, "right");
    settle(&mut ui);
    assert_eq!((log.borrow().as_slice(), height_of(&ui, theme.accent)), ([1, 2].as_slice(), 6.));
    let said: Vec<_> = ui.access_tree().into_iter().skip(1).map(|n| (n.label, n.value)).collect();
    let bar = |name: &str, on| (name.to_string(), AccessValue::Toggled(on));
    assert_eq!(said, [bar("Mo", false), bar("Tu", false), bar("We", true)]);
}

#[test]
fn a_strip_of_days_goes_over_the_end_of_a_month_and_says_whole_dates() {
    let log = Log::default();
    let first = Date::new(2026, 12, 30).unwrap();
    let options = CalendarOptions { today: Some(first), ..Default::default() };
    let mut ui = ui_with(Theme::light().day_strip(first, 4, 0, &options, logging(&log)).w(400.));
    let said: Vec<_> = ui.access_tree().into_iter().skip(1).map(|n| n.label).collect();
    assert_eq!(said, ["30 December 2026", "31 December 2026", "1 January 2027", "2 January 2027"]);
    click(&mut ui, point(250., 30.));
    settle(&mut ui);
    assert_eq!(*log.borrow(), [2]);
    let pill = child(&ui, child(&ui, widget(&ui), 0), 0);
    assert_eq!(ui.drawn_bounds(pill).map(|b| (b.x, b.w)), Some((200., 100.)));
}

#[test]
fn a_countdown_counts_whole_seconds_and_ends_once() {
    let ends = Rc::new(Cell::new(0));
    let (heard, left) = (ends.clone(), Value::new(Duration::from_secs(3)));
    let mut ui = ui_with(div().child(Theme::light().countdown(&left, move |_| heard.set(heard.get() + 1))));
    let clock = child(&ui, widget(&ui), 0);
    let says = |ui: &Ui| ui.access(clock).unwrap().label.clone().unwrap();
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    assert_eq!(says(&ui), "0:00:03");
    // It sleeps between the seconds.
    let second = ui.next_wake().expect("a second to wait for");
    assert!(second - start <= Duration::from_secs(1));
    let now = run(&mut ui, start, 0.9);
    assert_eq!((says(&ui).as_str(), ui.wants_frame()), ("0:00:03", false));
    let now = run(&mut ui, now, 1.2);
    assert_eq!(says(&ui), "0:00:01");
    let now = run(&mut ui, now, 2.);
    assert_eq!((says(&ui).as_str(), ends.get(), left.get()), ("0:00:00", 1, Duration::ZERO));
    assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    left.set(&mut ui, Duration::from_secs(3661));
    assert_eq!(says(&ui), "1:01:01");
    run(&mut ui, now, 1.1);
    assert_eq!((says(&ui).as_str(), ends.get()), ("1:01:00", 1));
}

#[test]
fn a_countdown_goes_on_when_its_page_is_drawn_again() {
    let view = View::new(false, |&dark: &bool, view: &View<bool>| {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let again = view.clone();
        div().child(theme.countdown(Duration::from_secs(2), move |ui| again.update(ui, |dark| *dark = true)))
    });
    let mut ui = ui_with(view.el());
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    let clock = child(&ui, child(&ui, ui.root(), 0), 0);
    let now = run(&mut ui, start, 1.1);
    view.update(&mut ui, |_| {});
    let says = |ui: &Ui| ui.access(clock).expect("the same node").label.clone().unwrap();
    assert_eq!(says(&ui), "0:00:01");
    run(&mut ui, now, 3.);
    assert_eq!(says(&ui), "0:00:00", "its end draws the page again, and it does not begin anew");
    assert_eq!(ui.next_wake(), None);
}

#[test]
fn a_player_and_a_round_toggle_flip_and_take_a_value() {
    let theme = Theme::light();
    let (log, plays) = (Log::default(), Value::new(false));
    let page = div().flex_row().child(theme.play_button("Play", &plays, logging(&log))).child(theme.round_toggle(
        an_icon(),
        "Network",
        true,
        logging(&log),
    ));
    let mut ui = ui_with(page);
    let (player, round) = (child(&ui, widget(&ui), 0), child(&ui, widget(&ui), 1));
    click_on(&mut ui, player);
    click_on(&mut ui, round);
    let now = run(&mut ui, Instant::now(), 2.);
    assert_eq!((log.borrow().as_slice(), plays.get()), ([true, false].as_slice(), true));
    assert_eq!(ui.paint(round).unwrap().bg, theme.pressed);
    assert_eq!(ui.paint(child(&ui, round, 0)).unwrap().transform.scale, 1.);
    plays.set(&mut ui, false);
    run(&mut ui, now, 2.);
    assert_eq!((log.borrow().len(), ui.wants_frame()), (2, false));
}

#[test]
fn a_group_of_people_counts_those_that_do_not_show_and_reads_their_names() {
    let theme = Theme::light();
    let people = [("Ada", None), ("Bo", None), ("Cleo", None), ("Dan", None)];
    let ui = ui_with(theme.avatar_group(&people, 2));
    let names: Vec<_> = ui.access_tree().into_iter().skip(1).map(|n| n.label).collect();
    assert_eq!(names, ["Ada", "Bo", "Cleo, Dan"]);
    let left = |i: usize| ui.bounds(child(&ui, widget(&ui), i)).unwrap().x;
    assert_eq!([left(0), left(1), left(2)], [0., 30., 60.]);
    let all = ui_with(theme.avatar_group(&people, 9));
    assert_eq!(all.children(widget(&all)).len(), 4);
}

#[test]
fn the_mark_of_a_journey_is_on_its_way_at_every_width() {
    let value = Value::new(0.);
    let mut ui = ui_with(Theme::light().journey(&value, div().size(10.)).w(216.));
    let mark = child(&ui, child(&ui, widget(&ui), 1), 0);
    let at = |ui: &Ui| {
        let (b, moved) = (ui.bounds(mark).unwrap(), ui.paint(mark).unwrap().transform);
        (b.x + b.w / 2., b.y + b.h / 2. + moved.translate.y, moved.rotate)
    };
    let (x, y, steep) = at(&ui);
    assert!((x, y) == (8., 48.) && steep < -30., "{steep}");
    value.set(&mut ui, 0.5);
    settle(&mut ui);
    assert_eq!(at(&ui), (108., 14., 0.));
    value.set(&mut ui, f32::NAN);
    settle(&mut ui);
    let journey = widget(&ui);
    ui.set_style(journey, |s| s.size.width = organza::style::Dimension::Length(400.));
    ui.prepare();
    ui.prepare();
    assert!(at(&ui).2 > steep + 5., "a wider way is flatter: {:?}", at(&ui));
}

#[test]
fn a_map_without_a_way_draws_nothing_and_one_with_a_way_fades_at_its_edges() {
    let theme = Theme::light();
    assert!(drawn(&ui_with(theme.route_map(RoutePlan::default(), 0.5))).is_empty());
    let plan = RoutePlan { route: vec![point(0., 0.), point(0., -100.)], ..Default::default() };
    let ui = ui_with(theme.route_map(plan, 2.).access_label("Home"));
    assert!(count_of(&ui, theme.surface) >= 4 && count_of(&ui, theme.accent) > 0);
    let node = &ui.access_tree()[0];
    let whole = AccessValue::Number { now: 1., min: 0., max: 1. };
    assert_eq!((node.role, node.label.as_str(), node.value.clone()), (Role::Progress, "Home", whole));
}

#[test]
fn a_pulse_keeps_its_last_values_and_costs_a_frame_for_each() {
    let theme = Theme::light();
    let line = theme.pulse_line(4, 0. ..=1.);
    line.push(&mut ui_with(div()), 0.5);
    let mut ui = ui_with(line.el().access_label("Load"));
    let first = drawn(&ui).len();
    assert_eq!(first, 3, "one value is a mark of three dots");
    for value in [1., 0., f32::NAN, 0.5, 0.2, 0.3, 7.] {
        line.push(&mut ui, value);
        assert!(ui.wants_frame());
        ui.prepare();
        assert!(!ui.wants_frame());
    }
    assert!(drawn(&ui).len() > first);
    // A view that draws its page again with a line of its own goes on with the trace.
    let view = View::new((), |(), _: &View<()>| div().child(Theme::light().pulse_line(4, 0. ..=1.).el()));
    let mut ui = ui_with(view.el());
    view.update(&mut ui, |()| {});
    ui.prepare();
}

#[test]
fn eyes_follow_the_pointer_while_it_moves_and_open_after_a_blink() {
    let theme = Theme::light();
    let eyes = theme.eyes();
    let watch = eyes.clone();
    let page = div().size_full().child(eyes.el()).on_move(move |ui, _, _| watch.look(ui));
    let mut ui = ui_with(page);
    // The pupil is the largest box in the accent colour.
    let pupil = |ui: &Ui| {
        let ink = theme.accent.pack_premul();
        let mut dots: Vec<_> = drawn(ui).into_iter().filter(|(_, color)| *color == ink).map(|(rect, _)| rect).collect();
        dots.sort_by(|a, b| b[2].total_cmp(&a[2]));
        dots.first().map(|rect| rect[0] + rect[2] / 2.)
    };
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    let mut last = pupil(&ui).expect("a pupil");
    let mut now = start;
    for step in 1..8 {
        ui.dispatch(Event::MouseMove { pos: point(30. + 20. * step as f32, 12.) });
        now = run(&mut ui, now, 1. / 60.);
        let at = pupil(&ui).unwrap();
        assert!(at > last, "step {step}: {at} after {last}");
        last = at;
    }
    now = run(&mut ui, now, 1.);
    let high = |ui: &Ui| height_of(ui, theme.on_accent);
    assert_eq!(high(&ui), 24.);
    eyes.blink(&mut ui);
    now = run(&mut ui, now, 1. / 60.);
    assert!(high(&ui) < 12., "{}", high(&ui));
    run(&mut ui, now, 1.);
    assert_eq!((high(&ui), ui.wants_frame()), (24., false));
}

#[test]
fn a_level_drawn_again_by_a_view_still_tells_the_app() {
    let view = View::new(0.5, |share: &f32, view: &View<f32>| {
        div().flex_row().child(Theme::light().level(an_icon(), *share, view.on_value(|s, v| *s = v)))
    });
    let mut ui = ui_with(view.el());
    tab(&mut ui);
    for wanted in [0.55, 0.6, 0.65] {
        key(&mut ui, "up");
        ui.prepare();
        assert!((view.read(|s| *s) - wanted).abs() < 1e-5);
    }
}

#[test]
fn eyes_taken_off_the_page_in_a_blink_open_when_they_come_back() {
    let theme = Theme::light();
    let eyes = theme.eyes();
    let kept = eyes.clone();
    let view = View::new(true, move |shown: &bool, _: &View<bool>| {
        let page = div().size_full();
        if *shown { page.child(kept.el()) } else { page.child(organza::text("away")) }
    });
    let mut ui = ui_with(view.el());
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    eyes.blink(&mut ui);
    let mut now = run(&mut ui, start, 2. / 60.);
    view.update(&mut ui, |s| *s = false);
    now = run(&mut ui, now, 0.5);
    view.update(&mut ui, |s| *s = true);
    now = run(&mut ui, now, 0.5);
    eyes.blink(&mut ui);
    run(&mut ui, now, 1.);
    assert_eq!(height_of(&ui, theme.on_accent), 24.);
}

#[test]
fn a_line_moves_also_after_the_app_animated_its_element() {
    let theme = Theme::light();
    let value = Value::new(vec![1., 2., 3.]);
    let mut ui = ui_with(div().w(200.).child(theme.sparkline(value.clone())));
    let node = widget(&ui);
    let node = ui.children(node).first().copied().unwrap_or(node);
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    value.set(&mut ui, vec![3., 1., 2.]);
    let now = run(&mut ui, start, 2. / 60.);
    ui.animate(node, Duration::from_millis(100), |ui, id, t| ui.set_opacity(id, 0.5 + t / 2.));
    let now = run(&mut ui, now, 1.);
    value.set(&mut ui, vec![1., 2., 3.]);
    run(&mut ui, now, 1.);
    let fresh = ui_with(div().w(200.).child(theme.sparkline(vec![1., 2., 3.])));
    assert_eq!(drawn(&ui).len(), drawn(&fresh).len());
    assert_eq!(drawn(&ui), drawn(&fresh));
}

#[test]
fn an_animation_of_the_app_goes_on_when_the_value_is_set() {
    let theme = Theme::light();
    let value = Value::new(vec![1., 2., 3.]);
    let mut ui = ui_with(div().w(200.).child(theme.sparkline(value.clone())));
    let node = widget(&ui);
    let node = ui.children(node).first().copied().unwrap_or(node);
    let start = Instant::now();
    ui.start_frame(start);
    ui.prepare();
    ui.animate(node, Duration::from_millis(300), |ui, id, t| ui.set_opacity(id, t));
    let now = run(&mut ui, start, 2. / 60.);
    value.set(&mut ui, vec![3., 1., 2.]);
    run(&mut ui, now, 1.);
    assert_eq!(ui.paint(node).unwrap().opacity, 1.);
}

#[test]
fn two_kept_lines_that_take_turns_have_their_own_traces() {
    let theme = Theme::light();
    let (heart, breath) = (theme.pulse_line(6, 0. ..=1.), theme.pulse_line(6, 0. ..=1.));
    let mut none = ui_with(div());
    for _ in 0..4 {
        heart.push(&mut none, 0.9);
    }
    breath.push(&mut none, 0.1);
    let alone = drawn(&ui_with(div().w(200.).child(breath.el()))).len();
    let (a, b) = (heart.clone(), breath.clone());
    let view =
        View::new(true, move |first: &bool, _: &View<bool>| div().w(200.).child(if *first { a.el() } else { b.el() }));
    let mut ui = ui_with(view.el());
    ui.prepare();
    view.update(&mut ui, |f| *f = false);
    ui.prepare();
    assert_eq!(drawn(&ui).len(), alone);
}

#[test]
fn a_strip_of_no_days_and_no_bars_take_a_tab() {
    let theme = Theme::light();
    let mut ui = ui_with(
        div()
            .w(200.)
            .child(theme.day_strip(Date::MIN, 0, 0, &CalendarOptions::default(), |_, _| {}))
            .child(theme.pick_bars(&[], 0, |_, _| {})),
    );
    tab(&mut ui);
    ui.prepare();
}

#[test]
fn a_countdown_from_the_longest_time_counts() {
    let mut ui = ui_with(Theme::light().countdown(Duration::MAX, |_| {}));
    let clock = widget(&ui);
    let says = |ui: &Ui| ui.access(clock).unwrap().label.clone().unwrap();
    assert_eq!(says(&ui), "876000:00:00");
    run(&mut ui, Instant::now(), 1.1);
    assert_eq!(says(&ui), "875999:59:59");
}

#[test]
fn two_kept_pairs_of_eyes_that_take_turns_look_for_themselves() {
    let theme = Theme::light();
    let (one, other) = (theme.eyes(), theme.eyes());
    let (a, b) = (one.clone(), other.clone());
    let view = View::new(true, move |first: &bool, _: &View<bool>| {
        div().size_full().child(if *first { a.el() } else { b.el() })
    });
    let mut ui = ui_with(view.el());
    let ahead = drawn(&ui);
    move_to(&mut ui, point(300., 200.));
    one.look(&mut ui);
    run(&mut ui, Instant::now(), 1.);
    assert_ne!(drawn(&ui), ahead);
    view.update(&mut ui, |first| *first = false);
    ui.prepare();
    assert_eq!(drawn(&ui), ahead, "the other pair has not looked yet");
}

/// A view that makes its handles anew each time keeps what they show.
#[test]
fn a_line_made_anew_by_a_view_keeps_its_values() {
    let last = Rc::new(std::cell::RefCell::new(None));
    let kept = last.clone();
    let view = View::new(0, move |_: &i32, _: &View<i32>| {
        let line = Theme::light().pulse_line(6, 0. ..=1.);
        kept.replace(Some(line.clone()));
        div().w(200.).child(line.el())
    });
    let mut ui = ui_with(view.el());
    let push = |ui: &mut Ui| {
        let line = last.borrow().clone().unwrap();
        line.push(ui, 0.5);
        ui.prepare();
    };
    push(&mut ui);
    push(&mut ui);
    let before = drawn(&ui);
    view.update(&mut ui, |n| *n += 1);
    ui.prepare();
    assert_eq!(drawn(&ui), before);
    push(&mut ui);
    assert!(drawn(&ui).len() > before.len());
}

#[test]
fn a_forecast_is_a_line_to_now_and_dots_after_it() {
    let theme = Theme::light();
    let dots = |now| {
        let ui = ui_with(div().w(400.).child(theme.forecast_line(vec![3., 1., 2., 4., 2.], now)));
        let small = |rect: &[f32; 4]| (rect[2] - 3.).abs() < 0.01 && (rect[3] - 3.).abs() < 0.01;
        let all: Vec<_> =
            drawn(&ui).into_iter().filter(|(rect, c)| *c == theme.accent.pack_premul() && small(rect)).collect();
        (all.len(), all.iter().map(|(rect, _)| rect[0]).fold(f32::INFINITY, f32::min))
    };
    let (half, all, none) = (dots(2), dots(0), dots(4));
    assert!(half.0 > 20 && half.1 > 193. && all.0 > half.0, "{half:?} {all:?}");
    assert_eq!((none.0, dots(99).0), (0, 0), "all is known");
    let ui = ui_with(theme.forecast_line(Vec::new(), 0).access_label("Nothing yet"));
    assert_eq!(ui.access_tree()[0].label, "Nothing yet");
}
