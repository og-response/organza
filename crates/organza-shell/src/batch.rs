//! Batches for a software adapter: the instances of one draw call reordered
//! so that those that read a texture and those that do not each come in as
//! few runs as possible, one draw call per run.
//!
//! On a software rasterizer a draw call costs about as much as shading a few
//! thousand pixels (WARP: some 25 µs), and the shader that reads textures costs
//! many times the one that does not (see `fs_shape` in the shader). A call of
//! a table or a workspace alternates the two hundreds of times: a cell's
//! background, its text, the next cell's background. Drawn in that order it is
//! hundreds of calls; reordered, two or three.
//!
//! The order of two instances matters only where they overlap. Each instance
//! goes into the earliest batch of its pipeline that comes after every earlier
//! instance it overlaps, and keeps its order within the batch, so each pixel
//! is blended in the same order as before and comes out the same. Two
//! instances overlap when their bounds, one grown by `margin` (a pixel and a
//! half of the target, in the layer's units, for the antialiased edge), meet.
//! A grid of cells finds the earlier instances near each one.

use organza::scene::Instance;

use crate::damage::bounds;

/// The most cells a side of the grid has. A larger call gets larger cells.
const MOST_CELLS: f32 = 128.;

/// Whether instances of `kind` read a texture: glyph masks, colour glyphs, images and blurs.
pub fn reads_texture(kind: u32) -> bool {
    use organza::scene::{KIND_BLUR, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT_GLYPH, KIND_IMAGE};
    matches!(kind, KIND_GLYPH | KIND_COLOR_GLYPH | KIND_GRADIENT_GLYPH | KIND_IMAGE | KIND_BLUR)
}

/// The order to draw `instances` in, as their indices, and the batches of
/// that order as (from, to, reads a texture), positions in the order.
/// `margin` is a pixel and a half of the target in the layer's units, and
/// `turned` says whether the call is.
pub fn batches(instances: &[Instance], margin: f32, turned: bool) -> (Vec<u32>, Vec<(u32, u32, bool)>) {
    let Some(first) = instances.first() else { return (Vec::new(), Vec::new()) };
    let first_reads = reads_texture(first.kind);
    let boxes: Vec<[f32; 4]> = instances.iter().map(|i| bounds(i).drawn(turned, margin / 1.5)).collect();
    let grid = Grid::over(&boxes, margin);
    // The earlier instances in each cell, with their batches.
    let mut cells: Vec<Vec<(u32, u32)>> = vec![Vec::new(); grid.cols * grid.rows];
    // The batch of each instance. Batch b reads a texture when (b is even) == first_reads.
    let mut batch_of = Vec::with_capacity(instances.len());
    for (index, (instance, b)) in instances.iter().zip(&boxes).enumerate() {
        let reads = reads_texture(instance.kind);
        let grown = [b[0] - margin, b[1] - margin, b[2] + margin, b[3] + margin];
        let meets = |o: &[f32; 4]| grown[0] < o[2] && o[0] < grown[2] && grown[1] < o[3] && o[1] < grown[3];
        let after = grid
            .cells(b, margin)
            .flat_map(|cell| &cells[cell])
            .filter(|(other, _)| meets(&boxes[*other as usize]))
            .map(|(_, batch)| *batch)
            .max()
            .unwrap_or(0);
        let batch = if (after % 2 == 0) == (reads == first_reads) { after } else { after + 1 };
        for cell in grid.cells(b, margin) {
            cells[cell].push((index as u32, batch));
        }
        batch_of.push(batch);
    }
    let count = batch_of.iter().max().map_or(0, |b| b + 1) as usize;
    let mut sizes = vec![0u32; count];
    for &b in &batch_of {
        sizes[b as usize] += 1;
    }
    let mut starts = Vec::with_capacity(count);
    let mut at = 0;
    for &size in &sizes {
        starts.push(at);
        at += size;
    }
    let mut order = vec![0u32; instances.len()];
    let mut next = starts.clone();
    for (index, &b) in batch_of.iter().enumerate() {
        order[next[b as usize] as usize] = index as u32;
        next[b as usize] += 1;
    }
    let runs = (0..count)
        .filter(|&b| sizes[b] > 0)
        .map(|b| (starts[b], starts[b] + sizes[b], (b % 2 == 0) == first_reads))
        .collect();
    (order, runs)
}

/// Cells over the boxes of a call's instances, in its layer's coordinates.
struct Grid {
    x0: f32,
    y0: f32,
    cell: f32,
    cols: usize,
    rows: usize,
}

