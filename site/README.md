# The Organza site

`node site/build.mjs` writes the site to `site/dist`. It needs Node and no packages. Open `site/dist/index.html` to look at it.

- **News:** add `site/news/YYYY-MM-DD-name.md`. The first page shows the four newest, and the feed has them all. Each post gets a cloth of its own, woven from its name by `site/weave.mjs`.
- **The first page** is `site/home.md`: a heading, a few words, and `{{name}}` for the thing to touch. `site/build.mjs` has what each name stands for.
- **The cloth** of the first page and of the 404 page is `site/cloth.js`: one WebGL 2 canvas over whatever `[data-cloth]` holds. It draws no frame while it hangs still.
- **What reacts** is real frames of Organza, drawn ahead of time; the scripts only choose which one to show. `site/loom.js` opens another weave in the app on the first page (`site/loom`), `site/live.js` runs the widgets (`site/live`), `site/cells.js` changes one cell of a table (`site/cells`), and `site/race.js` draws the race from the numbers of the benchmarks. `site/build.mjs` adds a script only to the pages that need it.
- **Components:** add `site/components/NAME.md`, and in `crates/organza-macos/examples/site.rs` a sample between `// sample: NAME` and `// end`. The code on the page is that sample. Then give it a place in `QUILTS` in `site/build.mjs`.
- **Pictures:** `sh site/pictures.sh` draws all of them again, on a Mac with Chrome: `site/img`, `site/loom`, `site/live` and `site/cells`.
- **Guide, changelog, roadmap and comparisons** are read from the Markdown files of the repository. The numbers of the race with Blood come from the tables of `docs/COMPARISON-BLOOD.md`.
- **Results** is `site/results.md`. `site/results.mjs` reads its numbers from the tables of `BENCHMARKS.md` and `docs/COMPARISON-BLOOD.md`, and what is behind comes from `ROADMAP.md`: change them there. The test counts are in `site/results/tests.md`, and the pictures beside it come from the runs of `web.yml` and `phone.yml`. Each part has a script: `stitches.js`, `scenes.js`, `crossings.js` and `screens.js`, with `choice.js` for their rows of choices.
- **For AI agents:** `site/agents.md` is the page, `site/agents/prompt.md` the prompt that visitors copy, `site/agents/made-*.png` the app that an agent made from it, and `site/agents/tests.md` what our tests of the skill gave. The build copies `skills/organza` to `skill/`, writes each page a second time as Markdown at `PAGE.html.md`, and all of it to `llms.txt` and `llms-full.txt`.

The build stops at a link, a heading or a picture that does not exist. `node .claude/skills/organza-site/scripts/check.mjs` then opens every page in Chrome at eight widths in both tones and lists what looks wrong. The design rules are in `.claude/skills/organza-site/SKILL.md`.
