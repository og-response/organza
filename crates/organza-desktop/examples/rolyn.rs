//! The look of Rolyn on a page of its kind: one large number in the light of the page, a line that goes on in dots, white
//! cards without a border, glossy tiles, and bars that say whether money lasts. The second page has the usual controls in
//! the same look, and its six colours, and the third one a window to work in: places, tabs, tools, a table and a chat.
//! `cargo run -p organza-desktop --example rolyn -- [dark] [controls|work] [lagoon|meadow|heather|saffron|graphite]`. With a
//! path that ends in `.png` it shows no window, and writes the page there, or with `large` more of it.

use organza::{
    Color, El, FONT_MEDIUM, FONT_SEMIBOLD, Icon, IconId, Menu, MenuItem, Ui, View, WindowOptions, div, icons, rgb, text,
};
use organza_widgets::{
    CalendarOptions, ChatMessage, Column, Confirm, Date, PaceOptions, RangeOptions, Rolyn, SearchOptions, SidebarItem,
    StripOptions, StripTab, TabAct, Theme, Tone, Tool,
};

const SIZE: (f64, f64) = (1000., 640.);

/// What can be spent a day before the next payday, and then from day to day until it.
const DAYS: [f32; 27] = [
    2350., 2210., 1900., 1874., 1880., 1890., 1882., 1900., 1905., 1860., 1852., 1856., 1862., 1858., 1870., 1874.,
    1880., 1890., 1888., 1900., 1906., 1912., 1908., 1915., 1926., 1932., 1940.,
];
const TODAY: usize = 12;

struct Kind {
    name: &'static str,
    sign: usize,
    color: Color,
    spent: f32,
    limit: f32,
    planned: f32,
}

const KINDS: [Kind; 4] = [
    Kind { name: "Shopping", sign: 0, color: rgb(0xe0468f), spent: 112., limit: 160., planned: 0. },
    Kind { name: "Food", sign: 1, color: rgb(0xf2a31b), spent: 299., limit: 520., planned: 60. },
    Kind { name: "Games", sign: 2, color: rgb(0x9a5be0), spent: 39., limit: 80., planned: 0. },
    Kind { name: "Transport", sign: 3, color: rgb(0x1f6ff2), spent: 74., limit: 60., planned: 0. },
];

const SIGNS: [&str; 12] = [
    // A bag, a fork with a knife, a pad for games, a tram.
    r#"<path d="M5 8h14l1 11.500a1.5 1.5 0 0 1-1.500 1.500h-13A1.500 1.500 0 0 1 4 19.500z"/><path LINE d="M8.500 9V7a3.500 3.500 0 0 1 7 0v2"/>"#,
    r#"<path LINE d="M6 3v5a2.500 2.500 0 0 0 5 0V3M8.500 3v18"/><path d="M15 21V3c3 1.200 4 4.500 4 8 0 1.800-.8 2.500-2 2.500V21z"/>"#,
    r#"<path fill-rule="evenodd" d="M7.500 6.500h9c3 0 4.700 3 5.300 7.500.4 3-2.800 4.600-4.700 2.200L15.700 14.500H8.300L6.900 16.200C5 18.600 1.800 17 2.200 14 2.800 9.500 4.500 6.500 7.500 6.500zM7.300 8.700v1.300H6v1.500h1.300v1.300h1.500v-1.300h1.300V10H8.800V8.700zM15 9.200v1.700h1.700V9.200zM17 11.100v1.700h1.700v-1.700z"/>"#,
    r#"<path fill-rule="evenodd" d="M8 4h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3zM7.500 7v4.500h9V7zM8 13.500v2h2v-2zM14 13.500v2h2v-2z"/><path LINE d="M8.500 18.500L7 21.500M15.500 18.500l1.500 3"/>"#,
    // A card, a note, a star, two arrows that go round.
    r#"<path fill-rule="evenodd" d="M4.500 5h15A2.500 2.500 0 0 1 22 7.500v9a2.500 2.500 0 0 1-2.500 2.500h-15A2.500 2.500 0 0 1 2 16.500v-9A2.500 2.500 0 0 1 4.500 5zM2 8.500v2.500h20V8.500zM5 14v2h4v-2z"/>"#,
    r#"<path fill-rule="evenodd" d="M3.500 6h17A1.500 1.500 0 0 1 22 7.500v9a1.500 1.500 0 0 1-1.500 1.500h-17A1.500 1.500 0 0 1 2 16.500v-9A1.500 1.500 0 0 1 3.500 6zM12 8.700a3.300 3.300 0 1 0 0 6.600 3.300 3.300 0 0 0 0-6.600zM4.500 11v2h2v-2zM17.500 11v2h2v-2z"/>"#,
    icons::STAR,
    r#"<path LINE d="M4 12V9.500A2.500 2.500 0 0 1 6.500 7H18M15 4l3 3-3 3M20 12v2.500a2.500 2.500 0 0 1-2.500 2.500H6M9 20l-3-3 3-3"/>"#,
    // Corners round a text, a microphone, a plus, a chevron.
    r#"<path LINE d="M4 8V5.500A1.500 1.500 0 0 1 5.500 4H8M16 4h2.500A1.500 1.500 0 0 1 20 5.500V8M20 16v2.500a1.500 1.500 0 0 1-1.500 1.500H16M8 20H5.500A1.500 1.500 0 0 1 4 18.500V16M8 9.500h8M8 12.500h8M8 15.500h4.500"/>"#,
    r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path LINE d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3"/>"#,
    icons::PLUS,
    icons::SEARCH,
];

