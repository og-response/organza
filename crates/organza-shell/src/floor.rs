//! What of a page nobody sees, as an opaque box lies over it: a part of a frame that lies in such a
//! box is drawn from the box on, and the clear draws the box itself.

use organza::Ui;
use organza::scene::{DrawItem, Instance, KIND_QUAD};

use crate::calls::{clamp_range, device_clip, meet};
use crate::damage::Px;

/// The sides, in device pixels, that a box needs to be worth a look at each part of a frame.
const LARGE: u32 = 64;
/// The device pixels of a part that are worth draw calls of their own: a square of 256.
const WORTH: u64 = 256 * 256;
/// The most parts that a rectangle is cut into.
const MOST: usize = 24;

/// A large opaque box of one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floor {
    /// The index of its call in the plan.
    pub item: usize,
    /// The index of its instance in the layer.
    pub instance: u32,
    /// Its colour, as [`Instance::color`] has it.
    pub colour: u32,
    /// The device pixels that have this colour alone, once the box is drawn.
    inside: Px,
}

impl Floor {
    /// The range of instances from `(start, len)` of the call at `index` of the plan that lie over the floor.
    pub fn over(&self, index: usize, (start, len): (u32, u32)) -> (u32, u32) {
        if index != self.item {
            return if index < self.item { (start, 0) } else { (start, len) };
        }
        let end = start + len;
        let first = (self.instance + 1).clamp(start, end);
        (first, end - first)
    }
}

/// The large opaque boxes of a page, whose memory is used again for the next frame.
#[derive(Debug, Default)]
pub struct Floors(Vec<Floor>);

impl Floors {
    /// Finds those of the plan of `ui`, for a target of `size` device pixels.
    pub fn find(&mut self, ui: &Ui, size: (usize, usize)) {
        self.0.clear();
        for (index, item) in ui.plan().iter().enumerate() {
            let one_colour = item.image.is_none() && item.blur.is_none() && item.shader.is_none();
            if !one_colour || item.opacity != 1. || item.is_turned() {
                continue;
            }
            let Some(clip) = whole(item, ui.scale(), size) else { continue };
            let instances = ui.layer_instances(item.layer).0;
            let Some((start, len)) = clamp_range(item.start, item.len, instances.len() as u32) else { continue };
            for (instance, number) in instances[start as usize..].iter().zip(start..start + len) {
                if instance.kind != KIND_QUAD || instance.color >> 24 != 0xff {
                    continue;
                }
                let inside = middle(instance, item, ui.scale()).and_then(|middle| meet(middle, clip));
                if let Some(inside) = inside.filter(|r| r.2 >= LARGE && r.3 >= LARGE) {
                    self.0.push(Floor { item: index, instance: number, colour: instance.color, inside });
                }
            }
        }
    }

    /// The uppermost box that all of `rect` lies in.
    fn under(&self, rect: Px) -> Option<Floor> {
        self.0.iter().rfind(|floor| meet(floor.inside, rect) == Some(rect)).copied()
    }

    /// Adds `rect` to `parts`, cut into parts, each with the floor that it is drawn from: no part lies in another, and together they
    /// are `rect`. With `cuts` a floor that lies under a large share of `rect` makes a part of its own, which costs draw
    /// calls and saves pixels: right where the CPU shades them. Else `rect` stays whole.
    pub fn cut(&self, rect: Px, cuts: bool, parts: &mut Vec<(Px, Option<Floor>)>) {
        let first = parts.len();
        parts.push((rect, None));
        let worth = |cut: &Px| u64::from(cut.2) * u64::from(cut.3) >= WORTH;
        for floor in self.0.iter().rev().filter(|_| cuts) {
            for at in first..parts.len() {
                let (part, None) = parts[at] else { continue };
                let Some(cut) = meet(floor.inside, part).filter(worth) else { continue };
                if parts.len() + 4 > first + MOST {
                    break;
                }
                parts[at] = (cut, Some(*floor));
                parts.extend(around(part, cut).into_iter().filter(|r| r.2 > 0 && r.3 > 0).map(|r| (r, None)));
            }
        }
        for (part, floor) in &mut parts[first..] {
            *floor = floor.or_else(|| self.under(*part));
        }
    }
}

/// What `part` has above, below, left and right of `cut`, which lies in it.
fn around(part: Px, cut: Px) -> [Px; 4] {
    let (bottom, right) = (cut.1 + cut.3, cut.0 + cut.2);
    [
        (part.0, part.1, part.2, cut.1 - part.1),
        (part.0, bottom, part.2, part.1 + part.3 - bottom),
        (part.0, cut.1, cut.0 - part.0, cut.3),
        (right, cut.1, part.0 + part.2 - right, cut.3),
    ]
}

/// The device pixels that the clip of `item` leaves whole.
fn whole(item: &DrawItem, scale: f32, size: (usize, usize)) -> Option<Px> {
    let clip = item.clip;
    let middle = pixels([clip.x, clip.y, clip.right(), clip.bottom()].map(|v| v * scale))?;
    meet(device_clip(clip, scale, size)?, middle)
}

/// The device pixels of a box that have its fill alone: no border, no corner, and no pixel that an edge crosses.
fn middle(instance: &Instance, item: &DrawItem, scale: f32) -> Option<Px> {
    let inset = instance.data.iter().fold(instance.border, |most, &corner| most.max(corner));
    let [x, y, w, h] = instance.rect;
    let [left, top, right, bottom] = instance.clip;
    let edges = [(x + inset).max(left), (y + inset).max(top), (x + w - inset).min(right), (y + h - inset).min(bottom)];
    let offset = [item.offset.x, item.offset.y, item.offset.x, item.offset.y];
    pixels(std::array::from_fn(|side| (offset[side] + edges[side] * item.zoom) * scale))
}

