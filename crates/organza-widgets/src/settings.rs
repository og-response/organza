//! A settings page: groups of settings on a few pages, with a search over all of them.

use std::cell::Cell;
use std::rc::Rc;

use organza::style::{AlignItems, Dimension, Display, FlexDirection};
use organza::{
    AccessValue, El, FONT_MEDIUM, FONT_SEMIBOLD, IconId, Key, Lasting, Local, PointerButton, Role, Slot, Ui, div, text,
};

use crate::callback::Callback;
use crate::field::focus_in;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{SidebarItem, Theme, Value};

/// The width of the places, and that of the window below which a menu stands for them.
const SIDE: f32 = 220.;
const NARROW: f32 = 560.;
/// The most width of a page.
const WIDTH: f32 = 720.;
/// The least width of the words of a setting. Where the control leaves less, it stands under them.
const WORDS: f32 = 180.;
/// The space around a page, and beside the words in a group.
const AROUND: f32 = 24.;
const INSET: f32 = 16.;
/// How much smaller than a title the hint of a setting is.
const SMALLER: f32 = 2.;

/// A setting on a [`SettingsPage`]: a title with the control that changes it.
pub struct Setting {
    title: String,
    hint: String,
    keywords: String,
    control: El,
    is_wide: bool,
}

impl Setting {
    /// A setting with `title` at the left and `control` at the right, such as a
    /// switch or a select. A press on the title focuses the control, and a
    /// screen reader names the control by the title. A button keeps its own
    /// words, and says those of the setting with them.
    pub fn new(title: impl Into<String>, control: impl Into<El>) -> Setting {
        Setting {
            title: title.into(),
            hint: String::new(),
            keywords: String::new(),
            control: control.into(),
            is_wide: false,
        }
    }

    /// Words under the title that say more about the setting.
    pub fn hint(mut self, hint: impl Into<String>) -> Setting {
        self.hint = hint.into();
        self
    }

    /// More words that the search finds the setting by. They show nowhere.
    pub fn keywords(mut self, words: impl Into<String>) -> Setting {
        self.keywords = words.into();
        self
    }

    /// Puts the control under the words, as wide as the page, such as a text area or a list.
    pub fn wide(mut self) -> Setting {
        self.is_wide = true;
        self
    }
}

/// A page of [`Theme::settings`]: groups of settings under a title.
pub struct SettingsPage {
    title: String,
    icon: Option<IconId>,
    groups: Vec<(String, Vec<Setting>)>,
}

impl SettingsPage {
    /// A page with `title`, which has no settings yet.
    pub fn new(title: impl Into<String>) -> SettingsPage {
        SettingsPage { title: title.into(), icon: None, groups: Vec::new() }
    }

    /// The icon before the title in the list of the pages.
    pub fn icon(mut self, icon: IconId) -> SettingsPage {
        self.icon = Some(icon);
        self
    }

    /// Adds a group of `settings` in one box, with `title` over it. An empty title takes no room.
    pub fn group(mut self, title: impl Into<String>, settings: impl IntoIterator<Item = Setting>) -> SettingsPage {
        self.groups.push((title.into(), settings.into_iter().collect()));
        self
    }
}

/// The words of [`Theme::settings`], for an app in another language.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsOptions {
    /// What the empty search field says. With no words there is no search.
    pub search: String,
    /// What stands there when the search finds nothing: a title, and what to do.
    pub nothing: [String; 2],
}

impl Default for SettingsOptions {
    fn default() -> SettingsOptions {
        let nothing = ["No settings found", "Try another word."].map(String::from);
        SettingsOptions { search: "Search settings".to_string(), nothing }
    }
}

/// The node of a setting, with the line over it and all its words in small letters.
struct Row {
    node: Slot,
    line: Slot,
    words: String,
}

/// The nodes of a page: its own, and those of its groups with their settings.
struct Page {
    node: Slot,
    groups: Vec<(Slot, Vec<Row>)>,
}

/// The nodes beside the pages.
#[derive(Default)]
struct Parts {
    root: Slot,
    /// The box of the search field and of the places.
    side: Slot,
    places: Slot,
    /// The menu that stands for the places in a narrow window.
    menu: Slot,
    search: Slot,
    view: Slot,
    nothing: Slot,
}

