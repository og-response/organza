//! Tabs: a row of titles, of which one shows its page.

use organza::style::Display;
use organza::{Color, Cursor, El, Local, NodeId, Role, Slot, Ui, div, text};

use crate::choice::Choice;
use crate::scroll_area::{along, show_in};
use crate::{Theme, Value};

/// The height of the line under the chosen title, in logical pixels.
const LINE: f32 = 2.;

/// Scrolls the row of titles as little as shows `tab` whole.
fn reveal(ui: &mut Ui, row: NodeId, tab: NodeId) {
    if let (Some(room), Some(tab)) = (ui.bounds(row), ui.bounds(tab)) {
        show_in(ui, row, room, tab);
    }
}

impl Theme {
    /// Tabs: a row of titles with the page of the `chosen` one under it. `pages`
    /// are the titles with their pages, all of which are made now; those that do
    /// not show are neither laid out nor drawn. A press on a title shows its page
    /// and calls `on_change` with its index. Tab stops at the chosen title, and
    /// the arrow keys, Home and End show another page. A page takes the height
    /// that the app gives the tabs. Titles that have no room scroll sideways, and
    /// the chosen one is in view. With a `chosen` past the end no page shows.
    /// Give it a [`Value`] to read and set the page from outside.
    pub fn tabs<'a>(
        &self,
        pages: impl IntoIterator<Item = (&'a str, El)>,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let (titles, pages): (Vec<&str>, Vec<El>) = pages.into_iter().unzip();
        let held = chosen.into();
        let chosen = held.get();
        let slots = || titles.iter().map(|_| Slot::default()).collect::<Vec<_>>();
        let (labels, lines, bodies, tabs) = (slots(), slots(), slots(), slots());
        let row = Slot::default();
        let look = [(self.muted, Color::TRANSPARENT), (self.text, self.accent)];
        let choice = Choice::new(
            self,
            titles.len(),
            held,
            {
                let (labels, lines, bodies) = (labels.clone(), lines.clone(), bodies.clone());
                let (tabs, row) = (tabs.clone(), row.clone());
                move |ui: &mut Ui, index: usize, on: bool| {
                    let (ink, line) = look[usize::from(on)];
                    if let (Some(label), Some(under), Some(body)) =
                        (labels[index].get(), lines[index].get(), bodies[index].get())
                    {
                        ui.set_text_color(label, ink);
                        ui.set_bg(under, line);
                        ui.set_style(body, |s| s.display = if on { Display::Flex } else { Display::None });
                    }
                    if let (true, Some(row), Some(tab)) = (on, row.get(), tabs[index].get()) {
                        reveal(ui, row, tab);
                    }
                }
            },
            on_change,
        );
        let cells: Vec<El> = titles
            .iter()
            .enumerate()
            .map(|(i, title)| {
                let (ink, line) = look[usize::from(i == chosen)];
                let label = text(*title).slot(&labels[i]).whitespace_nowrap().text_size(self.text_size).text_color(ink);
                let under = div().slot(&lines[i]).absolute().left(0.).right(0.).bottom(0.).h(LINE).bg(line);
                let tab = div()
                    .relative()
                    .flex_shrink_0()
                    .cursor(Cursor::Pointer)
                    .px(12.)
                    .py(8.)
                    .rounded(self.radius)
                    .hover_bg(self.hover)
                    .focus_ring(self.focus, 2., -2.)
                    .child(label)
                    .child(under);
                choice.item(i, Role::Tab, tab.slot(&tabs[i]))
            })
            .collect();
        // The widths of the row and of all its titles that the chosen one was last scrolled into view for.
        let fitted = Local::new((0., 0.));
        let (now, last) = (choice.clone(), fitted.clone());
        let row = div()
            .local(&fitted)
            .slot(&row)
            .role(Role::TabList)
            .flex_row()
            .flex_shrink_0()
            .overflow_x_scroll()
            .border_b(1.)
            .border_color(self.border)
            .on_wheel(along)
            .on_scroll_metrics(move |ui, row, m| {
                // Else the user has scrolled to others.
                let size = (m.view.w, m.content.w);
                if last.get() != size {
                    last.set(size);
                    if let Some(tab) = tabs.get(now.now()).and_then(Slot::get) {
                        reveal(ui, row, tab);
                    }
                }
            });
        let row = choice.row(row.children(cells));
        let pages = pages.into_iter().enumerate().map(|(i, page)| {
            div()
                .slot(&bodies[i])
                .role(Role::Group)
                .access_label(titles[i])
                .flex_col()
                .flex_1()
                .min_h_0()
                .when(i != chosen, El::hidden)
                .child(page)
        });
        choice.root(div().flex_col().min_w_0().child(row).children(pages))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, NodeId, Role, Ui, div};

    use crate::test_support::*;
    use crate::{Theme, Value};

    fn page(ui: &Ui, index: usize) -> NodeId {
        child(ui, widget(ui), index + 1)
    }

    fn tabs(log: &Log<usize>, chosen: impl Into<Value<usize>>) -> Ui {
        let theme = Theme::light();
        let pages = ["General", "Keys", "Colours"].map(|t| (t, div().h(40.).child(theme.button(t))));
        ui_with(theme.tabs(pages, chosen, logging(log)))
    }

