//! Selecting page text on the headless `FakeText` backend: at size 10 every
//! character is 5 logical pixels wide, and the tests set the line height to 20.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::geom::Point;
use crate::scene::{Instance, KIND_GLYPH};
use crate::text::FakeText;
use crate::text_input::{SELECTION, SELECTION_OPACITY};
use crate::*;

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), 1., root);
    ui.prepare();
    ui
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn line(s: &str) -> El {
    text(s).text_size(10.).line_height(20.)
}

fn drag(ui: &mut Ui, from: Point, to: Point) {
    ui.dispatch(Event::MouseDown { pos: from });
    ui.prepare();
    ui.dispatch(Event::MouseMove { pos: to });
    ui.prepare();
    ui.dispatch(Event::MouseUp { pos: to });
    ui.prepare();
}

fn fills(ui: &Ui) -> Vec<[f32; 4]> {
    let fill = rgb(SELECTION).opacity(SELECTION_OPACITY).pack_premul();
    let mut out = Vec::new();
    for l in 0..ui.layer_slots() as u32 {
        out.extend(ui.layer_instances(l).0.iter().filter(|i| i.color == fill && i.kind != KIND_GLYPH).map(|i| i.rect));
    }
    out
}

/// Records what is copied.
#[derive(Clone, Default)]
struct Board(Rc<RefCell<Option<String>>>);

impl Clipboard for Board {
    fn read(&mut self) -> Option<String> {
        self.0.borrow().clone()
    }
    fn write(&mut self, text: &str) {
        *self.0.borrow_mut() = Some(text.into());
    }
}

/// "hello world" at y 0, "second" at 20 and "third" at 40.
fn three() -> El {
    div().w(200.).flex_col().selectable().child(line("hello world")).child(line("second")).child(line("third"))
}

