# Blood and Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1

## Building a program of one file: ms, the median of 5

| Program | Step | Blood, from nothing | Rust, from nothing | Blood, a comment added | Rust, a comment added | Blood, a number or text changed | Rust, a number or text changed | Blood, file, MB | Rust, file, MB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| hello | check | 117 | 244 | 15 | 85 | 22 | 76 | - | - |
| hello | dev | 884 | 323 | 52 | 139 | 271 | 154 | 5.97 | 0.48 |
| hello | release | 915 | 377 | 50 | 169 | 243 | 177 | 0.15 | 0.44 |
| sieve | check | 121 | 234 | 15 | 72 | 26 | 71 | - | - |
| sieve | dev | 753 | 314 | 51 | 156 | 239 | 157 | 5.97 | 0.50 |
| sieve | release | 799 | 346 | 49 | 173 | 243 | 187 | 0.19 | 0.45 |
| mandelbrot | check | 122 | 254 | 15 | 72 | 28 | 73 | - | - |
| mandelbrot | dev | 759 | 312 | 53 | 143 | 261 | 140 | 5.97 | 0.49 |
| mandelbrot | release | 843 | 329 | 49 | 168 | 258 | 160 | 0.17 | 0.44 |
| nbody | check | 158 | 277 | 18 | 76 | 32 | 78 | - | - |
| nbody | dev | 908 | 369 | 58 | 163 | 272 | 159 | 5.98 | 0.49 |
| nbody | release | 928 | 417 | 55 | 213 | 306 | 224 | 0.19 | 0.45 |
| heapsort | check | 135 | 237 | 16 | 65 | 28 | 77 | - | - |
| heapsort | dev | 821 | 361 | 56 | 180 | 289 | 155 | 5.97 | 0.50 |
| heapsort | release | 917 | 395 | 50 | 191 | 221 | 190 | 0.19 | 0.44 |
