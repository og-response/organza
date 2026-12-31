//! Frames that are drawn over earlier ones, into buffers that take turns. See [`crate::damage`].

use std::collections::VecDeque;
use std::iter;

use organza::Ui;
use organza::scene::DrawItem;

use crate::around::Around;
use crate::blur;
use crate::damage::{Frame, MAX_SHARE, Px, Tracker};

/// How the pixels that changed are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// In a few rectangles, each with only what lies in it: for a device whose pixels the CPU shades.
    Pieces,
    /// As `Pieces`, with [`Changes::copy`]: all that the last frame has comes from its buffer,
    /// scrolled pixels too. For such a device whose buffers can be read once they were shown.
    Copies,
    /// In one rectangle around all of them, with every call that reaches into it: for a GPU. It
    /// shades a pixel in no time, while the CPU takes longer to say a second time what to draw.
    Around,
}

impl How {
    /// The one that costs less for the buffers of a window, or for pictures, on a device whose
    /// pixels the CPU shades, or on a GPU. `reads`: whether the buffer of the last frame can be read.
    pub fn best(is_software: bool, reads: bool) -> How {
        match (is_software, reads) {
            (true, true) => How::Copies,
            (true, false) => How::Pieces,
            (false, _) => How::Around,
        }
    }

    /// The share of a frame above which it is drawn whole. One rectangle costs
    /// no more than a whole frame, unless it nearly is one.
    pub fn max_share(self) -> f32 {
        match self {
            How::Pieces | How::Copies => MAX_SHARE,
            How::Around => 0.9,
        }
    }
}

/// What a renderer draws of its frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Redraw {
    /// All of each.
    Whole,
    /// What changed, in the way that is best for the device. A test names the way, and
    /// the share of a frame above which it is drawn whole, as its pages are small.
    Changes(Option<(How, f32)>),
}

impl Redraw {
    /// What follows the frames in `buffers` that a device draws in turn, for which `how` is
    /// the best way. `None` when each frame is drawn whole.
    pub fn follow(self, buffers: usize, how: How) -> Option<Partial> {
        let Redraw::Changes(way) = self else { return None };
        let (how, max_share) = way.unwrap_or((how, how.max_share()));
        Some(Partial::new(buffers, how, max_share))
    }
}

/// The part of a frame that is drawn, over what the target holds.
#[derive(Clone, Copy)]
pub struct Damage<'a> {
    /// The rectangles that are cleared and drawn anew.
    pub rects: &'a [Px],
    partial: &'a Partial,
}

impl Damage<'_> {
    /// The instances from `range` that `item` has to draw for `rect`, as (first, end), or `None` for none.
    pub fn reach(&self, item: &DrawItem, scale: f32, rect: Px, range: (u32, u32)) -> Option<(u32, u32)> {
        match &self.partial.follows {
            Follows::Pieces(tracker) => tracker.reach(item, scale, rect, range, &[]),
            Follows::Around(_) => Some(range),
        }
    }
}

/// What finds the changes of a frame, for each [`How`].
enum Follows {
    Pieces(Tracker),
    Around(Around),
}

/// What the buffers that are drawn in turn hold.
pub struct Partial {
    how: How,
    follows: Follows,
    /// The last frames, the newest first: what a buffer missed that was drawn before them.
    last: VecDeque<Frame>,
    /// How many of them are kept.
    kept: usize,
    max_share: f32,
}

/// Pixels that a buffer takes from that of the last frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy {
    /// Where they go.
    pub to: Px,
    /// Where `to` starts in the last frame.
    pub from: (u32, u32),
}

/// What to draw of a frame.
#[derive(Debug, Default)]
pub struct Changes {
    /// What to copy from the buffer of the last frame, before anything is drawn. Empty but for [`How::Copies`].
    pub copy: Vec<Copy>,
    /// The pixels to draw into the next buffer. `None`: all of them.
    pub draw: Option<Vec<Px>>,
    /// The pixels that differ from the last frame. `None`: any may.
    pub new: Option<Vec<Px>>,
}

