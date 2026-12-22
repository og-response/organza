//! Frames that are drawn over earlier ones, only where they differ, for a
//! device whose pixels the CPU shades. See [`organza_shell::damage`].

use std::collections::VecDeque;
use std::iter;

use organza::Ui;
use organza_shell::damage::{Frame, MAX_SHARE, Tracker};

use super::calls::Px;
use super::gpu::Gpu;
use super::painter::Damage;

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
    /// For `buffers` that were not drawn yet.
    pub fn new(buffers: u32) -> Partial {
        // The tests draw small pages, where most changes cover more than a small share: they check
        // the pixels of partial frames, so they let more frames be partial.
        let max_share = if cfg!(test) { 0.6 } else { MAX_SHARE };
        let missed = (1..buffers).map(|_| Frame::Whole).collect();
        Partial { tracker: Tracker::new(max_share), missed, max_share }
    }

    /// The same if only the pixels that changed are to be drawn: as `setting` says, or on a
    /// device whose pixels the CPU shades.
    pub fn wanted(setting: Option<bool>, gpu: &Gpu, buffers: u32) -> Option<Partial> {
        setting.unwrap_or(gpu.software).then(|| Partial::new(buffers))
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

/// The `rects` to draw of the frame that `partial` was last asked about. `None`: all of it.
pub fn damage<'a>(partial: Option<&'a Partial>, rects: Option<&'a [Px]>) -> Option<Damage<'a>> {
    Some(Damage { rects: rects?, tracker: &partial?.tracker })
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
    use super::*;

    #[test]
    fn a_rectangle_inside_of_another_is_drawn_once() {
        let all = with(vec![(0, 0, 32, 32), (64, 0, 32, 32)], &[(0, 0, 64, 32), (70, 8, 8, 8), (0, 96, 32, 32)]);
        assert_eq!(all, [(64, 0, 32, 32), (0, 0, 64, 32), (0, 96, 32, 32)]);
    }
}