#[derive(Clone)]
struct State {
    color: Rolyn,
    is_dark: bool,
    page: usize,
    open: Vec<&'static str>,
    tab: usize,
    place: usize,
}

impl State {
    fn theme(&self) -> Theme {
        if self.is_dark { self.color.dark() } else { self.color.light() }
    }
}

fn euros(v: f64) -> String {
    let cents = (v * 100.).round() as i64;
    let (whole, rest) = (cents / 100, cents % 100);
    if whole >= 1000 {
        format!("€{},{:03}.{rest:02}", whole / 1000, whole % 1000)
    } else {
        format!("€{whole}.{rest:02}")
    }
}

fn small(t: &Theme, words: impl Into<String>) -> El {
    text(words).text_size(13.).text_color(t.muted).whitespace_nowrap()
}

fn strong(words: impl Into<String>) -> El {
    text(words).font_weight(FONT_SEMIBOLD).tabular_numbers().whitespace_nowrap()
}

fn between(left: El, right: El) -> El {
    div().flex_row().items_center().justify_between().gap(12.).child(left).child(right)
}

/// A title over a card, with a link at its end.
fn part(t: &Theme, title: &str, link: &str, card: El) -> El {
    let link = text(link).text_color(t.focus).font_weight(FONT_SEMIBOLD);
    div().flex_col().gap(10.).child(between(strong(title), link).px(16.)).child(card)
}

fn hero(t: &Theme) -> El {
    let line =
        div().flex_row().gap(5.).child(strong("€116 a day")).child(text("·  15 days to payday").text_color(t.muted));
    div()
        .flex_col()
        .items_center()
        .gap(2.)
        .pt(20.)
        .child(text("Free to spend").text_color(t.muted).font_weight(FONT_MEDIUM))
        .child(t.rolling_number(1747.12, euros).text_size(56.).font_weight(700).letter_spacing(-1.6))
        .child(line)
}

fn accounts(t: &Theme, signs: &[IconId]) -> El {
    let accounts = [
        ("Main card", 1696.75, 4, rgb(0x3a3a40)),
        ("Cash", 186.25, 5, rgb(0x14a895)),
        ("Savings", 9250., 6, rgb(0xf09a1a)),
        ("Trip", 640.40, 3, rgb(0x5a5ad6)),
    ];
    let cards = accounts.map(|(name, sum, sign, color)| {
        t.card()
            .flex_1()
            .p(16.)
            .gap(0.)
            .child(div().pb(14.).flex_row().child(t.gloss_tile(signs[sign], color, 40.)))
            .child(small(t, name))
            .child(strong(euros(sum)).text_size(17.))
    });
    div().flex_row().gap(12.).children(cards)
}

