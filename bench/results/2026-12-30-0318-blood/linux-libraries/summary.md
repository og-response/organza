# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, built for x86-64-v3
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 218 (217–221) | 210 (208–212) | 338 (337–344) | 1.56 | yes |
| seven names | 265 (263–279) | 323 (322–344) | 317 (317–327) | 1.20 | yes |
| a word in any case | 102 (101–106) | 102 (101–102) | 210 (209–210) | 2.06 | yes |
| words that end in -ing | 145 (145–146) | 142 (141–146) | 1940 (1933–1995) | 13.36 | yes |
| mail addresses in code | 29 (29–29) | 29 (29–29) | 30 (30–30) | 1.03 | yes |
| dates in code | 77 (69–78) | 78 (76–78) | 479 (478–481) | 6.24 | yes |
| two words close together | 80 (77–84) | 85 (84–87) | 172 (171–174) | 2.15 | yes |
| short quoted texts in code | 231 (231–233) | 204 (203–205) | 327 (326–329) | 1.42 | yes |

Geometric mean of the fastest crate ÷ blood: 2.37. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 15 (15–15) | 15 (14–15) | 65 (65–66) | 57 (57–58) | 88 (88–90) | 3.82 | yes |
| ten lock files, 5 times | 26 (26–27) | 25 (25–26) | 115 (114–118) | 81 (80–81) | 154 (153–156) | 3.13 | yes |
| manifests, 20 times | 14 (14–14) | 14 (13–14) | 56 (56–57) | 42 (41–42) | 76 (76–77) | 3.02 | yes |
| a file of 3 MB with every kind of value | 22 (22–23) | 23 (21–25) | 109 (107–110) | 90 (88–92) | 186 (181–188) | 4.06 | yes |

Geometric mean of the fastest crate ÷ blood: 3.48. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 82 (80–83) | 82 (74–84) | 143 (141–145) | 310 (307–322) | 1.74 | no |
| the text of the specification | 79 (78–82) | 79 (78–80) | 118 (117–120) | 270 (264–273) | 1.49 | no |

Geometric mean of the fastest crate ÷ blood: 1.61. Above 1 Blood is faster.
