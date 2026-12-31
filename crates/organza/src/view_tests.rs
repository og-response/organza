//! A view: what its handlers change, what stays on its nodes, and that a page drawn again is the page drawn anew.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::invariants_tests::check_invariants;
use crate::tests::{FrameSeen, Rng, all_nodes, plan_of_drawn, random_el, ui};
use crate::text::FakeText;
use crate::tree::Paint;
use crate::*;

/// The texts of the page, from its start to its end.
fn texts(ui: &Ui) -> Vec<String> {
    fn walk(ui: &Ui, id: NodeId, out: &mut Vec<String>) {
        out.extend(ui.text(id).map(str::to_owned));
        ui.children(id).into_iter().for_each(|c| walk(ui, c, out));
    }
    let mut out = Vec::new();
    walk(ui, ui.root(), &mut out);
    out
}

fn click(ui: &mut Ui, id: NodeId) {
    let pos = ui.bounds(id).unwrap().center();
    ui.dispatch(Event::MouseMove { pos });
    ui.dispatch(Event::MouseDown { pos });
    ui.dispatch(Event::MouseUp { pos });
}

#[test]
fn a_click_changes_the_state_and_the_next_frame_shows_it() {
    let button = Slot::default();
    let page = View::new(0, {
        let button = button.clone();
        move |count, view| {
            div()
                .child(text(format!("clicks: {count}")))
                .child(div().slot(&button).size(20.).on_click(view.on(|count| *count += 1)))
        }
    });
    let mut ui = ui(page.el());
    let before = all_nodes(&ui);
    click(&mut ui, button.get().unwrap());
    assert!(ui.wants_frame());
    assert_eq!(texts(&ui), ["clicks: 0"], "the page is drawn at the next frame");
    ui.prepare();
    assert_eq!(texts(&ui), ["clicks: 1"]);
    assert_eq!(page.read(|count| *count), 1);
    assert_eq!(all_nodes(&ui), before, "every node stays");
    assert!(!ui.wants_frame());
    // The handler of the second description works too.
    click(&mut ui, button.get().unwrap());
    ui.prepare();
    assert_eq!(texts(&ui), ["clicks: 2"]);
}

#[test]
fn several_changes_draw_the_view_once() {
    let drawn = Rc::new(Cell::new(0));
    let page = View::new(0, {
        let drawn = drawn.clone();
        move |n: &i32, _| {
            drawn.set(drawn.get() + 1);
            text(n.to_string())
        }
    });
    let mut ui = ui(page.el());
    assert_eq!(drawn.get(), 1);
    (0..5).for_each(|_| page.update(&mut ui, |n| *n += 1));
    ui.prepare();
    ui.prepare();
    assert_eq!((drawn.get(), texts(&ui)), (2, vec!["5".to_owned()]));
}

#[test]
fn a_change_of_one_text_patches_it_and_lays_out_nothing() {
    let page = View::new(10, |n: &i32, _| {
        div().flex_col().children((0..100).map(|i| if i == 50 { text(n.to_string()) } else { text("row") }))
    });
    let mut ui = ui(page.el());
    page.update(&mut ui, |n| *n = 11);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!((stats.layout_runs, stats.layers_encoded, stats.patches), (0, 0, 1), "{stats:?}");
}

#[test]
fn a_state_that_draws_the_same_page_changes_nothing() {
    let page = View::new(0, |_: &i32, view| {
        div().p(4.).bg(rgb(0x224466)).child("same").child(div().size(9.).on_click(view.on(|n| *n += 1)))
    });
    let mut ui = ui(page.el());
    page.update(&mut ui, |n| *n += 1);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!((stats.layout_runs, stats.layers_encoded, stats.patches), (0, 0, 0), "{stats:?}");
}

/// A row for each number, which a click removes, and a page of them.
fn rows_page(rows: Vec<u32>) -> View<Vec<u32>> {
    View::new(rows, |rows, view| {
        div().flex_col().children(rows.iter().enumerate().map(|(i, row)| {
            let press = view.on(move |rows: &mut Vec<u32>| {
                rows.remove(i);
            });
            div().key(row).h(30.).focusable().on_click(press).child(text(row.to_string()))
        }))
    })
}

fn row_nodes(ui: &Ui) -> Vec<(String, NodeId)> {
    let list = ui.children(ui.root())[0];
    let word = |row: NodeId| ui.text(ui.children(row)[0]).unwrap().to_owned();
    ui.children(list).into_iter().map(|row| (word(row), row)).collect()
}