fn budgets(t: &Theme, signs: &[IconId]) -> El {
    let rows = KINDS.map(|kind| {
        let (left, share) = (kind.limit - kind.spent, kind.spent / kind.limit);
        let is_over = left < 0.;
        let options = PaceOptions { pace: Some(0.55), planned: kind.planned / kind.limit, color: None };
        let sum = strong(euros(f64::from(left.abs()))).text_color(if is_over { t.danger } else { t.text });
        let sum =
            div().flex_row().items_center().gap(4.).child(sum).child(small(t, if is_over { "over" } else { "left" }));
        let words = if is_over { "Past its limit".into() } else { format!("€{:.0} a day", left / 15.) };
        let bar = div()
            .flex_1()
            .min_w_0()
            .flex_col()
            .child(between(text(kind.name), sum))
            .child(t.pace_bar(share, options).access_label(kind.name))
            .child(between(small(t, format!("€{:.0} of €{:.0}", kind.spent, kind.limit)), small(t, words)));
        div().flex_row().items_center().gap(14.).child(t.gloss_tile(signs[kind.sign], kind.color, 44.)).child(bar)
    });
    t.card().gap(16.).children(rows)
}

fn month(t: &Theme) -> El {
    let options = PaceOptions { pace: Some(0.55), planned: 0.14, color: None };
    let words = [
        text("Left").text_color(t.muted).font_weight(FONT_SEMIBOLD),
        strong("€420.65").text_size(32.).font_weight(700).letter_spacing(-0.8),
        small(t, "of €920.00"),
    ];
    let ring = t.pace_ring(499. / 920., options).size(200.).access_label("All budgets").children(words);
    t.card().items_center().child(ring)
}

fn payments(t: &Theme, signs: &[IconId]) -> El {
    let rows = [
        ("Internet", "Friday 1", 34.90, rgb(0x1f7bf2)),
        ("Music", "Sunday 3", 10.99, rgb(0x2fa84a)),
        ("Gym", "Friday 8", 29., rgb(0xe5584f)),
    ];
    let rows = rows.map(|(name, day, sum, color)| {
        div()
            .flex_row()
            .items_center()
            .gap(12.)
            .child(t.gloss_tile(signs[7], color, 36.))
            .child(div().flex_1().flex_col().child(text(name)).child(small(t, day)))
            .child(strong(euros(sum)))
    });
    t.card().gap(14.).children(rows)
}

fn floating(t: &Theme, signs: &[IconId]) -> El {
    let (fill, ink) = t.main_button.unwrap_or((t.accent, t.on_accent));
    let side = |sign: usize, name: &str| t.icon_button(signs[sign], name).size(48.).rounded_full();
    let middle = t
        .icon_button(signs[9], "Say it")
        .size(56.)
        .rounded_full()
        .bg(fill)
        .hover_bg(fill.opacity(0.85))
        .text_color(ink);
    let bar = t.floating_bar().child(side(8, "Scan")).child(middle).child(side(10, "Add"));
    div().absolute().left(0.).right(0.).bottom(20.).flex_row().justify_center().child(bar)
}

fn home(t: &Theme, signs: &[IconId]) -> El {
    let line = div()
        .flex_col()
        .child(t.forecast_line(DAYS.to_vec(), TODAY).access_label("Free to spend, until payday"))
        .child(between(small(t, "19 Dec").pl(24.), small(t, "Payday").pr(24.)));
    let left = div().flex_1().min_w_0().flex_col().gap(22.).child(accounts(t, signs)).child(part(
        t,
        "Budgets",
        "See all",
        budgets(t, signs),
    ));
    let right = div().w(320.).flex_shrink_0().flex_col().gap(22.).child(month(t)).child(part(
        t,
        "Payments",
        "See all",
        payments(t, signs),
    ));
    div()
        .flex_col()
        .child(hero(t))
        .child(line)
        .child(div().flex_row().gap(20.).px(24.).pt(18.).pb(110.).child(left).child(right))
}

