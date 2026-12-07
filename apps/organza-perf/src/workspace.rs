//! The trading workspace `gpui_perf` streams quotes into, rebuilt with Organza:
//! a toolbar, an icon sidebar, a dock of six tab groups (a 200-symbol
//! watchlist, the quote, a candlestick chart, the order book, time and sales,
//! trade statistics) and a status bar of indices. The same data, formulas,
//! texts, sizes and colours, and the same stream: every tick moves
//! `quotes_per_tick` symbols, the watchlist rows in view follow them, and the
//! five panels follow the selected symbol.
//!
//! The model outlives the page; the view is built when the page is shown and
//! patched on each tick: texts with `set_text`, bars with `set_style`,
//! canvases with `repaint`.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::taffy::prelude::{Dimension, LengthPercentageAuto};
use organza::{
    Canvas, Color, El, Event, FONT_MEDIUM, FONT_SEMIBOLD, NodeId, Point, Rect, Slot, Ui, VirtualList, canvas, div,
    point, taffy, text,
};

use crate::theme::Theme;

pub const QUOTES_PER_TICK: usize = 16;
const SYMBOLS: usize = 200;
const ROW: f32 = 32.;
/// The rows of the watchlist's first screen, which some quotes of every tick
/// go to so that rows in view change every tick.
const FIRST_SCREEN: usize = 40;
const SPARK_POINTS: usize = 40;
const TRADES: usize = 80;
const BOOK_LEVELS: usize = 10;
const CANDLES: usize = 120;
const QUOTES_PER_CANDLE: usize = 40;
/// The symbol the quote, chart, book, trades and statistics panels show.
const SELECTED: usize = 7;
const STREAM_EVERY: Duration = Duration::from_millis(16);
const AVERAGES: [usize; 3] = [5, 10, 20];
const PRICE_AXIS: f32 = 64.;
const TIME_AXIS: f32 = 18.;

const NAME_WORDS: [&str; 16] = [
    "Pacific",
    "Golden",
    "Northern",
    "Silver",
    "Eastern",
    "United",
    "Harbor",
    "Summit",
    "Crystal",
    "Pioneer",
    "Atlas",
    "Meridian",
    "Evergreen",
    "Horizon",
    "Sterling",
    "Orion",
];
const NAME_KINDS: [&str; 10] = [
    "Technology",
    "Energy",
    "Holdings",
    "Motors",
    "Semiconductor",
    "Pharmaceuticals",
    "Bank",
    "Networks",
    "Materials",
    "Logistics",
];
const MARKETS: [&str; 7] = ["US", "HK", "US", "SH", "US", "HK", "SG"];

/// Title, width and whether the values are numbers, which align right and
/// can be sorted by.
const COLUMNS: [(&str, f32, bool); 15] = [
    ("Symbol", 92., false),
    ("Name", 200., false),
    ("Price", 84., true),
    ("% Chg", 76., true),
    ("Chg", 76., true),
    ("Volume", 128., true),
    ("Turnover", 84., true),
    ("Turnover %", 88., true),
    ("Vol Ratio", 76., true),
    ("High", 84., true),
    ("Low", 84., true),
    ("Pre-Mkt", 84., true),
    ("Pre-Mkt %", 84., true),
    ("52wk Range", 108., false),
    ("Trend", 100., false),
];
const SORTED_BY: usize = 3;

const STAT_LABELS: [&str; 24] = [
    "Open",
    "Prev. Close",
    "High",
    "Low",
    "Volume",
    "Turnover",
    "52wk High",
    "52wk Low",
    "Mkt Cap",
    "Float Cap",
    "Shares",
    "Float Shares",
    "P/E (TTM)",
    "P/E (Static)",
    "P/B",
    "Dividend (TTM)",
    "Div. Yield",
    "Turnover %",
    "Vol Ratio",
    "Amplitude",
    "Avg Price",
    "Bid/Ask",
    "Lot Size",
    "Min Tick",
];
const BUCKETS: [&str; 6] = ["Large buy", "Medium buy", "Small buy", "Small sell", "Medium sell", "Large sell"];
const INDICES: [&str; 6] = ["HSI", "HSCEI", "HSTECH", "SSE", "SPX", "IXIC"];

/// Grow factor, whether in the last column, whether last in its column.
const PANELS: [(f32, bool, bool); 6] = [
    (1., false, true),
    (1., false, false),
    (1.2, false, true),
    (1., true, false),
    (1.6, true, false),
    (0.7, true, true),
];

#[derive(Clone, Copy)]
struct Quote {
    last: f64,
    prev_close: f64,
    open: f64,
    high: f64,
    low: f64,
    volume: u64,
    turnover: f64,
    pre_market: f64,
    high_52: f64,
    low_52: f64,
    float_shares: f64,
    average_volume: f64,
}

#[derive(Clone, Copy)]
struct QuoteEvent {
    symbol: usize,
    last: f64,
    volume: u64,
}

struct Store {
    quotes: Vec<Quote>,
    sparks: Vec<[f32; SPARK_POINTS]>,
    names: Vec<String>,
    codes: Vec<String>,
}

impl Store {
    fn new() -> Store {
        let quotes: Vec<Quote> = (0..SYMBOLS)
            .map(|ix| {
                let base = 5. + (ix * 37 % 1_400) as f64 + (ix % 7) as f64 * 0.13;
                let prev_close = base * (1. + ((ix % 11) as f64 - 5.) / 300.);
                let volume = 1_000_000 + (ix as u64 * 7_919_113) % 90_000_000;
                Quote {
                    last: base,
                    prev_close,
                    open: prev_close * 1.002,
                    high: base * 1.02,
                    low: base * 0.98,
                    volume,
                    turnover: volume as f64 * base,
                    pre_market: prev_close * (1. + ((ix % 9) as f64 - 4.) / 400.),
                    high_52: base * 1.6,
                    low_52: base * 0.55,
                    float_shares: 2e8 + (ix as f64 * 3.7e7) % 9e9,
                    average_volume: volume as f64 * (0.6 + (ix % 5) as f64 * 0.2),
                }
            })
            .collect();
        let letter = |n: usize| char::from(b'A' + (n % 26) as u8);
        Store {
            sparks: quotes
                .iter()
                .enumerate()
                .map(|(ix, q)| {
                    std::array::from_fn(|p| {
                        let wave = ((p * 7 + ix * 3) % 17) as f64 - 8.;
                        (q.prev_close * (1. + wave / 400.)) as f32
                    })
                })
                .collect(),
            quotes,
            names: (0..SYMBOLS)
                .map(|ix| format!("{} {}", NAME_WORDS[ix % NAME_WORDS.len()], NAME_KINDS[ix * 7 % NAME_KINDS.len()]))
                .collect(),
            codes: (0..SYMBOLS)
                .map(|ix| match MARKETS[ix % MARKETS.len()] {
                    "HK" => format!("{:05}", ix * 97 % 9_999),
                    "SH" => format!("6{:05}", ix * 131 % 99_999),
                    _ => {
                        let mut code: String =
                            [letter(ix * 7 + 3), letter(ix * 11 + 5), letter(ix / 26 + ix * 3)].into_iter().collect();
                        if !ix.is_multiple_of(3) {
                            code.push(letter(ix * 5));
                        }
                        code
                    }
                })
                .collect(),
        }
    }

