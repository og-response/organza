//! An album: a wall of photos that open large, a pile of notifications, and a tour that shows a new user around.
//! Run with `cargo run --release -p organza-desktop --example album`. Press a photo, point at the notifications, and press
//! "Show me around". The albums at the side and the search leave some of the photos on the wall.
//! With `-- OUT.rgb` it shows no window: it moves a pointer over the page by itself and writes the frames, 60 a second, as
//! raw RGB pictures of 1920 by 1080, which `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb album.mp4`
//! makes a film of. `-- OUT.rgb dark` has the dark theme, as has the window with `dark` alone.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Color, FONT_SEMIBOLD, Icon, IconId, Image, ImageId, Slot, Ui, View, WindowOptions, div, icons, rgb, text,
};
use organza_widgets::{Notice, NoticePile, Picture, PictureOptions, SidebarItem, Theme, TourOptions, TourStep};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1280., 720.);
/// How long after the start the notifications come.
const NEWS: [Duration; 4] =
    [Duration::from_millis(900), Duration::from_millis(1500), Duration::from_millis(2100), Duration::from_millis(3000)];

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let theme = if words.iter().any(|word| word == "dark") { dark() } else { light() };
    let options = WindowOptions { title: "Album".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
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
        background: rgb(0xedece6),
        border: rgb(0xdcd8cc),
        text: rgb(0x1b1a16),
        muted: rgb(0x7b776c),
        accent: rgb(0x1b1a16),
        hover: rgb(0xf4f2ec),
        pressed: rgb(0xe3e0d6),
        focus: rgb(0xf6511d),
        radius: 12.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x12110e),
        surface: rgb(0x211f1a),
        border: rgb(0x3b382f),
        text: rgb(0xf7f4ec),
        muted: rgb(0xa39e90),
        accent: rgb(0xf7f4ec),
        on_accent: rgb(0x1b1a16),
        hover: rgb(0x2c2a23),
        pressed: rgb(0x3b382f),
        focus: rgb(0xff6a35),
        radius: 12.,
        ..Theme::dark()
    }
}

/// What is on a photo.
#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Hills,
    Sea,
    Night,
    City,
}

/// A photo that the example draws: its name and place, how high it is for its width, the sky from the top down, the sun or
/// the moon with where it stands and how large it is, and the ground from the last to the nearest.
struct Shot {
    name: &'static str,
    note: &'static str,
    high: f32,
    scene: Scene,
    sky: [u32; 2],
    sun: u32,
    at: [f32; 3],
    ground: [u32; 2],
    seed: f32,
}

use Scene::{City, Hills, Night, Sea};

