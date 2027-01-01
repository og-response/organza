//! Tools in a row, of which those without room go into a menu.

use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use organza::style::Display;
use organza::{
    AccessValue, Canvas, Color, Corners, El, IconId, Lasting, Local, Menu, MenuItem, NodeId, Rect, Role, Slot, Ui,
    canvas, div, icon,
};

use crate::Theme;
use crate::button::ICON;
use crate::glance::on_width;
use crate::outline::move_focus;
use crate::theme::{EDGE, ON};
use crate::value::Given;

/// The space between two tools.
const GAP: f32 = 6.;

/// A tool of a [`Theme::tool_row`]: an item of a menu, which stands in the row as a button while there is room.
#[derive(Clone)]
pub struct Tool {
    item: MenuItem,
    icon: Option<IconId>,
}

impl Tool {
    /// A tool that does what `item` does, with its title as the words on the button.
    pub fn new(item: MenuItem) -> Tool {
        Tool { item, icon: None }
    }

    /// Shows a picture in place of the title, which is then in a tooltip with the key of the item.
    pub fn icon(mut self, icon: IconId) -> Tool {
        self.icon = Some(icon);
        self
    }
}

impl From<MenuItem> for Tool {
    fn from(item: MenuItem) -> Tool {
        Tool::new(item)
    }
}

/// The nodes of a tool.
#[derive(Clone, Default)]
struct Place {
    /// All of it, with the space before it.
    whole: Slot,
    /// What lies under icons in a theme without borders.
    ground: Slot,
    face: Slot,
}

struct ToolRow {
    theme: Given<Theme>,
    tools: Given<Vec<Tool>>,
    cells: Given<Vec<Place>>,
    more: Slot,
    /// How wide each tool is. Empty before the first layout.
    widths: RefCell<Vec<f32>>,
    /// What they were measured for.
    look: Cell<u32>,
    /// How many tools have room.
    shown: Cell<usize>,
}

fn show(ui: &mut Ui, slot: &Slot, on: bool) {
    if let Some(id) = slot.get() {
        ui.set_style(id, |s| s.display = if on { Display::Flex } else { Display::None });
    }
}

impl ToolRow {
    /// Shows as many tools as have room in `room`, and the button for the others when there are any.
    fn fit(&self, ui: &mut Ui, room: f32) {
        let cells = self.cells.get();
        if self.widths.borrow().is_empty() {
            // All of them show in the first layout.
            let width = |cell: &Place| cell.whole.get().and_then(|id| ui.layout_size(id)).map_or(0., |size| size.w);
            *self.widths.borrow_mut() = cells.iter().map(width).collect();
        }
        let widths = self.widths.borrow();
        let fits = |room: f32| {
            let mut end = -GAP;
            widths.iter().take_while(|w| (end += **w + GAP, end <= room + 0.5).1).count()
        };
        let mut shown = fits(room);
        if shown < cells.len() {
            shown = fits(room - self.theme.get().control_height() - GAP);
        }
        self.shown.set(shown);
        let focused = ui.focused();
        let loses = cells[shown..].iter().any(|cell| focused.is_some() && cell.face.get() == focused);
        for (i, cell) in cells.iter().enumerate() {
            show(ui, &cell.whole, i < shown);
        }
        show(ui, &self.more, shown < cells.len());
        if let Some(more) = self.more.get().filter(|_| loses) {
            move_focus(ui, more);
        }
    }

    /// Without borders, icons beside each other lie on one capsule.
    fn join(&self, ui: &mut Ui, shown: usize) {
        let theme = self.theme.get();
        if theme.has_borders {
            return;
        }
        let tools = self.tools.get();
        let is_icon = |at: usize| at < shown && tools[at].icon.is_some();
        for (at, cell) in self.cells.get().iter().enumerate().filter(|&(at, _)| is_icon(at)) {
            let Some(ground) = cell.ground.get() else { continue };
            let start = if at > 0 && is_icon(at - 1) { 0. } else { theme.round() };
            let end = if is_icon(at + 1) { 0. } else { theme.round() };
            ui.set_paint(ground, |p| {
                (p.bg, p.radius) = (theme.resting()[0], Corners { tl: start, bl: start, tr: end, br: end });
            });
        }
    }

