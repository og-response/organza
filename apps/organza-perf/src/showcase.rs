//! The showcase `gpui_perf` measures, rebuilt with Organza: a toolbar, a sidebar
//! of 245 pages, a page header, a page (24 sections of components, a 5,000-row
//! table or a 5,000-message list) and a status bar. The same sizes, colours,
//! counts and timers, so that a frame has the same work to do.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use organza::{
    Color, El, Event, FONT_MEDIUM, FONT_SEMIBOLD, FrameStats, NodeId, Slot, Ui, VirtualList, div, hsla, point, rgba,
    taffy, text,
};

use crate::metrics::{Cost, Sample};
use crate::theme::Theme;

use crate::workspace::Workspace;

pub const TABLE_ROWS: usize = 5_000;
pub const MESSAGES: usize = 5_000;
pub const BUTTON_PAGE: usize = 9;
const SAMPLE_EVERY: Duration = Duration::from_millis(500);
const APP_STATE_EVERY: Duration = Duration::from_secs(2);
const REFRESH_EVERY: Duration = Duration::from_millis(33);
const DEMO_STEP: Duration = Duration::from_secs(6);

/// Whether a periodic timer is due at `now`; moves it to its next period.
fn due(next: &mut Instant, every: Duration, now: Instant) -> bool {
    if now < *next {
        return false;
    }
    *next += every;
    if *next <= now {
        *next = now + every;
    }
    true
}
const SPINNER_PERIOD: f32 = 0.8;
/// How far each frame scrolls: as fast as a wheel spun hard.
const SCROLL_SPEED: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scroll {
    Off,
    Sidebar,
    Page,
    Table,
    List,
    Watchlist,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PageKind {
    Components,
    Table,
    List,
    Workspace,
    Chat,
}

const COMPONENTS: [&str; 48] = [
    "Accordion",
    "Alert",
    "Avatar",
    "Badge",
    "Breadcrumb",
    "Button",
    "Calendar",
    "Card",
    "Checkbox",
    "Clipboard",
    "Collapsible",
    "Combobox",
    "DataTable",
    "DatePicker",
    "Dialog",
    "Dropdown",
    "Editor",
    "Form",
    "GroupBox",
    "Icon",
    "Image",
    "Input",
    "Kbd",
    "Label",
    "List",
    "Menu",
    "Notification",
    "NumberInput",
    "Pagination",
    "Popover",
    "Progress",
    "Radio",
    "Rating",
    "Resizable",
    "Scrollbar",
    "Select",
    "Separator",
    "Settings",
    "Sheet",
    "Sidebar",
    "Skeleton",
    "Slider",
    "Spinner",
    "Switch",
    "Table",
    "Tabs",
    "Tag",
    "Tooltip",
];

/// The sidebar's groups and their pages, as `gpui_perf` has them.
fn groups() -> &'static [(&'static str, Vec<String>)] {
    static GROUPS: OnceLock<Vec<(&'static str, Vec<String>)>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        let mut groups = vec![
            ("Chat", vec!["Allsum chat".to_string()]),
            ("Getting started", ["Introduction", "Installation", "Theming"].map(String::from).to_vec()),
            ("Components", COMPONENTS.map(String::from).to_vec()),
        ];
        for group in ["Recipes", "Patterns", "Layouts", "Accessibility"] {
            let lower = group.to_lowercase();
            groups.push((group, COMPONENTS.iter().map(|c| format!("{c} {lower}")).collect()));
        }
        groups.push(("Applications", vec!["Trading workspace".to_string()]));
        groups
    })
}

fn pages() -> impl Iterator<Item = &'static str> {
    groups().iter().flat_map(|(_, pages)| pages.iter().map(String::as_str))
}

fn page_count() -> usize {
    groups().iter().map(|(_, pages)| pages.len()).sum()
}

fn page_name(page: usize) -> &'static str {
    pages().nth(page).unwrap_or_default()
}

/// The index of the page whose name equals `name`, ignoring case.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn page_named(name: &str) -> Option<usize> {
    pages().position(|page| page.eq_ignore_ascii_case(name))
}

pub fn table_page() -> usize {
    pages().position(|name| name == "DataTable").unwrap_or(0)
}

pub fn list_page() -> usize {
    pages().position(|name| name == "List").unwrap_or(0)
}

pub fn workspace_page() -> usize {
    pages().position(|name| name == "Trading workspace").unwrap_or(0)
}

fn page_kind(page: usize) -> PageKind {
    if page == 0 {
        PageKind::Chat
    } else if page == workspace_page() {
        PageKind::Workspace
    } else if page == table_page() {
        PageKind::Table
    } else if page == list_page() {
        PageKind::List
    } else {
        PageKind::Components
    }
}

#[derive(Clone, Copy)]
enum Command {
    Select(usize),
    Scroll(Scroll),
    ToggleRefresh,
    ToggleStream,
}

type Commands = Rc<RefCell<Vec<Command>>>;

fn send(commands: &Commands, command: Command) -> impl FnMut(&mut Ui, NodeId) + 'static {
    let commands = commands.clone();
    move |ui, _| {
        commands.borrow_mut().push(command);
        ui.request_frame();
    }
}

struct Stock {
    symbol: String,
    name: String,
    price: f64,
    change: f64,
    volume: u64,
    high: f64,
    low: f64,
}

struct Table {
    rows: Vec<Stock>,
    tick: usize,
}