#[test]
fn rows_with_a_key_keep_their_nodes_when_they_come_go_and_move() {
    let page = rows_page(vec![1, 2, 3, 4, 5]);
    let mut ui = ui(page.el());
    let before = row_nodes(&ui);
    ui.focus(before[3].1);
    page.update(&mut ui, |rows| *rows = vec![5, 9, 4, 1, 3]);
    ui.prepare();
    check_invariants(&ui);
    let after = row_nodes(&ui);
    assert_eq!(after.iter().map(|(word, _)| &**word).collect::<Vec<_>>(), ["5", "9", "4", "1", "3"]);
    for (word, node) in &after {
        let was = before.iter().find(|(w, _)| w == word).map(|(_, node)| node);
        assert_eq!(was.is_some(), word != "9");
        assert!(was.is_none_or(|was| was == node), "row {word} is another node");
    }
    assert_eq!(ui.focused(), Some(before[3].1), "the focus stays in its row");
    let tops: Vec<f32> = after.iter().map(|(_, node)| ui.bounds(*node).unwrap().y).collect();
    assert_eq!(tops, [0., 30., 60., 90., 120.]);
}

#[test]
fn a_handler_drawn_again_knows_the_new_place_of_its_row() {
    let page = rows_page(vec![1, 2, 3, 4]);
    let mut ui = ui(page.el());
    for left in [vec![2, 3, 4], vec![3, 4], vec![4], vec![]] {
        let first = row_nodes(&ui)[0].1;
        click(&mut ui, first);
        ui.prepare();
        assert_eq!(page.read(Clone::clone), left);
        assert_eq!(row_nodes(&ui).len(), left.len());
    }
}

/// Without that, the second click would go to the last description, whose handler is about a row that is gone.
#[test]
fn an_event_finds_the_page_as_the_state_is_with_no_frame_between() {
    let page = rows_page(vec![1, 2]);
    let mut ui = ui(page.el());
    let (first, second) = (Point { x: 5., y: 15. }, Point { x: 5., y: 45. });
    for (pos, left) in [(second, vec![1]), (second, vec![1]), (first, vec![])] {
        ui.dispatch(Event::MouseDown { pos });
        ui.dispatch(Event::MouseUp { pos });
        assert_eq!(page.read(Clone::clone), left);
    }
    page.update(&mut ui, |rows| *rows = vec![7, 8]);
    ui.layout();
    let last = row_nodes(&ui)[1].1;
    ui.focus(last);
    let enter = Key { name: "enter".into(), ..Default::default() };
    assert!(ui.key(&enter));
    assert!(!ui.key(&enter), "its row is gone, and the focus with it");
    assert_eq!(page.read(Clone::clone), [7]);
}

#[test]
fn a_part_that_comes_and_goes_leaves_the_others_as_they_are() {
    let page = View::new(false, |open: &bool, _| {
        let hint = open.then(|| div().h(30.).child("hint"));
        div().flex_col().child("title").children(hint).child(text_input("").w(80.)).child("end")
    });
    let mut ui = ui(page.el());
    let nodes = |ui: &Ui| ui.children(ui.children(ui.root())[0]);
    let before = nodes(&ui);
    ui.set_input_text(before[1], "typed");
    ui.focus(before[1]);
    page.update(&mut ui, |open| *open = true);
    ui.prepare();
    let open = nodes(&ui);
    assert_eq!((open[0], open[2], open[3]), (before[0], before[1], before[2]));
    assert_eq!((ui.input_text(before[1]), ui.focused()), (Some("typed"), Some(before[1])));
    page.update(&mut ui, |open| *open = false);
    ui.prepare();
    assert_eq!(nodes(&ui), before);
    assert_eq!(ui.input_text(before[1]), Some("typed"));
}