    /// Asks each tool again whether it can be used and whether it is on.
    fn ask(&self, ui: &mut Ui) {
        self.join(ui, self.shown.get());
        let theme = self.theme.get();
        for (tool, cell) in self.tools.get().iter().zip(self.cells.get().iter()) {
            let Some(face) = cell.face.get() else { continue };
            let is_enabled = tool.item.is_enabled(ui);
            ui.set_disabled(face, !is_enabled);
            let Some(on) = tool.item.is_checked(ui) else { continue };
            let [fill, hover, pressed, edge] = theme.tool_look(tool.icon.is_some(), on);
            ui.set_paint(face, |p| (p.bg, p.border_color) = (fill, edge));
            ui.set_hover(face, |r| r.bg = Some(hover));
            ui.set_active(face, |r| r.bg = Some(pressed));
            ui.set_access(face, |a| (a.role, a.value) = (Some(Role::CheckBox), AccessValue::Toggled(on)));
        }
    }

    fn use_tool(&self, ui: &mut Ui, face: NodeId, index: usize) {
        let Some(item) = self.tools.get().get(index).map(|tool| tool.item.clone()) else { return };
        match item.menu() {
            Some(menu) => _ = self.theme.get().open_menu_under(ui, face, menu.clone()),
            None => {
                item.run(ui);
                self.ask(ui);
            }
        }
    }

    /// The menu of the tools that have no room.
    fn others(&self) -> Menu {
        let tools = self.tools.get();
        tools[self.shown.get().min(tools.len())..]
            .iter()
            .fold(Menu::default(), |menu, tool| menu.item(tool.item.clone()))
    }
}

impl Lasting for ToolRow {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.theme.take(&next.theme);
        self.tools.take(&next.tools);
        self.cells.take(&next.cells);
        if self.look.replace(next.look.get()) != next.look.get() {
            // They are measured in the layout of this frame, for which all have to show.
            self.widths.borrow_mut().clear();
            self.cells.get().iter().for_each(|cell| show(ui, &cell.whole, true));
        }
        self.ask(ui);
    }
}

/// A number for all that the widths of the tools depend on. Another one has them measured again.
fn look(theme: &Theme, tools: &[Tool]) -> u32 {
    let mut hasher = DefaultHasher::new();
    (theme.text_size.to_bits(), theme.control.to_bits()).hash(&mut hasher);
    for tool in tools {
        (tool.item.title(), tool.icon.is_some(), tool.item.menu().is_some()).hash(&mut hasher);
    }
    (hasher.finish() % 1_000_000) as u32
}

/// Three dots.
fn dots(ink: Color) -> El {
    let draw = move |c: &mut Canvas| {
        for x in [1., 6.5, 12.] {
            c.rounded_rect(Rect::new(x, 5.5, 3., 3.), Corners::all(1.5), ink);
        }
    };
    canvas(draw).w(16.).h(14.)
}

impl Theme {
    /// The fill of a tool, its fill under the pointer and while it is held down, and its edge.
    fn tool_look(&self, is_quiet: bool, on: bool) -> [Color; 4] {
        let clear = Color::TRANSPARENT;
        let [fill, edge] = if is_quiet { [clear, clear] } else { [self.resting()[0], self.edge()] };
        if on {
            [ON, ON + 0.06, ON + 0.12, EDGE].map(|tint| self.surface.lerp(self.accent, tint))
        } else {
            [fill, self.hover, self.pressed, edge]
        }
    }

