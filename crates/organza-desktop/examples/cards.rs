//! Nineteen small cards of a dashboard that move: a ride, a dial, a voice message, a heart rate and more. Each is a function of
//! its own that takes a theme and the icons, so that one can be copied into an app.
//! Run with `cargo run --release -p organza-desktop --example cards`. With `-- OUT.rgb` it shows no window: it moves a
//! pointer over the page by itself and writes the frames, 60 a second, as raw RGB pictures of 1920 by 1080, which
//! `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb cards.mp4` makes a film of. `-- OUT.rgb dark` has the
//! dark theme, as has the window with `dark` alone.

use std::cell::Cell;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Color, Curve, El, FONT_SEMIBOLD, Fit, Icon, IconId, Image, ImageId, NodeId, Rect, Slot, Timing, Ui, WindowOptions,
    div, icon, icons, img, point, rgb, text,
};
use organza_widgets::{CalendarOptions, Date, RoutePlan, Theme, Tone, Value};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1280., 720.);

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let is_dark = words.iter().any(|word| word == "dark");
    let theme = if is_dark { dark() } else { light() };
    let options = WindowOptions { title: "Cards".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = words.iter().find(|word| *word != "dark") {
        return film::write(path, &options, &theme).expect("a film");
    }
    organza_desktop::run(options, move |ui| {
        page(ui, &theme);
        Box::new(())
    })
}

fn light() -> Theme {
    Theme {
        background: rgb(0xeeece6),
        border: rgb(0xd9d5cb),
        text: rgb(0x1c1a17),
        muted: rgb(0x7d776b),
        accent: rgb(0x1c1a17),
        hover: rgb(0xf5f3ee),
        pressed: rgb(0xebe8e0),
        focus: rgb(0xf4511e),
        radius: 12.,
        text_size: 14.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x12110f),
        surface: rgb(0x201e1b),
        border: rgb(0x3d3933),
        text: rgb(0xf5f2ea),
        muted: rgb(0x9b9488),
        accent: rgb(0xf5f2ea),
        on_accent: rgb(0x1c1a17),
        hover: rgb(0x2a2723),
        pressed: rgb(0x35312b),
        focus: rgb(0xff7043),
        radius: 12.,
        text_size: 14.,
        ..Theme::dark()
    }
}

/// The theme with the strong colour in place of the ink, for the one thing on a card that the eye should find.
fn vivid(t: &Theme) -> Theme {
    Theme { accent: t.focus, on_accent: Color::WHITE, ..t.clone() }
}

/// The icons and the pictures that the cards need.
struct Kit {
    net: IconId,
    moon: IconId,
    plane: IconId,
    bell: IconId,
    sound: IconId,
    sun: IconId,
    heart: IconId,
    plus: IconId,
    bold: IconId,
    italic: IconId,
    underline: IconId,
    list: IconId,
    photos: [ImageId; 4],
    faces: [ImageId; 4],
}