    fn tick(&mut self, symbol: usize, tick: usize) -> QuoteEvent {
        let q = &mut self.quotes[symbol];
        let step = ((tick * 31 + symbol * 17) % 21) as f64 - 10.;
        q.last = (q.last * (1. + step / 2_000.)).max(0.01);
        q.high = q.high.max(q.last);
        q.low = q.low.min(q.last);
        let traded = 100 + (tick as u64 % 9) * 100;
        q.volume += traded;
        q.turnover += traded as f64 * q.last;
        self.sparks[symbol][SPARK_POINTS - 1] = q.last as f32;
        QuoteEvent { symbol, last: q.last, volume: q.volume }
    }
}

fn quote_symbol(tick: usize, i: usize) -> usize {
    match i {
        0 if tick.is_multiple_of(2) => SELECTED,
        1..=4 => (tick * 5 + i * 11) % FIRST_SCREEN,
        _ => (tick * 7 + i * 13) % SYMBOLS,
    }
}

#[derive(Clone, Copy)]
struct Candle {
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

struct Chart {
    candles: Vec<Candle>,
    quotes: usize,
}

impl Chart {
    fn new(prev_close: f64) -> Chart {
        let mut close = prev_close;
        let candles = (0..CANDLES)
            .map(|ix| {
                let open = close;
                close = open * (1. + ((ix * 7 % 13) as f64 - 6.) / 300.);
                let reach = ((ix * 5 % 7) as f64 + 1.) / 800.;
                Candle {
                    open,
                    high: open.max(close) * (1. + reach),
                    low: open.min(close) * (1. - reach),
                    close,
                    volume: 2e6 + ((ix * 7_919) % 5_000) as f64 * 1e3,
                }
            })
            .collect();
        Chart { candles, quotes: 0 }
    }

    fn push(&mut self, e: QuoteEvent) {
        self.quotes += 1;
        if self.quotes.is_multiple_of(QUOTES_PER_CANDLE) {
            let close = self.last().close;
            self.candles.remove(0);
            self.candles.push(Candle { open: close, high: close, low: close, close, volume: 0. });
        }
        let candle = self.candles.last_mut().expect("candles");
        candle.close = e.last;
        candle.high = candle.high.max(e.last);
        candle.low = candle.low.min(e.last);
        candle.volume += (e.volume % 1_000) as f64 * 100.;
    }

    fn last(&self) -> Candle {
        *self.candles.last().expect("candles")
    }

    /// Lowest low, highest high, largest volume.
    fn bounds(&self) -> (f64, f64, f64) {
        self.candles.iter().fold((f64::MAX, f64::MIN, 1.), |(low, high, volume), c| {
            (low.min(c.low), high.max(c.high), volume.max(c.volume))
        })
    }

    fn averages(&self, period: usize) -> impl Iterator<Item = f64> + '_ {
        self.candles.windows(period).map(move |w| w.iter().map(|c| c.close).sum::<f64>() / period as f64)
    }

    /// The last candle's change, and where its close sits on the price axis
    /// as a fraction of the plot's height.
    fn last_mark(&self) -> (f64, f32) {
        let (low, high, _) = self.bounds();
        let span = (high - low).max(0.0001);
        let last = self.last();
        (last.close - last.open, ((high - last.close) / span) as f32 * 0.75)
    }
}

struct Book {
    mid: f64,
    updates: usize,
}

impl Book {
    fn size(&self, level: usize, bid: bool) -> f64 {
        let salt = if bid { 13 } else { 7 };
        (((level * 37 + self.updates * salt + 11) % 900) + 20) as f64 * 100.
    }

    /// The bids' share of the depth, and the largest level.
    fn ratio_and_largest(&self) -> (f32, f64) {
        let depth = |bid: bool| -> f64 { (0..BOOK_LEVELS).map(|ix| self.size(ix, bid)).sum() };
        let (bids, asks) = (depth(true), depth(false));
        let largest = (0..BOOK_LEVELS).flat_map(|ix| [self.size(ix, true), self.size(ix, false)]).fold(1., f64::max);
        ((bids / (bids + asks)) as f32, largest)
    }
}

#[derive(Clone, Copy)]
struct Trade {
    time: u32,
    price: f64,
    size: u64,
    buy: bool,
}

fn change_color(t: &Theme, change: f64) -> Color {
    if change >= 0. { t.success } else { t.danger }
}

