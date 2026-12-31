//! The small pictures and the wall in use: by the pointer and the keyboard, on the way and at rest, with reduced motion and
//! in a view that draws them again.

use organza::{El, Image, ImageId, Rect, Ui, View, div, point, size};

use super::grid::{GAP, places};
use crate::test_support::*;
use crate::{Picture, PictureOptions, Theme};

const NAMES: [&str; 5] = ["Sea", "Town", "Hill", "Lake", "Road"];
const SHAPES: [(u32, u32); 5] = [(80, 40), (40, 80), (80, 80), (80, 40), (40, 80)];

/// Two columns in the window.
fn options() -> PictureOptions {
    PictureOptions { side: 150., wall: true, ..Default::default() }
}

fn photos(ui: &mut Ui) -> Vec<Picture> {
    let image = |(w, h): (u32, u32)| Image::new(w, h, vec![255; (w * h * 4) as usize]).unwrap();
    SHAPES.iter().zip(NAMES).map(|(&shape, name)| Picture::new(ui.add_image(image(shape)), name)).collect()
}

/// A page with a wall of five photos, wide and high ones, that begin to come.
fn wall(reduced: bool, page: impl FnOnce(El) -> El) -> Film {
    let mut film = Film::with_motion(div(), reduced);
    let photos = photos(&mut film.ui);
    let root = film.ui.root();
    film.ui.clear_children(root);
    film.ui.append(root, page(Theme::light().picture_grid(photos, &options())));
    film
}

/// A wall that has come, in an area that scrolls.
fn hung() -> Film {
    let mut film = wall(false, |wall| Theme::light().scroll_area(wall).size_full());
    film.rest();
    film
}

/// How much of a photo of the wall shows.
fn shows(film: &Film, name: &str) -> f32 {
    let node = film.ui.access_tree().into_iter().find(|n| n.label == name).expect("a photo of that name");
    film.ui.paint(node.id).unwrap().opacity
}

/// The photos of the wall that a viewer has in place of it.
fn taken(film: &Film) -> usize {
    let mut nodes = vec![film.ui.root()];
    let mut found = 0;
    while let Some(id) = nodes.pop() {
        nodes.extend(film.ui.children(id));
        let is_face = film.ui.paint(id).unwrap().image.is_some();
        let tile = film.ui.parent(id).filter(|_| is_face);
        found += tile.is_some_and(|tile| film.ui.paint(tile).unwrap().opacity == 0.) as usize;
    }
    found
}

fn at(shapes: &[f32], width: f32) -> Vec<Rect> {
    places(shapes.iter().copied(), width, 100.).0
}

#[test]
fn photos_stand_in_columns_as_high_as_they_are() {
    let film = hung();
    let at = NAMES.map(|name| film.place(name));
    assert!((at[0].h - at[0].w / 2.).abs() < 1. && (at[1].h - at[1].w * 2.).abs() < 1., "{at:?}");
    assert!((at[1].x - at[0].right() - GAP).abs() < 1.);
    // Each goes under the shorter column.
    assert_eq!([at[2].x, at[3].x, at[4].x], [at[0].x, at[0].x, at[1].x]);
    assert!((at[2].y - at[0].bottom() - GAP).abs() < 1.);
    assert!(film.sleeps());
}

#[test]
fn squares_come_in_rows_and_odd_sizes_do_no_harm() {
    let squares = at(&[1.; 5], 2. * 100. + GAP);
    assert_eq!(
        squares.iter().map(|r| (r.x, r.y)).collect::<Vec<_>>(),
        [(0., 0.), (108., 0.), (0., 108.), (108., 108.), (0., 216.)]
    );
    assert!(at(&[1.; 2], 40.).iter().all(|r| r.w == 40.), "one column in a narrow page");
    assert_eq!(places([].into_iter(), 300., 100.).1, 0.);
    assert!(places([1.; 3].into_iter(), 300., 0.).0.iter().all(|r| r.w.is_finite()));
}

#[test]
fn they_come_one_after_the_other_and_glide_when_the_columns_change() {
    let mut film = wall(false, |wall| wall);
    film.go(0.1);
    assert!(film.ui.wants_frame() && shows(&film, "Sea") > shows(&film, "Hill"));
    film.rest();
    assert_eq!(shows(&film, "Road"), 1.);
    let before = film.place("Hill");
    film.ui.set_viewport(size(800., 300.), 1.);
    film.go(0.);
    let on_way = film.place("Hill");
    assert!((on_way.x - before.x).abs() < 120., "it starts from where it was: {before:?} {on_way:?}");
    film.rest();
    assert!(film.place("Hill").x > on_way.x + 100. && film.sleeps());
}