fn controls(t: &Theme, signs: &[IconId], state: &State, view: &View<State>) -> El {
    let row = || div().flex_row().flex_wrap().items_center().gap(10.);
    let menu = || Menu::new("More").item(MenuItem::new("Copy", |_| {})).item(MenuItem::new("Move", |_| {}));
    let buttons = row()
        .child(t.primary_button("Save €24.90"))
        .child(t.button("Cancel"))
        .child(t.menu_button("This month", menu()))
        .child(t.danger_button("Delete"))
        .child(t.icon_button(signs[10], "Add").bg(t.pressed));
    let toggles = row()
        .child(t.toggle_button("Repeat", true, |_, _| {}))
        .child(t.toggle_button("Tip", false, |_, _| {}))
        .child(t.toggle_group(&["Food", "Fun", "Home"], vec![0, 2], |_, _| {}));
    let fields = div()
        .flex_row()
        .gap(10.)
        .child(t.text_field("").placeholder("Note").flex_1())
        .child(t.select(&["Main card", "Cash", "Savings"], 0, |_, _| {}).w(150.));
    let more = div()
        .flex_row()
        .gap(10.)
        .child(t.number_field(24.9, 0. ..=999., 0.1, |_, _| {}).w(130.))
        .child(t.date_picker(Date::new(2027, 1, 1), &CalendarOptions::default(), |_, _| {}).flex_1());
    let choices = div()
        .flex_row()
        .gap(36.)
        .child(div().flex_col().gap(10.).child(t.checkbox("Carry over", true, |_, _| {})).child(t.checkbox(
            "Count bills",
            false,
            |_, _| {},
        )))
        .child(t.radio_group(&["By month", "By payday"], 1, |_, _| {}))
        .child(div().flex_col().gap(10.).child(t.switch(true, |_, _| {})).child(t.switch(false, |_, _| {})));
    let signs_row =
        div().flex_row().gap(6.).child(t.badge("Paid", Tone::Success)).child(t.badge("Soon", Tone::Warning));
    let first = t
        .group_box("New expense")
        .gap(16.)
        .child(t.segmented(&["Expense", "Income", "Transfer"], 0, |_, _| {}))
        .child(fields)
        .child(more)
        .child(toggles)
        .child(choices)
        .child(t.slider(0.6, |_, _| {}).w_full())
        .child(
            t.range_slider((0.2, 0.7), &RangeOptions::default(), |v| format!("{:.0} %", v * 100.), |_, _| {}).w_full(),
        )
        .child(buttons);
    let tiles = KINDS.iter().enumerate().map(|(i, kind)| {
        let (tile, words) = if i == 1 {
            (t.gloss_tile(signs[kind.sign], kind.color, 56.), strong(kind.name))
        } else {
            (t.quiet_tile(signs[kind.sign], kind.color, 44.), small(t, kind.name))
        };
        div()
            .w(76.)
            .flex_col()
            .items_center()
            .gap(6.)
            .child(div().h(56.).flex().items_center().child(tile))
            .child(words.text_size(13.))
    });
    let choice = t.group_box("Category").child(div().flex_row().justify_between().children(tiles));
    let colors = Rolyn::ALL.map(|color| {
        let pick = view.on(move |s: &mut State| s.color = color);
        let is_now = color == state.color;
        let dot = div().size(26.).rounded_full().bg(if state.is_dark { color.dark() } else { color.light() }.accent);
        let ring = if is_now { t.text } else { Color::TRANSPARENT };
        div()
            .flex_col()
            .items_center()
            .gap(6.)
            .child(div().p(3.).rounded_full().border(2.).border_color(ring).child(dot))
            .child(if is_now { strong(color.name()).text_size(13.) } else { small(t, color.name()) })
            .on_click(pick)
    });
    let colors = t.group_box("Colour").child(div().flex_row().justify_between().children(colors));
    let calendar =
        t.card().items_center().child(t.calendar(Date::new(2027, 1, 1), &CalendarOptions::default(), |_, _| {}));
    let notes = div()
        .flex_col()
        .gap(12.)
        .child(t.callout(Tone::Note, "Payday is in 15 days", "Three payments come before it."))
        .child(signs_row);
    let left = div().flex_1().min_w_0().flex_col().gap(20.).child(first).child(choice);
    let right = div().w(400.).flex_shrink_0().flex_col().gap(20.).child(colors).child(calendar).child(notes);
    div().flex_row().gap(20.).px(24.).pt(24.).pb(30.).child(left).child(right)
}