/// `value` to `decimals` places, its thousands grouped: `1,053.980`.
fn grouped(value: f64, decimals: usize) -> String {
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::with_capacity(text.len() + whole.len() / 3 + 1);
    if value < 0. && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (ix, digit) in whole.chars().enumerate() {
        if ix > 0 && (whole.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

fn price(value: f64) -> String {
    grouped(value, 3)
}

fn signed(value: f64) -> String {
    let text = grouped(value, 3);
    if text.starts_with('-') { text } else { format!("+{text}") }
}

fn percent(value: f64) -> String {
    format!("{value:+.2}%")
}

fn amount(value: f64) -> String {
    if value >= 1e9 {
        format!("{:.2}B", value / 1e9)
    } else if value >= 1e6 {
        format!("{:.2}M", value / 1e6)
    } else if value >= 1e3 {
        format!("{:.2}K", value / 1e3)
    } else {
        format!("{value:.0}")
    }
}

/// The watchlist row's eleven numbers, from Price to Pre-Mkt %.
fn row_numbers(t: &Theme, q: &Quote) -> [(String, Option<Color>); 11] {
    let change = q.last - q.prev_close;
    let color = change_color(t, change);
    let pre_change = q.pre_market - q.prev_close;
    let pre_color = change_color(t, pre_change);
    let volume = q.volume as f64;
    [
        (price(q.last), Some(color)),
        (percent(change / q.prev_close * 100.), Some(color)),
        (signed(change), Some(color)),
        (format!("{} shares", amount(volume)), None),
        (amount(q.turnover), None),
        (format!("{:.2}%", volume / q.float_shares * 100.), None),
        (format!("{:.2}", volume / q.average_volume), None),
        (price(q.high), None),
        (price(q.low), None),
        (price(q.pre_market), Some(pre_color)),
        (percent(pre_change / q.prev_close * 100.), Some(pre_color)),
    ]
}

fn range_52(q: &Quote) -> f32 {
    ((q.last - q.low_52) / (q.high_52 - q.low_52)).clamp(0., 1.) as f32
}

/// The quote panel's changing texts: price, change and percent, the
/// pre-market price and percent, then the 24 statistics.
fn detail_texts(q: &Quote) -> Vec<String> {
    let change = q.last - q.prev_close;
    let pre_change = q.pre_market - q.prev_close;
    let volume = q.volume as f64;
    let shares = q.float_shares * 1.08;
    vec![
        price(q.last),
        signed(change),
        percent(change / q.prev_close * 100.),
        price(q.pre_market),
        percent(pre_change / q.prev_close * 100.),
        price(q.open),
        price(q.prev_close),
        price(q.high),
        price(q.low),
        format!("{} shares", amount(volume)),
        amount(q.turnover),
        price(q.high_52),
        price(q.low_52),
        amount(shares * q.last),
        amount(q.float_shares * q.last),
        amount(shares),
        amount(q.float_shares),
        format!("{:.2}", q.last / 8.83),
        format!("{:.2}", q.last / 7.91),
        format!("{:.2}", q.last / 21.4),
        "1.060".into(),
        format!("{:.2}%", 1.06 / q.last * 100.),
        format!("{:.2}%", volume / q.float_shares * 100.),
        format!("{:.2}", volume / q.average_volume),
        format!("{:.2}%", (q.high - q.low) / q.prev_close * 100.),
        price(q.turnover / volume),
        format!("{:.2}%", 50. + change * 3.),
        "100".into(),
        "0.010".into(),
    ]
}

/// The chart's texts: three averages, the last candle, five axis prices and
/// the boxed last price.
fn chart_texts(chart: &Chart) -> Vec<String> {
    let (low, high, _) = chart.bounds();
    let span = (high - low).max(0.0001);
    let last = chart.last();
    let mut texts: Vec<String> =
        AVERAGES.iter().map(|&p| format!("MA{p} {}", price(chart.averages(p).last().unwrap_or_default()))).collect();
    texts.push(format!("O {} H {} L {} C {}", price(last.open), price(last.high), price(last.low), price(last.close)));
    texts.extend((0..=4).map(|line| price(high - span * (line as f64 / 4.))));
    texts.push(price(last.close));
    texts
}

/// The book's texts: the two shares, then each level's price, size and
/// order count, bids first.
fn book_texts(book: &Book) -> Vec<String> {
    let (ratio, _) = book.ratio_and_largest();
    let mut texts = vec![format!("Bid {:.2}%", ratio * 100.), format!("{:.2}% Ask", (1. - ratio) * 100.)];
    for bid in [true, false] {
        for ix in 0..BOOK_LEVELS {
            let offset = (ix + 1) as f64 * 0.01;
            texts.push(price(if bid { book.mid - offset } else { book.mid + offset }));
            texts.push(amount(book.size(ix, bid)));
            texts.push(format!("({})", (ix * 7 + book.updates) % 30 + 1));
        }
    }
    texts
}

/// The book's bar widths: the bids' share, then each level's depth.
fn book_bars(book: &Book) -> Vec<f32> {
    let (ratio, largest) = book.ratio_and_largest();
    let mut bars = vec![ratio];
    for bid in [true, false] {
        bars.extend((0..BOOK_LEVELS).map(|ix| (book.size(ix, bid) / largest) as f32));
    }
    bars
}

fn trade_texts(trade: &Trade) -> [String; 3] {
    let t = trade.time;
    [format!("{:02}:{:02}:{:02}", t / 3_600, t / 60 % 60, t % 60), price(trade.price), grouped(trade.size as f64, 0)]
}

fn trade_color(t: &Theme, trade: &Trade) -> Color {
    change_color(t, if trade.buy { 1. } else { -1. })
}

fn inflow(buckets: &[f64; 6]) -> f64 {
    buckets[..3].iter().sum::<f64>() - buckets[3..].iter().sum::<f64>()
}

/// Each bucket's amount and share, then the net inflow.
fn stats_texts(buckets: &[f64; 6]) -> Vec<String> {
    let total: f64 = buckets.iter().sum();
    let mut texts: Vec<String> =
        buckets.iter().flat_map(|v| [amount(*v), format!("{:.2}%", v / total * 100.)]).collect();
    texts.push(amount(inflow(buckets).abs()));
    texts
}

fn bucket_colors(t: &Theme) -> [Color; 6] {
    [t.success, t.success.opacity(0.7), t.success.opacity(0.4), t.danger.opacity(0.4), t.danger.opacity(0.7), t.danger]
}

fn index_change(ix: usize) -> f64 {
    (if ix.is_multiple_of(2) { -1. } else { 1. }) * (ix as f64 + 1.) * 12.3
}

/// Each index's value, change and percent, then the clock.
fn status_texts(tick: usize) -> Vec<String> {
    let mut texts: Vec<String> = (0..INDICES.len())
        .flat_map(|ix| {
            let value = 20_000. + (ix * 1_234 + tick * 7) as f64 * 0.37;
            let change = index_change(ix);
            [price(value), signed(change), percent(change / value * 100.)]
        })
        .collect();
    texts.push(format!("10:{:02}:{:02} EST", tick / 60 % 60, tick % 60));
    texts
}

/// Collects the nodes an update writes, in the order the page builds them,
/// which is the order the `*_texts` functions return their values in.
#[derive(Default)]
struct Marks(Vec<Slot>);

impl Marks {
    fn mark(&mut self, el: El) -> El {
        let slot = Slot::default();
        self.0.push(slot.clone());
        el.slot(&slot)
    }

    fn text(&mut self, s: String) -> El {
        self.mark(text(s))
    }

    fn ids(&self) -> Vec<NodeId> {
        self.0.iter().map(|s| s.get().expect("mounted")).collect()
    }
}

fn set_texts(ui: &mut Ui, nodes: &[NodeId], texts: impl IntoIterator<Item = String>) {
    for (&node, text) in nodes.iter().zip(texts) {
        ui.set_text(node, &text);
    }
}

fn margin(top: f32, right: f32, bottom: f32, left: f32) -> impl FnOnce(&mut taffy::Style) {
    move |s| {
        s.margin = taffy::Rect {
            left: LengthPercentageAuto::length(left),
            right: LengthPercentageAuto::length(right),
            top: LengthPercentageAuto::length(top),
            bottom: LengthPercentageAuto::length(bottom),
        }
    }
}

fn top_percent(f: f32) -> impl FnOnce(&mut taffy::Style) {
    move |s| s.inset.top = LengthPercentageAuto::percent(f)
}

fn left_percent(f: f32) -> impl FnOnce(&mut taffy::Style) {
    move |s| s.inset.left = LengthPercentageAuto::percent(f)
}

/// A square of `side` rems: a letter on a fill, where the application draws
/// an icon or a logo.
fn letter_icon(t: &Theme, letter: &'static str, side: f32, fill: Color, color: Color) -> El {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(side * 16.)
        .rounded(t.radius_sm)
        .bg(fill)
        .text_color(color)
        .text_size(side * 0.6 * 16.)
        .font_weight(FONT_SEMIBOLD)
        .child(letter)
}

fn chip(t: &Theme, label: &'static str, selected: bool) -> El {
    let chip = div().flex_shrink_0().px(8.).rounded(t.radius_sm);
    if selected {
        chip.bg(t.secondary).text_color(t.foreground).font_weight(FONT_MEDIUM)
    } else {
        chip.text_color(t.muted_foreground)
    }
    .child(label)
}

fn cell(column: usize) -> El {
    let (_, width, numeric) = COLUMNS[column];
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .w(width)
        .px(8.)
        .overflow_hidden()
        .whitespace_nowrap()
        .when(numeric, |c| c.justify_end())
}

/// The toolbar's labels do not wrap: GPUI lays a text out on one line when
/// it is asked for its smallest width, so they overflow rather than wrap.
fn toolbar(t: &Theme) -> El {
    const TABS: [&str; 7] = ["Watchlist", "Markets", "Portfolio", "Trade", "Screener", "News", "Community"];
    let search = div()
        .relative()
        .flex()
        .items_center()
        .h(28.)
        .px(8.)
        .rounded(t.radius)
        .border(1.)
        .border_color(t.foreground)
        .text_color(t.muted_foreground)
        .child("Search symbols");
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(16.)
        .h(40.)
        .px(12.)
        .border_b(1.)
        .border_color(t.border)
        .whitespace_nowrap()
        .child(
            div()
                .flex()
                .items_center()
                .gap(4.)
                .child(letter_icon(t, "T", 1.5, t.primary, t.primary_foreground).style(margin(0., 8., 0., 0.)))
                .children(TABS.iter().enumerate().map(|(ix, &title)| chip(t, title, ix == 0).py(4.).rounded(t.radius))),
        )
        .child(div().w(288.).child(search))
        .child(
            div()
                .flex()
                .items_center()
                .gap(12.)
                .text_xs()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(4.)
                        .child(div().size(8.).rounded_full().bg(t.success))
                        .child("US Market Open"),
                )
                .child(letter_icon(t, "!", 1.25, t.secondary, t.muted_foreground))
                .child(letter_icon(t, "*", 1.25, t.secondary, t.muted_foreground))
                .child(div().text_color(t.muted_foreground).child("Account A/C(1637)"))
                .child(
                    div()
                        .size(24.)
                        .rounded_full()
                        .bg(t.series[1])
                        .text_color(t.avatar_foreground)
                        .font_weight(FONT_MEDIUM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child("J"),
                ),
        )
}

fn icon_sidebar(t: &Theme) -> El {
    const ICONS: [&str; 10] = ["W", "M", "P", "T", "S", "N", "C", "A", "L", "O"];
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(4.)
        .w(48.)
        .py(8.)
        .border_r(1.)
        .border_color(t.border)
        .bg(t.sidebar)
        .children(ICONS.iter().enumerate().map(|(ix, &letter)| {
            let color = if ix == 0 { t.foreground } else { t.muted_foreground };
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(36.)
                .rounded(t.radius)
                .when(ix == 0, |e| e.bg(t.sidebar_accent))
                .child(letter_icon(t, letter, 1.125, Color::TRANSPARENT, color))
        }))
        .child(div().flex_1())
        .child(letter_icon(t, "?", 1.125, Color::TRANSPARENT, t.muted_foreground))
}

/// A tab bar over `content`. The content and the status bar get layers where
/// `gpui_perf` draws cached views, so a quote re-encodes only the panels it
/// changes.
fn tab_group(t: &Theme, tabs: &[&'static str], content: El) -> El {
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(t.background)
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .h(32.)
                .bg(t.muted)
                .border_b(1.)
                .border_color(t.border)
                .children(tabs.iter().enumerate().map(|(ix, title)| {
                    let tab = div().flex().items_center().h_full().px(12.);
                    if ix == 0 {
                        tab.font_weight(FONT_MEDIUM).bg(t.background)
                    } else {
                        tab.text_color(t.muted_foreground).hover_bg(t.secondary_hover)
                    }
                    .child(*title)
                })),
        )
        .child(div().relative().flex_1().min_h_0().child(content.absolute().size_full().layer()))
}

fn dock(t: &Theme, groups: [El; 6]) -> El {
    let mut ix = 0;
    let [p0, p1, p2, p3, p4, p5] = groups.map(|group| {
        let (grow, last_column, last_in_column) = PANELS[ix];
        ix += 1;
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .style(move |s| s.flex_grow = grow)
            .when(!last_column, |p| p.border_r(1.))
            .when(!last_in_column, |p| p.border_b(1.))
            .border_color(t.border)
            .child(group)
    });
    let column = |width: Option<f32>| {
        let c = div().flex().flex_col().h_full();
        match width {
            Some(w) => c.w(w).flex_shrink_0(),
            None => c.flex_1().min_w_0(),
        }
    };
    div()
        .size_full()
        .flex()
        .flex_row()
        .child(column(None).child(p0))
        .child(column(Some(460.)).child(p1).child(p2))
        .child(column(Some(380.)).child(p3).child(p4).child(p5))
}

fn sort_arrows(t: &Theme, sorted: Option<bool>) -> El {
    let (idle, active) = (t.border, t.foreground);
    canvas(move |c| {
        let y = c.size.h / 2.;
        for (up, dy) in [(true, -1.), (false, 1.)] {
            let base = y + dy;
            let tip = if up { base - 4. } else { base + 4. };
            let color = if sorted == Some(up) { active } else { idle };
            c.triangle(point(0., base), point(6., base), point(3., tip), color);
        }
    })
    .flex_shrink_0()
    .w(6.)
    .h(12.)
    .style(margin(0., 0., 0., 4.))
}

fn watchlist(t: &Theme, rows_area: &Slot, rows: &Slot) -> El {
    const GROUPS: [&str; 7] = ["All 200", "US Stocks", "HK Stocks", "China A", "Singapore", "Holdings", "ETFs"];
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(4.)
                .h(32.)
                .px(4.)
                .text_xs()
                .children(GROUPS.iter().enumerate().map(|(ix, &group)| chip(t, group, ix == 0).py(2.)))
                .child(div().flex_1())
                .child(div().pr(8.).text_color(t.muted_foreground).child("Sorted by % Chg")),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .h(32.)
                .px(4.)
                .bg(t.muted)
                .border_y(1.)
                .border_color(t.border)
                .text_xs()
                .text_color(t.muted_foreground)
                .font_weight(FONT_MEDIUM)
                .children(COLUMNS.iter().enumerate().map(|(column, &(title, _, sortable))| {
                    cell(column)
                        .child(title)
                        .when(sortable, |c| c.child(sort_arrows(t, (column == SORTED_BY).then_some(false))))
                })),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .slot(rows_area)
                .child(div().flex_1().min_h_0().overflow_y_scroll().slot(rows)),
        )
}

fn sparkline(t: &Theme, store: &Rc<RefCell<Store>>, ix: usize) -> El {
    let (up, down) = (t.success, t.danger);
    let store = store.clone();
    canvas(move |c| {
        let s = store.borrow();
        let q = &s.quotes[ix];
        let color = if q.last - q.prev_close >= 0. { up } else { down };
        let baseline = q.prev_close as f32;
        let values = &s.sparks[ix];
        let (low, high) = values.iter().fold((baseline, baseline), |(l, h), &v| (l.min(v), h.max(v)));
        let span = (high - low).max(0.0001);
        let step = c.size.w / (SPARK_POINTS - 1) as f32;
        let h = c.size.h;
        let points: [Point; SPARK_POINTS] =
            std::array::from_fn(|p| point(step * p as f32, h * ((high - values[p]) / span)));
        c.area(&points, h, color.opacity(0.12));
        c.polyline(&points, 1., color);
    })
    .w_full()
    .h(20.)
}

fn watchlist_row(t: &Theme, store: &Rc<RefCell<Store>>, ix: usize) -> El {
    const AVATARS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let s = store.borrow();
    let q = s.quotes[ix];
    let badges = [(ix.is_multiple_of(4), "H"), (ix % 3 == 1, "P"), (ix % 5 == 2, "O")];
    let range = range_52(&q);
    div()
        .flex()
        .items_center()
        .h(ROW)
        .px(4.)
        .border_b(1.)
        .border_color(t.border)
        .layer()
        .when(ix % 2 == 1, |r| r.bg(t.stripe))
        .hover_bg(t.accent)
        .child(
            cell(0)
                .gap(4.)
                .child(
                    div()
                        .flex_shrink_0()
                        .px(2.)
                        .rounded(t.radius_sm)
                        .bg(t.secondary)
                        .text_color(t.muted_foreground)
                        .text_xs()
                        .child(MARKETS[ix % MARKETS.len()]),
                )
                .child(div().font_weight(FONT_MEDIUM).child(s.codes[ix].as_str())),
        )
        .child(
            cell(1)
                .gap(8.)
                .child(
                    letter_icon(t, AVATARS[ix % AVATARS.len()], 1.125, t.secondary, t.muted_foreground).rounded_full(),
                )
                .child(div().flex_1().min_w_0().overflow_hidden().child(s.names[ix].as_str()))
                .children(badges.into_iter().filter(|(shown, _)| *shown).map(|(_, letter)| {
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .size(16.)
                        .rounded(t.radius_sm)
                        .border(1.)
                        .border_color(t.input)
                        .text_color(t.muted_foreground)
                        .text_xs()
                        .child(letter)
                })),
        )
        .children(row_numbers(t, &q).into_iter().enumerate().map(|(k, (text, color))| {
            let c = cell(k + 2);
            match color {
                Some(color) => c.text_color(color),
                None => c,
            }
            .child(text)
        }))
        .child(
            cell(13).child(
                div()
                    .relative()
                    .w_full()
                    .h(4.)
                    .rounded_full()
                    .bg(t.muted)
                    .child(div().absolute().top(0.).left(0.).h_full().w_frac(range).rounded_full().bg(t.input))
                    .child(div().absolute().top(-2.).style(left_percent(range)).w(2.).h(8.).bg(t.foreground)),
            ),
        )
        .child(cell(14).child(sparkline(t, store, ix)))
}

/// Writes a quote into its row: the numbers, the 52-week marker and the
/// sparkline. The cells are the row's children in `COLUMNS` order.
fn update_row(ui: &mut Ui, t: &Theme, row: NodeId, q: &Quote) {
    let cells = ui.children(row);
    for (k, (text, color)) in row_numbers(t, q).into_iter().enumerate() {
        let Some(&label) = ui.children(cells[k + 2]).first() else { continue };
        ui.set_text(label, &text);
        if let Some(color) = color {
            ui.set_text_color(label, color);
        }
    }
    let range = range_52(q);
    let track = ui.children(cells[13])[0];
    let parts = ui.children(track);
    ui.set_style(parts[0], |s| s.size.width = Dimension::percent(range));
    ui.set_style(parts[1], left_percent(range));
    let spark = ui.children(cells[14])[0];
    ui.repaint(spark);
}

fn quote_detail(t: &Theme, store: &Store, marks: &mut Marks) -> El {
    let q = store.quotes[SELECTED];
    let color = change_color(t, q.last - q.prev_close);
    let pre_color = change_color(t, q.pre_market - q.prev_close);
    let mut texts = detail_texts(&q).into_iter();
    let mut next = || marks.text(texts.next().expect("a text for each value"));
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(8.)
        .p(12.)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap(8.)
                .child(div().font_weight(FONT_SEMIBOLD).child(store.codes[SELECTED].as_str()))
                .child(div().text_xs().text_color(t.muted_foreground).child(store.names[SELECTED].as_str()))
                .child(
                    div()
                        .px(4.)
                        .rounded(t.radius_sm)
                        .bg(t.success.opacity(0.15))
                        .text_color(t.success)
                        .text_xs()
                        .child("Trading"),
                ),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(8.)
                .text_color(color)
                .child(div().text_size(24.).font_weight(FONT_SEMIBOLD).child(next()))
                .child(next())
                .child(next()),
        )
        .child(
            div()
                .flex()
                .gap(8.)
                .text_xs()
                .text_color(t.muted_foreground)
                .child("Pre-market")
                .child(div().text_color(pre_color).child(next()))
                .child(div().text_color(pre_color).child(next()))
                .child("04:12 EST"),
        )
        .child(div().flex().flex_wrap().text_xs().children(STAT_LABELS.iter().enumerate().map(|(ix, label)| {
            div()
                .flex()
                .justify_between()
                .w_frac(0.5)
                .py(2.)
                .when(ix % 2 == 0, |c| c.pr(12.))
                .when(ix % 2 == 1, |c| c.pl(12.))
                .child(div().text_color(t.muted_foreground).child(*label))
                .child(next())
        })))
}

/// A dashed stroke of 3 px dashes and gaps with square ends, as GPUI's: the
/// canvas rounds a stroke's ends, so each dash is drawn half a width shorter
/// at either end.
fn dashed(c: &mut Canvas, a: Point, b: Point, color: Color) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt().max(f32::EPSILON);
    let start = point(a.x + dx / len * 0.5, a.y + dy / len * 0.5);
    c.dashed_line(start, b, 1., 2., 4., color);
}

