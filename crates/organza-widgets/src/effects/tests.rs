//! The effects as they are drawn: on the way, at rest, with reduced motion, and in a view that draws them again.

use std::time::{Duration, Instant};

use organza::scene::{Instance, KIND_GLYPH, KIND_GRADIENT_GLYPH, KIND_QUAD, KIND_SHADOW};
use organza::{Color, Cursor, El, Event, NodeId, Point, Role, Ui, View, div, point, rgb, text};

use super::follow::Spring;
use super::{chance, words};
use crate::test_support::*;
use crate::{Reveal, Theme, Value};

const FRAME: Duration = Duration::from_micros(16_667);

/// A page that a clock of its own drives.
struct Film {
    ui: Ui,
    now: Instant,
}

impl Film {
    /// The clock runs before `el` is there, so each film of it is the same.
    fn of(el: El) -> Film {
        Film::with_motion(el, false)
    }

    fn with_motion(el: El, reduced: bool) -> Film {
        let mut film = Film { ui: ui_with(div()), now: Instant::now() };
        film.ui.set_reduced_motion(reduced);
        film.go(0.);
        let root = film.ui.root();
        film.ui.clear_children(root);
        film.ui.append(root, el);
        film.go(0.);
        film
    }

    /// Draws the frames of so many seconds, 60 in each.
    fn go(&mut self, secs: f32) {
        for _ in 0..=(secs * 60.) as usize {
            self.ui.start_frame(self.now);
            self.ui.prepare();
            self.now += FRAME;
        }
    }

    /// Draws until nothing moves, and returns how many frames that took.
    fn rest(&mut self) -> usize {
        let mut frames = 0;
        while self.ui.wants_frame() {
            self.go(0.);
            frames += 1;
            assert!(frames < 600, "it does not come to rest");
        }
        frames
    }

    fn point_at(&mut self, x: f32, y: f32) {
        self.ui.dispatch(Event::MouseMove { pos: point(x, y) });
    }

    fn drawn(&self, wanted: impl Fn(&Instance) -> bool) -> Vec<Instance> {
        let layers = (0..self.ui.layer_slots() as u32).filter(|&l| self.ui.layer_live(l));
        let of = |l| {
            self.ui.layer_instances(l).0.iter().filter(|i| i.rect[2] > 0. && wanted(i)).copied().collect::<Vec<_>>()
        };
        layers.flat_map(of).collect()
    }

    /// The letters that show at all.
    fn letters(&self) -> Vec<Instance> {
        self.drawn(|i| matches!(i.kind, KIND_GLYPH | KIND_GRADIENT_GLYPH) && i.color >> 24 != 0)
    }
}

fn theme() -> Theme {
    Theme::light()
}

/// What `el` draws when it is at rest from the start.
fn at_once(el: El) -> Vec<Instance> {
    let mut film = Film::with_motion(el, true);
    film.go(0.1);
    assert!(!film.ui.wants_frame(), "nothing moves with reduced motion");
    film.letters()
}

/// Whether both are the same letters, to a hundredth of a pixel.
fn same(a: &[Instance], b: &[Instance]) -> bool {
    let near =
        |a: &Instance, b: &Instance| a.color == b.color && a.rect.iter().zip(b.rect).all(|(a, b)| (a - b).abs() < 0.01);
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b))
}

#[test]
fn a_text_that_comes_ends_as_the_plain_text_and_is_that_at_once_with_reduced_motion() {
    let t = theme();
    let plain = at_once(text("Good morning Ada"));
    assert_eq!(plain.len(), 14);
    let reveal = |how| move || theme().reveal_text("Good morning Ada", how);
    type Make<'a> = Box<dyn Fn() -> El + 'a>;
    let all: [(&str, Make); 6] = [
        ("rise", Box::new(reveal(Reveal::Rise))),
        ("focus", Box::new(reveal(Reveal::Focus))),
        ("pop", Box::new(reveal(Reveal::Pop))),
        ("gather", Box::new(reveal(Reveal::Gather))),
        ("decode", Box::new(|| t.decode_text("Good morning Ada"))),
        ("stream", Box::new(|| t.stream_text("Good morning Ada"))),
    ];
    for (name, el) in all {
        assert!(same(&at_once(el()), &plain), "{name} with reduced motion");
        let mut film = Film::of(el());
        film.go(0.1);
        assert!(!same(&film.letters(), &plain), "{name} is on its way");
        let label = &film.ui.access_tree()[0].label;
        assert_eq!(label, "Good morning Ada", "{name} is read as a whole from the start");
        let frames = film.rest();
        assert!((20..150).contains(&frames), "{name} took {frames} frames");
        assert!(same(&film.letters(), &plain), "{name} at its end");
    }
}

