//! A plan for a trip, of widgets that apps need every day: `cargo run -p organza-desktop --example everyday`.
//! Move the cards, drag a range, drop files, open a picture, and press the sun for the night.

use std::path::PathBuf;
use std::time::Duration;

use organza::{El, FONT_SEMIBOLD, Fit, Image, ImageId, NodeId, Slot, Ui, View, WeakView, div, img, rgb, text};
use organza_desktop::{WindowOptions, run};
use organza_widgets::{
    ActivityOptions, BoardCard, BoardColumn, BoardOptions, CalendarOptions, Date, FileAct, FileDropOptions,
    FileRowOptions, FileState, Picture, PictureOptions, RangeOptions, Theme, TimelineItem, Toast, Toasts, Tone,
    TourOptions, TourStep,
};

/// The colours of a painted place: the sky from the top down, the hills from far to near, and where the sun stands.
struct Place {
    name: &'static str,
    words: &'static str,
    size: (u32, u32),
    sky: [u32; 2],
    hills: [u32; 2],
    sun: [f32; 2],
}

const PLACES: [Place; 8] = [
    Place {
        name: "Harbour at dawn",
        words: "The first ferry, 6:20",
        size: (960, 640),
        sky: [0x27406b, 0xf6b27a],
        hills: [0x8a5a5c, 0x1c2540],
        sun: [0.32, 0.5],
    },
    Place {
        name: "Over the vineyards",
        words: "An hour by train to the north",
        size: (1040, 585),
        sky: [0x6fb1e8, 0xe4f0ee],
        hills: [0x8fb59a, 0x2f6b4c],
        sun: [0.72, 0.24],
    },
    Place {
        name: "The old road",
        words: "Twelve kilometres on foot",
        size: (600, 870),
        sky: [0xf4cf6b, 0xf7a57c],
        hills: [0xc07a56, 0x6a2f20],
        sun: [0.5, 0.3],
    },
    Place {
        name: "Blue hour",
        words: "From the castle, 21:40",
        size: (910, 650),
        sky: [0x141034, 0x6a65a8],
        hills: [0x3c3a70, 0x0c0a22],
        sun: [0.8, 0.36],
    },
    Place {
        name: "Salt lakes",
        words: "The only cloudy day",
        size: (860, 660),
        sky: [0xa9bfd3, 0xedf1f2],
        hills: [0xa3b4c0, 0x566c7b],
        sun: [0.24, 0.3],
    },
    Place {
        name: "The last evening",
        words: "At the end of the world",
        size: (1080, 570),
        sky: [0xd9573f, 0xf8cf9a],
        hills: [0xa8463c, 0x4a1620],
        sun: [0.5, 0.46],
    },
    Place {
        name: "Morning at the market",
        words: "Oranges, bread and coffee",
        size: (900, 640),
        sky: [0xf3cdb4, 0xfdf1e3],
        hills: [0xdca396, 0x7d4a58],
        sun: [0.7, 0.36],
    },
    Place {
        name: "Rain over the bay",
        words: "It was gone in an hour",
        size: (920, 640),
        sky: [0x43576a, 0xa3b6bd],
        hills: [0x6f848d, 0x22323b],
        sun: [0.36, 0.28],
    },
];

/// Paints the place pixel by pixel, so that the example needs no files.
fn paint(place: &Place) -> Image {
    let (w, h) = place.size;
    let (sky, hills) = (place.sky.map(rgb), place.hills.map(rgb));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let far = ((u - place.sun[0]) * w as f32 / h as f32).hypot(v - place.sun[1]);
            let light = rgb(0xffefcb);
            let mut color = sky[0].lerp(sky[1], v / 0.8).lerp(light, 0.5 * (-far * 5.).exp());
            color = color.lerp(light, ((0.065 - far) * h as f32).clamp(0., 1.));
            for hill in 0..3 {
                let k = hill as f32;
                let edge = 0.62 + 0.125 * k;
                let edge = edge + 0.045 * (u * (6. + 3. * k) + k * 2.3).sin() + 0.015 * (u * 21. + k * 4.).sin();
                let shade = hills[0].lerp(hills[1], k / 2.);
                color = color.lerp(shade, ((v - edge) * h as f32).clamp(0., 1.));
            }
            // A grain finer than the steps of the colours, or the sky would show bands.
            let grain = ((x * 7919 + y * 104_729) % 97) as f32 / 97. - 0.5;
            pixels.extend([color.r, color.g, color.b].map(|c| (c * 255. + grain).round().clamp(0., 255.) as u8));
            pixels.push(255);
        }
    }
    Image::new(w, h, pixels).expect("as many pixels as the size says")
}