fn paint_chart(c: &mut Canvas, chart: &Chart, t: &Theme) {
    let (plot_w, plot_h) = (c.size.w - PRICE_AXIS, c.size.h - TIME_AXIS);
    let price_h = plot_h * 0.75;
    let (volume_top, volume_h) = (plot_h * 0.78, plot_h * 0.22);
    let (low, high, max_volume) = chart.bounds();
    let span = (high - low).max(0.0001);
    let y = |v: f64| price_h * ((high - v) / span) as f32;
    let step = plot_w / chart.candles.len() as f32;
    let x = |ix: usize| step * (ix as f32 + 0.5);
    for line in 0..=4 {
        c.rect(Rect::new(0., price_h * (line as f32 / 4.), plot_w, 1.), t.border);
    }
    for line in 0..=5 {
        c.rect(Rect::new(plot_w * (line as f32 / 5.), 0., 1., plot_h), t.border);
    }
    let body = (step * 0.7).max(1.);
    for (ix, k) in chart.candles.iter().enumerate() {
        let color = if k.close >= k.open { t.success } else { t.danger };
        let center = x(ix);
        c.rect(Rect::new(center - 0.5, y(k.high), 1., (y(k.low) - y(k.high)).max(1.)), color);
        let (top, bottom) = (y(k.open.max(k.close)), y(k.open.min(k.close)));
        c.rect(Rect::new(center - body / 2., top, body, (bottom - top).max(1.)), color);
        let h = volume_h * (k.volume / max_volume) as f32;
        c.rect(Rect::new(center - body / 2., volume_top + volume_h - h, body, h), color.opacity(0.5));
    }
    for (period, color) in AVERAGES.into_iter().zip(t.series) {
        let points: Vec<Point> =
            chart.averages(period).enumerate().map(|(ix, v)| point(x(ix + period - 1), y(v))).collect();
        c.polyline(&points, 1.2, color);
    }
    let last = chart.candles.len() - 1;
    let close_y = y(chart.candles[last].close);
    dashed(c, point(0., close_y), point(plot_w, close_y), t.muted_foreground);
    dashed(c, point(x(last), 0.), point(x(last), plot_h), t.muted_foreground);
}

