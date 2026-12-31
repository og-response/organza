//! A PNG file of a picture, for a test or an agent that looks at the page. It packs well enough for a page, whose rows are much
//! alike, and fast: it looks at one earlier place for what repeats.

use std::io;
use std::path::Path;

use organza::Image;

/// How far back a repeat may start, and how long it may be: what the format can say.
const WINDOW: usize = 32 * 1024;
const LONGEST: usize = 258;
/// A shorter repeat takes no less room than its bytes.
const SHORTEST: usize = 4;

/// The picture as a PNG file. One that is opaque all over has no alpha in it.
pub fn encode(image: &Image) -> Vec<u8> {
    let pixels = image.pixels.as_chunks::<4>().0;
    let is_opaque = pixels.iter().all(|pixel| pixel[3] == 255);
    let step = if is_opaque { 3 } else { 4 };
    let raw: Vec<u8> = pixels.iter().flat_map(|pixel| straight(*pixel).into_iter().take(step)).collect();
    let rows = filtered(&raw, image.width as usize * step, step);

    let mut head = Vec::new();
    head.extend(image.width.to_be_bytes());
    head.extend(image.height.to_be_bytes());
    head.extend([8, if is_opaque { 2 } else { 6 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in [(b"IHDR", head), (b"IDAT", packed(&rows)), (b"IEND", Vec::new())] {
        // Four gigabytes are more than an image can have.
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(name);
        out.extend(data);
        let sum = crc(&out[start..]);
        out.extend(sum.to_be_bytes());
    }
    out
}

/// Writes `width` by `height` pixels to `path` as a PNG file. They are as the renderers give them: BGRA, premultiplied, rows
/// packed, top first.
pub fn write(path: &Path, mut bgra: Vec<u8>, width: usize, height: usize) -> io::Result<()> {
    bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    let size = u32::try_from(width).ok().zip(u32::try_from(height).ok());
    let image = size.and_then(|(width, height)| Image::new(width, height, bgra));
    let image =
        image.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the pixels do not fill the picture"))?;
    std::fs::write(path, encode(&image))
}

/// The pixel with its colours not multiplied by its alpha, as the format has them.
fn straight([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let part = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a).max(1)).min(255) as u8;
    if a == 255 { [r, g, b, a] } else { [part(r), part(g), part(b), a] }
}

/// The rows of `width` bytes, each after the number of its filter: the differences to the bytes on the left, to those
/// above, or none, whichever has the smallest numbers.
fn filtered(raw: &[u8], width: usize, step: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / width.max(1));
    let mut above = vec![0; width];
    for row in raw.chunks_exact(width.max(1)) {
        let left = |at: usize| if at < step { 0 } else { row[at - step] };
        let plain = row.to_vec();
        let sub: Vec<u8> = (0..width).map(|at| row[at].wrapping_sub(left(at))).collect();
        let up: Vec<u8> = (0..width).map(|at| row[at].wrapping_sub(above[at])).collect();
        let size = |row: &[u8]| row.iter().map(|&byte| u64::from((byte as i8).unsigned_abs())).sum::<u64>();
        let best = [(2, up), (1, sub), (0, plain)].into_iter().min_by_key(|(_, row)| size(row));
        if let Some((filter, bytes)) = best {
            out.push(filter);
            out.extend(bytes);
        }
        above.copy_from_slice(row);
    }
    out
}

/// The bytes packed as zlib has them, in one block with the codes that the format fixes.
fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut out = Bits { out: vec![0x78, 0x01], held: 0, count: 0 };
    out.put(0b011, 3);
    let mut last = vec![usize::MAX; 1 << 15];
    let mut at = 0;
    while at < bytes.len() {
        let mut long = 0;
        let mut back = 0;
        if let Some(&[a, b, c, d]) = bytes[at..].first_chunk() {
            let seen = &mut last[(u32::from_le_bytes([a, b, c, d]).wrapping_mul(0x9e37_79b1) >> 17) as usize];
            let from = std::mem::replace(seen, at);
            if from != usize::MAX && at - from <= WINDOW {
                let limit = LONGEST.min(bytes.len() - at);
                long = (0..limit).take_while(|i| bytes[from + i] == bytes[at + i]).count();
                back = at - from;
            }
        }
        if long >= SHORTEST {
            out.repeat(long, back);
            at += long;
        } else {
            out.symbol(u32::from(bytes[at]));
            at += 1;
        }
    }
    out.symbol(256);
    let mut out = out.finish();
    out.extend(adler(bytes).to_be_bytes());
    out
}

/// Bits put one after the other, the lowest of each byte first.
struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, bits: u32, count: u32) {
        self.held |= u64::from(bits) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    /// A code of Huffman, whose highest bit comes first.
    fn code(&mut self, code: u32, count: u32) {
        self.put(code.reverse_bits() >> (32 - count), count);
    }

    /// A byte, the end at 256, or how long a repeat is.
    fn symbol(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xc0 + symbol - 280, 8),
        }
    }

    /// The `long` bytes that start `back` bytes before.
    fn repeat(&mut self, long: usize, back: usize) {
        if long == LONGEST {
            self.symbol(285);
        } else {
            let (code, extra, bits) = step_of(long as u32 - 3, 4);
            self.symbol(257 + code);
            self.put(extra, bits);
        }
        let (code, extra, bits) = step_of(back as u32 - 1, 2);
        self.code(code, 5);
        self.put(extra, bits);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
        self.out
    }
}