    #[test]
    fn a_press_on_a_title_shows_its_page_alone_and_tells_of_it_once() {
        let log = Log::default();
        let mut ui = tabs(&log, 0);
        let row = child(&ui, widget(&ui), 0);
        assert_eq!(heights(&ui), [40., 0., 0.]);
        let second = child(&ui, row, 1);
        click_on(&mut ui, second);
        assert_eq!(heights(&ui), [0., 40., 0.]);
        click_on(&mut ui, second);
        assert_eq!(*log.borrow(), [1], "a press on the title of the page that shows changes nothing");
    }

    fn heights(ui: &Ui) -> [f32; 3] {
        [0, 1, 2].map(|i| ui.bounds(page(ui, i)).map_or(0., |b| b.h))
    }

    #[test]
    fn tab_stops_at_the_chosen_title_and_goes_on_to_its_page() {
        let mut ui = tabs(&Log::default(), 1);
        let row = child(&ui, widget(&ui), 0);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(child(&ui, row, 1)));
        assert!(focus_drawn(&ui, Theme::light().focus));
        tab(&mut ui);
        let button = child(&ui, child(&ui, page(&ui, 1), 0), 0);
        assert_eq!(ui.focused(), Some(button), "not a title that is not chosen, nor a page that is hidden");
    }

    #[test]
    fn the_arrow_keys_go_round_and_home_and_end_go_to_the_ends() {
        let log = Log::default();
        let mut ui = tabs(&log, 0);
        tab(&mut ui);
        for name in ["left", "right", "right", "end", "home"] {
            assert!(key(&mut ui, name), "{name} is used");
        }
        assert_eq!(*log.borrow(), [2, 0, 1, 2, 0]);
        let row = child(&ui, widget(&ui), 0);
        assert_eq!(ui.focused(), Some(child(&ui, row, 0)), "the focus goes with the choice");
        assert!(!key(&mut ui, "a"), "other keys are left to the app");
    }

    #[test]
    fn a_screen_reader_hears_tabs_and_which_one_is_chosen() {
        let chosen = Value::new(0);
        let mut ui = tabs(&Log::default(), &chosen);
        let heard = |ui: &Ui| -> Vec<(String, AccessValue)> {
            let tree = ui.access_tree();
            tree.into_iter().filter(|n| n.role == Role::Tab).map(|n| (n.label, n.value)).collect()
        };
        let as_of = |on: usize| -> Vec<(String, AccessValue)> {
            let titles = ["General", "Keys", "Colours"].into_iter().enumerate();
            titles.map(|(i, t)| (t.to_string(), AccessValue::Toggled(i == on))).collect()
        };
        assert_eq!(heard(&ui), as_of(0));
        chosen.set(&mut ui, 2);
        assert_eq!(heard(&ui), as_of(2));
        assert!(ui.access_tree().iter().any(|n| n.role == Role::TabList));
    }

    #[test]
    fn a_page_past_the_end_shows_none_and_tab_still_reaches_the_first_title() {
        let chosen = Value::new(9);
        let mut ui = tabs(&Log::default(), &chosen);
        assert_eq!(heights(&ui), [0.; 3]);
        tab(&mut ui);
        let row = child(&ui, widget(&ui), 0);
        assert_eq!(ui.focused(), Some(child(&ui, row, 0)));
        key(&mut ui, "space");
        assert_eq!((chosen.get(), heights(&ui)), (0, [40., 0., 0.]));
        chosen.set(&mut ui, 9);
        ui.prepare();
        assert_eq!(heights(&ui), [0.; 3]);
    }

    #[test]
    fn tabs_at_rest_ask_for_no_frame() {
        let mut ui = tabs(&Log::default(), 0);
        let second = child(&ui, child(&ui, widget(&ui), 0), 1);
        click_on(&mut ui, second);
        settle(&mut ui);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn titles_without_room_scroll_and_the_chosen_one_is_in_view() {
        let theme = Theme::light();
        let (names, chosen) = ((0..12).map(|i| format!("Document {i}")).collect::<Vec<_>>(), Value::new(9));
        let pages = names.iter().map(|name| (name.as_str(), div()));
        let mut ui = ui_with(div().w(300.).flex_col().child(theme.tabs(pages, &chosen, |_, _| {})));
        let row = child(&ui, child(&ui, widget(&ui), 0), 0);
        let is_in_view = |ui: &Ui, index| {
            let (room, tab) = (ui.bounds(row).unwrap(), ui.bounds(child(ui, row, index)).unwrap());
            tab.x >= room.x - 0.01 && tab.right() <= room.right() + 0.01
        };
        assert_eq!(ui.bounds(row).unwrap().w, 300.);
        assert!(is_in_view(&ui, 9), "from the start");
        chosen.set(&mut ui, 0);
        ui.prepare();
        assert!(is_in_view(&ui, 0) && !is_in_view(&ui, 9));
        // The user looks at the others, and nothing brings them back.
        ui.dispatch(organza::Event::Scroll { pos: centre(&ui, row), delta: organza::point(0., 400.) });
        ui.prepare();
        assert!(!is_in_view(&ui, 0), "the wheel of a mouse goes along the titles");
        settle(&mut ui);
        assert!(!is_in_view(&ui, 0));
    }
}