#[test]
fn an_open_photo_is_not_on_the_wall_too_and_the_focus_goes_with_it() {
    let mut film = hung();
    film.click_the("Sea");
    film.go(0.1);
    assert_eq!(taken(&film), 1);
    film.press_key("end");
    film.rest();
    assert_eq!(taken(&film), 1);
    film.press_key("escape");
    film.rest();
    assert_eq!((taken(&film), film.focused().as_str()), (0, "Road"));
    let road = film.place("Road");
    assert!(road.y >= -1. && road.y < 300., "the wall has scrolled to it: {road:?}");
    assert!(film.ui.overlays().is_empty() && film.sleeps());
}

#[test]
fn the_arrow_keys_go_over_the_wall() {
    let mut film = hung();
    tab(&mut film.ui);
    assert_eq!(film.focused(), "Sea");
    let ways = [("right", "Town"), ("left", "Sea"), ("down", "Hill"), ("up", "Sea"), ("end", "Road"), ("home", "Sea")];
    for (name, to) in ways {
        assert!(film.press_key(name));
        assert_eq!(film.focused(), to, "{name}");
    }
    film.press_key("right");
    film.press_key("enter");
    film.rest();
    assert_eq!((film.ui.overlays().len(), taken(&film)), (1, 1));
}

#[test]
fn the_name_shows_under_the_pointer() {
    let mut film = hung();
    let seen = |film: &Film| {
        let mut nodes = vec![film.ui.root()];
        let mut most = 0f32;
        while let Some(id) = nodes.pop() {
            nodes.extend(film.ui.children(id));
            let paint = film.ui.paint(id).unwrap();
            most = if paint.gradient.is_some() { most.max(paint.opacity) } else { most };
        }
        most
    };
    assert_eq!(seen(&film), 0.);
    let sea = film.place("Sea").center();
    move_to(&mut film.ui, sea);
    film.rest();
    assert_eq!(seen(&film), 1.);
    move_to(&mut film.ui, point(1., 299.));
    film.go(0.);
}

#[test]
fn with_reduced_motion_all_is_there_at_once() {
    let mut film = wall(true, |wall| wall);
    film.go(0.05);
    assert_eq!((shows(&film, "Road"), film.sleeps()), (1., true));
    film.click_the("Sea");
    film.go(0.05);
    assert!(film.sleeps() && taken(&film) == 1);
    film.press_key("escape");
    film.go(0.05);
    assert!(film.ui.overlays().is_empty() && film.sleeps() && taken(&film) == 0);
}

#[test]
fn a_view_that_draws_other_photos_has_the_rest_glide() {
    let mut film = Film::of(div());
    let photos = photos(&mut film.ui);
    let few: Vec<ImageId> = [2, 4].map(|i| photos[i].image).to_vec();
    let draw = move |is_few: &bool, _: &View<bool>| {
        let photos = photos.iter().filter(|photo| !is_few || few.contains(&photo.image)).cloned();
        Theme::light().picture_grid(photos, &options())
    };
    let view = View::new(false, draw);
    let root = film.ui.root();
    film.ui.clear_children(root);
    film.ui.append(root, view.el());
    film.rest();
    let before = film.place("Hill");
    view.update(&mut film.ui, |is_few| *is_few = true);
    film.go(0.);
    let on_way = film.place("Hill");
    assert!((on_way.y - before.y).abs() < 60. && film.ui.wants_frame(), "{before:?} {on_way:?}");
    film.rest();
    assert!(film.place("Hill").y < 1. && film.sleeps());
    // The first of these are new, and come while the others go on.
    view.update(&mut film.ui, |is_few| *is_few = false);
    film.go(0.);
    assert!(shows(&film, "Sea") < 0.5 && shows(&film, "Hill") == 1.);
    film.rest();
    film.click_the("Hill");
    film.go(0.1);
    view.update(&mut film.ui, |_| ());
    film.rest();
    assert_eq!((film.ui.overlays().len(), taken(&film)), (1, 1), "it stays open");
    let viewer = film.ui.overlays()[0];
    film.ui.close_overlay(viewer);
    view.update(&mut film.ui, |_| ());
    film.rest();
    assert_eq!(taken(&film), 0, "the app closed it");
}