impl Partial {
    /// For `buffers` buffers. A frame is drawn whole when more than `max_share`
    /// of it changed: [`How::max_share`], but for a test that draws small pages.
    pub fn new(buffers: usize, how: How, max_share: f32) -> Partial {
        let follows = match how {
            How::Pieces | How::Copies => Follows::Pieces(Tracker::new(max_share, how == How::Copies)),
            How::Around => Follows::Around(Around::default()),
        };
        Partial { how, follows, last: VecDeque::new(), kept: buffers - 1, max_share }
    }

    /// The part to draw of the frame that this was last asked about, whose `rects` are [`Changes::draw`].
    pub fn damage<'a>(&'a self, rects: &'a [Px]) -> Damage<'a> {
        Damage { rects, partial: self }
    }

    /// Forgets the frames: the next one is drawn whole. Its memory is given back.
    pub fn forget(&mut self) {
        *self = Partial::new(self.kept + 1, self.how, self.max_share);
    }

    /// What to draw of `ui` into a buffer of `size`, which holds the frame `age` before this one:
    /// 1 is the last frame, and `None` a buffer that holds nothing. `state` sums up what else the
    /// pixels come from: when it changes, all of them do.
    pub fn next(&mut self, ui: &Ui, size: (usize, usize), state: [u64; 2], age: Option<usize>) -> Changes {
        let most = self.max_share * size.0 as f32 * size.1 as f32;
        let area = |rects: &[Px]| rects.iter().map(|r| r.2 as f32 * r.3 as f32).sum::<f32>();
        let mut frame = match &mut self.follows {
            Follows::Pieces(tracker) => tracker.next(ui, size, state),
            Follows::Around(changes) => match changes.next(ui, size, state) {
                Some((_, _, 0, _) | (_, _, _, 0)) => Frame::Rects(Vec::new()),
                Some(rect) => Frame::Rects(vec![rect]),
                None => Frame::Whole,
            },
        };
        if let Frame::Rects(rects) = &mut frame
            && blur::grow(rects, ui, size)
            && area(rects) > most
        {
            frame = Frame::Whole;
        }
        if self.how == How::Copies {
            return self.over_the_last(frame, size, age);
        }
        let missed = age.map(|age| age - 1).filter(|&missed| missed <= self.last.len());
        let draw = missed
            .and_then(|missed| {
                iter::once(&frame).chain(self.last.iter().take(missed)).try_fold(Vec::new(), |all, frame| match frame {
                    Frame::Rects(rects) => Some(with(all, rects)),
                    Frame::Whole | Frame::Scrolled(..) => None,
                })
            })
            .map(|rects| if self.how == How::Around { around(&rects).into_iter().collect() } else { rects })
            .map(|mut rects| {
                // What an older frame changed may lie under a blur that came since.
                blur::grow(&mut rects, ui, size);
                rects
            })
            .filter(|rects| {
                let pieces_of_one = self.how == How::Pieces && missed == Some(0);
                pieces_of_one || area(rects) <= most
            });
        let new = match &frame {
            Frame::Rects(rects) => Some(rects.clone()),
            Frame::Whole | Frame::Scrolled(..) => None,
        };
        self.last.push_front(frame);
        self.last.truncate(self.kept);
        Changes { copy: Vec::new(), draw, new }
    }

    /// As [`Partial::next`], for a buffer that takes what it missed from that of the last frame.
    fn over_the_last(&mut self, frame: Frame, size: (usize, usize), age: Option<usize>) -> Changes {
        let all = vec![(0, 0, size.0 as u32, size.1 as u32)];
        let (scroll, draw) = match frame {
            Frame::Scrolled(scroll, rects) => (Some(scroll), Some(rects)),
            Frame::Rects(rects) => (None, Some(rects)),
            Frame::Whole => (None, None),
        };
        // Without a last frame there is nothing to copy.
        let draw = draw.filter(|_| !self.last.is_empty());
        let mut copy = Vec::new();
        if draw.is_some() {
            let missed = age.map(|age| age - 1).filter(|&missed| missed <= self.last.len());
            let missed = missed.and_then(|missed| {
                self.last.iter().take(missed).try_fold(Vec::new(), |all, frame| match frame {
                    Frame::Rects(rects) => Some(with(all, rects)),
                    Frame::Whole | Frame::Scrolled(..) => None,
                })
            });
            let same = missed.unwrap_or(all).into_iter().map(|to| Copy { to, from: (to.0, to.1) });
            // What the scroll writes needs no other pixels before.
            copy.extend(same.filter(|same| scroll.is_none_or(|scroll| !holds(&scroll.cut, &same.to))));
            let moved = scroll.and_then(|scroll| Some((scroll, scroll.kept()?)));
            copy.extend(moved.map(|(scroll, to)| Copy { to, from: scroll.before((to.0, to.1)) }));
        }
        let new = draw.clone().map(|rects| with(rects, scroll.map(|scroll| scroll.cut).as_slice()));
        self.last.push_front(new.clone().map_or(Frame::Whole, Frame::Rects));
        self.last.truncate(self.kept);
        Changes { copy, draw, new }
    }
}

