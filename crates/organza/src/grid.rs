//! The pure part of CSS grid: the tracks and the cell each child takes. The
//! sizes of the tracks are in `grid_tracks.rs`, the layout of a grid node in
//! `grid_layout.rs`. Placement follows `grid-auto-flow: row`, sparse.

/// A column or a row of a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    /// A track of this many pixels. Below 0, NaN or infinite counts as 0.
    Px(f32),
    /// A share of the space left after the other tracks. Content never makes it wider. Below 0, NaN or infinite counts as 0.
    Fr(f32),
    /// As big as its content wants. It shrinks towards its least size when the space is short.
    Auto,
}

/// The most rows a child can take. A larger span counts as this many.
pub(crate) const MAX_ROW_SPAN: usize = 1000;

/// The tracks as a grid keeps them. A size of NaN, infinite or below 0 counts as 0, so that the same tracks are equal.
pub(crate) fn clean_tracks(tracks: impl IntoIterator<Item = Track>) -> Vec<Track> {
    let clean = |track| match track {
        Track::Px(px) => Track::Px(if px.is_finite() { px.max(0.) } else { 0. }),
        Track::Fr(share) => Track::Fr(if share.is_finite() { share.max(0.) } else { 0. }),
        Track::Auto => Track::Auto,
    };
    tracks.into_iter().map(clean).collect()
}

/// The grid part of a node: the tracks of a grid the node is, and where the
/// node goes in the grid it is in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    /// Whether the node is a grid. It lays out as one unless its display is flex or none.
    pub container: bool,
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    /// How many columns and rows the node takes.
    pub col_span: u16,
    pub row_span: u16,
    /// The column the node starts in, counted from 1. 0 places it automatically.
    pub col_start: u16,
}

impl Grid {
    pub fn new(container: bool) -> Grid {
        Grid { container, columns: Vec::new(), rows: Vec::new(), col_span: 1, row_span: 1, col_start: 0 }
    }
}

/// The span of one child: how many columns and rows it takes, and its
/// column counted from 1, or 0 when it is placed automatically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub cols: usize,
    pub rows: usize,
    pub start: usize,
}

/// The cell of one child: its first column and row, and its span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cell {
    pub col: usize,
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

/// Places the children, in order, into the cells of a grid of `ncols` columns.
/// Writes the cell of each child to `cells` and returns how many rows the children take.
///
/// A child with a column start goes to that column, and to the next row when
/// the cursor is already past it. An automatic child goes to the first free
/// place from the cursor on, and to the next row when it does not fit the
/// rest of the row. The cursor never goes back.
///
/// Children are placed in reading order, so every earlier child starts at or
/// above the cursor row. The rows of a column from the cursor down are then
/// covered in one run, and `busy` keeps where that run ends for each column.
/// Both are lists to work with: what they held before does not count.
pub(crate) fn place(spans: &[Span], ncols: usize, busy: &mut Vec<usize>, cells: &mut Vec<Cell>) -> usize {
    let ncols = ncols.max(1);
    busy.clear();
    busy.resize(ncols, 0);
    let (mut row, mut col) = (0, 0);
    cells.clear();
    let mut used = 0;
    for span in spans {
        let (cols, rows) = (span.cols.clamp(1, ncols), span.rows.max(1));
        if span.start > 0 {
            let start = (span.start - 1).min(ncols - cols);
            row += usize::from(start < col);
            col = start;
        }
        loop {
            if col + cols > ncols {
                (col, row) = (0, row + 1);
                continue;
            }
            let covered = &busy[col..col + cols];
            match covered.iter().rposition(|&end| end > row) {
                None => break,
                Some(_) if span.start > 0 => row = covered.iter().copied().max().unwrap_or(row),
                Some(blocked) => col += blocked + 1,
            }
        }
        busy[col..col + cols].fill(row + rows);
        cells.push(Cell { col, row, cols, rows });
        used = used.max(row + rows);
        col += cols;
    }
    used
}
