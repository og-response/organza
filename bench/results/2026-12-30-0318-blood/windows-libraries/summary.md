# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, built for x86-64-v3
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 172 (166–179) | 171 (166–180) | 286 (281–300) | 1.67 | yes |
| seven names | 278 (277–287) | 276 (273–294) | 324 (323–327) | 1.16 | yes |
| a word in any case | 127 (125–371) | 115 (114–118) | 228 (227–237) | 1.80 | yes |
| words that end in -ing | 184 (182–193) | 182 (181–194) | 1845 (1812–1982) | 10.05 | yes |
| mail addresses in code | 17 (17–20) | 18 (17–18) | 18 (18–19) | 1.04 | yes |
| dates in code | 39 (38–39) | 39 (38–40) | 493 (491–500) | 12.80 | yes |
| two words close together | 71 (69–81) | 83 (81–87) | 189 (186–211) | 2.67 | yes |
| short quoted texts in code | 197 (197–201) | 196 (194–201) | 350 (348–382) | 1.77 | yes |

Geometric mean of the fastest crate ÷ blood: 2.62. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 30 (29–46) | 30 (29–38) | 105 (104–117) | 76 (75–80) | 158 (155–169) | 2.56 | yes |
| ten lock files, 5 times | 48 (47–53) | 48 (47–49) | 182 (180–209) | 134 (132–141) | 277 (275–281) | 2.79 | yes |
| manifests, 20 times | 26 (26–27) | 26 (26–27) | 117 (115–121) | 84 (83–86) | 144 (143–150) | 3.20 | yes |
| a file of 3 MB with every kind of value | 36 (36–38) | 36 (35–37) | 152 (149–165) | 117 (116–121) | 238 (234–244) | 3.24 | yes |

Geometric mean of the fastest crate ÷ blood: 2.93. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 72 (71–74) | 72 (71–72) | 142 (141–149) | 367 (365–384) | 1.98 | no |
| the text of the specification | 65 (64–68) | 66 (65–67) | 111 (110–116) | 325 (323–329) | 1.71 | no |

Geometric mean of the fastest crate ÷ blood: 1.84. Above 1 Blood is faster.