#[test]
fn a_drag_in_one_text_selects_its_characters_and_fills_behind_them() {
    let mut ui = ui(three());
    drag(&mut ui, at(10., 10.), at(25., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("llo"));
    assert_eq!(fills(&ui), [[10., 0., 15., 20.]]);
}

#[test]
fn a_drag_backwards_selects_the_same_text() {
    let mut ui = ui(three());
    drag(&mut ui, at(25., 10.), at(10., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("llo"));
}

#[test]
fn a_drag_over_texts_joins_them_with_newlines_in_both_directions() {
    for (from, to) in [(at(30., 10.), at(15., 50.)), (at(15., 50.), at(30., 10.))] {
        let mut ui = ui(three());
        drag(&mut ui, from, to);
        assert_eq!(ui.selected_text().as_deref(), Some("world\nsecond\nthi"));
        assert_eq!(fills(&ui).len(), 3);
    }
}

#[test]
fn texts_side_by_side_are_joined_with_a_tab() {
    let cells = |a, b| div().flex().child(line(a).w(50.)).child(line(b).w(50.));
    let mut ui = ui(div().w(200.).selectable().child(cells("a", "b")).child(cells("c", "d")));
    drag(&mut ui, at(0., 10.), at(90., 30.));
    assert_eq!(ui.selected_text().as_deref(), Some("a\tb\nc\td"));
}

#[test]
fn text_outside_a_region_is_not_selected() {
    let mut ui = ui(div().w(200.).child(line("plain")));
    drag(&mut ui, at(0., 10.), at(20., 10.));
    assert_eq!(ui.selected_text(), None);
    assert!(fills(&ui).is_empty());
}

#[test]
fn a_press_that_does_not_move_leaves_nothing_selected() {
    let mut ui = ui(three());
    drag(&mut ui, at(10., 10.), at(25., 10.));
    drag(&mut ui, at(60., 30.), at(60., 30.));
    assert_eq!(ui.selected_text(), None);
    assert!(fills(&ui).is_empty());
}

#[test]
fn a_double_press_selects_a_word_and_a_triple_press_the_paragraph() {
    let mut ui = ui(three());
    let pos = at(35., 10.);
    for _ in 0..2 {
        ui.dispatch(Event::MouseDown { pos });
        ui.dispatch(Event::MouseUp { pos });
    }
    assert_eq!(ui.selected_text().as_deref(), Some("world"));
    ui.dispatch(Event::MouseDown { pos });
    ui.dispatch(Event::MouseUp { pos });
    assert_eq!(ui.selected_text().as_deref(), Some("hello world"));
}

#[test]
fn a_wrapped_text_is_filled_line_by_line_and_copied_whole() {
    let mut ui = ui(div().w(32.).selectable().child(line("hello world")));
    drag(&mut ui, at(5., 10.), at(100., 30.));
    assert_eq!(ui.selected_text().as_deref(), Some("ello world"));
    assert_eq!(fills(&ui), [[5., 0., 20., 20.], [0., 20., 25., 20.]]);
}

#[test]
fn the_last_letter_of_a_line_broken_inside_a_word_can_be_selected() {
    let mut ui = ui(div().w(20.).selectable().child(line("abcdefgh")));
    drag(&mut ui, at(0., 10.), at(30., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("abcd"));
}

#[test]
fn a_centred_text_is_selected_where_it_is_drawn() {
    let mut ui = ui(div().w(100.).selectable().child(line("abcd").text_center()));
    drag(&mut ui, at(45., 10.), at(55., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("bc"));
    assert_eq!(fills(&ui), [[45., 0., 10., 20.]]);
}

#[test]
fn text_in_a_hidden_page_is_not_copied() {
    let page = crate::Slot::default();
    let root = div().w(200.).child(div().slot(&page).child(div().selectable().child(line("secret"))));
    let mut ui = ui(root);
    drag(&mut ui, at(0., 10.), at(100., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("secret"));
    ui.set_style(page.get().unwrap(), |s| s.display = crate::style::Display::None);
    ui.prepare();
    assert_eq!(ui.selected_text(), None);
    assert!(!ui.takes_edit(&EditCommand::Copy) && !ui.takes_edit(&EditCommand::SelectAll));
    assert!(!ui.edit(EditCommand::SelectAll));
}

#[test]
fn accents_and_emoji_are_never_cut() {
    let source = "Grüßen 🙂 été";
    let mut ui = ui(div().w(200.).selectable().child(line(source)));
    for a in 0..14 {
        for b in 0..14 {
            drag(&mut ui, at(a as f32 * 5., 10.), at(b as f32 * 5., 10.));
            if let Some(s) = ui.selected_text() {
                assert!(source.contains(&s), "{s:?}");
            }
        }
    }
    drag(&mut ui, at(0., 10.), at(30., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("Grüßen"));
}

#[test]
fn a_rich_text_fills_over_the_span_background_and_under_the_glyphs() {
    let rich = rich_text([span("ab"), span("cd").bg(rgb(0xff0000))]).text_size(10.).line_height(20.);
    let mut ui = ui(div().w(200.).selectable().child(rich));
    drag(&mut ui, at(0., 10.), at(20., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("abcd"));
    let fill = rgb(SELECTION).opacity(SELECTION_OPACITY).pack_premul();
    let all: Vec<Instance> =
        (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0.to_vec()).filter(|i| i.color != 0).collect();
    let place = |f: &dyn Fn(&Instance) -> bool| all.iter().position(f).unwrap();
    let selected = place(&|i| i.color == fill);
    assert!(place(&|i| i.color == rgb(0xff0000).pack_premul()) < selected);
    assert!(selected < place(&|i| i.kind == KIND_GLYPH));
}

#[test]
fn copy_takes_the_page_text_and_leaves_the_clipboard_alone_without_one() {
    let board = Board::default();
    let mut ui = ui(three());
    ui.set_clipboard(Box::new(board.clone()));
    assert!(!ui.takes_edit(&EditCommand::Copy));
    ui.edit(EditCommand::Copy);
    assert_eq!(*board.0.borrow(), None);
    drag(&mut ui, at(10., 10.), at(25., 10.));
    assert!(ui.takes_edit(&EditCommand::Copy) && !ui.takes_edit(&EditCommand::Paste));
    ui.edit(EditCommand::Copy);
    assert_eq!(board.0.borrow().as_deref(), Some("llo"));
    assert_eq!(ui.selected_text().as_deref(), Some("llo"));
}

#[test]
fn an_open_menu_has_the_copy_key_and_not_the_text_selected_behind_it() {
    let mut ui = ui(three());
    drag(&mut ui, at(10., 10.), at(25., 10.));
    let tip = ui.open_overlay(div().w(20.).h(20.), Overlay::default());
    assert!(ui.takes_edit(&EditCommand::Copy), "a tooltip takes no keys");
    let menu = ui.open_overlay(div().w(20.).h(20.), Overlay { modal: true, ..Default::default() });
    assert!(!ui.takes_edit(&EditCommand::Copy) && !ui.takes_edit(&EditCommand::SelectAll));
    ui.close_overlay(menu);
    ui.close_overlay(tip);
    assert!(ui.takes_edit(&EditCommand::Copy) && ui.takes_edit(&EditCommand::SelectAll));
}

#[test]
fn select_all_takes_the_whole_region_that_has_a_selection() {
    let mut ui = ui(three());
    assert!(!ui.edit(EditCommand::SelectAll));
    drag(&mut ui, at(10., 10.), at(25., 10.));
    assert!(ui.edit(EditCommand::SelectAll));
    assert_eq!(ui.selected_text().as_deref(), Some("hello world\nsecond\nthird"));
}

#[test]
fn a_focused_input_copies_its_own_selection_first_and_the_page_text_without_one() {
    let board = Board::default();
    let input = Slot::default();
    let root = div()
        .flex_col()
        .child(div().w(200.).selectable().child(line("page text")))
        .child(text_input("typed").w(100.).h(20.).slot(&input));
    let mut ui = ui(root);
    ui.set_clipboard(Box::new(board.clone()));
    drag(&mut ui, at(0., 10.), at(20., 10.));
    ui.focus(input.get().unwrap());
    ui.edit(EditCommand::Copy);
    assert_eq!(board.0.borrow().as_deref(), Some("page"));
    ui.edit(EditCommand::SelectAll);
    ui.edit(EditCommand::Copy);
    assert_eq!(board.0.borrow().as_deref(), Some("typed"));
    // A press in the input drops the selection of the page.
    ui.dispatch(Event::MouseDown { pos: at(10., 30.) });
    assert_eq!(ui.selected_text(), None);
}

#[test]
fn a_button_in_a_region_keeps_its_click_the_selection_and_its_label_out_of_the_copy() {
    let clicks = Rc::new(Cell::new(0));
    let counter = clicks.clone();
    let button = div().h(20.).child(line("Copy")).on_click(move |_, _| counter.set(counter.get() + 1));
    let root = div().w(200.).flex_col().selectable().child(line("one")).child(button).child(line("two"));
    let mut ui = ui(root);
    drag(&mut ui, at(0., 10.), at(100., 50.));
    assert_eq!(ui.selected_text().as_deref(), Some("one\ntwo"));
    drag(&mut ui, at(5., 30.), at(5., 30.));
    assert_eq!(clicks.get(), 1);
    assert_eq!(ui.selected_text().as_deref(), Some("one\ntwo"));
}

#[test]
fn an_unselectable_node_is_left_out_and_starts_no_selection() {
    let root = div().w(200.).flex_col().selectable();
    let mut ui = ui(root.child(line("one")).child(div().unselectable().child(line("label"))).child(line("two")));
    drag(&mut ui, at(0., 30.), at(20., 50.));
    assert_eq!(ui.selected_text(), None);
    drag(&mut ui, at(0., 10.), at(100., 50.));
    assert_eq!(ui.selected_text().as_deref(), Some("one\ntwo"));
}

#[test]
fn a_drag_that_selects_does_not_click_a_link_or_the_card_around_it() {
    let clicks = Rc::new(Cell::new(0));
    let (card, link) = (clicks.clone(), clicks.clone());
    let rich = rich_text([span("linked").link()]).text_size(10.).line_height(20.);
    let rich = rich.on_span_click(move |_, _, _| link.set(link.get() + 1));
    let root = div().on_click(move |_, _| card.set(card.get() + 100)).child(div().w(200.).selectable().child(rich));
    let mut ui = ui(root);
    drag(&mut ui, at(0., 10.), at(20., 10.));
    assert_eq!(ui.selected_text().as_deref(), Some("link"));
    assert_eq!(clicks.get(), 0);
    drag(&mut ui, at(5., 10.), at(5., 10.));
    assert_eq!(clicks.get(), 1);
}

#[test]
fn a_selection_stays_while_its_text_grows() {
    let mut ui = ui(three());
    drag(&mut ui, at(0., 30.), at(30., 30.));
    let node = ui.children(ui.root())[1];
    ui.set_text(node, "second line, longer");
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("second"));
    ui.set_text(node, "sé");
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("sé"));
    ui.set_text(node, "");
    ui.prepare();
    assert_eq!(ui.selected_text(), None);
}

#[test]
fn a_text_added_between_the_ends_is_selected_and_one_removed_is_not() {
    let mut ui = ui(three());
    drag(&mut ui, at(0., 10.), at(100., 50.));
    let root = ui.root();
    let added = ui.insert(root, 1, line("new")).unwrap();
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("hello world\nnew\nsecond\nthird"));
    ui.remove(added);
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("hello world\nsecond\nthird"));
    assert_eq!(fills(&ui).len(), 3);
}

#[test]
fn removing_a_text_with_an_end_drops_the_selection() {
    let mut ui = ui(three());
    drag(&mut ui, at(0., 10.), at(100., 50.));
    let last = ui.children(ui.root())[2];
    ui.remove(last);
    ui.prepare();
    assert_eq!(ui.selected_text(), None);
    assert!(fills(&ui).is_empty());
}

#[test]
fn the_cursor_is_a_beam_over_selectable_text_only() {
    let root = div()
        .flex_col()
        .child(div().w(200.).selectable().child(line("text")).child(div().h(20.)))
        .child(line("plain").w(200.));
    let mut ui = ui(root);
    for (y, cursor) in [(10., Cursor::Text), (30., Cursor::Default), (50., Cursor::Default)] {
        ui.dispatch(Event::MouseMove { pos: at(5., y) });
        assert_eq!(ui.cursor(), cursor, "y {y}");
    }
}

#[test]
fn a_drag_past_the_edge_scrolls_and_selects_until_the_end() {
    let rows = (0..40).map(|i| line(&format!("row {i}")));
    let scroller = Slot::default();
    let page = div().w(200.).h(100.).overflow_y_scroll().slot(&scroller);
    let mut ui = ui(page.child(div().w(200.).flex_col().selectable().children(rows)));
    let start = Instant::now();
    ui.advance_to(start);
    ui.dispatch(Event::MouseDown { pos: at(0., 10.) });
    ui.dispatch(Event::MouseMove { pos: at(150., 130.) });
    for i in 1..400 {
        ui.advance_to(start + Duration::from_millis(16 * i));
        ui.prepare();
    }
    let id = scroller.get().unwrap();
    assert_eq!(ui.scroll_y(id), ui.max_scroll(id));
    assert!(!ui.wants_frame(), "a drag at the end of the box asks for no more frames");
    let text = ui.selected_text().unwrap();
    assert!(text.starts_with("row 0\nrow 1\n") && text.ends_with("\nrow 39"), "{text}");
}

#[test]
fn a_drag_that_keeps_its_lines_only_patches() {
    let mut ui = ui(three());
    ui.dispatch(Event::MouseDown { pos: at(0., 10.) });
    for x in [10., 20.] {
        ui.dispatch(Event::MouseMove { pos: at(x, 10.) });
        ui.prepare();
    }
    ui.dispatch(Event::MouseMove { pos: at(40., 10.) });
    ui.prepare();
    let stats = ui.stats();
    assert_eq!((stats.layers_encoded, stats.nodes_laid_out, stats.patches), (0, 0, 1));
}

#[test]
fn a_shift_held_changes_nothing_of_a_selection_by_the_mouse() {
    let select = |shift: bool| {
        let mut ui = ui(three());
        ui.set_modifiers(KeyModifiers { shift, ..Default::default() });
        drag(&mut ui, at(12., 10.), at(16., 30.));
        let dragged = (ui.selected_text(), fills(&ui));
        ui.dispatch(Event::MouseDown { pos: at(2., 50.) });
        ui.dispatch(Event::MouseUp { pos: at(2., 50.) });
        ui.prepare();
        (dragged, ui.selected_text(), fills(&ui))
    };
    let plain = select(false);
    assert!(plain.0.0.is_some());
    assert_eq!(select(true), plain);
}

#[test]
fn a_press_in_a_turned_region_lands_in_the_row_drawn_there() {
    for degrees in [0., 5., 30., 90., 180., -45.] {
        for scale in [1., 1.5] {
            let names = ["row 0", "row 1", "row 2", "row 3", "row 4"];
            let rows = names.map(|name| line(name).w(200.));
            let page = div()
                .size_full()
                .child(div().absolute().left(100.).top(150.).selectable().rotate(degrees).scale(scale).children(rows));
            let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., page);
            ui.prepare();
            // The centre of the region, which it turns about.
            let c = at(200., 200.);
            let window = |x: f32, k: usize| {
                let (x, y) = (x * scale, (k as f32 * 20. + 10. - 50.) * scale);
                let (sin, cos) = f32::to_radians(degrees).sin_cos();
                at(c.x + x * cos - y * sin, c.y + x * sin + y * cos)
            };
            for (k, name) in names.iter().enumerate() {
                // From before the first letter to anywhere past the last one.
                for end in [-60., 0., 96.] {
                    drag(&mut ui, window(-99., k), window(end, k));
                    let got = ui.selected_text();
                    assert_eq!(got.as_deref(), Some(*name), "{degrees} degrees, scale {scale}, row {k}, to {end}");
                    // Past the time of a double click.
                    ui.advance_to(ui.now + Duration::from_secs(1));
                }
            }
        }
    }
}

#[test]
fn a_drag_past_the_edge_of_a_turned_box_scrolls_it_along_its_own_side() {
    let rows = (0..40).map(|i| line(&format!("row {i}")));
    let scroller = Slot::default();
    let page = div().absolute().top(50.).w(200.).h(100.).rotate(90.).overflow_y_scroll().slot(&scroller);
    let mut ui = ui(div().size_full().child(page.child(div().w(200.).flex_col().selectable().children(rows))));
    let start = ui.now;
    // The top of the box is on the right now, and its bottom at 50 from the left.
    ui.dispatch(Event::MouseDown { pos: at(140., 1.) });
    ui.dispatch(Event::MouseMove { pos: at(20., 150.) });
    for i in 1..400 {
        ui.advance_to(start + Duration::from_millis(16 * i));
        ui.prepare();
    }
    let id = scroller.get().unwrap();
    assert_eq!(ui.scroll_y(id), ui.max_scroll(id));
    let text = ui.selected_text().unwrap();
    assert!(text.starts_with("row 0\nrow 1\n") && text.ends_with("\nrow 39"), "{text}");
}

#[test]
fn a_turned_label_does_not_take_the_selection_from_the_upright_row_beside_it() {
    // The label is drawn from 20 to 40 across and from 20 to 80 down.
    let label = line("label").absolute().left(0.).top(40.).w(60.).rotate(90.);
    let row = line("row five").absolute().left(150.).top(5.);
    let page = div().size_full().child(div().size_full().selectable().child(label).child(row));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 200.), 1., page);
    ui.prepare();
    drag(&mut ui, at(30., 15.), at(340., 15.));
    assert_eq!(ui.selected_text().as_deref(), Some("row five"));
}

