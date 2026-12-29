//! The fonts that text is set in: the family that a spec names, the font of it nearest to a style, and the font that
//! has a character which another one lacks.
//!
//! - A family is looked for among the app's fonts first, then fontconfig is asked. It knows by which fonts the user or
//!   the system wants another one replaced, so `Arial` is `Liberation Sans` where that is installed.
//! - A variable font is set to the very weight asked for, or to the end of its axis.
//! - The fonts that fill in for others are in one list for each style, in fontconfig's order, and a character is in the
//!   first of them that has it. The fonts of emoji come last, or first for an emoji.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::ffi::CString;
use std::rc::Rc;

use organza::hash::FastMap;
use organza_shell::text::faces::Style;

use super::file::File;
use super::font::{Font, Outliner};
use crate::sys::fontconfig::{Config, Pattern, Wanted};
use crate::sys::harfbuzz::{self, Blob};

/// The families that stand for the font of the system's own text, in order.
const UI_FAMILIES: &[&str] = &["Adwaita Sans", "Cantarell", "Ubuntu", "Noto Sans", "DejaVu Sans", "Liberation Sans"];

/// The families of emoji, the last of which is fontconfig's name for all of them.
const EMOJI_FAMILIES: &[&str] = &["Noto Color Emoji", "emoji"];

/// The style of a font without any.
const PLAIN: Style = Style { weight: 400, italic: false };

/// A font of the app, and the names it is known by.
struct Own {
    names: Vec<String>,
    file: Rc<File>,
}

/// The fonts of one file that were asked for, by their place in it. One that this cannot draw is `None`.
type Opened = Vec<(u32, Option<Rc<File>>)>;

/// The fonts a text may use.
pub struct Fonts {
    library: &'static harfbuzz::Functions,
    outliner: Outliner,
    app: Vec<Own>,
    system: Option<Rc<Config>>,
    /// The fonts of the system that are open, by the path of their file.
    open: FastMap<CString, Opened>,
    /// The fonts that were asked for, by their file and the style.
    made: Vec<(Rc<File>, Style, Font)>,
    /// The fonts that fill in for one of a style.
    others: FastMap<(u16, bool), Rc<[Pattern]>>,
    emoji: OnceCell<Option<Pattern>>,
}

impl Fonts {
    /// The fonts whose files are `files`, over those of the system if `system` says so. Bytes that are not a font
    /// are skipped. Panics when this system lacks a library that text needs.
    pub fn new(files: Vec<Cow<'static, [u8]>>, system: bool) -> Fonts {
        let library = harfbuzz::library().expect("libharfbuzz.so.0, which shapes text");
        let system = system.then(|| Config::new().expect("libfontconfig.so.1, which finds the fonts of the system"));
        let mut app = Vec::new();
        for bytes in files {
            let bytes = Rc::new(Blob::of(library, Rc::new(bytes)));
            let fonts = (0..bytes.faces()).filter_map(|index| File::new(bytes.clone(), index));
            app.extend(fonts.map(|file| Own { names: file.names(), file: Rc::new(file) }));
        }
        Fonts {
            library,
            outliner: Outliner::default(),
            app,
            system,
            open: FastMap::default(),
            made: Vec::new(),
            others: FastMap::default(),
            emoji: OnceCell::new(),
        }
    }

    /// The font for a family, a weight and a style: of the family `name` if there is one, or else of the system's own
    /// text, or else of any family, one without serifs if its name says so. `None` when there is no font at all.
    pub fn font(&mut self, name: Option<&str>, style: Style) -> Option<Font> {
        let file = name
            .and_then(|name| self.app_file(name, style).or_else(|| self.system_file(name, style)))
            .or_else(|| self.first_file(UI_FAMILIES, style))
            .or_else(|| {
                let family = |own: &&Own| own.names.iter().any(|name| name.contains("Sans"));
                let any = self.app.iter().find(family).or(self.app.first())?;
                self.app_file(any.names.first().map_or("", String::as_str), style).or(Some(any.file.clone()))
            })?;
        Some(self.make(file, style))
    }

    /// The font of `file` that is nearest to `style`.
    fn make(&mut self, file: Rc<File>, style: Style) -> Font {
        if let Some((.., font)) = self.made.iter().find(|made| Rc::ptr_eq(&made.0, &file) && made.1 == style) {
            return font.clone();
        }
        let font = Font::new(file.clone(), style, &self.outliner);
        self.made.push((file, style, font.clone()));
        font
    }

    /// The font of the app nearest to `style` in the family `name`. Case does not matter.
    fn app_file(&self, name: &str, style: Style) -> Option<Rc<File>> {
        let known = |own: &&Own| own.names.iter().any(|own| own.to_lowercase() == name.to_lowercase());
        let best = self.app.iter().filter(known).min_by_key(|own| own.file.distance(style))?;
        Some(best.file.clone())
    }