#[test]
fn an_empty_text_and_one_of_spaces_rest() {
    for words in ["", "   ", "\n"] {
        for el in [theme().reveal_text(words, Reveal::Focus), theme().decode_text(words), theme().stream_text(words)] {
            let mut film = Film::of(el);
            film.rest();
            assert_eq!(film.letters(), []);
        }
    }
}

#[test]
fn a_new_text_comes_as_the_first_one_did() {
    let value = Value::new("one".to_string());
    let mut film = Film::of(theme().reveal_text(&value, Reveal::Rise));
    film.rest();
    value.set(&mut film.ui, "three".into());
    film.go(0.05);
    let start = film.letters().len();
    assert!(start == 0 || !same(&film.letters(), &at_once(text("three"))));
    film.rest();
    assert!(same(&film.letters(), &at_once(text("three"))));
}

#[test]
fn only_the_letters_that_differ_are_decoded() {
    let (t, value) = (theme(), Value::new("AB12".to_string()));
    let mut film = Film::of(t.decode_text(&value).text_color(t.text));
    film.rest();
    value.set(&mut film.ui, "AB34".into());
    film.go(0.05);
    let muted: Vec<bool> = film.letters().iter().map(|i| i.color == t.muted.pack_premul()).collect();
    assert_eq!(muted, [false, false, true, true]);
    film.rest();
    assert!(film.letters().iter().all(|i| i.color == t.text.pack_premul()));
}

#[test]
fn what_was_written_stays_while_the_answer_goes_on() {
    let value = Value::new("One two".to_string());
    let mut film = Film::of(theme().stream_text(&value));
    film.rest();
    let before = film.letters();
    // The last word gets longer, and one comes.
    value.set(&mut film.ui, "One twofold three".into());
    film.go(0.);
    let now = film.letters();
    assert!(same(&now[..6], &before), "nothing that was there moves");
    assert_eq!(now.len(), 10, "the end of the word is there, and the new word not yet");
    film.go(0.1);
    assert!(film.letters().len() > 10);
    film.rest();
    assert!(same(&film.letters(), &at_once(text("One twofold three"))));
}

#[test]
fn an_answer_that_comes_faster_than_it_is_shown_does_not_fall_behind() {
    let value = Value::new(String::new());
    let mut film = Film::of(theme().stream_text(&value));
    for _ in 0..40 {
        value.set(&mut film.ui, value.get() + "word word ");
        film.go(0.03);
    }
    let frames = film.rest();
    assert!(frames < 65, "{frames} frames after the last word");
}

#[test]
fn the_light_runs_over_the_text_and_pauses() {
    let t = theme();
    let mut film = Film::of(t.shimmer_text_in("Thinking", Color::BLACK, t.focus));
    let still = |film: &Film| film.letters().iter().all(|i| i.color == Color::BLACK.pack_premul());
    film.go(0.7);
    assert!(!still(&film), "the light is over it");
    let mut paused = false;
    for _ in 0..120 {
        film.go(0.);
        paused |= !film.ui.wants_frame();
    }
    assert!(paused, "no frames in the pause");
    let mut film = Film::with_motion(t.shimmer_text("Thinking"), true);
    film.go(0.1);
    assert!(!film.ui.wants_frame());
}

