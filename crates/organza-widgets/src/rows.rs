//! Rows of one height of which only those in view are nodes: what a table, a
//! tree, a combobox and the command palette share.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{Color, El, GridShape, Key, Role, Slot, Ui, VirtualGrid, div};

use crate::Theme;
use crate::value::Given;

/// A widget that shows rows. Its nodes keep it alive.
pub(crate) trait Listed: 'static {
    /// The parts of a row that change from item to item.
    type Parts: 'static;
    fn rows(&self) -> &Rows<Self::Parts>;
    /// The box that holds the rows, with what the widget adds to it.
    fn body(&self, body: El) -> El {
        body
    }
    /// A row with nothing in it yet.
    fn make(&self) -> (El, Self::Parts);
    /// Shows the item `index` in a row.
    fn fill(&self, ui: &mut Ui, parts: &Self::Parts, index: usize);
    /// The row `index` was pressed, `count` times in a row.
    fn press(self: &Rc<Self>, ui: &mut Ui, index: usize, count: u32);
}

/// A row that is a node. It shows one item after another as the view scrolls.
struct Row<P> {
    index: Rc<Cell<usize>>,
    parts: P,
}

pub(crate) struct Rows<P> {
    pub view: Slot,
    body: Slot,
    grid: RefCell<Option<VirtualGrid<Row<P>>>>,
    shape: GridShape,
    count: Cell<usize>,
    /// The chosen row, which is filled.
    at: Cell<Option<usize>>,
    look: Given<Look>,
}

struct Look {
    chosen: Color,
    hover: Color,
    radius: f32,
}

impl<P: 'static> Rows<P> {
    /// `count` rows, `height` high, with `inset` around them all.
    pub fn new(theme: &Theme, height: f32, inset: f32, count: usize, at: Option<usize>) -> Rows<P> {
        Rows {
            view: Slot::default(),
            body: Slot::default(),
            grid: RefCell::new(None),
            shape: GridShape::rows(height).padding(inset, inset, inset),
            count: Cell::new(count),
            at: Cell::new(at),
            look: Given::new(Look {
                chosen: theme.pressed,
                hover: theme.hover,
                radius: if inset > 0. { theme.radius } else { 0. },
            }),
        }
    }

    pub fn at(&self) -> Option<usize> {
        self.at.get()
    }

    pub fn count(&self) -> usize {
        self.count.get()
    }

    /// Calls `f` with the parts of every row that is a node.
    pub fn each(&self, mut f: impl FnMut(&P)) {
        if let Ok(grid) = self.grid.try_borrow()
            && let Some(grid) = grid.as_ref()
        {
            grid.cells().iter().for_each(|cell| f(&cell.state.parts));
        }
    }

    /// Where the arrow keys, Home, End, Page Up and Page Down go from the chosen row.
    /// None for another key, and when there are no rows.
    pub fn step(&self, key: &Key) -> Option<usize> {
        let last = self.count.get().checked_sub(1)?;
        if key.modifiers() != Default::default() {
            return None;
        }
        let page = self.grid.borrow().as_ref().map_or(1, VirtualGrid::rows_in_view);
        let at = self.at.get();
        Some(match key.name.as_str() {
            "down" => at.map_or(0, |at| (at + 1).min(last)),
            "up" => at.map_or(last, |at| at.saturating_sub(1)),
            "pagedown" => at.map_or(0, |at| (at + page).min(last)),
            "pageup" => at.map_or(last, |at| at.saturating_sub(page)),
            "home" => 0,
            "end" => last,
            _ => return None,
        })
    }

    /// Fills `row` or not, by whether it is the chosen one.
    fn mark(&self, ui: &mut Ui, row: organza::NodeId, on: bool) {
        let Look { chosen, hover, .. } = *self.look.get();
        let (bg, over) = if on { (chosen, chosen) } else { (Color::TRANSPARENT, hover) };
        ui.set_bg(row, bg);
        ui.set_hover(row, |r| r.bg = Some(over));
        ui.set_access(row, |a| a.selected = on);
    }
}

/// The view of `list`, which scrolls down. Its parent gives it a size. `update` brings the rows in line with what it shows.
pub(crate) fn view<L: Listed>(list: &L, update: impl Fn(&mut Ui) + 'static) -> El {
    let rows = list.rows();
    div()
        .slot(&rows.view)
        .role(Role::List)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll_metrics(move |ui, _, _| update(ui))
        .child(list.body(div().slot(&rows.body).relative().flex_shrink_0()))
}

/// Brings the rows in line with the scroll, the size of the view and the items.
pub(crate) fn update<L: Listed>(list: &Rc<L>, ui: &mut Ui) {
    let rows = list.rows();
    let Some(body) = rows.body.get() else { return };
    let Ok(mut grid) = rows.grid.try_borrow_mut() else { return };
    let grid = grid.get_or_insert_with(|| {
        let mut grid = VirtualGrid::new(body, rows.shape);
        grid.set_count(rows.count.get());
        grid
    });
    let mut make = |_: &mut Ui| {
        let (look, (el, parts)) = (rows.look.get(), list.make());
        let index = Rc::new(Cell::new(usize::MAX));
        let (pressed, at) = (list.clone(), index.clone());
        let el = el.role(Role::ListItem).rounded(look.radius).hover_bg(look.hover).on_press(move |ui, _, press| {
            if press.button == organza::PointerButton::Primary {
                pressed.press(ui, at.get(), press.count);
            }
            false
        });
        (el, Row { index, parts })
    };
    grid.update(ui, &mut make, &mut |ui, cell| {
        cell.state.index.set(cell.index);
        rows.mark(ui, cell.node, rows.at.get() == Some(cell.index));
        list.fill(ui, &cell.state.parts, cell.index);
    });
}

/// The items changed: there are `count` now, and `at` is the chosen one.
pub(crate) fn reset<L: Listed>(list: &Rc<L>, ui: &mut Ui, count: usize, at: Option<usize>) {
    let rows = list.rows();
    rows.count.set(count);
    rows.at.set(at.filter(|&at| at < count));
    if let Ok(mut grid) = rows.grid.try_borrow_mut()
        && let Some(grid) = grid.as_mut()
    {
        grid.set_count(count);
    }
    update(list, ui);
}

/// Has the rows made anew in the look of `next`. An update or a reset has to follow.
pub(crate) fn renew<L: Listed>(list: &L, ui: &mut Ui, next: &L) {
    let rows = list.rows();
    rows.look.take(&next.rows().look);
    if let (Some(body), Ok(mut grid)) = (rows.body.get(), rows.grid.try_borrow_mut())
        && grid.take().is_some()
    {
        ui.clear_children(body);
    }
}

/// Makes `at` the chosen row and scrolls it into view. Returns whether it is another one.
pub(crate) fn choose<L: Listed>(list: &Rc<L>, ui: &mut Ui, at: Option<usize>) -> bool {
    let rows = list.rows();
    let at = at.filter(|&at| at < rows.count.get());
    let before = rows.at.replace(at);
    if let Ok(mut grid) = rows.grid.try_borrow_mut()
        && let Some(grid) = grid.as_mut()
    {
        for (index, on) in [(before, false), (at, true)] {
            if let Some(cell) = index.and_then(|index| grid.cell(index)) {
                rows.mark(ui, cell.node, on);
            }
        }
        if let Some(at) = at {
            grid.reveal(ui, at);
        }
    }
    before != at
}

/// The label of a row of text: one line, cut at the end.
pub(crate) fn label(theme: &Theme, slot: &Slot) -> El {
    organza::text("").slot(slot).truncate().min_w_0().text_size(theme.text_size).text_color(theme.text)
}
