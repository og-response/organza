//! The table of the website's toy "change one cell", drawn by Organza without a window:
//! `cargo run --release -p organza-macos --example cells -- site/cells`.
//!
//! It writes the stock list of a cloth shop at rest and with every cell changed, light and
//! dark, wide and narrow, and `cells.json`: where each cell is, and which pixels a change of
//! that cell alone draws again. That rectangle is the answer of `organza_shell::partial`, which
//! the windows on Windows and Linux ask before each frame, in the way they do on a GPU.
//!
//! The toy copies that rectangle from the second picture over the first. So that this is no
//! trick, each cell is also changed alone and drawn: the program stops if one pixel of the
//! frame differs from the first picture with the rectangle copied over it.

#[cfg(target_os = "macos")]
fn main() {
    table::write_all(&std::path::PathBuf::from(std::env::args().nth(1).expect("usage: cells DIR")));
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod table {
    use std::cell::Cell;
    use std::fmt::Write;
    use std::path::Path;
    use std::rc::Rc;

    use organza::{
        Canvas, Color, El, FONT_MEDIUM, FONT_SEMIBOLD, Point, Rect, Slot, Ui, canvas, div, point, rgb, text,
    };
    use organza_macos::{Headless, WindowOptions};
    use organza_shell::damage::Px;
    use organza_shell::partial::{How, Partial};

    use crate::picture;

    const SCALE: f64 = 2.;
    const COLUMNS: [&str; 6] = ["Cloth", "Colour", "Width", "Metres left", "Price", "Sold"];

    /// What a cell shows at rest, and once it is changed.
    type Pair<T> = [T; 2];

    struct Cloth {
        name: Pair<&'static str>,
        dye: Pair<u32>,
        /// Centimetres across.
        width: Pair<u32>,
        /// Metres on the roll.
        left: Pair<u32>,
        /// Cents a metre.
        price: Pair<u32>,
    }

    const fn cloth(
        name: Pair<&'static str>,
        dye: Pair<u32>,
        width: Pair<u32>,
        left: Pair<u32>,
        price: Pair<u32>,
    ) -> Cloth {
        Cloth { name, dye, width, left, price }
    }

    /// Blue at rest and gold once changed: the two colours of shot organza.
    const STOCK: [Cloth; 14] = [
        cloth(["Ink organza", "Gold organza"], [0x1b2a6b, 0xf5ae0a], [140, 150], [184, 96], [2450, 2890]),
        cloth(["Sky voile", "Straw voile"], [0x8fb4f5, 0xf0cd6e], [280, 300], [62, 48], [1280, 1190]),
        cloth(["Cobalt taffeta", "Amber taffeta"], [0x2743d6, 0xec9612], [150, 145], [117, 203], [3125, 3480]),
        cloth(["Navy twill", "Rust twill"], [0x142050, 0xb4541a], [145, 160], [340, 328], [1890, 1750]),
        cloth(["Mist chiffon", "Cream chiffon"], [0xb4c7f5, 0xf5dfa6], [135, 140], [28, 75], [1640, 1720]),
        cloth(["Midnight velvet", "Cognac velvet"], [0x0d1540, 0x8a4a12], [120, 115], [51, 44], [4675, 4990]),
        cloth(["Iris georgette", "Honey georgette"], [0x5a4fd0, 0xe5ac34], [140, 135], [93, 81], [2210, 2380]),
        cloth(["Denim poplin", "Ochre poplin"], [0x3c5a9c, 0xcc7f22], [160, 165], [276, 251], [1450, 1395]),
        cloth(["Lagoon crêpe", "Peach crêpe"], [0x3a8fd0, 0xf6a65a], [130, 125], [140, 132], [2760, 2940]),
        cloth(["Teal dupion", "Brass dupion"], [0x0f6b8f, 0xb8860b], [140, 145], [37, 118], [3890, 3650]),
        cloth(["Ice batiste", "Butter batiste"], [0xcfdcfa, 0xf9e795], [150, 155], [205, 190], [1575, 1620]),
        cloth(["Royal damask", "Bronze damask"], [0x1f35b0, 0x9c6a1c], [280, 275], [66, 59], [5240, 5480]),
        cloth(["Azure habotai", "Saffron habotai"], [0x5f93f2, 0xf4b400], [115, 120], [152, 147], [1985, 2045]),
        cloth(["Slate tulle", "Sand tulle"], [0x5b6a94, 0xd6bb7f], [300, 280], [410, 386], [860, 920]),
    ];

    struct Tone {
        name: &'static str,
        head: Color,
        sheet: Color,
        ink: Color,
        soft: Color,
        line: Color,
        warp: Color,
        gold: Color,
    }

    fn tones() -> [Tone; 2] {
        [
            Tone {
                name: "light",
                head: rgb(0xeef2fc),
                sheet: rgb(0xffffff),
                ink: rgb(0x16235f),
                soft: rgb(0x4f5b9b),
                line: rgb(0xdfe5f7),
                warp: rgb(0x2743d6),
                gold: rgb(0xf5ae0a),
            },
            Tone {
                name: "dark",
                head: rgb(0x1b2559),
                sheet: rgb(0x151e4d),
                ink: rgb(0xeaefff),
                soft: rgb(0xa9b4e4),
                line: rgb(0x263168),
                warp: rgb(0x6f86ff),
                gold: rgb(0xffc23d),
            },
        ]
    }

    struct Layout {
        name: &'static str,
        head: f32,
        row: f32,
        text: f32,
        /// Space beside the text of a cell.
        side: f32,
        columns: [f32; 6],
        swatch: (f32, f32),
        /// Whether the numbers carry their units.
        units: bool,
    }

    const LAYOUTS: [Layout; 2] = [
        Layout {
            name: "wide",
            head: 38.,
            row: 36.,
            text: 15.,
            side: 16.,
            columns: [184., 82., 96., 122., 106., 146.],
            swatch: (42., 23.),
            units: true,
        },
        Layout {
            name: "narrow",
            head: 32.,
            row: 36.,
            text: 12.5,
            side: 6.,
            columns: [112., 46., 42., 42., 50., 58.],
            swatch: (30., 20.),
            units: false,
        },
    ];

    impl Layout {
        fn size(&self) -> (f64, f64) {
            let height = self.head + self.row * STOCK.len() as f32;
            (f64::from(self.columns.iter().sum::<f32>()), f64::from(height))
        }
    }

    /// What one cell needs to show its other state.
    #[derive(Clone)]
    enum Part {
        /// A text, and the thread under it.
        Words { text: Slot, thread: Slot, says: Pair<String> },
        /// Something painted, which reads whether it is changed.
        Painted { canvas: Slot, changed: Rc<Cell<bool>>, says: Pair<String> },
    }

    impl Part {
        fn show(&self, ui: &mut Ui, tone: &Tone, changed: bool) {
            match self {
                Part::Words { text, thread, says } => {
                    let live = "the cell is mounted";
                    ui.set_text(text.get().expect(live), &says[usize::from(changed)]);
                    ui.set_bg(thread.get().expect(live), if changed { tone.gold } else { tone.sheet });
                }
                Part::Painted { canvas, changed: state, .. } => {
                    state.set(changed);
                    ui.repaint(canvas.get().expect("the cell is mounted"));
                }
            }
        }

        fn says(&self) -> &Pair<String> {
            match self {
                Part::Words { says, .. } | Part::Painted { says, .. } => says,
            }
        }
    }

    struct Table {
        cells: Vec<(Slot, Part)>,
    }

    fn words(tone: &Tone, layout: &Layout, says: Pair<String>, is_name: bool) -> (El, Part) {
        let (label, thread) = (Slot::default(), Slot::default());
        let mut value = text(says[0].clone())
            .text_size(layout.text)
            .text_color(tone.ink)
            .tabular_numbers()
            .whitespace_nowrap()
            .slot(&label);
        if is_name {
            value = value.font_weight(FONT_MEDIUM);
        }
        let under = div().absolute().left(0.).right(0.).bottom(-2.).h(2.).rounded(1.).bg(tone.sheet).slot(&thread);
        (div().relative().child(value).child(under), Part::Words { text: label, thread, says })
    }

    fn painted((w, h): (f32, f32), says: Pair<String>, paint: impl Fn(&mut Canvas, usize) + 'static) -> (El, Part) {
        let (slot, changed) = (Slot::default(), Rc::new(Cell::new(false)));
        let state = changed.clone();
        let el = canvas(move |c: &mut Canvas| paint(c, usize::from(state.get()))).w(w).h(h).slot(&slot);
        (el, Part::Painted { canvas: slot, changed, says })
    }

    /// `a` with `share` of `b` in it.
    fn mix(a: Color, b: Color, share: f32) -> Color {
        let part = |a: f32, b: f32| a + (b - a) * share;
        Color { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: part(a.a, b.a) }
    }

    /// A piece of the cloth, cut with pinking shears as a shop cuts its samples.
    fn swatch(c: &mut Canvas, dye: Color, edge: Color) {
        const TOOTH: f32 = 2.;
        let (w, h) = (c.size.w, c.size.h);
        let body = Rect::new(TOOTH, TOOTH, w - 2. * TOOTH, h - 2. * TOOTH);
        c.rect(body, dye);
        let (across, down) = ((body.w / (2. * TOOTH)) as usize, (body.h / (2. * TOOTH)) as usize);
        for i in 0..across {
            let x = TOOTH + 2. * TOOTH * i as f32;
            for (base, tip) in [(TOOTH, 0.), (h - TOOTH, h)] {
                let cut = [point(x, base), point(x + TOOTH, tip), point(x + 2. * TOOTH, base)];
                c.triangle(cut[0], cut[1], cut[2], dye);
                c.polyline(&cut, 0.75, edge);
            }
        }
        for i in 0..down {
            let y = TOOTH + 2. * TOOTH * i as f32;
            for (base, tip) in [(TOOTH, 0.), (w - TOOTH, w)] {
                let cut = [point(base, y), point(tip, y + TOOTH), point(base, y + 2. * TOOTH)];
                c.triangle(cut[0], cut[1], cut[2], dye);
                c.polyline(&cut, 0.75, edge);
            }
        }
        // A plain weave: each thread goes over one and under the next.
        let is_dark = 0.3 * dye.r + 0.6 * dye.g + 0.1 * dye.b < 0.3;
        let (over, under) = (mix(dye, Color::WHITE, if is_dark { 0.3 } else { 0.42 }), mix(dye, Color::BLACK, 0.2));
        for row in 0..(body.h / 2.) as usize {
            for column in 0..(body.w / 2.) as usize {
                let at = Rect::new(TOOTH + 2. * column as f32, TOOTH + 2. * row as f32, 2., 2.);
                let is_warp = (row + column) % 2 == 0;
                let ridge =
                    if is_warp { Rect::new(at.x + 0.5, at.y, 1., 2.) } else { Rect::new(at.x, at.y + 0.5, 2., 1.) };
                c.rect(ridge, if is_warp { over.opacity(0.62) } else { under.opacity(0.62) });
            }
        }
    }

    /// Metres sold in each of the last twelve weeks, for the cloth in `row`.
    fn sold(row: usize, state: usize) -> [f32; 12] {
        let seed = (row * 2 + state) as f32;
        std::array::from_fn(|week| {
            let t = week as f32;
            let trend = if state == 1 { 0.05 * t } else { 0.022 * t * (seed * 1.7).cos() };
            let wave = 0.2 * (t * 0.85 + seed * 2.1).sin() + 0.13 * (t * 1.9 + seed * 5.3).sin();
            (0.38 + trend + wave).clamp(0.06, 0.96)
        })
    }

    fn chart(c: &mut Canvas, weeks: &[f32; 12], thread: Color) {
        let (w, h) = (c.size.w - 5., c.size.h - 4.);
        let points: Vec<Point> =
            weeks.iter().enumerate().map(|(i, v)| point(1. + w * i as f32 / 11., 2. + h * (1. - v))).collect();
        // Between the weeks the sales hang like the fringe of a cloth.
        let threads = if w < 60. { 2 } else { 3 };
        for i in 0..=11 * threads {
            let week = (i / threads).min(10);
            let part = (i - threads * week) as f32 / threads as f32;
            let (a, b) = (points[week], points[week + 1]);
            let (x, y) = (a.x + (b.x - a.x) * part, a.y + (b.y - a.y) * part);
            c.rect(Rect::new((x * 2.).round() / 2. - 0.5, y, 1., c.size.h - y), thread.opacity(0.32));
        }
        c.polyline(&points, 1.5, thread);
        let last = points[points.len() - 1];
        c.line(last, point(last.x + 0.01, last.y), 5., thread);
    }

    fn euros(cents: u32) -> String {
        format!("{}.{:02}", cents / 100, cents % 100)
    }

    /// The cell in `column` of `cloth`, which is the one in `row`.
    fn cell(tone: &Tone, layout: &Layout, cloth: &Cloth, row: usize, column: usize) -> (El, Part) {
        let unit = |name: &str| if layout.units { name.to_string() } else { String::new() };
        match column {
            0 => words(tone, layout, cloth.name.map(String::from), true),
            1 => {
                let (dyes, edge) = (cloth.dye.map(rgb), tone.soft.opacity(0.6));
                let says = cloth.name.map(|name| name.split(' ').next().unwrap_or(name).to_string());
                painted(layout.swatch, says, move |c, state| swatch(c, dyes[state], edge))
            }
            2 => words(tone, layout, cloth.width.map(|cm| format!("{cm}{}", unit(" cm"))), false),
            3 => words(tone, layout, cloth.left.map(|metres| format!("{metres}{}", unit(" m"))), false),
            4 => words(tone, layout, cloth.price.map(|cents| format!("{}{}", unit("€"), euros(cents))), false),
            _ => {
                let (weeks, threads) = ([sold(row, 0), sold(row, 1)], [tone.warp, tone.gold]);
                let says = weeks.map(|weeks| format!("{} m last week", (weeks[11] * 60.).round()));
                let size = (layout.columns[5] - 2. * layout.side, layout.row - 12.);
                painted(size, says, move |c, state| chart(c, &weeks[state], threads[state]))
            }
        }
    }

    /// The heading of a column, with the unit that its narrow cells leave out.
    fn heading(layout: &Layout, column: usize) -> &'static str {
        match (layout.units, column) {
            (false, 2) => "cm",
            (false, 3) => "m left",
            (false, 4) => "€ / m",
            (true, 5) => "Sold, 12 weeks",
            _ => COLUMNS[column],
        }
    }

    fn is_number(column: usize) -> bool {
        (2..5).contains(&column)
    }

    fn build(ui: &mut Ui, tone: &Tone, layout: &Layout) -> Table {
        let mut cells = Vec::new();
        let slot_of = |column: usize, height: f32| {
            let place = div().w(layout.columns[column]).h(height).px(layout.side).flex_row().items_center();
            if is_number(column) { place.justify_end() } else { place }
        };
        let head = div().h(layout.head).bg(tone.head).flex_row().children((0..COLUMNS.len()).map(|column| {
            let label = text(heading(layout, column))
                .text_size(layout.text - 1.5)
                .font_weight(FONT_SEMIBOLD)
                .text_color(tone.soft)
                .whitespace_nowrap();
            slot_of(column, layout.head).child(label)
        }));
        let mut page = div().size_full().flex_col().bg(tone.sheet).child(head);
        for (row, cloth) in STOCK.iter().enumerate() {
            let mut line = div().relative().h(layout.row).flex_row();
            for column in 0..COLUMNS.len() {
                let (el, part) = cell(tone, layout, cloth, row, column);
                let place = Slot::default();
                line = line.child(slot_of(column, layout.row).slot(&place).child(el));
                cells.push((place, part));
            }
            if row > 0 {
                line = line.child(div().absolute().left(0.).right(0.).top(0.).h(1.).bg(tone.line));
            }
            page = page.child(line);
        }
        ui.append(ui.root(), page);
        Table { cells }
    }

    /// `rect` of `from` copied over `onto`, as the toy does it.
    fn copy(onto: &mut [u8], from: &[u8], rect: Px, across: usize) {
        let (x, y, w, h) = (rect.0 as usize, rect.1 as usize, rect.2 as usize, rect.3 as usize);
        for line in y..y + h {
            let bytes = (line * across + x) * 4..(line * across + x + w) * 4;
            onto[bytes.clone()].copy_from_slice(&from[bytes]);
        }
    }

    fn holds(outer: Px, inner: Px) -> bool {
        outer.0 <= inner.0
            && outer.1 <= inner.1
            && outer.0 + outer.2 >= inner.0 + inner.2
            && outer.1 + outer.3 >= inner.1 + inner.3
    }

    /// Where a cell is, the pixels that its change draws again, and what it says.
    struct Found {
        at: Px,
        drawn: Px,
        says: Pair<String>,
    }

    /// Writes the two pictures of a table and says what the change of each cell draws again.
    fn draw(dir: &Path, tone: &Tone, layout: &Layout) -> Vec<Found> {
        let (width, height) = layout.size();
        let options = WindowOptions { width, height, clear: tone.sheet, ..Default::default() };
        let mut table = None;
        let mut app = Headless::new(&options, SCALE, |ui| {
            table = Some(build(ui, tone, layout));
            Box::new(())
        })
        .expect("a Metal device");
        let table = table.expect("the table was built");
        let size = ((width * SCALE) as usize, (height * SCALE) as usize);
        let file = |state: &str| dir.join(format!("{}-{}{state}.png", layout.name, tone.name));

        app.frame();
        for (_, part) in &table.cells {
            part.show(app.ui(), tone, true);
        }
        app.frame();
        let changed = app.pixels().expect("the changed table");
        picture::write(&file("-changed"), &changed, size);
        for (_, part) in &table.cells {
            part.show(app.ui(), tone, false);
        }
        app.frame();
        let rest = app.pixels().expect("the table at rest");
        picture::write(&file(""), &rest, size);

        // One buffer that holds the last frame, as on a GPU.
        let mut partial = Partial::new(1, How::Around, How::Around.max_share());
        let mut next = |ui: &mut Ui| {
            ui.prepare();
            partial.next(ui, size, [0; 2], Some(1)).draw
        };
        next(app.ui());
        let whole = |rect: Rect| {
            let px = |v: f32| (v * SCALE as f32).round() as u32;
            (px(rect.x), px(rect.y), px(rect.w), px(rect.h))
        };
        let one = |rects: Option<Vec<Px>>| match rects.as_deref() {
            Some(&[rect]) => rect,
            other => panic!("one rectangle for one cell, not {other:?}"),
        };
        table
            .cells
            .iter()
            .map(|(place, part)| {
                let at = whole(app.ui().bounds(place.get().expect("mounted")).expect("laid out"));
                part.show(app.ui(), tone, true);
                let drawn = one(next(app.ui()));
                let frame = app.pixels().expect("the frame with one changed cell");
                let mut copied = rest.clone();
                copy(&mut copied, &changed, drawn, size.0);
                assert!(copied == frame, "{:?} is not the frame that Organza draws", part.says());
                part.show(app.ui(), tone, false);
                assert_eq!(one(next(app.ui())), drawn, "{:?}: the way back draws the same pixels", part.says());
                assert!(app.pixels().expect("the frame after it") == rest, "{:?} came back", part.says());
                assert!(holds(at, drawn), "{:?} draws {drawn:?}, outside of its cell {at:?}", part.says());
                Found { at, drawn, says: part.says().clone() }
            })
            .collect()
    }

    pub fn write_all(dir: &Path) {
        std::fs::create_dir_all(dir).expect("make the folder");
        let mut json = String::from("{\n");
        let columns: Vec<String> = COLUMNS.iter().map(|name| format!("\"{name}\"")).collect();
        write!(json, "\"scale\": {SCALE},\n\"columns\": [{}]", columns.join(", ")).expect("a string");
        for layout in &LAYOUTS {
            let [light, dark] = tones().map(|tone| draw(dir, &tone, layout));
            let (width, height) = layout.size();
            let size = ((width * SCALE) as u32, (height * SCALE) as u32);
            write!(json, ",\n\"{}\": {{\"size\": [{}, {}], \"cells\": [", layout.name, size.0, size.1)
                .expect("a string");
            for (index, (cell, other)) in light.iter().zip(&dark).enumerate() {
                assert_eq!((cell.at, cell.drawn), (other.at, other.drawn), "both tones draw the same pixels");
                let list = |r: Px| format!("[{}, {}, {}, {}]", r.0, r.1, r.2, r.3);
                let comma = if index == 0 { "" } else { "," };
                let [rest, changed] = &cell.says;
                let (at, drawn) = (list(cell.at), list(cell.drawn));
                write!(json, "{comma}\n{{\"at\": {at}, \"drawn\": {drawn}, \"says\": [\"{rest}\", \"{changed}\"]}}")
                    .expect("a string");
            }
            json.push_str("\n]}");
            let pixels: Vec<u32> = light.iter().map(|cell| cell.drawn.2 * cell.drawn.3).collect();
            let (least, most) = (pixels.iter().min().unwrap_or(&0), pixels.iter().max().unwrap_or(&0));
            println!("{}: {least} to {most} of {} pixels for one cell", layout.name, size.0 * size.1);
        }
        json.push_str("\n}\n");
        std::fs::write(dir.join("cells.json"), json).expect("write the JSON");
    }
}

