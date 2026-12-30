# Blood and Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1

## Building a program of one file: ms, the median of 5

| Program | Step | Blood, from nothing | Rust, from nothing | Blood, a comment added | Rust, a comment added | Blood, a number or text changed | Rust, a number or text changed | Blood, file, MB | Rust, file, MB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| hello | check | 197 | 425 | 19 | 104 | 38 | 90 | - | - |
| hello | dev | 1445 | 491 | 79 | 221 | 387 | 194 | 5.97 | 0.48 |
| hello | release | 1650 | 514 | 95 | 240 | 368 | 250 | 0.15 | 0.44 |
| sieve | check | 136 | 261 | 16 | 75 | 28 | 74 | - | - |
| sieve | dev | 740 | 356 | 57 | 148 | 227 | 162 | 5.97 | 0.50 |
| sieve | release | 933 | 367 | 58 | 189 | 269 | 180 | 0.19 | 0.45 |
| mandelbrot | check | 185 | 372 | 18 | 86 | 36 | 74 | - | - |
| mandelbrot | dev | 885 | 386 | 63 | 217 | 300 | 148 | 5.97 | 0.49 |
| mandelbrot | release | 964 | 473 | 64 | 213 | 317 | 253 | 0.17 | 0.44 |
| nbody | check | 151 | 321 | 16 | 88 | 32 | 82 | - | - |
| nbody | dev | 945 | 377 | 64 | 172 | 285 | 169 | 5.98 | 0.49 |
| nbody | release | 1033 | 437 | 53 | 224 | 301 | 220 | 0.19 | 0.45 |
| heapsort | check | 149 | 285 | 17 | 79 | 29 | 78 | - | - |
| heapsort | dev | 912 | 385 | 56 | 166 | 262 | 170 | 5.97 | 0.50 |
| heapsort | release | 885 | 392 | 51 | 213 | 261 | 201 | 0.19 | 0.44 |