#[test]
fn an_input_follows_its_state_and_keeps_what_is_typed() {
    #[derive(Default)]
    struct Form {
        name: String,
        sent: Vec<String>,
    }
    let page = View::new(Form::default(), |form: &Form, view| {
        let input = text_input(&form.name)
            .w(100.)
            .on_change(view.on_text(|form, text| form.name = text.to_owned()))
            .on_submit(view.on(|form| {
                let name = std::mem::take(&mut form.name);
                form.sent.push(name);
            }));
        div().child(input).child(text(format!("{} {:?}", form.name, form.sent)))
    });
    let mut ui = ui(page.el());
    let input = ui.children(ui.children(ui.root())[0])[0];
    ui.focus(input);
    for word in ["A", "d", "a"] {
        ui.edit(EditCommand::Insert(word.into()));
        ui.prepare();
    }
    assert_eq!(texts(&ui)[1], "Ada []");
    assert_eq!(ui.input_selection(input), Some(3..3));
    // The text is still one that undo takes back: the redraws set nothing.
    ui.edit(EditCommand::Enter);
    ui.prepare();
    assert_eq!((ui.input_text(input), &*texts(&ui)[1]), (Some(""), " [\"Ada\"]"));
}

#[test]
fn an_input_that_becomes_a_password_is_another_one_and_a_shown_password_stays_shown() {
    let page = View::new((false, 0), |&(is_password, turn), _| {
        let input = text_input("secret");
        div().child(if is_password { input.password() } else { input }).child(text(format!("{turn}")))
    });
    let mut ui = ui(page.el());
    let input = |ui: &Ui| ui.children(ui.children(ui.root())[0])[0];
    let drawn = |ui: &Ui| {
        ui.nodes[ui.resolve(ui.children(input(ui))[0]).unwrap() as usize].text.as_ref().unwrap().text.to_string()
    };
    let plain = input(&ui);
    page.update(&mut ui, |state| state.0 = true);
    ui.prepare();
    let password = input(&ui);
    assert_ne!(plain, password);
    assert_eq!(drawn(&ui), "••••••");
    ui.set_password_shown(password, true);
    page.update(&mut ui, |state| state.1 = 1);
    ui.prepare();
    assert_eq!((input(&ui), drawn(&ui)), (password, "secret".to_string()));
}

#[test]
fn what_a_handler_did_to_a_node_stays_until_the_description_changes_it() {
    let boxed = Slot::default();
    let page = View::new((0u32, 0u32), {
        let boxed = boxed.clone();
        move |&(color, _), _| div().slot(&boxed).size(10.).bg(rgb(color)).opacity(0.5)
    });
    let mut ui = ui(page.el());
    let id = boxed.get().unwrap();
    ui.set_opacity(id, 0.25);
    ui.append(id, text("added"));
    page.update(&mut ui, |s| s.1 += 1);
    ui.prepare();
    assert_eq!((ui.paint(id).unwrap().opacity, texts(&ui)), (0.25, vec!["added".to_owned()]));
    page.update(&mut ui, |s| s.0 = 0xff0000);
    ui.prepare();
    let paint = ui.paint(id).unwrap();
    assert_eq!((paint.opacity, paint.bg), (0.25, rgb(0xff0000)));
    assert_eq!(texts(&ui), ["added"]);
}

#[test]
fn a_node_that_becomes_another_kind_is_replaced_in_its_place() {
    let (first, page_slot) = (Slot::default(), Slot::default());
    let page = View::new(true, {
        let first = first.clone();
        move |loading: &bool, _| if *loading { text("loading") } else { div().slot(&first).child("a").child("b") }
    });
    let around = div().child("top").child(page.el().slot(&page_slot)).child("bottom");
    let mut ui = ui(around);
    let was = page_slot.get().unwrap();
    page.update(&mut ui, |loading| *loading = false);
    ui.prepare();
    check_invariants(&ui);
    assert_eq!(texts(&ui), ["top", "a", "b", "bottom"]);
    assert!(!ui.is_live(was));
    assert_eq!(page_slot.get(), first.get());
    assert_eq!(ui.children(ui.root())[1], first.get().unwrap());
    page.update(&mut ui, |loading| *loading = true);
    ui.prepare();
    assert_eq!(texts(&ui), ["top", "loading", "bottom"]);
}