fn chart_panel(t: &Rc<Theme>, chart: &Rc<RefCell<Chart>>, marks: &mut Marks, plot: &Slot, last_box: &Slot) -> El {
    const PERIODS: [&str; 9] = ["1m", "5m", "15m", "30m", "1h", "D", "W", "M", "Y"];
    const MONTHS: [&str; 5] = ["2026-04", "2026-05", "2026-06", "2026-07", "2026-08"];
    let (mut texts, (change, last_at)) = {
        let c = chart.borrow();
        (chart_texts(&c).into_iter(), c.last_mark())
    };
    let mut next = || marks.text(texts.next().expect("a text for each value"));
    let painter = (chart.clone(), t.clone());
    let plot_canvas =
        canvas(move |c| paint_chart(c, &painter.0.borrow(), &painter.1)).absolute().size_full().slot(plot);
    div()
        .size_full()
        .flex()
        .flex_col()
        .text_xs()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(2.)
                .h(28.)
                .px(4.)
                .children(PERIODS.map(|p| chip(t, p, p == "D")))
                .child(div().flex_1())
                .child(div().pr(8.).text_color(t.muted_foreground).child("MA · VOL")),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .gap(12.)
                .px(12.)
                .overflow_hidden()
                .whitespace_nowrap()
                .children(t.series.map(|color| div().text_color(color).child(next())))
                .child(div().text_color(change_color(t, change)).child(next())),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .style(margin(8., 12., 8., 12.))
                .child(plot_canvas)
                .child(
                    div()
                        .absolute()
                        .top(0.)
                        .right(0.)
                        .bottom(TIME_AXIS)
                        .w(PRICE_AXIS)
                        .children((0..=4).map(|line| {
                            div()
                                .absolute()
                                .style(top_percent(line as f32 / 4. * 0.75))
                                .left(4.)
                                .text_color(t.muted_foreground)
                                .child(next())
                        }))
                        .child(
                            div()
                                .absolute()
                                .style(top_percent(last_at))
                                .left(0.)
                                .px(4.)
                                .rounded(t.radius_sm)
                                .bg(change_color(t, change))
                                .text_color(if change >= 0. { t.success_foreground } else { t.danger_foreground })
                                .slot(last_box)
                                .child(next()),
                        ),
                )
                .child(div().absolute().left(0.).right(PRICE_AXIS).bottom(0.).h(TIME_AXIS).children(
                    MONTHS.iter().enumerate().map(|(ix, month)| {
                        div()
                            .absolute()
                            .style(left_percent(ix as f32 / 5.))
                            .text_color(t.muted_foreground)
                            .child(*month)
                    }),
                )),
        )
}

