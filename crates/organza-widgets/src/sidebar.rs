//! A sidebar: the places of an app under each other, of which one is open.

use organza::{Color, Cursor, El, FONT_SEMIBOLD, IconId, Role, Slot, Ui, div, icon, text};

use crate::badge::initials;
use crate::button::ICON;
use crate::choice::Choice;
use crate::{Theme, Value};

/// The width of a sidebar that the app does not size, and of one with the icons alone.
const WIDTH: f32 = 220.;
const RAIL: f32 = 56.;
/// The height of a place.
const ROW: f32 = 34.;
/// The space around the places, and between two of them.
const PADDING: f32 = 8.;
const GAP: f32 = 2.;
/// The size of a title over places and of a badge, as a share of the theme's.
const SMALL: f32 = 0.8;
/// The side of the dot that stands for a badge.
const DOT: f32 = 8.;

/// A place in a [`Theme::sidebar`]. A `&str` is one with a title alone.
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarItem {
    title: String,
    icon: Option<IconId>,
    badge: String,
    section: String,
}

impl SidebarItem {
    /// A place with `title`.
    pub fn new(title: impl Into<String>) -> SidebarItem {
        SidebarItem { title: title.into(), icon: None, badge: String::new(), section: String::new() }
    }

    /// The icon before the title.
    pub fn icon(mut self, icon: IconId) -> SidebarItem {
        self.icon = Some(icon);
        self
    }

    /// A word or a count at the right, such as "12". Empty words show nothing.
    pub fn badge(mut self, words: impl Into<String>) -> SidebarItem {
        self.badge = words.into();
        self
    }

    /// Starts a new part of the sidebar with this place, with `title` over it.
    pub fn section(mut self, title: impl Into<String>) -> SidebarItem {
        self.section = title.into();
        self
    }
}

impl From<&str> for SidebarItem {
    fn from(title: &str) -> SidebarItem {
        SidebarItem::new(title)
    }
}

impl Theme {
    /// The places of an app under each other, with the `chosen` one marked. A
    /// press on another one marks it and calls `on_change` with its index, for
    /// the app to show its page. Tab stops at the chosen one, and the arrow keys,
    /// Home and End choose another. With a `chosen` past the end none is marked.
    /// It is 220 px wide and scrolls when it is higher than its room; chain `w`
    /// for another width. For a narrow window there is
    /// [`Theme::sidebar_rail`], with the icons alone. Give it a [`Value`] to read
    /// and set the place from outside.
    ///
    /// ```
    /// use organza_widgets::{SidebarItem, Theme};
    ///
    /// let places = [
    ///     SidebarItem::new("Inbox").badge("12"),
    ///     SidebarItem::new("Sent"),
    ///     SidebarItem::new("Work").section("Labels"),
    /// ];
    /// let sidebar = Theme::light().sidebar(places, 0, |_, place| println!("open {place}"));
    /// # let _ = sidebar;
    /// ```
    pub fn sidebar(
        &self,
        items: impl IntoIterator<Item = impl Into<SidebarItem>>,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        self.places(items.into_iter().map(Into::into).collect(), chosen.into(), false, on_change)
    }

    /// A narrow [`Theme::sidebar`] of 56 px, with the icons alone, or the first
    /// letters of a place that has none. The title of a place is its tooltip, a
    /// badge is a dot, and a line stands for the title of a part. With one
    /// [`Value`] in both, an app goes from the one to the other and stays at its place.
    pub fn sidebar_rail(
        &self,
        items: impl IntoIterator<Item = impl Into<SidebarItem>>,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        self.places(items.into_iter().map(Into::into).collect(), chosen.into(), true, on_change)
    }

