//! Tables: rows of cells under titles that sort them and set the widths.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Canvas, Cursor, DragPhase, El, IconId, Key, Lasting, Local, NodeId, PressEvent, Role, Slot, Ui, canvas, div, point,
    text,
};

use crate::Theme;
use crate::callback::Callback;
use crate::chosen::Ranges;
use crate::rows::{self, Goal, Listed, Picked, Picture, Rows, Spot};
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
/// Gives the icon of a cell by its row.
type Icons = Rc<dyn Fn(usize) -> Option<IconId>>;

/// The rows to move, and the one that they go before.
type Move = (Vec<usize>, usize);

/// The nodes of a cell. Without an icon the words are the cell.
struct Cells {
    cell: Slot,
    words: Slot,
    picture: Option<Picture>,
}

struct State {
    theme: Given<Theme>,
    columns: Vec<Column>,
    widths: Vec<Cell<f32>>,
    titles: Vec<Title>,
    /// The row of the titles, which follows the rows sideways.
    head: Slot,
    rows: Rows<Vec<Cells>>,
    body: Slot,
    cell: Given<Words>,
    /// The icons of the columns that have some.
    icons: RefCell<Vec<Option<Icons>>>,
    /// The sorted column, and whether the largest comes first.
    sorted: Cell<Option<(usize, bool)>>,
    /// Whether the app has selected rows by itself since the user pressed a title.
    selects: Cell<bool>,
    /// Where a drag of an edge began: the pointer, and the width.
    drag: Cell<(f32, f32)>,
    on_select: RefCell<Option<Callback<usize>>>,
    on_select_rows: RefCell<Option<Callback<Vec<usize>>>>,
    on_move: RefCell<Option<Callback<Move>>>,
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
            icons: RefCell::new(columns.iter().map(|_| None).collect()),
            columns,
            head: Slot::default(),
            rows: Rows::new(self, ROW, 0., count, None),
            body: Slot::default(),
            cell: Given::new(Box::new(cell)),
            sorted: Cell::new(None),
            selects: Cell::default(),
            drag: Cell::new((0., 0.)),
            on_select: RefCell::default(),
            on_select_rows: RefCell::default(),
            on_move: RefCell::default(),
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