struct Settings {
    chosen: Value<usize>,
    /// What the list of the places and the menu show: none of them during a search.
    marked: [Value<usize>; 2],
    pages: Given<Vec<Page>>,
    parts: Parts,
    is_narrow: Cell<bool>,
    on_change: Callback<usize>,
}

fn display(ui: &mut Ui, slot: &Slot, shows: bool) {
    if let Some(node) = slot.get() {
        ui.set_style(node, |s| s.display = if shows { Display::Flex } else { Display::None });
    }
}

impl Settings {
    /// What the user searches for, in small letters.
    fn query(&self, ui: &Ui) -> String {
        let typed = self.parts.search.get().and_then(|search| ui.input_text(search)).unwrap_or_default();
        typed.trim().to_lowercase()
    }

    /// Shows the chosen page, or all the settings that the search finds.
    fn draw(&self, ui: &mut Ui) {
        let (chosen, query) = (self.chosen.get(), self.query(ui));
        let is_search = !query.is_empty();
        let finds = |row: &Row| query.split_whitespace().all(|word| row.words.contains(word));
        let mut found = false;
        for (index, page) in self.pages.get().iter().enumerate() {
            let mut page_shows = false;
            for (group, rows) in &page.groups {
                let mut group_shows = false;
                for row in rows {
                    let shows = finds(row);
                    display(ui, &row.node, shows);
                    display(ui, &row.line, group_shows);
                    group_shows |= shows;
                }
                display(ui, group, group_shows);
                page_shows |= group_shows;
            }
            let shows = if is_search { page_shows } else { index == chosen };
            display(ui, &page.node, shows);
            found |= shows;
        }
        display(ui, &self.parts.nothing, is_search && !found);
        for marked in &self.marked {
            marked.set(ui, if is_search { usize::MAX } else { chosen });
        }
    }

    /// Starts at the top of what shows.
    fn start(&self, ui: &mut Ui) {
        self.draw(ui);
        if let Some(view) = self.parts.view.get() {
            ui.scroll_to(view, 0.);
        }
    }

    /// Ends the search. Returns whether there was one.
    fn end_search(&self, ui: &mut Ui) -> bool {
        let Some(search) = self.parts.search.get() else { return false };
        let was = ui.input_text(search).is_some_and(|typed| !typed.is_empty());
        if was {
            ui.set_input_text(search, "");
        }
        was
    }

    /// Goes to the page `index` for the user.
    fn go(&self, ui: &mut Ui, index: usize) {
        let other = self.chosen.put(index);
        self.end_search(ui);
        self.start(ui);
        if other {
            self.chosen.tell(ui, &self.on_change, index);
        }
    }

    fn search_key(&self, ui: &mut Ui, key: &Key) -> bool {
        let ends = key.name == "escape" && key.modifiers() == Default::default() && self.end_search(ui);
        if ends {
            self.start(ui);
        }
        ends
    }

    /// Puts the places beside the pages, or a menu over them in a narrow window.
    fn fit(&self, ui: &mut Ui) {
        let Some(width) = self.parts.root.get().and_then(|root| ui.layout_size(root)).map(|size| size.w) else {
            return;
        };
        if self.is_narrow.replace(width < NARROW) != (width < NARROW) {
            self.arrange(ui);
        }
    }

    fn arrange(&self, ui: &mut Ui) {
        let is_narrow = self.is_narrow.get();
        let turned = |is_row| if is_row { FlexDirection::Row } else { FlexDirection::Column };
        if let (Some(root), Some(side)) = (self.parts.root.get(), self.parts.side.get()) {
            ui.set_style(root, |s| s.flex_direction = turned(!is_narrow));
            ui.set_style(side, |s| {
                s.flex_direction = turned(is_narrow);
                s.size.width = if is_narrow { Dimension::Auto } else { Dimension::Length(SIDE) };
                s.align_items = if is_narrow { AlignItems::CENTER } else { AlignItems::NORMAL };
            });
        }
        if let Some(search) = self.parts.search.get() {
            // Beside the menu it takes half of the width.
            ui.set_style(search, |s| {
                s.flex_grow = if is_narrow { 1. } else { 0. };
                s.flex_basis = if is_narrow { Dimension::Length(0.) } else { Dimension::Auto };
            });
        }
        display(ui, &self.parts.places, !is_narrow);
        display(ui, &self.parts.menu, is_narrow);
    }
}

