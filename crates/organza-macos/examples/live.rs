//! The widgets of the website that react, drawn by Organza ahead of time:
//! `cargo run --release -p organza-macos --example live -- site/live site/img`.
//!
//! Each widget is driven with the events a window would give it, and what it
//! then draws is kept. For each one there is `ID.json`, which says where the
//! parts are that react and which event leads from which look to which, and
//! `ID-light.png` and `ID-dark.png`, a sheet with the pictures it names. Both
//! sheets have the same layout, so that one JSON file serves both.
//! `site/live.js` shows them.
//!
//! What has too many looks to keep them all is kept in pieces: a list of
//! 100,000 rows is its letters, each at the four places within a pixel where
//! Organza draws one. Every kind of piece is put together here too and
//! compared with what Organza draws, and the program stops at a difference.
//! With a second folder, the first look of each widget is compared with the
//! still picture there.

#[cfg(target_os = "macos")]
fn main() {
    let mut args = std::env::args().skip(1).map(std::path::PathBuf::from);
    let out = args.next().expect("usage: live DIR [DIR OF THE STILL PICTURES]");
    live::write_all(&out, args.next().as_deref());
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod live {
    use std::cell::Cell;
    use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
    use std::path::Path;
    use std::rc::Rc;
    use std::time::Duration;

    use organza::text::{FontSpec, TextBackend, TextStyle};
    use organza::{
        App, Color, El, Event, FONT_SEMIBOLD, FrameInfo, GridCell, GridShape, Key, Menu, MenuItem, NodeId, Point,
        PointerButton, Rect, Role, Slot, Ui, VirtualGrid, VirtualList, div, point, rgb, text,
    };
    use organza_macos::{CoreText, Headless, Renderer, WindowOptions, load_image};
    use organza_widgets::Theme;

    /// Pixels for each point, as in the still pictures.
    const SCALE: usize = 2;
    /// Not on any widget of any stage.
    const NOWHERE: Point = Point { x: 2., y: 2. };

    // ---- The samples, as in the example `site`

    fn light() -> Theme {
        Theme {
            background: rgb(0xeef2fc),
            surface: rgb(0xffffff),
            border: rgb(0xc3cdee),
            text: rgb(0x16235f),
            muted: rgb(0x5561a0),
            accent: rgb(0x2743d6),
            hover: rgb(0xe6ebfb),
            pressed: rgb(0xd3dbf6),
            focus: rgb(0xf5ae0a),
            radius: 8.,
            ..Theme::light()
        }
    }

    fn dark() -> Theme {
        Theme {
            background: rgb(0x151e4d),
            surface: rgb(0x1f2a63),
            border: rgb(0x44519a),
            text: rgb(0xeaefff),
            muted: rgb(0xa3aedf),
            accent: rgb(0xffc23d),
            on_accent: rgb(0x16235f),
            hover: rgb(0x2b377a),
            pressed: rgb(0x3a478f),
            focus: rgb(0x8fa2ff),
            radius: 8.,
            ..Theme::dark()
        }
    }

    /// How long a button takes from one look to the next. A button of the
    /// theme changes at once unless the app gives it a transition, as here.
    const EASE: Duration = Duration::from_millis(120);

    fn buttons(theme: &Theme) -> El {
        div()
            .flex_row()
            .gap(10.)
            .child(theme.button("Cancel").transition(EASE))
            .child(theme.primary_button("Save").transition(EASE))
            .child(theme.button("Archive").disabled(true).opacity(0.45))
    }

    fn notices(theme: &Theme) -> El {
        div().flex_col().gap(12.).child(theme.checkbox("Notify me", true, |_, _| {})).child(theme.checkbox(
            "Send the newsletter",
            false,
            |_, _| {},
        ))
    }

    fn wifi(theme: &Theme) -> El {
        let label = text("Wi-Fi").text_size(theme.text_size).text_color(theme.text);
        div().w(240.).flex_row().items_center().justify_between().child(label).child(theme.switch(true, |_, _| {}))
    }

    fn volume(theme: &Theme) -> El {
        theme.slider(0.4, |_, _| {}).w(260.)
    }

    const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

    fn open_note_menu(ui: &mut Ui, theme: &Theme, at: Point) {
        let copy = Key { name: "c".into(), command: true, ..Default::default() };
        let menu = Menu::new("Note")
            .item(MenuItem::new("Open", |_: &mut Ui| {}))
            .item(MenuItem::new("Copy", |_: &mut Ui| {}).shortcut(copy))
            .separator()
            .item(MenuItem::new("Delete", |_: &mut Ui| {}).danger());
        theme.open_menu(ui, at, menu);
    }

    fn ask_to_delete(ui: &mut Ui, theme: &Theme) {
        let close = |ui: &mut Ui, _: NodeId| {
            if let Some(&dialog) = ui.overlays().last() {
                ui.close_overlay(dialog);
            }
        };
        let title = text("Delete this file?").text_size(20.).font_weight(FONT_SEMIBOLD).text_color(theme.text);
        let note = text("This cannot be undone.").text_size(theme.text_size).text_color(theme.muted);
        let answers = div()
            .flex_row()
            .gap(8.)
            .justify_end()
            .child(theme.button("Cancel").on_click(close))
            .child(theme.primary_button("Delete").on_click(close));
        theme.open_dialog(ui, div().flex_col().gap(16.).child(title).child(note).child(answers));
    }

    const TIP: &str = "Copies the address of this page";

    fn copy_link(theme: &Theme) -> El {
        theme.tooltip(theme.button("Copy link"), TIP)
    }

    fn threads(theme: &Theme) -> El {
        let row = |i: usize| {
            let label = text(format!("Thread {}", i + 1)).text_size(theme.text_size).text_color(theme.text);
            div().px(12.).py(7.).child(label)
        };
        theme.scroll_area(div().flex_col().children((0..40).map(row))).w(260.).h(150.).bg(theme.surface).rounded(8.)
    }

    struct Inbox {
        theme: Theme,
        list: VirtualList,
    }

    impl Inbox {
        fn new(ui: &mut Ui, theme: Theme) -> Inbox {
            let view = div().size_full().overflow_y_scroll();
            let container: NodeId = ui.append(ui.root(), view).expect("the root is live");
            Inbox { theme, list: VirtualList::new(ui, container, ROWS, 44.) }
        }
    }

    impl App for Inbox {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            let theme = &self.theme;
            self.list.update(ui, &mut |_, index| {
                let fill = if index % 2 == 0 { theme.surface } else { theme.background };
                let label = text(message(index)).text_size(15.).text_color(theme.text);
                div().h(44.).px(18.).flex_row().items_center().bg(fill).child(label)
            });
        }
    }

    const ROWS: usize = 100_000;

    fn message(index: usize) -> String {
        format!("Message {} of 100,000", index + 1)
    }

    struct Shelf {
        grid: VirtualGrid<Slot>,
        theme: Theme,
    }

    impl Shelf {
        fn new(ui: &mut Ui, theme: Theme) -> Shelf {
            let body = Slot::default();
            let view = div().size_full().overflow_y_scroll().child(div().role(Role::List).slot(&body));
            ui.append(ui.root(), view);
            let shape = GridShape::columns(110., 64.).gap(10.).padding(16., 16., 16.);
            let mut grid = VirtualGrid::new(body.get().expect("the root is live"), shape);
            grid.set_count(ROWS);
            Shelf { grid, theme }
        }
    }

    impl App for Shelf {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            let theme = &self.theme;
            let mut make = |_: &mut Ui| {
                let title = Slot::default();
                let label = text("").truncate().text_size(14.).text_color(theme.text).slot(&title);
                (div().role(Role::ListItem).p(12.).rounded(8.).bg(theme.surface).child(label), title)
            };
            let mut fill = |ui: &mut Ui, cell: &mut GridCell<Slot>| {
                let title = cell.state.get().expect("the cell is live");
                ui.set_text(title, &swatch(cell.index));
            };
            self.grid.update(ui, &mut make, &mut fill);
        }
    }

    fn swatch(index: usize) -> String {
        format!("Swatch {}", index + 1)
    }

    fn counter(ui: &mut Ui, theme: &Theme) {
        let count = Rc::new(Cell::new(0));
        let label = Slot::default();
        let page = div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(16.)
            .child(text("0").text_size(48.).text_color(theme.text).slot(&label))
            .child(theme.primary_button("Add one").on_click(move |ui, _| {
                count.set(count.get() + 1);
                if let Some(id) = label.get() {
                    ui.set_text(id, &count.get().to_string());
                }
            }));
        ui.append(ui.root(), page);
    }

    // ---- Pictures

    /// A part of a picture, in pixels.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Area {
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    }

    impl Area {
        /// The whole pixels that `rect` and `pad` points around it touch.
        fn around(rect: Rect, pad: f32) -> Area {
            let s = SCALE as f32;
            let (x, y) = (((rect.x - pad) * s).floor().max(0.), ((rect.y - pad) * s).floor().max(0.));
            let (right, bottom) = (((rect.x + rect.w + pad) * s).ceil(), ((rect.y + rect.h + pad) * s).ceil());
            Area { x: x as usize, y: y as usize, w: (right - x) as usize, h: (bottom - y) as usize }
        }

        fn with(self, other: Area) -> Area {
            let (x, y) = (self.x.min(other.x), self.y.min(other.y));
            let right = (self.x + self.w).max(other.x + other.w);
            let bottom = (self.y + self.h).max(other.y + other.h);
            Area { x, y, w: right - x, h: bottom - y }
        }

        fn holds(self, x: usize, y: usize) -> bool {
            (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
        }

        fn json(self) -> J {
            nums([self.x, self.y, self.w, self.h].map(|v| v as f64))
        }
    }

    /// Pixels as a PNG has them: red, green, blue and alpha, the colours not multiplied by the alpha.
    #[derive(Clone, PartialEq, Eq, Hash)]
    struct Shot {
        w: usize,
        h: usize,
        px: Vec<[u8; 4]>,
    }

    impl Shot {
        fn at(&self, x: usize, y: usize) -> [u8; 4] {
            self.px[y * self.w + x]
        }

        fn cut(&self, a: Area) -> Shot {
            assert!(a.x + a.w <= self.w && a.y + a.h <= self.h, "{a:?} leaves a picture of {} by {}", self.w, self.h);
            let row = |y: usize| &self.px[y * self.w + a.x..y * self.w + a.x + a.w];
            Shot { w: a.w, h: a.h, px: (a.y..a.y + a.h).flat_map(row).copied().collect() }
        }

        /// The box of the pixels that `is` says yes to.
        fn box_of(&self, is: impl Fn(usize, usize) -> bool) -> Option<Area> {
            let mut found: Option<Area> = None;
            for y in 0..self.h {
                for x in (0..self.w).filter(|&x| is(x, y)) {
                    let here = Area { x, y, w: 1, h: 1 };
                    found = Some(found.map_or(here, |a| a.with(here)));
                }
            }
            found
        }

        /// Where this picture and `other` differ.
        fn changed(&self, other: &Shot) -> Option<Area> {
            assert_eq!((self.w, self.h), (other.w, other.h), "pictures of one size");
            self.box_of(|x, y| self.at(x, y) != other.at(x, y))
        }

        /// Where a channel of this picture and of `other` differ by more than `most`.
        fn beyond(&self, other: &Shot, most: u8) -> Option<Area> {
            let far = |(a, b): ([u8; 4], [u8; 4])| (0..4).any(|i| a[i].abs_diff(b[i]) > most);
            self.box_of(|x, y| far((self.at(x, y), other.at(x, y))))
        }

        /// The largest difference of a channel between two pictures.
        fn off_by(&self, other: &Shot) -> u8 {
            assert_eq!((self.w, self.h), (other.w, other.h), "pictures of one size");
            let far = |(a, b): (&[u8; 4], &[u8; 4])| (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
            self.px.iter().zip(&other.px).map(far).max().unwrap_or(0)
        }

        /// Draws `top` over this picture with its corner at `x` and `y`, as a canvas of a page does.
        fn draw(&mut self, top: &Shot, x: i64, y: i64) {
            for ty in 0..top.h {
                for tx in 0..top.w {
                    let (px, py) = (x + tx as i64, y + ty as i64);
                    if px < 0 || py < 0 || px >= self.w as i64 || py >= self.h as i64 {
                        continue;
                    }
                    let [r, g, b, a] = top.at(tx, ty);
                    let under = &mut self.px[py as usize * self.w + px as usize];
                    let part = f32::from(a) / 255.;
                    for (u, c) in under.iter_mut().zip([r, g, b, 255]) {
                        *u = (f32::from(c) * part + f32::from(*u) * (1. - part)).round() as u8;
                    }
                }
            }
        }

        /// One pixel of a picture that has one colour: a page stretches it.
        fn flat(&self) -> Shot {
            assert!(self.px.iter().all(|p| p == &self.px[0]), "not of one colour");
            Shot { w: 1, h: 1, px: vec![self.px[0]] }
        }
    }

    // ---- A window that is not there

    struct Stage {
        app: Headless,
        w: usize,
        h: usize,
    }

    impl Stage {
        fn new((width, height): (f64, f64), clear: Color, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Stage {
            let options = WindowOptions { width, height, clear, ..Default::default() };
            let mut app = Headless::new(&options, SCALE as f64, build).expect("a Metal device");
            app.frame();
            Stage { app, w: width as usize * SCALE, h: height as usize * SCALE }
        }

        /// A stage with `el` in its middle, as the example `site` has it.
        fn with(size: (f64, f64), theme: &Theme, el: El) -> Stage {
            Stage::new(size, theme.background, |ui| {
                ui.append(ui.root(), div().size_full().flex_col().items_center().justify_center().child(el));
                Box::new(())
            })
        }

        fn ui(&mut self) -> &mut Ui {
            self.app.ui()
        }

        fn shot(&mut self) -> Shot {
            let straight = |&[b, g, r, a]: &[u8; 4]| match a {
                0 => [0; 4],
                255 => [r, g, b, 255],
                a => [r, g, b, a].map(|c| (u32::from(c) * 255 / u32::from(a)).min(255) as u8).with_alpha(a),
            };
            let bgra = self.app.pixels().expect("pixels");
            Shot { w: self.w, h: self.h, px: bgra.as_chunks::<4>().0.iter().map(straight).collect() }
        }

        /// The frames from now until nothing moves any more, at 60 for each second.
        fn frames(&mut self) -> Vec<Shot> {
            let mut frames = Vec::new();
            loop {
                self.app.frame();
                frames.push(self.shot());
                assert!(frames.len() < 120, "it never comes to rest");
                if !self.ui().wants_frame() {
                    return frames;
                }
            }
        }

        fn last(&mut self) -> Shot {
            self.frames().pop().expect("a frame")
        }

        fn send(&mut self, event: Event) -> &mut Stage {
            self.ui().dispatch(event);
            self
        }

        fn key(&mut self, name: &str) -> &mut Stage {
            self.app.key(&Key { name: name.into(), ..Default::default() });
            self
        }

        /// A press of the primary button at `pos`, and its release there.
        fn click(&mut self, pos: Point) -> &mut Stage {
            self.send(Event::MouseMove { pos }).send(Event::MouseDown { pos }).send(Event::MouseUp { pos })
        }

        /// The node with this role and name, and its box.
        fn part(&mut self, role: Role, label: &str) -> (NodeId, Rect) {
            let found = self.ui().access_tree().into_iter().find(|a| a.role == role && a.label == label);
            let id = found.unwrap_or_else(|| panic!("no {role:?} named {label}")).id;
            (id, self.ui().bounds(id).expect("laid out"))
        }

        fn child(&mut self, id: NodeId, path: &[usize]) -> NodeId {
            path.iter().fold(id, |id, &i| self.ui().children(id)[i])
        }
    }

    trait WithAlpha {
        fn with_alpha(self, a: u8) -> Self;
    }

    impl WithAlpha for [u8; 4] {
        fn with_alpha(self, a: u8) -> [u8; 4] {
            [self[0], self[1], self[2], a]
        }
    }

    // ---- What is kept of a widget

    /// A value of the JSON file. A tile is a picture of the sheet.
    #[derive(Clone, Debug, PartialEq)]
    enum J {
        Tile(usize),
        Num(f64),
        Text(String),
        List(Vec<J>),
        Map(Vec<(String, J)>),
    }

    fn nums(values: impl IntoIterator<Item = f64>) -> J {
        J::List(values.into_iter().map(J::Num).collect())
    }

    fn rect(r: Rect) -> J {
        nums([r.x, r.y, r.w, r.h].map(f64::from))
    }

    fn words<'a>(words: impl IntoIterator<Item = &'a str>) -> J {
        J::List(words.into_iter().map(|w| J::Text(w.into())).collect())
    }

    fn map<const N: usize>(entries: [(&str, J); N]) -> J {
        J::Map(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// A number to four places, which is a tenth of a thousandth of a point.
    fn four(v: f64) -> f64 {
        (v * 1e4).round() / 1e4
    }

    impl J {
        fn write(&self, tiles: &[usize], out: &mut String) {
            let all = |out: &mut String, ends: [char; 2], each: &mut dyn Iterator<Item = (Option<&str>, &J)>| {
                out.push(ends[0]);
                for (i, (key, value)) in each.enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if let Some(key) = key {
                        out.push_str(&format!("{key:?}:"));
                    }
                    value.write(tiles, out);
                }
                out.push(ends[1]);
            };
            match self {
                J::Tile(raw) => out.push_str(&tiles[*raw].to_string()),
                J::Num(v) => out.push_str(&four(*v).to_string()),
                J::Text(s) => out.push_str(&format!("{s:?}")),
                J::List(list) => all(out, ['[', ']'], &mut list.iter().map(|v| (None, v))),
                J::Map(list) => all(out, ['{', '}'], &mut list.iter().map(|(k, v)| (Some(k.as_str()), v))),
            }
        }
    }

    /// The pictures of one widget in one tone.
    #[derive(Default)]
    struct Tape {
        tiles: Vec<Shot>,
        /// Whether to say what is found, once for both tones.
        loud: bool,
    }

    impl Tape {
        fn keep(&mut self, shot: Shot) -> J {
            self.tiles.push(shot);
            J::Tile(self.tiles.len() - 1)
        }

        fn say(&self, what: impl FnOnce() -> String) {
            if self.loud {
                println!("    {}", what());
            }
        }
    }

    /// One part of a widget on its way from look to look. A look is named by
    /// what the part shows, where the pointer is and whether the focus from
    /// the keyboard is on it, such as `on hover focus`.
    struct Walk<'a> {
        stage: &'a mut Stage,
        tape: &'a mut Tape,
        /// Everything the part ever changes is in here.
        area: Area,
        start: Shot,
        at: String,
        looks: Vec<(String, Shot, J)>,
        moves: Vec<J>,
    }

    impl<'a> Walk<'a> {
        fn new(stage: &'a mut Stage, tape: &'a mut Tape, area: Area, at: &str) -> Walk<'a> {
            let start = stage.last();
            let cut = start.cut(area);
            let looks = vec![(at.to_string(), cut.clone(), tape.keep(cut))];
            Walk { stage, tape, area, start, at: at.into(), looks, moves: Vec::new() }
        }

        /// The event `on`, which `act` gives, leads to the look `to`.
        fn go(&mut self, on: &str, to: &str, act: impl FnOnce(&mut Stage)) -> &mut Self {
            act(self.stage);
            let frames = self.stage.frames();
            for frame in &frames {
                let area = frame.changed(&self.start).unwrap_or(self.area);
                assert_eq!(area.with(self.area), self.area, "{on} at {:?} changes more than the part", self.at);
            }
            let cuts: Vec<Shot> = frames.iter().map(|f| f.cut(self.area)).collect();
            let last = cuts.last().expect("a frame");
            match self.looks.iter().find(|(name, ..)| name == to) {
                Some((_, known, _)) => {
                    let off = known.off_by(last);
                    assert_eq!(off, 0, "{on} at {:?} does not lead to {to:?}: {off}", self.at);
                }
                None => {
                    let tile = self.tape.keep(last.clone());
                    self.looks.push((to.into(), last.clone(), tile));
                }
            }
            // The first frame of a transition still shows the look before it.
            if cuts.len() > 2 {
                let tiles = cuts.into_iter().skip(1).map(|cut| self.tape.keep(cut)).collect();
                let names = [self.at.as_str(), on, to].map(|s| J::Text(s.into()));
                let known = |m: &J| matches!(m, J::List(m) if m[..3] == names);
                if !self.moves.iter().any(known) {
                    self.moves.push(J::List(names.into_iter().chain([J::List(tiles)]).collect()));
                }
            }
            self.at = to.into();
            self
        }

        fn json(self, name: &str, kind: &str, bounds: Rect) -> J {
            let looks = self.looks.into_iter().map(|(name, _, tile)| (name, tile)).collect();
            map([
                ("name", J::Text(name.into())),
                ("kind", J::Text(kind.into())),
                ("box", rect(bounds)),
                ("at", nums([self.area.x as f64, self.area.y as f64])),
                ("looks", J::Map(looks)),
                ("moves", J::List(self.moves)),
            ])
        }
    }

    fn moved(pos: Point) -> impl Fn(&mut Stage) {
        move |s| _ = s.send(Event::MouseMove { pos })
    }

    fn down(pos: Point) -> impl Fn(&mut Stage) {
        move |s| _ = s.send(Event::MouseDown { pos })
    }

    fn up(pos: Point) -> impl Fn(&mut Stage) {
        move |s| _ = s.send(Event::MouseUp { pos })
    }

    /// Every look of a button, and the way between them. `clicks` says that a
    /// click leaves the button where it is.
    fn button(stage: &mut Stage, tape: &mut Tape, label: &str, clicks: bool) -> J {
        let (id, bounds) = stage.part(Role::Button, label);
        let on = bounds.center();
        let mut w = Walk::new(stage, tape, Area::around(bounds, 2.), "rest");
        w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
        w.go("leave", "held", moved(NOWHERE)).go("enter", "pressed", moved(on));
        if clicks {
            w.go("up", "hover", up(on)).go("leave", "rest", moved(NOWHERE));
            w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
        }
        w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
        w.go("enter", "hover", moved(on)).go("leave", "rest", moved(NOWHERE));
        w.go("focus", "rest focus", |s| s.ui().focus_visible(id));
        w.go("enter", "hover focus", moved(on)).go("leave", "rest focus", moved(NOWHERE));
        // A press takes the look of the keyboard's focus away.
        w.go("enter", "hover focus", moved(on)).go("down", "pressed", down(on));
        w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
        w.go("focus", "rest focus", |s| {
            s.ui().blur();
            s.ui().focus_visible(id);
        });
        w.go("blur", "rest", |s| s.ui().blur());
        w.json(label, "button", bounds)
    }

    /// Every look of a part that is on or off, which a click changes.
    fn toggle(stage: &mut Stage, tape: &mut Tape, (role, kind): (Role, &str), label: &str, on: bool, pad: f32) -> J {
        let (id, bounds) = stage.part(role, label);
        let at = bounds.center();
        let word = |on: bool| if on { "on" } else { "off" };
        let mut w = Walk::new(stage, tape, Area::around(bounds, pad), word(on));
        for on in [on, !on] {
            let (now, then) = (word(on), word(!on));
            let look = |look: &str| format!("{now} {look}");
            w.go("enter", &look("hover"), moved(at)).go("down", &look("pressed"), down(at));
            w.go("leave", &look("held"), moved(NOWHERE)).go("up", now, up(NOWHERE));
            w.go("focus", &look("focus"), |s| s.ui().focus_visible(id));
            w.go("enter", &look("hover focus"), moved(at)).go("leave", &look("focus"), moved(NOWHERE));
            w.go("key", &format!("{then} focus"), |s| _ = s.key("space"));
            w.go("key", &look("focus"), |s| _ = s.key("space"));
            w.go("blur", now, |s| s.ui().blur());
            w.go("enter", &look("hover"), moved(at)).go("down", &look("pressed"), down(at));
            w.go("up", &format!("{then} hover"), up(at)).go("leave", then, moved(NOWHERE));
        }
        w.json(label, kind, bounds)
    }

    // ---- Letters

    /// The letters of one size: how wide each is, how much closer two of them
    /// stand, and what each looks like at the four places within a pixel. The
    /// widths are in units of the font, which are whole, so a long line adds up
    /// to exactly where Organza has it.
    struct Letters {
        size: f32,
        chars: BTreeMap<char, Letter>,
        kern: BTreeMap<(char, char), i64>,
        ink: Color,
    }

    struct Letter {
        advance: i64,
        /// The picture, and where its corner is from the pen: right of it and above the line.
        looks: Vec<Option<(Shot, i64, i64)>>,
    }

    /// The units of the font in its size.
    const UNITS: f64 = 2048.;

    /// The colon between two capitals or digits, which San Francisco lifts. It
    /// is kept as a letter of its own.
    const LIFTED: char = '\u{2236}';

    /// The letters that `words` are drawn with: the same but for a lifted colon.
    fn drawn(words: &str) -> Vec<char> {
        let mut out: Vec<char> = words.chars().collect();
        for i in 1..out.len().saturating_sub(1) {
            let (a, b) = (out[i - 1], out[i + 1]);
            let tall = |c: char| c.is_ascii_digit() || c.is_uppercase();
            // Not between a Latin and a Cyrillic letter, which are set apart.
            let apart = a.is_alphabetic() && b.is_alphabetic() && a.is_ascii() != b.is_ascii();
            if out[i] == ':' && tall(a) && tall(b) && !apart {
                out[i] = LIFTED;
            }
        }
        out
    }

    impl Letters {
        fn of(chars: &str, size: f32, ink: Color) -> Letters {
            let mut core = CoreText::new(&Renderer::new().expect("a Metal device"));
            let font = core.font(&FontSpec::default());
            let units = |points: f32| {
                let units = f64::from(points) * UNITS / f64::from(size);
                assert!((units - units.round()).abs() < 0.02, "{units} is not whole");
                units.round() as i64
            };
            let chars: BTreeSet<char> = chars.chars().collect();
            let alone: HashMap<char, (u16, f32)> = chars
                .iter()
                .map(|&c| {
                    let run = core.shape(font, size, &c.to_string());
                    (c, (run.glyphs[0].id, run.width))
                })
                .collect();
            let mut kern = BTreeMap::new();
            for (&a, &b) in chars.iter().flat_map(|a| chars.iter().map(move |b| (a, b))) {
                let run = core.shape(font, size, &format!("{a}{b}"));
                let ids: Vec<u16> = run.glyphs.iter().map(|g| g.id).collect();
                assert_eq!(ids, [alone[&a].0, alone[&b].0], "{a}{b} is drawn with other letters");
                let closer = units(run.glyphs[1].x - alone[&a].1);
                if closer != 0 {
                    kern.insert((a, b), closer);
                }
            }
            let metrics = core.shape(font, size, "x").metrics;
            let words = chars.iter().map(|c| (c.to_string(), 0., size)).collect();
            let looks = Letters::looks(words, size, metrics);
            let letter = |(&c, looks)| (c, Letter { advance: units(alone[&c].1), looks });
            let mut letters: BTreeMap<char, Letter> = chars.iter().zip(looks).map(letter).collect();
            if chars.contains(&':') {
                let run = core.shape(font, size, "3:3");
                assert_ne!(run.glyphs[1].id, alone[&':'].0, "the colon of 3:3 is not lifted");
                let (from, advance) = (run.glyphs[1].x, alone[&':'].1);
                let looks = Letters::looks(vec![("3:3".to_string(), from, advance)], size, metrics).remove(0);
                letters.insert(LIFTED, Letter { advance: units(advance), looks });
                for &c in chars.iter().filter(|&&c| drawn(&format!("{c}:3"))[1] == LIFTED) {
                    let before = core.shape(font, size, &format!("{c}:3"));
                    let after = core.shape(font, size, &format!("3:{c}"));
                    let closer = units(before.glyphs[1].x - alone[&c].1);
                    kern.insert((c, LIFTED), closer);
                    kern.insert((LIFTED, c), units(after.glyphs[2].x - after.glyphs[1].x - advance));
                }
                kern.retain(|_, closer| *closer != 0);
            }
            Letters { size, chars: letters, kern, ink }
        }

        /// Draws each of `words` alone, with nothing behind it, at 0, 1/4, 1/2
        /// and 3/4 of a pixel, and keeps what is from the given place on, as
        /// wide as given: a letter, or the one in the middle of three.
        fn looks(
            words: Vec<(String, f32, f32)>,
            size: f32,
            metrics: organza::text::FontMetrics,
        ) -> Vec<Vec<Option<(Shot, i64, i64)>>> {
            // A letter may start left of its pen, so each has room there.
            let (wide, high, before) = ((size * 2.).ceil(), (size * 2.).ceil(), (size / 2.).floor());
            let pen = |phase: usize| wide * phase as f32 + before;
            let page = words.iter().enumerate().fold(div().size_full(), |page, (row, (word, from, _))| {
                (0..4).fold(page, |page, phase| {
                    // In the middle of its quarter, so that no rounding moves it to the next.
                    let left = pen(phase) + phase as f32 / 8. + 1. / 16. - from;
                    let word = text(word.clone()).text_size(size).text_color(Color::BLACK);
                    page.child(div().absolute().left(left).top(high * row as f32).child(word))
                })
            });
            let all = (f64::from(wide * 4.), f64::from(high) * words.len() as f64);
            let shot = Stage::new(all, Color::TRANSPARENT, |ui| {
                ui.append(ui.root(), page);
                Box::new(())
            })
            .shot();
            let s = SCALE as f32;
            let line = TextStyle { size, ..Default::default() }.line_height_px();
            let look = |row: usize, phase: usize| {
                let (_, from, width) = &words[row];
                let room = if *from > 0. { 0. } else { before };
                let (x, y) = (((pen(phase) - room) * s) as usize, (high * row as f32 * s) as usize);
                let w = ((room + width) * s).ceil().min(wide * s) as usize;
                let cell = shot.cut(Area { x, y, w, h: (high * s) as usize });
                let ink = cell.box_of(|x, y| cell.at(x, y)[3] > 0)?;
                let top = high * row as f32;
                let base = ((top + baseline(line, metrics)) * s).round() as i64 - y as i64;
                let left = ink.x as i64 - (room * s) as i64;
                Some((cell.cut(ink), left, base - ink.y as i64))
            };
            (0..words.len()).map(|row| (0..4).map(|phase| look(row, phase)).collect()).collect()
        }

        /// Where each letter of `words` goes, from a pen at `x` points: the
        /// whole pixel, and which of the four places in it.
        fn places(&self, words: &str, x: f64) -> Vec<(&Letter, i64, usize)> {
            let place = |(c, pen): (char, f64)| {
                let px = (x + pen) * SCALE as f64;
                (&self.chars[&c], px.floor() as i64, (((px - px.floor()) * 4.) as usize).min(3))
            };
            drawn(words).into_iter().zip(self.stops(words)).map(place).collect()
        }

        /// Where the caret can stand in `words`: before each letter, and after the last.
        fn stops(&self, words: &str) -> Vec<f64> {
            let points = |units: i64| units as f64 * f64::from(self.size) / UNITS;
            let mut pen = 0;
            let mut before = None;
            let mut out = Vec::new();
            for c in drawn(words) {
                pen += before.and_then(|b| self.kern.get(&(b, c))).unwrap_or(&0);
                out.push(points(pen));
                pen += self.chars[&c].advance;
                before = Some(c);
            }
            out.push(points(pen));
            out
        }

        /// The same letters, of which `part` of the ink is left.
        fn faded(mut self, part: f32) -> Letters {
            let looks = self.chars.values_mut().flat_map(|l| &mut l.looks).flatten();
            for p in looks.flat_map(|(look, ..)| &mut look.px) {
                p[3] = (f32::from(p[3]) * part).round() as u8;
            }
            self
        }

        /// Draws `words` on `shot` from `x` points, on the line at `base` pixels, as `live.js` does.
        fn set(&self, shot: &mut Shot, words: &str, x: f64, base: i64) {
            for (letter, px, phase) in self.places(words, x) {
                if let Some((look, left, top)) = &letter.looks[phase] {
                    shot.draw(&self.inked(look), px + left, base - top);
                }
            }
        }

        fn inked(&self, look: &Shot) -> Shot {
            let [r, g, b] = [self.ink.r, self.ink.g, self.ink.b].map(|c| (c * 255.).round() as u8);
            Shot { px: look.px.iter().map(|p| if p[3] == 0 { [0; 4] } else { [r, g, b, p[3]] }).collect(), ..*look }
        }

        /// How often a letter of `lines` is not where Organza puts it.
        fn misplaced(&self, lines: impl Iterator<Item = (String, f32)>) -> (usize, usize) {
            let mut core = CoreText::new(&Renderer::new().expect("a Metal device"));
            let font = core.font(&FontSpec::default());
            let (mut wrong, mut all) = (0, 0);
            for (line, x) in lines {
                let run = core.shape(font, self.size, &line);
                assert_eq!(run.glyphs.len(), line.chars().count());
                for (g, (_, px, phase)) in run.glyphs.iter().zip(self.places(&line, f64::from(x))) {
                    let dev = (x + g.x) * SCALE as f32;
                    all += 1;
                    wrong += usize::from((dev.floor() as i64, ((dev - dev.floor()) * 4.) as usize) != (px, phase));
                }
            }
            (wrong, all)
        }

        fn json(&self, tape: &mut Tape) -> J {
            let mut letters = Vec::new();
            for (c, letter) in &self.chars {
                let looks = letter.looks.iter().flatten().map(|(look, left, top)| {
                    let tile = tape.keep(self.inked(look));
                    J::List(vec![tile, J::Num(*left as f64), J::Num(*top as f64)])
                });
                let entry = std::iter::once(J::Num(letter.advance as f64)).chain(looks).collect();
                letters.push((c.to_string(), J::List(entry)));
            }
            // For each letter, how much closer the ones stand that may follow it.
            let mut kern: BTreeMap<char, BTreeMap<String, String>> = BTreeMap::new();
            for ((a, b), closer) in &self.kern {
                kern.entry(*a).or_default().entry(closer.to_string()).or_default().push(*b);
            }
            let after = |by: BTreeMap<String, String>| by.into_iter().map(|(v, bs)| (v, J::Text(bs))).collect();
            let kern = kern.into_iter().map(|(a, by)| (a.to_string(), J::Map(after(by)))).collect();
            let size = J::Num(f64::from(self.size));
            map([("size", size), ("letters", J::Map(letters)), ("kern", J::Map(kern))])
        }
    }

    /// Where the letters stand in a line of the height `line`, from its top.
    fn baseline(line: f32, metrics: organza::text::FontMetrics) -> f32 {
        (line - (metrics.ascent + metrics.descent)) * 0.5 + metrics.ascent
    }

    /// The pixel row the letters of the text `id` stand on, and the x of its first pen in points.
    fn line_of(stage: &mut Stage, id: NodeId, size: f32) -> (f32, i64) {
        let mut core = CoreText::new(&Renderer::new().expect("a Metal device"));
        let font = core.font(&FontSpec::default());
        let metrics = core.shape(font, size, "x").metrics;
        let b = stage.ui().bounds(id).expect("laid out");
        (b.x, ((b.y + baseline(b.h, metrics)) * SCALE as f32).round() as i64)
    }

    /// Stops when two pictures differ by more than the rounding of a colour that shows through.
    fn same(what: &str, made: &Shot, real: &Shot, most: u8) -> u8 {
        let off = made.off_by(real);
        assert!(off <= most, "{what}: off by {off} in {:?}", made.beyond(real, most));
        off
    }

    // ---- The widgets

    /// What a widget is on the page: the size of its stage in points, and the rest of its JSON file.
    type Kept = ((f64, f64), Vec<(&'static str, J)>);
    type Record = fn(&Theme, &mut Tape, &Still) -> Kept;

    /// The still picture that the page shows before a widget is alive.
    struct Still(Option<Shot>);

    impl Still {
        fn check(&self, tape: &Tape, first: &Shot) {
            if let Some(still) = &self.0 {
                same("the still picture", first, still, 0);
                tape.say(|| "starts as the still picture, to the pixel".into());
            }
        }
    }

    fn record_button(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 140.);
        let mut stage = Stage::with(size, t, buttons(t));
        let base = stage.last();
        still.check(tape, &base);
        let archive = stage.part(Role::Button, "Archive").1;
        // It is off: nothing the pointer does may change it.
        for event in [Event::MouseMove { pos: archive.center() }, Event::MouseDown { pos: archive.center() }] {
            assert!(stage.send(event).last() == base, "a disabled button reacts");
        }
        stage.send(Event::MouseUp { pos: archive.center() }).send(Event::MouseMove { pos: NOWHERE }).frames();
        let parts = vec![
            button(&mut stage, tape, "Cancel", true),
            button(&mut stage, tape, "Save", true),
            map([("name", J::Text("Archive".into())), ("kind", J::Text("disabled".into())), ("box", rect(archive))]),
        ];
        (size, vec![("base", tape.keep(base)), ("parts", J::List(parts))])
    }

    fn record_checkbox(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 150.);
        let mut stage = Stage::with(size, t, notices(t));
        let base = stage.last();
        still.check(tape, &base);
        let kind = (Role::CheckBox, "checkbox");
        let parts = vec![
            toggle(&mut stage, tape, kind, "Notify me", true, 4.),
            toggle(&mut stage, tape, kind, "Send the newsletter", false, 4.),
        ];
        (size, vec![("base", tape.keep(base)), ("parts", J::List(parts))])
    }

    fn record_switch(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 120.);
        let mut stage = Stage::with(size, t, wifi(t));
        let base = stage.last();
        still.check(tape, &base);
        // The switch has no name of its own: the label is beside it.
        let parts = vec![toggle(&mut stage, tape, (Role::Switch, "switch"), "", true, 2.)];
        (size, vec![("base", tape.keep(base)), ("name", J::Text("Wi-Fi".into())), ("parts", J::List(parts))])
    }

    fn record_slider(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 120.);
        let mut stage = Stage::with(size, t, volume(t));
        let base = stage.last();
        still.check(tape, &base);
        let (id, bounds) = stage.part(Role::Slider, "");
        let inside = Area::around(bounds, 0.);
        let around = Area::around(bounds, 4.);
        // The knob is 18 points wide, and its middle goes from 9 points inside one end to 9 inside the other.
        let (knob, steps) = (18 * SCALE, inside.w - 18 * SCALE);
        let to = |i: usize| point(bounds.x + 9. + i as f32 / SCALE as f32, bounds.y + 10.);
        stage.send(Event::MouseDown { pos: to(0) });
        let at = |stage: &mut Stage, i: usize| stage.send(Event::MouseMove { pos: to(i) }).last();
        let (empty, full) = (at(&mut stage, 0), at(&mut stage, steps));
        // Left of the knob every picture is the full one and right of it the
        // empty one, so what is kept for each step is the knob and 6 pixels each side.
        let room = 6;
        let mut knobs: Vec<Knob> = Vec::new();
        for i in 0..=steps {
            let shot = at(&mut stage, i);
            // The full part has round ends, so it is no full one before it has room for both.
            let left = inside.x + if i < 3 * room { 0 } else { i - room };
            let right = (inside.x + i + knob + room).min(inside.x + inside.w);
            let window = Area { x: left, w: right - left, ..inside };
            let mut made = empty.clone();
            made.draw(&full.cut(Area { w: left - inside.x, ..inside }), inside.x as i64, inside.y as i64);
            made.draw(&shot.cut(window), window.x as i64, window.y as i64);
            assert!(made == shot, "the slider at {i} is not made of its pieces: {:?}", made.changed(&shot));
            let cut = shot.cut(window);
            if knobs.last().is_none_or(|k| k.look != cut) {
                knobs.push(Knob { from: i, back: inside.x + i - left, tile: tape.keep(cut.clone()), look: cut });
            }
        }
        stage.send(Event::MouseUp { pos: to(steps) });
        // An arrow key moves the knob by a twentieth.
        stage.ui().focus_visible(id);
        for _ in 0..8 {
            stage.key("left");
        }
        let focused = stage.last();
        let i = (0.6 * steps as f32).round() as usize;
        // The frame of the focus with nothing in it, to lie over any of them.
        let none = Color::TRANSPARENT;
        let bare = Theme { background: none, surface: none, border: none, text: none, accent: none, ..t.clone() };
        let mut ghost = Stage::with(size, &bare, volume(&bare));
        let id = ghost.part(Role::Slider, "").0;
        ghost.ui().focus_visible(id);
        let ring = ghost.last().cut(around);
        let mut made = empty.clone();
        made.draw(&slid(&empty.cut(inside), &full.cut(inside), &knobs, i), inside.x as i64, inside.y as i64);
        made.draw(&ring, around.x as i64, around.y as i64);
        same("the slider with the focus", &made, &focused, 1);
        tape.say(|| format!("{} places of the knob, from {} pictures of it", steps + 1, knobs.len()));
        let entry = |k: Knob| J::List(vec![J::Num(k.from as f64), k.tile, J::Num(k.back as f64)]);
        let knobs = knobs.into_iter().map(entry).collect();
        let kept = vec![
            ("base", tape.keep(base)),
            ("box", rect(bounds)),
            ("empty", tape.keep(empty.cut(inside))),
            ("full", tape.keep(full.cut(inside))),
            ("ring", J::List(vec![tape.keep(ring), J::Num(around.x as f64), J::Num(around.y as f64)])),
            ("steps", J::Num(steps as f64)),
            ("knob", J::List(knobs)),
            ("name", J::Text("Volume".into())),
            ("value", J::Num(0.4)),
            ("key", J::Num(0.05)),
        ];
        (size, kept)
    }

    /// The knob of the slider and what is beside it, from the step `from` until the next one.
    struct Knob {
        from: usize,
        /// How far left of the knob the picture starts.
        back: usize,
        look: Shot,
        tile: J,
    }

    /// The slider with its knob at `i`, put together from its pieces.
    fn slid(empty: &Shot, full: &Shot, knobs: &[Knob], i: usize) -> Shot {
        let knob = knobs.iter().rev().find(|k| k.from <= i).expect("a picture for each place");
        let left = i - knob.back;
        let mut made = empty.clone();
        made.draw(&full.cut(Area { x: 0, y: 0, w: left, h: full.h }), 0, 0);
        made.draw(&knob.look, left as i64, 0);
        made
    }

    fn record_select(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 230.);
        let make = |chosen: usize| {
            Stage::new(size, t.background, |ui| {
                let field = t.select(&SIZES, chosen, |_, _| {});
                ui.append(ui.root(), div().size_full().pt(28.).flex_col().items_center().child(field));
                Box::new(())
            })
        };
        let field_of = |stage: &mut Stage| {
            let page = stage.ui().root();
            let field = stage.child(page, &[0, 0]);
            (field, stage.ui().bounds(field).expect("laid out"))
        };
        let shut: Vec<Shot> = (0..SIZES.len()).map(|c| make(c).last()).collect();
        let open: Vec<Shot> = (0..SIZES.len())
            .map(|c| {
                let mut stage = make(c);
                let (_, bounds) = field_of(&mut stage);
                let by_hand = stage.click(bounds.center()).last();
                stage.key("escape").key("down").frames();
                let menu = stage.ui().overlays()[0];
                let row = stage.child(menu, &[c]);
                assert_eq!(stage.ui().focused(), Some(row));
                // A key shows the focus on the option, and changes nothing else: the row has a look for that.
                let place = Area::around(stage.ui().bounds(row).expect("laid out"), 0.);
                let changed = stage.last().changed(&by_hand).expect("the focus shows");
                assert_eq!(changed.with(place), place, "the menu looks the same however it opened");
                by_hand
            })
            .collect();
        still.check(tape, &open[1]);
        // The shadow of the menu lies on the field too.
        let over = {
            let mut stage = make(1);
            let (_, bounds) = field_of(&mut stage);
            stage.click(bounds.center()).frames();
            let menu = stage.ui().overlays()[0];
            Area::around(stage.ui().bounds(menu).expect("laid out"), 28.).with(Area::around(bounds, 0.))
        };
        for area in shut.iter().zip(&open).filter_map(|(a, b)| a.changed(b)) {
            assert_eq!(area.with(over), over, "the menu changes more than its place");
        }

        // The field, with each of the options in it.
        let mut fields = Vec::new();
        for (c, name) in SIZES.iter().enumerate() {
            let mut stage = make(c);
            let (id, bounds) = field_of(&mut stage);
            let on = bounds.center();
            let mut w = Walk::new(&mut stage, tape, Area::around(bounds, 2.), "rest");
            w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
            w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
            w.go("focus", "rest focus", |s| s.ui().focus_visible(id));
            w.go("enter", "hover focus", moved(on)).go("leave", "rest focus", moved(NOWHERE));
            fields.push(w.json(name, "field", bounds));
        }

        // Each option, as the one that is chosen and as one that is not.
        let mut rows = Vec::new();
        for (r, name) in SIZES.iter().enumerate() {
            for chosen in [false, true] {
                let mut stage = make(if chosen { r } else { (r + 1) % SIZES.len() });
                let (_, bounds) = field_of(&mut stage);
                stage.click(bounds.center()).send(Event::MouseMove { pos: NOWHERE }).frames();
                let menu = stage.ui().overlays()[0];
                let row = stage.child(menu, &[r]);
                let bounds = stage.ui().bounds(row).expect("laid out");
                let on = bounds.center();
                let mut w = Walk::new(&mut stage, tape, Area::around(bounds, 0.), "rest");
                w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
                w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
                w.go("focus", "rest focus", |s| s.ui().focus_visible(row));
                w.go("enter", "hover focus", moved(on)).go("leave", "rest focus", moved(NOWHERE));
                rows.push(w.json(name, if chosen { "chosen" } else { "option" }, bounds));
            }
        }

        // What the page does by itself: a choice closes the menu and shows in the field.
        let mut stage = make(1);
        let (_, bounds) = field_of(&mut stage);
        stage.click(bounds.center()).frames();
        let menu = stage.ui().overlays()[0];
        let last = stage.child(menu, &[2]);
        let on = stage.ui().bounds(last).expect("laid out").center();
        stage.click(on).send(Event::MouseMove { pos: NOWHERE });
        assert!(stage.last() == shut[2], "a choice by hand leaves the field at rest");
        let mut stage = make(1);
        let (field, _) = field_of(&mut stage);
        stage.ui().focus_visible(field);
        for name in ["down", "down", "enter"] {
            stage.key(name);
        }
        let after = stage.last();
        tape.say(|| {
            format!("a choice by key leaves the focus {}", if after == shut[2] { "unseen" } else { "in sight" })
        });

        let menus = open.iter().map(|shot| tape.keep(shot.cut(over))).collect();
        let kept = vec![
            ("base", tape.keep(shut[1].clone())),
            ("name", J::Text("Size".into())),
            ("options", words(SIZES)),
            ("chosen", J::Num(1.)),
            ("fields", J::List(fields)),
            ("over", over.json()),
            ("menus", J::List(menus)),
            ("rows", J::List(rows)),
        ];
        (size, kept)
    }

    const HINT: &str = "Right-click or hold";

    fn record_menu(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 220.);
        let first = point(100., 34.);
        // The menu hides the words that say how to open it.
        let make = |theme: Theme, clear: Color| {
            Stage::new(size, clear, |ui| {
                let hint = text(HINT).text_size(theme.text_size).text_color(theme.muted);
                let page = div().size_full().flex_col().items_center().justify_center().child(hint);
                let on_press = move |ui: &mut Ui, _: NodeId, e: organza::PressEvent| {
                    if e.button == PointerButton::Secondary {
                        open_note_menu(ui, &theme, e.pos);
                    }
                    e.button == PointerButton::Secondary
                };
                ui.append(ui.root(), page.on_press(on_press));
                Box::new(())
            })
        };
        let open = |stage: &mut Stage, pos: Point| {
            stage.send(Event::ButtonDown { pos, button: PointerButton::Secondary });
            stage.send(Event::MouseMove { pos: NOWHERE }).last()
        };
        let mut stage = make(t.clone(), t.background);
        let base = stage.last();
        let opened = open(&mut stage, first);
        still.check(tape, &stage.key("down").last());
        let menu = stage.ui().overlays()[0];
        let bounds = stage.ui().bounds(menu).expect("laid out");
        assert_eq!((bounds.x, bounds.y), (first.x, first.y));

        // The menu and its shadow with nothing behind them, to lie anywhere.
        let mut ghost = make(Theme { muted: Color::TRANSPARENT, ..t.clone() }, Color::TRANSPARENT);
        assert!(ghost.last().px.iter().all(|p| p[3] == 0), "nothing but the menu");
        ghost = make(t.clone(), Color::TRANSPARENT);
        let words = ghost.last();
        let alone = open(&mut ghost, first);
        let area = alone.changed(&words).expect("a menu");
        let mut loose = alone.cut(area);
        // The words behind the shadow, if any, are no part of the menu.
        assert!(
            words
                .box_of(|x, y| words.at(x, y)[3] > 0)
                .is_some_and(|w| Area::around(bounds, 0.).with(w) == Area::around(bounds, 0.))
        );
        for p in &mut loose.px {
            // A shadow is black, and what is left of its colour is rounding.
            if p[3] < 255 && p[..3].iter().all(|&c| c < 8) {
                p[..3].fill(0);
            }
        }
        let mut made = base.clone();
        made.draw(&loose, area.x as i64, area.y as i64);
        let off = same("the loose menu", &made, &opened, 2);
        tape.say(|| format!("the menu over the page is off by {off} of 255 at most"));

        let mut rows = Vec::new();
        for (i, name) in ["Open", "Copy", "", "Delete"].into_iter().enumerate().filter(|(_, n)| !n.is_empty()) {
            let mut stage = make(t.clone(), t.background);
            open(&mut stage, first);
            let menu = stage.ui().overlays()[0];
            let row = stage.child(menu, &[i]);
            let b = stage.ui().bounds(row).expect("laid out");
            let on = b.center();
            let mut w = Walk::new(&mut stage, tape, Area::around(b, 0.), "rest");
            w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
            w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
            w.go("enter", "hover", moved(on)).go("leave", "rest", moved(NOWHERE));
            w.go("key", "hover", |s| s.ui().focus_visible(row));
            rows.push(w.json(name, "item", b));
        }

        // Somewhere else, and near a corner, where it moves to fit.
        for pos in [point(61., 20.), point(390., 210.)] {
            let mut stage = make(t.clone(), t.background);
            let real = open(&mut stage, pos);
            let menu = stage.ui().overlays()[0];
            let b = stage.ui().bounds(menu).expect("laid out");
            let near = |at: f32, size: f32, room: f32| at.min(room - size - 8.).max(8.);
            assert_eq!((b.x, b.y), (near(pos.x, b.w, size.0 as f32), near(pos.y, b.h, size.1 as f32)));
            let mut made = base.clone();
            let by = |to: f32, from: f32| ((to - from) * SCALE as f32) as i64;
            made.draw(&loose, area.x as i64 + by(b.x, first.x), area.y as i64 + by(b.y, first.y));
            same("the menu at another place", &made, &real, 2);
        }
        let kept = vec![
            ("base", tape.keep(base)),
            ("name", J::Text("Note".into())),
            ("menu", tape.keep(loose)),
            ("at", nums([area.x, area.y].map(|v| v as f64))),
            ("box", rect(bounds)),
            ("margin", J::Num(8.)),
            ("rows", J::List(rows)),
        ];
        (size, kept)
    }

    fn record_dialog(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (440., 280.);
        let make = || {
            let theme = t.clone();
            Stage::with(size, t, t.button("Delete file").on_click(move |ui, _| ask_to_delete(ui, &theme)))
        };
        let mut stage = make();
        let shut = stage.last();
        let on = stage.part(Role::Button, "Delete file").1.center();
        let open = stage.click(on).send(Event::MouseMove { pos: NOWHERE }).last();
        still.check(tape, &open);
        // A key opens it with the focus in sight on the first answer, which is a look of that answer.
        let mut by_key = make();
        let opener = by_key.part(Role::Button, "Delete file").0;
        by_key.ui().focus_visible(opener);
        by_key.key("enter").frames();
        let first = by_key.part(Role::Button, "Cancel");
        assert_eq!(by_key.ui().focused(), Some(first.0));
        let (place, changed) = (Area::around(first.1, 2.), by_key.last().changed(&open).expect("the focus shows"));
        assert_eq!(changed.with(place), place, "the dialog looks the same however it opened");
        // Every way out leads back to the page.
        for way in ["Cancel", "Delete", "escape", "outside"] {
            let mut stage = make();
            stage.click(on).frames();
            match way {
                "escape" => _ = stage.key("escape"),
                "outside" => _ = stage.click(NOWHERE),
                label => {
                    let at = stage.part(Role::Button, label).1.center();
                    stage.click(at).send(Event::MouseMove { pos: NOWHERE });
                }
            }
            assert!(stage.ui().overlays().is_empty(), "{way} closes the dialog");
            stage.send(Event::MouseMove { pos: NOWHERE });
            assert!(stage.last() == shut, "{way} leaves the page as it was");
        }
        let again = button(&mut make(), tape, "Delete file", false);
        let mut answers = Vec::new();
        for label in ["Cancel", "Delete"] {
            let mut stage = make();
            stage.click(on).send(Event::MouseMove { pos: NOWHERE }).frames();
            answers.push(button(&mut stage, tape, label, false));
        }
        let mut stage = make();
        stage.click(on).frames();
        let backdrop = stage.ui().overlays()[0];
        let panel = stage.child(backdrop, &[0]);
        let panel = stage.ui().bounds(panel).expect("laid out");
        let kept = vec![
            ("base", tape.keep(shut)),
            ("name", J::Text("Delete this file?".into())),
            ("dialog", tape.keep(open)),
            ("panel", rect(panel)),
            ("again", again),
            ("parts", J::List(answers)),
        ];
        (size, kept)
    }

    fn record_tooltip(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 160.);
        let mut stage = Stage::with(size, t, copy_link(t));
        let base = stage.last();
        let (id, bounds) = stage.part(Role::Button, "Copy link");
        let on = bounds.center();
        still.check(tape, &stage.send(Event::MouseMove { pos: on }).last());
        let tip = stage.ui().overlays()[0];
        let tip = stage.ui().bounds(tip).expect("laid out");
        stage.send(Event::MouseMove { pos: NOWHERE }).frames();
        let area = Area::around(bounds, 2.).with(Area::around(tip, 1.));
        let mut w = Walk::new(&mut stage, tape, area, "rest");
        w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
        w.go("up", "hover quiet", up(on)).go("leave", "rest", moved(NOWHERE));
        w.go("enter", "hover", moved(on)).go("down", "pressed", down(on));
        w.go("leave", "held", moved(NOWHERE)).go("up", "rest", up(NOWHERE));
        // The key itself: a focus that code moves after a click shows no tip.
        w.go("focus", "rest focus", |s| {
            s.ui().blur();
            s.key("tab");
            assert_eq!(s.ui().focused(), Some(id));
        });
        w.go("enter", "hover focus", moved(on)).go("leave", "rest focus", moved(NOWHERE));
        let part = w.json("Copy link", "button", bounds);
        let kept = vec![("base", tape.keep(base)), ("tip", J::Text(TIP.into())), ("parts", J::List(vec![part]))];
        (size, kept)
    }

    fn record_counter(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (320., 200.);
        let make = |theme: &Theme| {
            Stage::new(size, theme.background, |ui| {
                counter(ui, theme);
                Box::new(())
            })
        };
        let base = make(&Theme { text: Color::TRANSPARENT, ..t.clone() }).last();
        let mut stage = make(t);
        still.check(tape, &stage.last());
        let on = stage.part(Role::Button, "Add one").1.center();
        let page = stage.ui().root();
        let label = stage.child(page, &[0, 0]);
        let letters = Letters::of("0123456789", 48., t.text);
        let (_, base_line) = line_of(&mut stage, label, 48.);
        stage.send(Event::MouseMove { pos: on });
        let empty = make(&Theme { text: Color::TRANSPARENT, ..t.clone() }).send(Event::MouseMove { pos: on }).last();
        let mut most = 0;
        for n in 1..=1200 {
            stage.click(on);
            if n > 120 && n % 90 != 0 {
                continue;
            }
            let real = stage.last();
            let words = n.to_string();
            let mut made = empty.clone();
            letters.set(&mut made, &words, (size.0 - letters.stops(&words)[words.len()]) / 2., base_line);
            most = most.max(same(&format!("the count {n}"), &made, &real, 2));
        }
        tape.say(|| format!("counts from 1 to 1200 are off by {most} of 255 at most"));
        let part = button(&mut make(t), tape, "Add one", false);
        let kept = vec![
            ("base", tape.keep(base)),
            ("type", letters.json(tape)),
            ("line", J::Num(base_line as f64)),
            ("parts", J::List(vec![part])),
        ];
        (size, kept)
    }

    fn record_scroll_area(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 200.);
        let none = Color::TRANSPARENT;
        let mut stage = Stage::with(size, t, threads(t));
        still.check(tape, &stage.last());
        let page = stage.ui().root();
        let area = stage.child(page, &[0, 0]);
        let view = stage.child(area, &[0]);
        let bounds = stage.ui().bounds(area).expect("laid out");
        let v = stage.ui().bounds(view).expect("laid out");
        let metrics = stage.ui().scroll_metrics(view).expect("it scrolls");
        let empty = Theme { text: none, muted: none, ..t.clone() };
        let base = Stage::with(size, &empty, threads(&empty)).last();

        let frame = Area::around(v, 0.);
        let letters = Letters::of("Thread 0123456789", 15., t.text);
        let content = stage.child(view, &[0]);
        let rows: Vec<(f32, i64)> = (0..40)
            .map(|i| {
                let label = stage.child(content, &[i, 0]);
                line_of(&mut stage, label, 15.)
            })
            .collect();
        assert!(rows.iter().all(|r| r.0 == rows[0].0), "the rows start in one column");
        let high = (metrics.content.h * SCALE as f32).round() as usize;

        // The thumb with nothing behind it.
        let ghost = Theme { text: none, surface: none, background: none, ..t.clone() };
        let alone = Stage::with(size, &ghost, threads(&ghost)).last();
        let thumb = alone.box_of(|x, y| alone.at(x, y)[3] > 0).expect("a thumb");
        let thumb_tile = alone.cut(thumb);

        let most = metrics.content.h - metrics.view.h;
        let travel = frame.h - thumb.h;
        let mut off = 0;
        for y in [0., 0.5, 13., 77.5, 400., 700.5, 1000., most] {
            stage.ui().scroll_to(view, y);
            let real = stage.last();
            let at = (y * SCALE as f32).round() as usize;
            let mut made = base.clone();
            let mut view = made.cut(frame);
            for (i, (x, line)) in rows.iter().enumerate() {
                let x = f64::from(*x) - (frame.x / SCALE) as f64;
                letters.set(&mut view, &format!("Thread {}", i + 1), x, line - (frame.y + at) as i64);
            }
            made.draw(&view, frame.x as i64, frame.y as i64);
            let down = (travel as f32 * y / most).round() as usize;
            made.draw(&thumb_tile, thumb.x as i64, (thumb.y + down) as i64);
            // The thumb stands between two pixels. Here it is on the nearest one, so its ends differ.
            let ends = Area { x: thumb.x, y: frame.y, w: thumb.w, h: frame.h };
            let far = made.box_of(|x, y| !ends.holds(x, y) && made.at(x, y) != real.at(x, y));
            assert!(far.is_none(), "the rows at {y} are not where Organza puts them: {far:?}");
            off = off.max(made.off_by(&real));
        }
        tape.say(|| format!("rows are exact, and the thumb is off by {off} of 255 at its ends"));
        let kept = vec![
            ("base", tape.keep(base)),
            ("box", rect(bounds)),
            ("view", frame.json()),
            ("type", letters.json(tape)),
            ("text", words(["Thread ", ""])),
            ("count", J::Num(40.)),
            ("x", J::Num(f64::from(rows[0].0))),
            ("lines", nums(rows.iter().map(|r| (r.1 - frame.y as i64) as f64))),
            ("thumb", J::List(vec![tape.keep(thumb_tile), J::Num(thumb.x as f64), J::Num(thumb.y as f64)])),
            ("content", J::Num(high as f64)),
        ];
        (size, kept)
    }

    fn record_virtual_list(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 240.);
        let make = |theme: &Theme| Stage::new(size, theme.background, |ui| Box::new(Inbox::new(ui, theme.clone())));
        let bare = make(&Theme { text: Color::TRANSPARENT, ..t.clone() }).last();
        let row = 44 * SCALE;
        let fill = |i: usize| bare.cut(Area { x: 0, y: i * row, w: bare.w, h: row }).flat();
        let fills = [fill(0), fill(1)];
        let mut stage = make(t);
        still.check(tape, &stage.last());
        let page = stage.ui().root();
        let list = stage.child(page, &[0]);
        // The first child is the space above the rows that are there.
        let label = stage.child(list, &[1, 0]);
        let letters = Letters::of("Mesagof 0123456789,", 15., t.text);
        let (x, line) = line_of(&mut stage, label, 15.);
        let (wrong, all) = letters.misplaced((0..ROWS).map(|i| (message(i), x)));
        assert!(wrong * 1000 < all, "{wrong} of {all} letters are misplaced");
        let compose = |top: usize| {
            let mut made = bare.clone();
            for i in top / row..=((top + bare.h - 1) / row).min(ROWS - 1) {
                let y = (i * row) as i64 - top as i64;
                let band = Shot { w: bare.w, h: row, px: vec![fills[i % 2].px[0]; bare.w * row] };
                made.draw(&band, 0, y);
                letters.set(&mut made, &message(i), f64::from(x), y + line);
            }
            made
        };
        let mut most = 0;
        for top in [0, 1, 45, 8_801, 880_000, 1_000_037] {
            stage.ui().scroll_to(list, top as f32 / SCALE as f32);
            let real = stage.last();
            most = most.max(same(&format!("the list at {top}"), &compose(top), &real, 2));
        }
        stage.ui().scroll_to(list, f32::MAX);
        most = most.max(same("the end of the list", &compose(ROWS * row - bare.h), &stage.last(), 2));
        tape.say(|| format!("rows are off by {most} of 255 at most, and {wrong} of {all} letters by 1/4 pixel"));
        let kept = vec![
            ("base", J::List(vec![tape.keep(fills[0].clone()), tape.keep(fills[1].clone())])),
            ("type", letters.json(tape)),
            ("text", words(["Message ", " of 100,000"])),
            ("count", J::Num(ROWS as f64)),
            ("row", J::Num(row as f64)),
            ("x", J::Num(f64::from(x))),
            ("line", J::Num(line as f64)),
        ];
        (size, kept)
    }

    fn record_virtual_grid(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (420., 240.);
        let make = |theme: &Theme| Stage::new(size, theme.background, |ui| Box::new(Shelf::new(ui, theme.clone())));
        let bare = make(&Theme { text: Color::TRANSPARENT, ..t.clone() }).last();
        let mut stage = make(t);
        still.check(tape, &stage.last());
        let page = stage.ui().root();
        let view = stage.child(page, &[0]);
        let body = stage.child(view, &[0]);
        let content = stage.ui().scroll_metrics(view).expect("it scrolls").content.h;
        let letters = Letters::of("Swatch 0123456789", 14., t.text);
        let mut columns = Vec::new();
        for i in 0..3 {
            let cell = stage.child(body, &[i]);
            let b = stage.ui().bounds(cell).expect("laid out");
            let label = stage.child(cell, &[0]);
            let (x, line) = line_of(&mut stage, label, 14.);
            let left = (b.x * SCALE as f32).round() as usize;
            let right = ((b.x + b.w) * SCALE as f32).round() as usize;
            let area = Area { x: left, y: 16 * SCALE, w: right - left, h: 64 * SCALE };
            columns.push((area, bare.cut(area), x, line - area.y as i64));
        }
        let pitch = (64 + 10) * SCALE;
        let blank = bare.cut(Area { x: 0, y: 0, w: bare.w, h: 8 }).flat();
        let compose = |top: usize| {
            let mut made = Shot { px: vec![blank.px[0]; bare.w * bare.h], ..bare.clone() };
            for r in top.saturating_sub(16 * SCALE) / pitch..=(top + bare.h) / pitch {
                for (c, (area, cell, x, line)) in columns.iter().enumerate().filter(|(c, _)| r * 3 + c < ROWS) {
                    let y = (area.y + r * pitch) as i64 - top as i64;
                    made.draw(cell, area.x as i64, y);
                    letters.set(&mut made, &swatch(r * 3 + c), f64::from(*x), y + line);
                }
            }
            made
        };
        let mut most = 0;
        for top in [0, 3, 149, 9_000, 800_001] {
            stage.ui().scroll_to(view, top as f32 / SCALE as f32);
            let real = stage.last();
            most = most.max(same(&format!("the grid at {top}"), &compose(top), &real, 3));
        }
        let lines = (0..ROWS).map(|i| (swatch(i), columns[i % 3].2));
        let (wrong, all) = letters.misplaced(lines);
        assert!(wrong * 1000 < all, "{wrong} of {all} letters are misplaced");
        tape.say(|| format!("cells are off by {most} of 255 at most, and {wrong} of {all} letters by 1/4 pixel"));
        let columns = columns.into_iter().map(|(area, cell, x, line)| {
            J::List(vec![J::Num(area.x as f64), tape.keep(cell), J::Num(f64::from(x)), J::Num(line as f64)])
        });
        let columns = J::List(columns.collect());
        let kept = vec![
            ("base", J::List(vec![tape.keep(blank)])),
            ("type", letters.json(tape)),
            ("text", words(["Swatch ", ""])),
            ("count", J::Num(ROWS as f64)),
            ("row", J::Num(pitch as f64)),
            ("top", J::Num((16 * SCALE) as f64)),
            ("columns", columns),
            ("content", J::Num((f64::from(content) * SCALE as f64).round())),
        ];
        (size, kept)
    }

    /// The letters that the text field knows.
    fn alphabet() -> String {
        (' '..='~').chain('А'..='я').chain(['Ё', 'ё']).collect()
    }

    fn name_field(theme: &Theme) -> El {
        div()
            .flex_col()
            .gap(10.)
            .child(theme.text_field("").placeholder("Name").w(260.))
            .child(theme.text_field("Ada Lovelace").w(260.))
    }

    /// Where a text field shows its text, in points, and what it draws beside the letters.
    struct Line {
        /// The box the text is cut to.
        view: Rect,
        base: i64,
        /// The caret, and the row of its top.
        caret: (Shot, i64),
        /// One column of the fill behind selected letters, and the row of its top.
        chosen: (Shot, i64),
    }

    impl Line {
        /// The least scroll from `scroll` that shows the caret at `caret`, as Organza finds it.
        fn follow(&self, scroll: f64, caret: f64, width: f64) -> f64 {
            let (room, end) = (f64::from(self.view.w), caret + CARET);
            let to = if caret < scroll {
                caret
            } else if end > scroll + room {
                end - room
            } else {
                scroll
            };
            to.clamp(0., (width + CARET - room).max(0.))
        }

        /// Draws `words` with the letters `chosen` selected and the caret at `caret`, as `live.js` does.
        fn set(&self, shot: &mut Shot, l: &Letters, words: &str, chosen: (usize, usize), caret: usize, scroll: f64) {
            let area = Area::around(self.view, 0.);
            let mut view = shot.cut(area);
            let stops = l.stops(words);
            let px = |x: f64| (x - scroll) * SCALE as f64;
            let (from, to) = (px(stops[chosen.0]), px(stops[chosen.1]));
            for x in 0..area.w {
                // The first and the last column are covered in part, and not
                // drawn when their middle is outside.
                let part = (to.min(x as f64 + 1.) - from.max(x as f64)).clamp(0., 1.);
                if part < 0.5 {
                    continue;
                }
                let mut column = self.chosen.0.clone();
                column.px.iter_mut().for_each(|p| p[3] = (f64::from(p[3]) * part).round() as u8);
                view.draw(&column, x as i64, self.chosen.1 - area.y as i64);
            }
            l.set(&mut view, words, -scroll, self.base - area.y as i64);
            view.draw(&self.caret.0, px(stops[caret]).floor() as i64, self.caret.1 - area.y as i64);
            shot.draw(&view, area.x as i64, area.y as i64);
        }
    }

    /// The width of the caret, in points.
    const CARET: f64 = 1.5;

    fn record_text_field(t: &Theme, tape: &mut Tape, still: &Still) -> Kept {
        let size = (400., 180.);
        let none = Color::TRANSPARENT;
        let field_of = |stage: &mut Stage, i: usize| {
            let page = stage.ui().root();
            let field = stage.child(page, &[0, 0, i]);
            (field, stage.ui().bounds(field).expect("laid out"))
        };
        let mut stage = Stage::with(size, t, name_field(t));
        let first = stage.last();
        still.check(tape, &first);

        // The two fields without their words.
        let bare = Theme { text: none, ..t.clone() };
        let mut empty = Stage::with(size, &bare, name_field(&bare));
        let base = empty.last();
        let mut parts = Vec::new();
        for (i, (name, words)) in [("Name", ""), ("Full name", "Ada Lovelace")].into_iter().enumerate() {
            let (id, bounds) = field_of(&mut empty, i);
            let on = bounds.center();
            let mut w = Walk::new(&mut empty, tape, Area::around(bounds, 1.), "rest");
            w.go("enter", "hover", moved(on)).go("leave", "rest", moved(NOWHERE));
            w.go("focus", "rest focus", |s| s.ui().focus(id));
            w.go("enter", "hover focus", moved(on)).go("leave", "rest focus", moved(NOWHERE));
            w.go("blur", "rest", |s| s.ui().blur());
            w.go("enter", "hover", moved(on)).go("down", "hover focus", down(on)).go("up", "hover focus", up(on));
            w.go("leave", "rest focus", moved(NOWHERE)).go("blur", "rest", |s| s.ui().blur());
            let mut part = w.json(name, "text", bounds);
            if let J::Map(entries) = &mut part {
                entries.push(("words".into(), J::Text(words.into())));
            }
            parts.push(part);
        }

        // The caret and the fill of a selection, with nothing behind them.
        let ghost = Theme { background: none, surface: none, border: none, focus: none, ..t.clone() };
        let mut alone = Stage::with(size, &ghost, name_field(&Theme { text: t.text, ..ghost.clone() }));
        let (id, _) = field_of(&mut alone, 1);
        alone.ui().set_input_text(id, "");
        let still_there = alone.last();
        alone.ui().focus(id);
        let caret = alone.last();
        let area = caret.changed(&still_there).expect("a caret");
        let caret = (caret.cut(area), area.y as i64);
        // The fill has the colour of the focus, which the border of the field shows too.
        let clear = Theme { text: none, focus: t.focus, ..ghost };
        let mut alone = Stage::with(size, &clear, name_field(&clear));
        let (id, _) = field_of(&mut alone, 1);
        alone.ui().focus(id);
        let bare = alone.last();
        alone.ui().set_input_selection(id, 0..12);
        let chosen = alone.last();
        let area = chosen.changed(&bare).expect("a selection");
        let column = chosen.cut(Area { x: area.x + area.w / 2, w: 1, ..area });

        let letters = Letters::of(&alphabet(), 15., t.text);
        tape.say(|| format!("{} letters, {} pairs that stand closer", letters.chars.len(), letters.kern.len()));
        let (host, _) = field_of(&mut stage, 1);
        let inner = stage.child(host, &[0]);
        let view = stage.ui().bounds(inner).expect("laid out");
        let (_, base_line) = line_of(&mut stage, inner, 15.);
        let line = Line { view, base: base_line, caret, chosen: (column, area.y as i64) };

        // The placeholder is the text at half its strength.
        let (upper, _) = field_of(&mut stage, 0);
        let upper = stage.child(upper, &[0]);
        let (x, y) = line_of(&mut stage, upper, 15.);
        let mut made = base.clone();
        let pale = Letters::of("Name", 15., t.text).faded(0.5);
        pale.set(&mut made, "Name", f64::from(x), y);
        letters.set(&mut made, "Ada Lovelace", f64::from(view.x), base_line);
        let off = same("the fields at rest", &made, &first, 2);
        tape.say(|| format!("the fields at rest are off by {off} of 255 at most"));

        // Words of every kind, longer and shorter than the field, with the caret and a selection anywhere.
        stage.ui().focus(host);
        stage.frames();
        let (id, _) = field_of(&mut empty, 1);
        empty.ui().focus(id);
        let mut blank = empty.last();
        pale.set(&mut blank, "Name", f64::from(x), y);
        let all: Vec<char> = alphabet().chars().collect();
        let mut dice = 7u64;
        let mut roll = move |below: usize| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) as usize % below
        };
        let (mut most, mut corner, mut scroll) = (0, 0, 0.);
        const TRIES: usize = 1000;
        for _ in 0..TRIES {
            let words: String = (0..roll(60)).map(|_| all[roll(all.len())]).collect();
            let count = words.chars().count();
            stage.ui().set_input_text(host, &words);
            let stops = letters.stops(&words);
            scroll = line.follow(scroll, stops[count], stops[count]);
            let (a, b) = (roll(count + 1), roll(count + 1));
            let (from, to) = (a.min(b), a.max(b));
            let byte = |i: usize| words.char_indices().nth(i).map_or(words.len(), |(at, _)| at);
            stage.ui().set_input_selection(host, byte(from)..byte(to));
            scroll = line.follow(scroll, stops[to], stops[count]);
            let real = stage.last();
            let mut made = blank.clone();
            line.set(&mut made, &letters, &words, (from, to), to, scroll);
            // The pixel in the corner of a selection may be a little darker.
            let beyond = made.beyond(&real, 3).map_or(0, |a| a.w * a.h);
            if beyond == 1 {
                corner += 1;
            }
            let most_here = if beyond == 1 { 20 } else { 3 };
            most = most.max(same(&format!("{words:?}"), &made, &real, most_here));
        }
        tape.say(|| format!("{TRIES} texts: off by {most} of 255 at most, {corner} of them in one corner pixel"));
        // Where each field shows its words: in pixels, but for the pen.
        let top = Area::around(line.view, 0.).y as i64;
        let mut from_top = |(tile, y): (Shot, i64)| J::List(vec![tape.keep(tile), J::Num((y - top) as f64)]);
        let (caret, chosen) = (from_top(line.caret), from_top(line.chosen));
        for (i, part) in parts.iter_mut().enumerate() {
            let (host, _) = field_of(&mut stage, i);
            let inner = stage.child(host, &[0]);
            let view = Area::around(stage.ui().bounds(inner).expect("laid out"), 0.);
            let (_, base_line) = line_of(&mut stage, inner, 15.);
            let J::Map(part) = part else { unreachable!("a part is a map") };
            part.push(("view".into(), view.json()));
            part.push(("line".into(), J::Num((base_line - view.y as i64) as f64)));
        }
        let kept = vec![
            ("base", tape.keep(base)),
            ("type", letters.json(tape)),
            ("placeholder", J::Text("Name".into())),
            ("parts", J::List(parts)),
            ("caret", caret),
            ("chosen", chosen),
            ("blink", nums([0.5, 10.])),
        ];
        (size, kept)
    }

    // ---- The files

    pub fn write_all(out: &Path, stills: Option<&Path>) {
        std::fs::create_dir_all(out).expect("make the folder");
        let widgets: [(&str, Record); 11] = [
            ("button", record_button),
            ("checkbox", record_checkbox),
            ("switch", record_switch),
            ("slider", record_slider),
            ("select", record_select),
            ("menu", record_menu),
            ("dialog", record_dialog),
            ("tooltip", record_tooltip),
            ("counter", record_counter),
            ("scroll-area", record_scroll_area),
            ("virtual-list", record_virtual_list),
        ];
        let more: [(&str, Record); 2] = [("virtual-grid", record_virtual_grid), ("text-field", record_text_field)];
        let only: HashSet<String> = std::env::args().skip(3).collect();
        let mut total = 0;
        for (id, record) in widgets.into_iter().chain(more).filter(|(id, _)| only.is_empty() || only.contains(*id)) {
            println!("{id}");
            let mut tapes = Vec::new();
            let mut kept = Vec::new();
            for (tone, theme) in [("light", light()), ("dark", dark())] {
                let still = stills.map(|dir| {
                    let image = load_image(&dir.join(format!("{id}-{tone}.png"))).expect("the still picture");
                    let px = image.pixels.as_chunks::<4>().0.to_vec();
                    Shot { w: image.width as usize, h: image.height as usize, px }
                });
                let mut tape = Tape { loud: tone == "light", ..Default::default() };
                kept.push(record(&theme, &mut tape, &Still(still)));
                tapes.push(tape.tiles);
            }
            let (dark, light) = (tapes.pop().expect("dark"), tapes.pop().expect("light"));
            assert!(kept[0] == kept[1], "{id}: the two tones are not laid out alike");
            let (size, entries) = kept.swap_remove(0);
            total += write(out, id, size, entries, &light, &dark);
        }
        println!("{} KB in all", total / 1000);
    }

    /// Writes the two sheets and the JSON file of a widget, and returns their size.
    fn write(
        out: &Path,
        id: &str,
        size: (f64, f64),
        entries: Vec<(&'static str, J)>,
        light: &[Shot],
        dark: &[Shot],
    ) -> usize {
        // A picture that looks the same in both tones as another is kept once.
        let mut seen: HashMap<(&Shot, &Shot), usize> = HashMap::new();
        let mut unique = Vec::new();
        let index: Vec<usize> = light
            .iter()
            .zip(dark)
            .map(|pair| {
                *seen.entry(pair).or_insert_with(|| {
                    unique.push(pair);
                    unique.len() - 1
                })
            })
            .collect();
        let (places, sheet) = pack(&unique.iter().map(|(l, _)| (l.w, l.h)).collect::<Vec<_>>());
        assert!(sheet.0 <= 8000 && sheet.1 <= 8000, "{id}: a sheet of {} by {}", sheet.0, sheet.1);
        let tiles = places.iter().zip(&unique).map(|(&(x, y), (l, _))| Area { x, y, w: l.w, h: l.h }.json()).collect();
        let mut all: Vec<(String, J)> = vec![
            ("size".into(), nums([size.0, size.1])),
            ("sheet".into(), nums([sheet.0 as f64, sheet.1 as f64])),
            ("tiles".into(), J::List(tiles)),
        ];
        all.extend(entries.into_iter().map(|(k, v)| (k.to_string(), v)));
        let mut json = String::new();
        J::Map(all).write(&index, &mut json);
        json.push('\n');
        std::fs::write(out.join(format!("{id}.json")), &json).expect("write the JSON file");
        let mut sizes = Vec::new();
        for (tone, pick) in [("light", 0), ("dark", 1)] {
            let mut picture = Shot { w: sheet.0, h: sheet.1, px: vec![[0; 4]; sheet.0 * sheet.1] };
            for (&(x, y), pair) in places.iter().zip(&unique) {
                let tile = if pick == 0 { pair.0 } else { pair.1 };
                for row in 0..tile.h {
                    let to = (y + row) * sheet.0 + x;
                    picture.px[to..to + tile.w].copy_from_slice(&tile.px[row * tile.w..(row + 1) * tile.w]);
                }
            }
            let bytes = png::encode(&picture);
            assert!(bytes.len() <= 300_000, "{id}-{tone}.png has {} bytes", bytes.len());
            std::fs::write(out.join(format!("{id}-{tone}.png")), &bytes).expect("write the sheet");
            sizes.push(bytes.len());
        }
        println!(
            "    {} pictures on {} by {}: {} + {} KB, JSON {} KB",
            unique.len(),
            sheet.0,
            sheet.1,
            sizes[0] / 1000,
            sizes[1] / 1000,
            json.len() / 1000
        );
        json.len() + sizes.iter().sum::<usize>()
    }

    /// Places boxes on shelves, on the sheet with the fewest pixels. Boxes of one height stand side by side.
    fn pack(sizes: &[(usize, usize)]) -> (Vec<(usize, usize)>, (usize, usize)) {
        let mut order: Vec<usize> = (0..sizes.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(sizes[i].1));
        let widest = sizes.iter().map(|s| s.0).max().unwrap_or(1);
        let on = |width: usize| {
            let mut places = vec![(0, 0); sizes.len()];
            let (mut x, mut y, mut shelf, mut right) = (0, 0, 0, 0);
            for &i in &order {
                let (w, h) = sizes[i];
                if x + w > width {
                    (x, y) = (0, y + shelf);
                    shelf = 0;
                }
                places[i] = (x, y);
                shelf = shelf.max(h);
                x += w;
                right = right.max(x);
            }
            (places, (right, y + shelf))
        };
        let widths = (0..40).map(|i| widest + i * 64).filter(|&w| w <= 4096);
        widths.map(on).min_by_key(|(_, (w, h))| w * h).expect("a width")
    }

    /// PNG files with a palette when the colours fit in one, packed by the zlib of the system.
    mod png {
        use std::collections::HashMap;
        use std::ffi::{c_int, c_ulong};

        use super::Shot;

        #[link(name = "z")]
        unsafe extern "C" {
            fn compress2(to: *mut u8, room: *mut c_ulong, from: *const u8, len: c_ulong, level: c_int) -> c_int;
            fn compressBound(len: c_ulong) -> c_ulong;
            fn crc32(crc: c_ulong, bytes: *const u8, len: u32) -> c_ulong;
        }

        fn deflate(bytes: &[u8]) -> Vec<u8> {
            // SAFETY: the call reads nothing but its argument.
            let mut room = unsafe { compressBound(bytes.len() as c_ulong) };
            let mut out = vec![0; room as usize];
            // SAFETY: `out` has `room` bytes, and `bytes` has the length given.
            let code = unsafe { compress2(out.as_mut_ptr(), &mut room, bytes.as_ptr(), bytes.len() as c_ulong, 9) };
            assert_eq!(code, 0, "zlib failed");
            out.truncate(room as usize);
            out
        }

        fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
            out.extend((data.len() as u32).to_be_bytes());
            let from = out.len();
            out.extend(name);
            out.extend(data);
            // SAFETY: the pointer and the length are those of one slice.
            let sum = unsafe { crc32(0, out[from..].as_ptr(), (out.len() - from) as u32) };
            out.extend((sum as u32).to_be_bytes());
        }

        /// What a filter leaves of a byte, from its neighbours left, above and above left.
        fn rest(filter: u8, now: u8, left: u8, up: u8, corner: u8) -> u8 {
            let (a, b, c) = (i32::from(left), i32::from(up), i32::from(corner));
            let near = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                _ => {
                    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
            };
            now.wrapping_sub(near as u8)
        }

        /// The rows with their filters: one filter for all, or for each row the one that leaves least.
        fn filtered(rows: &[u8], stride: usize, step: usize, filter: Option<u8>) -> Vec<u8> {
            let mut out = Vec::with_capacity(rows.len() + rows.len() / stride);
            let blank = vec![0; stride];
            let mut above: &[u8] = &blank;
            for row in rows.chunks_exact(stride) {
                let with = |f: u8| -> Vec<u8> {
                    let before = |line: &[u8], i: usize| if i < step { 0 } else { line[i - step] };
                    (0..stride).map(|i| rest(f, row[i], before(row, i), above[i], before(above, i))).collect()
                };
                let cost = |line: &Vec<u8>| line.iter().map(|&b| u64::from((b as i8).unsigned_abs())).sum::<u64>();
                let (f, line) = match filter {
                    Some(f) => (f, with(f)),
                    None => (0..5).map(|f| (f, with(f))).min_by_key(|(_, line)| cost(line)).expect("a filter"),
                };
                out.push(f);
                out.extend(line);
                above = row;
            }
            out
        }

        pub fn encode(shot: &Shot) -> Vec<u8> {
            let mut colours: HashMap<[u8; 4], usize> = HashMap::new();
            for p in &shot.px {
                *colours.entry(*p).or_default() += 1;
            }
            let mut palette: Vec<[u8; 4]> = colours.keys().copied().collect();
            // Those that show through come first, as only they need an entry in tRNS.
            palette.sort_by_key(|p| (p[3] == 255, p[3], *p));
            let clear = palette.iter().take_while(|p| p[3] < 255).count();
            let (kind, step, rows): (u8, usize, Vec<u8>) = if palette.len() <= 256 {
                let index: HashMap<[u8; 4], u8> = palette.iter().enumerate().map(|(i, p)| (*p, i as u8)).collect();
                (3, 1, shot.px.iter().map(|p| index[p]).collect())
            } else if clear == 0 {
                (2, 3, shot.px.iter().flat_map(|p| [p[0], p[1], p[2]]).collect())
            } else {
                (6, 4, shot.px.iter().flatten().copied().collect())
            };
            let ways = [None, Some(0), Some(1), Some(2), Some(4)];
            let packed = ways.map(|f| deflate(&filtered(&rows, shot.w * step, step, f)));
            let packed = packed.into_iter().min_by_key(Vec::len).expect("a way");
            let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut head = Vec::new();
            head.extend((shot.w as u32).to_be_bytes());
            head.extend((shot.h as u32).to_be_bytes());
            head.extend([8, kind, 0, 0, 0]);
            chunk(&mut out, b"IHDR", &head);
            chunk(&mut out, b"sRGB", &[0]);
            if kind == 3 {
                chunk(&mut out, b"PLTE", &palette.iter().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>());
                if clear > 0 {
                    chunk(&mut out, b"tRNS", &palette[..clear].iter().map(|p| p[3]).collect::<Vec<u8>>());
                }
            }
            chunk(&mut out, b"IDAT", &packed);
            chunk(&mut out, b"IEND", &[]);
            out
        }
    }
}
