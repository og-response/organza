//! A scrolled page: most pixels of a frame are those of the last one, in another place.
//!
//! Drawing them again is what a scroll costs a device whose pixels the CPU shades. Moving them
//! costs a hundredth of that. The plan says that content scrolled: the calls are those of the last
//! frame, but some have another offset. The pixels they are cut to move with them when all else
//! that is drawn there has the same colour everywhere, such as the background of the page. What
//! does not, such as a scroll bar, is drawn again where it is, and where the last frame's went.
//! So is a call that only one of the frames has, such as a row that came into a list.

use std::ops::Range;

use organza::Ui;
use organza::hash::FastMap;
use organza::scene::{DrawItem, Instance, KIND_QUAD};

use crate::calls::device_clip;
use crate::damage::{Bounds, Px, bounds, cut, held_by, is_empty, share_of, window};

/// Pixels of the last frame that this one has too, moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    /// The pixels that the moved calls are cut to.
    pub cut: Px,
    /// How far they moved, in device pixels.
    by: (i32, i32),
}

/// The calls that only one of two frames has, above which the pixels are not worth a look.
const MOST_ALONE: usize = 64;

/// A call of the last frame and one of this frame, by their places in the plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// The two draw the same, moved or not.
    Both(usize, usize),
    /// Only the last frame has it.
    Gone(usize),
    /// Only this frame has it.
    Come(usize),
}

/// What an instance does to the pixels of a scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    /// Gives them all one colour, whatever was there.
    Opaque,
    /// Changes them all alike.
    Even,
    /// Any other thing.
    Uneven,
}

impl Scroll {
    /// What moved between the frames of two plans, and their calls side by side. `None` when
    /// something else differs than what the moved calls are cut to.
    pub fn between(
        old: &[DrawItem],
        new: &[DrawItem],
        scale: f32,
        size: (usize, usize),
    ) -> Option<(Scroll, Vec<Pair>)> {
        if old == new {
            return None;
        }
        let scroll = Scroll::of_most(old, new, scale, size)?;
        Some((scroll, scroll.side_by_side(old, new, scale, size)?))
    }

    /// How a call moved that is `old` in the last frame and `new` in this one.
    fn of(old: &DrawItem, new: &DrawItem, scale: f32, size: (usize, usize)) -> Option<Scroll> {
        // A layer has other rows after a scroll, and may have another number of them.
        let has_moved = *new == DrawItem { offset: new.offset, start: new.start, len: new.len, ..*old };
        if !has_moved || new.is_turned() || new.zoom != 1. {
            return None;
        }
        let by = (pixels(new.offset.x - old.offset.x, scale)?, pixels(new.offset.y - old.offset.y, scale)?);
        let scroll = Scroll { cut: device_clip(new.clip, scale, size)?, by };
        (by != (0, 0) && scroll.kept().is_some()).then_some(scroll)
    }

    /// The move that the most layers made. A layer that another row took over may seem to have made one of its own.
    fn of_most(old: &[DrawItem], new: &[DrawItem], scale: f32, size: (usize, usize)) -> Option<Scroll> {
        let firsts: FastMap<u32, &DrawItem> = old.iter().rev().map(|item| (item.layer, item)).collect();
        let mut found: Vec<(Scroll, usize)> = Vec::new();
        for new in new {
            let Some(this) = firsts.get(&new.layer).and_then(|old| Scroll::of(old, new, scale, size)) else { continue };
            match found.iter_mut().find(|(scroll, _)| *scroll == this) {
                Some((_, calls)) => *calls += 1,
                None => found.push((this, 1)),
            }
        }
        found.into_iter().max_by_key(|&(_, calls)| calls).map(|(scroll, _)| scroll)
    }