impl Lasting for Settings {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.pages.take(&next.pages);
        self.chosen.go_on(ui, self, &next.chosen, false);
        // The pages are as they are described: the user may be at another one, or may search.
        self.arrange(ui);
        self.draw(ui);
    }
}

impl Show<usize> for Settings {
    fn show(&self, ui: &mut Ui, _: usize) {
        self.start(ui);
    }
}

impl Theme {
    /// A settings page: `pages` of settings in groups, the list of the pages at
    /// the left, and a search over it. The `chosen` page shows. A press on
    /// another one shows that and calls `on_change` with its index. While the
    /// user searches, the settings of all pages that have each of the words show,
    /// in their title, their hint, their keywords or the titles over them;
    /// Escape or a press on a page ends the search. In a window narrower than
    /// 560 px a menu over the settings stands for the list. It fills the size
    /// that the app gives, such as `size_full`, and the settings scroll. What a
    /// control does is for the app: each one keeps its state while it is hidden.
    /// Give it a [`Value`] to read and set the page from outside, such as for a
    /// link to a setting.
    ///
    /// ```
    /// use organza_widgets::{Setting, SettingsOptions, SettingsPage, Theme};
    ///
    /// let theme = Theme::light();
    /// let login = Setting::new("Open at login", theme.switch(true, |_, on| println!("{on}")));
    /// let size = Setting::new("Text size", theme.select(&["Small", "Large"], 0, |_, size| println!("{size}")))
    ///     .hint("In all windows")
    ///     .keywords("font zoom");
    /// let pages = [
    ///     SettingsPage::new("General").group("Startup", [login]),
    ///     SettingsPage::new("Appearance").group("Text", [size]),
    /// ];
    /// let page = theme.settings(pages, 0, &SettingsOptions::default(), |_, page| println!("{page}")).size_full();
    /// # let _ = page;
    /// ```
    pub fn settings(
        &self,
        pages: impl IntoIterator<Item = SettingsPage>,
        chosen: impl Into<Value<usize>>,
        options: &SettingsOptions,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let pages: Vec<SettingsPage> = pages.into_iter().collect();
        let items: Vec<SidebarItem> = pages
            .iter()
            .map(|page| {
                let item = SidebarItem::new(&*page.title);
                if let Some(icon) = page.icon { item.icon(icon) } else { item }
            })
            .collect();
        let titles: Vec<String> = pages.iter().map(|page| page.title.clone()).collect();
        let chosen = chosen.into();
        let now = chosen.get();
        let (nodes, pages): (Vec<Page>, Vec<El>) =
            pages.into_iter().enumerate().map(|(index, page)| self.settings_page(page, index == now)).unzip();
        let settings = Rc::new(Settings {
            chosen,
            marked: [Value::from(now), Value::from(now)],
            pages: Given::new(nodes),
            parts: Parts::default(),
            is_narrow: Cell::new(false),
            on_change: Callback::new(on_change),
        });
        settings.chosen.shown_by(&settings);
        let shared = Local::of(&settings);
        let (parts, [in_list, in_menu]) = (&settings.parts, &settings.marked);
        let go = || {
            let shared = shared.clone();
            move |ui: &mut Ui, index: usize| shared.get().go(ui, index)
        };
        let search = (!options.search.is_empty()).then(|| {
            let (typed, keys) = (shared.clone(), shared.clone());
            self.clone()
                .on_page()
                .text_field("")
                .slot(&parts.search)
                .flex_shrink_0()
                .style(|s| s.size.width = Dimension::Auto)
                .placeholder(&options.search)
                .access_label(&*options.search)
                .on_change(move |ui, _| typed.get().start(ui))
                .on_key(move |ui, _, key| keys.get().search_key(ui, key))
        });
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let menu = self.clone().on_page().select(&titles, in_menu, go()).slot(&parts.menu).flex_1().min_w_0().hidden();
        let places =
            self.clone().on_page().sidebar(items, in_list, go()).slot(&parts.places).p(0.).w_full().flex_1().min_h_0();
        let side =
            div().slot(&parts.side).flex_col().flex_shrink_0().w(SIDE).min_h_0().gap(8.).p(8.).bg(self.bar_fill());
        let side = side.child(menu).children(search).child(places);
        let nothing =
            self.empty_state(&options.nothing[0], &options.nothing[1]).role(Role::Status).slot(&parts.nothing).hidden();
        let fitted = shared.clone();
        let content = div().flex_col().flex_shrink_0().items_center().p(AROUND).gap(2. * AROUND);
        let view = div()
            .slot(&parts.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .child(content.children(pages).child(nothing))
            .on_scroll_metrics(move |ui, _, _| fitted.get().fit(ui));
        div()
            .local(&shared)
            .slot(&parts.root)
            .flex_row()
            .min_w_0()
            .min_h_0()
            .disabled_opacity(DISABLED)
            .child(side)
            .children(self.has_borders.then(|| self.divider()))
            .child(self.thumbed(&parts.view, view).flex_1().min_w_0().min_h_0())
    }

    /// A page with its nodes, which shows when `shows` is.
    fn settings_page(&self, page: SettingsPage, shows: bool) -> (Page, El) {
        let SettingsPage { title, groups, .. } = page;
        let node = Slot::default();
        let (slots, boxes): (Vec<_>, Vec<El>) =
            groups.into_iter().map(|(name, settings)| self.settings_group(&title, &name, settings)).unzip();
        let heading = text(title).role(Role::Heading).text_size(self.text_size * 1.5).font_weight(FONT_SEMIBOLD);
        let el = div()
            .slot(&node)
            .flex_col()
            .w_full()
            .max_w(WIDTH)
            .gap(20.)
            .when(!shows, El::hidden)
            .child(heading.text_color(self.text))
            .children(boxes);
        (Page { node, groups: slots }, el)
    }

    /// The group `name` of the page `page`, with its node and its rows.
    fn settings_group(&self, page: &str, name: &str, settings: Vec<Setting>) -> ((Slot, Vec<Row>), El) {
        let node = Slot::default();
        let mut rows = Vec::with_capacity(settings.len());
        let mut els = Vec::with_capacity(settings.len());
        for setting in settings {
            let all = [page, name, &setting.title, &setting.hint, &setting.keywords].join("\n");
            let row = Row { node: Slot::default(), line: Slot::default(), words: all.to_lowercase() };
            let line = self.divider().flex_row();
            let line = if self.has_borders { line } else { div().flex_col().px(INSET).child(line) };
            let line = line.slot(&row.line).when(rows.is_empty(), El::hidden);
            els.push(div().slot(&row.node).flex_col().min_w_0().child(line).child(self.setting(setting)));
            rows.push(row);
        }
        let title = (!name.is_empty()).then(|| {
            let title = text(name).role(Role::Heading).text_size(self.text_size).font_weight(FONT_SEMIBOLD);
            title.text_color(self.muted)
        });
        let card = self.card().p(0.).gap(0.).children(els);
        let el = div().slot(&node).flex_col().min_w_0().gap(8.).children(title).child(card);
        ((node, rows), el)
    }

    /// The words of a setting with its control.
    fn setting(&self, setting: Setting) -> El {
        let Setting { title, hint, control, is_wide, .. } = setting;
        let node = Slot::default();
        // A button says what it does, which the title does not.
        let is_button = control
            .access()
            .is_some_and(|access| access.role == Some(Role::Button) && access.value == AccessValue::None);
        let help = [&title, &hint].map(String::as_str).into_iter().skip(usize::from(!is_button));
        let help: Vec<&str> = help.filter(|words| !words.is_empty()).collect();
        let help = help.join(". ");
        let control = control
            .slot(&node)
            .when(!is_button, |control| control.access_label(&*title))
            .when(!help.is_empty(), |control| control.access_help(help));
        // The control says them.
        let title =
            text(title).access_hidden().text_size(self.text_size).font_weight(FONT_MEDIUM).text_color(self.text);
        let title = title.on_press(move |ui, _, press| {
            if press.button == PointerButton::Primary
                && let Some(control) = node.get()
            {
                focus_in(ui, control);
            }
            true
        });
        let hint = (!hint.is_empty())
            .then(|| text(hint).access_hidden().text_size(self.text_size - SMALLER).text_color(self.muted));
        let words = div().flex_col().items_start().gap(2.).children([Some(title), hint].into_iter().flatten());
        let row = div().px(INSET).py(12.).min_w_0();
        if is_wide {
            row.flex_col().gap(10.).child(words).child(control)
        } else {
            let row = row.flex_row().flex_wrap().items_center().gap_x(INSET).gap_y(8.);
            row.child(words.flex_1().min_w(WORDS)).child(control)
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, NodeId, View, size};

    use super::*;
    use crate::test_support::*;

    fn pages(theme: &Theme) -> [SettingsPage; 2] {
        let login = Setting::new("Open at login", theme.switch(false, |_, _| {}));
        let clear = Setting::new("Your data", theme.button("Export")).hint("All in one file").keywords("backup");
        let size = Setting::new("Text size", theme.select(&["Small", "Large"], 0, |_, _| {})).hint("In all windows");
        let font = Setting::new("Font", theme.text_field("Inter"));
        [
            SettingsPage::new("General").group("Startup", [login]).group("Files", [clear]),
            SettingsPage::new("Appearance").group("Text", [size, font]),
        ]
    }

    fn settings(chosen: impl Into<Value<usize>>, log: &Log<usize>) -> El {
        let theme = Theme::light();
        theme.settings(pages(&theme), chosen, &SettingsOptions::default(), logging(log)).size_full()
    }

    /// A window that is wide enough for the list of the pages.
    fn wide(el: El) -> Ui {
        let mut ui = ui_with(el);
        ui.set_viewport(size(800., 400.), 1.);
        ui.prepare();
        ui.prepare();
        ui
    }

    /// The labels of what a screen reader finds with `role`.
    fn heard(ui: &Ui, role: Role) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == role).map(|n| n.label).collect()
    }

