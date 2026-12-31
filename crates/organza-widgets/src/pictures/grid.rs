//! The small pictures: squares in rows, or a wall of columns in which each is as high as it is.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Color, Corners, Cursor, El, FONT_MEDIUM, Fit, ImageId, Key, Lasting, Local, NodeId, Point, Rect, Role, Slot, Ui,
    div, img, point, text,
};

use super::{Picture, PictureOptions};
use crate::Theme;
use crate::effects::follow::{Moves, Spring, run};
use crate::effects::{ease_out, part};
use crate::glance::on_width;
use crate::outline::move_focus;
use crate::value::Given;

/// The room from one small picture to the next.
pub(super) const GAP: f32 = 8.;
/// How long a picture takes to come, how much later the next one begins, and the longest that any waits, in seconds.
const COME: f32 = 0.6;
const LATER: f32 = 0.045;
const LATEST: f32 = 0.7;
/// How far below its place a picture begins.
const RISE: f32 = 30.;
/// How fast the pictures go to other places, in radians a second, and how calmly.
const GLIDE: (f32, f32) = (12., 0.86);
/// How a picture comes nearer under the pointer.
const NEARER: f32 = 1.03;
const LOOK: Duration = Duration::from_millis(260);
/// How long its name takes to show.
const NAME: Duration = Duration::from_millis(200);

/// A picture on the wall.
struct Tile {
    node: Slot,
    name: Slot,
    /// Tells it from the others when a view draws the wall again: the picture, and how many of the same are before it.
    key: (ImageId, usize),
    place: Cell<Rect>,
    /// How far from its place it was when all began to glide to new ones, and how large.
    away: Cell<(Point, f32)>,
    /// How long it has been there, in seconds. Below 0 it waits for the ones before.
    age: Cell<f32>,
}

/// The small pictures.
pub(super) struct Grid {
    this: Weak<Grid>,
    theme: Given<Theme>,
    options: Given<PictureOptions>,
    pictures: RefCell<Vec<Picture>>,
    tiles: RefCell<Vec<Rc<Tile>>>,
    root: Slot,
    clock: Slot,
    width: Cell<f32>,
    /// How much of the way to their new places is left.
    glide: Cell<Spring>,
    moves: Moves,
    /// The picture at which Tab stops.
    stop: Cell<usize>,
    /// The picture that the viewer has in place of the grid.
    taken: Cell<Option<usize>>,
    viewer: Cell<Option<NodeId>>,
}

/// How many columns of at least `side` fit in `width`.
fn columns(width: f32, side: f32) -> usize {
    (((width + GAP) / (side.max(1.) + GAP)) as usize).max(1)
}

/// Where pictures lie in `width`, each under the shortest column so far, and how high all are. They come as their heights
/// for a width of 1.
pub(super) fn places(shapes: impl Iterator<Item = f32>, width: f32, side: f32) -> (Vec<Rect>, f32) {
    let count = columns(width, side);
    let wide = ((width - (count - 1) as f32 * GAP) / count as f32).max(0.);
    let mut ends = vec![0f32; count];
    let place = |high: f32| {
        let at = (0..count).fold(0, |best, i| if ends[i] < ends[best] - 0.5 { i } else { best });
        let r = Rect::new(at as f32 * (wide + GAP), ends[at], wide, wide * high);
        ends[at] = r.bottom() + GAP;
        r
    };
    let places = shapes.map(place).collect();
    let height = ends.into_iter().fold(0., f32::max) - GAP;
    (places, height.max(0.))
}

/// The places of the pictures. On a wall they come one after the other.
fn tiles(pictures: &[Picture], is_wall: bool) -> Vec<Rc<Tile>> {
    let mut same = HashMap::new();
    let tile = |(index, picture): (usize, &Picture)| {
        let nth = same.entry(picture.image).and_modify(|nth| *nth += 1).or_insert(0);
        Rc::new(Tile {
            node: picture.at.clone().unwrap_or_default(),
            name: Slot::default(),
            key: (picture.image, *nth),
            place: Cell::default(),
            away: Cell::new((point(0., 0.), 1.)),
            age: Cell::new(if is_wall { -(index as f32 * LATER).min(LATEST) } else { COME }),
        })
    };
    pictures.iter().enumerate().map(tile).collect()
}

