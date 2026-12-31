//! Widgets that move for a reason: `cargo run -p organza-desktop --example motion`.
//! Point at the bar below, open the pill above and a picture, drag the line and the drums, and hold the last button.

use std::time::Duration;

use organza::{Corners, El, Fit, Icon, IconId, Image, ImageId, Ui, div, icon, icons, img, rgb, text};
use organza_desktop::{WindowOptions, run};
use organza_widgets::{Theme, Value, Work};

/// The size of the pictures, in pixels.
const PICTURE: (u32, u32) = (900, 560);

/// A sea at a time of day: the sky from the top down, the sun, the water from the far edge to the near one, and where the
/// sun stands.
struct Sea {
    name: &'static str,
    words: &'static str,
    sky: [u32; 2],
    sun: u32,
    water: [u32; 2],
    at: [f32; 2],
}

const SEAS: [Sea; 3] = [
    Sea {
        name: "Low tide",
        words: "The water is at its lowest an hour before the sun goes down, and the sand holds the light longer than the sky.",
        sky: [0x2b2a6b, 0xff9e6d],
        sun: 0xfff0c2,
        water: [0xf08a6b, 0x1a1746],
        at: [0.6, 0.44],
    },
    Sea {
        name: "Noon",
        words: "There is no shade for miles. Boats lie still, and the only sound is the rope against the mast.",
        sky: [0x1577c9, 0xc9f0f2],
        sun: 0xffffff,
        water: [0x4fc7c9, 0x064a73],
        at: [0.3, 0.2],
    },
    Sea {
        name: "Night watch",
        words: "The moon draws a road to the harbour. Whoever keeps the watch counts the lights along the shore.",
        sky: [0x040716, 0x27406f],
        sun: 0xf2f6ff,
        water: [0x3b5c93, 0x03060f],
        at: [0.68, 0.24],
    },
];

const DAYS: [&str; 31] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20",
    "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const YEARS: [&str; 6] = ["2025", "2026", "2027", "2028", "2029", "2030"];

/// The tiles of the bar: their names, their two colours and their signs.
const APPS: [(&str, [u32; 2], &str); 7] = [
    ("Files", [0x4aa8ff, 0x1c63e0], icons::FOLDER),
    ("Mail", [0x6f7dff, 0x4338ca], icons::MAIL),
    ("Music", [0xff6f91, 0xd61f69], icons::HEART),
    ("Notes", [0xffd84d, 0xf0a202], icons::STAR),
    ("Search", [0x3ddc97, 0x0e9f6e], icons::SEARCH),
    ("Alarms", [0xffb14a, 0xef5d2f], icons::CLOCK),
    ("Power", [0x9aa3b8, 0x4b5468], icons::BOLT),
];

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn parts(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|by| (color >> by & 0xff) as f32)
}

/// Draws the sea pixel by pixel, so that the example needs no files. A `raw` one is as the camera saw it: grey and flat.
fn draw(sea: &Sea, raw: bool) -> Image {
    let (w, h) = PICTURE;
    let (sky, water, sun) = (sea.sky.map(parts), sea.water.map(parts), parts(sea.sun));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let (wide, [sx, sy]) = (w as f32 / h as f32, sea.at);
            const EDGE: f32 = 0.56;
            let mut color = if v < EDGE {
                let far = ((u - sx) * wide).hypot(v - sy);
                let glow = mix(mix(sky[0], sky[1], v / EDGE), sun, 0.6 * (-(far - 0.07).max(0.) * 6.).exp());
                mix(glow, sun, (0.07 - far) * h as f32 + 0.5)
            } else {
                let near = (v - EDGE) / (1. - EDGE);
                let wave = (near.powf(0.45) * 70. + (u * 9. + near * 5.).sin() * 1.3 + (u * 31.).sin() * 0.5).sin();
                // The light of the sun lies on the waves below it.
                let road = (-((u - sx) * wide / (0.05 + near * 0.3)).powi(2)).exp() * (wave * 0.5 + 0.5).powi(2);
                let base = mix(water[0], water[1], near.powf(0.7));
                mix(mix(base, sky[1], (wave * 0.5 + 0.5) * 0.16 * (1. - near)), sun, road * (0.85 - near * 0.4))
            };
            if raw {
                let grey = color[0] * 0.3 + color[1] * 0.59 + color[2] * 0.11;
                color = color.map(|c| 96. + (grey + (c - grey) * 0.12 - 96.) * 0.5);
            }
            // A grain finer than the steps of the colours, or the sky would show bands.
            let grain = ((x * 7919 + y * 104_729) % 97) as f32 / 97. - 0.5;
            pixels.extend(color.map(|c| (c + grain).round().clamp(0., 255.) as u8));
            pixels.push(255);
        }
    }
    Image::new(w, h, pixels).expect("as many pixels as the size says")
}