#[test]
fn letters_grow_under_the_pointer_and_sink_back() {
    let mut film = Film::of(theme().lens_text("Point at me").text_size(20.).line_height(30.));
    let rest = film.letters();
    film.rest();
    film.point_at(25., 15.);
    let frames = film.rest();
    assert!(frames > 5, "it moves on a spring");
    let near = film.letters();
    // The third letter is at the pointer, and the last one far from it.
    assert!(near[2].rect != rest[2].rect && near[2].color != rest[2].color);
    assert_eq!((near[8].rect[1], near[8].color), (rest[8].rect[1], rest[8].color));
    let places = |letters: &[Instance]| letters.iter().map(|i| i.rect[0]).collect::<Vec<_>>();
    assert!(places(&near).is_sorted(), "no letter passes another one");
    film.point_at(25., 200.);
    film.rest();
    assert!(same(&film.letters(), &rest));
    film.ui.set_reduced_motion(true);
    film.point_at(25., 15.);
    film.go(0.);
    assert!(same(&film.letters(), &near) && !film.ui.wants_frame(), "at once with reduced motion");
}

#[test]
fn letters_that_both_texts_have_glide_and_the_text_ends_as_the_plain_one() {
    let value = Value::new("cat".to_string());
    let mut film = Film::of(theme().morph_text(&value));
    film.rest();
    let old = film.letters();
    assert!(same(&old, &at_once(text("cat"))));
    value.set(&mut film.ui, "a cat".into());
    film.go(0.);
    // The first frame draws the letters where they were.
    let first = film.letters();
    assert!(old.iter().all(|old| first.iter().any(|i| (i.rect[0] - old.rect[0]).abs() < 0.01)));
    film.go(0.2);
    let on_the_way = film.letters().iter().map(|i| i.rect[0]).fold(0., f32::max);
    film.rest();
    let end = film.letters();
    assert!(same(&end, &at_once(text("a cat"))));
    let (from, to) = (old[2].rect[0], end[3].rect[0]);
    assert!(from < on_the_way && on_the_way < to, "{from} {on_the_way} {to}");
    let tree = film.ui.access_tree();
    assert_eq!((tree.len(), tree[0].role, tree[0].label.as_str()), (1, Role::Text, "a cat"));
}

#[test]
fn a_change_in_the_middle_of_another_one_goes_on_from_where_the_letters_are() {
    let value = Value::new("x".to_string());
    let mut film = Film::of(theme().morph_text(&value).text_size(20.));
    value.set(&mut film.ui, "          x".into());
    film.go(0.35);
    let place = |film: &Film| film.letters()[0].rect[0];
    let middle = place(&film);
    assert!((10. ..90.).contains(&middle), "{middle}");
    value.set(&mut film.ui, "x".into());
    film.go(0.);
    assert!((place(&film) - middle).abs() < 0.01, "no jump");
    film.rest();
    assert_eq!(place(&film), 0.);
}

#[test]
fn code_keeps_its_colours_while_it_changes() {
    let value = Value::new("fn a() {}".to_string());
    let mut film = Film::of(theme().morph_code("rust", &value).w(300.));
    let colors = |film: &Film| film.letters().iter().map(|i| i.color).collect::<Vec<_>>();
    let keyword = colors(&film)[0];
    assert_ne!(keyword, *colors(&film).last().unwrap());
    value.set(&mut film.ui, "pub fn a() {}".into());
    film.rest();
    assert_eq!(colors(&film)[3], keyword, "the `fn` after `pub`");
    let mut plain = film.letters();
    plain.truncate(4);
    assert_eq!(plain.len(), 4);
}

/// The fills and the strokes that are drawn over the page, in the colour of the focus with any opacity.
fn marks(film: &Film) -> Vec<Instance> {
    film.drawn(|i| i.kind == KIND_QUAD && (i.color >> 24 != 0 || i.border_color >> 24 != 0))
}

#[test]
fn a_trail_follows_the_pointer_and_is_gone_soon() {
    let mut film = Film::of(theme().pointer_trail(div().size_full()));
    assert_eq!((film.rest(), film.drawn(|_| true).len()), (0, 0));
    let move_on = |film: &mut Film| {
        for k in 0..10 {
            film.point_at(20. + k as f32 * 12., 50.);
            film.go(0.);
        }
        film.drawn(|_| true).len()
    };
    assert!(move_on(&mut film) > 20);
    let frames = film.rest();
    assert!((10..30).contains(&frames), "{frames}");
    assert_eq!(film.drawn(|_| true), []);
    film.ui.set_pointer_is_finger(true);
    assert_eq!(move_on(&mut film), 0, "none under a finger");
    film.ui.set_pointer_is_finger(false);
    film.ui.set_reduced_motion(true);
    assert_eq!(move_on(&mut film), 0, "none with reduced motion");
}