/// The photos, each on a line.
#[rustfmt::skip]
const SHOTS: [Shot; 14] = [
    Shot { name: "Last heat", note: "Gobustan, 14 May", high: 1.25, scene: Hills, sky: [0x4a1a5c, 0xff7a4d], sun: 0xffe0a0, at: [0.52, 0.50, 0.15], ground: [0xb23a5e, 0x1f0a2c], seed: 6.8 },
    Shot { name: "Evening on the Caspian", note: "Bilgah, 2 June", high: 0.68, scene: Sea, sky: [0x274b8f, 0xffc08a], sun: 0xfff1cf, at: [0.62, 0.40, 0.07], ground: [0x5c7fb0, 0x12274d], seed: 1.4 },
    Shot { name: "Tea terraces", note: "Lankaran, 21 April", high: 0.8, scene: Hills, sky: [0x7ed0c0, 0xf6f2c4], sun: 0xfffbe0, at: [0.68, 0.24, 0.08], ground: [0x7cc083, 0x103d33], seed: 5.6 },
    Shot { name: "The town at eleven", note: "Baku, 9 March", high: 1.4, scene: City, sky: [0x070b24, 0x5a3b7d], sun: 0xf6efd9, at: [0.72, 0.18, 0.06], ground: [0x35315f, 0x0a0a1e], seed: 3.2 },
    Shot { name: "Salt flats", note: "Masazir, 30 July", high: 0.72, scene: Sea, sky: [0xf3b3c4, 0xfbe9dc], sun: 0xffffff, at: [0.3, 0.32, 0.06], ground: [0xf0a8b8, 0x8f4a72], seed: 8.1 },
    Shot { name: "Under the stars", note: "Khinalug, 12 August", high: 1.3, scene: Night, sky: [0x030617, 0x2c4f86], sun: 0xf4f7ff, at: [0.3, 0.2, 0.05], ground: [0x23416a, 0x040914], seed: 4.1 },
    Shot { name: "Lavender", note: "Shamakhi, 18 June", high: 0.75, scene: Hills, sky: [0x7f8ff5, 0xf9d3e6], sun: 0xfff6fb, at: [0.26, 0.32, 0.09], ground: [0xa586de, 0x2f1c62], seed: 8.2 },
    Shot { name: "Red canyon", note: "Khizi, 4 October", high: 1.1, scene: Hills, sky: [0xf0a56a, 0xf9e4b7], sun: 0xffffff, at: [0.72, 0.28, 0.1], ground: [0xdc6a3e, 0x54171f], seed: 2.9 },
    Shot { name: "Before the rain", note: "Shuvalan, 27 September", high: 0.66, scene: Sea, sky: [0x3f5663, 0xc7d3cf], sun: 0xf5f2e6, at: [0.44, 0.36, 0.05], ground: [0x7d979b, 0x1b323b], seed: 5.0 },
    Shot { name: "Windows", note: "Baku, 1 December", high: 0.85, scene: City, sky: [0x1a2a6c, 0xf98f6f], sun: 0xffe3b8, at: [0.32, 0.46, 0.1], ground: [0x8a4a72, 0x170f2e], seed: 7.7 },
    Shot { name: "Cold morning", note: "Shahdag, 6 January", high: 1.2, scene: Hills, sky: [0x8fb0cc, 0xf5efe6], sun: 0xffffff, at: [0.7, 0.34, 0.07], ground: [0x9db3c4, 0x24394a], seed: 9.9 },
    Shot { name: "Green dunes", note: "Absheron, 11 May", high: 0.78, scene: Hills, sky: [0xffd86b, 0xfff3cf], sun: 0xffffff, at: [0.5, 0.3, 0.11], ground: [0xa9c65a, 0x274a22], seed: 11.3 },
    Shot { name: "The bay by night", note: "Baku, 31 December", high: 0.7, scene: Night, sky: [0x0a0a2a, 0x7a3f86], sun: 0xfff3da, at: [0.74, 0.26, 0.06], ground: [0x4a2a63, 0x0b0618], seed: 12.6 },
    Shot { name: "A quiet hour", note: "Nabran, 23 July", high: 1.15, scene: Sea, sky: [0x0f6f86, 0xd8f0d8], sun: 0xfffbe6, at: [0.4, 0.34, 0.08], ground: [0x4fb0ab, 0x0b3f4d], seed: 2.2 },
];

type Ink = [f32; 3];

fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    let t = t.clamp(0., 1.);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn parts(color: u32) -> Ink {
    [16, 8, 0].map(|by| (color >> by & 0xff) as f32)
}

/// A number from 0 to 1 that looks random.
fn chance(x: u32, y: u32) -> f32 {
    let n = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65_535.
}

impl Shot {
    fn pixels(&self) -> (u32, u32) {
        (840, (840. * self.high) as u32)
    }

