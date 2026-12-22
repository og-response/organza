//! A virtual grid: of `count` items in cells of one size, only as many cells
//! exist as nodes as the view can show, and a cell that scrolls out of view is
//! filled with the item that comes into it.

use std::ops::Range;

use crate::style::{Dimension, LengthPercentageAuto, Position};
use crate::{El, NodeId, Point, Rect, Ui};

/// The size of the cells of a [`VirtualGrid`] and the space around them, in
/// logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridShape {
    /// The least width of a cell. There are as many columns as fit, and they
    /// share the width that is left. `None` makes one column, as in a list.
    pub min_width: Option<f32>,
    /// The height of a cell.
    pub height: f32,
    /// The space between two cells.
    pub gap: f32,
    /// The space left and right of the cells.
    pub side: f32,
    /// The space above the first row.
    pub top: f32,
    /// The space below the last row.
    pub bottom: f32,
}

impl GridShape {
    /// One column of rows `height` high.
    pub fn rows(height: f32) -> GridShape {
        GridShape { min_width: None, height, gap: 0., side: 0., top: 0., bottom: 0. }
    }

    /// As many columns as fit with cells at least `min_width` wide, and `height` high.
    pub fn columns(min_width: f32, height: f32) -> GridShape {
        GridShape { min_width: Some(min_width), ..GridShape::rows(height) }
    }

    /// Sets the space between two cells.
    pub fn gap(self, gap: f32) -> GridShape {
        GridShape { gap, ..self }
    }

    /// Sets the space around all cells.
    pub fn padding(self, side: f32, top: f32, bottom: f32) -> GridShape {
        GridShape { side, top, bottom, ..self }
    }
}

/// Where the cells of a shape lie in a body of some width.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Places {
    shape: GridShape,
    columns: usize,
    width: f32,
}

impl Places {
    fn new(shape: GridShape, body: f32) -> Places {
        let inner = (body - 2. * shape.side).max(0.);
        let columns = match shape.min_width {
            Some(least) => (((inner + shape.gap) / (least + shape.gap).max(1.)) as usize).max(1),
            None => 1,
        };
        let width = (inner - (columns - 1) as f32 * shape.gap) / columns as f32;
        Places { shape, columns, width }
    }

    /// From the top of a row to the top of the next one.
    fn pitch(&self) -> f32 {
        (self.shape.height + self.shape.gap).max(1.)
    }

    fn cell(&self, index: usize) -> Rect {
        let (row, column) = (index / self.columns, index % self.columns);
        let x = self.shape.side + column as f32 * (self.width + self.shape.gap);
        Rect::new(x, self.shape.top + row as f32 * self.pitch(), self.width, self.shape.height)
    }

    fn at(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x - self.shape.side, p.y - self.shape.top);
        if y.is_nan() || y < 0. {
            return None;
        }
        let row = (y / self.pitch()) as usize;
        if self.shape.min_width.is_none() {
            return Some(row);
        }
        let column = (x / (self.width + self.shape.gap).max(1.)) as usize;
        let index = row.checked_mul(self.columns)?.checked_add(column)?;
        (x >= 0. && column < self.columns && self.cell(index).contains(p)).then_some(index)
    }

    /// The height of `count` cells and the space around them.
    fn height(&self, count: usize) -> f32 {
        match count.div_ceil(self.columns) {
            0 => 0.,
            rows => self.shape.top + rows as f32 * self.pitch() - self.shape.gap + self.shape.bottom,
        }
    }

    /// How many cells a view of `height` can show parts of at once.
    fn capacity(&self, height: f32) -> usize {
        ((height / self.pitch()).ceil() as usize + 1) * self.columns
    }

    /// The cells to have for a view of `height` scrolled to `offset`: always as many as it can show, or all there are.
    fn near(&self, offset: f32, height: f32, count: usize) -> Range<usize> {
        let kept = self.capacity(height).min(count);
        let row = ((offset - self.shape.top).max(0.) / self.pitch()) as usize;
        let first = row.saturating_mul(self.columns).min(count - kept);
        first..first + kept
    }

    /// The offset nearest to `offset` that shows the cell `index` whole in a view of `height`, and as much of the
    /// space above the first row and below the last one as there is room for.
    fn reveal(&self, index: usize, offset: f32, height: f32) -> f32 {
        let cell = self.cell(index);
        let room = (height - cell.h).max(0.);
        let (above, below) = (cell.y - self.shape.top.min(room), cell.bottom() + self.shape.bottom.min(room) - height);
        // A cell higher than the view shows its top.
        offset.max(below).min(above)
    }
}