#[test]
fn a_press_on_a_row_of_a_turned_box_in_an_upright_region_lands_in_that_row() {
    let names = ["row 0", "row 1", "row 2", "row 3", "row 4"];
    let rows = div().absolute().left(100.).top(150.).rotate(30.).children(names.map(|name| line(name).w(200.)));
    let page = div().size_full().child(div().size_full().selectable().child(rows));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., page);
    ui.prepare();
    let (sin, cos) = f32::to_radians(30.).sin_cos();
    let window = |x: f32, k: usize| {
        let y = k as f32 * 20. - 40.;
        at(200. + x * cos - y * sin, 200. + x * sin + y * cos)
    };
    for (k, name) in names.iter().enumerate() {
        drag(&mut ui, window(-99., k), window(90., k));
        assert_eq!(ui.selected_text().as_deref(), Some(*name));
        ui.advance_to(ui.now + Duration::from_secs(1));
    }
}

#[test]
fn the_rows_of_a_turned_box_are_told_apart_beside_their_texts_too() {
    const ROWS: usize = 5;
    for degrees in [0., 15., 30., 45., 90., 135., 200., 300., -30.] {
        for gap in [0., 8.] {
            let rows = (0..ROWS).map(|k| line(&format!("row {k}")).w(200.));
            let rows = div().absolute().left(200.).top(230.).flex_col().gap(gap).rotate(degrees).children(rows);
            let page = div().size_full().child(div().size_full().selectable().child(rows));
            let mut ui = Ui::new(Box::new(FakeText::default()), size(600., 600.), 1., page);
            ui.prepare();
            let height = ROWS as f32 * 20. + (ROWS - 1) as f32 * gap;
            let (sin, cos) = f32::to_radians(degrees).sin_cos();
            let window = |x: f32, y: f32| {
                let (x, y) = (x - 100., y - height / 2.);
                at(300. + x * cos - y * sin, 230. + height / 2. + x * sin + y * cos)
            };
            for k in 0..ROWS {
                let top = k as f32 * (20. + gap);
                // On the row, and in the half of each gap that is nearer to it.
                for y in [top + 10., top + 0.1 - gap * 0.4, top + 19.9 + gap * 0.4] {
                    for (from, to) in [(-20., 220.), (2., 198.)] {
                        drag(&mut ui, window(from, y), window(to, y));
                        let want = format!("row {k}");
                        assert_eq!(
                            ui.selected_text(),
                            Some(want),
                            "{degrees} degrees, gap {gap}, {from} to {to} at {y}"
                        );
                        ui.advance_to(ui.now + Duration::from_secs(1));
                    }
                }
            }
        }
    }
}

