//! Ready-made widgets for Organza, all drawn from a [`Theme`]: buttons, icon
//! buttons, toggle buttons, buttons with a menu, text fields, text areas, checkboxes, switches, radio groups,
//! segmented controls, sliders, select menus, comboboxes, multi selects,
//! number fields, time fields, fields for one-time codes and for shortcuts,
//! ratings, calendars, date pickers, colour pickers, sidebars, toolbars, status
//! bars, breadcrumbs, pages with numbers, steppers, tabs, accordions, carousels, settings pages, docks with
//! panels to move, split panes, cards, dividers, charts,
//! progress bars, meters, rolling numbers, spinners and scroll areas. Badges, key caps, avatars,
//! callouts, skeletons, description lists and empty states only show something, and are not used. Rings, rows and
//! piles of cards, cards that lean or have two sides, raised buttons and loading screens stand in depth.
//! A bar of icons that grow, a card that opens to a page, a pill that grows, a drum, a button to hold and one that shows
//! its work ([`Work`]) move for a reason.
//! The header of a window has a bar with the buttons of the window ([`Theme::window_bar`]), the tabs of what is open
//! ([`Theme::tab_strip`]), a field to search with ([`Theme::search_field`]) and tools that fold into a menu
//! ([`Theme::tool_row`]).
//! For every day there are boards of cards and lists that the user puts in order, ranges of days and of values, places
//! to drop files and rows that say how they go, timelines, grids of activity and of pictures, and a switch from light to
//! dark ([`theme_wave`]). The larger ones are tiles that the user arranges, a week of events, a frame to crop a picture
//! with, and a menu whose panel flows from name to name.
//! Each is a method of `Theme` that returns a [`organza::El`], so the app can
//! chain more builders on it, such as `on_click`. A [`Table`], a [`Tree`], a [`CodeEditor`], a [`Chart`],
//! a [`Diff`] and a [`Chat`] are handles with an `el` for the page. [`Theme::field`] puts a label over a
//! control, and a hint or an error under it. Questions, menus, command palettes, dialogs, popovers, hover
//! cards, drawers, tours, viewers of pictures and [`Toasts`] open over the page. A widget at rest asks for no frame.
//! For an assistant there are a ball that moves with a voice ([`Theme::voice_bead`]), a box to ask in ([`PromptBox`]) and
//! the steps of its thoughts ([`ThinkingSteps`]).
//! To plan on there are nodes with links between them ([`Theme::node_graph`]) and a plan by days ([`Theme::day_plan`]), on which
//! all is carried by the pointer.
//! For data that lives there are a [`Globe`] on which light flies between places, and [`FlowRibbons`] that show how much goes from where to where.
//! A [`NoticePile`] holds the notifications of an app.
//! For the small cards of a dashboard there are a [`Theme::soft_card`] and what lies on it, such as a
//! [`Theme::progress_ring`], a [`Theme::dial`] and a [`Theme::sparkline`]. A [`Theme::pace_bar`] tells whether a budget will last.
//! [`Rolyn`] is a second look beside [`Theme::light`] and [`Theme::dark`], with round controls and no borders.
//! Texts such as [`Theme::reveal_text`] move their letters, and effects such as [`Theme::pointer_ring`] follow the pointer.
//!
//! ```
//! use organza::{Ui, div, size, text::FakeText};
//! use organza_widgets::Theme;
//!
//! let theme = Theme::light();
//! let page = div()
//!     .size_full()
//!     .flex_col()
//!     .gap(8.)
//!     .child(theme.button("Save").on_click(|_, _| {}))
//!     .child(theme.checkbox("Notify me", true, |_, _| {}));
//! let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
//! ui.prepare();
//! ```
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod activity;
mod afloat;
mod assistant;
mod badge;
mod bar;
mod board;
mod breadcrumb;
mod button;
mod calendar;
mod callback;
mod callout;
mod card;
mod carousel;
mod chart;
mod chat;
mod choice;
mod chosen;
mod code;
mod code_field;
mod color;
mod combobox;
mod confirm;
mod crop;
mod date;
mod description;
mod dialog;
mod dock;
mod drawer;
mod effects;
mod empty;
mod field;
mod files;
mod find;
mod flow;
mod glance;
mod hover_card;
mod kept;
mod live;
mod menu;
mod meter;
mod multi;
mod notices;
mod number;
mod outline;
mod pagination;
mod palette;
mod pictures;
mod planning;
mod popover;
mod progress;
mod radio;
mod range;
mod rating;
mod rolling;
mod rolyn;
mod rows;
mod schedule;
mod scroll_area;
mod search;
mod section;
mod segmented;
mod select;
mod settings;
mod shortcut;
mod show;
mod sidebar;
mod slider;
mod split;
mod stepper;
mod steps;
mod tab_strip;
mod table;
mod tabs;
mod text_field;
mod theme;
mod tile;
mod tiles;
mod time;
mod timeline;
mod toast;
mod toggle;
mod toggle_group;
mod tool_row;
mod tooltip;
mod tour;
mod tree;
mod value;
mod wave;
mod window_bar;

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod props;
#[cfg(test)]
mod redraw_tests;
#[cfg(test)]
mod test_support;