    /// The calls of both plans in the order in which they are drawn. `None` when a call that only one of them has
    /// draws elsewhere than the scroll.
    fn side_by_side(&self, old: &[DrawItem], new: &[DrawItem], scale: f32, size: (usize, usize)) -> Option<Vec<Pair>> {
        let same =
            |old: &DrawItem, new: &DrawItem| old == new || Scroll::of(old, new, scale, size).as_ref() == Some(self);
        let (mut i, mut j, mut alone) = (0, 0, 0);
        let mut pairs = Vec::with_capacity(old.len().max(new.len()));
        while i < old.len() || j < new.len() {
            if i < old.len() && j < new.len() && same(&old[i], &new[j]) {
                pairs.push(Pair::Both(i, j));
                (i, j) = (i + 1, j + 1);
                continue;
            }
            let has_come = j < new.len() && !old[i..].iter().any(|old| same(old, &new[j]));
            let item = if has_come || i == old.len() {
                pairs.push(Pair::Come(j));
                j += 1;
                &new[j - 1]
            } else {
                pairs.push(Pair::Gone(i));
                i += 1;
                &old[i - 1]
            };
            alone += 1;
            if alone > MOST_ALONE || item.is_turned() || device_clip(item.clip, scale, size) != Some(self.cut) {
                return None;
            }
        }
        Some(pairs)
    }

    /// Where the pixels are that the last frame has too.
    pub fn kept(&self) -> Option<Px> {
        let (x, y, w, h) = self.cut;
        let start = |at: u32, by: i32| (at as i32 + by).max(at as i32) as u32;
        let len = |len: u32, by: i32| len.saturating_sub(by.unsigned_abs());
        let kept = (start(x, self.by.0), start(y, self.by.1), len(w, self.by.0), len(h, self.by.1));
        (kept.2 > 0 && kept.3 > 0).then_some(kept)
    }

    /// Where the pixel of this frame at `at` was in the last one.
    pub fn before(&self, at: (u32, u32)) -> (u32, u32) {
        ((at.0 as i32 - self.by.0) as u32, (at.1 as i32 - self.by.1) as u32)
    }

    /// Calls `mark` with every rectangle of device pixels in the cut that is not what the last
    /// frame has there, moved, but for what changed in the layers. `seen` has the bounds of the
    /// instances of each layer in the last frame, whose plan is `old`, and `pairs` came with the scroll.
    pub fn marks<'a>(
        &self,
        ui: &Ui,
        old: &[DrawItem],
        pairs: &[Pair],
        seen: impl Fn(u32) -> &'a [Bounds],
        size: (usize, usize),
        mut mark: impl FnMut([f32; 4]),
    ) {
        let scale = ui.scale();
        let all = [self.cut.0, self.cut.1, self.cut.0 + self.cut.2, self.cut.1 + self.cut.3].map(|v| v as f32);
        let moved = |[x0, y0, x1, y1]: [f32; 4]| {
            let (x, y) = (self.by.0 as f32, self.by.1 as f32);
            [x0 + x, y0 + y, x1 + x, y1 + y]
        };
        let mut marks = Vec::new();
        for &pair in pairs {
            let (old, item) = match pair {
                Pair::Both(i, j) => (&old[i], &ui.plan()[j]),
                Pair::Gone(i) => {
                    let drew = held_by(&old[i], seen(old[i].layer)).iter();
                    marks.extend(drew.map(|&bounds| moved(share_of(touched(&old[i], bounds, scale), all))));
                    continue;
                }
                Pair::Come(j) => {
                    let item = &ui.plan()[j];
                    let draws = held_by(item, ui.layer_instances(item.layer).0).iter();
                    marks.extend(draws.map(|instance| touched(item, bounds(instance), scale)));
                    continue;
                }
            };
            let (was, is) = (seen(item.layer), ui.layer_instances(item.layer).0);
            if old != item {
                // Those that the call draws in one of the frames alone.
                let (drew, draws) = (range(old), range(item));
                let gone = drew.clone().filter(|i| !draws.contains(i)).filter_map(|i| was.get(i).copied());
                let come = draws.clone().filter(|i| !drew.contains(i)).filter_map(|i| is.get(i).map(bounds));
                marks.extend(gone.chain(come).map(|bounds| touched(item, bounds, scale)));
                continue;
            }
            let cut = share_of(cut(item, scale, size), all);
            if is_empty(cut) {
                continue;
            }
            for i in range(item).start..range(item).end.min(was.len().max(is.len())) {
                let there =
                    |bounds: Bounds| Some(share_of(touched(item, bounds, scale), cut)).filter(|b| !is_empty(*b));
                let before = was.get(i).copied().and_then(there);
                let now = is.get(i).map(bounds).and_then(there);
                if before.is_none() && now.is_none() {
                    continue;
                }
                match is.get(i).map_or(Fill::Uneven, |instance| fill(item, instance, cut, all, scale)) {
                    // Nothing of what is below it shows.
                    Fill::Opaque => marks.clear(),
                    Fill::Even => {}
                    Fill::Uneven => {
                        marks.extend(before.map(moved));
                        marks.extend(now);
                    }
                }
            }
        }
        for b in marks {
            mark(share_of(b, all));
        }
        // What came into the cut.
        let kept = self.kept().map_or([all[0]; 4], |k| [k.0, k.1, k.0 + k.2, k.1 + k.3].map(|v| v as f32));
        mark([all[0], all[1], all[2], kept[1]]);
        mark([all[0], kept[3], all[2], all[3]]);
        mark([all[0], all[1], kept[0], all[3]]);
        mark([kept[2], all[1], all[2], all[3]]);
    }
}

