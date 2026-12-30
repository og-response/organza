//! The pictures of the pointer in the theme of the user: files in the form of Xcursor.

use std::collections::HashSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use organza::Cursor;
use organza_shell::Edge;

use crate::window::Shape;

/// How large a pointer is in points when nobody says it.
const SIZE: u32 = 24;

/// The sides of a pointer are no longer than this, as in the library of X.
const MAX_SIDE: u32 = 0x7fff;

/// The name in CSS of a pointer that does not show. No theme has it.
const HIDDEN: &str = "none";

/// The name of `shape` in CSS, which the themes of today use.
pub fn name(shape: Shape) -> &'static str {
    match shape {
        Shape::Of(cursor) => match cursor {
            Cursor::Default => "default",
            Cursor::Pointer => "pointer",
            Cursor::Text => "text",
            Cursor::Crosshair => "crosshair",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::NotAllowed => "not-allowed",
            Cursor::ResizeX => "ew-resize",
            Cursor::ResizeY => "ns-resize",
            Cursor::VerticalText => "vertical-text",
            Cursor::ResizeUp => "n-resize",
            Cursor::ResizeDown => "s-resize",
            Cursor::ResizeLeft => "w-resize",
            Cursor::ResizeRight => "e-resize",
            Cursor::ResizeNwse => "nwse-resize",
            Cursor::ResizeNesw => "nesw-resize",
            Cursor::ResizeColumn => "col-resize",
            Cursor::ResizeRow => "row-resize",
            Cursor::Move => "move",
            Cursor::ContextMenu => "context-menu",
            Cursor::Alias => "alias",
            Cursor::Copy => "copy",
            Cursor::ZoomIn => "zoom-in",
            Cursor::ZoomOut => "zoom-out",
            Cursor::Help => "help",
            Cursor::Progress => "progress",
            Cursor::Wait => "wait",
            Cursor::Hidden => HIDDEN,
        },
        Shape::At(edge) => match edge {
            Edge::Top => "n-resize",
            Edge::Bottom => "s-resize",
            Edge::Left => "w-resize",
            Edge::Right => "e-resize",
            Edge::TopLeft => "nw-resize",
            Edge::TopRight => "ne-resize",
            Edge::BottomLeft => "sw-resize",
            Edge::BottomRight => "se-resize",
        },
    }
}

/// The name that X has always had for the shape which CSS calls `name`.
fn old_name(name: &str) -> &'static str {
    match name {
        "pointer" => "hand2",
        "text" | "vertical-text" => "xterm",
        "crosshair" => "cross",
        "grab" => "openhand",
        "grabbing" | "move" => "fleur",
        "not-allowed" => "crossed_circle",
        "ew-resize" | "col-resize" => "sb_h_double_arrow",
        "ns-resize" | "row-resize" => "sb_v_double_arrow",
        "nwse-resize" => "bd_double_arrow",
        "nesw-resize" => "fd_double_arrow",
        "alias" => "dnd-link",
        "copy" => "dnd-copy",
        "help" => "question_arrow",
        "progress" => "left_ptr_watch",
        "wait" => "watch",
        "n-resize" => "top_side",
        "s-resize" => "bottom_side",
        "w-resize" => "left_side",
        "e-resize" => "right_side",
        "nw-resize" => "top_left_corner",
        "ne-resize" => "top_right_corner",
        "sw-resize" => "bottom_left_corner",
        "se-resize" => "bottom_right_corner",
        _ => "left_ptr",
    }
}

/// A picture of the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Its width and height in pixels, and the pixel that points.
    pub size: (u32, u32),
    pub point: (u32, u32),
    /// BGRA, whose colours are multiplied by their alpha, from the top.
    pub pixels: Vec<u8>,
}

/// Writes `rgba`, whose alpha is straight, as BGRA whose colours are multiplied by it.
pub fn premultiplied(rgba: &[u8], to: &mut [u8]) {
    for ([r, g, b, a], to) in rgba.as_chunks().0.iter().zip(to.as_chunks_mut().0) {
        let part = |colour: &u8| ((u32::from(*colour) * u32::from(*a) + 127) / 255) as u8;
        *to = [part(b), part(g), part(r), *a];
    }
}