impl Table {
    fn new() -> Table {
        let rows = (0..TABLE_ROWS)
            .map(|ix| {
                let price = 10. + (ix * 37 % 1000) as f64 / 7.;
                Stock {
                    symbol: format!("S{ix:04}"),
                    name: format!("Company {ix}"),
                    price,
                    change: 0.,
                    volume: (ix as u64 * 7919) % 1_000_000,
                    high: price * 1.05,
                    low: price * 0.95,
                }
            })
            .collect();
        Table { rows, tick: 0 }
    }

    /// Changes a third of the first 2,000 rows, as `gpui_perf`'s timer does.
    fn tick(&mut self) {
        self.tick += 1;
        let tick = self.tick;
        for (ix, row) in self.rows.iter_mut().take(2_000).enumerate() {
            if (ix + tick).is_multiple_of(3) {
                let delta = (((ix * 13 + tick * 7) % 21) as f64 - 10.) / 100.;
                row.price = (row.price + delta).max(0.01);
                row.change = delta;
                row.volume += (ix % 50) as u64;
                row.high = row.high.max(row.price);
                row.low = row.low.min(row.price);
            }
        }
    }
}

struct Message {
    author: &'static str,
    initials: &'static str,
    hue: f32,
    time: String,
    body: String,
}

fn messages() -> Vec<Message> {
    const AUTHORS: [(&str, &str); 5] =
        [("Jason Lee", "JL"), ("Ada Byron", "AB"), ("Zhang Yi", "ZY"), ("Mira Kant", "MK"), ("Theo Rust", "TR")];
    const SENTENCES: [&str; 6] = [
        "The table scrolls smoothly now.",
        "Retained views keep what did not change from the last frame, so a frame only pays for what moved.",
        "Could you check the sidebar as well?",
        "I measured it with the showcase: most of the time goes to laying out text that did not change, which the new measurement cache skips.",
        "Looks good to me.",
        "Scrolling a long page moves every view in it, and each of them is built again where it lands.",
    ];
    (0..MESSAGES)
        .map(|ix| {
            let (author, initials) = AUTHORS[ix * 7 % AUTHORS.len()];
            let sentences = 1 + ix * 11 % 4;
            let body = (0..sentences).map(|n| SENTENCES[(ix + n * 5) % SENTENCES.len()]).collect::<Vec<_>>().join(" ");
            Message {
                author,
                initials,
                hue: (ix * 7 % AUTHORS.len()) as f32 / AUTHORS.len() as f32,
                time: format!("{:02}:{:02}", 9 + ix / 60 % 12, ix % 60),
                body,
            }
        })
        .collect()
}

/// `1234567` as `1,234,567`.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[derive(Clone, Copy)]
enum Column {
    Fixed(f32, bool),
    Fill,
}

const COLUMNS: [(&str, Column); 8] = [
    ("#", Column::Fixed(64., true)),
    ("Symbol", Column::Fixed(80., false)),
    ("Name", Column::Fill),
    ("Price", Column::Fixed(96., true)),
    ("Change", Column::Fixed(96., true)),
    ("Volume", Column::Fixed(128., true)),
    ("High", Column::Fixed(96., true)),
    ("Low", Column::Fixed(96., true)),
];

fn cell(column: Column) -> El {
    let cell = div().flex().items_center().px(12.).overflow_hidden().whitespace_nowrap();
    match column {
        Column::Fixed(w, numeric) => cell.w(w).flex_shrink_0().when(numeric, |c| c.justify_end()),
        Column::Fill => cell.flex_1().min_w(128.),
    }
}

fn change_color(t: &Theme, change: f64) -> Color {
    if change > 0. {
        t.success
    } else if change < 0. {
        t.danger
    } else {
        t.muted_foreground
    }
}

/// The texts of a row's changing columns: price, change, volume, high, low.
fn quote_texts(stock: &Stock) -> [String; 5] {
    [
        format!("{:.2}", stock.price),
        format!("{:+.2}%", stock.change * 100. / stock.price),
        grouped(stock.volume),
        format!("{:.2}", stock.high),
        format!("{:.2}", stock.low),
    ]
}

fn table_row(t: &Theme, ix: usize, stock: &Stock) -> El {
    let [price, change, volume, high, low] = quote_texts(stock);
    let values: [(String, Option<Color>); 8] = [
        ((ix + 1).to_string(), Some(t.muted_foreground)),
        (stock.symbol.clone(), None),
        (stock.name.clone(), None),
        (price, None),
        (change, Some(change_color(t, stock.change))),
        (volume, None),
        (high, None),
        (low, None),
    ];
    div()
        .flex()
        .flex_row()
        .w_full()
        .h(32.)
        .border_b(1.)
        .border_color(t.border)
        .layer()
        .when(ix % 2 == 1, |r| r.bg(t.stripe))
        .hover_bg(t.accent)
        .children(values.into_iter().zip(COLUMNS).map(|((text, color), (_, column))| {
            let c = cell(column);
            match color {
                Some(color) => c.text_color(color),
                None => c,
            }
            .child(text)
        }))
}

fn message_item(t: &Theme, m: &Message, unread: bool) -> El {
    div()
        .flex()
        .w_full()
        .gap(12.)
        .px(24.)
        .py(12.)
        .layer()
        .when(unread, |e| e.bg(t.accent))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(32.)
                .rounded_full()
                .bg(hsla(m.hue, 0.45, 0.55, 1.))
                .text_xs()
                .font_weight(FONT_MEDIUM)
                .text_color(t.avatar_foreground)
                .child(m.initials),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(4.)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(8.)
                        .child(div().text_sm().font_weight(FONT_MEDIUM).child(m.author))
                        .child(div().text_xs().text_color(t.muted_foreground).child(m.time.as_str())),
                )
                .child(div().text_sm().child(m.body.as_str())),
        )
}