fn order_book(t: &Theme, book: &Book, marks: &mut Marks, bars: &mut Marks) -> El {
    let mut texts = book_texts(book).into_iter();
    let mut widths = book_bars(book).into_iter();
    let mut next = || marks.text(texts.next().expect("a text for each value"));
    let mut bar = |el: El| bars.mark(el.w_frac(widths.next().expect("a width for each bar")));
    let ratio = div()
        .flex()
        .items_center()
        .gap(8.)
        .px(4.)
        .child(div().text_color(t.success).child(next()))
        .child(
            div()
                .flex()
                .flex_1()
                .h(4.)
                .rounded_full()
                .overflow_hidden()
                .child(bar(div().h_full().bg(t.success)))
                .child(div().h_full().flex_1().bg(t.danger)),
        )
        .child(div().text_color(t.danger).child(next()));
    let mut side = |bid: bool| {
        let color = if bid { t.success } else { t.danger };
        div().flex().flex_col().flex_1().min_w_0().children((0..BOOK_LEVELS).map(|ix| {
            let depth = div()
                .absolute()
                .top(0.)
                .bottom(0.)
                .when(bid, |d| d.right(0.))
                .when(!bid, |d| d.left(0.))
                .bg(color.opacity(0.12));
            div()
                .relative()
                .flex()
                .items_center()
                .gap(8.)
                .h(20.)
                .px(4.)
                .child(bar(depth))
                .child(div().w(16.).text_color(t.muted_foreground).child(format!("{}", ix + 1)))
                .child(div().flex_1().text_color(color).child(next()))
                .child(div().flex().justify_end().w(48.).child(next()))
                .child(div().flex().justify_end().w(24.).text_color(t.muted_foreground).child(next()))
        }))
    };
    let sides = div().flex().flex_row().gap(4.).child(side(true)).child(side(false));
    div().size_full().flex().flex_col().gap(4.).px(8.).py(8.).text_xs().overflow_hidden().child(ratio).child(sides)
}

fn time_and_sales(t: &Theme, trades: &[Trade], marks: &mut Marks, ticks: &mut Marks) -> El {
    let mut row = |trade: &Trade| {
        let color = trade_color(t, trade);
        let [time, price, size] = trade_texts(trade);
        div()
            .flex()
            .items_center()
            .gap(4.)
            .h(18.)
            .child(div().text_color(t.muted_foreground).child(marks.text(time)))
            .child(div().flex().flex_1().justify_end().text_color(color).child(marks.text(price)))
            .child(div().flex().w(48.).justify_end().child(marks.text(size)))
            .child(ticks.mark(div().w(2.).h(12.).rounded_full().bg(color)))
    };
    let (left, right) = trades.split_at(TRADES / 2);
    let left: Vec<El> = left.iter().map(&mut row).collect();
    let right: Vec<El> = right.iter().map(&mut row).collect();
    let column = |rows: Vec<El>| div().flex().flex_col().flex_1().min_w_0().children(rows);
    div()
        .size_full()
        .flex()
        .flex_row()
        .gap(16.)
        .px(12.)
        .py(8.)
        .text_xs()
        .overflow_hidden()
        .child(column(left))
        .child(column(right))
}

