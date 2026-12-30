//! `spectral-norm` of the Computer Language Benchmarks Game, step for step as in blood-benchmarks.
#[inline]
fn a(i: u64, j: u64) -> f64 {
    let s = i + j;
    1.0 / (((s * (s + 1)) >> 1) + i + 1) as f64
}

fn a_times(u: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        let mut sum = 0.0;
        for j in 0..u.len() {
            sum += a(i as u64, j as u64) * u[j];
        }
        out[i] = sum;
    }
}

fn at_times(u: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        let mut sum = 0.0;
        for j in 0..u.len() {
            sum += a(j as u64, i as u64) * u[j];
        }
        out[i] = sum;
    }
}

fn main() {
    let n = std::env::args().nth(1).map_or(2500, |n| n.parse().expect("a number"));
    let (mut u, mut v, mut tmp) = (vec![1.0; n], vec![0.0; n], vec![0.0; n]);
    for _ in 0..10 {
        a_times(&u, &mut tmp);
        at_times(&tmp, &mut v);
        a_times(&v, &mut tmp);
        at_times(&tmp, &mut u);
    }
    let (mut vbv, mut vv) = (0.0, 0.0);
    for i in 0..n {
        vbv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    println!("{:.9}", (vbv / vv as f64).sqrt());
}
