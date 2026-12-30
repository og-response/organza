# Blood and Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 624 (574–646) | 603 (567–643) | 692 (641–794) | 698 (635–947) | 1.11 | 1.12 |
| spectral-norm | 1348 (1306–1529) | 1364 (1289–1420) | 1376 (1333–1661) | 1424 (1311–2082) | 1.02 | 1.06 |
| fannkuch-redux | 2314 (2171–2546) | 2288 (2126–2553) | 2403 (2323–2739) | 2385 (2261–2622) | 1.04 | 1.03 |
| mandelbrot | 3985 (3580–4497) | 3852 (3667–4069) | 3815 (3600–4543) | 4092 (3603–4714) | 0.96 | 1.03 |
| binary-trees | 3456 (3170–3915) | 3707 (3322–4568) | 3124 (2684–3731) | 3046 (2616–3784) | 0.90 | 0.88 |
| sieve (small) | 18 (17–29) | 19 (16–25) | 19 (17–29) | 25 (21–38) | 1.03 | 1.37 |
| mandelbrot (small) | 298 (280–349) | 306 (275–331) | 289 (260–320) | 289 (279–312) | 0.97 | 0.97 |
| nbody (small) | 173 (162–190) | 166 (158–201) | 168 (161–192) | 172 (164–200) | 0.97 | 1.00 |
| heapsort (small) | 58 (49–64) | 58 (51–90) | 79 (71–103) | 87 (72–96) | 1.36 | 1.49 |

Geometric mean of rust ÷ blood: 1.03, and 1.09 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 1.4 | 1.4 | 1.5 | 1.4 |
| spectral-norm | 1.6 | 1.5 | 1.6 | 1.6 |
| fannkuch-redux | 1.5 | 1.5 | 1.4 | 1.4 |
| mandelbrot | 9.0 | 9.0 | 9.1 | 9.1 |
| binary-trees | 33.6 | 33.6 | 33.6 | 33.7 |
| sieve (small) | 11.0 | 10.9 | 11.0 | 11.0 |
| mandelbrot (small) | 1.4 | 1.4 | 1.5 | 1.5 |
| nbody (small) | 1.4 | 1.4 | 1.5 | 1.4 |
| heapsort (small) | 5.2 | 5.2 | 5.3 | 5.3 |