    /// The colour of the point `u`, `v` of the photo, each from 0 to 1, whose pixels are `px` high.
    fn ink(&self, u: f32, v: f32, px: f32) -> Ink {
        let ([top, low], [far, near], sun) = (self.sky.map(parts), self.ground.map(parts), parts(self.sun));
        let [sx, sy, r] = self.at;
        let away = |v: f32| ((u - sx) / self.high).hypot(v - sy);
        let mut color = mix(top, low, v / 0.7);
        if matches!(self.scene, Night | City) {
            let (cx, cy) = ((u * 150.) as u32, (v * 150. * self.high) as u32);
            let (dx, dy) = ((u * 150.).fract() - 0.5, (v * 150. * self.high).fract() - 0.5);
            if chance(cx + self.seed as u32 * 97, cy) > 0.985 {
                let bright = chance(cy, cx) * (1. - v / 0.6).max(0.);
                color = mix(color, [255.; 3], bright * (1. - dx.hypot(dy) * 2.4).max(0.));
            }
        }
        color = mix(color, sun, 0.55 * (-(away(v) - r).max(0.) * 7.).exp());
        color = mix(color, sun, (r - away(v)) / px + 0.5);
        match self.scene {
            Hills | Night => {
                const HILLS: usize = 6;
                for i in 0..HILLS {
                    let t = i as f32 / (HILLS - 1) as f32;
                    let phase = self.seed * (1. + i as f32 * 1.9);
                    let wave = (u * (3.1 + t * 1.7) + phase).sin() * 0.05
                        + (u * (8.3 - t * 2.) + phase * 2.3).sin() * 0.018
                        + (u * 21. + phase * 4.1).sin() * 0.004;
                    let edge = 0.55 + t * 0.33 + wave * (0.6 + t * 0.7);
                    // Air lies between the hills, so each one is paler at its foot.
                    let hill = mix(far, near, t.powf(0.8));
                    let hill = mix(hill, low, 0.3 * (1. - t) + ((v - edge) * 1.7).min(0.34) * (1. - t * 0.7));
                    color = mix(color, hill, (v - edge) / px + 0.5);
                }
            }
            Sea => {
                let shore = 0.56;
                if v > shore {
                    let deep = (v - shore) / (1. - shore);
                    let mut water = mix(far, near, deep.powf(0.7));
                    // Waves that get larger as they come nearer, and the light of the sun on them.
                    let near_by = 0.03 + deep;
                    let swell = ((1. / near_by) * 9. + (u * 7. + self.seed).sin() * 0.7).sin()
                        * ((u * 26. / (0.3 + deep)) + self.seed * 3. + (deep * 40.).sin()).sin();
                    water = mix(water, low, (swell * 0.5 - 0.12).max(0.) * 0.7);
                    let path = (-((u - sx) / (0.05 + deep * 0.16)).powi(2)).exp();
                    water = mix(water, sun, path * (0.35 + 0.65 * swell.max(0.)) * (1. - deep * 0.45));
                    color = mix(color, water, (v - shore) / px + 0.5);
                }
            }
            City => {
                for i in 0..4u32 {
                    let t = i as f32 / 3.;
                    let count = 9. + 4. * (1. - t);
                    let at = u * count + self.seed + i as f32 * 0.37;
                    let house = at.floor() as u32 + i * 31;
                    let tall = chance(house, 7 + self.seed as u32);
                    let edge = 0.36 + t * 0.26 + (1. - tall * tall) * 0.26;
                    let inside = at.fract().min(1. - at.fract()) / count / self.high;
                    let cover = ((v - edge) / px + 0.5).clamp(0., 1.) * (inside / px + 0.6).clamp(0., 1.);
                    let mut wall = mix(far, near, t.powf(0.7));
                    wall = mix(wall, low, 0.22 * (1. - t));
                    let (wx, wy) = (at.fract() * 6., (v - edge) * 46. * self.high.max(0.8));
                    let lit = chance(house * 13 + wx as u32, wy as u32 + i * 5) > 0.64;
                    let pane = (0.24..0.76).contains(&wx.fract()) && (0.25..0.72).contains(&wy.fract());
                    if lit && pane && (1. ..5.).contains(&wx) && wy > 1. {
                        wall = mix(wall, [255., 214., 140.], 0.35 + 0.5 * t);
                    }
                    color = mix(color, wall, cover);
                }
            }
        }
        // Darker toward the corners, as a lens draws it.
        let corner = (u - 0.5).hypot(v - 0.5);
        mix(color, [0.; 3], (corner - 0.42).max(0.) * 0.55)
    }

    /// Draws the photo pixel by pixel, so that the example needs no files.
    fn image(&self) -> Image {
        let (w, h) = self.pixels();
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let ink = self.ink((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32, 1. / h as f32);
                // A grain finer than the steps of the colours, or the sky would show bands.
                let grain = (chance(x, y) - 0.5) * 3.;
                pixels.extend(ink.map(|c| (c + grain).round().clamp(0., 255.) as u8));
                pixels.push(255);
            }
        }
        Image::new(w, h, pixels).expect("as many pixels as the size says")
    }
}