    /// Tools side by side, for a [`Theme::toolbar`] or a [`Theme::window_bar`],
    /// that never run out of it: those that have no room are in a menu behind
    /// three dots, which `more` names for a screen reader. Put what matters most first. Each
    /// is an item of a menu, so the same one serves the menu bar, a context menu and this row. One with
    /// `checked_when` stays pressed while it is on, and one with `submenu` opens that.
    ///
    /// The row takes the width that is left. Beside it stand what must never fold, such as the main button of the
    /// page. A tool is asked whether it is enabled and checked when the row is drawn, also again by a
    /// [`View`](organza::View), and after a press on a tool.
    ///
    /// ```
    /// use organza::MenuItem;
    /// use organza_widgets::{Theme, Tool};
    ///
    /// let theme = Theme::light();
    /// let tools = ["Reply", "Forward", "Archive", "Move to folder"]
    ///     .map(|name| Tool::new(MenuItem::new(name, move |_| println!("{name}"))));
    /// let bar = theme.toolbar().child(theme.tool_row(tools, "More")).child(theme.primary_button("New"));
    /// # let _ = bar;
    /// ```
    pub fn tool_row<T: Into<Tool>>(&self, tools: impl IntoIterator<Item = T>, more: &str) -> El {
        let tools: Vec<Tool> = tools.into_iter().map(Into::into).collect();
        let row = Rc::new(ToolRow {
            theme: Given::new(self.clone()),
            cells: Given::new(tools.iter().map(|_| Place::default()).collect()),
            look: Cell::new(look(self, &tools)),
            tools: Given::new(tools),
            more: Slot::default(),
            widths: RefCell::default(),
            shown: Cell::default(),
        });
        let shared = Local::of(&row);
        let cells: Vec<El> = row
            .tools
            .get()
            .iter()
            .zip(row.cells.get().iter())
            .enumerate()
            .map(|(i, (tool, cell))| {
                let [fill, hover, pressed, edge] = self.tool_look(tool.icon.is_some(), false);
                let title = tool.item.title();
                let face = self.pressable(fill, hover, pressed, edge);
                let ink = if tool.item.is_danger() { self.danger } else { self.text };
                let face = match tool.icon {
                    Some(id) => {
                        let face = face.access_label(title).flex_shrink_0().size(self.control_height());
                        face.child(icon(id).size(ICON).text_color(ink))
                    }
                    None => {
                        let arrow = tool.item.menu().map(|_| self.arrow_down(self.muted));
                        self.wordy(face).gap(8.).child(self.button_words(title).text_color(ink)).children(arrow)
                    }
                };
                let used = shared.clone();
                let face = face
                    .slot(&cell.face)
                    .when(tool.item.menu().is_some(), |face| face.access_expanded(false))
                    .on_click(move |ui, face| used.get().use_tool(ui, face, i));
                let face = match (tool.icon, tool.item.key()) {
                    (Some(_), Some(key)) => self.tooltip(face, &format!("{title}  {}", key.label())),
                    (Some(_), None) => self.tooltip(face, title),
                    _ => face,
                };
                let whole = div().key(i).slot(&cell.whole).flex_row().flex_shrink_0();
                if self.has_borders {
                    return whole.child(face);
                }
                let is_joined = i > 0 && tool.icon.is_some() && row.tools.get()[i - 1].icon.is_some();
                let space = if i > 0 && !is_joined { GAP } else { 0. };
                whole.pl(space).child(div().slot(&cell.ground).flex_row().child(face))
            })
            .collect();
        let (opened, sized) = (shared.clone(), shared.clone());
        let clear = Color::TRANSPARENT;
        let others = self
            .pressable(clear, self.hover, self.pressed, clear)
            .key("more")
            .slot(&row.more)
            .access_label(more)
            .access_expanded(false)
            .flex_shrink_0()
            .size(self.control_height())
            .hidden()
            .child(dots(self.text))
            .on_click(move |ui, button| {
                let row = opened.get();
                let (theme, menu) = (row.theme.get(), row.others());
                theme.open_menu_under(ui, button, menu);
            });
        div()
            .local(&shared)
            .relative()
            .flex_1()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(if self.has_borders { GAP } else { 0. })
            .children(cells)
            .child(others)
            .child(
                on_width(move |ui, width| {
                    let row = sized.get();
                    row.fit(ui, width);
                    row.ask(ui);
                })
                // It is told of another height in it as of another width, and so of other tools.
                .child(div().h(1. + row.look.get() as f32)),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::{AccessValue, MenuItem, Role, Ui, View, div};

    use super::Tool;
    use crate::test_support::*;
    use crate::{Rolyn, Theme};

    const NAMES: [&str; 5] = ["Reply", "Forward", "Archive", "Move to folder", "Print"];

    fn row(width: f32, log: &Log<&'static str>) -> Ui {
        let tools = NAMES.map(|name| {
            let log = log.clone();
            Tool::new(MenuItem::new(name, move |_| log.borrow_mut().push(name)))
        });
        let theme = Theme::light();
        let bar = theme.toolbar().child(theme.tool_row(tools, "More")).child(theme.primary_button("New"));
        ui_with(div().w(width).flex_col().child(bar))
    }

    fn buttons(ui: &Ui) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Button).map(|n| n.label).collect()
    }

    fn click_the(ui: &mut Ui, label: &str) {
        let at = ui.access_tree().into_iter().find(|n| n.label == label).expect(label).bounds.center();
        click(ui, at);
    }

    #[test]
    fn tools_without_room_are_in_the_menu_and_do_the_same_there() {
        let log = Log::default();
        let mut ui = row(300., &log);
        let shown = buttons(&ui);
        let count = shown.len() - 2;
        assert!((1..5).contains(&count), "{shown:?}");
        assert_eq!(
            (&shown[..count], &shown[count..]),
            (&NAMES.map(String::from)[..count], &["More".into(), "New".into()][..])
        );
        let end = ui.access_tree().into_iter().map(|n| n.bounds.right()).fold(0., f32::max);
        assert!(end <= 300.01, "nothing runs out of the bar: {end}");
        click_the(&mut ui, "Reply");
        click_the(&mut ui, "More");
        let items: Vec<_> =
            ui.access_tree().into_iter().filter(|n| n.role == Role::MenuItem).map(|n| n.label).collect();
        assert_eq!(items, NAMES[count..]);
        click_the(&mut ui, "Print");
        assert_eq!(*log.borrow(), ["Reply", "Print"]);
    }

