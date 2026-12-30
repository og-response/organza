# Blood and Rust: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, built for x86-64-v3

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 987 (935–1031) | 884 (845–905) | 887 (861–920) | 903 (857–1114) | 0.90 | 0.92 |
| spectral-norm | 1853 (1774–1967) | 1885 (1810–1983) | 1928 (1850–2064) | 1960 (1906–2019) | 1.04 | 1.06 |
| fannkuch-redux | 2860 (2781–2980) | 2972 (2874–3129) | 2930 (2812–3080) | 3000 (2970–3093) | 1.02 | 1.05 |
| mandelbrot | 4672 (4250–4975) | 4632 (4296–4985) | 4545 (4344–4935) | 4545 (4328–4892) | 0.97 | 0.97 |
| binary-trees | 2507 (2395–2716) | 2509 (2383–2650) | 3408 (2966–3561) | 3463 (3103–3617) | 1.36 | 1.38 |
| sieve (small) | 19 (18–20) | 24 (23–25) | 19 (18–20) | 27 (26–29) | 1.01 | 1.46 |
| mandelbrot (small) | 291 (256–296) | 296 (258–310) | 290 (261–303) | 292 (256–296) | 1.00 | 1.00 |
| nbody (small) | 264 (258–273) | 386 (384–395) | 273 (264–283) | 274 (268–282) | 1.03 | 1.04 |
| heapsort (small) | 69 (66–71) | 70 (69–75) | 80 (78–84) | 81 (79–85) | 1.15 | 1.16 |

Geometric mean of rust ÷ blood: 1.05, and 1.10 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 1.8 | 1.7 | 2.2 | 2.2 |
| spectral-norm | 1.8 | 1.7 | 2.2 | 2.1 |
| fannkuch-redux | 1.7 | 1.7 | 2.1 | 2.2 |
| mandelbrot | 9.4 | 9.3 | 9.7 | 9.5 |
| binary-trees | 65.7 | 65.7 | 66.1 | 66.1 |
| sieve (small) | 11.3 | 11.3 | 11.5 | 11.5 |
| mandelbrot (small) | 1.7 | 1.7 | 2.0 | 2.2 |
| nbody (small) | 1.7 | 1.7 | 2.2 | 2.1 |
| heapsort (small) | 5.6 | 5.6 | 5.8 | 5.7 |