/// The photos, drawn side by side on several threads.
fn shoot(ui: &mut Ui) -> Vec<ImageId> {
    #[cfg(not(target_os = "wasi"))]
    let images: Vec<Image> = std::thread::scope(|scope| {
        let drawn: Vec<_> = SHOTS.iter().map(|shot| scope.spawn(|| shot.image())).collect();
        drawn.into_iter().map(|image| image.join().expect("a photo")).collect()
    });
    #[cfg(target_os = "wasi")]
    let images: Vec<Image> = SHOTS.iter().map(Shot::image).collect();
    images.into_iter().map(|image| ui.add_image(image)).collect()
}

/// Which photos hang on the wall: those of an album whose words have what is searched.
#[derive(Default)]
struct Wanted {
    album: usize,
    words: String,
}

const ALBUMS: [&str; 5] = ["All photos", "Favourites", "Baku", "The Caspian", "Mountains"];

impl Wanted {
    fn has(&self, shot: &Shot) -> bool {
        let is_there = match self.album {
            1 => ["Last heat", "The town at eleven", "Lavender", "Under the stars"].contains(&shot.name),
            2 => shot.note.contains("Baku"),
            3 => shot.scene == Sea,
            4 => shot.scene == Hills,
            _ => true,
        };
        let words = format!("{} {}", shot.name, shot.note).to_lowercase();
        is_there && words.contains(self.words.trim().to_lowercase().as_str())
    }
}

/// The icons of the notifications.
struct Signs {
    photo: ImageId,
    check: IconId,
    clock: IconId,
    heart: IconId,
}

impl Signs {
    /// The notification with this number.
    fn notice(&self, key: u64) -> Notice {
        let [clock, check, heart]: [Color; 3] = [rgb(0xf6511d), rgb(0x2f9e77), rgb(0xd6336c)];
        match key % 4 {
            0 => Notice::new(key, "Meeting at 15:00").words("In the small room").time("10 min").icon(self.clock, clock),
            1 => {
                Notice::new(key, "Copy is ready").words("All 214 photos are safe").time("2 min").icon(self.check, check)
            }
            2 => Notice::new(key, "Leyla likes Lavender").time("1 min").icon(self.heart, heart),
            _ => Notice::new(key, "Ada sent a photo")
                .words("“The bay by night”, look at the lights!")
                .time("now")
                .picture(self.photo),
        }
    }
}

/// Lets the first notifications come one after the other.
fn tell(ui: &mut Ui, clock: Slot, news: NoticePile, signs: Rc<Signs>, key: u64) {
    let Some(wait) = NEWS.get(key as usize) else { return };
    let wait = if key == 0 { *wait } else { *wait - NEWS[key as usize - 1] };
    if let Some(id) = clock.get() {
        ui.after(id, wait, move |ui, _| {
            news.push(ui, signs.notice(key));
            tell(ui, clock, news, signs, key + 1);
        });
    }
}