#[test]
fn a_view_inside_a_view_draws_itself_alone() {
    let (outer_drawn, inner_drawn) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let inner = View::new(0, {
        let drawn = inner_drawn.clone();
        move |n: &i32, _| {
            drawn.set(drawn.get() + 1);
            if *n < 2 { text(format!("inner {n}")) } else { div().child(text(format!("inner {n}"))) }
        }
    });
    let outer = View::new((0, true), {
        let (drawn, inner) = (outer_drawn.clone(), inner.clone());
        move |&(n, shown): &(i32, bool), _| {
            drawn.set(drawn.get() + 1);
            div().child(text(format!("outer {n}"))).children(shown.then(|| inner.el())).child("end")
        }
    });
    let mut ui = ui(outer.el());
    inner.update(&mut ui, |n| *n = 1);
    ui.prepare();
    assert_eq!((outer_drawn.get(), inner_drawn.get()), (1, 2));
    assert_eq!(texts(&ui), ["outer 0", "inner 1", "end"]);
    outer.update(&mut ui, |s| s.0 = 1);
    ui.prepare();
    assert_eq!((outer_drawn.get(), inner_drawn.get()), (2, 2));
    // The inner one becomes another node, which the outer one then has to know.
    inner.update(&mut ui, |n| *n = 2);
    ui.prepare();
    assert_eq!(texts(&ui), ["outer 1", "inner 2", "end"]);
    outer.update(&mut ui, |s| s.1 = false);
    ui.prepare();
    check_invariants(&ui);
    assert_eq!(texts(&ui), ["outer 1", "end"]);
    // Not on the page, it keeps its state and draws nothing.
    let drawn = inner_drawn.get();
    inner.update(&mut ui, |n| *n = 7);
    ui.prepare();
    assert_eq!(inner_drawn.get(), drawn);
    outer.update(&mut ui, |s| s.1 = true);
    ui.prepare();
    assert_eq!(texts(&ui), ["outer 1", "inner 7", "end"]);
}

#[test]
fn a_view_in_two_places_is_drawn_in_both() {
    let word = View::new("one", |word: &&str, _| text(*word));
    let mut ui = ui(div().child(&word).child("and").child(&word));
    word.update(&mut ui, |word| *word = "two");
    ui.prepare();
    assert_eq!(texts(&ui), ["two", "and", "two"]);
}

#[test]
fn an_overlay_of_a_view_stays_open_when_the_view_becomes_another_node() {
    let content = View::new(true, |busy: &bool, _| if *busy { text("busy") } else { div().child("done") });
    let mut ui = ui(div());
    let overlay = ui.open_overlay(content.el(), Overlay::default());
    ui.prepare();
    content.update(&mut ui, |busy| *busy = false);
    ui.prepare();
    check_invariants(&ui);
    assert_eq!(ui.overlays(), [overlay]);
    ui.close_overlay(overlay);
    ui.prepare();
    content.update(&mut ui, |busy| *busy = true);
    ui.prepare();
    check_invariants(&ui);
}

#[test]
fn a_text_style_of_the_state_reaches_the_texts_inside_and_those_added_by_hand() {
    let (list, own) = (Slot::default(), Slot::default());
    let inner = View::new((), |(), _| div().child("inner").child(text_input("typed").w(90.)));
    let page = View::new(14., {
        let (list, own, inner) = (list.clone(), own.clone(), inner.clone());
        move |size: &f32, _| {
            div()
                .text_size(*size)
                .text_color(rgb(*size as u32))
                .child("one")
                .child(div().slot(&list).child(text("two").slot(&own).text_size(9.)))
                .child(&inner)
        }
    });
    let mut ui = ui(page.el());
    let added = ui.append(list.get().unwrap(), text("three")).unwrap();
    page.update(&mut ui, |size| *size = 20.);
    ui.prepare();
    check_invariants(&ui);
    let sizes: Vec<f32> = all_nodes(&ui)
        .into_iter()
        .filter_map(|id| ui.nodes[id.idx as usize].text.as_ref().map(|t| t.style.size))
        .collect();
    assert_eq!(sizes.iter().filter(|&&s| s == 20.).count(), 4, "{sizes:?}");
    let style = |id: NodeId| ui.nodes[id.idx as usize].text.as_ref().unwrap().style.clone();
    assert_eq!((style(own.get().unwrap()).size, style(added).size), (9., 20.));
    assert_eq!(style(added).color, rgb(20));
}

#[test]
fn a_local_outlives_a_redraw_until_it_starts_from_another_value() {
    let (title, seen) = (Slot::default(), Rc::new(RefCell::new(Vec::new())));
    let page = View::new((0, 0), {
        let (title, seen) = (title.clone(), seen.clone());
        move |&(start, _): &(i32, i32), view| {
            let (steps, seen, view) = (Local::new(start), seen.clone(), view.clone());
            div().slot(&title).size(10.).local(&steps).on_click(move |ui, _| {
                steps.set(steps.get() + 1);
                seen.borrow_mut().push(steps.get());
                view.update(ui, |s| s.1 += 1);
            })
        }
    });
    let mut ui = ui(page.el());
    for _ in 0..3 {
        click(&mut ui, title.get().unwrap());
        ui.prepare();
    }
    page.update(&mut ui, |s| s.0 = 10);
    ui.prepare();
    click(&mut ui, title.get().unwrap());
    assert_eq!(*seen.borrow(), [1, 2, 3, 11]);
}