/// The rectangle around `rects`, or `None` around none.
fn around(rects: &[Px]) -> Option<Px> {
    let end = |r: &Px| (r.0 + r.2, r.1 + r.3);
    rects.iter().copied().reduce(|a, b| {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        let (right, bottom) = (end(&a).0.max(end(&b).0), end(&a).1.max(end(&b).1));
        (x, y, right - x, bottom - y)
    })
}

/// Whether `b` lies in `a`.
fn holds(a: &Px, b: &Px) -> bool {
    a.0 <= b.0 && a.1 <= b.1 && a.0 + a.2 >= b.0 + b.2 && a.1 + a.3 >= b.1 + b.3
}

/// `all` and `rects`, less those that lie in another.
fn with(mut all: Vec<Px>, rects: &[Px]) -> Vec<Px> {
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
    fn one_rectangle_goes_around_all() {
        assert_eq!(around(&[(32, 0, 32, 32), (0, 64, 8, 8), (40, 8, 8, 8)]), Some((0, 0, 64, 72)));
        assert_eq!(around(&[]), None);
    }

    #[test]
    fn a_buffer_gets_what_changed_since_it_was_drawn_itself() {
        for how in [How::Pieces, How::Around] {
            changes_since(how);
        }
    }

    fn changes_since(how: How) {
        let boxes: [Slot; 2] = Default::default();
        let at =
            |slot: &Slot, left: f32| div().absolute().left(left).top(0.).w(20.).h(20.).bg(rgb(0x808080)).slot(slot);
        let page = div().size_full().child(at(&boxes[0], 0.)).child(at(&boxes[1], 256.));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 320.), 1., page);
        let mut partial = Partial::new(2, how, 0.6);
        let mut next = |change: Option<usize>, colour: u32, age: Option<usize>| {
            if let Some(index) = change {
                ui.set_bg(boxes[index].get().unwrap(), rgb(colour));
            }
            ui.prepare();
            partial.next(&ui, (320, 320), [0; 2], age)
        };
        assert!(next(None, 0, None).draw.is_none(), "nothing was drawn yet");
        let first = next(Some(0), 0x102030, None);
        assert!(first.draw.is_none(), "the second buffer holds nothing");
        assert_eq!(first.new.map(|rects| rects.len()), Some(1));
        let second = next(Some(1), 0x102030, Some(2));
        // The box around both reaches over the page, and is as high as they are with a margin.
        let both = if how == How::Pieces { 2 } else { 1 };
        let drawn = second.draw.unwrap();
        assert_eq!(drawn.len(), both, "the change that this buffer missed as well");
        let across = around(&drawn).unwrap();
        assert!(across.0 == 0 && across.2 >= 276 && across.1 == 0 && (20..=32).contains(&across.3), "{across:?}");
        assert_eq!(second.new.map(|rects| rects.len()), Some(1));
        next(None, 0, Some(2));
        let rest = next(None, 0, Some(2));
        assert_eq!((rest.draw, rest.new), (Some(Vec::new()), Some(Vec::new())));
        assert!(next(Some(0), 0x405060, Some(3)).draw.is_none(), "a buffer that missed more frames than are kept");
        assert_eq!(next(None, 0, Some(1)).draw, Some(Vec::new()), "the buffer of the last frame");
    }
}
