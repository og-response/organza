//! Tables: rows of cells under titles that sort them and set the widths.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{Canvas, Cursor, DragPhase, El, Key, Lasting, Local, NodeId, Role, Slot, Ui, canvas, div, point, text};

use crate::Theme;
use crate::callback::Callback;
use crate::rows::{self, Listed, Rows};
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::Given;

/// The height of a row, and of the titles.
const ROW: f32 = 32.;
/// The space left and right of the words in a cell.
const PAD: f32 = 10.;
/// The least width that a column can be given.
const LEAST: f32 = 40.;
/// How far Shift with Left or Right moves the edge of a column.
const STEP: f32 = 16.;
/// The width of the zone at the edge of a title that sets the width of its column.
const GRIP: f32 = 9.;
/// How long the arrow of the sorted column takes to turn.
const TURN: Duration = Duration::from_millis(120);

/// A column of a [`Table`]: its title, its width and the side its cells keep to.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    title: String,
    width: f32,
    right: bool,
}

impl Column {
    /// A column with `title`, `width` logical pixels wide at first, whose cells start at the left.
    pub fn new(title: impl Into<String>, width: f32) -> Column {
        Column { title: title.into(), width: width.max(LEAST), right: false }
    }

    /// Lets the cells end at the right, with digits of one width: for numbers.
    pub fn right(self) -> Column {
        Column { right: true, ..self }
    }
}

/// The nodes of a title.
#[derive(Default)]
struct Title {
    cell: Slot,
    arrow: Slot,
}

/// Gives the words of a cell by its row and its column.
type Words = Box<dyn Fn(usize, usize) -> String>;

struct State {
    theme: Given<Theme>,
    columns: Vec<Column>,
    widths: Vec<Cell<f32>>,
    titles: Vec<Title>,
    /// The row of the titles, which follows the rows sideways.
    head: Slot,
    rows: Rows<Vec<Slot>>,
    body: Slot,
    cell: Given<Words>,
    /// The sorted column, and whether the largest comes first.
    sorted: Cell<Option<(usize, bool)>>,
    /// Where a drag of an edge began: the pointer, and the width.
    drag: Cell<(f32, f32)>,
    on_select: RefCell<Option<Callback<usize>>>,
    on_open: RefCell<Option<Callback<usize>>>,
    on_sort: RefCell<Option<Callback<(usize, bool)>>>,
}

/// Rows of cells under titles. Make one with [`Theme::table`], say what it
/// does with the `on_` methods, and put its [`Table::el`] on the page, with a
/// height. A clone is the same table.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Column, Theme};
///
/// let files = [("notes.md", 2), ("photo.png", 840)];
/// let columns = [Column::new("Name", 200.), Column::new("Size, kB", 90.).right()];
/// let table = Theme::light().table(columns, files.len(), move |row, column| match column {
///     0 => files[row].0.to_string(),
///     _ => files[row].1.to_string(),
/// });
/// let page = div().size_full().flex_col().child(table.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// ui.prepare();
/// table.select(&mut ui, Some(1));
/// assert_eq!(table.selected(), Some(1));
/// ```
#[derive(Clone)]
pub struct Table(Rc<State>);

impl Theme {
    /// A table of `count` rows. `cell` gives the words of a cell by its row
    /// and its column, and is asked for the rows in view alone, so a table of a
    /// million rows costs what one of thirty does. When the data changes, call
    /// [`Table::refresh`]. See [`Table`].
    pub fn table(
        &self,
        columns: impl IntoIterator<Item = Column>,
        count: usize,
        cell: impl Fn(usize, usize) -> String + 'static,
    ) -> Table {
        let columns: Vec<Column> = columns.into_iter().collect();
        Table(Rc::new(State {
            theme: Given::new(self.clone()),
            widths: columns.iter().map(|column| Cell::new(column.width)).collect(),
            titles: columns.iter().map(|_| Title::default()).collect(),
            columns,
            head: Slot::default(),
            rows: Rows::new(self, ROW, 0., count, None),
            body: Slot::default(),
            cell: Given::new(Box::new(cell)),
            sorted: Cell::new(None),
            drag: Cell::new((0., 0.)),
            on_select: RefCell::default(),
            on_open: RefCell::default(),
            on_sort: RefCell::default(),
        }))
    }
}

