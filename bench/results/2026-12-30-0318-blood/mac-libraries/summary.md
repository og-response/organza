# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, built for apple-m1
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 347 (285–548) | 341 (288–492) | 462 (416–714) | 1.33 | yes |
| seven names | 377 (337–489) | 417 (365–486) | 601 (518–685) | 1.59 | yes |
| a word in any case | 220 (204–291) | 231 (201–277) | 342 (302–498) | 1.56 | yes |
| words that end in -ing | 204 (191–288) | 198 (180–223) | 1942 (1793–2435) | 9.52 | yes |
| mail addresses in code | 17 (16–20) | 18 (17–20) | 19 (17–22) | 1.09 | yes |
| dates in code | 86 (75–112) | 83 (76–107) | 535 (504–681) | 6.20 | yes |
| two words close together | 101 (87–145) | 121 (105–139) | 220 (210–264) | 2.19 | yes |
| short quoted texts in code | 299 (248–382) | 286 (250–408) | 492 (419–571) | 1.65 | yes |

Geometric mean of the fastest crate ÷ blood: 2.29. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 21 (20–24) | 20 (19–27) | 59 (54–63) | 43 (37–51) | 84 (80–123) | 2.10 | yes |
| ten lock files, 5 times | 38 (33–67) | 35 (30–39) | 104 (89–127) | 79 (67–111) | 153 (129–167) | 2.10 | yes |
| manifests, 20 times | 21 (17–26) | 19 (16–24) | 59 (54–73) | 41 (36–57) | 73 (66–87) | 1.97 | yes |
| a file of 3 MB with every kind of value | 24 (21–34) | 23 (21–37) | 88 (81–98) | 69 (62–74) | 125 (117–129) | 2.91 | yes |

Geometric mean of the fastest crate ÷ blood: 2.24. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 66 (54–75) | 69 (56–84) | 115 (99–167) | 242 (189–327) | 1.74 | no |
| the text of the specification | 65 (52–104) | 60 (57–118) | 94 (84–158) | 208 (200–267) | 1.44 | no |

Geometric mean of the fastest crate ÷ blood: 1.59. Above 1 Blood is faster.