    #[test]
    fn a_wide_row_has_all_tools_and_no_menu() {
        let log = Log::default();
        let mut ui = row(2000., &log);
        ui.set_window(organza::size(2000., 300.), 1.);
        ui.prepare();
        assert_eq!(buttons(&ui), ["Reply", "Forward", "Archive", "Move to folder", "Print", "New"]);
    }

    #[test]
    fn it_folds_and_unfolds_with_the_window_and_the_focus_is_not_lost() {
        let tools = NAMES.map(|name| MenuItem::new(name, |_| {}));
        let theme = Theme::light();
        let mut ui = ui_with(div().w_full().flex_row().child(theme.tool_row(tools, "More")));
        let at = |ui: &mut Ui, width: f32| {
            ui.set_window(organza::size(width, 300.), 1.);
            ui.prepare();
            buttons(ui).len()
        };
        assert_eq!(at(&mut ui, 1000.), 5);
        (0..5).for_each(|_| tab(&mut ui));
        assert_eq!(at(&mut ui, 60.), 1, "there is always a way to the tools");
        let focused = ui.access_tree().into_iter().find(|n| n.focused).map(|n| n.label);
        assert_eq!(focused.as_deref(), Some("More"));
        assert_eq!(at(&mut ui, 1000.), 5);
    }

    #[test]
    fn a_tool_shows_whether_it_is_on_and_whether_it_can_be_used() {
        let on = Rc::new(Cell::new(false));
        let (set, is_on, other) = (on.clone(), on.clone(), on.clone());
        let tools = [
            MenuItem::new("Bold", move |_| set.set(!set.get())).checked_when(move |_| is_on.get()),
            MenuItem::new("Clear", |_| {}).enabled_when(move |_| other.get()),
        ];
        let mut ui = ui_with(Theme::light().tool_row(tools, "More"));
        let state = |ui: &Ui| {
            let tree = ui.access_tree();
            let find = |name: &str| tree.iter().find(|n| n.label == name).cloned().unwrap();
            (find("Bold").value, find("Clear").disabled)
        };
        assert_eq!(state(&ui), (AccessValue::Toggled(false), true));
        click_the(&mut ui, "Bold");
        assert_eq!(state(&ui), (AccessValue::Toggled(true), false));
    }

    #[test]
    fn a_view_that_draws_it_again_keeps_it_folded_and_measures_new_names() {
        let view = View::new(0, |more: &usize, _: &View<usize>| {
            let tools: Vec<Tool> = NAMES.iter().take(3 + more).map(|n| MenuItem::new(*n, |_| {}).into()).collect();
            div().w(220.).flex_col().child(Theme::light().tool_row(tools, "More"))
        });
        let mut ui = ui_with(view.el());
        let before = buttons(&ui);
        assert_eq!(before.last().map(String::as_str), Some("More"));
        view.update(&mut ui, |_| {});
        ui.prepare();
        assert_eq!(buttons(&ui), before);
        view.update(&mut ui, |more| *more = 2);
        ui.prepare();
        assert_eq!(buttons(&ui), before, "the new ones are in the menu");
        click_the(&mut ui, "More");
        let items = ui.access_tree().into_iter().filter(|n| n.role == Role::MenuItem).count();
        assert_eq!(items + before.len() - 1, 5);
    }

    #[test]
    fn without_borders_icons_beside_each_other_lie_on_one_capsule() {
        let theme = Rolyn::default().light();
        let tool = |name: &str| Tool::new(MenuItem::new(name, |_| {}));
        let tools = [tool("A").icon(an_icon()), tool("B").icon(an_icon()), tool("Words"), tool("C").icon(an_icon())];
        let mut ui = ui_with(div().w(500.).flex_row().child(theme.tool_row(tools, "More")));
        ui.prepare();
        let faces = ui.access_tree().into_iter().filter(|n| n.role == Role::Button);
        let grounds: Vec<_> = faces.filter_map(|n| ui.parent(n.id)).collect();
        let look = |index: usize| ui.paint(grounds[index]).map(|p| (p.bg, p.radius.tl, p.radius.tr)).unwrap();
        let round = theme.round();
        assert_eq!(look(0), (theme.pressed, round, 0.));
        assert_eq!(look(1), (theme.pressed, 0., round));
        assert_eq!(look(3), (theme.pressed, round, round));
        let place = |index: usize| ui.bounds(grounds[index]).unwrap();
        assert_eq!(place(0).right(), place(1).x);
        assert!(place(2).x > place(1).right() && place(3).x > place(2).right());
    }
}