    /// The font of the system in the family `name`, or in one that its rules put in the place of that, or whose full
    /// name it is.
    fn system_file(&mut self, name: &str, style: Style) -> Option<Rc<File>> {
        let config = self.system.clone()?;
        let ask = |families: &[&str]| {
            config.best(Wanted { families, weight: style.weight, italic: style.italic, colour: false })
        };
        let found = ask(&[name])?;
        let named = found.families().any(|family| family.to_lowercase() == name.to_lowercase());
        // What is found for a name that no rule knows is what is found for none.
        let known = named || ask(&[])?.file() != found.file();
        let found = if known { found } else { config.named(name)? };
        self.open(&found)
    }

    /// The font of the system in the first of `families` that there is, or in whichever it prefers.
    fn first_file(&mut self, families: &[&str], style: Style) -> Option<Rc<File>> {
        let config = self.system.clone()?;
        let wanted = Wanted { families, weight: style.weight, italic: style.italic, colour: false };
        let best = config.best(wanted)?;
        // The first one is seldom not to be drawn.
        self.open(&best).or_else(|| self.others(style).iter().find_map(|font| self.open(font)))
    }

    /// The file of a font of the system, `None` when it is none that this can draw.
    fn open(&mut self, font: &Pattern) -> Option<Rc<File>> {
        let (path, index) = font.file()?;
        if let Some((_, file)) = self.open.get(path).and_then(|fonts| fonts.iter().find(|font| font.0 == index)) {
            return file.clone();
        }
        let file = File::open(self.library, path, index).map(Rc::new);
        self.open.entry(path.to_owned()).or_default().push((index, file.clone()));
        file
    }

    /// The fonts of the system that fill in for one of `style`, in order.
    fn others(&mut self, style: Style) -> Rc<[Pattern]> {
        let Some(config) = &self.system else { return Rc::new([]) };
        let list = self.others.entry((style.weight, style.italic)).or_insert_with(|| {
            let wanted = Wanted { families: UI_FAMILIES, weight: style.weight, italic: style.italic, colour: false };
            config.sorted(wanted, false).into()
        });
        list.clone()
    }

    /// The font that the system draws the characters `codes` with, which are seen as one. With `emoji` they are looked
    /// for among the emoji first, and without it among them last. When no font has all of them, it is one that has the
    /// first.
    pub fn fallback(&mut self, codes: &[u32], style: Style, emoji: bool) -> Option<Font> {
        let file = self.having(codes, style, emoji).or_else(|| match codes {
            [first, _, ..] => self.having(&[*first], style, emoji),
            _ => None,
        })?;
        Some(self.make(file, style))
    }

    fn having(&mut self, codes: &[u32], style: Style, emoji: bool) -> Option<Rc<File>> {
        if emoji && let Some(file) = self.emoji(codes) {
            return Some(file);
        }
        let others = self.others(style);
        for coloured in [false, true] {
            let fits = |font: &&Pattern| font.has_colours() == coloured && font.has(codes.iter().copied());
            if let Some(file) = others.iter().filter(fits).find_map(|font| self.open(font)) {
                return Some(file);
            }
        }
        self.emoji(codes)
    }

    /// The font of emoji, if it has the characters `codes`.
    fn emoji(&mut self, codes: &[u32]) -> Option<Rc<File>> {
        let config = self.system.clone()?;
        let wanted = Wanted { families: EMOJI_FAMILIES, weight: PLAIN.weight, italic: false, colour: true };
        // It is taken out while its file is opened.
        let font = self.emoji.take().unwrap_or_else(|| config.best(wanted).filter(Pattern::has_colours));
        let file = font.as_ref().filter(|font| font.has(codes.iter().copied())).and_then(|font| self.open(font));
        let _ = self.emoji.set(font);
        file
    }

    /// The first font of the app with every character of `codes`.
    pub fn app_font_with(&mut self, codes: &[u32], style: Style) -> Option<Font> {
        let has = |own: &&Own| own.file.has(codes);
        let first = self.app.iter().find(has)?;
        // Another font of the same family may be nearer to the style.
        let near = first.names.first().and_then(|name| self.app_file(name, style)).filter(|file| file.has(codes));
        let file = near.unwrap_or(first.file.clone());
        Some(self.make(file, style))
    }

    /// Forgets the files that no text is set in, and the lists of the system's fonts.
    pub fn release(&mut self) {
        self.made = Vec::new();
        self.open.retain(|_, fonts| {
            fonts.retain(|font| font.1.as_ref().is_some_and(|file| Rc::strong_count(file) > 1));
            !fonts.is_empty()
        });
        self.others = FastMap::default();
        self.emoji = OnceCell::new();
    }

    /// Whether the system was asked for the font of a character.
    #[cfg(test)]
    pub fn has_asked(&self) -> bool {
        !self.others.is_empty() || self.emoji.get().is_some()
    }

    /// Every font of the system that this can draw.
    #[cfg(test)]
    pub fn every_font(&mut self) -> Vec<Font> {
        let Some(config) = self.system.clone() else { return Vec::new() };
        let all = config.sorted(Wanted { families: &[], weight: 400, italic: false, colour: false }, true);
        let outliner = self.outliner.clone();
        all.iter().filter_map(|font| self.open(font)).map(|file| Font::new(file, PLAIN, &outliner)).collect()
    }
}