impl Table {
    /// Calls `f` with the row that the user selects, by a press or with the arrow keys.
    pub fn on_select(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Table {
        *self.0.on_select.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Calls `f` with the row that the user opens, by a double press or with Enter.
    pub fn on_open(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Table {
        *self.0.on_open.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets a press on a title sort the rows. `f` puts the app's own data in
    /// order by that column, the largest first when the last argument is true.
    /// The table then shows the rows again, with none selected.
    pub fn on_sort(self, mut f: impl FnMut(&mut Ui, usize, bool) + 'static) -> Table {
        *self.0.on_sort.borrow_mut() = Some(Callback::new(move |ui: &mut Ui, (column, down)| f(ui, column, down)));
        self
    }

    /// The table for the page. It has one place there, and the app gives it a
    /// height. When the columns are wider than the table it scrolls sideways,
    /// and else the last one takes the room that is left.
    pub fn el(&self) -> El {
        let (state, shared) = (&self.0, Local::of(&self.0));
        let theme = state.theme.get();
        let titles = (0..state.columns.len()).map(|column| self.title(&shared, column));
        let head = div().slot(&state.head).flex_row().min_w(state.width()).children(titles);
        let (follow, keys, rows) = (shared.clone(), shared.clone(), shared.clone());
        let view = rows::view(&**state, move |ui| rows::update(&rows.get(), ui))
            .overflow_scroll()
            .on_scroll(move |ui, view| {
                let x = ui.scroll_x(view).unwrap_or(0.);
                if let Some(head) = follow.get().head.get() {
                    ui.set_paint(head, |p| p.transform.translate = point(-x, 0.));
                }
            })
            .focusable()
            .focus_ring(theme.focus, 2., -2.)
            .on_key(move |ui, _, key| keys.get().key(ui, key));
        div()
            .local(&shared)
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.surface)
            .border(1.)
            .border_color(theme.border)
            .rounded(theme.radius)
            .disabled_opacity(DISABLED)
            .child(div().flex_shrink_0().overflow_hidden().border_b(1.).border_color(theme.border).child(head))
            .child(theme.thumbed(&state.rows.view, view).flex_1().min_h_0())
    }

    /// Shows the data again: there are `count` rows now. The selected row stays by its number.
    pub fn refresh(&self, ui: &mut Ui, count: usize) {
        rows::reset(&self.0, ui, count, self.0.rows.at());
    }

    /// The selected row.
    pub fn selected(&self) -> Option<usize> {
        self.0.rows.at()
    }

    /// Selects `row` and scrolls it into view, or selects none. It does not call `on_select`.
    pub fn select(&self, ui: &mut Ui, row: Option<usize>) {
        rows::choose(&self.0, ui, row);
    }

    fn title(&self, shared: &Local<Rc<State>>, column: usize) -> El {
        let state = &self.0;
        let theme = state.theme.get();
        let Column { title, right, .. } = &state.columns[column];
        let ink = theme.muted;
        let words = text(title).truncate().min_w_0().text_size(theme.text_size - 1.).text_color(theme.muted);
        // The last column ends where the table does.
        let grip = (column + 1 < state.columns.len()).then(|| self.grip(shared, column));
        let cell = state
            .sized(div(), column)
            .slot(&state.titles[column].cell)
            .relative()
            .h(ROW)
            .flex_row()
            .items_center()
            .gap(6.)
            .px(PAD)
            .access_label(title.as_str());
        if state.on_sort.borrow().is_none() {
            return cell.when(*right, El::justify_end).child(words).children(grip);
        }
        let (press, keys) = (shared.clone(), shared.clone());
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink))
            .slot(&state.titles[column].arrow)
            .flex_shrink_0()
            .w(8.)
            .h(5.)
            .opacity(0.)
            .transition(TURN);
        // The words of a title over numbers end where the numbers do, with the arrow before them.
        let parts = if *right { [arrow, words] } else { [words, arrow] };
        cell.role(Role::Button)
            .when(*right, El::justify_end)
            .focusable()
            .cursor(Cursor::Pointer)
            .hover_bg(theme.hover)
            .focus_ring(theme.focus, 2., -2.)
            .children(parts)
            .children(grip)
            .on_click(move |ui, _| press.get().sort(ui, column))
            .on_key(move |ui, _, key| {
                let by = match key.name.as_str() {
                    "left" if key.shift => -STEP,
                    "right" if key.shift => STEP,
                    _ => return false,
                };
                let keys = keys.get();
                keys.resize(ui, column, keys.widths[column].get() + by);
                true
            })
    }

    /// The zone at the edge of a title that sets the width of its column.
    fn grip(&self, shared: &Local<Rc<State>>, column: usize) -> El {
        let shared = shared.clone();
        div()
            .absolute()
            .right(0.)
            .top(0.)
            .bottom(0.)
            .w(GRIP)
            .cursor(Cursor::ResizeX)
            .access_hidden()
            // The end of a drag is no press on the title.
            .on_click(|_, _| {})
            .child(div().absolute().right(0.).top(8.).bottom(8.).w(1.).bg(self.0.theme.get().border))
            .on_drag(move |ui, _, e| match (e.phase, shared.get()) {
                (DragPhase::Start, drag) => drag.drag.set((e.pos.x, drag.widths[column].get())),
                (DragPhase::Move, drag) => {
                    let (from, width) = drag.drag.get();
                    drag.resize(ui, column, width + e.pos.x - from);
                }
                (DragPhase::End, _) => {}
            })
    }
}

impl State {
    fn width(&self) -> f32 {
        self.widths.iter().map(Cell::get).sum()
    }

