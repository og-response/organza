//! What the instances of a layer cover and need, a block of them at a time.
//! A draw call leaves out the blocks its clip hides, so rows scrolled out of
//! view cost the GPU no vertices, and each run of the blocks left is drawn by
//! the smallest shader that holds its kinds.

use organza::scene::{Instance, KIND_ARC, KIND_POLY4, KIND_QUAD, KIND_SEGMENT};

/// How many instances a block holds. Smaller blocks fit the clip more closely,
/// and each costs a test in every frame.
pub(crate) const BLOCK: u32 = 16;

/// The hidden blocks between two in view that are drawn along with them: the
/// vertices of these cost the GPU no more than a draw call of its own.
const GAP: usize = 4;

/// What one block of instances covers and holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Block {
    /// Left, top, right and bottom in layer coordinates. A stroke, a polygon
    /// and an arc reach one device pixel further. Left is past right in a
    /// block that shows nothing.
    pub(crate) bounds: [f32; 4],
    /// The kinds of its instances, one bit each, as the renderer numbers them.
    pub(crate) kinds: u32,
}

/// The bounds of nothing. They grow with [`join`].
const NOTHING: [f32; 4] = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];

impl Block {
    /// A block that holds nothing yet.
    pub(crate) const EMPTY: Block = Block { bounds: NOTHING, kinds: 0 };

    /// The block of `instances`, which hold `kinds`.
    pub(crate) fn of(instances: &[Instance], kinds: u32) -> Block {
        Block { bounds: instances.iter().fold(NOTHING, |all, i| join(all, bounds(i))), kinds }
    }
}