#[derive(Clone, Copy)]
enum Kind {
    Buttons,
    Avatars,
    Badges,
    Inputs,
    Switches,
}

struct Badge {
    node: NodeId,
    text: NodeId,
    item: usize,
}

fn badge_value(item: usize, unread: usize) -> usize {
    (item * 7 + unread) % 120
}

fn badge_text(value: usize) -> String {
    if value > 99 { "99+".to_string() } else { value.to_string() }
}

fn button(t: &Theme, item: usize) -> El {
    const LABELS: [&str; 6] = ["Save", "Duplicate", "Export…", "Share…", "Archive", "Rename…"];
    let base = div()
        .flex()
        .items_center()
        .gap(8.)
        .h(32.)
        .px(12.)
        .rounded(t.radius)
        .text_sm()
        .font_weight(FONT_MEDIUM)
        .on_click(|_, _| {})
        .child(LABELS[item % LABELS.len()]);
    match item % 3 {
        0 => base.border(1.).border_color(t.border).bg(t.secondary).hover_bg(t.secondary_hover),
        1 => base.border(1.).border_color(t.input).hover_bg(t.accent),
        _ => base.hover_bg(t.accent),
    }
}

fn avatar(t: &Theme, section_ix: usize, item: usize, unread: usize, badges: &mut Vec<(Slot, Slot, usize)>) -> El {
    let hue = ((section_ix * 31 + item * 17) % 100) as f32 / 100.;
    let value = badge_value(item, unread);
    let (node, label) = (Slot::default(), Slot::default());
    badges.push((node.clone(), label.clone(), item));
    div()
        .relative()
        .size(40.)
        .child(
            div()
                .size_full()
                .rounded_full()
                .bg(hsla(hue, 0.45, 0.55, 1.))
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .font_weight(FONT_MEDIUM)
                .text_color(t.avatar_foreground)
                .child(["JL", "AB", "ZY", "MK"][item % 4]),
        )
        .child(
            div()
                .absolute()
                .top(-4.)
                .right(-6.)
                .px(4.)
                .rounded_full()
                .bg(t.danger)
                .text_color(t.danger_foreground)
                .text_xs()
                .when(value == 0, |e| e.hidden())
                .slot(&node)
                .child(text(badge_text(value)).slot(&label)),
        )
}

fn badge(t: &Theme, item: usize) -> El {
    const LABELS: [&str; 5] = ["Draft", "Shared", "Archived", "Internal", "Beta"];
    div()
        .px(8.)
        .py(2.)
        .rounded_full()
        .border(1.)
        .border_color(t.border)
        .text_xs()
        .font_weight(FONT_MEDIUM)
        .child(LABELS[item % LABELS.len()])
}

fn input(t: &Theme, item: usize) -> El {
    const PLACEHOLDERS: [&str; 4] = ["Name", "Email address", "Search", "Project"];
    let (focus, rest) = (t.foreground, t.input);
    let mut focused = false;
    div()
        .w(192.)
        .h(32.)
        .px(12.)
        .flex()
        .items_center()
        .rounded(t.radius)
        .border(1.)
        .border_color(rest)
        .text_sm()
        .text_color(t.muted_foreground)
        .on_click(move |ui, id| {
            focused = !focused;
            ui.set_paint(id, |p| p.border_color = if focused { focus } else { rest });
        })
        .child(PLACEHOLDERS[item % PLACEHOLDERS.len()])
}

fn switch_track(t: &Theme, on: bool) -> El {
    div()
        .flex()
        .items_center()
        .w(28.)
        .h(16.)
        .p(2.)
        .rounded_full()
        .bg(if on { t.primary } else { t.input })
        .when(on, |e| e.justify_end())
        .child(div().size(12.).rounded_full().bg(if on { t.primary_foreground } else { t.background }))
}

fn toggle(t: &Theme, item: usize) -> El {
    const LABELS: [&str; 4] = ["Notifications", "Sync", "Auto-save", "Dark mode"];
    let mut on = item.is_multiple_of(2);
    let colors = (t.primary, t.input, t.primary_foreground, t.background);
    div()
        .flex()
        .items_center()
        .gap(8.)
        .text_sm()
        .on_click(move |ui, id| {
            on = !on;
            let (primary, input, primary_fg, background) = colors;
            let track = ui.children(id)[0];
            let knob = ui.children(track)[0];
            ui.set_bg(track, if on { primary } else { input });
            ui.set_bg(knob, if on { primary_fg } else { background });
            ui.set_style(track, |s| {
                s.justify_content =
                    if on { taffy::AlignContent::FLEX_END } else { taffy::Style::<String>::DEFAULT.justify_content };
            });
        })
        .child(switch_track(t, on))
        .child(LABELS[item % LABELS.len()])
}