#[test]
fn a_ring_goes_around_the_button_under_the_pointer() {
    let button = div().w(80.).h(30.).rounded(6.).hover_bg(Color::BLACK).cursor(Cursor::Pointer).on_click(|_, _| {});
    let page = div().size_full().child(button.absolute().left(100.).top(100.));
    let mut film = Film::of(theme().pointer_ring(page));
    let ring = |film: &Film| {
        let ring = marks(film).into_iter().find(|i| i.border > 0.);
        ring.map(|i| i.rect.map(f32::round))
    };
    assert_eq!(ring(&film), None, "there is none before the pointer comes");
    film.point_at(20., 30.);
    film.rest();
    assert_eq!(ring(&film), Some([5., 15., 30., 30.]));
    film.point_at(110., 110.);
    film.rest();
    assert_eq!(ring(&film), Some([96., 96., 88., 38.]), "4 off the button, wherever the pointer is on it");
    film.ui.dispatch(Event::MouseExit);
    film.rest();
    assert_eq!(ring(&film), None);
    film.ui.set_reduced_motion(true);
    film.point_at(110., 110.);
    film.go(0.);
    assert_eq!((ring(&film), film.ui.wants_frame()), (Some([96., 96., 88., 38.]), false), "at once");
}

#[test]
fn a_click_sends_out_sparks_and_reaches_the_page() {
    let clicks = Value::new(0.);
    let counted = clicks.clone();
    let page = div().size_full().on_click(move |ui, _| counted.set(ui, counted.get() + 1.));
    let mut film = Film::of(theme().press_burst(page));
    for n in 1..=2 {
        film.ui.dispatch(Event::MouseDown { pos: point(50., 60.) });
        film.ui.dispatch(Event::MouseUp { pos: point(50., 60.) });
        film.go(0.1);
        assert!(!film.drawn(|_| true).is_empty());
        let frames = film.rest();
        assert!((15..45).contains(&frames), "{frames}");
        assert_eq!((film.drawn(|_| true), clicks.get()), (vec![], n as f64));
    }
    film.ui.set_reduced_motion(true);
    click(&mut film.ui, point(50., 60.));
    assert_eq!((film.ui.wants_frame(), clicks.get()), (false, 3.));
}

#[test]
fn a_light_follows_the_pointer_over_the_card() {
    let mut film = Film::of(theme().lit_card(text("Team")).w(200.).h(100.));
    let lit = |film: &Film| film.drawn(|i| i.kind == KIND_SHADOW && i.color >> 24 != 0);
    assert_eq!(lit(&film), []);
    film.point_at(60., 40.);
    film.rest();
    let middle = |i: &Instance| point(i.rect[0] + i.rect[2] / 2., i.rect[1] + i.rect[3] / 2.);
    let near = |a: Point, b: Point| (a.x - b.x).abs() < 0.2 && (a.y - b.y).abs() < 0.2;
    assert!(!lit(&film).is_empty() && lit(&film).iter().all(|i| near(middle(i), point(60., 40.))));
    let inside = |i: &Instance| i.clip[0] >= 0. && i.clip[1] >= 0. && i.clip[2] <= 200. && i.clip[3] <= 100.;
    assert!(lit(&film).iter().all(inside), "it stays on the card");
    film.point_at(300., 200.);
    film.rest();
    assert_eq!(lit(&film), []);
}