/// The rectangle around two.
fn join(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// What `instance` covers, as [`Block::bounds`] has it. The shader's `vs` says the same.
pub(crate) fn bounds(instance: &Instance) -> [f32; 4] {
    let ([x, y, w, h], data) = (instance.rect, instance.data);
    match instance.kind {
        // The place of a hover fill, which shows nothing until then.
        KIND_QUAD if instance.color == 0 && (instance.border <= 0. || instance.border_color == 0) => NOTHING,
        KIND_SEGMENT => {
            let r = data[0];
            [x.min(w) - r, y.min(h) - r, x.max(w) + r, y.max(h) + r]
        }
        KIND_POLY4 => join([x.min(w), y.min(h), x.max(w), y.max(h)], {
            let [x, y, w, h] = data;
            [x.min(w), y.min(h), x.max(w), y.max(h)]
        }),
        KIND_ARC => {
            let r = w + h;
            [x - r, y - r, x + r, y + r]
        }
        _ => {
            // The clip cuts these at whole pixels, so nothing shows where the two do not meet.
            let clip = instance.clip;
            let cut = [x.max(clip[0]), y.max(clip[1]), (x + w).min(clip[2]), (y + h).min(clip[3])];
            if cut[0] > cut[2] || cut[1] > cut[3] { NOTHING } else { cut }
        }
    }
}

/// The part of a layer that a draw call can show.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View([f32; 4]);

impl View {
    /// Everything, for a call whose clip does not lie along the layer.
    pub(crate) const ALL: View = View([f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY]);

    /// The view through `scissor`, which is left, top, right and bottom in
    /// device pixels, of a layer that is scaled by `zoom` and moved by `offset`.
    pub(crate) fn new(scissor: [usize; 4], scale: f32, offset: [f32; 2], zoom: f32) -> View {
        // Not a number is no view either.
        if zoom.is_nan() || zoom <= 0. {
            return View::ALL;
        }
        let edge = |at: usize, axis: usize, side: f32| {
            let window = at as f32 / scale;
            // Two device pixels for smoothed edges, and what the sums here and in the shader round off.
            let slack = 2. / scale + 8. * f32::EPSILON * (window.abs() + offset[axis].abs());
            (window - offset[axis] + side * slack) / zoom
        };
        let [x0, y0, x1, y1] = scissor;
        View([edge(x0, 0, -1.), edge(y0, 1, -1.), edge(x1, 0, 1.), edge(y1, 1, 1.)])
    }

    /// Whether nothing of `bounds` is in view.
    pub(crate) fn hides(&self, bounds: [f32; 4]) -> bool {
        let [left, top, right, bottom] = self.0;
        bounds[2] < left || bounds[0] > right || bounds[3] < top || bounds[1] > bottom
    }
}

/// Cuts the instances from `start` to `end` into the runs a draw call each
/// draws, in order: the first instance, the number of them and their kinds. A
/// run holds no more than [`GAP`] blocks in a row that `view` hides, and
/// `pipeline` gives the same number for the kinds of all its other blocks.
pub(crate) fn runs(
    blocks: &[Block],
    (start, end): (u32, u32),
    view: View,
    pipeline: impl Fn(u32) -> usize,
) -> impl Iterator<Item = (u32, u32, u32)> {
    let last = end.div_ceil(BLOCK) as usize;
    let mut at = (start / BLOCK) as usize;
    std::iter::from_fn(move || {
        let shown = |at: &usize| !view.hides(blocks[*at].bounds);
        let first = (at..last).find(shown)?;
        let (mut kinds, wanted) = (blocks[first].kinds, pipeline(blocks[first].kinds));
        let mut past = first + 1;
        while let Some(next) = (past..last.min(past + GAP + 1)).find(shown) {
            if pipeline(blocks[next].kinds) != wanted {
                break;
            }
            kinds |= blocks[next].kinds;
            past = next + 1;
        }
        at = past;
        let (from, to) = (start.max(first as u32 * BLOCK), end.min(past as u32 * BLOCK));
        Some((from, to - from, kinds))
    })
}

#[cfg(test)]
mod tests {
    use organza::scene::{KIND_GLYPH, NO_CLIP};

    use super::*;

    fn instance(kind: u32, rect: [f32; 4], data: [f32; 4]) -> Instance {
        Instance { rect, data, clip: NO_CLIP, color: 0xff00_0000, border_color: 0, border: 0., kind }
    }

    #[test]
    fn the_bounds_hold_what_each_kind_covers() {
        let of = |kind, rect, data| bounds(&instance(kind, rect, data));
        assert_eq!(of(KIND_GLYPH, [10., 20., 5., 8.], [0.; 4]), [10., 20., 15., 28.]);
        assert_eq!(of(KIND_SEGMENT, [30., 5., 10., 40.], [2., 0., 0., 0.]), [8., 3., 32., 42.], "from right to left");
        assert_eq!(of(KIND_POLY4, [5., 5., 9., 1.], [20., 7., 2., 30.]), [2., 1., 20., 30.]);
        assert_eq!(of(KIND_ARC, [50., 60., 10., 2.], [0., 1., 0., 0.]), [38., 48., 62., 72.]);
    }

    #[test]
    fn a_box_that_shows_nothing_covers_nothing() {
        let quad = instance(KIND_QUAD, [10., 20., 5., 8.], [0.; 4]);
        assert_eq!(bounds(&Instance { color: 0, ..quad }), NOTHING, "the place of a hover fill");
        assert_eq!(bounds(&Instance { color: 0, border: 1., ..quad }), NOTHING, "a border with no colour");
        assert_eq!(bounds(&Instance { color: 0, border: 1., border_color: 1, ..quad }), [10., 20., 15., 28.]);
        assert_eq!(bounds(&Instance { clip: [12., 0., 13., 99.], ..quad }), [12., 20., 13., 28.], "cut by its clip");
        assert_eq!(bounds(&Instance { clip: [0., 0., 99., 19.], ..quad }), NOTHING, "outside its clip");
        assert_eq!(Block::of(&[Instance { color: 0, ..quad }], 1), Block { bounds: NOTHING, kinds: 1 });
        assert!(View::new([0, 0, 100, 100], 1., [0., 0.], 1.).hides(NOTHING));
    }

    #[test]
    fn a_view_hides_only_what_is_past_its_edges_by_more_than_the_smoothing() {
        // From 100 to 200 device pixels at scale 2, so 50 to 100 in the window, of a layer at 10 and twice as large.
        let view = View::new([100, 100, 200, 200], 2., [10., 10.], 2.);
        let at = |x: f32, y: f32| view.hides([x, y, x + 1., y + 1.]);
        assert!(!at(30., 30.) && !at(20., 20.) && !at(44., 44.));
        assert!(!at(18.6, 30.) && at(18.4, 30.) && !at(30., 18.6) && at(30., 18.4), "left and top");
        assert!(!at(45.4, 30.) && at(45.6, 30.) && !at(30., 45.4) && at(30., 45.6), "right and bottom");
    }

    #[test]
    fn a_view_with_no_way_back_to_the_layer_hides_nothing() {
        for zoom in [0., -1., f32::NAN] {
            assert!(!View::new([0, 0, 10, 10], 1., [0., 0.], zoom).hides([500., 500., 510., 510.]), "zoom {zoom}");
        }
        assert!(!View::ALL.hides([1e9, 1e9, 2e9, 2e9]));
        assert!(!View::new([0, 0, 10, 10], 1., [f32::NAN, 0.], 1.).hides([500., 0., 510., 10.]));
    }

    /// Blocks in a row, 100 apart, with the kinds given.
    fn row(kinds: &[u32]) -> Vec<Block> {
        let at = |n: usize| n as f32 * 100.;
        kinds.iter().enumerate().map(|(n, &kinds)| Block { bounds: [at(n), 0., at(n) + 50., 10.], kinds }).collect()
    }

    /// The view of the blocks `from..to` of a [`row`].
    fn view(from: usize, to: usize) -> View {
        View::new([from * 100 + 10, 0, to * 100 - 60, 10], 1., [0., 0.], 1.)
    }

    #[test]
    fn a_call_is_cut_to_the_blocks_in_view_and_to_its_own_ends() {
        let blocks = row(&[1; 20]);
        let cut = |ends, view| runs(&blocks, ends, view, |_| 0).collect::<Vec<_>>();
        assert_eq!(cut((0, 320), View::ALL), [(0, 320, 1)]);
        assert_eq!(cut((0, 320), view(3, 7)), [(48, 64, 1)]);
        assert_eq!(cut((50, 60), view(3, 7)), [(50, 10, 1)], "a call inside one block");
        assert_eq!(cut((53, 317), View::ALL), [(53, 264, 1)]);
        assert_eq!(cut((0, 40), view(3, 7)), [], "a call out of view");
    }

    #[test]
    fn a_run_ends_where_the_pipeline_changes_and_goes_on_over_a_small_gap() {
        let cut = |blocks: &[Block], view| {
            runs(blocks, (0, blocks.len() as u32 * BLOCK), view, |kinds| usize::from(kinds > 3)).collect::<Vec<_>>()
        };
        assert_eq!(cut(&row(&[1, 2, 4, 8, 1]), View::ALL), [(0, 32, 3), (32, 32, 12), (64, 16, 1)]);
        let hidden = |gap: usize| {
            let mut blocks = row(&vec![1; gap + 2]);
            // Of another pipeline too, which does not matter: no pixel of theirs is in the clip.
            blocks[1..=gap].fill(Block { bounds: NOTHING, kinds: 8 });
            cut(&blocks, view(0, 99)).len()
        };
        assert_eq!((hidden(GAP), hidden(GAP + 1)), (1, 2));
    }
}