    /// Lets the user select several rows, and calls `f` with all that are
    /// selected, from the top down, when other ones are. A press with Command,
    /// or Control on Windows and Linux, adds a row or takes it out, one with
    /// Shift selects up to it, and so do Shift and the arrow keys. Command-A
    /// selects all. [`Table::on_select`] hears of the row that the user is at.
    pub fn on_select_rows(self, f: impl FnMut(&mut Ui, Vec<usize>) + 'static) -> Table {
        self.0.rows.many.set(true);
        *self.0.on_select_rows.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets the user put the selected rows in another place: by a drag, with a
    /// line where they go, or with Option (Alt) and Up or Down. `f` gets the
    /// rows, from the top down, and the row that they go before, which is the
    /// number of rows for the end, and moves them in the app's own data. The
    /// table then shows the rows again, with the moved ones selected, and is
    /// sorted by no column any more.
    ///
    /// ```
    /// use std::cell::RefCell;
    /// use std::rc::Rc;
    ///
    /// use organza_widgets::{Column, Theme};
    ///
    /// let songs = Rc::new(RefCell::new(vec!["Air", "Bolero", "Canon", "Doina"]));
    /// let shown = songs.clone();
    /// let table = Theme::light()
    ///     .table([Column::new("Song", 200.)], 4, move |row, _| shown.borrow()[row].to_string())
    ///     .on_move(move |_, rows, before| {
    ///         let mut songs = songs.borrow_mut();
    ///         let at = before - rows.iter().filter(|&&row| row < before).count();
    ///         let moved: Vec<_> = rows.iter().rev().map(|&row| songs.remove(row)).collect();
    ///         songs.splice(at..at, moved.into_iter().rev());
    ///     });
    /// # let _ = table;
    /// ```
    pub fn on_move(self, mut f: impl FnMut(&mut Ui, Vec<usize>, usize) + 'static) -> Table {
        *self.0.on_move.borrow_mut() = Some(Callback::new(move |ui: &mut Ui, (rows, before)| f(ui, rows, before)));
        self
    }

    /// Puts an icon before the words of each cell of `column`, such as one for
    /// the kind of a file. `icon` gives it by the row. A cell without one keeps
    /// the place free, so that the words stand under each other.
    pub fn icon(self, column: usize, icon: impl Fn(usize) -> Option<IconId> + 'static) -> Table {
        if let Some(icons) = self.0.icons.borrow_mut().get_mut(column) {
            *icons = Some(Rc::new(icon));
        }
        self
    }

    /// Calls `f` with the row that the user opens, by a double press or with Enter.
    pub fn on_open(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Table {
        *self.0.on_open.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets a press on a title sort the rows. `f` puts the app's own data in
    /// order by that column, the largest first when the last argument is true.
    /// The table then shows the rows again, with none selected unless `f` calls
    /// [`Table::select_rows`] or [`Table::select`].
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
        let moved = shared.clone();
        let view = if state.moves() { rows::movable(move || moved.get(), view) } else { view };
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

    /// Shows the data again: there are `count` rows now. The selected rows stay by their number,
    /// so after a sort select those of the same things again with [`Table::select_rows`].
    pub fn refresh(&self, ui: &mut Ui, count: usize) {
        rows::reset_to(&self.0, ui, count, self.0.rows.at(), self.0.rows.chosen());
    }

    /// The selected row. Of several it is the one that the user went to last.
    pub fn selected(&self) -> Option<usize> {
        self.0.rows.selected()
    }

    /// The selected rows, from the top down.
    pub fn selected_rows(&self) -> Vec<usize> {
        self.0.rows.chosen().iter().collect()
    }

    /// Selects `rows` and no other ones, and scrolls to the first of them. It calls neither `on_select` nor
    /// `on_select_rows`. A table without [`Table::on_select_rows`] takes the first one alone.
    pub fn select_rows(&self, ui: &mut Ui, rows: impl IntoIterator<Item = usize>) {
        self.0.selects.set(true);
        let mut chosen = Ranges::from_rows(rows);
        chosen.clip(self.0.rows.count());
        rows::choose(&self.0, ui, chosen.first());
        if self.0.rows.many.get() {
            rows::put(&self.0, ui, chosen);
        }
    }

    /// Selects `row` and scrolls it into view, or selects none. It does not call `on_select`.
    pub fn select(&self, ui: &mut Ui, row: Option<usize>) {
        self.0.selects.set(true);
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
            if let Some(cell) = cells[column].cell.get() {
                set(ui, cell);
            }
        });
    }

    /// Sorts by `column`, or turns the order when it is by that one already.
    fn sort(self: &Rc<Self>, ui: &mut Ui, column: usize) {
        let down = self.sorted.get().is_some_and(|(at, down)| at == column && !down);
        self.show_sorted(ui, Some((column, down)));
        self.selects.set(false);
        if let Some(on_sort) = &*self.on_sort.borrow() {
            on_sort.call(ui, (column, down));
        }
        let count = self.rows.count();
        if self.selects.get() {
            rows::reset_to(self, ui, count, self.rows.at(), self.rows.chosen());
        } else {
            let rows = self.rows.chosen() != Ranges::default();
            rows::reset(self, ui, count, None);
            self.picked(ui, Picked { to: None, rows });
        }
    }

    /// Shows in the titles which column the rows are sorted by, and whether the largest comes first.
    fn show_sorted(&self, ui: &mut Ui, by: Option<(usize, bool)>) {
        if self.sorted.replace(by) == by {
            return;
        }
        for (at, title) in self.titles.iter().enumerate() {
            let sorted = by.is_some_and(|(column, _)| column == at);
            let down = by.is_some_and(|(_, down)| down);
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
    }

    /// The row whose upper edge is the nearest one to `spot`.
    fn before(&self, spot: Spot) -> usize {
        (spot.row.round().max(0.) as usize).min(self.rows.count())
    }

    /// Whether the chosen rows would be in another place before the row `before`.
    fn would_move(&self, before: usize) -> bool {
        let chosen = self.rows.chosen();
        let (Some(first), Some(last)) = (chosen.first(), chosen.last()) else { return false };
        !(chosen.is_run() && (first..=last + 1).contains(&before))
    }

    /// Has the app move the chosen rows before the row `before`, and shows them there.
    fn move_to(self: &Rc<Self>, ui: &mut Ui, before: usize) {
        if !self.would_move(before) {
            return;
        }
        let chosen = self.rows.chosen();
        let start = before - chosen.before(before);
        let at = self.rows.at().map(|at| start + chosen.before(at).min(chosen.len() - 1));
        self.show_sorted(ui, None);
        if let Some(on_move) = &*self.on_move.borrow() {
            on_move.call(ui, (chosen.iter().collect(), before));
        }
        rows::reset_to(self, ui, self.rows.count(), at, Ranges::of(start..start + chosen.len()));
        rows::reveal(self, ui, at);
    }

    /// Moves the chosen rows one place down or up. Those that have others between them come together.
    fn shift(self: &Rc<Self>, ui: &mut Ui, down: bool) {
        let chosen = self.rows.chosen();
        let (Some(first), Some(last)) = (chosen.first(), chosen.last()) else { return };
        let before = if down { (last + 2).min(self.rows.count()) } else { first.saturating_sub(1) };
        self.move_to(ui, before);
    }

    fn open(&self, ui: &mut Ui, row: usize) {
        if let Some(on_open) = &*self.on_open.borrow() {
            on_open.call(ui, row);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if let Some(picked) = rows::key(self, ui, key) {
            self.picked(ui, picked);
            return true;
        }
        if let Some(down) = rows::shift_by(key).filter(|_| self.moves()) {
            self.shift(ui, down);
            return true;
        }
        match self.rows.selected() {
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
        let icons = |state: &State| state.icons.borrow().iter().map(Option::is_some).collect::<Vec<_>>();
        self.columns == next.columns
            && self.on_sort.borrow().is_some() == next.on_sort.borrow().is_some()
            && self.moves() == next.moves()
            && icons(self) == icons(next)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        Callback::go_on_any(&self.on_select, &next.on_select);
        Callback::go_on_any(&self.on_select_rows, &next.on_select_rows);
        Callback::go_on_any(&self.on_move, &next.on_move);
        self.icons.swap(&next.icons);
        Callback::go_on_any(&self.on_open, &next.on_open);
        Callback::go_on_any(&self.on_sort, &next.on_sort);
        self.cell.take(&next.cell);
        if self.theme.go_on(&next.theme) {
            rows::renew(&**self, ui, next);
        }
        let mut chosen = self.rows.chosen();
        if self.rows.many.replace(next.rows.many.get()) && !next.rows.many.get() {
            chosen = Ranges::from_rows(self.rows.selected());
        }
        rows::reset_to(self, ui, next.rows.count(), self.rows.at(), chosen);
    }
}

impl Listed for State {
    type Parts = Vec<Cells>;

    fn rows(&self) -> &Rows<Vec<Cells>> {
        &self.rows
    }

    fn body(&self, body: El) -> El {
        body.slot(&self.body).min_w(self.width())
    }

    fn make(&self) -> (El, Vec<Cells>) {
        let theme = self.theme.get();
        let picture = |icons: &Option<Icons>| icons.is_some().then(Picture::default);
        let cells: Vec<Cells> = self
            .icons
            .borrow()
            .iter()
            .map(|icons| Cells { cell: Slot::default(), words: Slot::default(), picture: picture(icons) })
            .collect();
        let els = cells.iter().enumerate().map(|(column, Cells { cell, words, picture })| {
            let right = self.columns[column].right;
            let words = rows::label(&theme, words).when(right, |el| el.text_right().tabular_numbers());
            let el = match picture {
                None => words,
                Some(_) => {
                    let holder = div().flex_row().items_center().child(words);
                    holder.when(right, El::justify_end)
                }
            };
            self.sized(el.slot(cell).px(PAD), column)
        });
        let row = div().flex_row().items_center().border_b(1.).border_color(theme.border.opacity(0.5)).children(els);
        (row, cells)
    }

    fn fill(&self, ui: &mut Ui, cells: &Vec<Cells>, row: usize) {
        let give = self.cell.get();
        for (column, Cells { cell, words, picture }) in cells.iter().enumerate() {
            if let Some(words) = words.get() {
                ui.set_text(words, &give(row, column));
            }
            let icons = self.icons.borrow()[column].clone();
            if let (Some(picture), Some(icons), Some(cell)) = (picture, icons, cell.get()) {
                picture.show(ui, cell, self.theme.get().muted, icons(row), true);
            }
        }
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, row: usize, press: PressEvent) {
        let picked = rows::press(self, ui, row, press.modifiers);
        self.picked(ui, picked);
        if press.count == 2 && press.modifiers == Default::default() {
            self.open(ui, row);
        }
    }

    fn picked(&self, ui: &mut Ui, picked: Picked) {
        if let (Some(row), Some(on_select)) = (picked.to, &*self.on_select.borrow()) {
            on_select.call(ui, row);
        }
        if let (true, Some(on_select_rows)) = (picked.rows, &*self.on_select_rows.borrow()) {
            on_select_rows.call(ui, self.rows.chosen().iter().collect());
        }
    }

    fn moves(&self) -> bool {
        self.on_move.borrow().is_some()
    }

    fn goal(&self, spot: Spot) -> Option<Goal> {
        let before = self.before(spot);
        self.would_move(before).then_some(Goal::Line { before, left: 0. })
    }

    fn moved(self: &Rc<Self>, ui: &mut Ui, spot: Spot) {
        self.move_to(ui, self.before(spot));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{AccessNode, Event, Key, KeyModifiers, NodeId, Point, Role, Ui, div, point};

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

    /// A press at the middle of the row that shows `row`, with modifiers, and the release.
    fn press_row(ui: &mut Ui, row: usize, modifiers: KeyModifiers) {
        ui.set_modifiers(modifiers);
        click(ui, middle(ui, row));
        ui.set_modifiers(KeyModifiers::default());
    }

    fn middle(ui: &Ui, row: usize) -> Point {
        let row = rows(ui).into_iter().find(|n| n.index == Some(row)).expect("in view").bounds;
        point(row.x + 30., row.y + row.h / 2.)
    }

    fn with(name: &str, shift: bool, command: bool, option: bool) -> Key {
        Key { name: name.into(), shift, command, option, ..Default::default() }
    }

    const SHIFT: KeyModifiers = KeyModifiers { shift: true, control: false, option: false, command: false };
    const COMMAND: KeyModifiers = KeyModifiers { shift: false, control: false, option: false, command: true };

    #[test]
    fn command_and_shift_select_several_rows() {
        let (one, all) = (Log::default(), Log::default());
        let table = Theme::light().table(columns(), 100, cell);
        let table = table.on_select(logging(&one)).on_select_rows(logging(&all));
        let mut ui = page(&table);
        press_row(&mut ui, 1, KeyModifiers::default());
        press_row(&mut ui, 3, COMMAND);
        press_row(&mut ui, 4, SHIFT);
        press_row(&mut ui, 1, KeyModifiers { shift: true, ..COMMAND });
        press_row(&mut ui, 2, COMMAND);
        assert_eq!(*all.borrow(), [vec![1], vec![1, 3], vec![3, 4], vec![1, 2, 3, 4], vec![1, 3, 4]]);
        assert_eq!(*one.borrow(), [1, 3, 4, 1], "the row that the user is at, when it is selected");
        assert_eq!((table.selected(), table.selected_rows()), (Some(1), vec![1, 3, 4]));
        let filled: Vec<_> = rows(&ui).into_iter().filter(|n| n.selected).filter_map(|n| n.index).collect();
        assert_eq!(filled, [1, 3, 4]);
        press_row(&mut ui, 4, KeyModifiers::default());
        assert_eq!(table.selected_rows(), [4], "a plain press selects one");
    }

    #[test]
    fn shift_with_the_arrows_selects_up_to_a_row_and_command_a_selects_all() {
        let table = Theme::light().table(columns(), 1_000_000, cell).on_select_rows(|_, _| {});
        let mut ui = page(&table);
        press_row(&mut ui, 2, KeyModifiers::default());
        ui.key(&with("down", true, false, false));
        ui.key(&with("down", true, false, false));
        assert_eq!(table.selected_rows(), [2, 3, 4]);
        (0..3).for_each(|_| _ = ui.key(&with("up", true, false, false)));
        assert_eq!(table.selected_rows(), [1, 2], "it turns at the row where it began");
        ui.key(&with("end", true, false, false));
        assert_eq!(table.selected_rows().len(), 999_998);
        assert!(ui.key(&with("a", false, true, false)));
        assert_eq!(table.selected_rows().len(), 1_000_000);
        key(&mut ui, "home");
        assert_eq!(table.selected_rows(), [0]);
    }

    #[test]
    fn a_table_for_one_row_takes_no_more_than_one() {
        let table = Theme::light().table(columns(), 100, cell);
        let mut ui = page(&table);
        press_row(&mut ui, 1, KeyModifiers::default());
        press_row(&mut ui, 3, COMMAND);
        press_row(&mut ui, 4, SHIFT);
        assert!(!ui.key(&with("a", false, true, false)) && !ui.key(&with("up", true, false, false)));
        assert_eq!(table.selected_rows(), [4]);
        table.select_rows(&mut ui, [5, 3]);
        assert_eq!(table.selected_rows(), [3]);
    }

    #[test]
    fn rows_selected_from_code_stay_when_the_data_changes_as_far_as_they_are_there() {
        let all = Log::default();
        let table = Theme::light().table(columns(), 100, cell).on_select_rows(logging(&all));
        let mut ui = page(&table);
        table.select_rows(&mut ui, [50, 7, 6, 200]);
        assert_eq!((table.selected(), table.selected_rows()), (Some(6), vec![6, 7, 50]));
        table.refresh(&mut ui, 7);
        assert_eq!((table.selected_rows(), all.borrow().len()), (vec![6], 0));
        table.select(&mut ui, None);
        assert_eq!((table.selected(), table.selected_rows()), (None, vec![]));
    }

    #[test]
    fn a_title_keeps_the_rows_that_the_app_selects_as_it_sorts_and_tells_of_none_otherwise() {
        for keeps in [true, false] {
            let all = Log::default();
            let shown = Rc::new(RefCell::new(None::<Table>));
            let handle = shown.clone();
            let table =
                Theme::light().table(columns(), 6, cell).on_select_rows(logging(&all)).on_sort(move |ui, _, _| {
                    if let (true, Some(table)) = (keeps, &*handle.borrow()) {
                        // The rows are the other way round now.
                        let rows: Vec<usize> = table.selected_rows().into_iter().map(|row| 5 - row).collect();
                        table.refresh(ui, 6);
                        table.select_rows(ui, rows);
                    }
                });
            *shown.borrow_mut() = Some(table.clone());
            let mut ui = page(&table);
            press_row(&mut ui, 1, KeyModifiers::default());
            press_row(&mut ui, 3, COMMAND);
            all.borrow_mut().clear();
            let title = titles(&ui)[0].id;
            click_on(&mut ui, title);
            settle(&mut ui);
            let selected: Vec<_> = rows(&ui).iter().filter(|row| row.selected).filter_map(|row| row.index).collect();
            if keeps {
                assert_eq!((selected, table.selected_rows(), all.borrow().len()), (vec![2, 4], vec![2, 4], 0));
            } else {
                assert_eq!((selected, table.selected_rows()), (vec![], vec![]));
                assert_eq!(*all.borrow(), [Vec::<usize>::new()]);
                click_on(&mut ui, title);
                assert_eq!(all.borrow().len(), 1, "none were selected before either");
            }
        }
    }

    /// A table of the letters of `letters`, in one column, whose rows move in it.
    fn letters(letters: &str) -> (Table, Rc<RefCell<Vec<char>>>) {
        let data = Rc::new(RefCell::new(letters.chars().collect::<Vec<char>>()));
        let (shown, moved) = (data.clone(), data.clone());
        let table = Theme::light()
            .table([Column::new("Letter", 80.)], letters.len(), move |row, _| shown.borrow()[row].to_string())
            .on_select_rows(|_, _| {})
            .on_sort(|_, _, _| {})
            .on_move(move |_, rows, before| {
                let mut data = moved.borrow_mut();
                let at = before - rows.iter().filter(|&&row| row < before).count();
                let taken: Vec<char> = rows.iter().rev().map(|&row| data.remove(row)).collect();
                data.splice(at..at, taken.into_iter().rev());
            });
        (table, data)
    }

    fn word(data: &Rc<RefCell<Vec<char>>>) -> String {
        data.borrow().iter().collect()
    }

    /// Where the line is drawn that shows where the rows go, if there is one.
    fn line(ui: &Ui) -> Option<f32> {
        let body = ui.children(list(ui))[0];
        let last = *ui.children(body).last()?;
        let is_row = rows(ui).iter().any(|row| row.id == last);
        ui.bounds(last).filter(|_| !is_row && ui.style(last).is_some()).map(|line| line.y + line.h / 2.)
    }

    #[test]
    fn a_drag_moves_the_selected_rows_with_a_line_where_they_go() {
        let (table, data) = letters("abcdef");
        let mut ui = page(&table);
        press_row(&mut ui, 0, KeyModifiers::default());
        press_row(&mut ui, 2, COMMAND);
        let (from, to) = (middle(&ui, 2), middle(&ui, 4));
        press(&mut ui, from);
        assert_eq!(table.selected_rows(), [0, 2], "they stay selected under the press");
        move_to(&mut ui, point(to.x, to.y + 6.));
        assert_eq!(line(&ui), Some(rows(&ui)[5].bounds.y));
        release(&mut ui, point(to.x, to.y + 6.));
        assert_eq!((word(&data).as_str(), table.selected_rows()), ("bdeacf", vec![3, 4]));
        assert_eq!((table.selected(), line(&ui)), (Some(4), None), "the user is still at c");
        ui.prepare();
        assert!(!ui.wants_frame(), "it rests");
        // A click on one of them selects it alone.
        let at = middle(&ui, 3);
        click(&mut ui, at);
        assert_eq!(table.selected_rows(), [3]);
    }

    #[test]
    fn a_drag_to_where_the_rows_are_and_one_that_escape_ends_move_nothing() {
        let (table, data) = letters("abcd");
        let mut ui = page(&table);
        let (from, last) = (middle(&ui, 1), middle(&ui, 3));
        press(&mut ui, from);
        move_to(&mut ui, point(from.x + 20., from.y + 12.));
        release(&mut ui, point(from.x + 20., from.y + 12.));
        assert_eq!(word(&data), "abcd");
        press(&mut ui, from);
        move_to(&mut ui, last);
        assert!(key(&mut ui, "escape"));
        assert_eq!(line(&ui), None);
        release(&mut ui, last);
        assert_eq!(word(&data), "abcd");
    }

    #[test]
    fn rows_of_another_table_are_not_taken() {
        let ((one, first), (two, second)) = (letters("abc"), letters("xyz"));
        let page = div().flex_col().size_full().child(one.el().h(140.)).child(two.el().h(140.));
        let mut ui = ui_with(page);
        let from = middle(&ui, 0);
        let to = ui
            .access_tree()
            .into_iter()
            .filter(|n| n.role == Role::ListItem)
            .max_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
        let to = to.unwrap().bounds;
        press(&mut ui, from);
        move_to(&mut ui, point(to.x + 20., to.y + 28.));
        assert!(ui.dragged().is_some());
        release(&mut ui, point(to.x + 20., to.y + 28.));
        assert_eq!((word(&first).as_str(), word(&second).as_str()), ("abc", "xyz"));
    }

    #[test]
    fn a_drag_near_the_bottom_scrolls_and_rests_after() {
        let (table, _) = letters(&"abcdefghijklmnopqrstuvwxyz".repeat(4));
        let mut ui = page(&table);
        let view = list(&ui);
        let (from, bounds) = (middle(&ui, 1), ui.bounds(view).unwrap());
        press(&mut ui, from);
        move_to(&mut ui, point(from.x, bounds.bottom() - 4.));
        let start = std::time::Instant::now();
        for step in 1..40 {
            ui.advance_to(start + step * std::time::Duration::from_millis(20));
            ui.prepare();
        }
        assert!(ui.scroll_y(view).unwrap() > 200., "{:?}", ui.scroll_y(view));
        assert!(line(&ui).is_some());
        release(&mut ui, point(from.x, bounds.bottom() - 4.));
        ui.prepare();
        assert!(table.selected().unwrap() > 8 && !ui.wants_frame());
    }

    #[test]
    fn option_with_up_and_down_moves_the_selected_rows_and_they_are_sorted_no_more() {
        let (table, data) = letters("abcd");
        let mut ui = page(&table);
        let title = titles(&ui)[0].id;
        click_on(&mut ui, title);
        assert_eq!(titles(&ui)[0].label, "Letter ▲");
        press_row(&mut ui, 1, KeyModifiers::default());
        ui.key(&with("down", true, false, false));
        assert!(ui.key(&with("down", false, false, true)));
        assert_eq!((word(&data).as_str(), table.selected_rows()), ("adbc", vec![2, 3]));
        assert_eq!(titles(&ui)[0].label, "Letter");
        assert!(ui.key(&with("down", false, false, true)), "they are at the end");
        assert_eq!(word(&data), "adbc");
        (0..3).for_each(|_| _ = ui.key(&with("up", false, false, true)));
        assert_eq!((word(&data).as_str(), table.selected_rows()), ("bcad", vec![0, 1]));
    }

    #[test]
    fn an_icon_stands_before_the_words_and_leaves_its_place_free_without_one() {
        let icon = an_icon();
        let table = Theme::light().table(columns(), 100, cell).icon(0, move |row| (row != 1).then_some(icon));
        let mut ui = page(&table);
        let words = |ui: &Ui, row: usize| {
            let cell = ui.children(rows(ui)[row].id)[0];
            let words = ui.children(cell)[1];
            (ui.text(words).unwrap().to_string(), ui.bounds(words).unwrap().x)
        };
        let ((first, x), (second, other)) = (words(&ui, 0), words(&ui, 1));
        assert_eq!((first.as_str(), second.as_str(), x), ("name 0", "name 1", other));
        let cell = ui.bounds(ui.children(rows(&ui)[0].id)[0]).unwrap();
        assert_eq!(x, cell.x + super::PAD + 22.);
        assert_eq!(rows(&ui)[0].label, "name 0 size 0 kind 0", "a screen reader hears the words alone");
        // A row that showed one without an icon shows one with it.
        table.select(&mut ui, Some(50));
        ui.prepare();
        assert_eq!(words(&ui, 1).1, x);
    }
}