#[test]
fn an_element_leans_towards_the_pointer_and_swings_back() {
    let button = div().w(100.).h(40.).on_click(|_, _| {});
    let mut film = Film::of(div().flex_col().items_start().child(theme().leaning(button)));
    let outer = child(&film.ui, widget(&film.ui), 0);
    let button = child(&film.ui, child(&film.ui, outer, 0), 0);
    let left = |film: &Film| film.ui.drawn_bounds(button).unwrap().x;
    assert_eq!((left(&film), film.ui.bounds(outer).unwrap().w), (0., 100.));
    film.point_at(90., 20.);
    film.rest();
    assert!((left(&film) - 11.2).abs() < 0.1, "28 % of the 40 from its middle: {}", left(&film));
    film.point_at(300., 200.);
    let mut least = 0f32;
    while film.ui.wants_frame() {
        film.go(0.);
        least = least.min(left(&film));
    }
    assert!(least < -0.5 && left(&film) == 0., "past its place and back: {least}");
    film.ui.set_reduced_motion(true);
    film.point_at(90., 20.);
    film.rest();
    assert_eq!(left(&film), 0.);
}

/// All of the effects on one page, with a text that a view draws from its state.
fn page(words: &str) -> El {
    let t = theme();
    let content = div()
        .flex_col()
        .items_start()
        .child(t.reveal_text(words, Reveal::Pop))
        .child(t.decode_text(words))
        .child(t.stream_text(words))
        .child(t.morph_text(words))
        .child(t.lens_text(words))
        .child(t.lit_card(text(words.to_string())).w(200.))
        .child(t.leaning(t.button(words)));
    t.pointer_ring(t.press_burst(t.pointer_trail(content)))
}

#[test]
fn a_view_that_draws_them_again_ends_as_a_page_made_anew() {
    let view = View::new("one".to_string(), |words: &String, _| page(words));
    let mut film = Film::of(view.el());
    let mut nodes = film.ui.node_count();
    for (k, words) in ["two", "two", "three words here", "", "one"].into_iter().enumerate() {
        film.point_at(20. + k as f32 * 9., 60. + k as f32 * 20.);
        view.update(&mut film.ui, |s| *s = words.to_string());
        film.go(0.1);
        view.update(&mut film.ui, |_| {});
        film.go(0.1);
        film.point_at(390., 290.);
        film.ui.dispatch(Event::MouseExit);
        film.rest();
        let mut anew = Film::of(page(words));
        anew.rest();
        assert!(same(&film.letters(), &anew.letters()), "{words:?}");
        nodes = nodes.max(film.ui.node_count());
        assert_eq!(film.ui.node_count(), nodes, "no node is left over");
    }
}

#[test]
fn an_effect_goes_on_when_its_view_is_drawn_again() {
    let view = View::new(0, |_: &i32, _| theme().reveal_text("Good morning", Reveal::Rise));
    let (mut film, mut other) = (Film::of(view.el()), Film::of(theme().reveal_text("Good morning", Reveal::Rise)));
    film.go(0.2);
    other.go(0.2);
    view.update(&mut film.ui, |n| *n += 1);
    film.go(0.);
    other.go(0.);
    assert!(same(&film.letters(), &other.letters()));
}

#[test]
fn a_removed_page_leaves_nothing_that_moves() {
    let mut film = Film::of(page("some words"));
    film.point_at(30., 30.);
    click(&mut film.ui, point(30., 30.));
    film.go(0.05);
    let id: NodeId = widget(&film.ui);
    film.ui.remove(id);
    assert!(film.rest() < 3);
}

#[test]
fn a_spring_comes_to_rest_at_its_aim_at_any_rate_of_frames() {
    for (secs, calm) in [(1. / 240., 1.), (1. / 60., 0.4), (0.05, 0.4), (0.05, 1.)] {
        let mut spring = Spring::default();
        spring.aim = 100.;
        let mut most = 0f32;
        let mut steps = 0;
        while !spring.rests(0.05) {
            spring.step(secs, 30., calm);
            most = most.max(spring.now);
            steps += 1;
            assert!(steps < 2000, "it does not rest");
        }
        assert_eq!(spring.now, 100.);
        assert!(most < if calm == 1. { 100.5 } else { 130. }, "{most}");
    }
}

#[test]
fn words_and_dice() {
    assert_eq!(words(" one  two\nthree "), [1, 6, 10]);
    assert_eq!(words(""), []);
    assert!((0..1000).all(|k| (0. ..1.).contains(&chance(k))));
    let mean = (0..1000).map(chance).sum::<f32>() / 1000.;
    assert!((0.45..0.55).contains(&mean));
}

