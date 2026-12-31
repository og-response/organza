//! Tables: rows of cells under titles that sort them and set the widths.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{Canvas, Cursor, DragPhase, El, Key, Lasting, Local, NodeId, Role, Slot, Ui, canvas, div, point, text};

use crate::Theme;
use crate::callback::Callback;
use crate::kept::{Handle, Kept, OnPage};
use crate::rows::{self, Listed, Listing, Rows};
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

/// What the app gave to a table, and what the user did with it. It outlives the nodes, which are made anew for each page
/// that the table comes to.
struct Source {
    theme: Given<Theme>,
    columns: Vec<Column>,
    widths: Vec<Cell<f32>>,
    listing: Rc<Listing>,
    cell: Given<Words>,
    /// The sorted column, and whether the largest comes first.
    sorted: Cell<Option<(usize, bool)>>,
    on_select: RefCell<Option<Callback<usize>>>,
    on_open: RefCell<Option<Callback<usize>>>,
    on_sort: RefCell<Option<Callback<(usize, bool)>>>,
}

struct State {
    source: Rc<Kept<Source, State>>,
    titles: Vec<Title>,
    /// The row of the titles, which follows the rows sideways.
    head: Slot,
    rows: Rows<Vec<Slot>>,
    body: Slot,
    /// Where a drag of an edge began: the pointer, and the width.
    drag: Cell<(f32, f32)>,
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
pub struct Table(Handle<Source, State>);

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
        Table(Handle::new(Source {
            theme: Given::new(self.clone()),
            widths: columns.iter().map(|column| Cell::new(column.width)).collect(),
            columns,
            listing: Listing::new(count, None),
            cell: Given::new(Box::new(cell)),
            sorted: Cell::new(None),
            on_select: RefCell::default(),
            on_open: RefCell::default(),
            on_sort: RefCell::default(),
        }))
    }
}

