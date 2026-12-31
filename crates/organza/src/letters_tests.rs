//! Texts whose letters an effect draws.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::scene::{Instance, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT_GLYPH, is_spare};
use crate::text::FakeText;
use crate::*;

const RED: Color = rgb(0xff0000);
const BLUE: Color = rgb(0x0000ff);

fn page_at(scale: f32, el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), scale, div().size_full().child(el));
    ui.prepare();
    ui
}

fn page(el: El) -> Ui {
    page_at(1., el)
}

/// Every glyph as it is drawn.
fn glyphs(ui: &Ui) -> Vec<Instance> {
    let glyph = |i: &&Instance| matches!(i.kind, KIND_GLYPH | KIND_COLOR_GLYPH | KIND_GRADIENT_GLYPH) && !is_spare(i);
    let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
    layers.flat_map(|l| ui.layer_instances(l).0.iter().filter(glyph).copied().collect::<Vec<_>>()).collect()
}

/// The letters that an effect gets for `el`, in the order that it gets them.
fn seen(el: El) -> Vec<Letter> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let kept = seen.clone();
    page(el.letter_effect(move |letter| kept.borrow_mut().push(letter.clone())));
    seen.take()
}

#[test]
fn an_effect_that_changes_nothing_draws_the_text_as_it_was() {
    let texts: [fn() -> El; 7] = [
        || text("Two words"),
        || text("wraps over more lines").w(60.).text_center(),
        || text("cut off at the end").w(60.).truncate(),
        || rich_text([span("plain "), span("red").text_color(RED), span(" 😀")]),
        || text("a gradient").text_gradient(90., RED, BLUE),
        || text("spaced").letter_spacing(3.).opacity(0.5),
        || text("two\nlines, the second is cut off").w(90.).line_clamp(2),
    ];
    for scale in [1., 1.5, 2.] {
        for (k, el) in texts.iter().enumerate() {
            let plain = glyphs(&page_at(scale, el()));
            let drawn = glyphs(&page_at(scale, el().letter_effect(|_| {})));
            assert!(!plain.is_empty() && drawn.len() == plain.len());
            for (drawn, plain) in drawn.into_iter().zip(plain) {
                // The last bit of a place may differ.
                assert!(drawn.rect.iter().zip(plain.rect).all(|(a, b)| (a - b).abs() < 1e-4), "text {k} at {scale}");
                assert_eq!(Instance { rect: plain.rect, ..drawn }, plain, "text {k} at {scale}");
            }
        }
    }
}

#[test]
fn an_effect_gets_each_letter_with_its_number_its_offset_and_its_place() {
    let letters = seen(text("é b").text_size(10.).line_height(20.).p(5.));
    let told: Vec<_> = letters.iter().map(|l| (l.index, l.count, l.at, l.line, l.cell)).collect();
    let cell = |x: f32| Rect::new(x, 5., 5., 20.);
    assert_eq!(told, [(0, 3, 0, 0, cell(5.)), (1, 3, 2, 0, cell(10.)), (2, 3, 3, 0, cell(15.))]);
}

#[test]
fn the_letters_of_later_lines_and_the_dots_of_a_cut_text_go_on_counting() {
    let letters = seen(text("aa bb").text_size(10.).line_height(20.).w(12.));
    let last = letters.last().unwrap();
    assert_eq!((last.index, last.at, last.line, last.cell.x, last.cell.y), (4, 4, 1, 5., 20.));

    let letters = seen(text("abcdefgh").text_size(10.).w(20.).truncate());
    let told: Vec<_> = letters.iter().map(|l| (l.index, l.at)).collect();
    assert_eq!(told, [(0, 0), (1, 1), (2, 2), (8, 8)], "the dots have the length of the text");
    assert!(letters.iter().all(|l| l.count == 8));
}

#[test]
fn a_letter_is_moved_scaled_faded_and_coloured() {
    let word = || text("ab").text_size(10.).line_height(20.);
    let plain = glyphs(&page(word()));
    let changed = glyphs(&page(word().letter_effect(|letter| {
        if letter.index == 1 {
            letter.translate = point(3., -2.);
            letter.opacity = 0.5;
            letter.color = RED;
        }
    })));
    assert_eq!(changed[0], plain[0], "the other one stays as it is");
    let [x, y, w, h] = plain[1].rect;
    assert_eq!((changed[1].rect, changed[1].color), ([x + 3., y - 2., w, h], RED.opacity(0.5).pack_premul()));

    let half = glyphs(&page(word().letter_effect(|letter| letter.scale = 0.5)));
    // The cell of the first letter is 5 wide and 20 high, so its middle stays at 2.5 and 10.
    let [x, y, w, h] = plain[0].rect;
    assert_eq!(half[0].rect, [2.5 + (x - 2.5) / 2., 10. + (y - 10.) / 2., w / 2., h / 2.]);
}

