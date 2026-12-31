//! Rows of one height of which only those in view are nodes: what a table, a
//! tree, a combobox and the command palette share.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{Color, El, GridShape, Key, NodeId, Point, Role, Slot, Ui, VirtualGrid, div};

use crate::Theme;
use crate::value::Given;

/// A widget that shows rows. Its nodes keep it alive.
pub(crate) trait Listed: Sized + 'static {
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
    /// Runs `change` on the same list in other places. What changes in this one changes there too.
    fn elsewhere(&self, _: &mut Ui, _change: impl Fn(&Rc<Self>, &mut Ui) + Clone + 'static) {}
}

/// A row that is a node. It shows one item after another as the view scrolls.
struct Row<P> {
    index: Rc<Cell<usize>>,
    parts: P,
}

/// Where the user is in a list. It outlives the nodes of the rows.
pub(crate) struct Listing {
    count: Cell<usize>,
    /// The chosen row, which is filled.
    at: Cell<Option<usize>>,
    /// How far it is scrolled. None when it goes to the chosen row as soon as there are nodes.
    scroll: Cell<Option<Point>>,
}

impl Listing {
    /// A list of `count` rows, of which `at` is chosen.
    pub fn new(count: usize, at: Option<usize>) -> Rc<Listing> {
        Rc::new(Listing { count: Cell::new(count), at: Cell::new(at), scroll: Cell::new(Some(Point::default())) })
    }

    pub fn at(&self) -> Option<usize> {
        self.at.get()
    }

    pub fn count(&self) -> usize {
        self.count.get()
    }

    /// Notes how far `view` is scrolled.
    fn note_scroll(&self, ui: &Ui, view: NodeId) {
        if let (Some(x), Some(y)) = (ui.scroll_x(view), ui.scroll_y(view)) {
            self.scroll.set(Some(Point { x, y }));
        }
    }
}

pub(crate) struct Rows<P> {
    pub view: Slot,
    body: Slot,
    grid: RefCell<Option<VirtualGrid<Row<P>>>>,
    /// Whether the view is scrolled to where the list was on the page before.
    is_placed: Cell<bool>,
    shape: GridShape,
    /// Whether the rows have round corners, as they do when there is space around them.
    is_round: bool,
    listing: Rc<Listing>,
    /// The theme of these nodes. The same list may be in another place in another theme.
    theme: Given<Theme>,
}

impl<P: 'static> Rows<P> {
    /// The rows of `listing`, `height` high, with `inset` around them all.
    pub fn new(theme: &Theme, height: f32, inset: f32, listing: Rc<Listing>) -> Rows<P> {
        Rows {
            view: Slot::default(),
            body: Slot::default(),
            grid: RefCell::new(None),
            is_placed: Cell::new(false),
            shape: GridShape::rows(height).padding(inset, inset, inset),
            is_round: inset > 0.,
            listing,
            theme: Given::new(theme.clone()),
        }
    }

    pub fn theme(&self) -> Rc<Theme> {
        self.theme.get()
    }

    /// Goes on in the theme of `next`, which a view drew here. Returns whether that is another one: then the rows are gone,
    /// and an update or a reset has to follow.
    pub fn go_on(&self, ui: &mut Ui, next: &Rows<P>) -> bool {
        let is_other = self.theme.go_on(&next.theme);
        if is_other
            && let (Some(body), Ok(mut grid)) = (self.body.get(), self.grid.try_borrow_mut())
            && grid.take().is_some()
        {
            ui.clear_children(body);
        }
        is_other
    }

    pub fn at(&self) -> Option<usize> {
        self.listing.at()
    }

    pub fn count(&self) -> usize {
        self.listing.count()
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
        let last = self.count().checked_sub(1)?;
        if key.modifiers() != Default::default() {
            return None;
        }
        let page = self.grid.borrow().as_ref().map_or(1, VirtualGrid::rows_in_view);
        let at = self.at();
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

    /// Has every row filled again at the next update.
    fn count_again(&self) {
        if let Ok(mut grid) = self.grid.try_borrow_mut()
            && let Some(grid) = grid.as_mut()
        {
            grid.set_count(self.count());
        }
    }

    /// Fills each of the rows `changed` or not, by whether it is the chosen one now.
    fn mark_again(&self, ui: &mut Ui, changed: [Option<usize>; 2]) {
        let Ok(grid) = self.grid.try_borrow() else { return };
        let Some(grid) = grid.as_ref() else { return };
        for cell in changed.into_iter().flatten().filter_map(|index| grid.cell(index)) {
            self.mark(ui, cell.node, self.at() == Some(cell.index));
        }
    }

    /// Fills `row` or not, by whether it is the chosen one.
    fn mark(&self, ui: &mut Ui, row: organza::NodeId, on: bool) {
        let theme = self.theme();
        let (bg, over) = if on { (theme.pressed, theme.pressed) } else { (Color::TRANSPARENT, theme.hover) };
        ui.set_bg(row, bg);
        ui.set_hover(row, |r| r.bg = Some(over));
        ui.set_access(row, |a| a.selected = on);
    }
}

