//! What GSUB and GPOS share: scripts, features and lookups, and the classes of
//! GDEF that lookups skip glyphs by.

use super::read::{ClassDef, Data, Read, Work, fail};

/// The scripts whose text the fast path takes. Digits and punctuation have
/// no script of their own and are shaped with the default one.
const SCRIPTS: [&[u8; 4]; 4] = [b"latn", b"cyrl", b"grek", b"DFLT"];

/// The GSUB features that Core Text applies to Latin, Cyrillic and Greek text
/// when it is asked for none.
const DEFAULT_ON: [&[u8; 4]; 7] = [b"ccmp", b"rlig", b"calt", b"liga", b"clig", b"rclt", b"rvrn"];

/// Features that are only applied when they are asked for. Any feature that is
/// neither on by default nor here, nor private, is taken as one that may be on.
/// `rtlm` is for right-to-left text, and `appl` is a feature of Apple's own fonts
/// that is not on by default.
const ASKED_FOR: [&[u8; 4]; 68] = [
    b"aalt", b"afrc", b"c2pc", b"c2sc", b"case", b"cpsp", b"cswh", b"dlig", b"dnom", b"expt", b"falt", b"frac",
    b"fwid", b"halt", b"hist", b"hkna", b"hlig", b"hngl", b"hojo", b"hwid", b"ital", b"jalt", b"jp04", b"jp78",
    b"jp83", b"jp90", b"lnum", b"mgrk", b"nalt", b"nlck", b"numr", b"onum", b"ordn", b"ornm", b"palt", b"pcap",
    b"pkna", b"pnum", b"pwid", b"qwid", b"rand", b"ruby", b"salt", b"sinf", b"size", b"smcp", b"smpl", b"subs",
    b"sups", b"swsh", b"titl", b"tnam", b"tnum", b"trad", b"twid", b"unic", b"valt", b"vert", b"vhal", b"vjmo",
    b"vkna", b"vkrn", b"vpal", b"vrt2", b"vrtr", b"zero", b"rtlm", b"appl",
];

/// How a feature is taken.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// On by default.
    On,
    /// Only when asked for, which Organza never does.
    Off,
    /// Not known: it may be on.
    Maybe,
}

fn kind(tag: [u8; 4]) -> Kind {
    let named = |list: &[&[u8; 4]]| list.iter().any(|t| **t == tag);
    let numbered = |prefix: &[u8; 2]| tag[..2] == *prefix && tag[2..].iter().all(u8::is_ascii_digit);
    // A tag with a capital letter is private to the font, and no shaper applies it unasked.
    let private = tag.iter().any(u8::is_ascii_uppercase);
    if named(&DEFAULT_ON) {
        Kind::On
    } else if named(&ASKED_FOR) || numbered(b"ss") || numbered(b"cv") || private {
        Kind::Off
    } else {
        Kind::Maybe
    }
}

/// A GSUB or GPOS table.
pub(super) struct Layout<'a> {
    scripts: Data<'a>,
    features: Data<'a>,
    lookups: Data<'a>,
    /// Feature variations: other lookups for a feature at some places of the design space.
    variations: Option<Data<'a>>,
    gpos: bool,
}

/// One lookup: its type with any extension resolved, its flag and its subtables.
pub(super) struct Lookup<'a> {
    pub kind: u16,
    pub flag: u16,
    pub subtables: Vec<Data<'a>>,
}

/// Which lookups a text of the fast scripts may meet.
pub(super) struct Selection {
    /// Applied to every such text: on by default in each of the scripts.
    pub certain: Vec<bool>,
    /// Applied to some such text, or perhaps to some.
    pub active: Vec<bool>,
}

impl<'a> Layout<'a> {
    pub fn read(table: &'a [u8], gpos: bool) -> Read<Layout<'a>> {
        let data = Data::new(table);
        let (major, minor) = (data.u16(0)?, data.u16(2)?);
        if major != 1 {
            return Err(fail("a version that is not 1"));
        }
        let variations = if minor >= 1 {
            match data.u32(10)? {
                0 => None,
                offset => Some(data.from(offset as usize)?),
            }
        } else {
            None
        };
        Ok(Layout {
            scripts: data.offset16(4)?,
            features: data.offset16(6)?,
            lookups: data.offset16(8)?,
            variations,
            gpos,
        })
    }

    pub fn lookup_count(&self) -> Read<usize> {
        Ok(self.lookups.u16(0)? as usize)
    }

    /// Lookup `index`, with its extension subtables followed.
    pub fn lookup(&self, index: usize, work: &Work) -> Read<Lookup<'a>> {
        if index >= self.lookup_count()? {
            return Err(fail("a lookup index past the list"));
        }
        let data = self.lookups.offset16(2 + 2 * index)?;
        let (mut kind, flag, count) = (data.u16(0)?, data.u16(2)?, data.u16(4)? as usize);
        data.records(6, count, 2, work)?;
        let extension = if self.gpos { 9 } else { 7 };
        let mut subtables = Vec::with_capacity(count);
        let mut inner = None;
        for i in 0..count {
            let mut subtable = data.offset16(6 + 2 * i)?;
            if kind == extension {
                if subtable.u16(0)? != 1 {
                    return Err(fail("an extension of an unknown format"));
                }
                let found = subtable.u16(2)?;
                if found == extension || inner.is_some_and(|k| k != found) {
                    return Err(fail("an extension lookup of mixed types"));
                }
                inner = Some(found);
                subtable = subtable.offset32(4)?;
            }
            subtables.push(subtable);
        }
        if let Some(found) = inner {
            kind = found;
        }
        Ok(Lookup { kind, flag, subtables })
    }