/// The theme of the page: warm paper by day, a deep green by night, and teal in both.
pub fn colours(is_dark: bool) -> Theme {
    if is_dark {
        return Theme {
            background: rgb(0x0e1413),
            surface: rgb(0x17201e),
            border: rgb(0x2b3835),
            hover: rgb(0x212c29),
            pressed: rgb(0x2b3835),
            text: rgb(0xeff4f2),
            muted: rgb(0x95a49f),
            accent: rgb(0x3ccfb4),
            on_accent: rgb(0x04211b),
            focus: rgb(0x6fe3cd),
            ..Theme::dark()
        };
    }
    Theme {
        background: rgb(0xf5f3ee),
        surface: rgb(0xffffff),
        border: rgb(0xe2ddd3),
        hover: rgb(0xeeebe3),
        pressed: rgb(0xe2ddd3),
        text: rgb(0x1c2422),
        muted: rgb(0x66706c),
        accent: rgb(0x0d7566),
        on_accent: rgb(0xffffff),
        focus: rgb(0x0d7566),
        ..Theme::light()
    }
}

/// A file of the trip.
#[derive(Clone)]
struct Paper {
    name: String,
    bytes: u64,
    state: FileState,
}

/// What the page is drawn from.
struct State {
    is_dark: bool,
    days: Option<(Date, Date)>,
    board: Vec<Vec<usize>>,
    /// The price of a night, as shares of the most expensive one.
    price: (f32, f32),
    papers: Vec<Paper>,
    pictures: Vec<ImageId>,
    toasts: Toasts,
    /// The parts of the page that the tour goes to.
    parts: [Slot; 4],
}

/// The cards: a title, a line under it, and the place whose picture they have.
const CARDS: [(&str, &str, Option<usize>); 7] = [
    ("Ferry across the bay", "6:20 from the harbour", Some(0)),
    ("Room with a balcony", "4 nights, breakfast", None),
    ("Walk along the old road", "Bring water", Some(2)),
    ("Table at Dona Rosa", "Friday, 20:00", None),
    ("Train to the north", "Seats 41 and 42", None),
    ("Rent two bicycles", "Ask at the station", None),
    ("Flight", "TP 571, 9:05", None),
];

/// The most that a night costs in the slider.
const MOST: f32 = 400.;

fn day(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a day of the calendar")
}

fn card(theme: &Theme, at: usize, pictures: &[ImageId], view: &View<State>) -> BoardCard {
    let (title, words, place) = CARDS[at];
    let words = text(words).text_size(12.5).text_color(theme.muted);
    let name = text(title).text_size(13.5).font_weight(FONT_SEMIBOLD);
    let body = div().flex_col().gap(3.).children(place.map(|place| {
        div().w_full().pb(6.).child(img(pictures[place]).object_fit(Fit::Cover).w_full().h(58.).rounded(6.))
    }));
    let view = view.downgrade();
    BoardCard::new(title, body.child(name).child(words)).on_open(move |ui| {
        let Some(view) = view.upgrade() else { return };
        toasts(&view).add(ui, Toast::new(title).words(CARDS[at].1).tone(Tone::Note));
    })
}

fn toasts(view: &View<State>) -> Toasts {
    view.read(|state| state.toasts.clone())
}

/// Part of the page: a title, and what it is about under it.
fn part(theme: &Theme, title: &str, note: &str, content: El) -> El {
    let head = div()
        .flex_row()
        .items_center()
        .justify_between()
        .child(text(title).text_size(14.).font_weight(FONT_SEMIBOLD))
        .child(text(note).text_size(12.5).text_color(theme.muted).tabular_numbers());
    div().flex_col().gap(12.).min_w_0().child(head).child(content)
}

/// Sends the files, or says that it does: a tenth of each goes every 180 ms.
fn send(ui: &mut Ui, view: &View<State>, at: NodeId, files: &[PathBuf]) {
    view.update(ui, |state| {
        for file in files {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let bytes = std::fs::metadata(file).map_or(0, |data| data.len());
            state.papers.retain(|paper| paper.name != name);
            state.papers.insert(0, Paper { name, bytes, state: FileState::Sending(0.) });
        }
        // The page has room for two. None that is on its way goes.
        let rests = |paper: &Paper| !matches!(paper.state, FileState::Sending(_));
        while state.papers.len() > 2
            && let Some(old) = state.papers.iter().rposition(rests)
        {
            state.papers.remove(old);
        }
    });
    go_on(ui, view.downgrade(), at);
}