/// Where `value` lies in the steps of the format, of which `each` in a row are equally wide and the next ones twice as
/// wide: the number of the step, how far into it the value is, and the bits that takes.
fn step_of(value: u32, each: u32) -> (u32, u32, u32) {
    if value < each * 2 {
        return (value, 0, 0);
    }
    let bits = value.ilog2() - each.ilog2();
    (bits * each + (value >> bits), value & ((1 << bits) - 1), bits)
}

fn adler(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // So many bytes do not overflow the sums.
    for part in bytes.chunks(5552) {
        for &byte in part {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

fn crc(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut at = 0;
        while at < 256 {
            let mut value = at as u32;
            let mut bit = 0;
            while bit < 8 {
                value = if value & 1 == 1 { 0xedb8_8320 ^ value >> 1 } else { value >> 1 };
                bit += 1;
            }
            table[at] = value;
            at += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |sum, &byte| TABLE[((sum ^ u32::from(byte)) & 0xff) as usize] ^ sum >> 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unpacks what [`packed`] makes, by the rules of the format.
    fn unpacked(packed: &[u8]) -> Vec<u8> {
        let (body, sum) = packed[2..].split_at(packed.len() - 6);
        let mut at = 0;
        let mut bit = || {
            at += 1;
            u32::from(body[(at - 1) / 8] >> ((at - 1) % 8) & 1)
        };
        let mut low = |count: u32| (0..count).fold(0, |value, n| value | bit() << n);
        assert_eq!(low(3), 0b011);
        let mut out: Vec<u8> = Vec::new();
        loop {
            let mut high = |code: u32, count: u32| (0..count).fold(code, |code, _| code << 1 | low(1));
            let mut code = high(0, 7);
            let symbol = if code < 24 {
                256 + code
            } else {
                code = high(code, 1);
                match code {
                    0x30..=0xbf => code - 0x30,
                    0xc0..=0xc7 => code - 0xc0 + 280,
                    _ => high(code, 1) - 0x190 + 144,
                }
            };
            match symbol {
                0..=255 => out.push(symbol as u8),
                256 => break,
                _ => {
                    let long = match symbol - 257 {
                        28 => 258,
                        code @ 0..8 => code + 3,
                        code => ((4 + code % 4) << (code / 4 - 1)) + low(code / 4 - 1) + 3,
                    };
                    let far = (0..5).fold(0, |code, _| code << 1 | low(1));
                    let back = if far < 4 { far } else { ((2 + far % 2) << (far / 2 - 1)) + low(far / 2 - 1) } + 1;
                    for _ in 0..long {
                        out.push(out[out.len() - back as usize]);
                    }
                }
            }
        }
        assert_eq!(sum, adler(&out).to_be_bytes());
        out
    }

    #[test]
    fn what_is_packed_unpacks_to_the_same_bytes() {
        let mut seed = 1u32;
        let noise: Vec<u8> = (0..70_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as u8
            })
            .collect();
        // A repeat of each length, at distances from 1 to the farthest.
        let mut repeats = noise[..40_000].to_vec();
        for (long, byte) in (1..=300).zip(&noise) {
            let from = repeats.len() - 1 - long * long % 33_000;
            (0..long).for_each(|at| repeats.push(repeats[from + at]));
            repeats.push(*byte);
        }
        for bytes in [vec![], vec![7], vec![0; 100_000], b"abcabcabcabcabd".to_vec(), noise, repeats] {
            assert!(unpacked(&packed(&bytes)) == bytes, "{} bytes", bytes.len());
        }
        assert!(packed(&[0; 100_000]).len() < 1000);
    }

    #[test]
    fn a_picture_has_the_parts_of_a_png_and_no_alpha_when_it_needs_none() {
        let image = |pixels: &[u8]| Image::new(2, 1, pixels).expect("an image");
        let png = encode(&image(&[1, 2, 3, 255, 4, 5, 6, 255]));
        assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");
        assert_eq!(png[8..29], *b"\0\0\0\rIHDR\0\0\0\x02\0\0\0\x01\x08\x02\0\0\0");
        assert_eq!(png[png.len() - 12..], *b"\0\0\0\0IEND\xae\x42\x60\x82");
        let data = |png: &[u8]| {
            let long = u32::from_be_bytes(png[33..37].try_into().expect("four bytes")) as usize;
            unpacked(&png[41..41 + long])
        };
        assert_eq!(data(&png), [1, 1, 2, 3, 3, 3, 3]);
        let half = encode(&image(&[64, 0, 0, 128, 0, 0, 0, 0]));
        assert_eq!(half[25], 6);
        assert_eq!(data(&half), [2, 128, 0, 0, 128, 0, 0, 0, 0]);
    }
}
