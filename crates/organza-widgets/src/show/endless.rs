//! A row that goes by without an end.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Contain, LengthPercentageAuto, Rect};
use organza::{El, Lasting, Local, Slot, Ui, div, point};

use super::{has_focus, roll};
use crate::Theme;
use crate::effects::follow::{Moves, Spring};
use crate::glance::on_width;
use crate::value::Given;

/// The space between two items.
const GAP: f32 = 32.;
/// An item fades as less than this much of it is in view, or as less than all of a narrow one.
const FADE: f32 = 96.;
/// How far the row is seen around its items, so that the focus ring of one is not cut.
const RING: f32 = 6.;

/// Who has the row stand still: the pointer on it, or the keyboard's focus in it.
const POINTER: usize = 0;
const FOCUS: usize = 1;

struct Row {
    view: Slot,
    items: Given<Vec<Slot>>,
    /// How fast it goes to the left, in logical pixels a second.
    speed: Cell<f32>,
    /// How far it has gone.
    gone: Cell<f32>,
    /// 1 while it goes, and 0 while it stands.
    goes: Cell<Spring>,
    held: [Cell<bool>; 2],
    moves: Moves,
}

/// An item as it is laid out: where it is in the row, and its width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Item {
    x: f32,
    w: f32,
}

/// Where the items stand in a view of the width `view` when the row has gone so far, and how long the row is. An item that
/// has left on one side comes in again on the other one, so none is there twice.
fn places(items: &[Item], view: f32, gone: f32) -> (Vec<f32>, f32) {
    let Some(last) = items.last() else { return (Vec::new(), 1.) };
    let widest = items.iter().map(|item| item.w).fold(0., f32::max);
    let whole = last.x + last.w + GAP;
    // A short row is stretched, so that an item is out of view when it goes from one end to the other.
    let long = whole.max(view + widest);
    let more = (long - whole) / items.len() as f32;
    let place = |(index, item): (usize, &Item)| {
        let at = (item.x + index as f32 * more - gone).rem_euclid(long);
        if at > long - item.w { at - long } else { at }
    };
    (items.iter().enumerate().map(place).collect(), long)
}

impl Row {
    /// The items as they are laid out, with the width of the view. `None` before the first layout.
    fn laid_out(&self, ui: &Ui) -> Option<(Vec<Item>, f32)> {
        let view = ui.bounds(self.view.get()?)?;
        let (left, width) = (view.x + RING, view.w - 2. * RING);
        let item = |slot: &Slot| ui.bounds(slot.get()?).map(|b| Item { x: b.x - left, w: b.w });
        let items: Option<Vec<Item>> = self.items.get().iter().map(item).collect();
        items.filter(|_| width > 0.).map(|items| (items, width))
    }

    /// Whether it does not go at all and nobody has moved it. Then its items are as they are laid out, side by side.
    fn stands(&self, ui: &Ui) -> bool {
        self.gone.get() == 0. && (self.speed.get() == 0. || ui.reduced_motion())
    }