/// Puts the album on the page.
fn page(ui: &mut Ui, theme: &Theme) {
    let mut icon = |svg: &str| ui.add_icon(Icon::from_svg(svg).expect("a valid icon"));
    let [check, clock, heart] = [icons::CHECK, icons::CLOCK, icons::HEART].map(&mut icon);
    let (star, folder, plus) = (icon(icons::STAR), icon(icons::FOLDER), icon(icons::PLUS));
    let photos = shoot(ui);
    let signs = Signs { photo: photos[12], check, clock, heart };
    let (signs, sent) = (Rc::new(signs), Rc::new(Cell::new(NEWS.len() as u64)));

    let news = theme.notice_pile(|ui, news, key| news.remove(ui, key));
    let (albums, search, wall, pile, clock) = <(Slot, Slot, Slot, Slot, Slot)>::default();
    let look = theme.clone();
    let hung = View::new(Wanted::default(), move |wanted: &Wanted, _: &View<Wanted>| {
        let shown = SHOTS.iter().zip(&photos).filter(|(shot, _)| wanted.has(shot));
        let photos = shown.map(|(shot, &image)| Picture::new(image, shot.name).words(shot.note));
        look.picture_grid(photos, &PictureOptions { side: 180., wall: true, ..Default::default() })
            .access_label("Photos")
    });
    let (chosen, searched) = (hung.clone(), hung.clone());
    let items =
        ALBUMS.iter().enumerate().map(|(i, name)| SidebarItem::new(*name).icon(if i == 1 { star } else { folder }));
    let list = theme
        .sidebar(items, 0, move |ui, album| chosen.update(ui, |wanted| wanted.album = album))
        .w_full()
        .p(0.)
        .bg(Color::TRANSPARENT);
    let side = div()
        .w(196.)
        .flex_shrink_0()
        .flex_col()
        .gap(18.)
        .child(text("Album").text_size(26.).font_weight(FONT_SEMIBOLD).px(10.))
        .child(div().slot(&albums).rounded(12.).flex_col().child(list));

    let (guide, places) = (theme.clone(), [&albums, &search, &wall, &pile].map(Slot::clone));
    let guide = theme.button("Show me around").rounded_full().flex_shrink_0().on_click(move |ui, _| {
        let [albums, search, wall, pile] = &places;
        let steps = [
            TourStep::new("Your albums").words("Every trip has one. Press it, and only its photos stay.").at(albums),
            TourStep::new("Find a day or a place")
                .words("Type “Baku” or “July” to see what you took there or then.")
                .at(search),
            TourStep::new("Press a photo")
                .words("It opens large. Press twice to come nearer, and pull it down to close it.")
                .at(wall),
            TourStep::new("What is new")
                .words("Point at the pile to see all of it. Throw away what you have read.")
                .at(pile),
        ];
        guide.open_tour(ui, steps, &TourOptions::default(), |_, _| {});
    });
    let field = theme.text_field("").placeholder("Search").access_label("Search").w_full().rounded_full();
    let field = field.on_change(move |ui, id| {
        let words = ui.input_text(id).unwrap_or_default().to_string();
        searched.update(ui, |wanted| wanted.words = words);
    });
    let head = div()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(12.)
        .child(div().slot(&search).rounded_full().w(260.).min_w_0().flex_col().child(field))
        .child(guide);
    let photos = div().flex_col().p(4.).child(hung.el());
    let middle = div().flex_1().min_w_0().flex_col().gap(16.).child(head).child(
        div()
            .slot(&wall)
            .flex_1()
            .min_h_0()
            .flex_col()
            .rounded(16.)
            .child(theme.scroll_area(photos).flex_1().min_h_0()),
    );

    let (more, made) = (news.clone(), signs.clone());
    let add = theme.icon_button(plus, "One more").rounded_full().bg(theme.surface).on_click(move |ui, _| {
        sent.set(sent.get() + 1);
        more.push(ui, made.notice(sent.get()));
    });
    let title = text("What is new").text_size(17.).font_weight(FONT_SEMIBOLD);
    let right = div()
        .w(320.)
        .flex_shrink_0()
        .flex_col()
        .gap(16.)
        .child(div().flex_row().items_center().justify_between().child(title).child(add))
        .child(div().slot(&pile).rounded(24.).min_h(88.).flex_col().child(news.el()));
    let page = div()
        .size_full()
        .bg(theme.background)
        .text_size(theme.text_size)
        .text_color(theme.text)
        .flex_row()
        .gap(28.)
        .px(28.)
        .pt(28.)
        .child(side)
        .child(middle)
        .child(right)
        .child(div().slot(&clock).absolute().size(0.));
    ui.append(ui.root(), page);
    tell(ui, clock, news, signs, 0);
}

