//! `mandelbrot` of the Computer Language Benchmarks Game, step for step as in blood-benchmarks.
use std::io::Write;

fn main() {
    let n: u64 = std::env::args().nth(1).map_or(4000, |n| n.parse().expect("a number"));
    let header = format!("P4\n{n} {n}\n");
    let mut out = Vec::with_capacity(header.len() + (((n + 7) >> 3) * n) as usize);
    out.extend_from_slice(header.as_bytes());
    let (scale, tail) = (2.0 / n as f64, 8 - (n & 7));
    for y in 0..n {
        let ci = y as f64 * scale - 1.0;
        let (mut byte, mut bits) = (0u64, 0u64);
        for x in 0..n {
            let cr = x as f64 * scale - 1.5;
            let (mut zr, mut zi, mut tr, mut ti, mut i) = (0.0, 0.0, 0.0, 0.0, 0u64);
            while i < 50 && tr + ti <= 4.0 {
                zi = 2.0 * zr * zi + ci;
                zr = tr - ti + cr;
                tr = zr * zr;
                ti = zi * zi;
                i += 1;
            }
            byte <<= 1;
            if tr + ti <= 4.0 {
                byte |= 1;
            }
            bits += 1;
            if bits == 8 {
                out.push(byte as u8);
                (byte, bits) = (0, 0);
            } else if x == n - 1 {
                out.push((byte << tail) as u8);
                (byte, bits) = (0, 0);
            }
        }
    }
    std::io::stdout().write_all(&out).expect("the output is written");
}