fn section(t: &Theme, seed: usize, section_ix: usize, unread: usize, badges: &mut Vec<(Slot, Slot, usize)>) -> El {
    let kind = [Kind::Buttons, Kind::Avatars, Kind::Badges, Kind::Inputs, Kind::Switches][(seed + section_ix) % 5];
    let count = 3 + (seed * 7 + section_ix * 5) % 9;
    let n = section_ix + 1;
    let (title, description) = match kind {
        Kind::Buttons => (format!("Buttons {n}"), "Default, outline and ghost buttons, at the medium size."),
        Kind::Avatars => (format!("Avatars {n}"), "Avatars with a count of unread messages."),
        Kind::Badges => (format!("Badges {n}"), "Neutral badges classifying an item."),
        Kind::Inputs => (format!("Inputs {n}"), "Inputs holding their state in keyed entities; click one to focus it."),
        Kind::Switches => {
            (format!("Switches {n}"), "Switches holding their state in keyed entities; click one to toggle it.")
        }
    };
    let items: Vec<El> = (0..count)
        .map(|item| match kind {
            Kind::Buttons => button(t, item),
            Kind::Avatars => avatar(t, section_ix, item, unread, badges),
            Kind::Badges => badge(t, item),
            Kind::Inputs => input(t, item),
            Kind::Switches => toggle(t, item),
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(12.)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(4.)
                .child(div().text_sm().font_weight(FONT_MEDIUM).child(title))
                .child(div().text_xs().text_color(t.muted_foreground).child(description)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .p(16.)
                .rounded(t.radius_lg)
                .border(1.)
                .border_color(t.border)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .w_full()
                        .justify_center()
                        .items_center()
                        .gap(16.)
                        .children(items),
                ),
        )
}

enum Page {
    Components { scroll: NodeId, badges: Vec<Badge> },
    Table { list: VirtualList, caption: NodeId },
    List { list: VirtualList },
    Workspace,
    Placeholder,
}

pub struct Showcase {
    t: Rc<Theme>,
    commands: Commands,
    toolbar: NodeId,
    track: NodeId,
    refresh_switch: NodeId,
    stream_switch: NodeId,
    spinner: Option<NodeId>,
    sidebar_scroll: NodeId,
    sidebar_rows: Vec<NodeId>,
    unread_text: NodeId,
    title: NodeId,
    description: NodeId,
    host: NodeId,
    /// The status bar's values: FPS, CPU, main thread, P-cores, memory, frame, laid out, encoded, patched.
    status: [NodeId; 9],
    pub active: usize,
    page: Page,
    table: Table,
    messages: Vec<Message>,
    workspace: Workspace,
    pub scroll: Scroll,
    direction: f32,
    pub spinning: bool,
    started: Instant,
    pub refreshing: bool,
    next_refresh: Instant,
    unread: usize,
    next_unread: Instant,
    next_sample: Instant,
    last_sample: Option<Sample>,
    /// Frames drawn.
    pub frames: u64,
    seen_frame: u64,
    demo: Option<Instant>,
    frame_stats: [u64; 3],
    sampled_stats: [u64; 3],
}

fn value(w: f32, slot: &Slot, fg: Color) -> El {
    div().flex().justify_end().w(w).text_color(fg).child(text("-").slot(slot))
}

fn field(label: &'static str, values: Vec<El>) -> El {
    div().flex().flex_shrink_0().items_center().gap(4.).child(label).children(values)
}

impl Showcase {
    pub fn new(ui: &mut Ui, theme: Theme) -> Showcase {
        let t = Rc::new(theme);
        let commands = Commands::default();
        let [toolbar, track, refresh_switch, stream_switch, sidebar_scroll, unread_text, title, description, host]: [Slot; 9] = Default::default();
        let s: [Slot; 9] = Default::default();
        let row_slots: Vec<Slot> = (0..page_count()).map(|_| Slot::default()).collect();
        let border = t.border;

        let toolbar_el = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(16.)
            .h(40.)
            .px(16.)
            .border_b(1.)
            .border_color(border)
            .text_sm()
            .slot(&toolbar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h(24.)
                    .px(8.)
                    .rounded(t.radius)
                    .bg(t.build)
                    .text_color(t.build_foreground)
                    .font_weight(FONT_MEDIUM)
                    .child("Organza"),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(8.)
                    .child(div().text_color(t.muted_foreground).child("Auto-scroll"))
                    .child(Self::track_el(&t, &commands, Scroll::Off).slot(&track)),
            )
            .child(div().w(1.).h(16.).bg(border))
            .child(
                Self::switch_el(&t, "Refresh data", false)
                    .on_click(send(&commands, Command::ToggleRefresh))
                    .slot(&refresh_switch),
            )
            .child(
                Self::switch_el(&t, "Stream quotes", false)
                    .on_click(send(&commands, Command::ToggleStream))
                    .slot(&stream_switch),
            );

        let mut index = 0;
        let sidebar_groups: Vec<El> = groups()
            .iter()
            .map(|(title, pages)| {
                let rows: Vec<El> = pages
                    .iter()
                    .map(|name| {
                        let page = index;
                        index += 1;
                        Self::sidebar_row(&t, &commands, page, name, page == BUTTON_PAGE).slot(&row_slots[page])
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(2.)
                    .child(
                        div()
                            .px(8.)
                            .pt(16.)
                            .pb(4.)
                            .text_xs()
                            .font_weight(FONT_MEDIUM)
                            .text_color(t.muted_foreground)
                            .child(*title),
                    )
                    .children(rows)
            })
            .collect();
        let sidebar = div()
            .flex()
            .flex_col()
            .w(256.)
            .h_full()
            .flex_shrink_0()
            .bg(t.sidebar)
            .border_r(1.)
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(8.)
                    .pb(16.)
                    .slot(&sidebar_scroll)
                    .children(sidebar_groups),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(16.)
                    .py(8.)
                    .border_t(1.)
                    .border_color(border)
                    .text_xs()
                    .text_color(t.muted_foreground)
                    .child(text("3 unread").slot(&unread_text)),
            );

        let header = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(4.)
            .px(24.)
            .py(16.)
            .border_b(1.)
            .border_color(border)
            .child(div().text_xl().font_weight(FONT_SEMIBOLD).child(text(page_name(BUTTON_PAGE)).slot(&title)))
            .child(div().text_sm().text_color(t.muted_foreground).child(text("").slot(&description)));

        let fg = t.foreground;
        let separator = || div().w(1.).h(12.).bg(border);
        let status = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(28.)
            .px(16.)
            .gap(12.)
            .whitespace_nowrap()
            .border_t(1.)
            .border_color(border)
            .bg(t.sidebar)
            .text_xs()
            .text_color(t.muted_foreground)
            .child(div().text_color(fg).child("Organza"))
            .child(separator())
            .child(field("FPS", vec![value(28., &s[0], fg)]))
            .child(field("CPU", vec![value(32., &s[1], fg)]))
            .child(field("Main thread", vec![value(32., &s[2], fg)]))
            .child(field("P-cores", vec![value(32., &s[3], fg)]))
            .child(field("Memory", vec![value(40., &s[4], fg), "MB".into()]))
            .child(separator())
            .child(field("Frame", vec![value(40., &s[5], fg), "ms".into()]))
            .child(field("Laid out", vec![value(40., &s[6], fg)]))
            .child(field("Encoded", vec![value(48., &s[7], fg)]))
            .child(field("Patched", vec![value(32., &s[8], fg)]));

        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.background)
            .text_color(t.foreground)
            .tabular_numbers()
            .child(toolbar_el)
            .child(
                div().flex().flex_1().min_h_0().child(sidebar).child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(header)
                        .child(div().flex().flex_col().flex_1().min_h_0().slot(&host)),
                ),
            )
            .child(status);
        let root_id = ui.root();
        ui.append(root_id, root);

        let now = Instant::now();
        let get = |s: &Slot| s.get().expect("mounted");
        let mut showcase = Showcase {
            commands,
            toolbar: get(&toolbar),
            track: get(&track),
            refresh_switch: get(&refresh_switch),
            stream_switch: get(&stream_switch),
            spinner: None,
            sidebar_scroll: get(&sidebar_scroll),
            sidebar_rows: row_slots.iter().map(get).collect(),
            unread_text: get(&unread_text),
            title: get(&title),
            description: get(&description),
            host: get(&host),
            status: s.each_ref().map(get),
            active: usize::MAX,
            page: Page::Placeholder,
            table: Table::new(),
            messages: messages(),
            workspace: Workspace::new(t.clone()),
            scroll: Scroll::Off,
            direction: 1.,
            spinning: false,
            started: now,
            refreshing: false,
            next_refresh: now,
            unread: 3,
            next_unread: now + APP_STATE_EVERY,
            next_sample: now,
            last_sample: None,
            frames: 0,
            seen_frame: 0,
            demo: None,
            frame_stats: [0; 3],
            sampled_stats: [0; 3],
            t,
        };
        showcase.select(ui, BUTTON_PAGE);
        showcase
    }

    fn track_el(t: &Theme, commands: &Commands, selected: Scroll) -> El {
        let options = [
            (Scroll::Off, "Off"),
            (Scroll::Sidebar, "Sidebar"),
            (Scroll::Page, "Page"),
            (Scroll::Table, "Table"),
            (Scroll::List, "List"),
            (Scroll::Watchlist, "Watchlist"),
        ];
        div().flex().items_center().gap(2.).p(2.).rounded(t.radius).bg(t.muted).children(options.map(
            |(scroll, label)| {
                let on = scroll == selected;
                div()
                    .flex()
                    .items_center()
                    .h(24.)
                    .px(8.)
                    .rounded(t.radius_sm)
                    .text_color(t.muted_foreground)
                    .when(on, |e| {
                        e.bg(t.background).text_color(t.foreground).font_weight(FONT_MEDIUM).shadow(
                            rgba(0x0000000d),
                            point(0., 1.),
                            2.,
                            0.,
                        )
                    })
                    .on_click(send(commands, Command::Scroll(scroll)))
                    .child(label)
            },
        ))
    }

    fn switch_el(t: &Theme, label: &'static str, on: bool) -> El {
        div()
            .flex()
            .items_center()
            .gap(8.)
            .h(24.)
            .px(4.)
            .rounded(t.radius)
            .hover_bg(t.accent)
            .child(switch_track(t, on))
            .child(label)
    }

    fn sidebar_row(t: &Theme, commands: &Commands, page: usize, name: &str, selected: bool) -> El {
        div()
            .flex()
            .items_center()
            .h(28.)
            .px(8.)
            .rounded(t.radius)
            .text_sm()
            .when(selected, |e| e.bg(t.sidebar_accent).font_weight(FONT_MEDIUM))
            .when(!selected, |e| e.hover_bg(t.sidebar_accent.opacity(0.6)))
            .on_click(send(commands, Command::Select(page)))
            .child(name)
    }

    /// Replaces `node` with a node built from `el`, in the same place.
    fn replace(ui: &mut Ui, node: NodeId, el: El) -> NodeId {
        let parent = ui.parent(node).expect("not the root");
        let index = ui.children(parent).iter().position(|&c| c == node).unwrap_or(0);
        ui.remove(node);
        ui.insert(parent, index, el).expect("the parent is live")
    }

    pub fn set_scroll(&mut self, ui: &mut Ui, scroll: Scroll) {
        if self.scroll == scroll {
            return;
        }
        self.scroll = scroll;
        let el = Self::track_el(&self.t, &self.commands, scroll);
        self.track = Self::replace(ui, self.track, el);
        // Scrolling something shows the page it is on, as gpui_perf's show_scroll does.
        let page = match scroll {
            Scroll::Table if self.active != table_page() => Some(table_page()),
            Scroll::List if self.active != list_page() => Some(list_page()),
            Scroll::Watchlist if self.active != workspace_page() => Some(workspace_page()),
            Scroll::Page if !matches!(self.page, Page::Components { .. }) => Some(BUTTON_PAGE),
            _ => None,
        };
        if let Some(page) = page {
            self.select(ui, page);
        }
    }

    /// `--demo`: scrolls the sidebar, a page, the table and the list in
    /// turn, [`DEMO_STEP`] each, as gpui_perf's `--demo` does.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn start_demo(&mut self) {
        self.demo = Some(Instant::now());
    }

    pub fn set_spinning(&mut self, ui: &mut Ui, spinning: bool) {
        self.spinning = spinning;
        match (spinning, self.spinner) {
            (true, None) => {
                let el = div().size(12.).rounded_full().bg(self.t.foreground).opacity(0.2);
                self.spinner = ui.insert(self.toolbar, 1, el);
            }
            (false, Some(node)) => {
                ui.remove(node);
                self.spinner = None;
            }
            _ => {}
        }
    }

    pub fn set_refreshing(&mut self, ui: &mut Ui, refreshing: bool) {
        if self.refreshing == refreshing {
            return;
        }
        self.refreshing = refreshing;
        self.next_refresh = Instant::now() + REFRESH_EVERY;
        let el =
            Self::switch_el(&self.t, "Refresh data", refreshing).on_click(send(&self.commands, Command::ToggleRefresh));
        self.refresh_switch = Self::replace(ui, self.refresh_switch, el);
        self.update_caption(ui);
    }

    /// Starts or stops the workspace's quote stream and shows the workspace,
    /// as `gpui_perf`'s switch does.
    pub fn set_streaming(&mut self, ui: &mut Ui, on: bool) {
        if self.workspace.streaming() == on {
            return;
        }
        self.workspace.set_streaming(on);
        let el = Self::switch_el(&self.t, "Stream quotes", on).on_click(send(&self.commands, Command::ToggleStream));
        self.stream_switch = Self::replace(ui, self.stream_switch, el);
        self.select(ui, workspace_page());
    }

    pub fn set_quotes_per_tick(&mut self, quotes: usize) {
        self.workspace.quotes_per_tick = quotes;
    }

    pub fn hover_watchlist(&self, ui: &mut Ui, frame: usize) {
        self.workspace.hover(ui, frame);
    }

    fn update_caption(&self, ui: &mut Ui) {
        if let Page::Table { caption, .. } = &self.page {
            ui.set_text(
                *caption,
                if self.refreshing {
                    "Updating a third of the first 2,000 rows every 33 ms."
                } else {
                    "5,000 quotes. Turn on “Refresh data” to update rows every 33 ms."
                },
            );
        }
    }

    /// Shows a page. Showing the page already shown scrolls it back to the
    /// top, as `gpui_perf`'s container does.
    pub fn select(&mut self, ui: &mut Ui, page: usize) {
        if page == self.active {
            if let Page::Components { scroll, .. } = &self.page {
                ui.scroll_to(*scroll, 0.);
            }
            return;
        }
        let t = self.t.clone();
        if let Some(&old) = self.sidebar_rows.get(self.active) {
            let el = Self::sidebar_row(&t, &self.commands, self.active, page_name(self.active), false);
            self.sidebar_rows[self.active] = Self::replace(ui, old, el);
        }
        let el = Self::sidebar_row(&t, &self.commands, page, page_name(page), true);
        self.sidebar_rows[page] = Self::replace(ui, self.sidebar_rows[page], el);
        self.active = page;
        let name = page_name(page);
        ui.set_text(self.title, name);
        let kind = page_kind(page);
        let description = match kind {
            PageKind::Chat => "Allsum Desktop's chat window: a cached 200-message transcript.".to_string(),
            PageKind::Workspace => {
                "Docked market panels, every one subscribed to a feed of streaming quotes.".to_string()
            }
            PageKind::Table => "A virtualized table of quotes that a timer keeps updating.".to_string(),
            PageKind::List => "A conversation of messages of different heights, in a gpui::list.".to_string(),
            PageKind::Components => format!("Examples of {name}, in sections of components."),
        };
        ui.set_text(self.description, &description);
        ui.clear_children(self.host);
        self.workspace.unmount();
        self.page = match kind {
            PageKind::Components => {
                let scroll = Slot::default();
                let mut slots = Vec::new();
                let seed = page.saturating_sub(1);
                let sections: Vec<El> = (0..24).map(|ix| section(&t, seed, ix, self.unread, &mut slots)).collect();
                ui.append(
                    self.host,
                    div()
                        .size_full()
                        .overflow_y_scroll()
                        .slot(&scroll)
                        .child(div().w_full().p(24.).child(div().flex().flex_col().gap(24.).children(sections))),
                );
                let badges = slots
                    .iter()
                    .map(|(node, text, item)| Badge {
                        node: node.get().unwrap(),
                        text: text.get().unwrap(),
                        item: *item,
                    })
                    .collect();
                Page::Components { scroll: scroll.get().unwrap(), badges }
            }
            PageKind::Table => {
                let rows = Slot::default();
                let caption = Slot::default();
                ui.append(
                    self.host,
                    div().size_full().p(24.).child(
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .gap(12.)
                            .child(div().text_xs().text_color(t.muted_foreground).child(text("").slot(&caption)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .rounded(t.radius_lg)
                                    .border(1.)
                                    .border_color(t.border)
                                    .overflow_hidden()
                                    .text_sm()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .h(32.)
                                            .flex_shrink_0()
                                            .bg(t.muted)
                                            .border_b(1.)
                                            .border_color(t.border)
                                            .text_color(t.muted_foreground)
                                            .font_weight(FONT_MEDIUM)
                                            .children(COLUMNS.map(|(title, column)| cell(column).child(title))),
                                    )
                                    .child(div().flex_1().min_h_0().overflow_y_scroll().slot(&rows)),
                            ),
                    ),
                );
                let list = VirtualList::new(ui, rows.get().unwrap(), TABLE_ROWS, 32.);
                Page::Table { list, caption: caption.get().unwrap() }
            }
            PageKind::List => {
                let container = Slot::default();
                ui.append(self.host, div().size_full().overflow_y_scroll().slot(&container));
                let list = VirtualList::new(ui, container.get().unwrap(), MESSAGES, 80.).with_overscan(200.);
                Page::List { list }
            }
            PageKind::Workspace => {
                self.workspace.mount(ui, self.host);
                Page::Workspace
            }
            PageKind::Chat => {
                ui.append(self.host, div().p(24.).child("Not built in Organza yet."));
                Page::Placeholder
            }
        };
        self.update_caption(ui);
        self.update_lists(ui);
    }

    fn update_lists(&mut self, ui: &mut Ui) {
        let t = &*self.t;
        match &mut self.page {
            Page::Table { list, .. } => {
                let rows = &self.table.rows;
                list.update(ui, &mut |_, ix| table_row(t, ix, &rows[ix]));
            }
            Page::List { list } => {
                let messages = &self.messages;
                let unread = self.unread % 20;
                list.update(ui, &mut |_, ix| message_item(t, &messages[ix], ix < unread));
            }
            Page::Workspace => self.workspace.update_list(ui),
            _ => {}
        }
    }

    fn refresh_rows(&mut self, ui: &mut Ui) {
        self.table.tick();
        let Page::Table { list, .. } = &self.page else { return };
        let t = &*self.t;
        for (ix, row) in list.items() {
            if ix >= 2_000 || !(ix + self.table.tick).is_multiple_of(3) {
                continue;
            }
            let stock = &self.table.rows[ix];
            let cells = ui.children(row);
            for (k, text) in quote_texts(stock).iter().enumerate() {
                let cell = cells[3 + k];
                let Some(&label) = ui.children(cell).first() else { continue };
                ui.set_text(label, text);
                if k == 1 {
                    ui.set_text_color(label, change_color(t, stock.change));
                }
            }
        }
    }

    fn set_unread(&mut self, ui: &mut Ui, unread: usize) {
        self.unread = unread;
        ui.set_text(self.unread_text, &format!("{unread} unread"));
        match &self.page {
            Page::Components { badges, .. } => {
                for badge in badges {
                    let value = badge_value(badge.item, unread);
                    ui.set_text(badge.text, &badge_text(value));
                    let display = if value == 0 { taffy::Display::None } else { taffy::Display::Block };
                    ui.set_style(badge.node, |s| s.display = display);
                }
            }
            Page::List { list } => {
                let marked = unread % 20;
                let (accent, clear) = (self.t.accent, Color::TRANSPARENT);
                for (ix, node) in list.items() {
                    ui.set_bg(node, if ix < marked { accent } else { clear });
                }
            }
            _ => {}
        }
    }

    fn scroll_target(&self) -> Option<NodeId> {
        match (self.scroll, &self.page) {
            (Scroll::Sidebar, _) => Some(self.sidebar_scroll),
            (Scroll::Page, Page::Components { scroll, .. }) => Some(*scroll),
            (Scroll::Table, Page::Table { list, .. }) => Some(list.container()),
            (Scroll::List, Page::List { list }) => Some(list.container()),
            (Scroll::Watchlist, Page::Workspace) => self.workspace.list_container(),
            _ => None,
        }
    }

    /// Scrolls one frame's worth with a wheel event over the scrolled area,
    /// turning back at either end.
    fn step_scroll(&mut self, ui: &mut Ui) {
        let Some(target) = self.scroll_target() else { return };
        let (Some(offset), Some(max), Some(bounds)) = (ui.scroll_y(target), ui.max_scroll(target), ui.bounds(target))
        else {
            return;
        };
        let speed = SCROLL_SPEED * self.direction;
        if offset + speed >= max {
            self.direction = -1.;
        } else if offset + speed <= 0. {
            self.direction = 1.;
        }
        ui.dispatch(Event::Scroll { pos: bounds.center(), delta: point(0., speed) });
    }

    fn sample(&mut self, ui: &mut Ui) {
        let now = Sample::take(self.frames);
        if let Some(last) = &self.last_sample {
            let cost = Cost::between(last, &now);
            let [fps, cpu, main, p_cores, memory, frame, laid_out, encoded, patched] = self.status;
            ui.set_text(fps, &format!("{:.0}", cost.fps));
            ui.set_text(cpu, &format!("{:.0}%", cost.process_cpu_percent));
            ui.set_text(main, &format!("{:.0}%", cost.main_cpu_percent));
            if let Some(p) = cost.performance_core_percent {
                ui.set_text(p_cores, &format!("{p:.0}%"));
            }
            if let Some(m) = cost.memory_mib {
                ui.set_text(memory, &format!("{m:.0}"));
            }
            ui.set_text(frame, &format!("{:.2}", cost.main_cpu_per_frame_ms));
            let n = (cost.fps * SAMPLE_EVERY.as_secs_f64()).max(1.);
            let d = |i: usize| (self.frame_stats[i] - self.sampled_stats[i]) as f64 / n;
            ui.set_text(laid_out, &format!("{:.1}", d(0)));
            ui.set_text(encoded, &format!("{:.0}", d(1)));
            ui.set_text(patched, &format!("{:.1}", d(2)));
        }
        self.sampled_stats = self.frame_stats;
        self.last_sample = Some(now);
    }

    /// The work of one frame before layout: commands from clicks, timers,
    /// the spinner, the scroll and the lists.
    pub fn frame(&mut self, ui: &mut Ui) {
        if ui.frame_number() != self.seen_frame {
            self.seen_frame = ui.frame_number();
            self.frames += 1;
            let stats: FrameStats = ui.stats();
            self.frame_stats[0] += stats.nodes_laid_out as u64;
            self.frame_stats[1] += stats.instances_encoded as u64;
            self.frame_stats[2] += stats.patches as u64;
        }
        let commands = std::mem::take(&mut *self.commands.borrow_mut());
        for command in commands {
            match command {
                Command::Select(page) => self.select(ui, page),
                Command::Scroll(scroll) => self.set_scroll(ui, scroll),
                Command::ToggleRefresh => {
                    let on = !self.refreshing;
                    self.set_refreshing(ui, on);
                }
                Command::ToggleStream => {
                    let on = !self.workspace.streaming();
                    self.set_streaming(ui, on);
                }
            }
        }
        let now = Instant::now();
        if due(&mut self.next_unread, APP_STATE_EVERY, now) {
            self.set_unread(ui, self.unread + 1);
        }
        if self.refreshing && due(&mut self.next_refresh, REFRESH_EVERY, now) {
            self.refresh_rows(ui);
        }
        self.workspace.step(ui, now);
        if due(&mut self.next_sample, SAMPLE_EVERY, now) {
            self.sample(ui);
        }
        if let Some(spinner) = self.spinner {
            let phase = (self.started.elapsed().as_secs_f32() % SPINNER_PERIOD) / SPINNER_PERIOD;
            ui.set_opacity(spinner, 0.2 + 0.8 * phase);
        }
        if let Some(started) = self.demo {
            const ORDER: [Scroll; 4] = [Scroll::Sidebar, Scroll::Page, Scroll::Table, Scroll::List];
            let step = (started.elapsed().as_secs() / DEMO_STEP.as_secs()) as usize;
            self.set_scroll(ui, ORDER[step % ORDER.len()]);
        }
        self.step_scroll(ui);
        self.update_lists(ui);
        if self.scroll != Scroll::Off || self.spinning {
            ui.request_frame();
        }
        let mut wake = self.next_unread.min(self.next_sample);
        if self.refreshing {
            wake = wake.min(self.next_refresh);
        }
        if let Some(tick) = self.workspace.next_tick() {
            wake = wake.min(tick);
        }
        ui.wake_at(wake);
    }

    /// Runs the page's key by its name. Returns whether the page uses the key.
    pub fn key(&mut self, ui: &mut Ui, key: &str) -> bool {
        ui.request_frame();
        match key {
            "1" => self.set_scroll(ui, Scroll::Off),
            "2" => self.set_scroll(ui, Scroll::Sidebar),
            "3" => self.set_scroll(ui, Scroll::Page),
            "4" => self.set_scroll(ui, Scroll::Table),
            "5" => self.set_scroll(ui, Scroll::List),
            "6" => self.set_scroll(ui, Scroll::Watchlist),
            "q" => {
                let on = !self.workspace.streaming();
                self.set_streaming(ui, on);
            }
            "r" => {
                let on = !self.refreshing;
                self.set_refreshing(ui, on);
            }
            "down" => self.select(ui, (self.active + 1).min(page_count() - 1)),
            "up" => self.select(ui, self.active.saturating_sub(1)),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{BUTTON_PAGE, page_named, table_page, workspace_page};

    #[test]
    fn a_page_is_found_by_its_name_ignoring_case() {
        assert_eq!(page_named("button"), Some(BUTTON_PAGE));
        assert_eq!(page_named("BUTTON"), Some(BUTTON_PAGE));
        assert_eq!(page_named("datatable"), Some(table_page()));
        assert_eq!(page_named("Trading Workspace"), Some(workspace_page()));
        assert_eq!(page_named("allsum chat"), Some(0));
        assert_eq!(page_named("button recipes"), Some(BUTTON_PAGE + 48));
    }

    #[test]
    fn an_unknown_or_empty_name_finds_no_page() {
        assert_eq!(page_named("nosuchpage"), None);
        assert_eq!(page_named(""), None);
        assert_eq!(page_named("butto"), None);
    }
}