/// The view of `list`, which scrolls down. Its parent gives it a size. `now` gives the list that the nodes belong to when
/// a handler runs.
pub(crate) fn view<L: Listed>(list: &L, now: impl Fn() -> Rc<L> + Clone + 'static) -> El {
    let rows = list.rows();
    let scrolled = now.clone();
    div()
        .slot(&rows.view)
        .role(Role::List)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll(move |ui, view| scrolled().rows().listing.note_scroll(ui, view))
        .on_scroll_metrics(move |ui, _, _| update(&now(), ui))
        .child(list.body(div().slot(&rows.body).relative().flex_shrink_0()))
}

/// Brings the rows in line with the scroll, the size of the view and the items.
pub(crate) fn update<L: Listed>(list: &Rc<L>, ui: &mut Ui) {
    // A view that waits to be drawn may show the list again, and does so before the rows are borrowed.
    ui.layout();
    let rows = list.rows();
    let (Some(view), Some(body)) = (rows.view.get(), rows.body.get()) else { return };
    let Ok(mut grid) = rows.grid.try_borrow_mut() else { return };
    let grid = grid.get_or_insert_with(|| VirtualGrid::new(body, rows.shape));
    // What changed the list in another window reaches these rows only when its event is over.
    if grid.count() != rows.count() {
        grid.set_count(rows.count());
    }
    if !rows.is_placed.replace(true) {
        // The list may have been on a page before.
        match (rows.listing.scroll.get(), rows.at()) {
            (Some(to), _) if to != Point::default() => {
                grid.scroll_to(ui, to.y);
                ui.scroll_to_x(view, to.x);
            }
            (None, Some(at)) => grid.reveal(ui, at),
            _ => {}
        }
        rows.listing.note_scroll(ui, view);
    }
    let mut make = |_: &mut Ui| {
        let (theme, (el, parts)) = (rows.theme(), list.make());
        let radius = if rows.is_round { theme.radius } else { 0. };
        let index = Rc::new(Cell::new(usize::MAX));
        let (pressed, at) = (list.clone(), index.clone());
        let el = el.role(Role::ListItem).rounded(radius).hover_bg(theme.hover).on_press(move |ui, _, press| {
            if press.button == organza::PointerButton::Primary {
                pressed.press(ui, at.get(), press.count);
            }
            false
        });
        (el, Row { index, parts })
    };
    grid.update(ui, &mut make, &mut |ui, cell| {
        cell.state.index.set(cell.index);
        rows.mark(ui, cell.node, rows.at() == Some(cell.index));
        list.fill(ui, &cell.state.parts, cell.index);
    });
}

/// The items changed: there are `count` now, and `at` is the chosen one.
pub(crate) fn reset<L: Listed>(list: &Rc<L>, ui: &mut Ui, count: usize, at: Option<usize>) {
    let rows = list.rows();
    rows.listing.count.set(count);
    rows.listing.at.set(at.filter(|&at| at < count));
    rows.count_again();
    list.elsewhere(ui, |other, _| other.rows().count_again());
    update(list, ui);
    list.elsewhere(ui, update);
}

/// Makes `at` the chosen row and scrolls it into view. Returns whether it is another one.
pub(crate) fn choose<L: Listed>(list: &Rc<L>, ui: &mut Ui, at: Option<usize>) -> bool {
    // As in `update`.
    ui.layout();
    let rows = list.rows();
    let at = at.filter(|&at| at < rows.count());
    let before = rows.listing.at.replace(at);
    rows.mark_again(ui, [before, at]);
    list.elsewhere(ui, move |other, ui| other.rows().mark_again(ui, [before, at]));
    let Ok(mut grid) = rows.grid.try_borrow_mut() else { return before != at };
    if let Some(grid) = grid.as_mut() {
        if let Some(at) = at {
            grid.reveal(ui, at);
        }
    } else if at.is_some() {
        rows.listing.scroll.set(None);
    }
    before != at
}

/// The label of a row of text: one line, cut at the end.
pub(crate) fn label(theme: &Theme, slot: &Slot) -> El {
    organza::text("").slot(slot).truncate().min_w_0().text_size(theme.text_size).text_color(theme.text)
}
