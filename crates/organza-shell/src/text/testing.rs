//! What the tests of the text of every system share: the fast path is compared with the system's own shaping, field by
//! field and bit by bit.

use std::fmt::Debug;

use organza::text::{FontId, FontMetrics, FontSpec, ShapedGlyph, ShapedRun, TextBackend};

use super::faces::Features;
use super::simple::Fast;
use super::{Atlas, MAX_WORDS, System, Text};

/// Texts that apps show, which the fast path takes once their pairs are known.
pub const SHOWN: &[&str] = &[
    "0",
    "$1,234.56",
    "-0.07%",
    "12.5 + 3 = 15.5",
    "Hello, world!",
    "AVATAR To Wa Ty",
    "office affiliate waffle",
    "it's a \"test\" (of 3) [a-z] {x}; a/b\\c <d> & e@f.gh #1 ~2 ^3 `4 | 5_6 *",
    "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}, \u{43c}\u{438}\u{440} 1234",
    "\u{39a}\u{3b1}\u{3bb}\u{3b7}\u{3bc}\u{3ad}\u{3c1}\u{3b1} \u{ab}5\u{bb}",
    "\u{201c}\u{c9}t\u{e9}\u{201d} \u{2013} \u{2018}\u{fc}ber\u{2019}\u{2026} \u{20ac}5 \u{2116}7 \u{2122}",
    "a \u{43f}\u{440} b (\u{434}\u{430}) \u{3a9}",
    " leading and trailing ",
];

/// The first and the last character of blocks that no font of text has whole, and of two that run to the left.
const BLOCKS: [[u32; 2]; 26] = [
    [0x5D0, 0x5EA],
    [0x620, 0x652],
    [0x700, 0x74F],
    [0x900, 0x97F],
    [0x980, 0x9FF],
    [0xB80, 0xBFF],
    [0xE00, 0xE7F],
    [0x1000, 0x109F],
    [0x1100, 0x11FF],
    [0x1200, 0x137F],
    [0x1780, 0x17FF],
    [0x20D0, 0x20FF],
    [0x2190, 0x2BFF],
    [0x2E80, 0x2FDF],
    [0x3000, 0x33FF],
    [0x4E00, 0x9FFF],
    [0xA000, 0xA4CF],
    [0xAC00, 0xD7A3],
    [0xE000, 0xE0FF],
    [0xFE00, 0xFE0F],
    [0xFF00, 0xFFEF],
    [0x10330, 0x1034F],
    [0x1D400, 0x1D7FF],
    [0x1F000, 0x1F2FF],
    [0x1F300, 0x1FAFF],
    [0x20000, 0x2A6DF],
];

/// Every field of a run as bits, so that "equal" means the same bits.
pub fn bits(run: &ShapedRun) -> Vec<u32> {
    let mut out = vec![run.width.to_bits(), run.metrics.ascent.to_bits(), run.metrics.descent.to_bits()];
    for g in &run.glyphs {
        out.extend([u32::from(g.id), g.x.to_bits(), g.y.to_bits(), g.cluster, g.font.0]);
    }
    out
}

/// Numbers that look random and are the same in every run of the tests. The first one is not zero.
pub struct Random(pub u64);

impl Random {
    /// A number below `below`.
    pub fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }

    /// Up to `most` of the characters `letters`, and at least one.
    pub fn text(&mut self, letters: &[char], most: usize) -> String {
        (0..1 + self.next(most)).map(|_| letters[self.next(letters.len())]).collect()
    }
}

/// What the fast path did with some texts.
#[derive(Debug, Default)]
pub struct Count {
    /// The faces that have a fast path.
    pub faces: usize,
    /// The texts that it shaped, refused, and did not know an advance of.
    pub shaped: usize,
    /// See above.
    pub refused: usize,
    /// See above.
    pub unknown: usize,
    /// The faces that gave two answers for the same pair.
    pub disagreed: usize,
}

impl<S: System, A: Atlas> Text<S, A> {
    /// The run of `source` as the system gives it, without the fast path.
    pub fn ordinary(&mut self, font: FontId, size: f32, source: &str) -> ShapedRun {
        let metrics = self.faces.get(font).map_or(FontMetrics::default(), |face| face.metrics(size));
        let mut run = ShapedRun { metrics, ..ShapedRun::default() };
        self.shaper.shape(&mut self.system, &mut self.faces, font, size, source, false, &mut run);
        run
    }