impl Grid {
    /// Draws each picture where it is now.
    pub fn put(&self, ui: &mut Ui) {
        let (left, taken) = (self.glide.get().now, self.taken.get());
        for (index, tile) in self.tiles.borrow().iter().enumerate() {
            let Some(node) = tile.node.get().filter(|_| tile.place.get().w > 0.) else { continue };
            let came = ease_out(part(tile.age.get(), 0., COME));
            let (away, larger) = tile.away.get();
            ui.set_paint(node, |p| {
                p.opacity = if taken == Some(index) { 0. } else { came };
                p.transform.translate = point(away.x * left, away.y * left + RISE * (1. - came));
                p.transform.scale = (1. + (larger - 1.) * left) * (0.94 + 0.06 * came);
            });
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut glide = self.glide.get();
        let mut moves = false;
        match secs {
            Some(secs) => glide.step(secs, GLIDE.0, GLIDE.1),
            None => glide.jump(),
        }
        moves |= !glide.rests(0.002);
        self.glide.set(glide);
        for tile in self.tiles.borrow().iter() {
            let age = secs.map_or(COME, |secs| (tile.age.get() + secs).min(COME));
            tile.age.set(age);
            moves |= age < COME;
        }
        self.put(ui);
        moves
    }

    fn wake(&self, ui: &mut Ui) {
        let (Some(clock), Some(wall)) = (self.clock.get(), self.this.upgrade()) else { return };
        run(ui, clock, &self.moves, move |ui, _, secs| wall.step(ui, secs));
    }

    /// Lays the pictures out in `width`. Where that is another number of columns they glide to their new places, and so they
    /// do for `other` pictures.
    fn fit(&self, ui: &mut Ui, width: f32, other: bool) {
        let options = self.options.get();
        let shape = |picture: &Picture| {
            let image = ui.image(picture.image).filter(|image| options.wall && image.width > 0);
            image.map_or(1., |image| image.height as f32 / image.width as f32)
        };
        let shapes: Vec<f32> = self.pictures.borrow().iter().map(shape).collect();
        let (places, height) = places(shapes.into_iter(), width, options.side);
        let before = self.width.replace(width);
        let glides = before > 0. && (other || columns(before, options.side) != columns(width, options.side));
        let left = self.glide.get().now;
        for (tile, to) in self.tiles.borrow().iter().zip(places) {
            let from = tile.place.replace(to);
            let had = tile.away.get();
            if glides && from.w > 0. && to.w > 0. {
                let (was, now) = (from.center(), to.center());
                let away = point(was.x + had.0.x * left - now.x, was.y + had.0.y * left - now.y);
                tile.away.set((away, from.w * (1. + (had.1 - 1.) * left) / to.w));
            } else if glides {
                tile.away.set((point(0., 0.), 1.));
            }
            if let Some(node) = tile.node.get() {
                ui.set_style(node, |s| {
                    (s.inset.left, s.inset.top) =
                        (LengthPercentageAuto::Length(to.x), LengthPercentageAuto::Length(to.y));
                    (s.size.width, s.size.height) = (Dimension::Length(to.w), Dimension::Length(to.h));
                });
            }
        }
        if glides {
            self.glide.set(Spring::from(1., 0.));
        }
        if let Some(root) = self.root.get() {
            ui.set_style(root, |s| s.size.height = Dimension::Length(height));
        }
        self.put(ui);
        if glides || self.tiles.borrow().iter().any(|tile| tile.age.get() < COME) {
            self.wake(ui);
        }
    }

    /// Has Tab stop at the picture `index`.
    fn stop_at(&self, ui: &mut Ui, index: usize) {
        self.stop.set(index);
        for (i, tile) in self.tiles.borrow().iter().enumerate() {
            if let Some(node) = tile.node.get() {
                ui.set_tab_index(node, if i == index { 0 } else { -1 });
            }
        }
    }

    /// Goes from the picture with the focus to the one beside it.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let focused = ui.focused();
        let tiles = self.tiles.borrow().clone();
        let at = tiles.iter().position(|tile| focused.is_some() && tile.node.get() == focused);
        let Some(at) = at.filter(|_| key.modifiers() == Default::default()) else { return false };
        let here = tiles[at].place.get();
        let column = |tile: &Rc<Tile>| (tile.place.get().x - here.x).abs() < 1.;
        let to = match key.name.as_str() {
            "right" => (at + 1).min(tiles.len() - 1),
            "left" => at.saturating_sub(1),
            // The pictures of a column come one after the other.
            "down" => (at + 1..tiles.len()).find(|&i| column(&tiles[i])).unwrap_or(at),
            "up" => (0..at).rev().find(|&i| column(&tiles[i])).unwrap_or(at),
            "home" => 0,
            "end" => tiles.len() - 1,
            _ => return false,
        };
        self.stop_at(ui, to);
        if let Some(node) = tiles[to].node.get() {
            ui.focus_visible(node);
        }
        true
    }