#[test]
fn a_view_that_went_with_its_page_holds_nothing_of_it() {
    let held = Rc::new(());
    let page = View::new(held.clone(), |held: &Rc<()>, view| {
        let inside = held.clone();
        div().child(canvas(move |_| drop(inside.clone()))).on_click(view.on(|_| {}))
    });
    let mut ui = ui(page.el());
    page.update(&mut ui, |_| {});
    ui.prepare();
    drop(ui);
    drop(page);
    assert_eq!(Rc::strong_count(&held), 1, "the view is not freed: something in it holds it");
}

#[test]
fn an_animation_goes_on_over_a_redraw_and_ends_with_its_description() {
    let boxed = Slot::default();
    let page = View::new((true, 1.), {
        let boxed = boxed.clone();
        move |&(moves, far): &(bool, f32), _| {
            let el = div().slot(&boxed).size(10.);
            let call = move |ui: &mut Ui, id: NodeId, t: f32| ui.set_paint(id, |p| p.opacity = t * far);
            if moves { el.animate(Timing::ease(Duration::from_secs(1), Curve::Linear), call) } else { el }
        }
    });
    let mut ui = ui(page.el());
    let start = ui.now;
    ui.advance_to(start + Duration::from_millis(500));
    ui.prepare();
    let opacity = |ui: &Ui| ui.paint(boxed.get().unwrap()).unwrap().opacity;
    assert_eq!(opacity(&ui), 0.5);
    page.update(&mut ui, |s| s.1 = 0.5);
    ui.prepare();
    ui.prepare();
    assert_eq!(opacity(&ui), 0.25, "it goes on from where it was, with the new call");
    page.update(&mut ui, |s| s.0 = false);
    ui.prepare();
    ui.advance_to(start + Duration::from_millis(900));
    ui.prepare();
    assert_eq!(opacity(&ui), 0.25);
}

#[test]
fn an_animation_that_a_redraw_adds_is_called_before_its_node_is_shown() {
    let page = View::new(false, |open: &bool, _| {
        let grow = |ui: &mut Ui, id: NodeId, t: f32| ui.set_paint(id, |p| p.opacity = t);
        let panel = || div().size(10.).animate(Timing::ease(Duration::from_secs(1), Curve::Linear), grow);
        div().children(open.then(panel))
    });
    let mut ui = ui(page.el());
    page.update(&mut ui, |open| *open = true);
    ui.prepare();
    let panel = *all_nodes(&ui).last().unwrap();
    assert_eq!(ui.paint(panel).unwrap().opacity, 0.);
}

/// What one node of a page is, apart from its id.
#[derive(Debug, PartialEq)]
struct Seen {
    style: style::Style,
    paint: Paint,
    shown: Paint,
    states: [Option<Refine>; 3],
    transition: Option<Timing>,
    text: Option<(String, text::TextStyle, usize)>,
    ink: Color,
    icon: Option<IconId>,
    input: Option<(String, Option<String>, bool)>,
    access: Access,
    flags: (bool, [i16; 2], bool, bool, bool, bool),
    grid: bool,
    handlers: [bool; 9],
    place: style::Rect<f32>,
}

