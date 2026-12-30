# Blood and Rust: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, built for x86-64-v3

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 858 (851–876) | 842 (823–928) | 700 (693–851) | 711 (691–817) | 0.82 | 0.83 |
| spectral-norm | 1235 (1207–1325) | 1215 (1193–1338) | 1222 (1201–1307) | 1361 (1340–1452) | 0.99 | 1.10 |
| fannkuch-redux | 1991 (1949–2133) | 1993 (1968–2167) | 2297 (2258–2475) | 2285 (2219–2475) | 1.15 | 1.15 |
| mandelbrot | 3091 (3030–3238) | 3046 (2980–3231) | 2971 (2963–3322) | 3006 (2966–3211) | 0.96 | 0.97 |
| binary-trees | 5463 (5268–5779) | 5427 (5117–5624) | 4739 (4685–5053) | 4851 (4743–5127) | 0.87 | 0.89 |
| sieve (small) | 41 (39–43) | 41 (40–43) | 38 (37–39) | 45 (44–48) | 0.95 | 1.11 |
| mandelbrot (small) | 198 (195–208) | 197 (195–235) | 196 (194–228) | 197 (194–212) | 0.99 | 1.00 |
| nbody (small) | 152 (151–156) | 208 (207–217) | 188 (186–194) | 187 (186–189) | 1.24 | 1.23 |
| heapsort (small) | 59 (57–62) | 57 (56–58) | 63 (62–65) | 63 (61–66) | 1.07 | 1.07 |

Geometric mean of rust ÷ blood: 1.00, and 1.03 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 3.9 | 3.9 | 3.9 | 3.9 |
| spectral-norm | 3.9 | 3.9 | 3.9 | 3.9 |
| fannkuch-redux | 3.9 | 3.9 | 3.9 | 3.9 |
| mandelbrot | 11.0 | 11.0 | 11.1 | 11.1 |
| binary-trees | 100.0 | 100.0 | 67.9 | 67.9 |
| sieve (small) | 12.9 | 12.9 | 13.0 | 13.0 |
| mandelbrot (small) | 3.9 | 3.9 | 3.9 | 3.9 |
| nbody (small) | 3.9 | 3.8 | 3.9 | 3.9 |
| heapsort (small) | 7.2 | 7.1 | 7.2 | 7.2 |