    /// Moves the items to where the row has gone.
    fn put(&self, ui: &mut Ui) {
        if self.stands(ui) {
            for id in self.items.get().iter().filter_map(Slot::get) {
                ui.set_paint(id, |p| (p.transform.translate, p.opacity) = (point(0., 0.), 1.));
            }
            return;
        }
        let Some((items, view)) = self.laid_out(ui) else { return };
        let (places, long) = places(&items, view, self.gone.get());
        self.gone.set(self.gone.get().rem_euclid(long));
        for (slot, (item, at)) in self.items.get().iter().zip(items.iter().zip(places)) {
            if let Some(id) = slot.get() {
                let seen = (at + item.w).min(view) - at.max(0.);
                ui.set_paint(id, |p| {
                    p.transform.translate = point(at - item.x, 0.);
                    p.opacity = (seen / item.w.clamp(1., FADE)).clamp(0., 1.);
                });
            }
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut goes = self.goes.get();
        match secs {
            Some(secs) => {
                goes.step(secs, 9., 1.);
                self.gone.set(self.gone.get() + self.speed.get() * goes.now * secs);
            }
            None => goes.jump(),
        }
        let rests = goes.rests(0.004);
        self.goes.set(goes);
        self.put(ui);
        self.speed.get() != 0. && !(rests && goes.now == 0.)
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(view) = self.view.get() {
            let row = self.clone();
            roll(ui, view, &self.moves, Rc::new(move |ui, _, secs| row.step(ui, secs)));
        }
    }

    /// Has the row stand still while it is held, or go on.
    fn hold(self: &Rc<Self>, ui: &mut Ui, by: usize, held: bool) {
        self.held[by].set(held);
        let mut goes = self.goes.get();
        goes.aim = if self.held.iter().any(Cell::get) { 0. } else { 1. };
        self.goes.set(goes);
        self.play(ui);
    }

    /// Brings the item `index` into view, when a part of it is out of it, and has the row stand there at once: one that
    /// slowed down would take it out again.
    fn reveal(&self, ui: &mut Ui, index: usize) {
        self.goes.set(Spring::at(0.));
        let Some((items, view)) = self.laid_out(ui) else { return };
        let Item { x, w } = items[index];
        if self.stands(ui) && x + w <= view {
            return;
        }
        let at = places(&items, view, self.gone.get()).0[index];
        // Its ring is in view too. One that is wider than the view begins at its edge.
        let room = ((view - w) / 2.).clamp(0., RING);
        let by = if at < room || w > view { at - room } else { (at + w + room - view).max(0.) };
        self.gone.set(self.gone.get() + by);
        self.put(ui);
    }

    /// Moves the row by hand. Returns whether there is something to move.
    fn push(&self, ui: &mut Ui, by: f32) -> bool {
        let fits = |(items, view): (Vec<Item>, f32)| items.last().is_none_or(|item| item.x + item.w <= view);
        if by == 0. || self.stands(ui) && self.laid_out(ui).is_none_or(fits) {
            return false;
        }
        self.gone.set(self.gone.get() + by);
        self.put(ui);
        true
    }
}

impl Lasting for Row {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.items.take(&next.items);
        self.speed.set(next.speed.get());
        // An item that was taken away with the focus does not say that it has left.
        if self.held[FOCUS].get() && !self.view.get().is_some_and(|view| has_focus(ui, view)) {
            self.hold(ui, FOCUS, false);
        }
        self.play(ui);
    }
}