/// The nodes of the page from its start to its end, each with how deep it is.
fn seen(ui: &Ui) -> Vec<(usize, Seen)> {
    fn walk(ui: &Ui, n: u32, depth: usize, out: &mut Vec<(usize, Seen)>) {
        let node = &ui.nodes[n as usize];
        let state = |s: &Option<Box<tree::StatePaint>>| s.as_ref().map(|s| s.refine.clone());
        let handlers = node.rare.handlers.as_deref();
        let has = |f: fn(&tree::Handlers) -> bool| handlers.is_some_and(f);
        let l = &node.layout;
        out.push((
            depth,
            Seen {
                style: (*node.style).clone(),
                paint: (*node.paint).clone(),
                states: [state(&node.rare.hover), state(&node.rare.active), state(&node.rare.focus)],
                transition: node.rare.transition.as_deref().copied(),
                text: node.text.as_ref().map(|t| (t.text.clone(), (*t.style).clone(), t.spans.len())),
                shown: ui.target_paint(n).into_owned(),
                ink: ui.text_color_of(n),
                icon: node.rare.icon,
                input: node.rare.input.as_ref().map(|i| (i.edit.text.clone(), i.placeholder.clone(), i.multiline)),
                access: node.rare.access.as_deref().cloned().unwrap_or_default(),
                flags: (
                    node.focusable,
                    [node.tab_index, node.rare.z_index],
                    node.ignores_pointer,
                    node.own_text_color,
                    has(|h| h.disabled) || has(|h| h.selectable),
                    has(|h| h.invalid),
                ),
                grid: node.rare.grid.is_some(),
                handlers: [
                    has(|h| h.on_click.is_some()),
                    has(|h| h.on_key.is_some()),
                    has(|h| h.on_drag.is_some()),
                    has(|h| h.on_press.is_some()),
                    has(|h| h.on_any_press.is_some()),
                    has(|h| h.on_hover.is_some()),
                    has(|h| h.on_move.is_some()),
                    has(|h| h.on_metrics.is_some()),
                    has(|h| h.cursor.is_some()),
                ],
                place: style::Rect {
                    left: l.location.x,
                    top: l.location.y,
                    right: l.size.width,
                    bottom: l.size.height,
                },
            },
        ));
        node.children.iter().for_each(|&c| walk(ui, c, depth + 1, out));
    }
    let mut out = Vec::new();
    let page = ui.resolve(ui.root()).unwrap();
    walk(ui, page, 0, &mut out);
    out
}

/// A random page whose parts come from their own seeds, so that a change of one seed changes one part.
pub(crate) struct Parts {
    seeds: Vec<(u32, u64)>,
    next_key: u32,
    around: u64,
    keyed: bool,
    /// Whether the elements have what changes a node by itself: animations, and handlers that a layout calls.
    moving: bool,
    /// Views of their own, which some of the parts are.
    inner: [View<u64>; 2],
}

/// A view that draws a random page from random numbers.
pub(crate) fn random_view(rng: &mut Rng, moving: bool) -> View<Parts> {
    let inner = [0, 1].map(|_| View::new(rng.below(60) as u64, move |&seed, _| random_part(seed, moving)));
    let (around, keyed) = (rng.next(), rng.below(2) == 0);
    let mut parts = Parts { seeds: Vec::new(), next_key: 0, around, keyed, moving, inner };
    (0..rng.below(7)).for_each(|k| parts.add(k, rng));
    View::new(parts, |parts, _| random_page(parts))
}

/// Changes a few of the states that `page` is drawn from.
pub(crate) fn change_random_view(page: &View<Parts>, ui: &mut Ui, rng: &mut Rng) {
    if rng.below(3) == 0 {
        let inner = page.read(|parts| parts.inner[rng.below(2)].clone());
        inner.update(ui, |seed| *seed = rng.below(60) as u64);
        if rng.below(2) == 0 {
            return;
        }
    }
    page.update(ui, |parts| (0..1 + rng.below(3)).for_each(|_| parts.change(rng)));
}

impl Parts {
    fn add(&mut self, at: usize, rng: &mut Rng) {
        self.next_key += 1;
        self.seeds.insert(at, (self.next_key, rng.below(60) as u64));
    }

    fn change(&mut self, rng: &mut Rng) {
        let len = self.seeds.len();
        match rng.below(6) {
            0 => self.add(rng.below(len + 1), rng),
            1 if len > 0 => {
                self.seeds.remove(rng.below(len));
            }
            2 if len > 1 => {
                let part = self.seeds.remove(rng.below(len));
                self.seeds.insert(rng.below(len), part);
            }
            3 if len > 0 => self.seeds[rng.below(len)].1 = rng.below(60) as u64,
            4 => self.seeds.reverse(),
            _ => self.around = rng.next(),
        }
    }

    fn order(&self) -> Vec<u32> {
        self.seeds.iter().map(|part| part.0).collect()
    }
}

/// The element without what changes a node by itself: that stays on the node, and a new page has not done it.
fn still(mut el: El) -> El {
    el.0.animation = None;
    if let Some(handlers) = &mut el.0.handlers {
        handlers.on_metrics = None;
    }
    el.0.children = std::mem::take(&mut el.0.children).into_iter().map(still).collect();
    el
}