impl Grid {
    fn over(boxes: &[[f32; 4]], margin: f32) -> Grid {
        let drawn = boxes.iter().filter(|b| b[2] > b[0] && b[3] > b[1]);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for b in drawn {
            (x0, y0, x1, y1) = (x0.min(b[0]), y0.min(b[1]), x1.max(b[2]), y1.max(b[3]));
        }
        if x0 > x1 {
            return Grid { x0: 0., y0: 0., cell: 1., cols: 1, rows: 1 };
        }
        let cell = ((x1 - x0).max(y1 - y0) / MOST_CELLS).max(8. * margin);
        let cols = ((x1 - x0) / cell).floor() as usize + 1;
        let rows = ((y1 - y0) / cell).floor() as usize + 1;
        Grid { x0, y0, cell, cols, rows }
    }

    /// The cells a box touches, `margin` around it included. An empty box,
    /// which draws nothing, touches none.
    fn cells(&self, b: &[f32; 4], margin: f32) -> impl Iterator<Item = usize> + '_ {
        let empty = !(b[2] > b[0] && b[3] > b[1]);
        let at = |v: f32, o: f32, n: usize| (((v - o) / self.cell).floor().max(0.) as usize).min(n - 1);
        let (c0, c1) = (at(b[0] - margin, self.x0, self.cols), at(b[2] + margin, self.x0, self.cols));
        let (r0, r1) = (at(b[1] - margin, self.y0, self.rows), at(b[3] + margin, self.y0, self.rows));
        let rows = if empty { 0..0 } else { r0..r1 + 1 };
        rows.flat_map(move |r| (c0..c1 + 1).map(move |c| r * self.cols + c))
    }
}

#[cfg(test)]
mod tests {
    use organza::scene::{KIND_GLYPH, KIND_QUAD, NO_CLIP};

    use super::*;

    fn at(kind: u32, x: f32, y: f32, w: f32, h: f32) -> Instance {
        Instance { rect: [x, y, w, h], clip: NO_CLIP, kind, ..Default::default() }
    }

    #[test]
    fn a_table_of_cells_and_their_text_is_two_batches() {
        // Each cell: its background, then its text over it.
        let mut instances = Vec::new();
        for row in 0..20 {
            for col in 0..6 {
                let (x, y) = (col as f32 * 100., row as f32 * 24.);
                instances.push(at(KIND_QUAD, x, y, 98., 22.));
                instances.push(at(KIND_GLYPH, x + 4., y + 4., 8., 12.));
                instances.push(at(KIND_GLYPH, x + 12., y + 4., 8., 12.));
            }
        }
        let (order, runs) = batches(&instances, 1.5, false);
        assert_eq!(runs, vec![(0, 120, false), (120, 360, true)]);
        assert!(order[..120].iter().all(|&i| instances[i as usize].kind == KIND_QUAD));
        // Within a batch the order is the call's.
        assert!(order[..120].windows(2).all(|w| w[0] < w[1]));
        assert!(order[120..].windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_quad_over_text_stays_after_it() {
        let instances = [
            at(KIND_QUAD, 0., 0., 100., 100.),
            at(KIND_GLYPH, 10., 10., 8., 12.),
            // A popup over the glyph: it must come after it.
            at(KIND_QUAD, 5., 5., 50., 50.),
            // Far away: it joins the first batch.
            at(KIND_QUAD, 500., 500., 10., 10.),
        ];
        let (order, runs) = batches(&instances, 1.5, false);
        assert_eq!(order, vec![0, 3, 1, 2]);
        assert_eq!(runs, vec![(0, 2, false), (2, 3, true), (3, 4, false)]);
    }

    #[test]
    fn a_quad_over_the_edge_of_an_enlarged_mask_stays_after_it() {
        // The mask has 8 texels in 80 units, so turned it reaches 5 past its box.
        let mask = Instance { data: [0., 0., 8., 8.], ..at(KIND_GLYPH, 10., 10., 80., 80.) };
        let instances = [at(KIND_QUAD, 0., 0., 9., 9.), mask, at(KIND_QUAD, 93., 10., 20., 20.)];
        assert_eq!(batches(&instances, 1.5, true).0, vec![0, 1, 2]);
        assert_eq!(batches(&instances, 1.5, false).0, vec![0, 2, 1], "upright the two do not meet");
    }

    #[test]
    fn every_instance_is_drawn_once() {
        let instances: Vec<Instance> = (0..500)
            .map(|k| {
                at(
                    if k % 3 == 0 { KIND_GLYPH } else { KIND_QUAD },
                    (k * 37 % 400) as f32,
                    (k * 53 % 300) as f32,
                    30.,
                    20.,
                )
            })
            .collect();
        let (mut order, runs) = batches(&instances, 1.5, false);
        assert_eq!(runs.first().map(|r| r.0), Some(0));
        assert_eq!(runs.last().map(|r| r.1), Some(500));
        assert!(runs.windows(2).all(|w| w[0].1 == w[1].0 && w[0].2 != w[1].2));
        order.sort_unstable();
        assert!(order.iter().enumerate().all(|(k, &i)| k as u32 == i));
    }

    #[test]
    fn no_instances_make_no_batches() {
        assert_eq!(batches(&[], 1.5, false), (vec![], vec![]));
    }
}
