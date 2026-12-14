use std::time::Duration;

use crate::scene::{Instance, KIND_GLYPH, is_spare};
use crate::text::FakeText;
use crate::*;

const INK: Color = rgb(0x101010);
const HOVER: Color = rgb(0xff0000);
const OTHER: Color = rgb(0x0000ff);

const ICON: &str = r#"<svg viewBox="0 0 16 16"><path d="M2 2h12v12H2z"/></svg>"#;

fn page(el: El) -> Ui {
    let mut ui =
        Ui::new(Box::new(FakeText::default()), size(200., 200.), 1., div().size_full().text_color(INK).child(el));
    ui.prepare();
    ui
}

/// The colours of the glyphs and of the icons, in drawing order, each once in a row.
fn inks(ui: &Ui) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for l in (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l)) {
        let seen = |i: &&Instance| i.kind == KIND_GLYPH && !is_spare(i);
        out.extend(ui.layer_instances(l).0.iter().filter(seen).map(|i| i.color));
    }
    out.dedup();
    out
}

fn packed<const N: usize>(colors: [Color; N]) -> Vec<u32> {
    colors.map(Color::pack_premul).to_vec()
}

fn row() -> El {
    div().w(100.).h(50.).hover_text_color(HOVER)
}

fn point_at(ui: &mut Ui, x: f32, y: f32) {
    ui.dispatch(Event::MouseMove { pos: point(x, y) });
    ui.prepare();
}

#[test]
fn texts_and_icons_at_any_depth_take_the_hover_colour_and_give_it_back() {
    let mut ui = page(div().size_full());
    let glyph = ui.add_icon(Icon::from_svg(ICON).expect("an icon"));
    let row = row().child(text("ab")).child(div().child(div().child(icon(glyph).w(16.).h(16.)).child(text("cd"))));
    ui.append(ui.root(), row.absolute().left(0.).top(0.));
    ui.prepare();
    assert_eq!(inks(&ui), packed([INK]));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([HOVER]));
    assert_eq!(ui.stats().layers_encoded, 0, "a hover is a patch");
    point_at(&mut ui, 190., 190.);
    assert_eq!(inks(&ui), packed([INK]));
}

#[test]
fn a_colour_set_nearer_the_text_wins() {
    let own = text("b").text_color(OTHER);
    let below_own = div().text_color(OTHER).child(text("c"));
    let mut ui = page(row().child(text("a")).child(own).child(below_own));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([HOVER, OTHER]));
}

#[test]
fn the_hover_colour_wins_over_the_text_colour_of_the_same_element() {
    let mut ui = page(row().text_color(OTHER).child(text("a")));
    assert_eq!(inks(&ui), packed([OTHER]));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([HOVER]));
}

#[test]
fn a_nearer_hover_wins_and_without_it_the_outer_one_is_inherited() {
    let inner = div().w(50.).h(20.).hover_text_color(OTHER).child(text("a"));
    let mut ui = page(row().child(inner));
    point_at(&mut ui, 90., 40.);
    assert_eq!(inks(&ui), packed([HOVER]));
    point_at(&mut ui, 5., 5.);
    assert_eq!(inks(&ui), packed([OTHER]));
}

#[test]
fn pressed_and_focus_colours_follow_their_states() {
    let mut ui = page(row().focusable().active_text_color(OTHER).focus_text_color(rgb(0x00ff00)).child(text("a")));
    ui.dispatch(Event::MouseDown { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(inks(&ui), packed([OTHER]));
    ui.dispatch(Event::MouseUp { pos: point(10., 10.) });
    point_at(&mut ui, 190., 190.);
    ui.blur();
    ui.focus_next();
    ui.prepare();
    assert_eq!(inks(&ui), packed([rgb(0x00ff00)]));
}

#[test]
fn a_colour_of_one_state_alone_reaches_the_text_inside() {
    let mut pressed = page(div().w(100.).h(50.).active_text_color(HOVER).child(text("a")));
    pressed.dispatch(Event::MouseDown { pos: point(10., 10.) });
    pressed.prepare();
    assert_eq!(inks(&pressed), packed([HOVER]), "pressed");
    let mut focused = page(div().w(100.).h(50.).focusable().focus_text_color(HOVER).child(text("a")));
    focused.focus_next();
    focused.prepare();
    assert_eq!(inks(&focused), packed([HOVER]), "focused");
    focused.blur();
    focused.prepare();
    assert_eq!(inks(&focused), packed([INK]), "not focused any more");
}

#[test]
fn the_colour_eases_with_the_transition_and_turns_back_from_where_it_is() {
    let ms = Duration::from_millis;
    let mut ui = page(row().transition(Timing::ease(ms(100), Curve::Linear)).child(text("a")));
    let start = ui.now;
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([INK]), "it starts from the inherited colour");
    ui.advance_to(start + ms(50));
    ui.prepare();
    let half = INK.lerp(HOVER, 0.5);
    assert_eq!(inks(&ui), packed([half]));
    point_at(&mut ui, 190., 190.);
    assert_eq!(inks(&ui), packed([half]), "no jump when the pointer leaves half way");
    ui.advance_to(start + ms(100));
    ui.prepare();
    assert_eq!(inks(&ui), packed([half.lerp(INK, 0.5)]));
    ui.advance_to(start + ms(400));
    ui.prepare();
    assert_eq!(inks(&ui), packed([INK]));
}

#[test]
fn a_colour_set_later_reaches_the_texts_already_there() {
    let mut ui = page(div().w(100.).h(50.).child(div().child(text("a"))));
    let n = ui.children(ui.root())[0];
    ui.set_hover(n, |h| h.text_color = Some(HOVER));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([HOVER]));
    ui.set_paint(n, |p| p.text_color = Some(OTHER));
    point_at(&mut ui, 190., 190.);
    assert_eq!(inks(&ui), packed([OTHER]));
    ui.set_paint(n, |p| p.text_color = None);
    ui.prepare();
    assert_eq!(inks(&ui), packed([INK]));
}