    /// Shapes `source` as an app does, and checks the result if the fast path gave it. Returns what the fast path did.
    pub fn check(&mut self, font: FontId, size: f32, source: &str) -> Fast {
        let face = self.faces.get(font).expect("a face");
        let mut run = ShapedRun { metrics: face.metrics(size), ..ShapedRun::default() };
        let fast = self.simple.shape(font, face.scale(size), source, || face.plan(), &mut run);
        match fast {
            Fast::Shaped => {
                assert_eq!(bits(&run), bits(&self.ordinary(font, size, source)), "{font:?} at {size}: {source:?}");
            }
            Fast::Unknown => drop(self.shape(font, size, source)),
            Fast::Refused => {}
        }
        fast
    }

    /// Compares the fast path with the system in every fourth of `fonts`, from the one at `quarter` on: for every
    /// character that the plan of the font has, and for random texts, with each set of features.
    pub fn compare(&mut self, fonts: Vec<S::Font>, quarter: usize) -> Count {
        const WORDS: &str = "aeinorstlfAVTWYLPcgjy  0123456789.,-:;'\"()/&!? \u{e9}\u{f1}\u{fc}\u{430}\u{435}\u{438}\
            \u{43e}\u{442}\u{440}\u{443}\u{413}\u{422}\u{423}\u{3b1}\u{3bf}\u{3c1}\u{3c5}\u{3a4}\u{2013}\u{2019}\
            \u{201c}\u{2026}";
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ quarter as u64);
        let mut count = Count::default();
        let words: Vec<char> = WORDS.chars().collect();
        for own in fonts.into_iter().skip(quarter).step_by(4) {
            let plain = self.faces.number(own, Features::default());
            let Some(plan) = self.faces.get(plain).and_then(|face| face.plan()) else { continue };
            let letters: Vec<char> =
                (0x20..0x2300).filter_map(char::from_u32).filter(|&c| plan.glyph(c).is_some()).collect();
            // A font of a script beyond these.
            if letters.is_empty() {
                continue;
            }
            count.faces += 1;
            for (tabular, apart) in [(false, false), (true, false), (false, true), (true, true)] {
                let font = FontId(plain.0 & !3 | Features { tabular, apart }.index() as u32);
                let mut texts: Vec<String> = Vec::new();
                if !tabular && !apart {
                    texts.extend(letters.iter().map(|c| format!("{c}{c} a{c}\u{43e}{c}1")));
                    texts.extend((0..60).map(|_| random.text(&letters, 12)));
                }
                texts.extend((0..60).map(|_| random.text(&words, 24)));
                // The second time, almost every pair is known, most from another text.
                for size in [15.25, 13.] {
                    for source in &texts {
                        match self.check(font, size, source) {
                            Fast::Shaped => count.shaped += 1,
                            Fast::Unknown => count.unknown += 1,
                            Fast::Refused => count.refused += 1,
                        }
                    }
                }
            }
            count.disagreed += self.simple.disagreed();
            self.simple.release();
            self.faces.release();
        }
        count
    }

    /// Shapes words of many scripts, most of which came before, and checks that each text has the glyphs that `fresh`
    /// gives, which keeps nothing. `name` gives what a font is known by.
    pub fn compare_with_fresh<N: PartialEq + Debug>(&mut self, fresh: &mut Text<S, A>, name: impl Fn(&S::Font) -> N) {
        let mut random = Random(11);
        let mut seen: Vec<String> = Vec::new();
        let mut most = [0; 3];
        for round in 0..3000 {
            let blocks = [0; 2].map(|_| BLOCKS[random.next(BLOCKS.len())]);
            let letters = 1 + random.next(5);
            let word = (0..letters).filter_map(|_| {
                let [first, last] = blocks[random.next(2)];
                char::from_u32(first + random.next((last - first + 1) as usize) as u32)
            });
            seen.push(word.collect());
            // The new word among three that came before.
            let mut source = seen[round].clone();
            for _ in 0..3 {
                source += ["", " ", "a", " 1"][random.next(4)];
                source += &seen[random.next(seen.len())];
            }
            let spec = FontSpec { weight: [400, 700][round % 2], ..FontSpec::default() };
            let runs = [&mut *self, &mut *fresh].map(|text| {
                let font = text.font(&spec);
                let run = text.shape(font, 14., &source);
                let name = |g: &ShapedGlyph| name(&text.faces.get(g.font).expect("a face").font);
                run.glyphs.iter().map(|g| (g.id, g.x.to_bits(), g.y.to_bits(), g.cluster, name(g))).collect::<Vec<_>>()
            });
            assert_eq!(runs[0], runs[1], "{source:?}");
            for (most, kept) in most.iter_mut().zip(self.shaper.kept()) {
                *most = kept.max(*most);
            }
            fresh.shaper.release();
        }
        assert!(most[1] > 1000 && (1000..=MAX_WORDS).contains(&most[2]), "{most:?}");
    }
}