    fn found(ui: &Ui, role: Role, label: &str) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.role == role && n.label == label).expect(label).id
    }

    fn search(ui: &mut Ui, words: &str) {
        let field = found(ui, Role::TextField, "Search settings");
        ui.focus(field);
        ui.edit(EditCommand::SelectAll);
        ui.edit(EditCommand::Insert(words.into()));
        ui.prepare();
    }

    #[test]
    fn a_press_on_a_page_shows_it_from_its_top_and_tells_of_it() {
        let log = Log::default();
        let mut ui = wide(settings(0, &log));
        assert_eq!(heard(&ui, Role::Heading), ["General", "Startup", "Files"]);
        let place = found(&ui, Role::Tab, "Appearance");
        click_on(&mut ui, place);
        assert_eq!(
            (heard(&ui, Role::Heading), log.borrow().as_slice()),
            (vec!["Appearance".into(), "Text".into()], &[1][..])
        );
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_search_finds_settings_of_all_pages_by_all_their_words() {
        let mut ui = wide(settings(0, &Log::default()));
        let shown = |ui: &mut Ui, words: &str| {
            search(ui, words);
            heard(ui, Role::Heading).join(", ")
        };
        assert_eq!(shown(&mut ui, "size"), "Appearance, Text");
        assert_eq!(heard(&ui, Role::PopUpButton), ["Text size"]);
        assert_eq!(heard(&ui, Role::TextField), ["Search settings"], "the font is another setting");
        assert_eq!(shown(&mut ui, "BACK gen"), "General, Files", "a keyword and the title of the page");
        assert_eq!(shown(&mut ui, "in"), "General, Startup, Files, Appearance, Text");
        assert!(ui.access_tree().iter().all(|n| n.role != Role::Status));
        assert_eq!(shown(&mut ui, "size zebra"), "");
        assert_eq!(heard(&ui, Role::Status), ["No settings found Try another word."]);
        assert_eq!(shown(&mut ui, "  "), "General, Startup, Files");
    }

    #[test]
    fn the_line_between_two_settings_goes_with_the_first_one() {
        let ui = wide(settings(1, &Log::default()));
        let lines = |ui: &Ui| {
            let line = |id: NodeId| ui.bounds(id).is_some_and(|b| b.h == 1. && b.w > 100.);
            fn all(ui: &Ui, id: NodeId, out: &mut Vec<NodeId>) {
                out.push(id);
                ui.children(id).into_iter().for_each(|child| all(ui, child, out));
            }
            let mut nodes = Vec::new();
            all(ui, widget(ui), &mut nodes);
            nodes.into_iter().filter(|&id| line(id)).count()
        };
        assert_eq!(lines(&ui), 1);
        let mut ui = ui;
        search(&mut ui, "font");
        assert_eq!(lines(&ui), 0);
    }

    #[test]
    fn escape_and_a_press_on_a_page_end_the_search() {
        let log = Log::default();
        let mut ui = wide(settings(0, &log));
        search(&mut ui, "font");
        assert!(key(&mut ui, "escape"));
        assert_eq!(heard(&ui, Role::Heading)[0], "General");
        assert!(ui.focused().is_some(), "the field keeps the keyboard");
        search(&mut ui, "font");
        // During a search no page is the chosen one, so a press on the one before works too.
        let place = found(&ui, Role::Tab, "General");
        click_on(&mut ui, place);
        assert_eq!((heard(&ui, Role::Heading)[0].as_str(), log.borrow().len()), ("General", 0));
        search(&mut ui, "login");
        let place = found(&ui, Role::Tab, "Appearance");
        click_on(&mut ui, place);
        assert_eq!((heard(&ui, Role::Heading)[0].as_str(), log.borrow().as_slice()), ("Appearance", &[1][..]));
    }

    #[test]
    fn a_control_has_the_name_of_its_setting_and_a_press_on_it_focuses_the_control() {
        let mut ui = wide(settings(0, &Log::default()));
        let tree = ui.access_tree();
        let named = |role| tree.iter().find(|n| n.role == role).map(|n| (n.label.as_str(), n.help.as_str())).unwrap();
        assert_eq!(named(Role::Switch), ("Open at login", ""));
        assert_eq!(named(Role::Button), ("Export", "Your data. All in one file"));
        let switch = found(&ui, Role::Switch, "Open at login");
        let row = ui.parent(switch).unwrap();
        let title = child(&ui, child(&ui, row, 0), 0);
        click_on(&mut ui, title);
        assert_eq!(ui.focused(), Some(switch));
        let (words, control) = (ui.bounds(title).unwrap(), ui.bounds(switch).unwrap());
        assert!(control.x > words.right() + 100. && (control.center().y - words.center().y).abs() < 1.);
    }

    #[test]
    fn a_menu_stands_for_the_list_in_a_narrow_window() {
        let log = Log::default();
        let mut ui = ui_with(settings(0, &log));
        ui.prepare();
        assert!(heard(&ui, Role::Tab).is_empty());
        let field = found(&ui, Role::TextField, "Search settings");
        assert!(ui.layout_size(field).unwrap().w > 150., "the search is beside it");
        let menu = ui.access_tree().into_iter().find(|n| n.role == Role::PopUpButton).unwrap().id;
        ui.focus(menu);
        key(&mut ui, "down");
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert_eq!((heard(&ui, Role::Heading)[0].as_str(), log.borrow().as_slice()), ("Appearance", &[1][..]));
        ui.set_viewport(size(800., 400.), 1.);
        ui.prepare();
        assert_eq!(heard(&ui, Role::Tab).len(), 2);
        let tabs = ui.access_tree().into_iter().filter(|n| n.role == Role::Tab).map(|n| n.value).collect::<Vec<_>>();
        assert_eq!(tabs, [AccessValue::Toggled(false), AccessValue::Toggled(true)], "both show the same page");
    }

    #[test]
    fn it_goes_on_when_the_page_is_drawn_again() {
        let draw = |dark: &bool, _: &View<bool>| {
            let theme = if *dark { Theme::dark() } else { Theme::light() };
            theme.settings(pages(&theme), 0, &SettingsOptions::default(), |_, _| {}).size_full()
        };
        let view = View::new(false, draw);
        let mut ui = wide(view.el());
        let place = found(&ui, Role::Tab, "Appearance");
        click_on(&mut ui, place);
        view.update(&mut ui, |dark| *dark = true);
        ui.prepare();
        assert_eq!((heard(&ui, Role::Heading)[0].as_str(), found(&ui, Role::Tab, "Appearance")), ("Appearance", place));
        search(&mut ui, "login");
        view.update(&mut ui, |dark| *dark = false);
        ui.prepare();
        assert_eq!(heard(&ui, Role::Heading), ["General", "Startup"], "the search goes on");
    }

    #[test]
    fn the_app_can_show_a_page_and_leave_the_search_away() {
        let (theme, chosen) = (Theme::light(), Value::new(0));
        let options = SettingsOptions { search: String::new(), ..SettingsOptions::default() };
        let mut ui = wide(theme.settings(pages(&theme), &chosen, &options, |_, _| {}).size_full());
        chosen.set(&mut ui, 1);
        ui.prepare();
        assert_eq!((heard(&ui, Role::Heading)[0].as_str(), heard(&ui, Role::TextField).len()), ("Appearance", 1));
        chosen.set(&mut ui, 7);
        ui.prepare();
        assert!(heard(&ui, Role::Heading).is_empty());
    }
}