#[test]
fn set_text_color_makes_the_colour_the_texts_own() {
    let t = Slot::default();
    let mut ui = page(row().child(text("a").slot(&t)));
    ui.set_text_color(t.get().unwrap(), INK);
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([INK]));
}

#[test]
fn the_text_and_the_placeholder_of_an_input_follow() {
    let mut ui = page(row().child(text_input("ab").w(50.)));
    point_at(&mut ui, 90., 40.);
    assert_eq!(inks(&ui), packed([HOVER]));
    let mut ui = page(row().child(text_input("").placeholder("ab").w(50.)));
    point_at(&mut ui, 90., 40.);
    assert_eq!(inks(&ui), packed([HOVER.opacity(0.5)]));
}

#[test]
fn texts_outside_a_coloured_element_are_not_drawn_again() {
    let mut ui = page(div().flex_col().child(row().child(text("a"))).child(text("b")).child(text("c")));
    point_at(&mut ui, 10., 10.);
    assert_eq!(ui.stats().patches, 2, "the element and its one text");
}

#[test]
fn a_hidden_layer_shown_later_has_the_colour_of_now() {
    let panel = Slot::default();
    let inner = div().layer().child(text("a"));
    let mut ui = page(row().child(div().child(inner).slot(&panel)));
    let hide = |ui: &mut Ui, hidden: bool| {
        let display = if hidden { crate::style::Display::None } else { crate::style::Display::Flex };
        ui.set_style(panel.get().unwrap(), |s| s.display = display);
        ui.prepare();
    };
    hide(&mut ui, true);
    point_at(&mut ui, 10., 10.);
    hide(&mut ui, false);
    assert_eq!(inks(&ui), packed([HOVER]));
}

#[test]
fn what_is_inside_a_text_given_its_own_colour_stops_following_too() {
    let t = Slot::default();
    let mut ui = page(row().child(text("a").slot(&t)));
    ui.append(t.get().unwrap(), div().child(text("b")));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([HOVER]));
    ui.set_text_color(t.get().unwrap(), OTHER);
    ui.prepare();
    assert_eq!(inks(&ui), packed([OTHER, INK]));
}

#[test]
fn a_text_given_the_colour_it_inherits_makes_it_its_own() {
    let (parent, t) = (Slot::default(), Slot::default());
    let mut ui = page(div().w(100.).h(50.).slot(&parent).child(text("a").slot(&t)));
    ui.set_text_color(t.get().unwrap(), INK);
    ui.set_hover(parent.get().unwrap(), |h| h.text_color = Some(HOVER));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([INK]));
}

#[test]
fn an_icon_given_the_colour_it_inherits_makes_it_its_own() {
    let (parent, i) = (Slot::default(), Slot::default());
    let mut ui = page(div());
    let glyph = ui.add_icon(Icon::from_svg(ICON).expect("an icon"));
    let el = div().w(100.).h(50.).slot(&parent).child(icon(glyph).w(16.).h(16.).slot(&i));
    let root = ui.root();
    ui.clear_children(root);
    ui.append(root, el);
    let own = ui.nodes[ui.resolve(i.get().unwrap()).unwrap() as usize].ts.color;
    ui.set_text_color(i.get().unwrap(), own);
    ui.set_hover(parent.get().unwrap(), |h| h.text_color = Some(HOVER));
    point_at(&mut ui, 10., 10.);
    assert_eq!(inks(&ui), packed([own]));
}