/// A cell of a [`VirtualGrid`]: its node, the item it shows and what the app
/// keeps for it.
#[derive(Debug)]
pub struct GridCell<C> {
    /// The node.
    pub node: NodeId,
    /// The item it shows.
    pub index: usize,
    /// What the app keeps for the cell, such as the [`Slot`](crate::Slot)s of its parts.
    pub state: C,
}

/// A grid or a list of `count` items in cells of one size, of which only those
/// in view exist as nodes. Its cost does not depend on the count.
///
/// The cells are made once and used again: the app makes a cell with nothing in
/// it, and fills it with one item after another as the view scrolls. For rows of
/// different heights, use [`VirtualList`](crate::VirtualList).
pub struct VirtualGrid<C> {
    body: NodeId,
    shape: GridShape,
    count: usize,
    places: Places,
    /// The height of the view.
    view: f32,
    /// Item `i` is in the cell `i % cells.len()`.
    cells: Vec<GridCell<C>>,
    /// The items that have a cell.
    range: Range<usize>,
    /// Whether every cell has to be put in its place again.
    moved: bool,
    /// Whether every cell has to be filled again.
    changed: bool,
}

impl<C> VirtualGrid<C> {
    /// A grid with no items yet, whose cells are put into `body`. The parent of
    /// `body` is the view: it scrolls in y, and has no padding and nothing above
    /// `body`. [`GridShape::padding`] leaves space around the cells, and what
    /// scrolls with them, such as a header, is another child of `body`. The grid
    /// sets the height of `body`, which fills the view at least.
    pub fn new(body: NodeId, shape: GridShape) -> VirtualGrid<C> {
        let places = Places::new(shape, 0.);
        let (cells, range) = (Vec::new(), 0..0);
        VirtualGrid { body, shape, count: 0, places, view: 0., cells, range, moved: true, changed: true }
    }

    /// The node that holds the cells.
    pub fn body(&self) -> NodeId {
        self.body
    }