#[test]
fn a_letter_that_is_not_there_draws_nothing() {
    for hide in [
        |l: &mut Letter| l.opacity = 0.,
        |l: &mut Letter| l.scale = 0.,
        |l: &mut Letter| l.scale = f32::NAN,
        |l: &mut Letter| l.translate.x = f32::INFINITY,
        |l: &mut Letter| l.opacity = f32::NAN,
    ] {
        assert_eq!(glyphs(&page(text("ab").letter_effect(hide))), []);
    }
    let strange = page(text("ab").letter_effect(|l| (l.blur, l.opacity) = (f32::NAN, 9.)));
    assert_eq!(glyphs(&strange), glyphs(&page(text("ab"))), "without a blur, and no more than there");
}

#[test]
fn a_blurred_letter_is_made_of_faint_copies_around_its_place() {
    let blurred = |by: f32| glyphs(&page(text("a").text_color(Color::BLACK).letter_effect(move |l| l.blur = by)));
    let (sharp, blurred) = (blurred(0.), blurred(4.));
    let place = sharp[0].rect;
    let mean = |of: fn(&Instance) -> f32| blurred.iter().map(of).sum::<f32>() / blurred.len() as f32;
    let (x, y) = (mean(|i| i.rect[0]) - place[0], mean(|i| i.rect[1]) - place[1]);
    assert!(x.abs() < 0.7 && y.abs() < 0.7, "about its place: {x} {y}");
    let far = blurred.iter().map(|i| (i.rect[0] - place[0]).powi(2)).sum::<f32>() / blurred.len() as f32;
    assert!((3. ..5.).contains(&far.sqrt()), "spread by the blur: {}", far.sqrt());
    assert!(blurred.iter().all(|i| i.color >> 24 < 40), "each is faint");
}

#[test]
fn another_letter_is_drawn_in_the_middle_of_the_place() {
    let word = |s: &str| text(s.to_string()).text_size(10.).line_height(20.);
    let instead = glyphs(&page(word("ab").letter_effect(|l| l.instead = (l.index == 1).then_some('x'))));
    assert_eq!(instead, glyphs(&page(word("ax"))), "all letters of this font are as wide");
}

#[test]
fn a_letter_of_two_colours_goes_from_one_to_the_other() {
    let ui = page(text("a").letter_effect(|l| (l.color, l.color_end) = (RED, Some(BLUE))));
    let glyph = glyphs(&ui)[0];
    assert_eq!((glyph.kind, glyph.color), (KIND_GRADIENT_GLYPH, RED.pack_premul()));
    assert_ne!(glyph.border_color, glyph.color);
    let emoji = page(text("😀").letter_effect(|l| (l.color, l.color_end) = (RED, Some(BLUE))));
    assert_eq!(glyphs(&emoji)[0].kind, KIND_COLOR_GLYPH, "an emoji has its own");
}

#[test]
fn a_repaint_draws_what_the_effect_says_now_and_lays_nothing_out() {
    let up = Rc::new(Cell::new(0f32));
    let held = up.clone();
    let place = Slot::default();
    let word = text("abc").slot(&place).letter_effect(move |l| {
        l.translate.y = -held.get();
        l.blur = held.get() / 4.;
    });
    let mut ui = page(div().flex_col().child(text("over")).child(word).child(text("under")));
    let rest = glyphs(&ui);
    for by in [5., 0., 2., 0.] {
        up.set(by);
        ui.repaint(place.get().unwrap());
        ui.prepare();
        assert_eq!(ui.stats().nodes_laid_out, 0);
        // More letters than before is no reason to lose those of the next text.
        let now = glyphs(&ui);
        assert_eq!((&now[..4], &now[now.len() - 5..]), (&rest[..4], &rest[rest.len() - 5..]));
        assert_eq!(now == rest, by == 0.);
    }
}

#[test]
fn a_view_draws_with_the_effect_of_its_last_description() {
    let view = View::new(1f32, |&up, _| match up {
        0. => text("ab"),
        up => text("ab").letter_effect(move |l| l.translate.y = -up),
    });
    let mut ui = page(view.el());
    let y = |ui: &Ui| glyphs(ui)[0].rect[1];
    let first = y(&ui);
    let mut go = |up: f32| {
        view.update(&mut ui, |s| *s = up);
        ui.prepare();
        y(&ui)
    };
    assert_eq!([go(4.), go(0.), go(1.)], [first - 3., first + 1., first]);
}
