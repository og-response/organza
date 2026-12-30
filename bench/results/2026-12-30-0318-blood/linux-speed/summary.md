# Blood and Rust: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, built for x86-64-v3

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 891 (884–892) | 779 (774–782) | 722 (716–970) | 720 (714–725) | 0.81 | 0.81 |
| spectral-norm | 1262 (1255–1267) | 1263 (1255–1270) | 1262 (1255–1270) | 1407 (1400–1413) | 1.00 | 1.12 |
| fannkuch-redux | 2191 (2181–2215) | 2246 (2240–2260) | 2469 (2461–2480) | 2262 (2251–2266) | 1.13 | 1.03 |
| mandelbrot | 3192 (3180–3199) | 3187 (3179–3196) | 3274 (3264–3281) | 3283 (3271–3296) | 1.03 | 1.03 |
| binary-trees | 1989 (1980–1996) | 1847 (1839–1856) | 2241 (2233–2251) | 2268 (2239–2292) | 1.13 | 1.14 |
| sieve (small) | 34 (34–34) | 34 (34–35) | 34 (34–35) | 40 (39–40) | 1.01 | 1.18 |
| mandelbrot (small) | 202 (201–202) | 206 (206–206) | 201 (200–201) | 202 (201–203) | 0.99 | 1.00 |
| nbody (small) | 155 (155–156) | 215 (215–221) | 194 (194–204) | 194 (194–204) | 1.25 | 1.25 |
| heapsort (small) | 56 (56–56) | 57 (57–58) | 60 (59–61) | 60 (60–63) | 1.06 | 1.07 |

Geometric mean of rust ÷ blood: 1.04, and 1.06 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 1.7 | 1.7 | 2.2 | 2.2 |
| spectral-norm | 1.8 | 1.8 | 2.1 | 2.3 |
| fannkuch-redux | 1.7 | 1.7 | 2.1 | 2.2 |
| mandelbrot | 9.4 | 9.3 | 9.6 | 9.5 |
| binary-trees | 65.7 | 65.7 | 66.1 | 66.2 |
| sieve (small) | 11.3 | 11.3 | 11.4 | 11.5 |
| mandelbrot (small) | 1.7 | 1.7 | 2.2 | 2.2 |
| nbody (small) | 1.7 | 1.7 | 2.0 | 2.2 |
| heapsort (small) | 5.6 | 5.6 | 5.6 | 5.7 |