impl Picture {
    /// The picture of a file whose size is nearest to `size`. Of one that moves, it is the first.
    fn read(file: &[u8], size: u32) -> Option<Picture> {
        const PICTURE: u32 = 0xfffd_0002;
        let number = |at: usize| Some(u32::from_le_bytes(*file.get(at..)?.first_chunk()?));
        if file.get(..4)? != b"Xcur" {
            return None;
        }
        let (header, count) = (number(4)? as usize, number(12)? as usize);
        let entry = |at: usize| {
            let at = header.checked_add(at.checked_mul(12)?)?;
            Some((number(at)?, number(at.checked_add(4)?)?, number(at.checked_add(8)?)? as usize))
        };
        let pictures = (0..count).map_while(entry).filter(|&(kind, ..)| kind == PICTURE);
        let (.., at) = pictures.min_by_key(|&(_, own, _)| own.abs_diff(size))?;
        let field = |place: usize| number(at.checked_add(place)?);
        let [width, height, x, y] = [field(16)?, field(20)?, field(24)?, field(28)?];
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return None;
        }
        let start = at.checked_add(field(0)? as usize)?;
        let pixels = file.get(start..start.checked_add(width as usize * height as usize * 4)?)?;
        Some(Picture { size: (width, height), point: (x.min(width - 1), y.min(height - 1)), pixels: pixels.to_vec() })
    }

    /// The same picture with room on its right and below, so that `scale` divides its sides.
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only a compositor asks for it"))]
    pub fn with_sides_of(self, scale: u32) -> Picture {
        let (width, height) = self.size;
        let size = (width.next_multiple_of(scale), height.next_multiple_of(scale));
        if size == self.size {
            return self;
        }
        let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        for row in self.pixels.chunks_exact(width as usize * 4) {
            pixels.extend_from_slice(row);
            pixels.resize(pixels.len() + ((size.0 - width) * 4) as usize, 0);
        }
        pixels.resize((size.0 * size.1 * 4) as usize, 0);
        Picture { size, pixels, ..self }
    }
}

/// The pictures of the pointer that the user chose.
pub struct Theme {
    /// Where themes are.
    folders: Vec<PathBuf>,
    name: String,
    size: u32,
}

impl Theme {
    /// The one that the user or the desktop put in the environment, or else the system's own.
    pub fn of_the_user() -> Theme {
        let set = |name| env::var_os(name).filter(|value| !value.is_empty());
        let path = set("XCURSOR_PATH").unwrap_or_else(|| {
            OsString::from("~/.local/share/icons:~/.icons:/usr/local/share/icons:/usr/share/icons:/usr/share/pixmaps")
        });
        let home = set("HOME").map(PathBuf::from).unwrap_or_default();
        let folder = |folder: PathBuf| folder.strip_prefix("~").map(|rest| home.join(rest)).unwrap_or(folder);
        let name = set("XCURSOR_THEME").and_then(|name| name.into_string().ok()).unwrap_or_else(|| "default".into());
        let size =
            set("XCURSOR_SIZE").and_then(|size| size.to_str()?.parse().ok()).filter(|size| (1..=512).contains(size));
        Theme { folders: env::split_paths(&path).map(folder).collect(), name, size: size.unwrap_or(SIZE) }
    }

    /// The picture of `shape` for a display with `scale` pixels to a point. `None` when no theme has it.
    pub fn picture(&self, shape: Shape, scale: u32) -> Option<Picture> {
        let name = name(shape);
        if name == HIDDEN {
            return Some(Picture { size: (1, 1), point: (0, 0), pixels: vec![0; 4] });
        }
        let file = [name, old_name(name), "left_ptr"].into_iter().find_map(|name| self.file(name))?;
        Picture::read(&file, self.size * scale)
    }

    /// The bytes of the file `name`, of this theme or of one that it is made after.
    fn file(&self, name: &str) -> Option<Vec<u8>> {
        let mut seen = HashSet::new();
        let mut themes = vec![self.name.clone(), "default".into(), "Adwaita".into()];
        themes.reverse();
        while let Some(theme) = themes.pop() {
            if !seen.insert(theme.clone()) {
                continue;
            }
            let places = || self.folders.iter().map(|folder| folder.join(&theme));
            if let Some(file) = places().find_map(|place| fs::read(place.join("cursors").join(name)).ok()) {
                return Some(file);
            }
            let after = places().find_map(|place| inherited(&place));
            themes.extend(after.unwrap_or_default().into_iter().rev());
        }
        None
    }
}