/// `by` logical pixels as device pixels, when they are whole.
fn pixels(by: f32, scale: f32) -> Option<i32> {
    let by = by * scale;
    ((by - by.round()).abs() < 0.01).then_some(by.round() as i32)
}

/// The instances that a call draws.
fn range(item: &DrawItem) -> Range<usize> {
    item.start as usize..item.start as usize + item.len as usize
}

/// The device pixels that an instance of `bounds` may colour through `item`.
fn touched(item: &DrawItem, bounds: Bounds, scale: f32) -> [f32; 4] {
    let drawn = bounds.through(item, scale);
    if is_empty(drawn) {
        return [0.; 4];
    }
    if item.is_turned() {
        return window(item, drawn, scale);
    }
    // A shape colours a pixel that it covers a part of, and none beside it.
    let [x0, y0, x1, y1] = on_device(item, drawn, scale);
    [(x0 + 0.01).floor(), (y0 + 0.01).floor(), (x1 - 0.01).ceil(), (y1 - 0.01).ceil()]
}

/// A box of a layer that is not turned, in device pixels.
fn on_device(item: &DrawItem, [x0, y0, x1, y1]: [f32; 4], scale: f32) -> [f32; 4] {
    let x = |v: f32| (item.offset.x + v * item.zoom) * scale;
    let y = |v: f32| (item.offset.y + v * item.zoom) * scale;
    [x(x0), y(y0), x(x1), y(y1)]
}