/// One of 60 elements, so that many stay alike.
fn random_part(seed: u64, moving: bool) -> El {
    let mut rng = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    match (rng.below(4), moving) {
        (0, _) => text(["a", "bb", "gamma delta"][rng.below(3)]).text_size(8. + rng.below(3) as f32),
        (_, true) => random_el(&mut rng, 2),
        (_, false) => still(random_el(&mut rng, 2)),
    }
}

fn random_page(parts: &Parts) -> El {
    let mut around = Rng(parts.around.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let el = [El::flex_col as fn(El) -> El, El::flex, |el| el][around.below(3)](div());
    let el = el.text_size(10. + around.below(3) as f32).text_color(rgb(around.below(0xffffff) as u32));
    let el = if around.below(3) == 0 { el.hover_text_color(rgb(0x00aa00)) } else { el };
    el.children(parts.seeds.iter().map(|&(key, seed)| {
        let el = match seed {
            0..8 => parts.inner[seed as usize % 2].el(),
            _ => random_part(seed, parts.moving),
        };
        if parts.keyed { el.key(key) } else { el }
    }))
}

/// After any change of its state a view is, node by node, the page that is mounted anew from that state, and the frame
/// drawn after a change is the one that a full rebuild draws.
#[test]
fn a_view_drawn_again_is_the_page_drawn_anew() {
    let seeds: u64 = std::env::var("ORGANZA_FUZZ_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(150);
    let (mut stayed, mut moved) = (0, 0);
    for seed in 1..=seeds {
        let mut rng = Rng(seed.wrapping_mul(0xA076_1D64_78BD_642F) | 1);
        let page = random_view(&mut rng, false);
        let mut ui = ui(page.el());
        ui.set_reduced_motion(true);
        for step in 0..12 {
            let what = format!("seed {seed} step {step}");
            let (before, order) = (all_nodes(&ui), page.read(Parts::order));
            change_random_view(&page, &mut ui, &mut rng);
            ui.layout();
            let fresh = page.read(|parts| div().size_full().child(random_page(parts)));
            let mut fresh = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., fresh);
            fresh.set_reduced_motion(true);
            fresh.layout();
            let (a, b) = (seen(&ui), seen(&fresh));
            assert_eq!(a.len(), b.len(), "{what}: not as many nodes");
            for (k, (a, b)) in a.iter().zip(&b).enumerate() {
                assert_eq!(a, b, "{what}: node {k} differs");
            }
            stayed += all_nodes(&ui).iter().filter(|id| before.contains(id)).count();
            moved += usize::from(page.read(|parts| parts.keyed && parts.order() != order));
            ui.prepare();
            check_invariants(&ui);
            let (incremental, plan) = (FrameSeen::of(&ui), plan_of_drawn(&ui));
            ui.mark_all_for_encode();
            ui.prepare();
            incremental.assert_rebuilt_as(&FrameSeen::of(&ui), &what);
            assert_eq!(plan, plan_of_drawn(&ui), "{what}: the plan differs");
        }
    }
    assert!(stayed > 0 && moved > 0, "the fuzz kept {stayed} nodes and changed {moved} orders");
}

/// What a change of the state costs with 250 rows of four nodes. Run it with `--release -- --ignored --nocapture`.
#[test]
#[ignore]
fn redraw_bench() {
    let page = View::new((0..250u32).collect::<Vec<_>>(), |rows, view| {
        div().flex_col().children(rows.iter().enumerate().map(|(i, row)| {
            let press = view.on(move |rows: &mut Vec<u32>| rows[i] += 1);
            let name = div().flex_row().child(text("name")).child(text(row.to_string()).w(60.));
            div().key(i).h(20.).px(4.).on_click(press).child(name)
        }))
    });
    let mut ui = ui(page.el());
    let mut time = |what: &str, change: &dyn Fn(&mut Vec<u32>, u32)| {
        let mut times: Vec<f64> = (0..400)
            .map(|n| {
                page.update(&mut ui, |rows| change(rows, n));
                let start = std::time::Instant::now();
                ui.prepare();
                start.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{what}: {:.0} us", times[times.len() / 2]);
    };
    time("no change", &|_, _| {});
    time("one text", &|rows, n| rows[7] = 100 + n % 800);
    time("every text", &|rows, n| rows.iter_mut().for_each(|row| *row = 100 + n % 800));
    time("one row more or less", &|rows, n| if n % 2 == 0 { rows.push(1) } else { _ = rows.pop() });
}

#[test]
fn another_draw_goes_on_with_the_state_and_the_nodes() {
    let button = Slot::default();
    let page = View::new(3, {
        let button = button.clone();
        move |count, view| {
            let button = div().slot(&button).size(20.).on_click(view.on(|count| *count += 1));
            div().child(text(format!("{count}"))).child(button)
        }
    });
    let mut ui = ui(page.el());
    let before = all_nodes(&ui);
    page.set_draw(&mut ui, |count, view| {
        div().child(text(format!("so far {count}"))).child(div().size(20.).on_click(view.on(|count| *count += 10)))
    });
    assert_eq!(texts(&ui), ["3"], "the page is drawn at the next frame");
    ui.prepare();
    assert_eq!(texts(&ui), ["so far 3"]);
    assert_eq!(all_nodes(&ui), before);
    click(&mut ui, button.get().unwrap());
    ui.prepare();
    assert_eq!(texts(&ui), ["so far 13"]);
}

#[test]
fn a_view_without_handlers_stays_as_long_as_it_is_in_the_page() {
    let mut ui = ui(div());
    let root = ui.root();
    let open = |ui: &mut Ui, stays: bool| {
        let page = View::new((), |_, _| text("a"));
        if stays {
            page.stay(ui);
        }
        let slot = Slot::default();
        ui.append(root, page.el().slot(&slot));
        (slot.get().unwrap(), page.downgrade())
    };
    let (_, alone) = open(&mut ui, false);
    assert!(alone.upgrade().is_none());
    let (first, weak) = open(&mut ui, true);
    let (_, other) = open(&mut ui, true);
    weak.upgrade().unwrap().set_draw(&mut ui, |_, _| text("b"));
    ui.prepare();
    assert_eq!(texts(&ui), ["a", "b", "a"]);
    ui.remove(first);
    other.upgrade().unwrap().set_draw(&mut ui, |_, _| text("c"));
    ui.prepare();
    assert!(weak.upgrade().is_none() && other.upgrade().is_some());
    drop(ui);
    assert!(other.upgrade().is_none());
}

#[test]
fn it_is_known_which_view_is_drawing() {
    let told = Rc::new(RefCell::new(Vec::new()));
    let (inner, outer) = (told.clone(), told.clone());
    let inner = View::new((), move |_: &(), _: &View<()>| {
        inner.borrow_mut().push(crate::draw_run());
        div()
    });
    let view = View::new(0, move |&n: &i32, _: &View<i32>| {
        assert!(n < 2, "it draws no more");
        // A view may draw another by hand too.
        let within = View::new((), |_: &(), _: &View<()>| div());
        outer.borrow_mut().push(crate::draw_run());
        let _ = Ui::new(Box::new(FakeText::default()), size(9., 9.), 1., within.el());
        outer.borrow_mut().push(crate::draw_run());
        div().child(inner.el())
    });
    assert!(crate::draw_run().is_none());
    let mut ui = ui(view.el());
    view.update(&mut ui, |n| *n += 1);
    ui.prepare();
    assert!(crate::draw_run().is_none());
    let runs: Vec<_> = told.borrow().iter().map(|run| run.clone().expect("a view draws")).collect();
    // Two of the outer view, the one of the inner view, and two of the outer view again.
    assert_eq!(runs.len(), 5);
    let is_after = |later: usize, before: usize| runs[later].is_after(&runs[before]);
    assert!(is_after(3, 0) && is_after(4, 1), "a later run");
    assert!(!is_after(0, 3) && !is_after(0, 0) && !is_after(1, 0) && !is_after(4, 3), "none or the same one");
    assert!(!is_after(2, 0) && !is_after(3, 2), "another view");
    view.update(&mut ui, |n| *n += 1);
    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ui.prepare();
    }));
    assert!(drawn.is_err() && crate::draw_run().is_none(), "also after a panic");
}

#[test]
fn a_run_of_a_view_that_is_gone_is_before_no_other() {
    let told = Rc::new(RefCell::new(Vec::new()));
    let draw_twice = || {
        let runs = told.clone();
        let view = View::new((), move |_: &(), _: &View<()>| {
            runs.borrow_mut().extend(crate::draw_run());
            div()
        });
        let mut ui = ui(view.el());
        view.update(&mut ui, |_| ());
        ui.prepare();
    };
    // A new view may well be where one was before.
    (0..50).for_each(|_| draw_twice());
    let runs = told.borrow();
    assert_eq!(runs.len(), 100);
    assert!(runs.iter().all(|run| !runs.iter().any(|before| run.is_after(before))));
}