/// The themes that the one in the folder `theme` is made after. `None` when it does not say.
fn inherited(theme: &Path) -> Option<Vec<String>> {
    let index = fs::read_to_string(theme.join("index.theme")).ok()?;
    let list =
        index.lines().find_map(|line| line.trim_start().strip_prefix("Inherits")?.trim_start().strip_prefix('='))?;
    Some(list.split([',', ';', ':']).map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with a picture of one colour for each of `sizes`, twice as wide as high.
    fn file(sizes: &[u32]) -> Vec<u8> {
        let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
        let mut file = b"Xcur".to_vec();
        file.extend(words(&[16, 0x10000, sizes.len() as u32]));
        let mut at = 16 + 12 * sizes.len() as u32;
        for &size in sizes {
            file.extend(words(&[0xfffd_0002, size, at]));
            at += 36 + 2 * size * size * 4;
        }
        for &size in sizes {
            file.extend(words(&[36, 0xfffd_0002, size, 1, 2 * size, size, 1, 2, 0]));
            file.extend(words(&vec![0xff00_0000 | size; (2 * size * size) as usize]));
        }
        file
    }

    #[test]
    fn a_file_gives_the_picture_nearest_to_a_size() {
        let file = file(&[4, 8]);
        for (size, own) in [(1, 4), (5, 4), (7, 8), (100, 8)] {
            let picture = Picture::read(&file, size).unwrap();
            assert_eq!((picture.size, picture.point), ((2 * own, own), (1, 2)));
            assert_eq!(picture.pixels[..4], [own as u8, 0, 0, 255]);
            assert_eq!(picture.pixels.len(), (2 * own * own * 4) as usize);
        }
    }

    #[test]
    fn a_file_that_ends_early_or_lies_gives_none() {
        let whole = file(&[4]);
        assert!(Picture::read(&whole, 4).is_some());
        assert!((0..whole.len()).all(|length| Picture::read(&whole[..length], 4).is_none()));
        for at in 0..whole.len().min(64) {
            let mut broken = whole.clone();
            broken[at] = 0xff;
            let _ = Picture::read(&broken, 4);
        }
    }

    #[test]
    fn a_picture_gets_sides_that_a_scale_divides() {
        let picture = Picture { size: (1, 1), point: (0, 0), pixels: vec![1, 2, 3, 4] };
        let larger = picture.clone().with_sides_of(2);
        assert_eq!((larger.size, larger.pixels), ((2, 2), [vec![1, 2, 3, 4], vec![0; 12]].concat()));
        assert_eq!(picture.clone().with_sides_of(1), picture);
    }

    #[test]
    fn a_shape_is_looked_for_in_the_themes_that_a_theme_is_made_after() {
        let folder = env::temp_dir().join(format!("organza-cursors-{}", std::process::id()));
        for (theme, after) in [("Mine", "Theirs, Mine"), ("Theirs", "default")] {
            fs::create_dir_all(folder.join(theme).join("cursors")).unwrap();
            fs::write(folder.join(theme).join("index.theme"), format!("[Icon Theme]\nInherits = {after}\n")).unwrap();
        }
        fs::write(folder.join("Theirs/cursors/xterm"), file(&[24])).unwrap();
        fs::write(folder.join("Mine/cursors/default"), file(&[12, 48])).unwrap();
        let theme = Theme { folders: vec![folder.clone()], name: "Mine".into(), size: 24 };
        assert_eq!(theme.picture(Shape::Of(Cursor::Text), 1).unwrap().size, (48, 24));
        assert_eq!(theme.picture(Shape::Of(Cursor::Default), 2).unwrap().size, (96, 48));
        let hidden = theme.picture(Shape::Of(Cursor::Hidden), 2).unwrap();
        assert!(hidden.pixels.iter().all(|&byte| byte == 0), "nothing to see");
        assert!(theme.picture(Shape::At(Edge::Left), 1).is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_colours_of_an_icon_are_multiplied_by_their_alpha() {
        let mut to = [0; 8];
        premultiplied(&[255, 100, 0, 128, 1, 2, 3, 255], &mut to);
        assert_eq!(to, [0, 50, 128, 128, 3, 2, 1, 255]);
    }
}
