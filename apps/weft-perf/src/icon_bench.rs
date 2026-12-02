//! `weft-perf --bench-icons`: the mean time to rasterize each icon in
//! `weft::icons::ALL` with Weft and with Core Graphics, at 24 and 96 device
//! pixels, and the ratio. Each figure is the mean over enough runs to last a
//! tenth of a second. Both include the bitmap's allocation.

use std::hint::black_box;
use std::time::{Duration, Instant};

use weft::Icon;
use weft_macos::reference::rasterize_icon;

const SIZES: [u32; 2] = [24, 96];
const MIN_TIME: Duration = Duration::from_millis(100);

/// The mean time of one call to `f`.
fn mean_time(mut f: impl FnMut()) -> Duration {
    f();
    let mut runs = 1u32;
    loop {
        let start = Instant::now();
        for _ in 0..runs {
            f();
        }
        let elapsed = start.elapsed();
        if elapsed >= MIN_TIME || runs >= 1 << 22 {
            return elapsed / runs;
        }
        runs *= 4;
    }
}

pub fn run() {
    println!("{:<14} {:>5} {:>12} {:>12} {:>9}", "icon", "px", "weft (us)", "cg (us)", "cg/weft");
    let mut totals = [(Duration::ZERO, Duration::ZERO); SIZES.len()];
    for (name, svg) in weft::icons::ALL {
        let icon = Icon::from_svg(svg).expect("the set reads");
        for (k, size) in SIZES.into_iter().enumerate() {
            let weft = mean_time(|| {
                black_box(icon.rasterize(size, size));
            });
            let cg = mean_time(|| {
                black_box(rasterize_icon(&icon, size, size));
            });
            totals[k].0 += weft;
            totals[k].1 += cg;
            println!("{name:<14} {size:>5} {:>12.2} {:>12.2} {:>8.2}x", micros(weft), micros(cg), ratio(cg, weft));
        }
    }
    let count = weft::icons::ALL.len() as u32;
    for (k, size) in SIZES.into_iter().enumerate() {
        let (weft, cg) = (totals[k].0 / count, totals[k].1 / count);
        println!("{:<14} {size:>5} {:>12.2} {:>12.2} {:>8.2}x", "mean", micros(weft), micros(cg), ratio(cg, weft));
    }
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

fn ratio(cg: Duration, weft: Duration) -> f64 {
    cg.as_secs_f64() / weft.as_secs_f64()
}