const MONTHS: [&str; 5] = ["December", "November", "October", "September", "August"];

const PAID: [(&str, usize, &str, &str); 9] = [
    ("Lunch", 1, "Main card", "€12.40"),
    ("Tram ticket", 3, "Main card", "€2.80"),
    ("Green Market", 1, "Cash", "€23.15"),
    ("Corner Bakery", 1, "Cash", "€4.60"),
    ("Cinema", 2, "Main card", "€11.50"),
    ("Winter coat", 0, "Savings", "€89.00"),
    ("Night bus", 3, "Main card", "€3.10"),
    ("Board game", 2, "Main card", "€31.70"),
    ("Groceries", 1, "Main card", "€46.25"),
];

/// A window to work in. What lies on the page itself is in the colours of [`Theme::on_page`].
fn work(t: &Theme, signs: &[IconId], state: &State, view: &View<State>) -> El {
    let on_page = t.clone().on_page();
    let say = |name: &'static str| MenuItem::new(name, move |_| println!("{name}"));
    let places = KINDS.iter().map(|kind| SidebarItem::new(kind.name).icon(signs[kind.sign]));
    let places = places.chain([
        SidebarItem::new("Main card").icon(signs[4]).section("Accounts").badge("3"),
        SidebarItem::new("Cash").icon(signs[5]),
        SidebarItem::new("Savings").icon(signs[6]),
    ]);
    let places = on_page.sidebar(places, state.place, view.on_value(|s: &mut State, place| s.place = place));
    let tabs = on_page.tab_strip(
        state.open.iter().map(|name| StripTab::new(*name)),
        state.tab,
        &StripOptions::default(),
        view.on_value(|s: &mut State, act| match act {
            TabAct::Add => {
                s.open.push(MONTHS[s.open.len() % MONTHS.len()]);
                s.tab = s.open.len() - 1;
            }
            TabAct::Close(_) if s.open.len() == 1 => {}
            act => act.apply(&mut s.open, &mut s.tab),
        }),
    );
    let sort = Menu::new("Sort by").item(say("Name").checked_when(|_| true)).item(say("Price")).separator();
    let sort = sort.item(say("Newest first"));
    let tools = [
        Tool::new(say("Scan")).icon(signs[8]),
        Tool::new(say("Speak")).icon(signs[9]),
        Tool::new(say("Repeat")).icon(signs[7]),
        Tool::new(MenuItem::submenu(sort)),
    ];
    let add = {
        let t = t.clone();
        t.primary_button("New expense").on_click(move |ui, _| {
            let ask = Confirm::new("Save the expense?", "Save", |_| println!("Saved"));
            t.open_confirm(ui, ask.words("€24.90 leave the main card today."));
        })
    };
    let search = SearchOptions { placeholder: "Search".into(), ..Default::default() };
    let bar = div()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(on_page.tool_row(tools, "More"))
        .child(on_page.search_field("", &search, |_, _| {}))
        .child(add);
    let icons: Vec<IconId> = PAID.iter().map(|paid| signs[KINDS[paid.1].sign]).collect();
    let columns = [Column::new("Name", 150.), Column::new("Account", 110.), Column::new("Price", 80.).right()];
    let table = t.table(columns, PAID.len(), |row, column| {
        let (name, _, account, price) = PAID[row];
        [name, account, price][column].to_string()
    });
    let table = table.icon(0, move |row| icons.get(row).copied());
    let chat = t.chat([
        ChatMessage::own("coffee with Anna, 12").time("9:38"),
        ChatMessage::by("Olyn", "Saved as an expense from the main card.").time("9:38"),
        ChatMessage::own("How is this month?").time("9:40"),
        ChatMessage::by("Olyn", "€420 are left for 15 days. That is €28 a day, as you planned.").time("9:41"),
    ]);
    let ask = on_page.text_field("").placeholder("Message Olyn").w_full();
    let chat = div().w(280.).flex_shrink_0().flex_col().min_h_0().child(chat.el().flex_1().min_h_0()).child(ask);
    let parts = div().flex_row().flex_1().min_h_0().gap(14.).child(table.el().flex_1()).child(chat);
    let main = div().flex_1().min_w_0().flex_col().gap(12.).child(tabs).child(bar).child(parts);
    div().flex_row().flex_1().min_h_0().gap(6.).px(14.).pt(14.).pb(20.).child(places.w(170.)).child(main)
}