#[test]
fn the_effects_at_the_pointer_take_the_colours_of_a_new_theme() {
    type Wrap = fn(&Theme, El) -> El;
    let all: [(&str, Wrap); 4] = [
        ("ring", |t, page| t.pointer_ring(page)),
        ("trail", |t, page| t.pointer_trail(page)),
        ("sparks", |t, page| t.press_burst(page)),
        ("light", |t, page| t.lit_card(page).size_full()),
    ];
    for (name, wrap) in all {
        let view = View::new(false, move |&other, _| {
            let focus = if other { rgb(0x00ff00) } else { rgb(0xff0000) };
            wrap(&Theme { focus, warning: focus, background: focus, ..theme() }, div().size_full())
        });
        let mut film = Film::of(view.el());
        for k in 0..6 {
            film.point_at(100. + 9. * k as f32, 100.);
            film.go(0.);
        }
        click(&mut film.ui, point(150., 100.));
        film.go(0.05);
        // The colours are red and green whatever their opacity.
        let count = |film: &Film, of: usize| {
            let own = |i: &Instance| {
                [i.color, i.border_color].iter().any(|c| {
                    let bytes = c.to_le_bytes();
                    bytes[3] > 0 && bytes[of] == bytes[3] && bytes[1 - of] == 0 && bytes[2] == 0
                })
            };
            film.drawn(own).len()
        };
        let found = [count(&film, 0), count(&film, 1)].iter().filter(|&&n| n > 0).count();
        assert_eq!(found, 1, "{name} has one colour");
        let first = usize::from(count(&film, 1) > 0);
        view.update(&mut film.ui, |other| *other = true);
        film.ui.prepare();
        assert_eq!((count(&film, first), count(&film, 1 - first) > 0), (0, true), "{name} has the other one");
    }
}

#[test]
fn an_animation_of_the_app_on_the_same_element_stops_no_effect() {
    let slow = Duration::from_millis(100);
    // The light of a card goes on, and goes out when the pointer leaves.
    let mut film = Film::of(theme().lit_card(text("Team")).w(200.).h(100.));
    let card = widget(&film.ui);
    film.point_at(60., 40.);
    film.go(0.05);
    film.ui.animate(card, slow, |_, _, _| {});
    film.go(0.3);
    film.point_at(300., 200.);
    film.rest();
    assert_eq!(film.drawn(|i| i.kind == KIND_SHADOW && i.color >> 24 != 0), []);

    let mut film = Film::of(theme().lens_text("Point at me").text_size(20.));
    let (rest, lens) = (film.letters(), widget(&film.ui));
    film.point_at(25., 10.);
    film.go(0.05);
    film.ui.animate(lens, slow, |_, _, _| {});
    film.go(0.05);
    film.point_at(300., 200.);
    film.rest();
    assert!(same(&film.letters(), &rest));

    let calls = Value::new(0.);
    let counted = calls.clone();
    let title = theme().reveal_text("Hello", Reveal::Rise);
    let mut film = Film::of(title.animate(slow, move |ui, _, _| counted.set(ui, counted.get() + 1.)));
    film.go(0.1);
    assert!(!same(&film.letters(), &at_once(text("Hello"))), "it still comes in");
    let title = widget(&film.ui);
    film.ui.animate(title, slow, |_, _, _| {});
    film.rest();
    assert!(same(&film.letters(), &at_once(text("Hello"))) && calls.get() > 3.);
}

#[test]
fn another_effect_in_the_place_of_one_plays_from_its_start() {
    let view = View::new(0, |&n: &i32, _| match n {
        0 => theme().reveal_text("Hello", Reveal::Rise),
        1 => theme().decode_text("Hello"),
        _ => theme().stream_text("Hello"),
    });
    let mut film = Film::of(view.el());
    for n in [1, 2, 0] {
        film.rest();
        view.update(&mut film.ui, |s| *s = n);
        film.go(0.05);
        assert!(!same(&film.letters(), &at_once(text("Hello"))), "{n} plays");
        film.rest();
        assert!(same(&film.letters(), &at_once(text("Hello"))), "{n} ends");
    }
}
