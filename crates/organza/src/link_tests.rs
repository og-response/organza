//! Clickable spans on the headless `FakeText` backend: at size 10 every
//! character is 5 logical pixels wide, and the tests set the line height to 20.

use std::cell::RefCell;
use std::rc::Rc;

use crate::geom::Point;
use crate::text::FakeText;
use crate::*;

type Calls = Rc<RefCell<Vec<usize>>>;

fn ui_at(scale: f32, root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), scale, root);
    ui.prepare();
    ui
}

fn ui(root: El) -> Ui {
    ui_at(1., root)
}

fn calls() -> Calls {
    Calls::default()
}

fn recording(calls: &Calls) -> impl FnMut(&mut Ui, NodeId, usize) + 'static {
    let calls = calls.clone();
    move |_, _, span| calls.borrow_mut().push(span)
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn press(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseDown { pos });
    ui.prepare();
}

fn release(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

fn click(ui: &mut Ui, x: f32, y: f32) {
    press(ui, at(x, y));
    release(ui, at(x, y));
}

fn moved(ui: &mut Ui, x: f32, y: f32) {
    ui.dispatch(Event::MouseMove { pos: at(x, y) });
    ui.prepare();
}

/// "go link and more": the links are `link` at 15..35 and `more` at 60..80, spans 1 and 3.
fn sentence() -> El {
    rich_text([span("go "), span("link").link(), span(" and "), span("more").link()]).text_size(10.).line_height(20.)
}

#[test]
fn a_click_on_a_link_calls_the_handler_once_with_the_index_of_the_span() {
    let seen = calls();
    let mut ui = ui(div().w(200.).child(sentence().on_span_click(recording(&seen))));
    click(&mut ui, 20., 10.);
    assert_eq!(*seen.borrow(), [1]);
    click(&mut ui, 65., 10.);
    assert_eq!(*seen.borrow(), [1, 3]);
}

#[test]
fn a_link_has_the_area_of_its_glyphs_over_the_full_height_of_the_line() {
    let seen = calls();
    let mut ui = ui(div().w(200.).child(sentence().on_span_click(recording(&seen))));
    click(&mut ui, 15.5, 0.5);
    click(&mut ui, 34.5, 19.5);
    assert_eq!(*seen.borrow(), [1, 1]);
}

#[test]
fn a_click_off_a_link_calls_nothing() {
    let seen = calls();
    let mut ui = ui(div().w(200.).child(sentence().on_span_click(recording(&seen))));
    click(&mut ui, 5., 10.);
    click(&mut ui, 40., 10.);
    click(&mut ui, 14.5, 10.);
    click(&mut ui, 35.5, 10.);
    click(&mut ui, 90., 10.);
    click(&mut ui, 20., 25.);
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_press_on_one_link_released_on_another_span_or_outside_calls_nothing() {
    let seen = calls();
    let mut ui = ui(div().w(200.).child(sentence().on_span_click(recording(&seen))));
    press(&mut ui, at(20., 10.));
    release(&mut ui, at(65., 10.));
    press(&mut ui, at(20., 10.));
    release(&mut ui, at(5., 10.));
    press(&mut ui, at(20., 10.));
    release(&mut ui, at(150., 100.));
    press(&mut ui, at(5., 10.));
    release(&mut ui, at(20., 10.));
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_press_and_release_on_the_same_link_at_different_points_calls_it() {
    let seen = calls();
    let mut ui = ui(div().w(200.).child(sentence().on_span_click(recording(&seen))));
    press(&mut ui, at(16., 2.));
    release(&mut ui, at(30., 18.));
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn a_link_on_a_wrapped_text_is_clickable_on_each_line() {
    let seen = calls();
    let text = rich_text([span("aa bb cc dd").link()]).text_size(10.).line_height(20.).on_span_click(recording(&seen));
    let mut ui = ui(div().w(40.).child(text));
    click(&mut ui, 5., 5.);
    click(&mut ui, 5., 25.);
    assert_eq!(*seen.borrow(), [0, 0]);
    click(&mut ui, 30., 25.);
    assert_eq!(seen.borrow().len(), 2);
}

#[test]
fn a_span_that_starts_on_the_second_line_is_clickable_there_only() {
    let seen = calls();
    let text = rich_text([span("aa bb "), span("cc dd").link()])
        .text_size(10.)
        .line_height(20.)
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(40.).child(text));
    click(&mut ui, 5., 5.);
    click(&mut ui, 25., 5.);
    assert!(seen.borrow().is_empty());
    click(&mut ui, 5., 25.);
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn centred_and_right_aligned_links_follow_their_line() {
    for (aligned, link_x) in [(true, 47.), (false, 97.)] {
        let seen = calls();
        let text =
            rich_text([span("ab").link()]).text_size(10.).line_height(20.).w(100.).on_span_click(recording(&seen));
        let text = if aligned { text.text_center() } else { text.text_right() };
        let mut ui = ui(div().w(200.).child(text));
        click(&mut ui, 5., 10.);
        assert!(seen.borrow().is_empty());
        click(&mut ui, link_x, 10.);
        assert_eq!(*seen.borrow(), [0]);
    }
}

#[test]
fn the_part_a_line_clamp_cuts_and_the_ellipsis_are_not_links() {
    let seen = calls();
    let text = rich_text([span("aa bb cc dd ee").link()])
        .text_size(10.)
        .line_height(20.)
        .line_clamp(1)
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(40.).child(text));
    click(&mut ui, 34., 10.);
    assert_eq!(*seen.borrow(), [0]);
    click(&mut ui, 36., 10.);
    click(&mut ui, 39., 10.);
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_link_that_is_cut_away_entirely_is_not_clickable() {
    let seen = calls();
    let text = rich_text([span("aa bb cc dd "), span("ee").link()])
        .text_size(10.)
        .line_height(20.)
        .truncate()
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(40.).child(text));
    for x in [2., 20., 34., 38.] {
        click(&mut ui, x, 10.);
    }
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_scaled_text_is_hit_where_it_is_drawn() {
    let seen = calls();
    let text = rich_text([span("ab"), span("cd").link()])
        .text_size(10.)
        .line_height(20.)
        .w(40.)
        .scale(2.)
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(200.).child(text));
    click(&mut ui, 10., 25.);
    assert_eq!(*seen.borrow(), [1]);
    click(&mut ui, 30., 10.);
    click(&mut ui, 25., 10.);
    assert_eq!(seen.borrow().len(), 1);
    click(&mut ui, -5., 10.);
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_scrolled_text_is_hit_where_it_is_drawn() {
    let seen = calls();
    let list = Slot::default();
    let text =
        rich_text([span("go "), span("link").link()]).text_size(10.).line_height(20.).on_span_click(recording(&seen));
    let root =
        div().w(200.).child(div().w(100.).h(40.).overflow_y_scroll().slot(&list).child(div().h(60.)).child(text));
    let mut ui = ui(root);
    ui.scroll_to(list.get().unwrap(), 40.);
    ui.prepare();
    click(&mut ui, 20., 30.);
    assert_eq!(*seen.borrow(), [1]);
    click(&mut ui, 20., 10.);
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn the_part_of_a_link_outside_a_clip_is_not_clickable() {
    let seen = calls();
    let text = rich_text([span("link").link()]).text_size(10.).line_height(20.).on_span_click(recording(&seen));
    let mut ui = ui(div().w(200.).child(div().w(100.).h(10.).overflow_hidden().child(text)));
    click(&mut ui, 10., 15.);
    assert!(seen.borrow().is_empty());
    click(&mut ui, 10., 5.);
    assert_eq!(*seen.borrow(), [0]);
}

#[test]
fn links_work_at_window_scale_two() {
    let seen = calls();
    let text = rich_text([span("aa bb "), span("cc dd").link()])
        .text_size(10.)
        .line_height(20.)
        .on_span_click(recording(&seen));
    let mut ui = ui_at(2., div().w(40.).child(text));
    click(&mut ui, 5., 25.);
    click(&mut ui, 5., 5.);
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn the_cursor_is_a_pointer_over_a_link_and_the_texts_own_elsewhere() {
    let text = sentence().cursor(Cursor::Text).on_span_click(|_, _, _| {});
    let mut ui = ui(div().w(200.).child(text));
    moved(&mut ui, 20., 10.);
    assert_eq!(ui.cursor(), Cursor::Pointer);
    moved(&mut ui, 25., 10.);
    assert_eq!(ui.cursor(), Cursor::Pointer);
    moved(&mut ui, 5., 10.);
    assert_eq!(ui.cursor(), Cursor::Text);
    moved(&mut ui, 65., 10.);
    assert_eq!(ui.cursor(), Cursor::Pointer);
    moved(&mut ui, 90., 10.);
    assert_eq!(ui.cursor(), Cursor::Text);
}

#[test]
fn a_text_without_a_handler_keeps_its_cursor_over_a_link() {
    let mut ui = ui(div().w(200.).child(sentence()));
    moved(&mut ui, 20., 10.);
    assert_eq!(ui.cursor(), Cursor::Default);
}

#[test]
fn a_click_on_a_link_replaces_the_click_of_the_text_and_its_ancestors() {
    let (spans, texts, boxes) = (calls(), Rc::new(RefCell::new(0)), Rc::new(RefCell::new(0)));
    let (t, b) = (texts.clone(), boxes.clone());
    let text = sentence().w(100.).on_span_click(recording(&spans)).on_click(move |_, _| *t.borrow_mut() += 1);
    let mut ui = ui(div().w(200.).on_click(move |_, _| *b.borrow_mut() += 1).child(text));
    click(&mut ui, 20., 10.);
    assert_eq!((spans.borrow().len(), *texts.borrow(), *boxes.borrow()), (1, 0, 0));
    click(&mut ui, 5., 10.);
    assert_eq!((spans.borrow().len(), *texts.borrow(), *boxes.borrow()), (1, 1, 0));
    click(&mut ui, 150., 10.);
    assert_eq!((spans.borrow().len(), *texts.borrow(), *boxes.borrow()), (1, 1, 1));
}

#[test]
fn a_text_with_links_and_no_handler_clicks_as_before() {
    let clicks = Rc::new(RefCell::new(0));
    let c = clicks.clone();
    let mut ui = ui(div().w(200.).child(sentence().on_click(move |_, _| *c.borrow_mut() += 1)));
    click(&mut ui, 20., 10.);
    assert_eq!(*clicks.borrow(), 1);
}

#[test]
fn set_rich_text_between_press_and_release_does_not_panic_and_cancels_the_click_when_the_spans_changed() {
    let seen = calls();
    let slot = Slot::default();
    let mut ui = ui(div().w(200.).child(sentence().slot(&slot).on_span_click(recording(&seen))));
    let id = slot.get().unwrap();
    press(&mut ui, at(20., 10.));
    ui.set_rich_text(id, [span("go "), span("link").link()]);
    release(&mut ui, at(20., 10.));
    assert!(seen.borrow().is_empty());
    press(&mut ui, at(20., 10.));
    ui.set_rich_text(id, [span("go "), span("link").link().bg(rgb(0xff0000))]);
    release(&mut ui, at(20., 10.));
    assert!(seen.borrow().is_empty());
    click(&mut ui, 20., 10.);
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn the_same_spans_set_again_between_press_and_release_keep_the_click() {
    let seen = calls();
    let slot = Slot::default();
    let mut ui = ui(div().w(200.).child(sentence().slot(&slot).on_span_click(recording(&seen))));
    let id = slot.get().unwrap();
    press(&mut ui, at(20., 10.));
    ui.set_rich_text(id, [span("go "), span("link").link(), span(" and "), span("more").link()]);
    release(&mut ui, at(20., 10.));
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn set_rich_text_and_set_text_while_hovered_do_not_panic() {
    let slot = Slot::default();
    let mut ui = ui(div().w(200.).child(sentence().slot(&slot).on_span_click(|_, _, _| {})));
    let id = slot.get().unwrap();
    moved(&mut ui, 20., 10.);
    ui.set_rich_text(id, [span("x").link()]);
    ui.prepare();
    assert_eq!(ui.cursor(), Cursor::Default);
    moved(&mut ui, 2., 10.);
    assert_eq!(ui.cursor(), Cursor::Pointer);
    ui.set_text(id, "plain");
    ui.prepare();
    assert_eq!(ui.cursor(), Cursor::Default);
}

#[test]
fn a_handler_may_remove_its_own_text() {
    let seen = calls();
    let slot = Slot::default();
    let log = seen.clone();
    let text = sentence().slot(&slot).on_span_click(move |ui, id, span| {
        log.borrow_mut().push(span);
        ui.remove(id);
    });
    let mut ui = ui(div().w(200.).child(text));
    let id = slot.get().unwrap();
    click(&mut ui, 20., 10.);
    assert_eq!(*seen.borrow(), [1]);
    assert!(ui.resolve(id).is_none());
    click(&mut ui, 20., 10.);
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_handler_may_change_the_text_it_was_called_for() {
    let slot = Slot::default();
    let text = sentence().slot(&slot).on_span_click(|ui, id, _| ui.set_rich_text(id, [span("done")]));
    let mut ui = ui(div().w(200.).child(text));
    click(&mut ui, 20., 10.);
    assert_eq!(ui.text(slot.get().unwrap()), Some("done"));
}

#[test]
fn a_text_without_links_gives_no_index() {
    let seen = calls();
    let mut ui = ui(div()
        .w(200.)
        .child(rich_text(["plain ", "bold"]).text_size(10.).line_height(20.).on_span_click(recording(&seen))));
    click(&mut ui, 5., 10.);
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_link_on_an_empty_span_list_and_on_a_zero_length_span_is_harmless() {
    let seen = calls();
    let text = rich_text([span("").link(), span("ab"), span("").link(), span("cd").link()])
        .text_size(10.)
        .line_height(20.)
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(200.).child(text));
    click(&mut ui, 5., 10.);
    click(&mut ui, 15., 10.);
    assert_eq!(*seen.borrow(), [3]);
}

#[test]
fn a_link_changes_no_paint_and_no_size_of_a_node() {
    assert_eq!(std::mem::size_of::<crate::tree::Node>(), 904);
    let plain = ui(div().w(200.).child(rich_text(["go ", "link"]).text_size(10.)));
    let linked = ui(div().w(200.).child(rich_text([span("go "), span("link").link()]).text_size(10.)));
    let instances = |ui: &Ui| ui.layer_instances(0).0.to_vec();
    assert_eq!(instances(&plain), instances(&linked));
}

/// The example of docs/GUIDE.md, kept here so that it is compiled and run.
fn guide_terms() -> El {
    rich_text([span("I accept the "), span("terms").link().underline()]).on_span_click(|ui: &mut Ui, id, i| {
        assert_eq!(i, 1);
        ui.set_text(id, "Accepted.");
    })
}

#[test]
fn the_guide_example_runs() {
    let slot = Slot::default();
    let mut ui = ui(div().w(200.).child(guide_terms().text_size(10.).line_height(20.).slot(&slot)));
    click(&mut ui, 5., 10.);
    assert_eq!(ui.text(slot.get().unwrap()), Some("I accept the terms"));
    click(&mut ui, 80., 10.);
    assert_eq!(ui.text(slot.get().unwrap()), Some("Accepted."));
}

#[test]
fn a_link_is_clickable_before_its_first_draw_when_the_box_is_sized_without_measuring() {
    let seen = calls();
    let mut ui = Ui::new(
        Box::new(FakeText::default()),
        size(200., 200.),
        1.,
        div().w(200.).child(sentence().w(100.).h(20.).on_span_click(recording(&seen))),
    );
    ui.layout();
    ui.dispatch(Event::MouseDown { pos: at(20., 10.) });
    ui.dispatch(Event::MouseUp { pos: at(20., 10.) });
    assert_eq!(*seen.borrow(), [1]);
}

#[test]
fn a_changed_text_with_the_same_styles_and_lengths_cancels_the_press() {
    let seen = calls();
    let slot = Slot::default();
    let text = rich_text([span("go "), span("abc").link()])
        .text_size(10.)
        .line_height(20.)
        .slot(&slot)
        .on_span_click(recording(&seen));
    let mut ui = ui(div().w(200.).child(text));
    let id = slot.get().unwrap();
    press(&mut ui, at(20., 10.));
    ui.set_rich_text(id, [span("go "), span("xyz").link()]);
    release(&mut ui, at(20., 10.));
    assert!(seen.borrow().is_empty());
    press(&mut ui, at(20., 10.));
    ui.set_text(id, "go xyz");
    release(&mut ui, at(20., 10.));
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_link_at_the_end_of_a_text_cut_in_its_middle_is_where_it_is_drawn() {
    let calls = calls();
    let el = rich_text([span("abcdefg"), span("hij").link()]).text_size(10.).line_height(20.);
    // "abc…hij": the link is from 20 to 35.
    let mut u = ui(div().w(35.).child(el.truncate_middle().on_span_click(recording(&calls))));
    click(&mut u, 12., 10.);
    assert_eq!(*calls.borrow(), [0; 0]);
    click(&mut u, 27., 10.);
    assert_eq!(*calls.borrow(), [1]);
}