pub use activity::ActivityOptions;
pub use assistant::{Attachment, Prompt, PromptBox, PromptOptions, ThinkingSteps, Voice};
pub use board::{BoardCard, BoardColumn, BoardOptions};
pub use calendar::CalendarOptions;
pub use callout::Tone;
pub use chart::{Chart, Series};
pub use chat::{Chat, ChatMessage, ChatOptions};
pub use code::highlight::{CodeColors, highlight};
pub use code::{CODE_FONT, CodeEditor, CodeOptions, CodePlace, Diff, DiffOptions};
pub use color::ColorOptions;
pub use confirm::Confirm;
pub use crop::{CropOptions, crop_image};
pub use date::Date;
pub use dock::{DockLayout, DockOptions, DockPanel, NoDockLayout};
pub use drawer::DrawerSide;
pub use effects::Reveal;
pub use field::Field;
pub use files::{FileAct, FileDropOptions, FileRowOptions, FileState};
pub use flow::{FlowItem, FlowLink};
pub use glance::{Eyes, PaceOptions, PulseLine, RoutePlan};
pub use live::{FlowRibbons, Globe, GlobePlace};
pub use notices::{Notice, NoticeOptions, NoticePile};
pub use pictures::{Picture, PictureOptions};
pub use planning::{GraphLayout, GraphLink, GraphNode, GraphOptions, PlanSpan, PlanTask};
pub use range::RangeOptions;
pub use rolyn::Rolyn;
pub use schedule::{ScheduleAct, ScheduleEvent, ScheduleOptions};
pub use search::SearchOptions;
pub use settings::{Setting, SettingsOptions, SettingsPage};
pub use shortcut::ShortcutOptions;
pub use show::Work;
pub use sidebar::SidebarItem;
pub use tab_strip::{StripOptions, StripTab, TabAct};
pub use table::{Column, Table};
pub use theme::Theme;
pub use tiles::{Tile, TileOptions, TilePlace};
pub use time::{Time, TimeOptions};
pub use timeline::TimelineItem;
pub use toast::{Toast, ToastTask, Toasts};
pub use tool_row::Tool;
pub use tour::{TourOptions, TourStep};
pub use tree::{Tree, TreeItem, TreePlace};
pub use value::Value;
pub use wave::theme_wave;
pub use window_bar::WindowBarOptions;

#[cfg(test)]
mod keyboard_tests {
    use organza::{Menu, MenuItem, Rect, Slot, div, point, size};

    use crate::test_support::*;
    use crate::{
        ActivityOptions, BoardCard, BoardOptions, CalendarOptions, ChatMessage, ColorOptions, Column, CropOptions,
        Date, DockLayout, DockOptions, DockPanel, FileDropOptions, FileRowOptions, FileState, FlowItem, GraphLayout,
        GraphNode, GraphOptions, Picture, PictureOptions, PlanSpan, PlanTask, RangeOptions, ScheduleEvent,
        ScheduleOptions, SearchOptions, Series, SettingsOptions, SettingsPage, ShortcutOptions, StripOptions, Theme,
        Tile, TileOptions, Time, TimeOptions, TreeItem, WindowBarOptions,
    };