impl Theme {
    /// Items in a row that goes by without an end: the names of customers, the news of the day, or pictures. `speed` is how
    /// far it goes to the left in a second, in logical pixels, and below 0 it goes to the right. 40 is good to read. It
    /// slows down and stands while the pointer is on it, and stands at once while the keyboard's focus is in it. An item
    /// that gets the focus comes into view. A wheel that goes sideways moves it by hand. No item is there twice, so a screen
    /// reader says each of them once, and buttons in it work. An item fades as it leaves at the edge. The row is as wide as
    /// its place. While it goes it asks for frames, so have one on a page at most. Out of view and with reduced motion it
    /// stands still, and with speed 0.
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let news = ["Version 2 is out", "Now on Linux", "Faster than ever"];
    /// let row = theme.endless_row(news.map(text), 40.);
    /// # let _ = row;
    /// ```
    pub fn endless_row(&self, items: impl IntoIterator<Item = impl Into<El>>, speed: f32) -> El {
        let items: Vec<El> = items.into_iter().map(Into::into).collect();
        let row = Rc::new(Row {
            view: Slot::default(),
            items: Given::new(items.iter().map(|_| Slot::default()).collect()),
            speed: Cell::new(if speed.is_finite() { speed } else { 0. }),
            gone: Cell::new(0.),
            goes: Cell::new(Spring::at(1.)),
            held: Default::default(),
            moves: Moves::default(),
        });
        let slots = row.items.get();
        let view = row.view.clone();
        let row = Local::of(&row);
        let items = items.into_iter().enumerate().map(|(index, item)| {
            let focused = row.clone();
            let place = div().slot(&slots[index]).flex_row().flex_shrink_0().layer().child(item);
            place.on_focus_visible(move |ui, _, on| {
                let row = focused.get();
                row.hold(ui, FOCUS, on);
                if on {
                    row.reveal(ui, index);
                }
            })
        });
        let (started, over, wheel) = (row.clone(), row.clone(), row.clone());
        // At rest nothing else tells the items where they are when the view or one of them gets another width.
        let sized = || {
            let row = row.clone();
            on_width(move |ui, _| row.get().put(ui))
        };
        let items: Vec<El> = items.collect();
        let items = div().relative().flex_row().flex_shrink_0().items_center().gap(GAP).children(items).child(sized());
        // A box that cuts may get as low as nothing in a full column, so it is in one that keeps its height.
        let cut = div()
            .slot(&view)
            .flex_row()
            .flex_shrink_0()
            .p(RING)
            .style(|s| {
                let out = LengthPercentageAuto::Length(-RING);
                s.margin = Rect { left: out, right: out, top: out, bottom: out };
            })
            .overflow_hidden()
            .child(items)
            .animate_own(Duration::ZERO, move |ui, _, _| {
                // The first frame shows the items where they are in the next one.
                ui.layout();
                started.get().put(ui);
                started.get().play(ui);
            });
        div()
            .local(&row)
            .flex_col()
            .min_w_0()
            // What is seen around the items is nothing to scroll to.
            .style(|s| s.contain = Contain::PAINT)
            .child(cut)
            .child(sized())
            .on_hover(move |ui, _, inside| {
                let held = inside && !ui.pointer_is_finger();
                over.get().hold(ui, POINTER, held);
            })
            .on_wheel(move |ui, _, delta| delta.x.abs() > delta.y.abs() && wheel.get().push(ui, delta.x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [Item; 3] = [Item { x: 0., w: 50. }, Item { x: 82., w: 80. }, Item { x: 194., w: 40. }];

    /// Each item goes on evenly, and jumps from one end to the other only where it is out of view on both.
    #[test]
    fn an_item_is_out_of_view_when_it_changes_the_end() {
        for view in [60., 200., 900.] {
            let long = places(&ITEMS, view, 0.).1;
            let mut before = places(&ITEMS, view, 0.).0;
            for step in 1..=(2. * long) as usize {
                let now = places(&ITEMS, view, step as f32).0;
                for ((from, to), item) in before.iter().zip(&now).zip(ITEMS) {
                    let went = (from - to - 1.).abs() < 0.01;
                    let turned = *from <= -item.w + 1. && *to >= view - 1.;
                    assert!(went || turned, "from {from} to {to} in {view}");
                }
                before = now;
            }
        }
    }

    #[test]
    fn the_items_keep_their_order_and_do_not_lie_on_each_other() {
        for view in [60., 200., 900.] {
            for gone in [0., 33., 140.5, 700.] {
                let (places, long) = places(&ITEMS, view, gone);
                let mut order: Vec<(f32, f32)> = places.iter().zip(ITEMS).map(|(&at, item)| (at, item.w)).collect();
                order.sort_by(|a, b| a.0.total_cmp(&b.0));
                let first = order[0].0 + long;
                let next = order.iter().skip(1).map(|item| item.0).chain([first]);
                let gaps: Vec<f32> = order.iter().zip(next).map(|((at, w), next)| next - at - w).collect();
                assert!(gaps.iter().all(|gap| (gap - gaps[0]).abs() < 0.01 && *gap >= GAP - 0.01), "{gaps:?}");
            }
        }
    }
}