fn page(signs: &[IconId], state: &State, view: &View<State>) -> El {
    let t = &state.theme();
    let menu = Menu::new("Space").item(MenuItem::new("Personal", |_| {})).item(MenuItem::new("Family", |_| {}));
    let dark = div()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(text("Dark").text_color(t.muted))
        .child(t.switch(state.is_dark, view.on_value(|s: &mut State, on| s.is_dark = on)).access_label("Dark"));
    let side = || div().flex_1().flex_row();
    let header = div()
        .flex_row()
        .items_center()
        .px(24.)
        .pt(18.)
        .child(side().child(t.menu_button("Personal", menu).bg(t.surface).shadows(organza::Shadows::default())))
        .child(t.clone().on_page().segmented(
            &["Home", "Controls", "Work"],
            state.page,
            view.on_value(|s: &mut State, page| s.page = page),
        ))
        .child(side().justify_end().child(dark));
    let content = match state.page {
        0 => div().relative().flex_col().child(header).child(home(t, signs)),
        1 => div().relative().flex_col().child(header).child(controls(t, signs, state, view)),
        _ => div().relative().flex_1().min_h_0().flex_col().child(header).child(work(t, signs, state, view)),
    };
    let content = if state.page < 2 { t.scroll_area(content).flex_1().min_h_0() } else { content };
    div()
        .relative()
        .size_full()
        .flex_col()
        .bg(t.background)
        .text_color(t.text)
        .text_size(t.text_size)
        .child(t.ambient_light(t.accent))
        .child(content.key(state.page))
        .children((state.page == 0).then(|| floating(t, signs)))
}

fn build(ui: &mut Ui, state: State) {
    let line = r#"fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#;
    let signs = SIGNS.map(|shape| {
        let svg = match shape.starts_with("<svg") {
            true => shape.to_string(),
            false => format!(r#"<svg viewBox="0 0 24 24">{}</svg>"#, shape.replace("LINE", line)),
        };
        ui.add_icon(Icon::from_svg(&svg).expect("a valid icon"))
    });
    let view = View::new(state, move |state, view| page(&signs, state, view));
    ui.append(ui.root(), view.el());
}

fn main() -> std::io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let has = |word: &str| words.iter().any(|w| w == word);
    let color = Rolyn::ALL.into_iter().find(|color| has(&color.name().to_lowercase())).unwrap_or_default();
    let page = if has("work") { 2 } else { usize::from(has("controls")) };
    let state = State { color, is_dark: has("dark"), page, open: MONTHS[..3].to_vec(), tab: 0, place: 1 };
    let options = WindowOptions {
        title: "Rolyn".into(),
        width: SIZE.0,
        height: SIZE.1,
        clear: state.theme().background,
        ..Default::default()
    };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = words.iter().find(|word| word.ends_with(".png")) {
        let (width, height) = if has("large") { (1180., 990.) } else { SIZE };
        let options = WindowOptions { width, height, ..options };
        let mut app = organza_desktop::Headless::new(&options, 2., |ui| {
            build(ui, state);
            Box::new(())
        })?;
        (0..30).for_each(|_| app.frame());
        return app.save(std::path::Path::new(path));
    }
    organza_desktop::run(options, move |ui| {
        build(ui, state);
        Box::new(())
    })
}
