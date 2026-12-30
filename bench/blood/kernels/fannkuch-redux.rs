//! `fannkuch-redux` of the Computer Language Benchmarks Game, step for step as in blood-benchmarks.
fn fannkuch(n: usize) -> (i64, i64) {
    if n == 0 {
        return (0, 0);
    }
    let (mut perm, mut perm1, mut count) = (vec![0usize; n], (0..n).collect::<Vec<_>>(), vec![0usize; n]);
    let (mut max_flips, mut perm_count, mut checksum, mut r) = (0i64, 0u64, 0i64, n);
    loop {
        while r != 1 {
            count[r - 1] = r;
            r -= 1;
        }
        for i in 0..n {
            perm[i] = perm1[i];
        }
        let mut flips = 0;
        loop {
            let k = perm[0];
            if k == 0 {
                break;
            }
            for i in 0..(k + 1) >> 1 {
                let tmp = perm[i];
                perm[i] = perm[k - i];
                perm[k - i] = tmp;
            }
            flips += 1;
        }
        max_flips = max_flips.max(flips);
        if perm_count & 1 == 0 {
            checksum += flips;
        } else {
            checksum -= flips;
        }
        loop {
            if r == n {
                return (checksum, max_flips);
            }
            let first = perm1[0];
            for i in 0..r {
                perm1[i] = perm1[i + 1];
            }
            perm1[r] = first;
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
        perm_count += 1;
    }
}

fn main() {
    let n = std::env::args().nth(1).map_or(10, |n| n.parse().expect("a number"));
    let (checksum, max_flips) = fannkuch(n);
    print!("{checksum}\nPfannkuchen({n}) = {max_flips}\n");
}
