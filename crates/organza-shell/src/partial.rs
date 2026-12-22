//! Frames that are drawn over earlier ones, into buffers that take turns. See [`crate::damage`].

use std::collections::VecDeque;
use std::iter;

use organza::Ui;

use crate::damage::{Frame, Px, Tracker};

/// What the buffers that are drawn in turn hold.
pub struct Partial {
    tracker: Tracker,
    /// The frames that the next buffer was not drawn with, the last one first.
    missed: VecDeque<Frame>,
    max_share: f32,
}

/// What to draw of a frame.
pub struct Changes {
    /// The pixels to draw into the next buffer. `None`: all of them.
    pub draw: Option<Vec<Px>>,
    /// The pixels that differ from the last frame. `None`: any may.
    pub new: Option<Vec<Px>>,
}

impl Partial {
    /// For `buffers` that were not drawn yet. A frame is drawn whole when more than `max_share`
    /// of it changed: [`crate::damage::MAX_SHARE`], but for a test that draws small pages.
    pub fn new(buffers: u32, max_share: f32) -> Partial {
        let missed = (1..buffers).map(|_| Frame::Whole).collect();
        Partial { tracker: Tracker::new(max_share), missed, max_share }
    }

    /// Where the instances of the last frame lie.
    pub fn tracker(&self) -> &Tracker {
        &self.tracker
    }

    /// What to draw of `ui` into the next buffer, of `size`. `state` sums up what else the
    /// pixels come from: when it changes, all of them do.
    pub fn next(&mut self, ui: &Ui, size: (usize, usize), state: [u64; 2]) -> Changes {
        let frame = self.tracker.next(ui, size, state);
        let most = self.max_share * size.0 as f32 * size.1 as f32;
        let draw = iter::once(&frame)
            .chain(&self.missed)
            .try_fold(Vec::new(), |all, frame| match frame {
                Frame::Whole => None,
                Frame::Rects(rects) => Some(with(all, rects)),
            })
            .filter(|rects| {
                self.missed.is_empty() || rects.iter().map(|r| r.2 as f32 * r.3 as f32).sum::<f32>() <= most
            });
        let new = match &frame {
            Frame::Whole => None,
            Frame::Rects(rects) => Some(rects.clone()),
        };
        self.missed.push_front(frame);
        self.missed.pop_back();
        Changes { draw, new }
    }
}

/// `all` and `rects`, less those that lie in another.
fn with(mut all: Vec<Px>, rects: &[Px]) -> Vec<Px> {
    let holds = |a: &Px, b: &Px| a.0 <= b.0 && a.1 <= b.1 && a.0 + a.2 >= b.0 + b.2 && a.1 + a.3 >= b.1 + b.3;
    for rect in rects {
        if !all.iter().any(|a| holds(a, rect)) {
            all.retain(|a| !holds(rect, a));
            all.push(*rect);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Slot, div, rgb, size};

    use super::*;

    #[test]
    fn a_rectangle_inside_of_another_is_drawn_once() {
        let all = with(vec![(0, 0, 32, 32), (64, 0, 32, 32)], &[(0, 0, 64, 32), (70, 8, 8, 8), (0, 96, 32, 32)]);
        assert_eq!(all, [(64, 0, 32, 32), (0, 0, 64, 32), (0, 96, 32, 32)]);
    }

    #[test]
    fn a_buffer_gets_what_changed_since_it_was_drawn_itself() {
        let boxes: [Slot; 2] = Default::default();
        let at =
            |slot: &Slot, left: f32| div().absolute().left(left).top(0.).w(20.).h(20.).bg(rgb(0x808080)).slot(slot);
        let page = div().size_full().child(at(&boxes[0], 0.)).child(at(&boxes[1], 256.));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 320.), 1., page);
        let mut partial = Partial::new(2, 0.6);
        let mut next = |change: Option<usize>, colour: u32| {
            if let Some(index) = change {
                ui.set_bg(boxes[index].get().unwrap(), rgb(colour));
            }
            ui.prepare();
            partial.next(&ui, (320, 320), [0; 2])
        };
        assert!(next(None, 0).draw.is_none(), "nothing was drawn yet");
        let first = next(Some(0), 0x102030);
        assert!(first.draw.is_none(), "the second buffer holds nothing");
        assert_eq!(first.new.map(|rects| rects.len()), Some(1));
        let second = next(Some(1), 0x102030);
        assert_eq!(second.draw.map(|rects| rects.len()), Some(2), "the change that this buffer missed as well");
        assert_eq!(second.new.map(|rects| rects.len()), Some(1));
        next(None, 0);
        let rest = next(None, 0);
        assert_eq!((rest.draw, rest.new), (Some(Vec::new()), Some(Vec::new())));
    }
}