/// A film of the page, for those who only want to see it.
#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Canvas, Color, El, Event, Overlay, Slot, WindowOptions, canvas, point};
    use organza_desktop::Headless;
    use organza_widgets::Theme;

    /// Where the pointer goes: a place of the page, or the middle of what a screen reader calls so.
    #[derive(Clone, Copy)]
    enum Where {
        At(f32, f32),
        On(&'static str),
    }
    /// What it does there.
    #[derive(Clone, Copy, PartialEq)]
    enum Does {
        Looks,
        Press,
        /// Presses and holds, and lets go.
        Holds,
        LetsGo,
    }
    use Does::{Holds, LetsGo, Looks, Press};
    use Where::{At, On};

    /// The seconds of the film.
    const LONG: f32 = 36.;

    /// The second at which the pointer is there, the place, and what it does.
    const STOPS: [(f32, Where, Does); 27] = [
        (0., At(700., 700.), Looks),
        (2.2, On("Under the stars"), Looks),
        (3., On("Lavender"), Looks),
        (4.6, At(1080., 130.), Looks),
        (6.2, At(1000., 215.), Looks),
        (6.8, At(1000., 215.), Holds),
        (7.25, At(1230., 222.), LetsGo),
        (9.2, On("The town at eleven"), Press),
        (11.2, On("Next picture"), Press),
        (12.6, On("Next picture"), Press),
        (14.2, At(600., 300.), Press),
        (14.4, At(600., 300.), Press),
        (15.4, At(760., 330.), Holds),
        (16.4, At(560., 420.), LetsGo),
        (17.2, At(640., 360.), Press),
        (17.4, At(640., 360.), Press),
        (18.6, At(640., 330.), Holds),
        (19.4, At(690., 560.), LetsGo),
        (20.8, On("The Caspian"), Press),
        (22.8, On("All photos"), Press),
        (24.8, On("Show me around"), Press),
        (27.2, On("Next"), Press),
        (29.4, On("Next"), Press),
        (31.6, On("Next"), Press),
        (33.8, On("Done"), Press),
        (35., At(1080., 420.), Looks),
        (36., At(1080., 420.), Looks),
    ];

    fn arrow() -> El {
        let paint = |c: &mut Canvas| {
            let [tip, foot, notch, wing] = [point(0., 0.), point(0., 17.), point(4.2, 13.2), point(12., 12.)];
            for (grown, ink) in [(1.5, Color::WHITE), (0., Color::BLACK)] {
                c.quad([tip, foot, notch, wing], ink);
                c.polyline(&[tip, foot, notch, wing, tip], 1. + 2. * grown, ink);
            }
        };
        canvas(paint).absolute().left(0.).top(0.).size(20.).ignore_pointer().access_hidden()
    }

    /// Writes the frames to the file at `path`, with one and a half device pixels to a logical one.
    pub fn write(out: &str, options: &WindowOptions, theme: &Theme) -> io::Result<()> {
        let hand = Slot::default();
        let mut app = Headless::new(options, 1.5, |ui| {
            super::page(ui, theme);
            Box::new(())
        })?;
        let mut out = BufWriter::new(File::create(out)?);
        let (mut pos, mut from, mut last) = (point(0., 0.), point(0., 0.), 0);
        for frame in 0..(LONG * 60.) as u32 {
            let now = frame as f32 / 60.;
            let next = STOPS.iter().position(|stop| stop.0 > now).unwrap_or(STOPS.len() - 1).max(1);
            if last != next {
                (from, last) = (pos, next);
            }
            let (before, (at, to, does)) = (STOPS[next - 1].0, STOPS[next]);
            let to = match to {
                At(x, y) => Some(point(x, y)),
                On(name) => app.ui().access_tree().iter().find(|node| node.label == name).map(|n| n.bounds.center()),
            };
            // It stays where it is, and goes just in time.
            let t = (1. - (at - now) / (at - before).min(0.9)).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let to = to.unwrap_or(from);
            pos = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            app.ui().dispatch(Event::MouseMove { pos });
            // The arrow is over all that opens.
            if app.ui().overlays().last().copied() != hand.get().filter(|_| frame > 0) {
                if let Some(hand) = hand.get() {
                    app.ui().close_overlay(hand);
                }
                app.ui().open_overlay(arrow().slot(&hand), Overlay::default());
            }
            if let Some(hand) = hand.get() {
                app.ui().set_paint(hand, |p| p.transform.translate = pos);
            }
            // It does so in the last frame before it goes on.
            if frame + 1 == (at * 60.).round() as u32 {
                if matches!(does, Press | Holds) {
                    app.ui().dispatch(Event::MouseDown { pos });
                }
                if matches!(does, Press | LetsGo) {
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