/// The whole pixels between the edges left, top, right and bottom.
fn pixels([x0, y0, x1, y1]: [f32; 4]) -> Option<Px> {
    // A hair of a pixel, which the numbers of a large window are rounded by.
    const HAIR: f32 = 1. / 64.;
    let [x0, y0] = [x0, y0].map(|v| (v - HAIR).ceil().max(0.) as u32);
    let [x1, y1] = [x1, y1].map(|v| (v + HAIR).floor().max(0.) as u32);
    (x1 > x0 && y1 > y0).then(|| (x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{El, div, rgb, size};

    use super::*;

    fn floors(page: El, scale: f32) -> Floors {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), scale, page);
        ui.prepare();
        let mut floors = Floors::default();
        floors.find(&ui, ((400. * scale) as usize, (300. * scale) as usize));
        floors
    }

    fn card() -> El {
        div().absolute().left(20.).top(30.).w(200.).h(150.).bg(rgb(0x102030))
    }

    #[test]
    fn a_part_inside_of_a_card_starts_from_the_uppermost_one() {
        let inner = div().absolute().left(50.).top(40.).w(100.).h(80.).bg(rgb(0x405060));
        let page = div().size_full().bg(rgb(0xffffff)).child(card().rounded(10.).border(1.).child(inner));
        let floors = floors(page, 2.);
        let colour = |rect| floors.under(rect).map(|floor| floor.colour);
        assert_eq!(colour((60, 80, 40, 40)), Some(0xff30_2010));
        assert_eq!(colour((160, 160, 50, 50)), Some(0xff60_5040), "in the box on the card");
        assert_eq!(colour((130, 130, 50, 50)), Some(0xff30_2010), "over the edge of that box");
        assert_eq!(colour((40, 60, 40, 40)), Some(0xffff_ffff), "the corner of the card shows the page");
        assert_eq!(colour((0, 0, 900, 40)), None, "past the window");
    }

    #[test]
    fn the_parts_of_a_rectangle_are_all_of_it_and_share_nothing() {
        let boxes = [(0., 0., 180., 300.), (190., 20., 140., 250.), (200., 30., 100., 200.), (335., 20., 60., 250.)];
        let page = boxes.into_iter().fold(div().size_full().bg(rgb(0xffffff).opacity(0.5)), |page, (x, y, w, h)| {
            page.child(div().absolute().left(x).top(y).w(w).h(h).rounded(8.).bg(rgb(0x102030)))
        });
        let floors = floors(page, 3.);
        let mut parts = Vec::new();
        for rect in [(0, 0, 1200, 900), (100, 100, 900, 500), (590, 70, 300, 300), (0, 0, 20, 20)] {
            parts.clear();
            floors.cut(rect, true, &mut parts);
            let area: u32 = parts.iter().map(|(r, _)| r.2 * r.3).sum();
            assert_eq!(area, rect.2 * rect.3, "{rect:?}");
            for (i, (a, floor)) in parts.iter().enumerate() {
                assert_eq!(meet(*a, rect), Some(*a));
                assert!(parts[i + 1..].iter().all(|(b, _)| meet(*a, *b).is_none()), "{rect:?}: {parts:?}");
                assert!(floor.is_none_or(|floor| meet(floor.inside, *a) == Some(*a)));
            }
            parts.clear();
            floors.cut(rect, false, &mut parts);
            assert_eq!(parts.len(), 1);
        }
        parts.clear();
        floors.cut((0, 0, 1200, 900), true, &mut parts);
        assert!(parts.iter().filter(|(_, floor)| floor.is_some()).count() >= 3);
    }

    #[test]
    fn what_lets_something_through_is_no_floor() {
        for card in [
            card().bg(rgb(0x102030).opacity(0.9)),
            card().opacity(0.5),
            card().rotate(3.),
            card().w(30.),
            card().bg(rgb(0x102030).opacity(0.)).bg_gradient(0., rgb(0), rgb(0xffffff)),
        ] {
            assert_eq!(floors(div().size_full().child(card), 1.).under((60, 70, 10, 10)), None);
        }
    }

    #[test]
    fn a_pixel_that_an_edge_or_a_clip_crosses_is_not_inside() {
        let rect = |x: f32, w: f32| div().absolute().left(x).top(0.).w(w).h(100.);
        let page = div().size_full().child(rect(10.4, 100.2).bg(rgb(0x102030)));
        let inside = |floors: &Floors| floors.0.iter().map(|floor| floor.inside).collect::<Vec<_>>();
        assert!(inside(&floors(page, 1.)).iter().all(|r| r.0 >= 10 && r.0 + r.2 <= 111));
        let cut = rect(0., 90.).overflow_hidden().child(rect(-10., 200.).bg(rgb(0x102030)));
        assert_eq!(inside(&floors(div().size_full().child(cut), 1.)), [(0, 0, 90, 100)]);
    }

    #[test]
    fn only_what_lies_over_the_floor_is_left_of_a_call() {
        let floor = Floor { item: 2, instance: 5, colour: 0, inside: (0, 0, 1, 1) };
        assert_eq!(floor.over(1, (0, 9)).1, 0);
        assert_eq!(floor.over(2, (3, 9)), (6, 6));
        assert_eq!(floor.over(2, (5, 1)).1, 0);
        assert_eq!(floor.over(3, (0, 9)), (0, 9));
    }
}