    /// Opens the viewer with the picture `at`. While it shows a picture, the place of that on the page is empty.
    fn open(&self, ui: &mut Ui, at: usize) {
        self.stop_at(ui, at);
        let (pictures, grid) = (self.pictures.borrow().clone(), self.this.clone());
        let shows = move |ui: &mut Ui, at: Option<usize>| {
            if let Some(grid) = grid.upgrade() {
                grid.takes(ui, at);
            }
        };
        let viewer = self.theme.get().open_viewer(ui, pictures, at, &self.options.get(), Some(Box::new(shows)));
        self.viewer.set(viewer);
    }

    /// The viewer shows the picture `at` now, or has closed.
    fn takes(&self, ui: &mut Ui, at: Option<usize>) {
        let before = self.taken.replace(at.filter(|&at| at < self.tiles.borrow().len()));
        self.put(ui);
        // The focus goes to the picture that was seen last.
        let focused = ui.focused();
        let last =
            before.filter(|_| at.is_none()).and_then(|last| Some((last, self.tiles.borrow().get(last)?.node.get()?)));
        if let Some((last, node)) = last {
            self.stop_at(ui, last);
            if focused.is_some() && self.tiles.borrow().iter().any(|tile| tile.node.get() == focused) {
                move_focus(ui, node);
            }
        }
    }
}

impl Lasting for Grid {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.theme.take(&next.theme);
        let was_wall = self.options.get().wall;
        self.options.take(&next.options);
        let before = self.tiles.replace(next.tiles.take());
        self.pictures.swap(&next.pictures);
        let tiles = self.tiles.borrow().clone();
        let mut new = 0;
        for tile in &tiles {
            if let Some(had) = before.iter().find(|had| had.key == tile.key) {
                tile.place.set(had.place.get());
                tile.away.set(had.away.get());
                tile.age.set(had.age.get());
            } else if tile.age.get() <= 0. {
                // Those that come now do not wait for the ones that are there.
                tile.age.set(-(new as f32 * LATER).min(LATEST));
                new += 1;
            }
        }
        let same = before.len() == tiles.len() && before.iter().zip(&tiles).all(|(a, b)| a.key == b.key);
        if !same || !self.viewer.get().is_some_and(|id| ui.is_live(id)) {
            // The viewer goes on with the pictures that it has, and the app can close it without a word.
            self.taken.set(None);
        }
        if self.width.get() > 0. {
            self.fit(ui, self.width.get(), !same || was_wall != self.options.get().wall);
        }
        self.stop_at(ui, self.stop.get().min(tiles.len().saturating_sub(1)));
    }
}