/// The theme of the page: a deep blue with a light of its own.
pub fn theme() -> Theme {
    Theme {
        background: rgb(0x0b0d17),
        surface: rgb(0x151827),
        border: rgb(0x2a2f45),
        hover: rgb(0x20243a),
        text: rgb(0xf3f4fa),
        muted: rgb(0x949bb5),
        accent: rgb(0x7c8cff),
        on_accent: rgb(0x0a0d22),
        focus: rgb(0x8ea2ff),
        ..Theme::dark()
    }
}

/// A picture that fills its box and has these corners.
fn picture(id: ImageId, corners: Corners) -> El {
    img(id).object_fit(Fit::Cover).size_full().rounded_corners(corners)
}

/// The song that plays: in the closed pill and in the open one.
fn music(theme: &Theme) -> El {
    let bars = |high: [f32; 4]| {
        let bar = move |h: f32| div().w(3.).h(h).rounded(1.5).bg(rgb(0x3ddc97));
        div().flex_row().items_center().gap(2.5).h(16.).children(high.map(bar)).flex_shrink_0()
    };
    let face = div()
        .flex_row()
        .items_center()
        .gap(10.)
        .child(bars([6., 14., 9., 12.]))
        .child(text("Tide tables").font_weight(600).whitespace_nowrap());
    let names = div()
        .flex_col()
        .flex_1()
        .gap(2.)
        .child(text("Tide tables").text_size(16.).font_weight(650))
        .child(text("The Harbour Lights").text_size(13.).text_color(theme.muted));
    let cover = div().size(52.).rounded(12.).flex_shrink_0().bg_gradient(140., rgb(0xff9e6d), rgb(0x2b2a6b));
    let head = div().flex_row().items_center().gap(14.).child(cover).child(names).child(bars([8., 14., 6., 11.]));
    let buttons = div()
        .flex_row()
        .justify_center()
        .gap(10.)
        .child(theme.button("Back"))
        .child(theme.primary_button("Pause"))
        .child(theme.button("Next"));
    let more = div().w(330.).p(18.).flex_col().gap(16.).child(head).child(theme.progress(0.42).w_full()).child(buttons);
    theme.island(face, more, false, |_, _| {}).access_label("Music")
}

fn titled(theme: &Theme, title: &str, what: &str, el: El) -> El {
    let words = div()
        .flex_col()
        .gap(3.)
        .child(text(title).text_size(17.).font_weight(650).text_color(theme.text))
        .child(text(what).text_size(13.).text_color(theme.muted));
    div().flex_col().gap(14.).min_w_0().child(words).child(el)
}

/// A card that opens to the story of a sea.
fn story(theme: &Theme, sea: &'static Sea, id: ImageId) -> El {
    let open = Value::new(false);
    let cover = move || {
        let name = text(sea.name).text_size(17.).font_weight(650).text_color(rgb(0xffffff));
        div().relative().child(picture(id, Corners::all(16.))).child(div().absolute().left(16.).bottom(13.).child(name))
    };
    let page = {
        let (theme, open) = (theme.clone(), open.clone());
        move || {
            let open = open.clone();
            let done = theme.button("Done").on_click(move |ui, _| open.set(ui, false));
            let words = div()
                .flex_col()
                .items_start()
                .gap(14.)
                .p(26.)
                .child(text(sea.name).text_size(27.).font_weight(700))
                .child(text(sea.words).text_size(15.5).line_height(25.).text_color(theme.muted))
                .child(done);
            div()
                .flex_col()
                .child(div().h(380.).flex_shrink_0().child(picture(id, Corners { tl: 16., tr: 16., br: 0., bl: 0. })))
                .child(words)
        }
    };
    theme.opening_card(sea.name, cover, page, &open, |_, _| {}).flex_1().min_w_0().h(150.)
}

