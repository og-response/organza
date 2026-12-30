//! A breadcrumb: the way to the place that a page shows.

use std::rc::Rc;

use organza::{Canvas, Cursor, El, FONT_MEDIUM, Menu, MenuItem, Role, Ui, canvas, div, text};

use crate::Theme;
use crate::callback::Callback;
use crate::select::chevron;
use crate::theme::DISABLED;

/// The most places that stand in the row. With more of them those after the first are in a menu.
const MOST: usize = 5;

impl Theme {
    /// The way to where the user is, such as Home › Projects › Organza. `path`
    /// are the places from the outermost, and the last one is the page itself. A
    /// press on another one calls `on_open` with its index, for the app to go
    /// there. Of more than five places the row shows the first and the last
    /// three, and `…` between them opens a menu with the others. A place whose
    /// name has no room is cut. Tab stops at each place that can be opened. Give
    /// it an `access_label`, such as "Path".
    pub fn breadcrumb(&self, path: &[&str], on_open: impl FnMut(&mut Ui, usize) + 'static) -> El {
        let open = Rc::new(Callback::new(on_open));
        let last = path.len().saturating_sub(1);
        // The places in the menu.
        let folded = if path.len() > MOST { 1..path.len() - 3 } else { 0..0 };
        let mut row = Vec::with_capacity(2 * MOST);
        for (index, place) in path.iter().enumerate() {
            if folded.contains(&index) && index != folded.start {
                continue;
            }
            if index > 0 {
                row.push(self.crumb_arrow());
            }
            let open = open.clone();
            row.push(if folded.contains(&index) {
                let names = path[folded.clone()].join(", ");
                let menu = folded.clone().fold(Menu::default(), |menu, index| {
                    let open = open.clone();
                    menu.item(MenuItem::new(path[index], move |ui| _ = open.call(ui, index)))
                });
                let theme = self.clone();
                self.crumb("…").flex_shrink_0().role(Role::Button).access_label(names).access_expanded(false).on_click(
                    move |ui, id| {
                        theme.open_menu_under(ui, id, menu.clone());
                    },
                )
            } else if index == last {
                text(*place)
                    .truncate()
                    .min_w_0()
                    .px(4.)
                    .text_size(self.text_size)
                    .font_weight(FONT_MEDIUM)
                    .text_color(self.text)
            } else {
                self.crumb(place).role(Role::Link).on_click(move |ui, _| _ = open.call(ui, index))
            });
        }
        div().role(Role::Group).flex_row().items_center().min_w_0().gap(4.).disabled_opacity(DISABLED).children(row)
    }

    /// A place that can be opened.
    fn crumb(&self, words: &str) -> El {
        let words = text(words).truncate().min_w_0().text_size(self.text_size).text_color(self.muted);
        div()
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .min_w_0()
            .px(4.)
            .py(2.)
            .rounded(self.radius)
            .hover_bg(self.hover)
            .active_bg(self.pressed)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(words)
    }

    /// The arrow between two places.
    fn crumb_arrow(&self) -> El {
        let ink = self.muted;
        canvas(move |c: &mut Canvas| chevron(c, ink)).flex_shrink_0().w(8.).h(5.).rotate(-90.)
    }
}

#[cfg(test)]
mod tests {
    use organza::{Role, Ui, div};

    use crate::Theme;
    use crate::test_support::*;

    fn told(ui: &Ui) -> Vec<(Role, String)> {
        ui.access_tree().into_iter().skip(1).map(|n| (n.role, n.label)).collect()
    }

    #[test]
    fn each_place_but_the_last_is_a_link_that_gives_its_index() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().breadcrumb(&["Home", "Work", "Plan"], logging(&log)));
        let wanted = [(Role::Link, "Home"), (Role::Link, "Work"), (Role::Text, "Plan")];
        assert_eq!(told(&ui), wanted.map(|(role, label)| (role, label.to_string())));
        let work = child(&ui, widget(&ui), 2);
        click_on(&mut ui, work);
        ui.blur();
        ui.focus(child(&ui, widget(&ui), 0));
        key(&mut ui, "enter");
        assert_eq!(*log.borrow(), [1, 0]);
    }

    #[test]
    fn of_a_long_path_the_middle_is_in_a_menu() {
        let (log, path) = (Log::default(), ["A", "B", "C", "D", "E", "F", "G"]);
        let mut ui = ui_with(Theme::light().breadcrumb(&path, logging(&log)));
        let labels: Vec<_> = told(&ui).into_iter().map(|(_, label)| label).collect();
        assert_eq!(labels, ["A", "B, C, D", "E", "F", "G"]);
        let more = child(&ui, widget(&ui), 2);
        click_on(&mut ui, more);
        let menu = ui.overlays()[0];
        assert_eq!(ui.children(menu).len(), 3);
        let third = child(&ui, menu, 2);
        click_on(&mut ui, third);
        let last_link = child(&ui, widget(&ui), 6);
        click_on(&mut ui, last_link);
        assert_eq!((log.borrow().clone(), ui.overlays().len()), (vec![3, 5], 0));
    }

    #[test]
    fn one_that_is_off_is_dimmed() {
        let theme = Theme::light();
        let ui = ui_with(theme.breadcrumb(&["Home", "Work"], |_, _| {}).disabled(true));
        assert!(focus_drawn(&ui, theme.muted.opacity(0.5)) && !focus_drawn(&ui, theme.muted));
    }

    #[test]
    fn five_places_all_stand_in_the_row_and_none_shows_nothing() {
        let ui = ui_with(Theme::light().breadcrumb(&["A", "B", "C", "D", "E"], |_, _| {}));
        assert_eq!(told(&ui).len(), 5);
        let ui = ui_with(Theme::light().breadcrumb(&[], |_, _| {}));
        assert!(ui.children(widget(&ui)).is_empty());
    }

    #[test]
    fn a_name_without_room_is_cut_and_the_row_keeps_to_its_box() {
        let path = ["A place with quite a long name", "Another one that is as long", "And the page itself"];
        let ui = ui_with(div().w(200.).flex_row().child(Theme::light().breadcrumb(&path, |_, _| {})));
        let row = child(&ui, widget(&ui), 0);
        let last = ui.bounds(child(&ui, row, 4)).expect("laid out");
        assert!(last.x + last.w <= 200.5, "{last:?}");
    }
}
