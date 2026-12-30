# Blood and Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1

## Speed: wall time in ms, the median of 10 runs, with the shortest and the longest

| Program | blood | blood thin | rust | rust checked | rust ÷ blood | rust checked ÷ blood |
| --- | --- | --- | --- | --- | --- | --- |
| nbody | 823 (672–934) | 804 (690–1116) | 933 (866–1103) | 930 (871–1100) | 1.13 | 1.13 |
| spectral-norm | 1621 (1522–1774) | 1652 (1501–1849) | 1633 (1497–2246) | 1752 (1565–2618) | 1.01 | 1.08 |
| fannkuch-redux | 2874 (2489–3247) | 2889 (2477–3379) | 2914 (2607–3471) | 2962 (2627–4361) | 1.01 | 1.03 |
| mandelbrot | 4558 (4150–5110) | 4746 (4155–5501) | 4519 (4213–5324) | 4478 (4284–4792) | 0.99 | 0.98 |
| binary-trees | 3909 (3424–4566) | 3923 (3370–4880) | 3183 (2845–4375) | 3234 (2961–4304) | 0.81 | 0.83 |
| sieve (small) | 23 (20–27) | 23 (19–26) | 23 (21–27) | 28 (25–38) | 0.99 | 1.21 |
| mandelbrot (small) | 357 (321–421) | 348 (323–368) | 357 (324–366) | 352 (345–363) | 1.00 | 0.98 |
| nbody (small) | 170 (152–206) | 171 (149–221) | 175 (153–222) | 172 (157–250) | 1.03 | 1.01 |
| heapsort (small) | 65 (51–106) | 70 (52–100) | 89 (65–156) | 95 (72–134) | 1.37 | 1.46 |

Geometric mean of rust ÷ blood: 1.03, and 1.07 with overflow checks in Rust. Above 1 Blood is faster.

## Peak memory, MB

| Program | blood | blood thin | rust | rust checked |
| --- | --- | --- | --- | --- |
| nbody | 1.4 | 1.4 | 1.5 | 1.4 |
| spectral-norm | 1.6 | 1.5 | 1.6 | 1.6 |
| fannkuch-redux | 1.5 | 1.5 | 1.5 | 1.4 |
| mandelbrot | 9.0 | 9.0 | 9.1 | 9.1 |
| binary-trees | 33.6 | 33.6 | 33.6 | 33.6 |
| sieve (small) | 11.0 | 10.9 | 11.0 | 11.0 |
| mandelbrot (small) | 1.4 | 1.4 | 1.5 | 1.5 |
| nbody (small) | 1.4 | 1.4 | 1.5 | 1.4 |
| heapsort (small) | 5.2 | 5.2 | 5.3 | 5.3 |
