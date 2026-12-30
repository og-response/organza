//! Children drawn in another order than that of the tree: which one is on top, and what a change of it costs.

use std::cell::Cell;
use std::rc::Rc;

use crate::geom::{point, size};
use crate::tests::{Rng, plan_of_drawn};
use crate::text::FakeText;
use crate::{El, Event, Pose, Slot, Ui, View, div, rgb};

const RED: u32 = 0xff0000;
const GREEN: u32 = 0x00ff00;
const BLUE: u32 = 0x0000ff;

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
    ui.prepare();
    ui
}

/// Three boxes one over another, in tree order red, green and blue.
fn pile(z: [i16; 3], slots: &[Slot; 3]) -> El {
    let boxes = [RED, GREEN, BLUE].into_iter().zip(z).zip(slots);
    let boxes = boxes.map(|((c, z), slot)| div().absolute().size(100.).bg(rgb(c)).z_index(z).slot(slot));
    div().size(100.).children(boxes)
}

/// The colours that are drawn, from the lowest to the topmost.
fn drawn(ui: &mut Ui) -> Vec<u32> {
    ui.prepare();
    let calls = plan_of_drawn(ui);
    let instances = calls.iter().flat_map(|c| &ui.layer_instances(c.layer).0[c.start as usize..][..c.len as usize]);
    instances.map(|i| i.color).collect()
}

fn packed(colors: [u32; 3]) -> Vec<u32> {
    colors.map(|c| rgb(c).pack_premul()).to_vec()
}

#[test]
fn a_child_with_a_higher_index_is_drawn_over_its_siblings_and_takes_the_press() {
    let slots: [Slot; 3] = Default::default();
    let mut ui = ui(pile([1, 0, 0], &slots));
    assert_eq!(drawn(&mut ui), packed([GREEN, BLUE, RED]));
    assert_eq!(ui.hit_test(point(50., 50.)), slots[0].get());
    ui.set_z_index(slots[1].get().unwrap(), 2);
    assert_eq!(drawn(&mut ui), packed([BLUE, RED, GREEN]));
    assert_eq!(ui.hit_test(point(50., 50.)), slots[1].get());
    assert_eq!(ui.z_index(slots[1].get().unwrap()), Some(2));
    ui.set_z_index(slots[0].get().unwrap(), -1);
    ui.set_z_index(slots[1].get().unwrap(), 0);
    assert_eq!(drawn(&mut ui), packed([RED, GREEN, BLUE]), "the same index keeps tree order");
}

#[test]
fn an_index_that_stays_as_it_is_draws_nothing_again() {
    let slots: [Slot; 3] = Default::default();
    let mut ui = ui(pile([1, 0, 0], &slots));
    ui.set_z_index(slots[0].get().unwrap(), 1);
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 0);
    ui.set_z_index(slots[0].get().unwrap(), 2);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!((stats.layers_encoded, stats.layout_runs), (1, 0), "only drawn");
    ui.remove(slots[2].get().unwrap());
    ui.set_z_index(slots[2].get().unwrap(), 4);
    assert_eq!(ui.z_index(slots[2].get().unwrap()), None, "a stale id does nothing");
}

#[test]
fn a_pointer_that_stands_still_is_over_what_came_on_top() {
    let (a, b) = (Slot::default(), Slot::default());
    let entered = Rc::new(Cell::new(0));
    let seen = entered.clone();
    let node = |slot: &Slot| div().absolute().size(100.).slot(slot);
    let below = node(&a).on_hover(move |_, _, inside| seen.set(seen.get() + i32::from(inside)));
    let mut ui = ui(div().size(100.).child(below).child(node(&b)));
    ui.dispatch(Event::MouseMove { pos: point(20., 20.) });
    ui.prepare();
    assert_eq!(entered.get(), 0);
    ui.set_z_index(a.get().unwrap(), 1);
    ui.prepare();
    assert_eq!(entered.get(), 1);
}

#[test]
fn a_view_that_changes_an_index_brings_the_node_up() {
    let slots: [Slot; 3] = Default::default();
    let page = View::new([0i16; 3], move |z, _| pile(*z, &slots));
    let mut ui = ui(div().child(page.el()));
    assert_eq!(drawn(&mut ui), packed([RED, GREEN, BLUE]));
    page.update(&mut ui, |z| z[1] = 3);
    assert_eq!(drawn(&mut ui), packed([RED, BLUE, GREEN]));
}

#[test]
fn any_change_of_indices_draws_what_a_new_page_draws() {
    let mut rng = Rng(7);
    let page = |z: &[i16], slots: &[Slot]| {
        let nodes = z.iter().zip(slots).enumerate().map(|(i, (&z, slot))| {
            // Some move as layers of their own, and some hold children that are copied.
            let pose = if i % 3 == 0 { Pose { turn_y: 20., eye: 400., ..Pose::FLAT } } else { Pose::FLAT };
            let child = div().size(10.).bg(rgb(0x1000 + i as u32));
            div()
                .absolute()
                .size(50.)
                .left(i as f32 * 9.)
                .bg(rgb(1 + i as u32))
                .pose(pose)
                .z_index(z)
                .slot(slot)
                .child(child)
        });
        div().size(300.).child(div().size(200.).children(nodes))
    };
    let mut z = vec![0i16; 9];
    let slots = vec![(); 9].into_iter().map(|()| Slot::default()).collect::<Vec<_>>();
    let mut live = ui(page(&z, &slots));
    for _ in 0..200 {
        for _ in 0..1 + rng.below(3) {
            let i = rng.below(9);
            z[i] = rng.below(5) as i16 - 2;
            live.set_z_index(slots[i].get().unwrap(), z[i]);
        }
        let others = vec![(); 9].into_iter().map(|()| Slot::default()).collect::<Vec<_>>();
        let mut fresh = ui(page(&z, &others));
        assert_eq!(drawn(&mut live), drawn(&mut fresh), "{z:?}");
        let p = point(rng.below(130) as f32, rng.below(60) as f32);
        let place =
            |ui: &Ui, slots: &[Slot]| ui.hit_test(p).and_then(|id| slots.iter().position(|s| s.get() == Some(id)));
        assert_eq!(place(&live, &slots), place(&fresh, &others));
    }
}
