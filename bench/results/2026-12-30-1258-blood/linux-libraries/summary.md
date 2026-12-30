# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, built for x86-64-v3
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 221 (218–227) | 212 (209–216) | 341 (339–344) | 1.54 | yes |
| seven names | 267 (266–269) | 326 (324–339) | 319 (318–320) | 1.19 | yes |
| a word in any case | 103 (102–106) | 102 (102–104) | 211 (210–212) | 2.05 | yes |
| words that end in -ing | 146 (145–152) | 142 (141–144) | 1944 (1936–2001) | 13.32 | yes |
| mail addresses in code | 30 (30–31) | 30 (30–30) | 31 (31–32) | 1.02 | yes |
| dates in code | 78 (69–80) | 78 (69–79) | 482 (477–484) | 6.16 | yes |
| two words close together | 80 (76–83) | 86 (84–87) | 173 (172–174) | 2.17 | yes |
| short quoted texts in code | 233 (232–234) | 205 (205–207) | 330 (329–331) | 1.42 | yes |

Geometric mean of the fastest crate ÷ blood: 2.36. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 15 (15–15) | 15 (14–15) | 66 (65–67) | 57 (57–58) | 88 (87–89) | 3.82 | yes |
| ten lock files, 5 times | 26 (25–26) | 25 (25–25) | 115 (114–116) | 80 (80–82) | 152 (151–153) | 3.13 | yes |
| manifests, 20 times | 14 (14–14) | 14 (13–14) | 57 (56–57) | 42 (42–43) | 76 (76–77) | 3.01 | yes |
| a file of 3 MB with every kind of value | 24 (23–29) | 25 (22–28) | 113 (111–116) | 93 (92–96) | 189 (186–194) | 3.95 | yes |

Geometric mean of the fastest crate ÷ blood: 3.45. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | organza-markdown | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 83 (82–85) | 83 (82–85) | 145 (134–146) | 320 (311–325) | 144 (140–146) | 1.75 | no |
| the text of the specification | 81 (80–82) | 80 (77–81) | 120 (119–123) | 275 (267–279) | 120 (117–123) | 1.47 | no |

Geometric mean of the fastest crate ÷ blood: 1.60. Above 1 Blood is faster.