fn paint_donut(c: &mut Canvas, buckets: [f64; 6], colors: [Color; 6]) {
    let total: f64 = buckets.iter().sum();
    let center = point(c.size.w / 2., c.size.h / 2.);
    let radius = c.size.w.min(c.size.h) / 2. - 8.;
    let mut start = 0.;
    for (value, color) in buckets.iter().zip(colors) {
        let sweep = value / total;
        c.arc(center, radius, start as f32 * TAU, sweep as f32 * TAU, 14., color);
        start += sweep;
    }
}

fn trade_stats(t: &Theme, buckets: &Rc<Cell<[f64; 6]>>, marks: &mut Marks, donut: &Slot) -> El {
    let colors = bucket_colors(t);
    let values = buckets.get();
    let mut texts = stats_texts(&values).into_iter();
    let mut next = || marks.text(texts.next().expect("a text for each value"));
    let painted = buckets.clone();
    let ring = canvas(move |c| paint_donut(c, painted.get(), colors)).flex_shrink_0().size(112.).slot(donut);
    let legend = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(2.)
        .children(BUCKETS.iter().zip(colors).map(|(label, color)| {
            div()
                .flex()
                .items_center()
                .gap(8.)
                .child(div().size(8.).rounded_full().bg(color))
                .child(div().flex_1().text_color(t.muted_foreground).child(*label))
                .child(div().flex().justify_end().w(64.).child(next()))
                .child(div().w(48.).flex().justify_end().child(next()))
        }))
        .child(
            div()
                .flex()
                .justify_between()
                .style(margin(4., 0., 0., 0.))
                .pt(4.)
                .border_t(1.)
                .border_color(t.border)
                .child("Net inflow")
                .child(div().text_color(change_color(t, inflow(&values))).child(next())),
        );
    div().size_full().flex().items_center().gap(16.).p(12.).text_xs().overflow_hidden().child(ring).child(legend)
}

fn status_bar(t: &Theme, tick: usize, marks: &mut Marks) -> El {
    let mut texts = status_texts(tick).into_iter();
    let mut next = || marks.text(texts.next().expect("a text for each value"));
    div()
        .h(24.)
        .w_full()
        .flex_shrink_0()
        .layer()
        .flex()
        .items_center()
        .gap(16.)
        .px(12.)
        .overflow_hidden()
        .whitespace_nowrap()
        .border_t(1.)
        .border_color(t.border)
        .text_xs()
        .children(INDICES.iter().enumerate().map(|(ix, name)| {
            let color = change_color(t, index_change(ix));
            div()
                .flex()
                .gap(4.)
                .child(div().text_color(t.muted_foreground).child(*name))
                .child(div().text_color(color).child(next()))
                .child(div().text_color(color).child(next()))
                .child(div().text_color(color).child(next()))
        }))
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .items_center()
                .gap(4.)
                .child(div().size(8.).rounded_full().bg(t.success))
                .child("Connected · Level 2"),
        )
        .child(div().text_color(t.muted_foreground).child(next()))
}

/// The nodes the stream writes while the page is shown.
struct View {
    list: VirtualList,
    rows: NodeId,
    detail: Vec<NodeId>,
    chart: Vec<NodeId>,
    plot: NodeId,
    last_box: NodeId,
    book: Vec<NodeId>,
    book_bars: Vec<NodeId>,
    trades: Vec<NodeId>,
    trade_ticks: Vec<NodeId>,
    stats: Vec<NodeId>,
    donut: NodeId,
    status: Vec<NodeId>,
}

pub struct Workspace {
    t: Rc<Theme>,
    store: Rc<RefCell<Store>>,
    chart: Rc<RefCell<Chart>>,
    book: Book,
    trades: Vec<Trade>,
    buckets: Rc<Cell<[f64; 6]>>,
    status_tick: usize,
    ticks: usize,
    pub quotes_per_tick: usize,
    /// When the stream ticks next; `None` while it is off.
    next_tick: Option<Instant>,
    view: Option<View>,
}

impl Workspace {
    pub fn new(t: Rc<Theme>) -> Workspace {
        let store = Store::new();
        let selected = store.quotes[SELECTED];
        let trades = (0..TRADES)
            .map(|ix| Trade {
                time: 37_800 - ix as u32 * 3,
                price: selected.last + ((ix * 7 % 11) as f64 - 5.) * 0.01,
                size: 100 * (1 + (ix as u64 * 37) % 60),
                buy: !ix.is_multiple_of(3),
            })
            .collect();
        Workspace {
            t,
            chart: Rc::new(RefCell::new(Chart::new(selected.prev_close))),
            book: Book { mid: selected.last, updates: 0 },
            trades,
            buckets: Rc::new(Cell::new([4.2e8, 2.9e8, 1.1e8, 1.3e8, 2.4e8, 3.8e8])),
            store: Rc::new(RefCell::new(store)),
            status_tick: 0,
            ticks: 0,
            quotes_per_tick: QUOTES_PER_TICK,
            next_tick: None,
            view: None,
        }
    }

    pub fn streaming(&self) -> bool {
        self.next_tick.is_some()
    }

    pub fn set_streaming(&mut self, on: bool) {
        if on == self.streaming() {
            return;
        }
        self.next_tick = on.then(|| Instant::now() + STREAM_EVERY);
        if on && crate::has_flag("--auto") {
            eprintln!("Workspace quote interval: {} ms", STREAM_EVERY.as_millis());
        }
    }

    pub fn next_tick(&self) -> Option<Instant> {
        self.next_tick
    }

    /// Ticks the stream if it is due. The next tick counts from the time this
    /// one was due, not from now: a tick waits for a frame, and on a 60 Hz
    /// display an interval that starts after the frame misses the next one.
    pub fn step(&mut self, ui: &mut Ui, now: Instant) {
        if let Some(due) = self.next_tick.filter(|&due| now >= due) {
            self.tick(ui);
            self.next_tick = Some((due + STREAM_EVERY).max(now));
        }
    }

    fn tick(&mut self, ui: &mut Ui) {
        self.ticks += 1;
        let tick = self.ticks;
        let events: Vec<QuoteEvent> = {
            let mut store = self.store.borrow_mut();
            (0..self.quotes_per_tick).map(|i| store.tick(quote_symbol(tick, i), tick)).collect()
        };
        let mut selected = false;
        for &e in events.iter().filter(|e| e.symbol == SELECTED) {
            self.apply(e);
            selected = true;
        }
        let status = tick.is_multiple_of(30);
        if status {
            self.status_tick += 1;
        }
        let Some(view) = &self.view else { return };
        let mut symbols: Vec<usize> = events.iter().map(|e| e.symbol).collect();
        symbols.sort_unstable();
        symbols.dedup();
        let store = self.store.borrow();
        for symbol in symbols {
            if let Some(row) = view.list.item(symbol) {
                update_row(ui, &self.t, row, &store.quotes[symbol]);
            }
        }
        drop(store);
        if selected {
            self.update_panels(ui, view);
        }
        if status {
            set_texts(ui, &view.status, status_texts(self.status_tick));
        }
    }