#[test]
fn the_empty_corner_of_the_box_around_a_turned_label_is_not_the_label() {
    // The label is drawn 24 away from the pointer, and the row 1 below it.
    let label = line("label").absolute().left(70.).top(90.).w(60.).rotate(45.);
    let row = line("row five").absolute().left(110.).top(77.);
    let page = div().size_full().child(div().size_full().selectable().child(label).child(row));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 200.), 1., page);
    ui.prepare();
    drag(&mut ui, at(112., 76.), at(124., 76.));
    assert_eq!(ui.selected_text().as_deref(), Some("row"));
}

#[test]
fn a_text_that_is_not_drawn_takes_no_press_and_stops_no_drag() {
    for scale in [0., -1., f32::NAN] {
        let gone = line("gone").absolute().left(0.).top(0.).w(60.).scale(scale);
        let row = line("row").absolute().left(0.).top(30.);
        let page = div().size_full().child(div().size_full().selectable().child(gone).child(row));
        let mut ui = ui(page);
        drag(&mut ui, at(0., 10.), at(60., 10.));
        assert_eq!(ui.selected_text().as_deref(), Some("row"), "scale {scale}");
    }
}

#[test]
fn on_an_upright_page_a_press_lands_in_the_text_nearest_up_and_down_and_then_sideways() {
    let mut rng = crate::tests::Rng(7);
    let mut some = |n: usize| (rng.next() as usize % n) as f32;
    for page in 0..60 {
        let slots: Vec<Slot> = (0..8).map(|_| Slot::default()).collect();
        let texts = slots.iter().enumerate().map(|(k, slot)| {
            let el = line(&format!("word{k}")).absolute().left(some(300)).top(some(300)).w(20. + some(60));
            el.scale([1., 2., 0.5][some(3) as usize]).slot(slot)
        });
        let region = div().size_full().selectable().children(texts.collect::<Vec<_>>());
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., div().size_full().child(region));
        ui.prepare();
        for _ in 0..20 {
            let pos = at(some(400) + 0.375, some(400) + 0.375);
            let far = |slot: &Slot| {
                let b = ui.drawn_bounds(slot.get().unwrap()).unwrap();
                let past = |v: f32, from: f32, to: f32| (from - v).max(v - to).max(0.);
                (past(pos.y, b.y, b.bottom()), past(pos.x, b.x, b.right()))
            };
            let mut want = 0;
            for k in 1..slots.len() {
                if far(&slots[k]) < far(&slots[want]) {
                    want = k;
                }
            }
            // The second press selects the word.
            for _ in 0..2 {
                ui.dispatch(Event::MouseDown { pos });
                ui.dispatch(Event::MouseUp { pos });
            }
            assert_eq!(ui.selected_text(), Some(format!("word{want}")), "page {page}, at {pos:?}");
            ui.advance_to(ui.now + Duration::from_secs(1));
        }
    }
}