/// PNG files of 256 colours, a third of the size that the encoder of macOS makes of them.
#[cfg(target_os = "macos")]
mod picture {
    use std::collections::HashMap;
    use std::ffi::{c_int, c_ulong};
    use std::path::Path;

    /// No channel of a pixel may be further from what Organza drew, of 255.
    const MOST: i32 = 8;
    /// How many of the most common colours are kept as they are.
    const EXACT: usize = 32;

    #[link(name = "z")]
    unsafe extern "C" {
        fn compress2(to: *mut u8, room: *mut c_ulong, from: *const u8, len: c_ulong, level: c_int) -> c_int;
        fn crc32(before: c_ulong, from: *const u8, len: u32) -> c_ulong;
    }

    type Rgb = [u8; 3];

    /// The channel in which two colours differ most.
    fn apart(a: Rgb, b: Rgb) -> i32 {
        a.iter().zip(b).map(|(a, b)| (i32::from(*a) - i32::from(b)).abs()).max().unwrap_or(0)
    }

    /// At most 256 of `colours`, which are the most common first, and for each colour the nearest of
    /// them. The first [`EXACT`] are taken as they are, so that the ground of the two pictures of a
    /// table is the same. Then each one taken is the furthest from all before it, so what is left
    /// out is near to one that is not.
    fn palette(colours: &[Rgb]) -> (Vec<Rgb>, HashMap<Rgb, u8>) {
        let mut taken: Vec<Rgb> = Vec::new();
        let mut nearest = vec![(i32::MAX, 0); colours.len()];
        while taken.len() < 256 {
            let furthest = nearest.iter().enumerate().max_by_key(|(_, (far, _))| *far).expect("a colour");
            if furthest.1.0 == 0 {
                break;
            }
            let next = if taken.len() < EXACT { colours[taken.len()] } else { colours[furthest.0] };
            for (near, colour) in nearest.iter_mut().zip(colours) {
                *near = (*near).min((apart(*colour, next), taken.len() as u8));
            }
            taken.push(next);
        }
        let worst = nearest.iter().map(|(far, _)| *far).max().unwrap_or(0);
        assert!(worst <= MOST, "a colour is {worst} levels away from its place in the palette");
        (taken, colours.iter().copied().zip(nearest.into_iter().map(|(_, index)| index)).collect())
    }