    /// A quote of the selected symbol, into the chart, book, trades and
    /// statistics.
    fn apply(&mut self, e: QuoteEvent) {
        self.chart.borrow_mut().push(e);
        self.book.mid = e.last;
        self.book.updates += 1;
        let newest = self.trades[0];
        let trade = Trade {
            time: newest.time + 1,
            price: e.last,
            size: 100 * (1 + e.volume % 60),
            buy: e.last >= newest.price,
        };
        self.trades.insert(0, trade);
        self.trades.truncate(TRADES);
        let mut buckets = self.buckets.get();
        buckets[e.volume as usize % 6] += (e.volume % 1_000) as f64 * 1e3;
        self.buckets.set(buckets);
    }

    fn update_panels(&self, ui: &mut Ui, v: &View) {
        let t = &*self.t;
        let q = self.store.borrow().quotes[SELECTED];
        let color = change_color(t, q.last - q.prev_close);
        let pre_color = change_color(t, q.pre_market - q.prev_close);
        for (k, (&node, text)) in v.detail.iter().zip(detail_texts(&q)).enumerate() {
            ui.set_text(node, &text);
            match k {
                0..3 => ui.set_text_color(node, color),
                3..5 => ui.set_text_color(node, pre_color),
                _ => {}
            }
        }

        let chart = self.chart.borrow();
        set_texts(ui, &v.chart, chart_texts(&chart));
        let (change, last_at) = chart.last_mark();
        drop(chart);
        ui.set_text_color(v.chart[3], change_color(t, change));
        ui.set_text_color(v.chart[9], if change >= 0. { t.success_foreground } else { t.danger_foreground });
        ui.set_bg(v.last_box, change_color(t, change));
        ui.set_style(v.last_box, top_percent(last_at));
        ui.repaint(v.plot);

        set_texts(ui, &v.book, book_texts(&self.book));
        for (&node, width) in v.book_bars.iter().zip(book_bars(&self.book)) {
            ui.set_style(node, |s| s.size.width = Dimension::percent(width));
        }

        for ((trade, nodes), &tick) in self.trades.iter().zip(v.trades.chunks(3)).zip(&v.trade_ticks) {
            set_texts(ui, nodes, trade_texts(trade));
            let color = trade_color(t, trade);
            ui.set_text_color(nodes[1], color);
            ui.set_bg(tick, color);
        }

        let buckets = self.buckets.get();
        set_texts(ui, &v.stats, stats_texts(&buckets));
        ui.set_text_color(v.stats[12], change_color(t, inflow(&buckets)));
        ui.repaint(v.donut);
    }

    /// Builds the page into `host`.
    pub fn mount(&mut self, ui: &mut Ui, host: NodeId) {
        let t = self.t.clone();
        let [rows_area, rows, plot, last_box, donut]: [Slot; 5] = Default::default();
        let (mut detail, mut chart, mut book, mut book_bars) = Default::default();
        let (mut trades, mut trade_ticks, mut stats, mut status) = Default::default();
        let groups = [
            tab_group(&t, &["Watchlist", "Positions"], watchlist(&t, &rows_area, &rows)),
            tab_group(&t, &["Quote", "Profile"], quote_detail(&t, &self.store.borrow(), &mut detail)),
            tab_group(&t, &["Candlestick", "Intraday"], chart_panel(&t, &self.chart, &mut chart, &plot, &last_box)),
            tab_group(&t, &["Order Book"], order_book(&t, &self.book, &mut book, &mut book_bars)),
            tab_group(&t, &["Time & Sales", "News"], time_and_sales(&t, &self.trades, &mut trades, &mut trade_ticks)),
            tab_group(&t, &["Statistics"], trade_stats(&t, &self.buckets, &mut stats, &donut)),
        ];
        let page = div().flex_1().min_h_0().child(
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .text_sm()
                .child(toolbar(&t))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_h_0()
                        .child(icon_sidebar(&t))
                        .child(div().flex_1().min_w_0().child(dock(&t, groups))),
                )
                .child(status_bar(&t, self.status_tick, &mut status)),
        );
        ui.append(host, page);
        let get = |s: &Slot| s.get().expect("mounted");
        self.view = Some(View {
            list: VirtualList::new(ui, get(&rows), SYMBOLS, ROW),
            rows: get(&rows_area),
            detail: detail.ids(),
            chart: chart.ids(),
            plot: get(&plot),
            last_box: get(&last_box),
            book: book.ids(),
            book_bars: book_bars.ids(),
            trades: trades.ids(),
            trade_ticks: trade_ticks.ids(),
            stats: stats.ids(),
            donut: get(&donut),
            status: status.ids(),
        });
    }

    /// Forgets the page's nodes; the page was cleared.
    pub fn unmount(&mut self) {
        self.view = None;
    }

    pub fn update_list(&mut self, ui: &mut Ui) {
        let Some(view) = &mut self.view else { return };
        let (t, store) = (&*self.t, &self.store);
        view.list.update(ui, &mut |_, ix| watchlist_row(t, store, ix));
    }

    pub fn list_container(&self) -> Option<NodeId> {
        self.view.as_ref().map(|v| v.list.container())
    }

    /// Moves the pointer one watchlist row a frame, down the rows in view and
    /// back up, as `gpui_perf`'s hover scenario does.
    pub fn hover(&self, ui: &mut Ui, frame: usize) {
        let Some(view) = &self.view else { return };
        let Some(b) = ui.bounds(view.rows) else { return };
        let rows = (b.h / ROW) as usize;
        if rows == 0 {
            return;
        }
        let row = frame % (rows * 2);
        let row = if row < rows { row } else { rows * 2 - 1 - row };
        ui.dispatch(Event::MouseMove { pos: point(b.x + 120., b.y + ROW * (row as f32 + 0.5)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use organza::size;
    use organza::text::FakeText;

    /// How often the stream ticks over `frames` frames that are `apart` from each other.
    fn ticks(frames: u32, apart: Duration) -> usize {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div());
        let mut workspace = Workspace::new(Rc::new(Theme::light()));
        workspace.set_streaming(true);
        let start = workspace.next_tick().expect("the stream is on");
        for frame in 0..frames {
            workspace.step(&mut ui, start + apart * frame);
        }
        workspace.ticks
    }

    #[test]
    fn the_stream_ticks_on_every_frame_at_60_hz() {
        assert_eq!(ticks(120, Duration::from_micros(16_667)), 120);
    }

    #[test]
    fn the_stream_ticks_62_times_a_second_at_240_hz() {
        assert_eq!(ticks(480, Duration::from_micros(4_167)) / 2, 62);
    }
}