#[test]
fn a_selection_over_a_text_cut_in_its_middle_holds_what_is_left_out_too() {
    // "abc…hij": the ellipsis is from 15 to 20.
    let mut u = ui(div().w(35.).selectable().child(line("abcdefghij").truncate_middle()));
    drag(&mut u, at(10., 10.), at(25., 10.));
    assert_eq!(u.selected_text().as_deref(), Some("cdefgh"));
    assert_eq!(fills(&u), [[10., 0., 15., 20.]]);
}

#[test]
fn a_selection_over_a_text_cut_at_its_start_holds_what_is_left_out_too() {
    // "…efghij": the ellipsis is from 0 to 5.
    let mut u = ui(div().w(35.).selectable().child(line("abcdefghij").truncate_start()));
    drag(&mut u, at(0., 10.), at(15., 10.));
    assert_eq!(u.selected_text().as_deref(), Some("abcdef"));
}

#[test]
fn the_nearest_selection_color_fills_the_selected_text_of_a_page_and_of_an_input() {
    let (red, green) = (rgb(0xff0000).opacity(0.5), rgb(0x00ff00).opacity(0.25));
    let slot = Slot::default();
    let mut ui = ui(div()
        .w(200.)
        .selection_color(red)
        .child(div().selectable().child(line("one")).child(line("two").selection_color(green)))
        .child(text_input("typed").text_size(10.).line_height(20.).slot(&slot)));
    drag(&mut ui, at(0., 10.), at(15., 30.));
    let drawn = |ui: &Ui, c: Color| {
        let all = (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0.to_vec());
        all.filter(|i| i.kind != KIND_GLYPH && i.color == c.pack_premul()).count()
    };
    assert_eq!((drawn(&ui, red), drawn(&ui, green), fills(&ui).len()), (1, 1, 0));
    let input = slot.get().unwrap();
    ui.clear_text_selection();
    ui.focus(input);
    ui.set_input_selection(input, 0..3);
    ui.prepare();
    assert_eq!((drawn(&ui, red), drawn(&ui, green), fills(&ui).len()), (1, 0, 0));
}
