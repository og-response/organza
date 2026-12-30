# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 358 (314–485) | 357 (292–779) | 519 (424–656) | 1.45 | yes |
| seven names | 322 (283–567) | 342 (325–472) | 473 (460–534) | 1.47 | yes |
| a word in any case | 329 (203–486) | 304 (204–381) | 449 (292–494) | 1.36 | yes |
| words that end in -ing | 230 (199–321) | 247 (196–326) | 1946 (1745–2428) | 8.47 | yes |
| mail addresses in code | 23 (20–33) | 23 (19–29) | 24 (20–28) | 1.05 | yes |
| dates in code | 103 (79–183) | 94 (77–119) | 683 (579–756) | 6.66 | yes |
| two words close together | 162 (114–210) | 190 (162–251) | 306 (270–407) | 1.88 | yes |
| short quoted texts in code | 341 (311–529) | 331 (284–412) | 526 (439–847) | 1.54 | yes |

Geometric mean of the fastest crate ÷ blood: 2.17. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 24 (22–33) | 30 (21–52) | 77 (56–106) | 47 (42–76) | 99 (88–144) | 1.94 | yes |
| ten lock files, 5 times | 41 (33–51) | 41 (31–53) | 120 (103–157) | 94 (74–136) | 176 (143–237) | 2.31 | yes |
| manifests, 20 times | 26 (21–66) | 24 (21–31) | 70 (56–124) | 47 (37–80) | 90 (66–125) | 1.80 | yes |
| a file of 3 MB with every kind of value | 29 (25–48) | 26 (22–32) | 103 (89–143) | 80 (69–181) | 146 (122–184) | 2.80 | yes |

Geometric mean of the fastest crate ÷ blood: 2.18. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | organza-markdown | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 83 (67–98) | 82 (60–104) | 153 (135–176) | 323 (244–471) | 162 (119–229) | 1.85 | no |
| the text of the specification | 77 (63–106) | 80 (65–103) | 118 (99–156) | 289 (214–405) | 126 (110–193) | 1.53 | no |

Geometric mean of the fastest crate ÷ blood: 1.68. Above 1 Blood is faster.