    /// Gives `el` the width of `column`. The last column takes what is left.
    fn sized(&self, el: El, column: usize) -> El {
        let width = self.widths[column].get();
        if column + 1 == self.columns.len() { el.flex_1().min_w(width) } else { el.flex_shrink_0().w(width) }
    }

    /// Gives `column` a width, in the titles and in every row that is a node.
    fn resize(&self, ui: &mut Ui, column: usize, width: f32) {
        let width = width.round().max(LEAST);
        if self.widths[column].replace(width) == width {
            return;
        }
        let last = column + 1 == self.columns.len();
        let set = |ui: &mut Ui, id: NodeId| {
            ui.set_style(id, |s| {
                if last {
                    s.min_size.width = LengthPercentageAuto::Length(width);
                } else {
                    s.size.width = Dimension::Length(width);
                }
            });
        };
        let all = self.width();
        for wide in [&self.head, &self.body].into_iter().filter_map(Slot::get) {
            ui.set_style(wide, |s| s.min_size.width = LengthPercentageAuto::Length(all));
        }
        if let Some(cell) = self.titles[column].cell.get() {
            set(ui, cell);
        }
        self.rows.each(|cells| {
            if let Some(cell) = cells[column].get() {
                set(ui, cell);
            }
        });
    }

    /// Sorts by `column`, or turns the order when it is by that one already.
    fn sort(self: &Rc<Self>, ui: &mut Ui, column: usize) {
        let down = self.sorted.get().is_some_and(|(at, down)| at == column && !down);
        self.sorted.set(Some((column, down)));
        for (at, title) in self.titles.iter().enumerate() {
            let sorted = at == column;
            if let Some(arrow) = title.arrow.get() {
                ui.set_paint(arrow, |p| {
                    p.opacity = if sorted { 1. } else { 0. };
                    p.transform.rotate = if sorted && !down { 180. } else { 0. };
                });
            }
            if let Some(cell) = title.cell.get() {
                let mark = if !sorted {
                    ""
                } else if down {
                    " ▼"
                } else {
                    " ▲"
                };
                ui.set_access(cell, |a| a.label = Some(format!("{}{mark}", self.columns[at].title)));
            }
        }
        if let Some(on_sort) = &*self.on_sort.borrow() {
            on_sort.call(ui, (column, down));
        }
        rows::reset(self, ui, self.rows.count(), None);
    }

    fn select(self: &Rc<Self>, ui: &mut Ui, row: usize) {
        if rows::choose(self, ui, Some(row))
            && let Some(on_select) = &*self.on_select.borrow()
        {
            on_select.call(ui, row);
        }
    }