/// The buttons that show how things go, over which confetti flies when the work is done.
fn buttons(theme: &Theme, bursts: &Value<usize>) -> El {
    let (work, writes) = (Value::new(Work::Idle), Value::new(false));
    let (state, bursts, light) = (work.clone(), bursts.clone(), writes.clone());
    let waits = organza::Slot::default();
    let timer = waits.clone();
    let publish = theme.work_button(["Publish", "Publishing", "Published", "Try again"], &work, move |ui, _| {
        let Some(id) = timer.get() else { return };
        state.set(ui, Work::Busy);
        light.set(ui, true);
        let (state, bursts, light) = (state.clone(), bursts.clone(), light.clone());
        ui.after(id, Duration::from_millis(2600), move |ui, id| {
            state.set(ui, Work::Done);
            light.set(ui, false);
            bursts.set(ui, bursts.get() + 1);
            ui.after(id, Duration::from_secs(4), move |ui, _| state.set(ui, Work::Idle));
        });
    });
    let delete = theme.hold_button("Hold to delete", |_, _| println!("deleted"));
    let words = div()
        .flex_col()
        .gap(4.)
        .child(text("Three seas, one day").text_size(15.).font_weight(600).text_color(theme.text))
        .child(text("Publish it and wait for the light").text_size(13.).text_color(theme.muted));
    let row = div().slot(&waits).flex_row().items_center().gap(12.).pt(6.).child(publish).child(delete);
    theme.busy_card(div().flex_col().gap(12.).child(words).child(row), &writes)
}

/// Puts all of them on the page.
pub fn page(ui: &mut Ui) {
    let theme = theme();
    let seas: Vec<ImageId> = SEAS.iter().map(|sea| ui.add_image(draw(sea, false))).collect();
    let raw = ui.add_image(draw(&SEAS[0], true));
    let signs: Vec<IconId> = APPS.iter().map(|app| ui.add_icon(Icon::from_svg(app.2).expect("a valid icon"))).collect();
    let bursts = Value::new(0);

    let photo = theme
        .before_after(img(raw).object_fit(Fit::Cover), img(seas[0]).object_fit(Fit::Cover), 0.46, |_, _| {})
        .access_label("The photo before and after its colours were set")
        .w_full()
        .h(244.);
    let stories = SEAS.iter().zip(&seas).map(|(sea, &id)| story(&theme, sea, id));
    let stories = div().flex_row().gap(14.).children(stories.collect::<Vec<_>>());
    let left = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap(24.)
        .child(titled(&theme, "Before and after", "Drag the line, or use the arrow keys", photo))
        .child(titled(&theme, "Stories", "A card opens to its page from where it stands", stories));

    let date = div()
        .flex_row()
        .justify_between()
        .child(theme.wheel_picker(&DAYS, 30, |_, _| {}).access_label("Day").w(72.))
        .child(theme.wheel_picker(&MONTHS, 11, |_, _| {}).access_label("Month").w(140.))
        .child(theme.wheel_picker(&YEARS, 1, |_, _| {}).access_label("Year").w(88.));
    let right = div()
        .w(332.)
        .flex_shrink_0()
        .flex_col()
        .gap(24.)
        .child(titled(&theme, "A date on three drums", "Drag, use the wheel or press one", theme.card().child(date)))
        .child(titled(
            &theme,
            "Work and danger",
            "One shows how it goes, the other wants to be held",
            buttons(&theme, &bursts),
        ));

    let news =
        ["Tide 4.2 m at 18:40", "Wind south-west, 3", "Water 14 °C", "Harbour open until 23:00", "Next ferry 19:15"];
    let news = news.map(|words| text(words).text_size(13.5).text_color(theme.muted).whitespace_nowrap());
    let apps = APPS.iter().zip(signs).map(|(&(name, [from, to], _), sign)| {
        let sign = icon(sign).size(24.).text_color(rgb(0xffffff));
        let tile = div().rounded(12.).bg_gradient(160., rgb(from), rgb(to)).flex().items_center().justify_center();
        (name, tile.child(sign))
    });
    let bar = theme.launch_bar(apps, |_, app| println!("open {}", APPS[app].0));

    let content = div()
        .size_full()
        .relative()
        .bg(theme.background)
        .flex_col()
        .px(44.)
        .pt(74.)
        .pb(18.)
        .gap(20.)
        .child(theme.endless_row(news, 36.))
        .child(div().flex_1().flex_row().gap(40.).child(left).child(right))
        .child(div().flex_row().justify_center().child(bar))
        .child(div().absolute().top(18.).left(0.).right(0.).flex_col().child(music(&theme)));
    ui.append(ui.root(), theme.confetti(content, &bursts));
}

fn main() {
    let options = WindowOptions { title: "Motion".into(), width: 1000., height: 780., ..Default::default() };
    run(options, |ui| {
        page(ui);
        Box::new(())
    })
}