/// Moves all files on that are being sent. They share a timer, as a node has only one.
fn go_on(ui: &mut Ui, view: WeakView<State>, at: NodeId) {
    ui.after(at, Duration::from_millis(180), move |ui, at| {
        let Some(page) = view.upgrade() else { return };
        let mut done = Vec::new();
        let is_sending = page.update(ui, |state| {
            for paper in &mut state.papers {
                if let FileState::Sending(share) = paper.state {
                    let is_done = share > 0.85;
                    paper.state = if is_done { FileState::Done } else { FileState::Sending(share + 0.1) };
                    done.extend(is_done.then(|| paper.name.clone()));
                }
            }
            state.papers.iter().any(|paper| matches!(paper.state, FileState::Sending(_)))
        });
        for name in done {
            toasts(&page).add(ui, Toast::new("Everybody has it").words(name).tone(Tone::Success));
        }
        if is_sending {
            go_on(ui, view, at);
        }
    });
}

fn board(state: &State, theme: &Theme, view: &View<State>) -> El {
    let columns = [("Ideas", 0xe0a030), ("Booked", 0x3f83d8), ("Done", 0x2f9e6e)];
    let columns = columns.map(|(name, tint)| BoardColumn::new(name).tint(rgb(tint)));
    let cards = (0..CARDS.len()).map(|at| card(theme, at, &state.pictures, view));
    let options = BoardOptions { width: 190., ..Default::default() };
    let moved = view.downgrade();
    theme
        .board(columns, cards, &state.board, &options, move |ui, board| {
            let Some(view) = moved.upgrade() else { return };
            let before = view.update(ui, |state| std::mem::replace(&mut state.board, board));
            let back = view.downgrade();
            let toast = Toast::new("Card moved").action("Undo", move |ui| {
                back.upgrade().into_iter().for_each(|view| view.update(ui, |state| state.board = before.clone()));
            });
            toasts(&view).add(ui, toast);
        })
        .slot(&state.parts[0])
}

fn price(state: &State, theme: &Theme, view: &View<State>) -> El {
    let homes = [2., 5., 9., 14., 22., 31., 38., 34., 27., 21., 16., 12., 9., 7., 5., 4., 2., 3., 1., 1.];
    let count = homes.len() as f32;
    let (from, to) = state.price;
    let fits = homes.iter().enumerate().filter(|(i, _)| (from..to).contains(&((*i as f32 + 0.5) / count)));
    let note = format!("{:.0} homes", fits.map(|(_, homes)| homes).sum::<f32>());
    let options = RangeOptions { bars: homes.to_vec(), step: 0.025, ..Default::default() };
    let slider = theme.range_slider(
        state.price,
        &options,
        |at| format!("{:.0} €", at * MOST),
        view.on_value(|state: &mut State, price| state.price = price),
    );
    part(theme, "Price of a night", &note, slider.w_full().slot(&state.parts[1]))
}

fn papers(state: &State, theme: &Theme, view: &View<State>) -> El {
    let options = FileDropOptions {
        title: "Drop tickets here".into(),
        words: "PDF or a picture, or press to choose".into(),
        extensions: ["pdf", "png", "jpg", "jpeg"].map(String::from).to_vec(),
        kind: "Tickets".into(),
        ..Default::default()
    };
    let (zone, sender) = (state.parts[2].clone(), view.downgrade());
    let drop = theme.file_drop(&options, move |ui, files: Vec<PathBuf>| {
        let (Some(view), Some(zone)) = (sender.upgrade(), zone.get()) else { return };
        send(ui, &view, zone, &files);
    });
    let rows = state.papers.iter().map(|paper| {
        let name = paper.name.clone();
        let act = view.on_value(move |state: &mut State, act| match act {
            FileAct::Remove => state.papers.retain(|paper| paper.name != name),
            FileAct::Again => state.papers.iter_mut().for_each(|paper| {
                if paper.name == name {
                    paper.state = FileState::Done;
                }
            }),
        });
        theme.file_row(&paper.name, paper.bytes, paper.state.clone(), &FileRowOptions::default(), act).key(&paper.name)
    });
    let rows: Vec<El> = rows.collect();
    div().flex_col().gap(8.).child(drop.slot(&state.parts[2])).children(rows)
}