/// What `instance` does to the pixels `all`, through `item`, which is cut to `cut` of them.
fn fill(item: &DrawItem, instance: &Instance, cut: [f32; 4], all: [f32; 4], scale: f32) -> Fill {
    if instance.kind != KIND_QUAD || item.is_turned() || cut != all {
        return Fill::Uneven;
    }
    let holds = |b: [f32; 4]| {
        let b = on_device(item, b, scale);
        b[0] < all[0] + 0.01 && b[1] < all[1] + 0.01 && b[2] > all[2] - 0.01 && b[3] > all[3] - 0.01
    };
    let [x, y, w, h] = instance.rect;
    let inside = |dx: f32, dy: f32| holds([x + dx, y + dy, x + w - dx, y + h - dy]);
    let border = instance.border.max(0.);
    let corner = instance.data.into_iter().fold(border, f32::max);
    if !holds(instance.clip) || !(inside(border, corner) || inside(corner, border)) {
        return Fill::Uneven;
    }
    if instance.color >> 24 == 0xff && item.opacity == 1. { Fill::Opaque } else { Fill::Even }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Color, El, Slot, div, rgb, size};

    use super::*;
    use crate::damage::{Frame, Tracker};

    const SIZE: (usize, usize) = (320, 320);

    /// A row whose colour is in a layer of its own, as the text of a row is.
    fn row(n: usize) -> El {
        div().h(10.).layer().child(div().size_full().bg(rgb(0x102030 + n as u32)))
    }

    /// Lists whose rows are layers, `rows` of them from the row `first`, 10 pixels each, scrolled to `to`: what the
    /// tracker says of each after the one before. The room for the rows is that of all, as in a virtual list.
    fn rows_come_and_go(lists: &[(usize, usize, f32)], over: Option<El>) -> Vec<Frame> {
        let slot = Slot::default();
        let list = div().absolute().left(32.).top(32.).w(256.).h(256.).overflow_y_scroll().slot(&slot);
        let page = div().size_full().bg(Color::WHITE).child(list.child(div().h(1000.))).children(over);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 320.), 1., page);
        let list = slot.get().unwrap();
        let mut tracker = Tracker::new(0.5, true);
        let mut shown = 0..0;
        let mut frames = Vec::new();
        for &(first, rows, to) in lists {
            let next = first..first + rows;
            for _ in shown.clone().filter(|n| !next.contains(n)) {
                ui.remove(ui.children(list)[1]);
            }
            for n in next.clone().filter(|n| !shown.contains(n)) {
                ui.append(list, row(n).absolute().top(10. * n as f32).w_full());
            }
            shown = next;
            ui.prepare();
            ui.scroll_to(list, to);
            ui.prepare();
            frames.push(tracker.next(&ui, SIZE, [0; 2]));
        }
        frames
    }

    #[test]
    fn rows_that_come_and_go_leave_the_others_where_they_were_moved_to() {
        let frames = rows_come_and_go(&[(0, 27, 0.), (1, 27, 10.), (4, 27, 40.), (4, 27, 40.), (4, 28, 47.)], None);
        assert_eq!(frames[0], Frame::Whole);
        for (frame, by) in [(&frames[1], -10), (&frames[2], -30), (&frames[4], -7)] {
            let Frame::Scrolled(scroll, rects) = frame else { panic!("by {by}: {frame:?}") };
            assert_eq!(*scroll, Scroll { cut: (32, 32, 256, 256), by: (0, by) });
            assert_eq!(*rects, [(32, 256, 256, 32)], "by {by}");
        }
        assert_eq!(frames[3], Frame::Rects(vec![]));
    }

    #[test]
    fn a_list_that_went_on_by_more_rows_than_it_shows_is_drawn_whole() {
        let frames = rows_come_and_go(&[(0, 27, 0.), (40, 27, 400.)], None);
        assert_eq!(frames[1], Frame::Whole);
    }

    #[test]
    fn a_row_that_goes_from_the_middle_is_drawn_over_where_it_was_moved_to() {
        let slot = Slot::default();
        let list = div().absolute().left(32.).top(32.).w(256.).h(256.).overflow_y_scroll().slot(&slot);
        let page = div().size_full().bg(Color::WHITE).child(list.children((0..100).map(row)));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 320.), 1., page);
        let list = slot.get().unwrap();
        // It leaves its place empty.
        let row = ui.children(list)[12];
        ui.set_paint(ui.children(list)[11], |paint| paint.opacity = 1.);
        ui.prepare();
        let mut tracker = Tracker::new(0.5, true);
        tracker.next(&ui, SIZE, [0; 2]);
        ui.set_paint(row, |paint| paint.opacity = 0.);
        ui.scroll_to(list, 7.);
        ui.prepare();
        let Frame::Scrolled(_, rects) = tracker.next(&ui, SIZE, [0; 2]) else { panic!("it did not scroll") };
        // From 32 + 120 - 7 on, 10 pixels high.
        let has = |y: u32| rects.iter().any(|r| r.1 <= y && y < r.1 + r.3);
        assert!(has(145) && has(154) && has(287), "{rects:?}");
        assert!(!has(100) && !has(200), "{rects:?}");
    }

    /// A list of `height` pixels from (32, 32), in a box with this look, that is scrolled to `to`: what the tracker says.
    fn scrolled(height: f32, look: impl FnOnce(El) -> El, over: Option<El>, to: f32) -> Frame {
        let slot = Slot::default();
        let rows = (0..100).map(|n| div().h(10.).bg(rgb(0x102030 + n)));
        let list = div().size_full().overflow_y_scroll().slot(&slot).children(rows);
        let held = look(div().absolute().left(32.).top(32.).w(256.).h(height)).child(list);
        let page = div().size_full().bg(Color::WHITE).child(held).children(over);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 320.), 1., page);
        let mut tracker = Tracker::new(0.5, true);
        // A list scrolls once it has a layout.
        ui.prepare();
        ui.scroll_to(slot.get().unwrap(), 100.);
        ui.prepare();
        assert_eq!(tracker.next(&ui, SIZE, [0; 2]), Frame::Whole);
        ui.scroll_to(slot.get().unwrap(), to);
        ui.prepare();
        tracker.next(&ui, SIZE, [0; 2])
    }

    #[test]
    fn a_scrolled_list_is_moved_and_only_what_came_into_it_is_drawn() {
        for (to, by, strip) in [(107., -7, 256), (93., 7, 32), (164., -64, 224)] {
            let Frame::Scrolled(scroll, rects) = scrolled(256., |el| el, None, to) else { panic!("to {to}") };
            assert_eq!(scroll, Scroll { cut: (32, 32, 256, 256), by: (0, by) });
            let (_, top, _, height) = scroll.kept().unwrap();
            assert_eq!(height, 256 - by.unsigned_abs());
            assert_eq!(scroll.before((32, top)).1, (top as i32 - by) as u32);
            assert_eq!(rects, [(32, strip, 256, if by == -64 { 64 } else { 32 })], "to {to}");
        }
    }

    #[test]
    fn what_has_one_colour_in_the_whole_list_moves_with_it() {
        let looks: [fn(El) -> El; 3] = [
            |el| el.bg(rgb(0xff0000)).rounded(8.).p(8.),
            |el| el.bg(rgb(0xff0000)).border(2.).border_color(rgb(0x00ff00)),
            |el| {
                el.bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)).child(div().absolute().size_full().bg(rgb(0xffffff)))
            },
        ];
        for (index, look) in looks.into_iter().enumerate() {
            assert!(matches!(scrolled(256., look, None, 107.), Frame::Scrolled(..)), "look {index}");
        }
    }

    #[test]
    fn a_list_on_what_has_many_colours_is_drawn_again() {
        let looks: [fn(El) -> El; 2] = [
            |el| el.bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)),
            // The list reaches into the round corners.
            |el| el.bg(rgb(0xff0000)).rounded(8.),
        ];
        for (index, look) in looks.into_iter().enumerate() {
            assert_eq!(scrolled(256., look, None, 107.), Frame::Whole, "look {index}");
        }
    }

    #[test]
    fn what_lies_on_a_list_is_drawn_again_where_it_is_and_where_it_was_moved_to() {
        let badge = div().absolute().left(200.).top(128.).w(20.).h(20.).bg(rgb(0xff00ff));
        let Frame::Scrolled(_, rects) = scrolled(256., |el| el, Some(badge), 164.) else { panic!("it did not scroll") };
        // 64 pixels up from it, it itself, and what came in.
        let has = |x: u32, y: u32| rects.iter().any(|r| r.0 <= x && x < r.0 + r.2 && r.1 <= y && y < r.1 + r.3);
        assert!(has(200, 64) && has(200, 128) && has(40, 230), "{rects:?}");
        assert!(!has(40, 128) && !has(200, 180), "{rects:?}");
    }
}