    fn open(&self, ui: &mut Ui, row: usize) {
        if let Some(on_open) = &*self.on_open.borrow() {
            on_open.call(ui, row);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if let Some(to) = self.rows.step(key) {
            self.select(ui, to);
            return true;
        }
        match self.rows.at() {
            Some(row) if key.name == "enter" && key.modifiers() == Default::default() => {
                self.open(ui, row);
                true
            }
            _ => false,
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.columns == next.columns && self.on_sort.borrow().is_some() == next.on_sort.borrow().is_some()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        Callback::go_on_any(&self.on_select, &next.on_select);
        Callback::go_on_any(&self.on_open, &next.on_open);
        Callback::go_on_any(&self.on_sort, &next.on_sort);
        self.cell.take(&next.cell);
        if self.theme.go_on(&next.theme) {
            rows::renew(&**self, ui, next);
        }
        rows::reset(self, ui, next.rows.count(), self.rows.at());
    }
}

impl Listed for State {
    type Parts = Vec<Slot>;

    fn rows(&self) -> &Rows<Vec<Slot>> {
        &self.rows
    }

    fn body(&self, body: El) -> El {
        body.slot(&self.body).min_w(self.width())
    }

    fn make(&self) -> (El, Vec<Slot>) {
        let theme = self.theme.get();
        let cells: Vec<Slot> = self.columns.iter().map(|_| Slot::default()).collect();
        let els = cells.iter().enumerate().map(|(column, slot)| {
            let words = rows::label(&theme, slot).px(PAD);
            self.sized(words, column).when(self.columns[column].right, |el| el.text_right().tabular_numbers())
        });
        let row = div().flex_row().items_center().border_b(1.).border_color(theme.border.opacity(0.5)).children(els);
        (row, cells)
    }

    fn fill(&self, ui: &mut Ui, cells: &Vec<Slot>, row: usize) {
        let words = self.cell.get();
        for (column, slot) in cells.iter().enumerate() {
            if let Some(cell) = slot.get() {
                ui.set_text(cell, &words(row, column));
            }
        }
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, row: usize, count: u32) {
        self.select(ui, row);
        if count == 2 {
            self.open(ui, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{AccessNode, Event, Key, NodeId, Role, Ui, div, point};

    use super::{Column, Table};
    use crate::Theme;
    use crate::test_support::*;

    fn columns() -> [Column; 3] {
        [Column::new("Name", 120.), Column::new("Size", 80.).right(), Column::new("Kind", 100.)]
    }

    fn cell(row: usize, column: usize) -> String {
        format!("{} {row}", ["name", "size", "kind"][column])
    }

    fn page(table: &Table) -> Ui {
        ui_with(div().flex_col().size_full().child(table.el().h(200.)))
    }

    fn rows(ui: &Ui) -> Vec<AccessNode> {
        let mut rows: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).collect();
        rows.sort_by_key(|n| n.index);
        rows
    }

    fn list(ui: &Ui) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.role == Role::List).unwrap().id
    }

    fn titles(ui: &Ui) -> Vec<AccessNode> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Button).collect()
    }