    /// The number of items.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The items changed, or their order or number did. The next
    /// [`VirtualGrid::update`] fills every cell again.
    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        self.changed = true;
    }

    /// Changes the size of the cells and the space around them. The cells stay.
    pub fn set_shape(&mut self, shape: GridShape) {
        self.shape = shape;
        self.moved = true;
    }

    /// Removes the cells, so that the next [`VirtualGrid::update`] makes new
    /// ones. For cells of another look or with other parts.
    pub fn clear(&mut self, ui: &mut Ui) {
        for cell in self.cells.drain(..) {
            ui.remove(cell.node);
        }
        self.range = 0..0;
        self.changed = true;
    }

    /// Brings the cells in line with the scroll, the size of the view and the
    /// items. Call it in every frame before [`Ui::prepare`]: it returns at once
    /// when none of them changed. `make` returns a cell with nothing in it, and
    /// what to keep for it. `fill` shows the item `index` in a cell, whatever the
    /// cell showed before. Returns whether a cell was filled.
    pub fn update(
        &mut self,
        ui: &mut Ui,
        make: &mut dyn FnMut(&mut Ui) -> (El, C),
        fill: &mut dyn FnMut(&mut Ui, &mut GridCell<C>),
    ) -> bool {
        self.measure(ui);
        let range = self.places.near(self.offset(ui), self.view, self.count);
        if range == self.range && !self.moved && !self.changed {
            return false;
        }
        self.keep_cells(ui, range.len(), make);
        let pool = self.cells.len();
        let mut filled = false;
        for index in range.clone().take(pool) {
            let cell = &mut self.cells[index % pool];
            let other = cell.index != index;
            if other || self.moved {
                let place = self.places.cell(index);
                ui.set_style(cell.node, |s| {
                    s.position = Position::Absolute;
                    s.inset.left = LengthPercentageAuto::Length(place.x);
                    s.inset.top = LengthPercentageAuto::Length(place.y);
                    s.size.width = Dimension::Length(place.w);
                    s.size.height = Dimension::Length(place.h);
                });
            }
            if other {
                cell.index = index;
                ui.set_access(cell.node, |a| a.index = Some(index));
            }
            if other || self.changed {
                fill(ui, cell);
                filled = true;
            }
        }
        (self.range, self.moved, self.changed) = (range, false, false);
        filled
    }

    /// Takes the size of the view and gives the body its height.
    fn measure(&mut self, ui: &mut Ui) {
        ui.layout();
        let view = ui.parent(self.body).and_then(|view| ui.scroll_metrics(view));
        let (Some(view), Some(body)) = (view, ui.layout_size(self.body)) else { return };
        let places = Places::new(self.shape, body.w);
        self.view = view.view.h;
        self.moved |= places != self.places;
        if self.moved || self.changed {
            self.places = places;
            let height = places.height(self.count);
            ui.set_style(self.body, |s| {
                s.size.height = Dimension::Length(height);
                s.min_size.height = LengthPercentageAuto::Percent(1.);
                // The view may be a flex column.
                s.flex_shrink = 0.;
            });
        }
    }

    /// Makes cells or removes them until there are `wanted`.
    fn keep_cells(&mut self, ui: &mut Ui, wanted: usize, make: &mut dyn FnMut(&mut Ui) -> (El, C)) {
        if wanted == self.cells.len() {
            return;
        }
        for cell in self.cells.drain(wanted.min(self.cells.len())..) {
            ui.remove(cell.node);
        }
        while self.cells.len() < wanted {
            let (el, state) = make(ui);
            let Some(node) = ui.append(self.body, el) else { break };
            self.cells.push(GridCell { node, index: usize::MAX, state });
        }
        // Another number of cells shares the items out in another way.
        self.cells.iter_mut().for_each(|cell| cell.index = usize::MAX);
    }

    /// How far the view is scrolled.
    pub fn offset(&self, ui: &Ui) -> f32 {
        ui.parent(self.body).and_then(|view| ui.scroll_y(view)).unwrap_or(0.)
    }

    /// Scrolls the view to `offset`. It works right after
    /// [`VirtualGrid::set_count`] too, before the cells are there.
    pub fn scroll_to(&mut self, ui: &mut Ui, offset: f32) {
        self.measure(ui);
        ui.layout();
        if let Some(view) = ui.parent(self.body) {
            ui.scroll_to(view, offset);
        }
    }

    /// Scrolls as little as shows the item `index` whole, with the space above
    /// and below it that [`GridShape::padding`] gives the first and the last one.
    pub fn reveal(&mut self, ui: &mut Ui, index: usize) {
        self.measure(ui);
        let offset = self.places.reveal(index, self.offset(ui), self.view);
        self.scroll_to(ui, offset);
    }

    /// How many columns there are.
    pub fn columns(&self) -> usize {
        self.places.columns
    }

    /// How many rows the view shows whole, and at least one: what Page Down moves by.
    pub fn rows_in_view(&self) -> usize {
        (((self.view + self.shape.gap) / self.places.pitch()) as usize).max(1)
    }

    /// Where the item `index` lies in the body.
    pub fn place(&self, index: usize) -> Rect {
        self.places.cell(index)
    }

    /// The item at `p`, a point of the body, as `PressEvent::local` of a handler
    /// on the body is. `None` between the cells of a grid and past the last item. A
    /// list has no space between its rows here: it is the upper row's.
    pub fn item_at(&self, p: Point) -> Option<usize> {
        self.places.at(p).filter(|&index| index < self.count)
    }

    /// The items that have a cell.
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// The cells, in no order.
    pub fn cells(&self) -> &[GridCell<C>] {
        &self.cells
    }

    /// The cells, in no order, to change what the app keeps for them.
    pub fn cells_mut(&mut self) -> &mut [GridCell<C>] {
        &mut self.cells
    }

    /// The cell of the item `index`, if it has one.
    pub fn cell(&self, index: usize) -> Option<&GridCell<C>> {
        self.cells.get(index.checked_rem(self.cells.len())?).filter(|cell| cell.index == index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::FakeText;
    use crate::*;

    struct Page {
        ui: Ui,
        grid: VirtualGrid<Slot>,
        view: NodeId,
        made: usize,
        filled: Vec<usize>,
    }

    impl Page {
        /// A view of 300 by 200 with `count` items.
        fn new(shape: GridShape, count: usize) -> Page {
            Page::with(div().w(300.).h(200.), shape, count)
        }

        /// The scrolling `view` with `count` items.
        fn with(el: El, shape: GridShape, count: usize) -> Page {
            let (view, body) = (Slot::default(), Slot::default());
            let el = el.slot(&view).overflow_y_scroll().child(div().slot(&body).role(Role::List));
            let mut ui = Ui::new(Box::new(FakeText::default()), size(300., 200.), 1., el);
            ui.prepare();
            let mut grid = VirtualGrid::new(body.get().unwrap(), shape);
            grid.set_count(count);
            let mut page = Page { ui, grid, view: view.get().unwrap(), made: 0, filled: Vec::new() };
            page.frame();
            page
        }

        fn frame(&mut self) -> bool {
            let (made, filled) = (&mut self.made, &mut self.filled);
            filled.clear();
            let used = self.grid.update(
                &mut self.ui,
                &mut |_| {
                    *made += 1;
                    let label = Slot::default();
                    (div().role(Role::ListItem).child(text("").slot(&label)), label)
                },
                &mut |ui, cell| {
                    filled.push(cell.index);
                    ui.set_text(cell.state.get().unwrap(), &format!("item {}", cell.index));
                },
            );
            self.ui.prepare();
            used
        }

        fn scroll(&mut self, offset: f32) {
            self.ui.scroll_to(self.view, offset);
            self.frame();
        }

        /// The items a part of which is in view, by the layout: each with a cell that says so and lies in its place.
        fn shown(&self) -> Vec<usize> {
            let mut shown = Vec::new();
            for cell in self.grid.cells() {
                let b = self.ui.bounds(cell.node).unwrap();
                let place = self.grid.place(cell.index);
                assert!((b.y + self.grid.offset(&self.ui) - place.y).abs() < 0.5 && (b.x - place.x).abs() < 0.01);
                assert_eq!((b.w, b.h), (place.w, place.h));
                if b.bottom() > 0. && b.y < 200. {
                    shown.push(cell.index);
                }
            }
            shown.sort_unstable();
            shown
        }
    }

    #[test]
    fn as_many_columns_as_fit_share_the_width() {
        let page = Page::new(GridShape::columns(90., 50.).gap(10.).padding(5., 7., 9.), 100);
        assert_eq!(page.grid.columns(), 3);
        assert_eq!(page.grid.place(4), Rect::new(105., 67., 90., 50.));
        let page = Page::new(GridShape::columns(1000., 50.), 100);
        assert_eq!((page.grid.columns(), page.grid.place(1)), (1, Rect::new(0., 50., 300., 50.)));
    }

    #[test]
    fn a_huge_list_has_only_the_cells_in_view_and_uses_them_again() {
        let mut page = Page::new(GridShape::rows(20.), 100_000);
        assert_eq!(page.shown(), (0..10).collect::<Vec<_>>());
        let made = page.made;
        assert_eq!(made, 11);
        for offset in [15., 30., 1000., 999_990., 1_999_800., 0.] {
            page.scroll(offset);
            let first = (offset / 20.) as usize;
            let last = ((offset + 200.) / 20.).ceil() as usize;
            assert_eq!(page.shown(), (first..last.min(100_000)).collect::<Vec<_>>(), "at {offset}");
        }
        assert_eq!(page.made, made, "no cell is made after the first frame");
    }

    #[test]
    fn a_scroll_of_one_row_fills_one_cell_and_a_still_frame_fills_none() {
        let mut page = Page::new(GridShape::rows(20.), 1000);
        page.scroll(100.);
        page.scroll(120.);
        assert_eq!(page.filled, [16]);
        page.scroll(125.);
        assert_eq!(page.filled, [0; 0]);
        assert!(!page.frame());
    }

    #[test]
    fn a_new_count_fills_the_cells_again_and_a_shorter_list_shows_its_end() {
        let mut page = Page::new(GridShape::rows(20.), 1000);
        page.scroll(5000.);
        page.grid.set_count(50);
        assert!(page.frame());
        assert_eq!(page.shown(), (40..50).collect::<Vec<_>>());
        page.grid.set_count(3);
        page.frame();
        assert_eq!((page.shown(), page.grid.cells().len()), (vec![0, 1, 2], 3));
        page.grid.set_count(0);
        page.frame();
        assert!(page.grid.cells().is_empty());
        assert_eq!(page.ui.layout_size(page.grid.body()).unwrap().h, 200., "the body still fills the view");
        page.ui.set_style(page.view, |s| s.size.height = Dimension::Length(120.));
        page.frame();
        assert_eq!(page.ui.layout_size(page.grid.body()).unwrap().h, 120., "also when the view changes");
    }

    #[test]
    fn a_fill_that_changes_nothing_asks_for_no_frame() {
        let mut page = Page::new(GridShape::rows(20.), 1000);
        page.grid.set_count(1000);
        assert!(page.grid.update(&mut page.ui, &mut |_| unreachable!("the cells are there"), &mut |_, _| {}));
        assert!(!page.ui.wants_frame());
    }

    #[test]
    fn a_wider_view_moves_the_cells_and_fills_only_what_is_new() {
        let mut page = Page::new(GridShape::columns(100., 50.), 1000);
        assert_eq!((page.grid.columns(), page.grid.cells().len()), (3, 15));
        page.ui.set_style(page.view, |s| s.size.width = Dimension::Length(320.));
        page.frame();
        assert_eq!(page.filled, [0; 0], "the same items in wider cells");
        assert_eq!(page.shown(), (0..12).collect::<Vec<_>>());
        page.ui.set_style(page.view, |s| s.size.width = Dimension::Length(450.));
        page.frame();
        assert_eq!(page.shown(), (0..16).collect::<Vec<_>>());
    }

    #[test]
    fn another_shape_keeps_the_cells_and_clear_makes_new_ones() {
        let mut page = Page::new(GridShape::rows(20.), 1000);
        let made = page.made;
        page.grid.set_shape(GridShape::rows(40.));
        page.frame();
        assert_eq!((page.shown(), page.made), ((0..5).collect(), made));
        page.grid.clear(&mut page.ui);
        page.frame();
        assert_eq!(page.shown(), (0..5).collect::<Vec<_>>());
        assert_eq!(page.made, made + 6);
    }

    #[test]
    fn reveal_moves_only_as_far_as_it_must() {
        let mut page = Page::new(GridShape::rows(20.).gap(1.).padding(0., 0., 12.), 1000);
        let mut offset = |index| {
            page.grid.reveal(&mut page.ui, index);
            page.grid.offset(&page.ui)
        };
        assert_eq!(offset(3), 0.);
        assert_eq!(offset(20), 20. * 21. + 20. + 12. - 200.);
        assert_eq!(offset(15), 252.);
        assert_eq!(offset(2), 42.);
    }

    #[test]
    fn reveal_shows_an_item_whole_where_the_view_has_no_room_for_the_space_around_it() {
        // A header of 160 in the body, over rows of 96.
        let mut page = Page::new(GridShape::rows(96.).padding(0., 160., 30.), 100);
        for index in [30, 2, 99, 0, 40] {
            page.grid.reveal(&mut page.ui, index);
            let (place, offset) = (page.grid.place(index), page.grid.offset(&page.ui));
            assert!(offset <= place.y && place.bottom() <= offset + 200., "{place:?} at {offset}");
        }
    }

    #[test]
    fn a_grid_reaches_its_end_in_a_view_that_is_a_flex_column_and_a_short_one_does_not_scroll() {
        let views = [div(), div().flex_col(), div().flex_row(), div().border(1.)];
        for (i, el) in views.into_iter().enumerate() {
            let mut page = Page::with(el.w(300.).h(200.), GridShape::rows(20.), 100);
            page.grid.reveal(&mut page.ui, 99);
            page.frame();
            let (view, last) = (page.ui.bounds(page.view).unwrap(), page.grid.cell(99).unwrap().node);
            let edge = if i == 3 { 1. } else { 0. };
            assert_eq!(page.ui.bounds(last).unwrap().bottom(), view.bottom() - edge, "view {i}");
            page.grid.set_count(3);
            page.frame();
            page.scroll(100.);
            assert_eq!(page.grid.offset(&page.ui), 0., "view {i}");
        }
    }

    #[test]
    fn rows_in_view_are_those_that_are_whole() {
        let rows =
            |gap, height| Page::with(div().w(300.).h(height), GridShape::rows(50.).gap(gap), 100).grid.rows_in_view();
        assert_eq!([rows(10., 109.), rows(10., 110.), rows(0., 200.), rows(0., 20.)], [1, 2, 4, 1]);
    }

    #[test]
    fn a_scroll_before_the_first_frame_lands_where_it_should() {
        let mut page = Page::new(GridShape::rows(20.), 0);
        page.grid.set_count(1000);
        page.grid.scroll_to(&mut page.ui, 4000.);
        page.frame();
        assert_eq!(page.shown(), (200..210).collect::<Vec<_>>());
    }

    #[test]
    fn a_point_is_in_the_item_drawn_there() {
        let page = Page::new(GridShape::columns(90., 50.).gap(10.).padding(5., 5., 5.), 7);
        for index in 0..7 {
            let b = page.grid.place(index);
            assert_eq!(page.grid.item_at(point(b.x + 1., b.y + 1.)), Some(index));
            assert_eq!(page.grid.item_at(point(b.right() - 1., b.bottom() - 1.)), Some(index));
            assert_eq!(page.grid.item_at(point(b.right() + 5., b.y + 5.)), None, "between two cells");
        }
        assert_eq!(page.grid.item_at(point(110., 130.)), None, "past the last item");
        assert_eq!(page.grid.item_at(point(-3., -3.)), None);
        let list = Page::new(GridShape::rows(20.).gap(1.).padding(8., 0., 0.), 100);
        assert_eq!(list.grid.item_at(point(2., 20.5)), Some(0), "the line between two rows is the upper one's");
    }

    #[test]
    fn a_screen_reader_reads_the_items_in_their_order_wherever_the_view_is() {
        let mut page = Page::new(GridShape::rows(20.), 1000);
        page.scroll(130.);
        let read = |page: &Page| page.ui.access_tree().into_iter().map(|n| n.label).collect::<Vec<_>>();
        let items: Vec<String> = (6..17).map(|i| format!("item {i}")).collect();
        assert_eq!(read(&page)[1..], items);
        // The list may be the view as well.
        page.ui.set_access(page.view, |a| a.role = Some(Role::List));
        page.ui.set_access(page.grid.body(), |a| a.role = None);
        assert_eq!(read(&page)[1..], items);
    }

    #[test]
    fn sizes_that_make_no_sense_do_not_panic() {
        for bad in [0., -5., f32::NAN, f32::INFINITY] {
            for shape in [GridShape::rows(bad), GridShape::columns(bad, 20.), GridShape::rows(20.).gap(bad)] {
                let mut page = Page::new(shape, 100);
                page.scroll(50.);
                page.grid.item_at(point(bad, 10.));
                assert!(page.grid.cells().len() <= 100);
            }
        }
    }
}
