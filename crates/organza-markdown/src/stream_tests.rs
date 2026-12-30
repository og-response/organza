//! A source that grows is read from its last block on. It must have the blocks of one that is read at once.

use crate::model::{Block, Source, parse};
use crate::record_tests::{Rng, cuts, random_text, show, texts};

/// A source and all the blocks that it gave.
#[derive(Default)]
struct Stream {
    source: Source,
    blocks: Vec<Block>,
}

impl Stream {
    /// Sets the source to `text`. Returns how many blocks were not read again.
    fn set(&mut self, text: &str) -> usize {
        let (kept, new) = self.source.set(text);
        self.blocks.truncate(kept);
        self.blocks.extend(new);
        assert_eq!(show(&self.blocks), show(&parse(text)), "{text:?}");
        kept
    }
}

#[test]
fn each_recorded_text_streams_in_a_character_at_a_time() {
    for (text, _) in texts().filter(|(_, is_cut)| *is_cut) {
        let mut stream = Stream::default();
        for cut in cuts(&text) {
            stream.set(cut);
        }
    }
}

/// Definitions, links and blocks of all kinds, in pieces of any length.
#[test]
fn long_random_texts_stream_in_by_pieces() {
    for seed in 0..600 {
        let mut rng = Rng::new(seed);
        let text: String = (0..2 + rng.below(6)).map(|_| random_text(rng.below(1 << 20)) + "\n").collect();
        let mut stream = Stream::default();
        let all: Vec<&str> = cuts(&text).collect();
        let mut next = 0;
        while next < all.len() {
            stream.set(all[next]);
            next += 1 + rng.below(12);
        }
        stream.set(&text);
        // The end is written again, as when an answer is replaced.
        stream.set(&(all[rng.below(all.len())].to_string() + &random_text(seed)));
    }
}

/// Single characters in any order, most of them with a meaning. No text may make the parser panic.
#[test]
fn random_characters_stream_in() {
    let all: Vec<char> =
        "\n\n\n   \t\r\0**__~~``[]()<>!&#;:|\\--+=\"'/.?x01aé“🙂\u{2028}\u{a0}\u{feff}".chars().collect();
    for seed in 0..2000 {
        let mut rng = Rng::new(seed);
        let mut stream = Stream::default();
        let mut text = String::new();
        for _ in 0..40 {
            text.push(all[rng.below(all.len())]);
            stream.set(&text);
        }
    }
}

#[test]
fn a_definition_reads_the_blocks_again_from_the_first_link_to_it() {
    let mut stream = Stream::default();
    let text = "# Title\n\none\n\ntwo [a]\n\nthree\n\nfour [b]\n\nfive\n\nsix\n\n";
    stream.set(text);
    assert_eq!(stream.set(&format!("{text}[c]: /u\n\n")), 6);
    assert_eq!(stream.set(&format!("{text}[c]: /u\n\n[b]: /v")), 4);
    assert_eq!(stream.set(&format!("{text}[c]: /u\n\n[b]: /v\n\n[a]: /w")), 2);
    // No address changes any more, so only the end is read.
    assert!(stream.set(&format!("{text}[c]: /u\n\n[b]: /v\n\n[a]: /w\n\nseven\n\neight")) > 4);
}

#[test]
fn the_first_of_two_definitions_counts_while_they_stream_in() {
    let mut stream = Stream::default();
    for cut in cuts("[a]\n\n[a]: /one\n\ntext\n\n[a]: /two\n\n[a]") {
        stream.set(cut);
    }
    let addresses = stream.blocks.iter().filter_map(|block| match block {
        Block::Paragraph(runs) => runs.iter().next()?.1.link.as_deref(),
        _ => None,
    });
    assert_eq!(addresses.collect::<Vec<_>>(), ["/one", "/one"]);
}