impl Table {
    /// Calls `f` with the row that the user selects, by a press or with the arrow keys.
    pub fn on_select(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Table {
        *self.0.get().on_select.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Calls `f` with the row that the user opens, by a double press or with Enter.
    pub fn on_open(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Table {
        *self.0.get().on_open.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets a press on a title sort the rows. `f` puts the app's own data in
    /// order by that column, the largest first when the last argument is true.
    /// The table then shows the rows again, with none selected.
    pub fn on_sort(self, mut f: impl FnMut(&mut Ui, usize, bool) + 'static) -> Table {
        *self.0.get().on_sort.borrow_mut() =
            Some(Callback::new(move |ui: &mut Ui, (column, down)| f(ui, column, down)));
        self
    }

    /// The table for the page. It has one place there, and the app gives it a
    /// height. When the columns are wider than the table it scrolls sideways,
    /// and else the last one takes the room that is left. A table that leaves
    /// the page and comes back is as the user left it.
    pub fn el(&self) -> El {
        let state = self.0.draw(State::new);
        let shared = Local::of(&state);
        let theme = state.rows.theme();
        let titles = (0..self.0.get().columns.len()).map(|column| state.title(&shared, column));
        let head = div().slot(&state.head).flex_row().min_w(state.width()).children(titles);
        let (follow, keys, rows) = (shared.clone(), shared.clone(), shared.clone());
        let view = rows::view(&*state, move || rows.get())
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
        rows::reset(&self.page(ui), ui, count, self.selected());
    }

    /// The selected row.
    pub fn selected(&self) -> Option<usize> {
        self.0.get().listing.at()
    }

    /// Selects `row` and scrolls it into view, or selects none. It does not call `on_select`.
    pub fn select(&self, ui: &mut Ui, row: Option<usize>) {
        rows::choose(&self.page(ui), ui, row);
    }

    /// The nodes that show it, or some that are on no page.
    fn page(&self, ui: &Ui) -> Rc<State> {
        self.0.page(ui, State::new)
    }
}

impl Source {
    /// Where the arrow of the title of `column` points, and whether it shows.
    fn arrow(&self, column: usize) -> (f32, f32) {
        match self.sorted.get() {
            Some((at, down)) if at == column => (if down { 0. } else { 180. }, 1.),
            _ => (0., 0.),
        }
    }

    /// What a screen reader says of the title of `column`.
    fn title(&self, column: usize) -> String {
        let mark = match self.sorted.get() {
            Some((at, true)) if at == column => " ▼",
            Some((at, false)) if at == column => " ▲",
            _ => "",
        };
        format!("{}{mark}", self.columns[column].title)
    }
}

impl State {
    fn new(source: Rc<Kept<Source, State>>) -> State {
        State {
            titles: source.columns.iter().map(|_| Title::default()).collect(),
            head: Slot::default(),
            rows: Rows::new(&source.theme.get(), ROW, 0., source.listing.clone()),
            body: Slot::default(),
            drag: Cell::new((0., 0.)),
            source,
        }
    }

    fn title(&self, shared: &Local<Rc<State>>, column: usize) -> El {
        let source = &self.source;
        let theme = self.rows.theme();
        let Column { title, right, .. } = &source.columns[column];
        let ink = theme.muted;
        let words = text(title).truncate().min_w_0().text_size(theme.text_size - 1.).text_color(theme.muted);
        // The last column ends where the table does.
        let grip = (column + 1 < source.columns.len()).then(|| self.grip(shared, column));
        let cell = self
            .sized(div(), column)
            .slot(&self.titles[column].cell)
            .relative()
            .h(ROW)
            .flex_row()
            .items_center()
            .gap(6.)
            .px(PAD)
            .access_label(source.title(column));
        if source.on_sort.borrow().is_none() {
            return cell.when(*right, El::justify_end).child(words).children(grip);
        }
        let (press, keys) = (shared.clone(), shared.clone());
        let (turn, opacity) = source.arrow(column);
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink))
            .slot(&self.titles[column].arrow)
            .flex_shrink_0()
            .w(8.)
            .h(5.)
            .opacity(opacity)
            .rotate(turn)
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
                keys.resize(ui, column, keys.source.widths[column].get() + by);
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
            .child(div().absolute().right(0.).top(8.).bottom(8.).w(1.).bg(self.rows.theme().border))
            .on_drag(move |ui, _, e| match (e.phase, shared.get()) {
                (DragPhase::Start, drag) => drag.drag.set((e.pos.x, drag.source.widths[column].get())),
                (DragPhase::Move, drag) => {
                    let (from, width) = drag.drag.get();
                    drag.resize(ui, column, width + e.pos.x - from);
                }
                (DragPhase::End, _) => {}
            })
    }

    fn width(&self) -> f32 {
        self.source.widths.iter().map(Cell::get).sum()
    }

    /// Gives `el` the width of `column`. The last column takes what is left.
    fn sized(&self, el: El, column: usize) -> El {
        let width = self.source.widths[column].get();
        if column + 1 == self.source.columns.len() { el.flex_1().min_w(width) } else { el.flex_shrink_0().w(width) }
    }

    /// Gives `column` a width.
    fn resize(&self, ui: &mut Ui, column: usize, width: f32) {
        let width = width.round().max(LEAST);
        if self.source.widths[column].replace(width) != width {
            self.fit(ui, column);
            self.elsewhere(ui, move |other, ui| other.fit(ui, column));
        }
    }

    /// Gives the title of `column` and its cell in every row that is a node the width that it has now.
    fn fit(&self, ui: &mut Ui, column: usize) {
        let width = self.source.widths[column].get();
        let last = column + 1 == self.source.columns.len();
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
        let source = &self.source;
        let down = source.sorted.get().is_some_and(|(at, down)| at == column && !down);
        source.sorted.set(Some((column, down)));
        self.mark_titles(ui);
        self.elsewhere(ui, |other, ui| other.mark_titles(ui));
        if let Some(on_sort) = &*source.on_sort.borrow() {
            on_sort.call(ui, (column, down));
        }
        rows::reset(self, ui, self.rows.count(), None);
    }

    /// Shows by which column the rows are sorted.
    fn mark_titles(&self, ui: &mut Ui) {
        for (column, title) in self.titles.iter().enumerate() {
            if let Some(arrow) = title.arrow.get() {
                ui.set_paint(arrow, |p| (p.transform.rotate, p.opacity) = self.source.arrow(column));
            }
            if let Some(cell) = title.cell.get() {
                ui.set_access(cell, |a| a.label = Some(self.source.title(column)));
            }
        }
    }

    fn select(self: &Rc<Self>, ui: &mut Ui, row: usize) {
        if rows::choose(self, ui, Some(row))
            && let Some(on_select) = &*self.source.on_select.borrow()
        {
            on_select.call(ui, row);
        }
    }

    fn open(&self, ui: &mut Ui, row: usize) {
        if let Some(on_open) = &*self.source.on_open.borrow() {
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

impl OnPage for State {
    fn view(&self) -> &Slot {
        &self.rows.view
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        let (this, new) = (&self.source, &next.source);
        this.fits(new)
            && this.columns == new.columns
            && this.on_sort.borrow().is_some() == new.on_sort.borrow().is_some()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let (this, new) = (&self.source, &next.source);
        // The ground has the theme of `next` already. In other places the table keeps its look.
        let is_restyled = self.rows.go_on(ui, &next.rows);
        if !this.go_on(self, new, next) {
            if is_restyled {
                rows::update(self, ui);
            }
            return;
        }
        Callback::go_on_any(&this.on_select, &new.on_select);
        Callback::go_on_any(&this.on_open, &new.on_open);
        Callback::go_on_any(&this.on_sort, &new.on_sort);
        this.cell.take(&new.cell);
        this.theme.take(&new.theme);
        rows::reset(self, ui, new.listing.count(), this.listing.at());
    }
}

impl Listed for State {
    type Parts = Vec<Slot>;

    fn rows(&self) -> &Rows<Vec<Slot>> {
        &self.rows
    }

    fn elsewhere(&self, ui: &mut Ui, change: impl Fn(&Rc<State>, &mut Ui) + Clone + 'static) {
        self.source.elsewhere(ui, self, change);
    }

    fn body(&self, body: El) -> El {
        body.slot(&self.body).min_w(self.width())
    }

    fn make(&self) -> (El, Vec<Slot>) {
        let theme = self.rows.theme();
        let cells: Vec<Slot> = self.source.columns.iter().map(|_| Slot::default()).collect();
        let els = cells.iter().enumerate().map(|(column, slot)| {
            let words = rows::label(&theme, slot).px(PAD);
            self.sized(words, column).when(self.source.columns[column].right, |el| el.text_right().tabular_numbers())
        });
        let row = div().flex_row().items_center().border_b(1.).border_color(theme.border.opacity(0.5)).children(els);
        (row, cells)
    }

    fn fill(&self, ui: &mut Ui, cells: &Vec<Slot>, row: usize) {
        let words = self.source.cell.get();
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
    use std::ops::Range;
    use std::rc::Rc;

    use organza::{AccessNode, Event, Key, NodeId, Role, Slot, Ui, View, div, point};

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
            let titles = ui.children(table.page(&ui).head.get().unwrap());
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

    /// What is seen of a table: the titles with their widths, the rows, the chosen ones, and how far it is scrolled.
    fn look(ui: &Ui) -> impl PartialEq + std::fmt::Debug + use<> {
        let titles: Vec<_> = titles(ui).into_iter().map(|n| (n.label, n.bounds.x, n.bounds.w)).collect();
        let rows: Vec<_> = rows(ui).into_iter().map(|n| (n.label, n.bounds.y, n.selected)).collect();
        (titles, rows, ui.scroll_x(list(ui)), ui.scroll_y(list(ui)))
    }

    /// A wide table as the user left it: another width, sorted, scrolled both ways, and a row chosen.
    fn used(ui: &mut Ui, table: &Table) {
        let title = titles(ui)[0].id;
        ui.focus(title);
        ui.key(&Key { name: "right".into(), shift: true, ..Default::default() });
        click_on(ui, title);
        table.select(ui, Some(40));
        ui.scroll_to_x(list(ui), 60.);
        ui.scroll_to(list(ui), 1200.);
        settle(ui);
    }

    fn wide(name: &'static str) -> Table {
        let columns = [Column::new("A", 300.), Column::new("B", 300.)];
        Theme::light().table(columns, 100, move |row, _| format!("{name}{row}")).on_sort(|_, _, _| {})
    }

    #[test]
    fn a_table_that_comes_back_to_the_page_is_as_the_user_left_it() {
        let table = wide("a");
        let mut ui = page(&table);
        used(&mut ui, &table);
        let (before, root) = (look(&ui), ui.root());
        ui.clear_children(root);
        settle(&mut ui);
        ui.append(root, div().flex_col().size_full().child(table.el().h(200.)));
        settle(&mut ui);
        assert_eq!(look(&ui), before);
        let arrow = ui.children(titles(&ui)[0].id)[1];
        let paint = ui.paint(arrow).unwrap();
        assert_eq!((paint.opacity, paint.transform.rotate), (1., 180.), "the arrow is there again");
        assert!(rows(&ui).iter().any(|n| n.label == "a40 a40" && n.selected));
        let row = rows(&ui).iter().find(|n| n.label == "a39 a39").unwrap().id;
        click_on(&mut ui, row);
        assert_eq!(table.selected(), Some(39), "and it hears of presses");
    }

    #[test]
    fn a_row_that_is_chosen_while_the_table_is_on_no_page_comes_into_view() {
        let table = wide("a");
        table.select(&mut ui_with(div()), Some(70));
        let mut ui = page(&table);
        let shown =
            |ui: &Ui| rows(ui).iter().any(|n| n.selected && ui.bounds(list(ui)).unwrap().contains(centre(ui, n.id)));
        ui.prepare();
        assert!(shown(&ui));
        let root = ui.root();
        ui.clear_children(root);
        table.select(&mut ui, Some(3));
        table.refresh(&mut ui, 50);
        ui.append(root, div().flex_col().size_full().child(table.el().h(200.)));
        settle(&mut ui);
        assert!(shown(&ui));
        table.refresh(&mut ui, 2);
        settle(&mut ui);
        assert_eq!((rows(&ui).len(), table.selected()), (2, None));
    }

    #[test]
    fn of_two_tables_that_take_turns_in_one_place_each_keeps_its_rows_and_what_the_user_did() {
        let tables = [wide("a"), wide("b")];
        let shown = tables.clone();
        let view = View::new(0, move |&at: &usize, _: &View<usize>| {
            div().flex_col().size_full().child(shown[at].el().h(200.))
        });
        let mut ui = ui_with(view.el());
        let turn = |ui: &mut Ui, to: usize| {
            view.update(ui, |at| *at = to);
            settle(ui);
        };
        used(&mut ui, &tables[0]);
        let first = look(&ui);
        turn(&mut ui, 0);
        assert_eq!(look(&ui), first, "drawn again");
        turn(&mut ui, 1);
        assert_eq!((rows(&ui)[0].label.as_str(), tables[1].selected()), ("b0 b0", None));
        assert_eq!((titles(&ui)[0].label.as_str(), titles(&ui)[0].bounds.w), ("A", 300.));
        tables[1].select(&mut ui, Some(1));
        tables[0].select(&mut ui, Some(41));
        turn(&mut ui, 0);
        assert_eq!((tables[0].selected(), tables[1].selected()), (Some(41), Some(1)));
        assert!(rows(&ui).iter().all(|n| n.label.starts_with('a') && n.selected == n.label.starts_with("a41 ")));
        turn(&mut ui, 1);
        assert!(rows(&ui)[1].selected);
    }

    #[test]
    fn a_table_in_the_place_of_one_that_the_app_dropped_has_nothing_of_it() {
        let view = View::new(vec![wide("a"), wide("b")], |tables: &Vec<Table>, _: &View<Vec<Table>>| {
            div().flex_col().size_full().child(tables[0].el().h(200.))
        });
        let mut ui = ui_with(view.el());
        used(&mut ui, &view.read(|tables| tables[0].clone()));
        // The user closes the first of two tabs, and the second was never open. Then a new one takes its place.
        for name in ["b", "c"] {
            view.update(&mut ui, |tables| {
                tables.remove(0);
                tables.push(wide("c"));
            });
            settle(&mut ui);
            let table = view.read(|tables| tables[0].clone());
            assert_eq!(table.selected(), None);
            assert_eq!(look(&ui), look(&page(&wide(name))));
            used(&mut ui, &table);
        }
    }

    #[test]
    fn a_table_that_a_view_makes_once_and_draws_again_is_one_that_the_app_keeps() {
        let made = RefCell::new([None, None]);
        let view = View::new(0, move |&at: &usize, _: &View<usize>| {
            let table = made.borrow_mut()[at].get_or_insert_with(|| wide(["a", "b"][at])).clone();
            div().flex_col().size_full().child(table.el().h(200.))
        });
        let mut ui = ui_with(view.el());
        view.update(&mut ui, |_| ());
        settle(&mut ui);
        click(&mut ui, point(20., 60.));
        let before = look(&ui);
        view.update(&mut ui, |at| *at = 1);
        settle(&mut ui);
        assert_eq!(look(&ui), look(&page(&wide("b"))));
        view.update(&mut ui, |at| *at = 0);
        settle(&mut ui);
        assert_eq!(look(&ui), before);
    }

    #[test]
    fn a_table_that_a_view_makes_anew_goes_on_also_when_a_handler_of_the_page_uses_it() {
        let view = View::new(0, |_: &usize, _: &View<usize>| {
            let table = wide("a");
            let used = table.clone();
            let clear = div().w(40.).h(20.).on_click(move |ui, _| used.select(ui, None));
            div().flex_col().size_full().child(table.el().h(200.)).child(clear)
        });
        let mut ui = ui_with(view.el());
        click(&mut ui, point(20., 60.));
        for _ in 0..3 {
            view.update(&mut ui, |n| *n += 1);
            settle(&mut ui);
            assert!(rows(&ui)[0].selected);
        }
        click(&mut ui, point(20., 210.));
        settle(&mut ui);
        assert!(rows(&ui).iter().all(|n| !n.selected), "the handler has the table that is seen");
    }

    #[test]
    fn a_table_hears_its_handle_after_an_element_of_it_was_thrown_away() {
        let table = wide("a");
        let mut ui = page(&table);
        drop(table.el());
        table.select(&mut ui, Some(1));
        settle(&mut ui);
        assert!(rows(&ui)[1].selected);
        drop(table.el());
        table.refresh(&mut ui, 1);
        settle(&mut ui);
        assert_eq!(rows(&ui).len(), 1);
    }

    /// What the rows of the table in `place` say, with `>` before the selected one, and its first title with the width.
    fn seen_in(ui: &Ui, place: &Slot) -> (String, String, f32) {
        let place = ui.bounds(place.get().expect("a place")).unwrap();
        let is_here = |n: &AccessNode| n.bounds.y >= place.y && n.bounds.y < place.bottom();
        let row = |n: AccessNode| if n.selected { format!(">{}", n.label) } else { n.label };
        let title = titles(ui).into_iter().find(is_here).expect("a title");
        let rows = rows(ui).into_iter().filter(is_here).map(row).collect::<Vec<_>>().join(" ");
        (rows, title.label, title.bounds.w)
    }

    #[test]
    fn a_table_on_the_page_and_in_a_dialog_shows_each_change_in_both() {
        let data = Rc::new(RefCell::new((0..100).collect::<Vec<i32>>()));
        let (shown, sorted) = (data.clone(), data.clone());
        // It has no row past the last one to give.
        let table = Theme::light()
            .table([Column::new("N", 80.), Column::new("M", 80.)], 100, move |row, column| match column {
                0 => shown.borrow()[row].to_string(),
                _ => "-".into(),
            })
            .on_sort(move |_, _, down| sorted.borrow_mut().sort_by_key(|&n| if down { -n } else { n }));
        let places = [Slot::default(), Slot::default()];
        let place = |at: usize| div().slot(&places[at]).h(150.).flex_col().child(table.el().flex_1());
        let mut ui = ui_with(div().size_full().flex_col().child(place(0)));
        let first = list(&ui);
        ui.scroll_to(first, 900.);
        settle(&mut ui);
        let root = ui.parent(places[0].get().unwrap()).unwrap();
        ui.append(root, place(1));
        settle(&mut ui);
        // The window gets another size too, which the lists hear of only when they are laid out.
        ui.set_viewport(organza::size(300., 310.), 1.);
        data.borrow_mut().truncate(3);
        table.refresh(&mut ui, 3);
        settle(&mut ui);
        let both = |ui: &Ui, rows: &str, title: &str, width: f32| {
            for place in &places {
                assert_eq!(seen_in(ui, place), (rows.into(), title.into(), width));
            }
        };
        both(&ui, "0 - 1 - 2 -", "N", 80.);
        table.select(&mut ui, Some(1));
        both(&ui, "0 - >1 - 2 -", "N", 80.);
        // What the user does in either of them is seen in the other one.
        for (at, rows, title) in [(0, "0 - 1 - 2 -", "N ▲"), (1, "2 - 1 - 0 -", "N ▼")] {
            let y = ui.bounds(places[at].get().unwrap()).unwrap().y;
            click(&mut ui, point(20., y + 10.));
            settle(&mut ui);
            both(&ui, rows, title, 80.);
        }
        let row = ui.bounds(places[1].get().unwrap()).unwrap().y + 2.5 * super::ROW;
        click(&mut ui, point(20., row));
        both(&ui, "2 - >1 - 0 -", "N ▼", 80.);
        let title = titles(&ui)[0].id;
        ui.focus(title);
        ui.key(&Key { name: "right".into(), shift: true, ..Default::default() });
        settle(&mut ui);
        both(&ui, "2 - >1 - 0 -", "N ▼", 80. + super::STEP);
        let cells: Vec<f32> = rows(&ui).iter().map(|n| ui.bounds(ui.children(n.id)[0]).unwrap().w).collect();
        assert_eq!(cells, [80. + super::STEP; 6]);
        ui.remove(places[1].get().unwrap());
        table.select(&mut ui, None);
        assert_eq!(seen_in(&ui, &places[0]).0, "2 - 1 - 0 -");
    }

    #[test]
    fn a_table_that_is_drawn_again_while_a_dialog_shows_it_has_each_row_once() {
        let data = Rc::new(RefCell::new((0..100).collect::<Vec<i32>>()));
        let shown = data.clone();
        let table = Theme::light()
            .table([Column::new("N", 80.)], 100, move |row, _| shown.borrow()[row].to_string())
            .on_sort(|_, _, _| {});
        let place = table.clone();
        let view = View::new(0, move |_: &i32, _: &View<i32>| div().flex_col().child(place.el().h(150.)));
        let mut ui = ui_with(view.el());
        let root = ui.root();
        ui.append(root, div().flex_col().child(table.el().h(150.)));
        settle(&mut ui);
        let count = rows(&ui).len();
        for row in 1..4 {
            view.update(&mut ui, |n| *n += 1);
            settle(&mut ui);
            table.select(&mut ui, Some(row));
            settle(&mut ui);
            assert_eq!((rows(&ui).len(), rows(&ui).iter().filter(|n| n.selected).count()), (count, 2));
            // The user goes on in the first place, and then in the other one.
            for list in ui.access_tree().into_iter().filter(|n| n.role == Role::List).map(|n| n.id).collect::<Vec<_>>()
            {
                ui.focus(list);
                key(&mut ui, "down");
                settle(&mut ui);
                assert_eq!((rows(&ui).len(), rows(&ui).iter().filter(|n| n.selected).count()), (count, 2));
            }
        }
        for title in titles(&ui) {
            click_on(&mut ui, title.id);
            settle(&mut ui);
            assert_eq!(rows(&ui).len(), count);
        }
    }

    #[test]
    fn a_table_that_a_view_makes_anew_takes_a_change_of_the_app_before_the_next_frame() {
        let last = Rc::new(RefCell::new(None));
        let held = last.clone();
        let view = View::new((Theme::light(), 0..100), move |(theme, numbers): &(Theme, Range<usize>), _: &View<_>| {
            let data: Vec<usize> = numbers.clone().collect();
            let table = theme.table([Column::new("N", 80.)], data.len(), move |row, _| data[row].to_string());
            held.replace(Some(table.clone()));
            div().flex_col().child(table.el().h(150.))
        });
        let mut ui = ui_with(view.el());
        let table = || last.borrow().clone().expect("a table");
        let root = ui.root();
        ui.append(root, div().flex_col().child(table().el().h(150.)));
        settle(&mut ui);
        let changes: [fn(&Table, &mut Ui); 2] =
            [|table, ui| table.select(ui, Some(2)), |table, ui| table.refresh(ui, 3)];
        for change in changes {
            let (light, dark) = (Theme::light(), Theme::dark());
            for (theme, numbers) in [(&dark, 20..100), (&light, 4..7), (&dark, 1..4), (&light, 0..90)] {
                // The view waits to be drawn, and has other rows in other colours then.
                view.update(&mut ui, |now| *now = (theme.clone(), numbers.clone()));
                change(&table(), &mut ui);
                settle(&mut ui);
                let labels: Vec<_> = rows(&ui).into_iter().map(|n| n.label).collect();
                let first: Vec<_> = numbers.clone().take(3).flat_map(|n| [n.to_string(), n.to_string()]).collect();
                assert_eq!(labels[..6], first);
                assert_eq!(labels.len() == 6, numbers.len() == 3, "{labels:?}");
                // Of each two rows the first one is on the page, and the other one where the view does not draw.
                let borders: Vec<_> = rows(&ui).into_iter().map(|n| ui.paint(n.id).unwrap().border_color).collect();
                let wanted = [theme, &light].map(|theme| theme.border.opacity(0.5));
                assert!(borders.chunks(2).all(|two| two == wanted), "a row has the colours of another place");
            }
        }
    }

    #[test]
    fn a_table_in_two_windows_asks_for_no_row_that_is_gone() {
        let data = Rc::new(RefCell::new((0..100).collect::<Vec<i32>>()));
        let shown = data.clone();
        let table = Theme::light().table([Column::new("N", 80.)], 100, move |row, _| shown.borrow()[row].to_string());
        let mut windows = [page(&table), page(&table)];
        data.borrow_mut().truncate(30);
        table.refresh(&mut windows[0], 30);
        for ui in &mut windows {
            settle(ui);
            let list = list(ui);
            ui.scroll_to(list, 2000.);
            settle(ui);
        }
    }

    #[test]
    fn a_table_in_two_windows_shows_each_change_in_both() {
        let data = Rc::new(RefCell::new((0..100).collect::<Vec<i32>>()));
        let (shown, sorted) = (data.clone(), data.clone());
        let table = Theme::light()
            .table([Column::new("N", 80.), Column::new("M", 80.)], 100, move |row, column| match column {
                0 => shown.borrow()[row].to_string(),
                _ => "-".into(),
            })
            .on_sort(move |_, _, down| sorted.borrow_mut().sort_by_key(|&n| if down { -n } else { n }));
        let mut windows = two_windows(|| table.el().h(150.));
        let seen = |ui: &Ui| {
            let row = |n: AccessNode| if n.selected { format!(">{}", n.label) } else { n.label };
            let rows: Vec<_> = rows(ui).into_iter().take(4).map(row).collect();
            let cell = ui.children(super::tests::rows(ui)[0].id)[0];
            (rows.join(" "), titles(ui)[0].label.clone(), ui.bounds(cell).unwrap().w)
        };
        let both = |windows: &[Ui; 2], rows: &str, title: &str, width: f32| {
            for ui in windows {
                assert_eq!(seen(ui), (rows.into(), title.into(), width));
            }
        };
        both(&windows, "0 - 1 - 2 - 3 -", "N", 80.);
        for (at, numbers, title) in [(0, [0, 1, 2, 3], "N ▲"), (1, [3, 2, 1, 0], "N ▼")] {
            let width = 80. + at as f32 * super::STEP;
            data.borrow_mut().truncate(4);
            table.refresh(&mut windows[at], 4);
            let row = rows(&windows[at])[1].id;
            click_on(&mut windows[at], row);
            // The window of the user shows it at once, and the other one when that event is over.
            assert_eq!(rows(&windows[at]).iter().filter(|n| n.selected).count(), 1);
            let after = seen(&windows[at]);
            hear(&mut windows);
            both(&windows, &after.0, &after.1, width);
            let title_node = titles(&windows[at])[0].id;
            click_on(&mut windows[at], title_node);
            hear(&mut windows);
            both(&windows, &numbers.map(|n| format!("{n} -")).join(" "), title, width);
            windows[at].focus(title_node);
            windows[at].key(&Key { name: "right".into(), shift: true, ..Default::default() });
            hear(&mut windows);
            both(&windows, &numbers.map(|n| format!("{n} -")).join(" "), title, width + super::STEP);
        }
        // The later one of two changes counts, also where the earlier one is heard of after it.
        table.select(&mut windows[0], Some(1));
        table.select(&mut windows[1], Some(2));
        hear(&mut windows);
        both(&windows, "3 - 2 - >1 - 0 -", "N ▼", 80. + 2. * super::STEP);
        // One that has left its page by then hears of nothing.
        table.select(&mut windows[0], None);
        let root = windows[1].root();
        windows[1].clear_children(root);
        hear(&mut windows);
        assert_eq!((rows(&windows[1]).len(), seen(&windows[0]).0.as_str()), (0, "3 - 2 - 1 - 0 -"));
    }

    #[test]
    fn a_table_goes_with_its_nodes() {
        let table = Theme::light().table(columns(), 100, cell).on_select(|_, _| {});
        let mut ui = page(&table);
        let held = Rc::downgrade(table.0.get());
        drop(table);
        assert!(held.upgrade().is_some(), "the nodes keep it");
        let id = widget(&ui);
        ui.remove(id);
        ui.prepare();
        assert!(held.upgrade().is_none(), "and nothing else does");
    }
}