impl Theme {
    /// Small pictures side by side, in rows as wide as the grid. Each opens the viewer of [`Theme::open_pictures`] with that
    /// picture, which grows out of its place and goes back into it. The pointer brings one nearer and shows its name.
    ///
    /// They are squares, or with [`PictureOptions::wall`] a wall of photos: columns in which each picture is as high as its
    /// shape makes it. There they come one after the other. When the grid gets wider or narrower, and when it is drawn with
    /// other pictures, they glide to their new places. Tab stops at one of them, and the arrow keys go to the others.
    ///
    /// ```
    /// use organza::{El, ImageId};
    /// use organza_widgets::{Picture, PictureOptions, Theme};
    ///
    /// fn album(theme: &Theme, dawn: ImageId, market: ImageId) -> El {
    ///     let pictures = [
    ///         Picture::new(dawn, "Harbour at dawn").words("Lisbon, 6 in the morning"),
    ///         Picture::new(market, "Fish market"),
    ///     ];
    ///     let options = PictureOptions { side: 200., wall: true, ..PictureOptions::default() };
    ///     theme.scroll_area(theme.picture_grid(pictures, &options))
    /// }
    /// ```
    pub fn picture_grid(&self, pictures: impl IntoIterator<Item = Picture>, options: &PictureOptions) -> El {
        let pictures: Vec<_> = pictures.into_iter().map(|p| p.at(&Slot::default())).collect();
        let grid = Rc::new_cyclic(|this| Grid {
            this: this.clone(),
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            tiles: RefCell::new(tiles(&pictures, options.wall)),
            pictures: RefCell::new(pictures.clone()),
            root: Slot::default(),
            clock: Slot::default(),
            width: Cell::new(0.),
            glide: Cell::default(),
            moves: Moves::default(),
            stop: Cell::new(0),
            taken: Cell::new(None),
            viewer: Cell::new(None),
        });
        let (local, made) = (Local::of(&grid), grid.tiles.borrow().clone());
        let round = if options.wall { self.radius.max(10.) } else { self.radius };
        let tiles = pictures.iter().zip(&made).enumerate().map(|(index, (picture, tile))| {
            let (opens, held, looked) = (local.clone(), local.clone(), local.clone());
            let name = move |ui: &mut Ui, grid: &Local<Rc<Grid>>, shows: bool| {
                let name = grid.get().tiles.borrow().get(index).and_then(|tile| tile.name.get());
                if let Some(name) = name {
                    ui.set_opacity(name, if shows { 1. } else { 0. });
                }
            };
            let words = text(&*picture.name).truncate().text_size(self.text_size * 0.9).font_weight(FONT_MEDIUM);
            let caption = div()
                .slot(&tile.name)
                .absolute()
                .left(0.)
                .right(0.)
                .bottom(0.)
                .rounded_corners(Corners { bl: round, br: round, ..Corners::default() })
                .ignore_pointer()
                .access_hidden()
                .px(12.)
                .pt(28.)
                .pb(10.)
                .bg_gradient(0., Color::BLACK.opacity(0.6), Color::BLACK.opacity(0.))
                .opacity(0.)
                .transition(NAME)
                .child(words.text_color(Color::WHITE));
            // What scales as a whole keeps its corners: a cut would take those of a picture that grows in it.
            let face = img(picture.small.unwrap_or(picture.image))
                .object_fit(Fit::Cover)
                .size_full()
                .relative()
                .rounded(round)
                .hover_scale(NEARER)
                .hover_shadow(Color::BLACK.opacity(0.28), point(0., 10.), 26., -6.)
                .transition(LOOK)
                .children((!picture.name.is_empty()).then_some(caption));
            div()
                .key(tile.key)
                .slot(&tile.node)
                .role(Role::Button)
                .access_label(&*picture.name)
                .focusable()
                .tab_index(if index == 0 { 0 } else { -1 })
                .cursor(Cursor::Pointer)
                .absolute()
                .left(0.)
                .top(0.)
                .size(0.)
                .rounded(round)
                .focus_ring(self.focus, 2., 2.)
                .opacity(0.)
                .child(face)
                .on_hover(move |ui, _, over| name(ui, &held, over))
                .on_focus_visible(move |ui, _, shows| name(ui, &looked, shows))
                .on_click(move |ui, _| opens.get().open(ui, index))
        });
        let tiles: Vec<El> = tiles.collect();
        let (sized, keys) = (local.clone(), local.clone());
        let fits = on_width(move |ui, width| {
            let grid = sized.get();
            if width > 0. && grid.width.get() != width {
                grid.fit(ui, width, false);
            }
        });
        div()
            .local(&local)
            .slot(&grid.root)
            .role(Role::Group)
            .relative()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .h(0.)
            .child(fits.key("width"))
            .child(div().slot(&grid.clock).absolute().size(0.).key("clock"))
            .children(tiles)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