    fn deflate(bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0; bytes.len() + bytes.len() / 100 + 1024];
        let mut len = out.len() as c_ulong;
        // SAFETY: both pointers are valid for the lengths given beside them, and `len` is written before it is read.
        let failed = unsafe { compress2(out.as_mut_ptr(), &mut len, bytes.as_ptr(), bytes.len() as c_ulong, 9) };
        assert_eq!(failed, 0, "zlib");
        out.truncate(len as usize);
        out
    }

    fn chunk(file: &mut Vec<u8>, name: &[u8; 4], body: &[u8]) {
        file.extend((body.len() as u32).to_be_bytes());
        let start = file.len();
        file.extend(name);
        file.extend(body);
        // SAFETY: the pointer and the length are those of one slice.
        let sum = unsafe { crc32(0, file[start..].as_ptr(), (file.len() - start) as u32) };
        file.extend((sum as u32).to_be_bytes());
    }

    /// Writes opaque BGRA pixels.
    pub fn write(path: &Path, bgra: &[u8], (width, height): (usize, usize)) {
        let pixels: Vec<Rgb> = bgra.as_chunks::<4>().0.iter().map(|&[b, g, r, _]| [r, g, b]).collect();
        let mut counts: HashMap<Rgb, usize> = HashMap::new();
        pixels.iter().for_each(|colour| *counts.entry(*colour).or_default() += 1);
        let mut colours: Vec<Rgb> = counts.keys().copied().collect();
        colours.sort_unstable_by_key(|colour| (std::cmp::Reverse(counts[colour]), *colour));
        let (taken, places) = palette(&colours);
        // Each line starts with the number of its filter: 0, none.
        let lines = pixels.chunks(width).flat_map(|line| std::iter::once(0).chain(line.iter().map(|c| places[c])));
        let mut head = Vec::from((width as u32).to_be_bytes());
        head.extend((height as u32).to_be_bytes());
        head.extend([8, 3, 0, 0, 0]);
        let mut file = Vec::from(*b"\x89PNG\r\n\x1a\n");
        chunk(&mut file, b"IHDR", &head);
        chunk(&mut file, b"PLTE", taken.as_flattened());
        chunk(&mut file, b"IDAT", &deflate(&lines.collect::<Vec<u8>>()));
        chunk(&mut file, b"IEND", &[]);
        std::fs::write(path, file).expect("write the PNG");
    }
}
