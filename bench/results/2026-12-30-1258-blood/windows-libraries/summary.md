# Libraries of Blood and crates of Rust: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, built for x86-64-v3
- wall time in ms, the median of 10 runs, with the shortest and the longest

## regex

| Work | blood | blood thin | rust: regex | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- |
| a word | 211 (210–216) | 209 (205–215) | 343 (338–365) | 1.63 | yes |
| seven names | 354 (352–365) | 357 (348–365) | 395 (394–406) | 1.12 | yes |
| a word in any case | 150 (148–157) | 146 (146–153) | 282 (280–297) | 1.88 | yes |
| words that end in -ing | 233 (232–246) | 231 (230–237) | 2203 (2178–2345) | 9.45 | yes |
| mail addresses in code | 20 (20–21) | 21 (20–25) | 23 (22–26) | 1.11 | yes |
| dates in code | 51 (50–58) | 50 (49–56) | 567 (565–574) | 11.20 | yes |
| two words close together | 101 (99–102) | 116 (114–125) | 253 (251–262) | 2.52 | yes |
| short quoted texts in code | 239 (237–242) | 240 (238–242) | 410 (406–413) | 1.71 | yes |

Geometric mean of the fastest crate ÷ blood: 2.54. Above 1 Blood is faster.

## toml

| Work | blood | blood thin | rust: toml | rust: toml, borrowed | rust: toml_edit | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a lock file, 10 times | 36 (35–43) | 36 (35–45) | 127 (121–163) | 89 (86–99) | 185 (179–217) | 2.47 | yes |
| ten lock files, 5 times | 57 (56–64) | 57 (57–58) | 216 (212–230) | 155 (153–164) | 325 (317–335) | 2.71 | yes |
| manifests, 20 times | 32 (32–43) | 33 (32–41) | 136 (133–147) | 97 (94–109) | 177 (171–183) | 3.01 | yes |
| a file of 3 MB with every kind of value | 41 (39–43) | 42 (40–57) | 171 (166–184) | 130 (125–133) | 258 (253–273) | 3.15 | yes |

Geometric mean of the fastest crate ÷ blood: 2.82. Above 1 Blood is faster.

## markdown

| Work | blood | blood thin | rust: pulldown-cmark | rust: comrak | organza-markdown | the fastest crate ÷ blood | same answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| fifteen real documents | 87 (87–98) | 87 (86–93) | 174 (172–182) | 396 (391–404) | 188 (186–204) | 2.00 | no |
| the text of the specification | 83 (83–86) | 84 (82–87) | 139 (138–149) | 365 (358–380) | 144 (141–151) | 1.67 | no |

Geometric mean of the fastest crate ÷ blood: 1.83. Above 1 Blood is faster.
