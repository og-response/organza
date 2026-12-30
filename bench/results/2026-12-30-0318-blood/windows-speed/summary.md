# Blood and Rust: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, built for x86-64-v3

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 814 (811–817) | 1167 (1165–1172) | 755 (748–761) | 755 (748–761) | 0.93 | 0.93 |
| spectral-norm | 1548 (1547–1553) | 1552 (1548–1556) | 1609 (1601–1616) | 1609 (1598–1618) | 1.04 | 1.04 |
| fannkuch-redux | 2402 (2399–2405) | 2450 (2441–2464) | 2419 (2409–2432) | 2423 (2418–2449) | 1.01 | 1.01 |
| mandelbrot | 3927 (3917–3953) | 3922 (3916–4033) | 3921 (3911–3952) | 3930 (3920–3976) | 1.00 | 1.00 |
| binary-trees | 5746 (5704–6246) | 5552 (5485–5804) | 5196 (5168–5310) | 5267 (5244–5691) | 0.90 | 0.92 |
| sieve (small) | 23 (23–24) | 18 (18–24) | 18 (17–19) | 26 (25–26) | 0.78 | 1.11 |
| mandelbrot (small) | 240 (239–242) | 240 (240–242) | 240 (239–242) | 240 (239–242) | 1.00 | 1.00 |
| nbody (small) | 214 (213–215) | 300 (300–306) | 218 (217–222) | 218 (218–221) | 1.02 | 1.02 |
| heapsort (small) | 57 (57–59) | 55 (54–55) | 63 (62–66) | 63 (63–65) | 1.11 | 1.11 |

Geometric mean of rust ÷ blood: 0.97, and 1.01 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 3.9 | 3.9 | 3.9 | 3.9 |
| spectral-norm | 3.9 | 3.9 | 3.9 | 3.9 |
| fannkuch-redux | 3.9 | 3.9 | 3.9 | 3.9 |
| mandelbrot | 11.1 | 11.1 | 11.1 | 11.1 |
| binary-trees | 100.0 | 100.0 | 68.0 | 68.0 |
| sieve (small) | 12.9 | 12.9 | 13.0 | 13.0 |
| mandelbrot (small) | 3.9 | 3.9 | 3.9 | 3.9 |
| nbody (small) | 3.9 | 3.9 | 3.9 | 3.9 |
| heapsort (small) | 7.2 | 7.2 | 7.2 | 7.2 |