    /// The lookups of every feature that may be on, for each fast script.
    pub fn select(&self, work: &Work) -> Read<Selection> {
        let count = self.lookup_count()?;
        let mut on = [vec![false; count], vec![false; count], vec![false; count], vec![false; count]];
        let mut active = vec![false; count];
        // The features that some script applies, by index: a list may name one
        // many times, and each change of a variation asks after one.
        let mut used = vec![false; 1 << 16];
        for (script, on) in SCRIPTS.iter().zip(&mut on) {
            let Some(langsys) = self.langsys(script)? else { continue };
            let required = langsys.u16(2)?;
            let features = langsys.u16(4)? as usize;
            langsys.records(6, features, 2, work)?;
            let indices = (0..features).map(|i| langsys.u16(6 + 2 * i));
            for index in std::iter::once(Ok(required)).chain(indices) {
                let index = index?;
                if index == 0xFFFF {
                    continue;
                }
                let (tag, feature) = self.feature(index)?;
                // The required feature is applied whatever its tag.
                let kind = if index == required { Kind::On } else { kind(tag) };
                if kind == Kind::Off {
                    continue;
                }
                used[index as usize] = true;
                self.each_lookup(feature, work, |lookup| {
                    *active.get_mut(lookup).ok_or(fail("a lookup index past the list"))? = true;
                    on[lookup] |= kind == Kind::On;
                    Ok(())
                })?;
            }
        }
        let mut certain: Vec<bool> = (0..count).map(|i| on.iter().all(|on| on[i])).collect();
        // A feature that a variation changes is not certain: any of its lists may be the one applied.
        if let Some(variations) = self.variations {
            let records = variations.u32(4)? as usize;
            variations.records(8, records, 8, work)?;
            for r in 0..records {
                let substitution = variations.offset32(8 + 8 * r + 4)?;
                let changes = substitution.u16(4)? as usize;
                substitution.records(6, changes, 6, work)?;
                for c in 0..changes {
                    let index = substitution.u16(6 + 6 * c)?;
                    if !used[index as usize] {
                        continue;
                    }
                    let (_, feature) = self.feature(index)?;
                    let alternate = substitution.offset32(6 + 6 * c + 2)?;
                    for list in [feature, alternate] {
                        self.each_lookup(list, work, |lookup| {
                            *active.get_mut(lookup).ok_or(fail("a lookup index past the list"))? = true;
                            certain[lookup] = false;
                            Ok(())
                        })?;
                    }
                }
            }
        }
        Ok(Selection { certain, active })
    }

    /// The default language system that text of `script` is shaped with: its own
    /// script's, or else that of DFLT, dflt or latn, as HarfBuzz falls back.
    fn langsys(&self, script: &[u8; 4]) -> Read<Option<Data<'a>>> {
        for tag in [script, b"DFLT", b"dflt", b"latn"] {
            if let Some(found) = self.script(tag)? {
                return found.nullable16(0);
            }
        }
        Ok(None)
    }

    fn script(&self, tag: &[u8; 4]) -> Read<Option<Data<'a>>> {
        let count = self.scripts.u16(0)? as usize;
        for i in 0..count {
            let at = 2 + 6 * i;
            if self.scripts.u32(at)?.to_be_bytes() == *tag {
                return self.scripts.offset16(at + 4).map(Some);
            }
        }
        Ok(None)
    }

    fn feature(&self, index: u16) -> Read<([u8; 4], Data<'a>)> {
        if index >= self.features.u16(0)? {
            return Err(fail("a feature index past the list"));
        }
        let at = 2 + 6 * index as usize;
        Ok((self.features.u32(at)?.to_be_bytes(), self.features.offset16(at + 4)?))
    }

    fn each_lookup(&self, feature: Data, work: &Work, mut each: impl FnMut(usize) -> Read<()>) -> Read<()> {
        let count = feature.u16(2)? as usize;
        feature.records(4, count, 2, work)?;
        (0..count).try_for_each(|i| each(feature.u16(4 + 2 * i)? as usize))
    }
}

/// The glyph classes of GDEF: 1 base, 2 ligature, 3 mark, 4 component.
pub(super) struct Gdef {
    classes: ClassDef,
    /// Whether the font gives classes. Without them a shaper makes its own from
    /// Unicode, and every glyph of the fast characters is a base glyph.
    given: bool,
}

pub(super) const MARK: u16 = 3;

impl Gdef {
    pub fn read(table: Option<&[u8]>, work: &Work) -> Read<Gdef> {
        let Some(table) = table else { return Ok(Gdef { classes: ClassDef::empty(), given: false }) };
        let data = Data::new(table);
        if data.u16(0)? != 1 {
            return Err(fail("a version that is not 1"));
        }
        match data.nullable16(4)? {
            Some(classes) => Ok(Gdef { classes: ClassDef::read(classes, work)?, given: true }),
            None => Ok(Gdef { classes: ClassDef::empty(), given: false }),
        }
    }

    pub fn class(&self, glyph: u16) -> u16 {
        if self.given { self.classes.class(glyph) } else { 1 }
    }

    /// Whether a lookup with `flag` skips `glyph`.
    pub fn skips(&self, flag: u16, glyph: u16) -> bool {
        match self.class(glyph) {
            1 => flag & 0x2 != 0,
            2 => flag & 0x4 != 0,
            // A mark is skipped by IgnoreMarks, and may be by a filtering set or attachment class.
            MARK => flag & 0xFF18 != 0,
            _ => false,
        }
    }
}