    #[test]
    fn a_million_rows_make_only_those_in_view() {
        let table = Theme::light().table(columns(), 1_000_000, cell);
        let mut ui = page(&table);
        assert!(ui.node_count() < 60, "{} nodes", ui.node_count());
        assert_eq!(rows(&ui)[0].label, "name 0 size 0 kind 0");
        table.select(&mut ui, Some(999_999));
        ui.prepare();
        assert_eq!(rows(&ui).last().unwrap().label, "name 999999 size 999999 kind 999999");
        ui.prepare();
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn a_press_selects_a_double_press_opens_and_the_keys_do_both() {
        let (selected, opened) = (Log::default(), Log::default());
        let table = Theme::light().table(columns(), 100, cell).on_select(logging(&selected)).on_open(logging(&opened));
        let mut ui = page(&table);
        let at = rows(&ui)[2].bounds;
        let at = point(at.x + 20., at.y + 10.);
        click(&mut ui, at);
        assert_eq!((selected.borrow().as_slice(), table.selected(), opened.borrow().len()), (&[2][..], Some(2), 0));
        click(&mut ui, at);
        assert_eq!((selected.borrow().len(), opened.borrow().as_slice()), (1, &[2][..]));
        assert_eq!(ui.focused(), Some(list(&ui)), "the rows have the focus after a press");
        for name in ["down", "end", "up", "pageup", "home", "enter"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert_eq!(selected.borrow().as_slice(), [2, 3, 99, 98, 98 - 5, 0]);
        assert_eq!(opened.borrow().as_slice(), [2, 0]);
        assert!(rows(&ui)[0].selected && !rows(&ui)[1].selected);
    }

    #[test]
    fn a_title_sorts_the_data_and_turns_the_order() {
        let data = Rc::new(RefCell::new(vec![2, 3, 1]));
        let (shown, sorted) = (data.clone(), data);
        let table = Theme::light()
            .table([Column::new("N", 80.), Column::new("M", 80.)], 3, move |row, _| shown.borrow()[row].to_string());
        let table = table.on_sort(move |_, _, down| {
            sorted.borrow_mut().sort_by(|a, b| if down { b.cmp(a) } else { a.cmp(b) });
        });
        let mut ui = page(&table);
        table.select(&mut ui, Some(0));
        let first = |ui: &Ui| rows(ui).iter().map(|n| n.label[..1].to_string()).collect::<String>();
        assert_eq!(first(&ui), "231");
        let title = titles(&ui)[0].id;
        click_on(&mut ui, title);
        settle(&mut ui);
        assert_eq!((first(&ui).as_str(), titles(&ui)[0].label.as_str(), table.selected()), ("123", "N ▲", None));
        tab(&mut ui);
        ui.focus(title);
        key(&mut ui, "enter");
        assert_eq!((first(&ui).as_str(), titles(&ui)[0].label.as_str()), ("321", "N ▼"));
        let other = titles(&ui)[1].id;
        click_on(&mut ui, other);
        assert_eq!((titles(&ui)[0].label.as_str(), titles(&ui)[1].label.as_str()), ("N", "M ▲"));
    }

    #[test]
    fn a_drag_at_the_edge_of_a_title_sets_the_width_of_its_column() {
        let table = Theme::light().table(columns(), 100, cell).on_sort(|_, _, _| {});
        let mut ui = page(&table);
        let edge = titles(&ui)[0].bounds;
        let from = point(edge.right() - 3., edge.y + 10.);
        press(&mut ui, from);
        move_to(&mut ui, point(from.x + 40., from.y));
        release(&mut ui, point(from.x + 40., from.y));
        assert_eq!(titles(&ui)[0].bounds.w, 160.);
        assert_eq!(titles(&ui)[0].label, "Name", "a drag does not sort");
        let row = rows(&ui)[0].id;
        let cells = ui.children(row);
        assert_eq!(ui.bounds(cells[1]).unwrap().x, titles(&ui)[1].bounds.x, "the cells stand under their title");
        let title = titles(&ui)[0].id;
        ui.focus(title);
        ui.key(&Key { name: "left".into(), shift: true, ..Default::default() });
        ui.prepare();
        assert_eq!(titles(&ui)[0].bounds.w, 144.);
    }

    #[test]
    fn the_title_over_numbers_ends_where_they_do() {
        for sorts in [false, true] {
            let table = Theme::light().table(columns(), 3, |_, _| String::new());
            let table = if sorts { table.on_sort(|_, _, _| {}) } else { table };
            let ui = page(&table);
            let titles = ui.children(table.0.head.get().unwrap());
            let words = ui.children(titles[1]).into_iter().find(|&id| ui.text(id) == Some("Size")).unwrap();
            let cell = ui.bounds(ui.children(rows(&ui)[0].id)[1]).unwrap();
            assert_eq!(ui.bounds(words).unwrap().right(), cell.right() - super::PAD);
        }
    }

    #[test]
    fn columns_wider_than_the_table_scroll_sideways_with_their_titles() {
        let wide = [Column::new("A", 300.), Column::new("B", 300.)];
        let table = Theme::light().table(wide, 100, cell).on_sort(|_, _, _| {});
        let mut ui = page(&table);
        let view = list(&ui);
        ui.dispatch(Event::MouseMove { pos: centre(&ui, view) });
        ui.scroll_to_x(view, 100.);
        ui.prepare();
        let cells = ui.children(rows(&ui)[0].id);
        assert_eq!(ui.scroll_x(view), Some(100.));
        assert_eq!(titles(&ui)[1].bounds.x, ui.drawn_bounds(cells[1]).unwrap().x);
    }

    #[test]
    fn a_refresh_shows_other_rows_and_keeps_a_selected_one_that_is_still_there() {
        let count = Rc::new(std::cell::Cell::new(3));
        let c = count.clone();
        let table = Theme::dark().table([Column::new("N", 80.)], 3, move |row, _| format!("{row} of {}", c.get()));
        let mut ui = page(&table);
        table.select(&mut ui, Some(2));
        count.set(5);
        table.refresh(&mut ui, 5);
        ui.prepare();
        assert_eq!((rows(&ui).len(), rows(&ui)[4].label.as_str(), table.selected()), (5, "4 of 5", Some(2)));
        table.refresh(&mut ui, 0);
        ui.prepare();
        assert_eq!((rows(&ui).len(), table.selected()), (0, None));
        assert!(!key(&mut ui, "down"));
    }

    #[test]
    fn a_table_goes_with_its_nodes() {
        let table = Theme::light().table(columns(), 100, cell).on_select(|_, _| {});
        let mut ui = page(&table);
        let held = Rc::downgrade(&table.0);
        drop(table);
        assert!(held.upgrade().is_some(), "the nodes keep it");
        let id = widget(&ui);
        ui.remove(id);
        ui.prepare();
        assert!(held.upgrade().is_none(), "and nothing else does");
    }
}