    #[test]
    fn tab_reaches_every_widget_in_order_and_each_shows_the_focus_colour() {
        let theme = Theme::light();
        let slots: Vec<Slot> = (0..7).map(|_| Slot::default()).collect();
        // Boards, each with one stop too.
        let nodes = [(1, "A"), (2, "B")].map(|(id, name)| GraphNode::new(id, name, div()));
        let layout = GraphLayout::new([(1, point(0., 0.)), (2, point(90., 0.))]);
        let (tasks, span) = ([PlanTask::new(1, "A"), PlanTask::new(2, "B")], PlanSpan::new(1, Date::MIN, 2));
        let page = div()
            .flex_col()
            .gap(8.)
            .child(theme.button("Cancel").slot(&slots[0]))
            .child(theme.text_field("").slot(&slots[1]))
            .child(theme.checkbox("Notify", false, |_, _| {}).slot(&slots[2]))
            .child(theme.switch(false, |_, _| {}).slot(&slots[3]))
            .child(theme.slider(0.5, |_, _| {}).slot(&slots[4]))
            .child(theme.select(&["A", "B"], 0, |_, _| {}).slot(&slots[5]))
            // These have their stop within them.
            .child(theme.tabs([("A", div()), ("B", div())], 1, |_, _| {}))
            .child(theme.segmented(&["A", "B"], 1, |_, _| {}))
            .child(theme.radio_group(&["A", "B"], 1, |_, _| {}))
            .child(theme.disclosure("More", div(), false, |_, _| {}))
            .child(theme.number_field(1., 0. ..=9., 1., |_, _| {}))
            .child(theme.combobox(&["A", "B"], 0, |_, _| {}))
            .child(theme.date_picker(None, &CalendarOptions::default(), |_, _| {}))
            .child(theme.color_picker(theme.accent, &ColorOptions::default(), |_, _| {}))
            .child(theme.split_row(div(), div(), 90., 50. ..=200., |_, _| {}).h(20.))
            .child(theme.table([Column::new("A", 90.)], 3, |_, _| String::new()).el().h(80.))
            .child(theme.tree([TreeItem::new(1, "A")]).el().h(40.))
            .child(theme.code_editor("rust", "a").el().h(40.))
            .child(theme.icon_button(an_icon(), "Close"))
            .child(theme.text_area("").min_h(30.))
            .child(theme.danger_button("Delete"))
            .child(theme.field("Name", theme.text_field("")).hint("In full"))
            .child(theme.code_field("00", "", |_, _| {}))
            .child(theme.time_field(None, &TimeOptions::default(), |_, _| {}))
            .child(theme.multi_select(&["A", "B"], vec![0], |_, _| {}))
            .child(theme.toggle_button("Bold", true, |_, _| {}))
            .child(theme.icon_toggle(an_icon(), "Bold", false, |_, _| {}))
            .child(theme.toggle_group(&["A", "B"], vec![1], |_, _| {}))
            .child(theme.menu_button("Edit", Menu::default()))
            .child(theme.rating(2, 5, |_, _| {}))
            .child(theme.shortcut_field(None, &ShortcutOptions::default(), |_, _| {}))
            .child(theme.sidebar(["A", "B"], 1, |_, _| {}).h(40.))
            .child(theme.sidebar_rail(["A", "B"], 1, |_, _| {}).h(40.))
            .child(theme.toolbar().child(theme.button("Link")))
            .child(theme.status_bar().child(theme.icon_button(an_icon(), "Close")))
            .child(theme.window_bar(theme.button("One"), &WindowBarOptions::default()))
            .child(theme.search_field("", &SearchOptions::default(), |_, _| {}))
            .child(theme.tool_row([MenuItem::new("One", |_| {})], "More"))
            .child(theme.tab_strip(["A", "B"], 1, &StripOptions { add: None, ..Default::default() }, |_, _| {}))
            .child(theme.breadcrumb(&["A", "B"], |_, _| {}))
            .child(theme.pagination(4, 20, |_, _| {}))
            .child(theme.stepper(&["A", "B"], 1, |_, _| {}))
            .child(theme.hover_card(theme.button("Ada"), div))
            .child(theme.description_list([("A", theme.button("Open"))]))
            .child(theme.chart(["A", "B"], [Series::line("", [1., 2.])]).el())
            .child(theme.pie_chart([("A", 1.)], |v| v.to_string()))
            .child(theme.diff("rust", "a", "b").el().h(40.))
            .child(theme.chat([ChatMessage::own("A")]).el().h(40.))
            .child(theme.carousel([("A", div()), ("B", div())], 0, |_, _| {}))
            .child(theme.settings([SettingsPage::new("A")], 0, &SettingsOptions::default(), |_, _| {}).h(80.))
            .child(
                theme
                    .dock(
                        [DockPanel::new("a", "A", div())],
                        DockLayout::tabs(["a"]),
                        &DockOptions::default(),
                        |_, _| {},
                    )
                    .h(80.),
            )
            .child(theme.dial(1., 0. ..=2., 1., |_, _| {}).size(40.))
            .child(theme.level(an_icon(), 0.5, |_, _| {}))
            .child(theme.waveform([0.5], 0.5, |_, _| {}))
            .child(theme.pick_bars(&[("A", 1.), ("B", 2.)], 1, |_, _| {}))
            .child(theme.day_strip(Date::MIN, 3, 1, &CalendarOptions::default(), |_, _| {}))
            .child(theme.play_button("Play", false, |_, _| {}))
            .child(theme.round_toggle(an_icon(), "Bell", false, |_, _| {}))
            .child(theme.raised_button("Start"))
            .child(theme.flip_card(div(), div(), false, |_, _| {}).size(40.))
            .child(theme.card_ring([("A", div()), ("B", div())], size(40., 30.), 0, |_, _| {}))
            .child(theme.card_flow([("A", div()), ("B", div())], size(40., 30.), 0, |_, _| {}))
            .child(theme.card_pile([("A", div()), ("B", div())], size(40., 30.), 0, |_, _| {}))
            .child(theme.before_after(div(), div(), 0.5, |_, _| {}).h(20.))
            .child(theme.hold_button("Hold", |_, _| {}))
            .child(theme.island(div(), div(), false, |_, _| {}))
            .child(theme.launch_bar([("A", div()), ("B", div())], |_, _| {}))
            .child(theme.opening_card("Open", div, div, false, |_, _| {}).h(20.))
            .child(theme.wheel_picker(&["A", "B"], 0, |_, _| {}))
            .child(theme.work_button(["Save", "", "", ""], crate::Work::Idle, |_, _| {}))
            .child(theme.endless_row([theme.button("One")], 0.))
            .child(theme.busy_card(theme.button("Two"), false))
            .child(theme.confetti(theme.button("Three"), 0))
            .child(theme.range_calendar(None, &CalendarOptions::default(), |_, _| {}))
            .child(theme.date_range_picker(None, &CalendarOptions::default(), |_, _| {}))
            .child(theme.range_slider((0.2, 0.8), &RangeOptions::default(), |v| v.to_string(), |_, _| {}))
            .child(theme.activity_grid(Date::MIN, [1; 9], &ActivityOptions::default(), |_, _| String::new()))
            .child(theme.file_drop(&FileDropOptions::default(), |_, _| {}))
            .child(theme.file_row("A", 1, FileState::Done, &FileRowOptions::default(), |_, _| {}))
            .child(
                theme
                    .board(["A"], [BoardCard::new("B", div())], vec![vec![0]], &BoardOptions::default(), |_, _| {})
                    .h(90.),
            )
            .child(theme.sortable([BoardCard::new("A", div())], vec![0], &BoardOptions::default(), |_, _| {}))
            .child(theme.dark_switch("Dark", false, |_, _| {}))
            .child(theme.tiles([Tile::new("A", div())], vec![], &TileOptions::default(), |_, _| {}))
            .child(
                theme
                    .week_schedule(
                        Date::MIN,
                        vec![ScheduleEvent::new("A", Date::MIN, Time::MIN, Time::MAX)],
                        &ScheduleOptions::default(),
                        |_, _| {},
                    )
                    .h(90.),
            )
            .child(theme.picture_crop(an_image(), Rect::new(0., 0., 1., 1.), &CropOptions::default(), |_, _| {}).h(60.))
            .child(theme.flow_menu([FlowItem::new("A", div), FlowItem::link("B", |_| {})], None))
            .child(theme.prompt_box("Ask", |_, _, _| {}).el())
            .child(theme.thinking_steps("Thinking").el())
            .child(theme.node_graph(nodes, layout, &GraphOptions::default(), |_, _| {}).size(200.))
            .child(theme.day_plan(Date::MIN, 7, tasks, vec![span], &CalendarOptions::default(), |_, _| {}).size(200.))
            .child(theme.globe([]).el().size(40.))
            .child(theme.flow_ribbons([("A", "B", 1.)]).el().h(40.))
            .child(
                theme.picture_grid(["A", "B"].map(|name| Picture::new(an_image(), name)), &PictureOptions::default()),
            )
            .child(theme.button("Last").slot(&slots[6]));
        let mut ui = ui_with(page);
        for (i, slot) in slots.iter().enumerate() {
            if i == 6 {
                for _ in 0..89 {
                    tab(&mut ui);
                    assert!(focus_drawn(&ui, theme.focus), "each of these has one stop, which shows the focus");
                }
            }
            tab(&mut ui);
            let id = slot.get().expect("mounted");
            assert_eq!(ui.focused(), Some(id));
            assert!(focus_drawn(&ui, theme.focus), "the focus colour is drawn for the focused widget");
        }
        tab(&mut ui);
        assert_eq!(ui.focused(), slots[0].get(), "Tab wraps to the first widget");
    }
}