fn draw(state: &State, view: &View<State>) -> El {
    let theme = &colours(state.is_dark);
    let options = CalendarOptions { today: Some(day(2027, 5, 3)), ..Default::default() };
    let days =
        theme.date_range_picker(state.days, &options, view.on_value(|state: &mut State, days| state.days = Some(days)));
    let guide = view.downgrade();
    let tour = theme.button("Show me around").on_click(move |ui, _| {
        if let Some(view) = guide.upgrade() {
            show_around(ui, &view);
        }
    });
    let turned = view.on_value(|state: &mut State, is_dark| {
        state.is_dark = is_dark;
        state.toasts.set_theme(&colours(is_dark));
    });
    let switch = theme.dark_switch("Dark colours", state.is_dark, turned);
    let title = div()
        .flex_1()
        .flex_col()
        .gap(1.)
        .child(text("Five days by the sea").text_size(22.).font_weight(700))
        .child(text("Ada, Grace and Linus").text_size(13.).text_color(theme.muted));
    let head = div().flex_row().items_center().gap(10.).child(title).child(days).child(tour).child(switch);

    let steps = [
        ("Ferry", "6:20", "Tickets are on the phone"),
        ("The old road", "9:00", "Twelve kilometres"),
        ("Table for three", "20:00", "Dona Rosa"),
    ];
    let steps = steps.map(|(title, time, words)| TimelineItem::new(title).time(time).words(words));
    // More on some days than on others, and nothing in the weeks of rest.
    let walked = (0..182u32).map(|day| match (day / 7 % 6, day * 2_654_435 % 11) {
        (4, _) | (_, 0..3) => 0,
        (_, n) => n * 1200,
    });
    let calm = ActivityOptions::default();
    let walked = theme.activity_grid(day(2026, 11, 2), walked, &calm, |day, steps| {
        let at = format!("{}.{}.", day.day(), day.month());
        if steps == 0 { format!("{at}: a day of rest") } else { format!("{at}: {steps} steps") }
    });
    let options = PictureOptions { side: 66., ..Default::default() };
    let album = PLACES.iter().zip(&state.pictures).map(|(place, &id)| Picture::new(id, place.name).words(place.words));
    let album = theme.picture_grid(album, &options).slot(&state.parts[3]);
    let under = div()
        .flex_row()
        .gap(28.)
        .child(part(theme, "Saturday", "15 May", theme.timeline(steps, 1)).w(236.).flex_shrink_0())
        .child(part(theme, "Steps since November", "", walked).flex_1());
    let left = div().flex_1().min_w_0().flex_col().gap(24.).child(board(state, theme, view)).child(under);
    let right = div()
        .w(312.)
        .flex_shrink_0()
        .flex_col()
        .gap(22.)
        .child(price(state, theme, view))
        .child(papers(state, theme, view))
        .child(part(theme, "Album", "8 pictures", album));

    div()
        .size_full()
        .bg(theme.background)
        .text_color(theme.text)
        .flex_col()
        .gap(20.)
        .p(24.)
        .child(head)
        .child(div().flex_1().min_h_0().flex_row().gap(24.).child(left).child(right))
}

/// Goes through the page part by part.
fn show_around(ui: &mut Ui, view: &View<State>) {
    let (theme, parts) = view.read(|state| (colours(state.is_dark), state.parts.clone()));
    let steps = [
        TourStep::new("Everything for the trip").words("Four short stops. The arrow keys go on and back."),
        TourStep::new("What is to be done").words("Drag a card, or press Space and use the arrow keys.").at(&parts[0]),
        TourStep::new("What a night may cost").words("The bars say how many homes there are.").at(&parts[1]),
        TourStep::new("Tickets").words("Drop them from a folder: everybody gets them.").at(&parts[2]),
        TourStep::new("Where we go").words("Press a picture to see all of it.").at(&parts[3]),
    ];
    let done = view.downgrade();
    theme.open_tour(ui, steps, &TourOptions::default(), move |ui, is_done| {
        if let Some(view) = done.upgrade().filter(|_| is_done) {
            toasts(&view).show(ui, "Have a good trip");
        }
    });
}

/// Puts the plan on the page.
pub fn page(ui: &mut Ui) {
    let pictures = PLACES.iter().map(|place| ui.add_image(paint(place))).collect();
    let paper = |name: &str, bytes, state| Paper { name: name.into(), bytes, state };
    let state = State {
        is_dark: false,
        days: Some((day(2027, 5, 12), day(2027, 5, 16))),
        board: vec![vec![2, 5], vec![0, 1, 4], vec![6, 3]],
        price: (0.225, 0.525),
        papers: vec![
            paper("Boarding pass.pdf", 184_320, FileState::Done),
            paper("Insurance.pdf", 2_411_724, FileState::Failed("No network".into())),
        ],
        pictures,
        toasts: colours(false).toasts(),
        parts: Default::default(),
    };
    let view = View::new(state, draw);
    ui.append(ui.root(), view.el());
}

fn main() {
    let options = WindowOptions { title: "Everyday".into(), width: 1000., height: 780., ..Default::default() };
    run(options, |ui| {
        page(ui);
        Box::new(())
    })
}