    fn places(
        &self,
        items: Vec<SidebarItem>,
        held: Value<usize>,
        is_rail: bool,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let chosen = held.get();
        let slots = || items.iter().map(|_| Slot::default()).collect::<Vec<_>>();
        let (rows, marks) = (slots(), slots());
        // The fill of a place and the colour of its icon.
        let on = if self.has_borders { self.pressed } else { self.resting()[0] };
        let look = [(Color::TRANSPARENT, self.muted), (on, if self.has_borders { self.text } else { self.accent })];
        let choice = Choice::new(
            self,
            items.len(),
            held,
            {
                let (rows, marks) = (rows.clone(), marks.clone());
                let hovers = [self.hover, on];
                move |ui: &mut Ui, index: usize, on: bool| {
                    let (fill, ink) = look[usize::from(on)];
                    if let Some(row) = rows[index].get() {
                        ui.set_bg(row, fill);
                        ui.set_hover(row, |r| r.bg = Some(hovers[usize::from(on)]));
                    }
                    if let Some(mark) = marks[index].get() {
                        ui.set_text_color(mark, ink);
                    }
                }
            },
            on_change,
        );
        let mut parts = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let is_chosen = index == chosen;
            let (fill, ink) = look[usize::from(is_chosen)];
            if !item.section.is_empty() {
                // The keys keep a place the same node when titles come and go, and when a rail takes over.
                let title = if is_rail { self.rail_line() } else { self.place_section(&item.section) };
                parts.push(title.key(("title", index)));
            }
            let mark = item.icon.map(|picture| icon(picture).size(ICON));
            let mark = mark.or_else(|| {
                is_rail.then(|| text(initials(&item.title)).text_size(self.text_size).font_weight(FONT_SEMIBOLD))
            });
            let mark =
                mark.map(|mark| mark.key("mark").slot(&marks[index]).flex_shrink_0().text_color(ink).access_hidden());
            let row = div()
                .key(index)
                .slot(&rows[index])
                .relative()
                .cursor(Cursor::Pointer)
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .h(self.row_height(ROW))
                .rounded(self.radius)
                .bg(fill)
                .hover_bg(if is_chosen { on } else { self.hover })
                .focus_ring(self.focus, 2., -2.)
                .children(mark);
            let row = if is_rail { self.rail_row(row, item) } else { self.place_row(row, item) };
            parts.push(choice.item(index, Role::Tab, row));
        }
        let list = div()
            .role(Role::TabList)
            .flex_col()
            .flex_shrink_0()
            .w(if is_rail { RAIL } else { WIDTH })
            .gap(GAP)
            .p(PADDING)
            .overflow_y_scroll()
            .bg(self.bar_fill());
        choice.root(choice.row(list.children(parts)))
    }

    /// The title of a part.
    fn place_section(&self, title: &str) -> El {
        text(title)
            .role(Role::Heading)
            .truncate()
            .flex_shrink_0()
            .px(10.)
            .pt(12.)
            .pb(4.)
            .text_size(self.text_size * SMALL)
            .font_weight(FONT_SEMIBOLD)
            .text_color(self.muted)
    }

    /// The line before a part of a narrow sidebar.
    fn rail_line(&self) -> El {
        div().flex_shrink_0().px(6.).py(5.).child(div().h(1.).bg(self.border))
    }

    fn place_row(&self, row: El, item: &SidebarItem) -> El {
        let title = text(&*item.title).truncate().flex_1().min_w_0().text_size(self.text_size).text_color(self.text);
        let badge = (!item.badge.is_empty()).then(|| {
            text(&*item.badge)
                .flex_shrink_0()
                .whitespace_nowrap()
                .tabular_numbers()
                .text_size(self.text_size * SMALL)
                .text_color(self.muted)
        });
        row.gap(10.).px(10.).child(title).children(badge)
    }

    fn rail_row(&self, row: El, item: &SidebarItem) -> El {
        let has_badge = !item.badge.is_empty();
        let dot = has_badge.then(|| div().absolute().right(4.).top(4.).size(DOT).rounded_full().bg(self.accent));
        let name = if has_badge { format!("{} {}", item.title, item.badge) } else { item.title.clone() };
        self.tooltip(row.justify_center().children(dot).access_label(name), &item.title)
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, Color, NodeId, Role, Ui, View, div};

    use super::SidebarItem;
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn items() -> [SidebarItem; 3] {
        [
            SidebarItem::new("Inbox").icon(an_icon()).badge("12"),
            SidebarItem::new("Sent mail"),
            SidebarItem::new("Work").section("Labels"),
        ]
    }

    fn places(ui: &Ui) -> Vec<NodeId> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::Tab).map(|n| n.id).collect()
    }

    #[test]
    fn a_press_marks_the_place_and_the_app_hears_its_index_also_after_a_title() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut ui = ui_with(theme.sidebar(items(), 0, logging(&log)));
        let rows = places(&ui);
        assert!(filled_with(&ui, rows[0], theme.pressed));
        click_on(&mut ui, rows[2]);
        assert_eq!(*log.borrow(), [2], "a title is no place");
        assert!(filled_with(&ui, rows[2], theme.pressed) && !filled_with(&ui, rows[0], theme.pressed));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn the_arrow_keys_go_over_a_title_and_a_screen_reader_hears_titles_and_places() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().sidebar(items(), 1, logging(&log)));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(places(&ui)[1]));
        key(&mut ui, "down");
        key(&mut ui, "down");
        assert_eq!(*log.borrow(), [2, 0]);
        let heard: Vec<_> = ui.access_tree().into_iter().map(|n| (n.role, n.label)).collect();
        let wanted = [
            (Role::TabList, ""),
            (Role::Tab, "Inbox 12"),
            (Role::Tab, "Sent mail"),
            (Role::Heading, "Labels"),
            (Role::Tab, "Work"),
        ];
        assert_eq!(heard, wanted.map(|(role, label)| (role, label.to_string())));
    }

    #[test]
    fn a_rail_has_the_first_letters_in_place_of_an_icon_and_the_titles_as_tooltips() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.sidebar_rail(items(), 0, |_, _| {}));
        let rows = places(&ui);
        assert_eq!(ui.text(child(&ui, rows[1], 0)), Some("SM"));
        let told: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::Tab).map(|n| n.label).collect();
        assert_eq!(told, ["Inbox 12", "Sent mail", "Work"]);
        assert!(filled_with(&ui, child(&ui, rows[0], 1), theme.accent), "a dot for the badge");
        let to = centre(&ui, rows[1]);
        rest_at(&mut ui, to);
        let tip = ui.overlays()[0];
        assert_eq!(ui.text(child(&ui, tip, 0)), Some("Sent mail"));
    }

    #[test]
    fn a_sidebar_that_folds_when_a_place_is_pressed_leaves_no_fill_behind() {
        let draw = |&(place, is_narrow): &(usize, bool), view: &View<(usize, bool)>| {
            let (theme, go) =
                (Theme::light(), view.on_value(|state: &mut (usize, bool), place| *state = (place, true)));
            div().child(if is_narrow {
                theme.sidebar_rail(items(), place, go)
            } else {
                theme.sidebar(items(), place, go)
            })
        };
        let view = View::new((0, false), draw);
        let mut ui = ui_with(view.el());
        let work = places(&ui)[2];
        click_on(&mut ui, work);
        let bar = child(&ui, widget(&ui), 0);
        let fills = ui.children(bar).into_iter().map(|id| ui.paint(id).map(|p| p.bg)).collect::<Vec<_>>();
        let clear = Some(Color::TRANSPARENT);
        assert_eq!(fills, [clear, clear, clear, Some(Theme::light().pressed)], "the line has none");
        assert_eq!(places(&ui)[2], work, "the place is the same node");
    }

    #[test]
    fn a_value_moves_the_mark_from_outside_and_past_the_end_there_is_none() {
        let (theme, place) = (Theme::light(), Value::new(0));
        let mut ui = ui_with(theme.sidebar(["One", "Two"], &place, |_, _| {}));
        place.set(&mut ui, 1);
        ui.prepare();
        let rows = places(&ui);
        assert!(filled_with(&ui, rows[1], theme.pressed));
        place.set(&mut ui, 7);
        ui.prepare();
        assert!(!filled_with(&ui, rows[1], theme.pressed));
        assert!(ui.access_tree().iter().all(|n| n.value != AccessValue::Toggled(true)));
    }
}