impl Kit {
    fn new(ui: &mut Ui) -> Kit {
        let mut add = |shape: &str| {
            let stroke =
                r#"fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#;
            let svg = if shape.starts_with("<svg") {
                shape.to_string()
            } else {
                format!(r#"<svg viewBox="0 0 24 24">{}</svg>"#, shape.replace("LINE", stroke))
            };
            ui.add_icon(Icon::from_svg(&svg).expect("a valid icon"))
        };
        Kit {
            net: add(icons::WIFI),
            moon: add(r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.500z"/>"#),
            plane: add(
                r#"<path d="M22 12c0-1-1-1.7-2.2-1.700H15L9.5 2.500H7.300L9.8 10.300H5.500L3.7 8H2l1.2 4L2 16h1.700l1.8-2.300h4.300L7.3 21.500h2.200L15 13.700h4.800C21 13.7 22 13 22 12z"/>"#,
            ),
            bell: add(
                r#"<path LINE d="M6 16.500V11a6 6 0 0 1 12 0v5.500l1.5 2h-15z"/><path LINE d="M10.5 21.500h3"/>"#,
            ),
            sound: add(
                r#"<path d="M3 9.500h3.500L12 5v14l-5.5-4.500H3z"/><path LINE d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11"/>"#,
            ),
            sun: add(
                r#"<circle cx="12" cy="12" r="4.2"/><path LINE d="M12 2.500v2M12 19.500v2M2.5 12h2M19.5 12h2M5.3 5.300l1.4 1.400M17.3 17.300l1.4 1.400M5.3 18.700l1.4-1.400M17.3 6.700l1.4-1.4"/>"#,
            ),
            heart: add(icons::HEART),
            plus: add(icons::PLUS),
            bold: add(
                r#"<path LINE d="M7 4.500h5.500a3.7 3.7 0 0 1 0 7.500H7zM7 12h6.500a3.7 3.7 0 0 1 0 7.500H7z"/>"#,
            ),
            italic: add(r#"<path LINE d="M10 4.500h7M7 19.500h7M13.5 4.500l-3 15"/>"#),
            underline: add(r#"<path LINE d="M7 4v7a5 5 0 0 0 10 0V4M6 20.500h12"/>"#),
            list: add(r#"<path LINE d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>"#),
            photos: [0, 1, 2, 3].map(|k| ui.add_image(landscape(k))),
            faces: [0, 1, 2, 3].map(|k| ui.add_image(portrait(k))),
        }
    }
}

/// A picture of hills under a sun, drawn from a few numbers.
fn landscape(k: usize) -> Image {
    const SKIES: [[u32; 3]; 4] = [
        [0xffd9a0, 0xff8a5c, 0x7a3b52],
        [0xbfe3ff, 0x6fb1e8, 0x1f4e6b],
        [0xf9c6d3, 0xc58bd6, 0x43306e],
        [0xe9f2c4, 0x8fc98a, 0x1f5a45],
    ];
    const W: usize = 160;
    const H: usize = 200;
    let [high, low, hill] = SKIES[k].map(rgb);
    let seed = k as f32 * 1.7;
    let sun = (W as f32 * (0.3 + 0.1 * k as f32), H as f32 * 0.36, 17.);
    let mut pixels = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            let (fx, fy) = (x as f32, y as f32);
            let mut color = high.lerp(low, (fy / (0.75 * H as f32)).min(1.));
            let away = ((fx - sun.0).powi(2) + (fy - sun.1).powi(2)).sqrt();
            color = color.lerp(Color::WHITE, (sun.2 + 0.5 - away).clamp(0., 1.) * 0.9);
            color = color.lerp(Color::WHITE, (1. - away / 70.).max(0.) * 0.25);
            for ridge in 0..3 {
                let deep = ridge as f32;
                let wave = ((fx * (0.021 + 0.012 * deep) + seed + deep * 2.1).sin() * 14.)
                    + ((fx * 0.06 + seed * 3. + deep).sin() * (5. - deep));
                let top = H as f32 * (0.56 + 0.14 * deep) + wave;
                color = color.lerp(low.lerp(hill, 0.4 + 0.3 * deep), (fy - top + 0.5).clamp(0., 1.));
            }
            pixels.extend([color.r, color.g, color.b, 1.].map(|v| (v * 255.).round() as u8));
        }
    }
    Image::new(W as u32, H as u32, pixels).expect("a picture")
}

/// Somebody with hair and a shirt, drawn from a few circles.
fn portrait(k: usize) -> Image {
    // The wall, the shirt, the skin and the hair, and how far the hair comes down.
    const PEOPLE: [([u32; 4], f32); 4] = [
        ([0xffc9b0, 0x2f5d62, 0xf0b88f, 0x3a2318], 1.),
        ([0xb9dcc6, 0xe8743b, 0x8a5a3c, 0x1b1512], 0.),
        ([0xf6dd94, 0x5b4a8a, 0xf6d0b1, 0xb5532a], 1.),
        ([0xc3cbee, 0x24324a, 0xc98d62, 0x4a4540], 0.),
    ];
    const SIDE: usize = 96;
    let (inks, long) = PEOPLE[k];
    let [wall, shirt, skin, hair] = inks.map(rgb);
    let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
    for i in 0..SIDE * SIDE {
        let (x, y) = ((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5);
        // How much of the pixel is in the ellipse.
        let within = |cx: f32, cy: f32, rx: f32, ry: f32| {
            let away = ((x - cx) / rx).hypot((y - cy) / ry);
            ((1. - away) * rx.min(ry) + 0.5).clamp(0., 1.)
        };
        let color = wall
            .lerp(hair, within(48., 46., 23., 25. + 14. * long) * long)
            .lerp(skin, within(48., 66., 8., 14.))
            .lerp(shirt, within(48., 100., 34., 27.))
            .lerp(hair, within(48., 37., 20., 20.))
            .lerp(skin, within(48., 47., 16.5, 19.))
            .lerp(hair, within(48. - 9. * long, 27., 21., 10.));
        pixels.extend([color.r, color.g, color.b, 1.].map(|v| (v * 255.).round() as u8));
    }
    Image::new(SIDE as u32, SIDE as u32, pixels).expect("a picture")
}

/// Calls `f` every `wait` as long as `el` is on the page, and as soon as it is.
fn every(el: El, wait: Duration, f: impl FnMut(&mut Ui) + 'static) -> El {
    fn again(ui: &mut Ui, id: NodeId, wait: Duration, mut f: impl FnMut(&mut Ui) + 'static) {
        f(ui);
        ui.after(id, wait, move |ui, id| again(ui, id, wait, f));
    }
    let mut f = Some(f);
    el.animate(Duration::ZERO, move |ui, id, _| {
        if let Some(f) = f.take() {
            again(ui, id, wait, f);
        }
    })
}

/// Has the text in `slot` say `words`.
fn say(ui: &mut Ui, slot: &Slot, words: &str) {
    if let Some(id) = slot.get().filter(|&id| ui.text(id) != Some(words)) {
        ui.set_text(id, words);
    }
}

fn title(t: &Theme, words: &str) -> El {
    text(words).text_size(t.text_size).font_weight(FONT_SEMIBOLD).text_color(t.text).whitespace_nowrap()
}

fn note(t: &Theme, words: &str) -> El {
    text(words).text_size(t.text_size * 0.88).text_color(t.muted).whitespace_nowrap()
}

fn row() -> El {
    div().flex_row().items_center().min_w_0()
}

fn ends(left: El, right: El) -> El {
    row().justify_between().gap(12.).child(left).child(right)
}

fn ride(t: &Theme, _: &Kit) -> El {
    let p = point;
    let mut streets: Vec<(Vec<_>, f32)> = Vec::new();
    for i in -5..12 {
        let at = i as f32 * 62.;
        streets.push((vec![p(at, -900.), p(at + 40., 500.)], if i % 3 == 0 { 16. } else { 9. }));
        streets.push((vec![p(-500., at - 300.), p(900., at - 340.)], if i % 4 == 0 { 16. } else { 9. }));
    }
    let plan = RoutePlan {
        streets,
        parks: vec![Rect::new(76., -150., 100., 96.), Rect::new(-120., -330., 90., 40.)],
        water: vec![(vec![p(-420., -90.), p(-180., -250.), p(60., -262.), p(300., -420.), p(700., -430.)], 34.)],
        route: vec![p(28., 60.), p(22., -128.), p(204., -133.), p(192., -375.), p(320., -379.), p(312., -640.)],
    };
    const SIGNS: [(&str, &str); 3] =
        [("Right on Mill Road", "in 180 m"), ("Left on Park Lane", "in 240 m"), ("Your door", "on the right")];
    let (place, next, far) = (Value::new(0.04), Slot::default(), Slot::default());
    let left = Value::new(9.);
    let words = div().flex_col().gap(2.).child(title(t, SIGNS[0].0).slot(&next)).child(note(t, SIGNS[0].1).slot(&far));
    let minutes = row()
        .items_baseline()
        .gap(4.)
        .child(t.rolling_number(&left, |n| format!("{n}")).text_size(24.).font_weight(FONT_SEMIBOLD).text_color(t.text))
        .child(note(t, "min"));
    // It lies up to the edges of the card, where it fades out.
    let map = vivid(t).route_map(plan, &place).h(174.).access_label("The ride home").style(|s| {
        let out = LengthPercentageAuto::Length(-12.);
        (s.margin.left, s.margin.right, s.margin.top) = (out, out, out);
        s.size.width = Dimension::Auto;
    });
    let card = t.soft_card().child(map).child(ends(words, minutes));
    let at = Cell::new(0.04f32);
    every(card, Duration::from_millis(33), move |ui| {
        let now = if at.get() >= 1. { 0. } else { (at.get() + 0.0016).min(1.) };
        at.set(now);
        place.set(ui, now);
        left.set(ui, f64::from(((1. - now) * 9.).ceil()));
        let sign = SIGNS[usize::from(now > 0.22) + usize::from(now > 0.62)];
        say(ui, &next, sign.0);
        say(ui, &far, sign.1);
    })
}

fn tabs(t: &Theme, _: &Kit) -> El {
    t.soft_card().p(8.).child(t.segmented(&["Rooms", "Guests", "Bills"], 0, |_, _| {}).bg(Color::TRANSPARENT))
}

fn storage(t: &Theme, _: &Kit) -> El {
    let (share, percent) = (Value::new(0.72), Value::new(72.));
    let used = Slot::default();
    let number = t.rolling_number(&percent, |n| format!("{n}%")).text_size(17.).font_weight(FONT_SEMIBOLD);
    let ring = vivid(t).progress_ring(&share).size(84.).access_label("Disk in use").child(number.text_color(t.text));
    let words = div()
        .flex_col()
        .gap(4.)
        .items_start()
        .child(title(t, "Disk"))
        .child(note(t, "144 of 200 GB").slot(&used))
        .child(t.button("Clean up").rounded_full().px(12.).py(4.).on_click(move |ui, _| {
            let to = if share.get() > 0.5 { 38. } else { 72. };
            share.set(ui, to / 100.);
            percent.set(ui, f64::from(to));
            say(ui, &used, &format!("{} of 200 GB", to * 2.));
        }));
    t.soft_card().flex_row().items_center().gap(20.).child(ring).child(words)
}

fn pages(t: &Theme, _: &Kit) -> El {
    t.soft_card().p(10.).flex_row().justify_center().child(t.pagination(1, 5, |_, _| {}))
}

fn photos(t: &Theme, kit: &Kit) -> El {
    const TILTS: [f32; 4] = [-5., 3., -2., 6.];
    let (surface, all) = (t.surface, kit.photos);
    let photo = move |k: usize| {
        let over = LengthPercentageAuto::Length(if k > 0 { -22. } else { 0. });
        div()
            .flex_shrink_0()
            .w(58.)
            .h(72.)
            .p(3.)
            .rounded(12.)
            .bg(surface)
            .shadow(Color::BLACK.opacity(0.18), point(0., 3.), 8., 0.)
            .style(move |s| s.margin.left = over)
            .rotate(TILTS[k])
            .transition(Timing::spring(Duration::from_millis(380), 0.4))
            .enter_from(|p| (p.opacity, p.transform.scale) = (0., 0.5))
            .hover_translate(0., -8.)
            .child(img(all[k]).object_fit(Fit::Cover).rounded(9.).size_full())
    };
    let (pile, count) = (Slot::default(), Cell::new(3));
    let add = t.icon_button(kit.plus, "Add a photo").size(44.).rounded_full().bg(t.pressed).on_click({
        let pile = pile.clone();
        move |ui, _| {
            let Some(pile) = pile.get() else { return };
            if count.get() == all.len() {
                ui.remove(ui.children(pile)[3]);
                return count.set(3);
            }
            ui.append(pile, photo(count.replace(count.get() + 1)));
        }
    });
    let pile = row().slot(&pile).children((0..3).map(photo));
    t.soft_card().py(16.).child(ends(pile, add))
}

fn sales(t: &Theme, _: &Kit) -> El {
    let days = |k: usize| -> Vec<f32> {
        let day = |i: usize| {
            let (x, k) = (i as f32, k as f32);
            let week = 1. - ((x + 3. * k) % 7. - 3.).abs() / 3.6;
            (week * (0.5 + 0.5 * (x * 0.19 + 2. * k).sin().abs()) + 0.12 * (x * 5.1 + k).sin()).max(0.)
        };
        (0..35).map(day).collect()
    };
    let (grown, values) = (Value::new(24.), Value::new(days(0)));
    let shown = values.clone();
    let number = t.rolling_number(&grown, |n| format!("+{n}%")).text_size(26.).font_weight(FONT_SEMIBOLD);
    let choice = t.segmented(&["May", "June"], 0, move |ui, k| {
        grown.set(ui, [24., 31.][k]);
        values.set(ui, days(k));
    });
    let columns = vivid(t).dot_columns(&shown, 21..28).access_label("Sales on each day of five weeks");
    let words = div().flex_col().child(note(t, "Sales")).child(number.text_color(t.text));
    t.soft_card().child(ends(words, choice)).child(columns)
}

fn voice(t: &Theme, _: &Kit) -> El {
    const LONG: f32 = 6.;
    let loud = |i: usize| {
        let x = i as f32 / 120.;
        let word = (x * 17.).sin().abs() * (x * std::f32::consts::PI).sin().powf(0.4);
        (word * (0.45 + 0.55 * (i as f32 * 2.4).sin().abs())).clamp(0.05, 1.)
    };
    let (place, plays, clock) = (Value::new(0.), Value::new(false), Value::new(0.));
    let node = Slot::default();
    let run = {
        let (place, plays, clock, node) = (place.clone(), plays.clone(), clock.clone(), node.clone());
        move |ui: &mut Ui| {
            let Some(node) = node.get() else { return };
            if !plays.get() {
                return ui.stop_animation(node);
            }
            let from = if place.get() >= 1. { 0. } else { place.get() };
            let time = Duration::from_secs_f32((LONG * (1. - from)).max(0.01));
            let (place, plays, clock) = (place.clone(), plays.clone(), clock.clone());
            ui.animate(node, Timing::ease(time, Curve::Linear), move |ui, _, t| {
                let now = from + (1. - from) * t;
                place.set(ui, now);
                clock.set(ui, f64::from((now * LONG).floor()));
                if t >= 1. {
                    plays.set(ui, false);
                }
            });
        }
    };
    let (seek, seconds) = (run.clone(), clock.clone());
    let wave = vivid(t).waveform((0..120).map(loud), &place, move |ui, at| {
        seconds.set(ui, f64::from((at * LONG).floor()));
        seek(ui);
    });
    let time = t.rolling_number(&clock, |n| format!("0:{n:02}")).text_size(12.5).text_color(t.muted);
    let words = div()
        .slot(&node)
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap(4.)
        .child(ends(title(t, "Ada, just now"), time))
        .child(wave.h(28.).access_label("Place in the message"));
    let button = vivid(t).play_button("Play", &plays, move |ui, _| run(ui));
    t.soft_card().flex_row().items_center().gap(14.).p(16.).child(button).child(words)
}

fn heating(t: &Theme, _: &Kit) -> El {
    let warm = Slot::default();
    let number = title(t, "21.0°").text_size(30.).tabular_numbers().slot(&warm);
    let dial = vivid(t).dial(21., 14. ..=28., 0.5, move |ui, to| say(ui, &warm, &format!("{to:.1}°")));
    let dial = dial.access_label("Heating in the kitchen").child(number).child(note(t, "Kitchen"));
    // The scale is open at its foot, where the card goes on.
    t.soft_card().items_center().child(div().h(154.).child(dial.size(180.)))
}

fn left(t: &Theme, _: &Kit) -> El {
    let time = Duration::from_secs(2 * 3600 + 14 * 60 + 8);
    t.soft_card().p(14.).items_center().child(t.countdown(time, |_| {}))
}

fn team(t: &Theme, kit: &Kit) -> El {
    const TEAM: [&str; 7] = ["Ada Byron", "Bo Lind", "Cleo Ray", "Dan Oz", "Eve Sun", "Finn Ek", "Gia Moss"];
    let people: Vec<_> = TEAM.iter().enumerate().map(|(k, &name)| (name, kit.faces.get(k).copied())).collect();
    t.soft_card().p(14.).child(ends(t.avatar_group(&people, 4), t.button("Invite").rounded_full()))
}

fn week(t: &Theme, _: &Kit) -> El {
    let first = Date::new(2027, 6, 7).expect("a day");
    let options = CalendarOptions { today: Some(first.plus_days(1)), ..Default::default() };
    let days = vivid(t).day_strip(first, 5, 2, &options, |_, _| {});
    t.soft_card().p(16.).child(ends(title(t, "June"), note(t, "Table for two"))).child(days)
}

fn room(t: &Theme, kit: &Kit) -> El {
    let toggle = |picture, name, on| t.round_toggle(picture, name, on, |_, _| {});
    let pair = |a: El, b: El| div().flex_col().gap(12.).child(a).child(b);
    let toggles = row()
        .gap(12.)
        .child(pair(toggle(kit.net, "Network", true), toggle(kit.plane, "Flight mode", false)))
        .child(pair(toggle(kit.bell, "Bell", false), toggle(kit.moon, "Night", true)));
    let levels = row()
        .gap(12.)
        .child(t.level(kit.sound, 0.3, |_, _| {}).h(116.).access_label("Volume"))
        .child(vivid(t).level(kit.sun, 0.7, |_, _| {}).h(116.).access_label("Light"));
    t.soft_card().child(ends(toggles, levels))
}

fn heart(t: &Theme, kit: &Kit) -> El {
    /// How far the line is from its rest at the share `x` of a beat.
    fn beat(x: f32) -> f32 {
        [(0.18, 0.03, 0.14), (0.3, 0.012, -0.16), (0.335, 0.014, 1.), (0.375, 0.014, -0.34), (0.56, 0.05, 0.24)]
            .iter()
            .map(|(at, wide, high)| high * (-((x - at) / wide).powi(2)).exp())
            .sum()
    }
    let (line, rate, sign) = (vivid(t).pulse_line(150, -0.5..=1.1), Value::new(68.), Slot::default());
    let number = t.rolling_number(&rate, |n| format!("{n}")).text_size(26.).font_weight(FONT_SEMIBOLD);
    let words = row().items_baseline().gap(5.).child(number.text_color(t.text)).child(note(t, "bpm"));
    let head = row()
        .gap(8.)
        .child(icon(kit.heart).size(18.).text_color(t.focus).slot(&sign).transition(Duration::from_millis(140)))
        .child(title(t, "Heart rate"));
    let trace = div().flex_1().min_w_0().child(line.el().access_label("The beats of the last five seconds"));
    let card = t.soft_card().gap(4.).child(head).child(row().gap(14.).child(words).child(trace));
    let (step, beats) = (Cell::new(0), Cell::new(0usize));
    every(card, Duration::from_millis(33), move |ui| {
        const BEAT: u32 = 27;
        line.push(ui, beat(step.get() as f32 / BEAT as f32));
        step.set((step.get() + 1) % BEAT);
        if let (Some(sign), 8 | 13) = (sign.get(), step.get()) {
            let scale = if step.get() == 8 { 1.25 } else { 1. };
            ui.set_paint(sign, |p| p.transform.scale = scale);
        }
        if step.get() == 0 {
            beats.set(beats.get() + 1);
            rate.set(ui, [68., 69., 71., 70., 67.][beats.get() / 2 % 5]);
        }
    })
}

fn upload(t: &Theme, _: &Kit) -> El {
    let (done, runs) = (Value::new(0.36), Value::new(true));
    let (percent, files) = (Slot::default(), Slot::default());
    let bar = vivid(t).progress(&done).w_full().access_label("Sending the photos");
    let button = t.play_button("Send", &runs, |_, _| {}).size(36.);
    let words = div()
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap(8.)
        .child(ends(title(t, "Sending photos"), note(t, "36%").tabular_numbers().slot(&percent)))
        .child(bar)
        .child(note(t, "9 of 25 files").slot(&files));
    let card = t.soft_card().flex_row().items_center().gap(16.).p(18.).child(words).child(button);
    every(card, Duration::from_millis(50), move |ui| {
        if !runs.get() {
            return;
        }
        let now = if done.get() >= 1. { 0. } else { (done.get() + 0.004).min(1.) };
        done.set(ui, now);
        say(ui, &percent, &format!("{:.0}%", now * 100.));
        say(ui, &files, &format!("{} of 25 files", (now * 25.) as u32));
    })
}

fn readers(t: &Theme, _: &Kit) -> El {
    let course = |k: usize| -> Vec<f32> {
        let k = k as f32;
        let at = |i: usize| {
            let x = i as f32;
            x * (0.5 + 0.12 * k) + 2.6 * (x * (0.9 - 0.2 * k) + k).sin() + 1.4 * (x * 2.3 + 2. * k).cos()
        };
        (0..16).map(at).collect()
    };
    let (count, line) = (Value::new(1240.), Value::new(course(0)));
    let shown = line.clone();
    let number = t
        .rolling_number(&count, |n| format!("{},{:03}", (n / 1000.).floor(), n % 1000.))
        .text_size(26.)
        .font_weight(FONT_SEMIBOLD)
        .text_color(t.text);
    let choice = t.segmented(&["7 d", "14 d", "30 d"], 0, move |ui, k| {
        count.set(ui, [1240., 2875., 6310.][k]);
        line.set(ui, course(k));
    });
    let words = div().flex_col().child(note(t, "Readers")).child(number);
    t.soft_card()
        .child(ends(words, t.badge("+12.5%", Tone::Success)))
        .child(vivid(t).sparkline(&shown).access_label("Readers, rising"))
        .child(choice)
}

fn flight(t: &Theme, kit: &Kit) -> El {
    let (place, minutes) = (Value::new(0.34), Value::new(135.));
    let town = |code: &str, name: &str| div().flex_col().child(title(t, code)).child(note(t, name));
    let time = row()
        .gap(4.)
        .child(t.rolling_number(&minutes, |n| format!("{n}")).text_size(12.5).text_color(t.muted))
        .child(note(t, "min left"));
    let way = vivid(t).journey(&place, icon(kit.plane).size(20.)).access_label("The flight");
    let card = t
        .soft_card()
        .gap(2.)
        .p(18.)
        .child(way)
        .child(ends(town("GYD", "Baku"), time).child(town("IST", "Istanbul").items_end()));
    every(card, Duration::from_millis(33), move |ui| {
        let now = if place.get() >= 1. { 0. } else { (place.get() + 0.0008).min(1.) };
        place.set(ui, now);
        minutes.set(ui, f64::from(((1. - now) * 205.).round()));
    })
}

fn letters(t: &Theme, kit: &Kit) -> El {
    let toggle = |picture, name, on| t.icon_toggle(picture, name, on, |_, _| {}).rounded(10.);
    let bar = row()
        .justify_between()
        .child(toggle(kit.bold, "Bold", true))
        .child(toggle(kit.italic, "Italic", false))
        .child(toggle(kit.underline, "Underlined", false))
        .child(t.divider())
        .child(toggle(kit.list, "List", false))
        .child(t.select(&["14 px", "16 px", "20 px"], 0, |_, _| {}).w(92.));
    t.soft_card().p(10.).child(bar)
}

fn focus(t: &Theme, _: &Kit) -> El {
    const DAYS: [(&str, f32); 7] =
        [("Mo", 170.), ("Tu", 215.), ("We", 250.), ("Th", 160.), ("Fr", 95.), ("Sa", 140.), ("Su", 60.)];
    let time = Value::new(250.);
    let shown = time.clone();
    let words = |n: f64| format!("{} h {:02} min", (n / 60.).floor(), n % 60.);
    let number = t.rolling_number(&shown, words).text_size(22.).font_weight(FONT_SEMIBOLD).text_color(t.text);
    let bars = vivid(t).pick_bars(&DAYS, 2, move |ui, k| time.set(ui, f64::from(DAYS[k].1)));
    t.soft_card()
        .child(div().flex_col().child(note(t, "Time without a phone")).child(number))
        .child(bars.access_label("The days of the week"))
}

fn hello(t: &Theme, _: &Kit) -> (El, organza_widgets::Eyes) {
    let eyes = t.eyes();
    let again = eyes.clone();
    let button = t
        .primary_button("Say hello")
        .gap(12.)
        .h(52.)
        .rounded_full()
        .child(eyes.el())
        .on_click(move |ui, _| again.blink(ui));
    (button, eyes)
}

fn page(ui: &mut Ui, t: &Theme) {
    let kit = Kit::new(ui);
    let (hello, eyes) = hello(t, &kit);
    // In a window with no room for four columns the last ones go below, and the page scrolls.
    let column = |cards: Vec<El>| {
        div().flex_shrink_0().w(291.).min_h(SIZE.1 as f32 - 56.).flex_col().justify_between().children(cards)
    };
    let on = |card: fn(&Theme, &Kit) -> El| card(t, &kit);
    let page = div()
        .size_full()
        .flex_row()
        .flex_wrap()
        .overflow_y_scroll()
        .gap(20.)
        .p(28.)
        .bg(t.background)
        .child(column(vec![on(ride), on(tabs), on(storage), on(pages), on(photos)]))
        .child(column(vec![on(sales), on(voice), on(heating), on(left), on(team)]))
        .child(column(vec![on(week), on(room), on(heart), on(upload), hello]))
        .child(column(vec![on(readers), on(flight), on(letters), on(focus)]))
        .on_move(move |ui, _, _| eyes.look(ui));
    ui.append(ui.root(), page);
}

#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Canvas, Color, Event, Point, Slot, WindowOptions, canvas, point};
    use organza_desktop::Headless;
    use organza_widgets::Theme;

    /// The seconds of the film.
    const LONG: f32 = 25.;

    /// What the pointer does when it is there.
    #[derive(Clone, Copy, PartialEq)]
    enum Act {
        Look,
        Press,
        /// Holds what is there and lets it go at the next stop.
        Hold,
    }

    /// Where the pointer goes: the second it gets there, the place, and what it does.
    const STOPS: [(f32, f32, f32, Act); 28] = [
        (0., 760., 700., Act::Look),
        (0.9, 737., 667., Act::Press),
        (1.8, 377., 265., Act::Press),
        (3., 581., 73., Act::Press),
        (4.2, 545., 380., Act::Hold),
        (5.4, 565., 450., Act::Look),
        (6.3, 415., 445., Act::Hold),
        (7.3, 484., 347., Act::Look),
        (8.2, 743., 130., Act::Press),
        (9., 899., 130., Act::Press),
        (9.8, 760., 230., Act::Press),
        (10.4, 696., 294., Act::Press),
        (11., 825., 285., Act::Hold),
        (11.8, 825., 222., Act::Look),
        (12.3, 893., 265., Act::Hold),
        (13.1, 893., 300., Act::Look),
        (13.9, 1189., 203., Act::Press),
        (15.1, 1098., 203., Act::Press),
        (16.1, 1021., 430., Act::Press),
        (16.8, 1030., 610., Act::Press),
        (17.6, 1136., 620., Act::Press),
        (18.4, 906., 564., Act::Press),
        (19.4, 800., 667., Act::Press),
        (20.3, 420., 658., Act::Look),
        (21.2, 194., 460., Act::Press),
        (22.2, 277., 640., Act::Press),
        (22.9, 277., 640., Act::Press),
        (24., 150., 640., Act::Look),
    ];

    /// Writes the frames to the file at `path`, with one and a half device pixels to a logical one.
    pub fn write(out: &str, options: &WindowOptions, theme: &Theme) -> io::Result<()> {
        let hand = Slot::default();
        let mut app = Headless::new(options, 1.5, |ui| {
            super::page(ui, theme);
            let arrow = [point(0., 0.), point(0., 17.), point(4.2, 13.2), point(12., 12.)];
            let arrow = move |c: &mut Canvas| {
                for (grown, ink) in [(1.5, Color::WHITE), (0., Color::BLACK)] {
                    let [tip, foot, notch, wing] = arrow;
                    c.quad([tip, foot, notch, wing], ink);
                    c.polyline(&[tip, foot, notch, wing, tip], 1. + 2. * grown, ink);
                }
            };
            let arrow = canvas(arrow).slot(&hand).absolute().left(0.).top(0.).size(20.).ignore_pointer();
            ui.append(ui.root(), arrow);
            Box::new(())
        })?;
        let mut out = BufWriter::new(File::create(out)?);
        let mut holds = false;
        for frame in 0..(LONG * 60.) as u32 {
            let now = frame as f32 / 60.;
            let next = STOPS.iter().position(|stop| stop.0 > now).unwrap_or(STOPS.len() - 1).max(1);
            let (from, to) = (STOPS[next - 1], STOPS[next]);
            let ease = |t: f32| t * t * (3. - 2. * t);
            let t = ease(((now - from.0) / (to.0 - from.0).min(0.9)).clamp(0., 1.));
            let pos: Point = point(from.1 + (to.1 - from.1) * t, from.2 + (to.2 - from.2) * t);
            app.ui().dispatch(Event::MouseMove { pos });
            if let Some(hand) = hand.get() {
                app.ui().set_paint(hand, |p| p.transform.translate = pos);
            }
            // It does what the stop says in the last frame before the next one begins.
            if frame + 1 == (to.0 * 60.).round() as u32 {
                if holds {
                    app.ui().dispatch(Event::MouseUp { pos });
                }
                holds = to.3 == Act::Hold;
                if to.3 != Act::Look {
                    app.ui().dispatch(Event::MouseDown { pos });
                }
                if to.3 == Act::Press {
                    app.ui().dispatch(Event::MouseUp { pos });
                }
            }
            app.frame();
            for pixel in app.pixels()?.as_chunks::<4>().0 {
                out.write_all(&[pixel[2], pixel[1], pixel[0]])?;
            }
        }
        out.flush()
    }
}
