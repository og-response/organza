---
name: organza-site
description: The design rules of the Organza website and the program that checks every page of it. Use before changing anything in site/ (pages, styles, pictures, toys, the cloth), before adding a component page or a news post with its own drawing, and to review how the site looks at every width and in both tones.
---

# The Organza site

The site has one idea: **the page is made of the cloth the project is named after.** Organza is a sheer cloth. When its warp is blue and its weft is gold it is called *shot*, and its colour changes as it turns. Everything that is drawn on the site is thread of these two colours doing a job.

The bar is a visitor who sends the link to a friend. Clean and correct is where the work starts, not where it ends.

## Five rules

1. **A claim is a thing to touch.** Each part of the first page says one thing and has one toy that proves it: a cell to press, a list to pull, a race to run again. Say what to do in one short sentence beside it. If a part has only words and an empty half, it is not finished.
2. **Organza drew it.** Whatever looks like an app or a widget is real pixels from Organza, rendered with `Headless` from an example in `crates/organza-macos/examples`. The page may choose which real frame to show, never imitate one in HTML. Something that only explains is drawn in thread, and does not pretend to be a widget.
3. **Thread is the only ornament.** A running stitch in gold marks where you are and what is in focus. A woven bar shows an amount. A hung cloth opens a page. No gradients as decoration, no glow, no soft grey shadows, no rows of equal cards, no labels in capitals above headings, no arrows after links.
4. **Words and cloth never share a place.** Text stands in its own row or column of the grid, so it cannot run into a picture at any width. Never put text over a picture with absolute positions.
5. **Rest is free.** Organza draws no frame when nothing changes, and neither does this site. A toy stops its frame loop when it is at rest or out of view. Nothing moves by itself for longer than two seconds.

## Colour

Use the variables of `site/style.css`, never a hex value in a script: read them with `getComputedStyle` and listen for the `tone` event on `document`.

| | Light | Dark | Job |
| --- | --- | --- | --- |
| `--page` | `#ffffff` | `#0c1338` | the ground |
| `--sheet` | `#eef2fc` | `#151e4d` | what a picture or code lies on, and the ground of the widget pictures |
| `--ink` | `#16235f` | `#eaefff` | text |
| `--soft` | `#4f5b9b` | `#a9b4e4` | second text |
| `--act` | `#2743d6` | `#a3b2ff` | links, buttons, the warp |
| `--warp` | `#2743d6` | `#6f86ff` | blue thread in drawings |
| `--gold` | `#f5ae0a` | `#ffc23d` | the weft, where you are, focus. Never text on the light page |
| `--line` | `#d3daf2` | `#2b3672` | hairlines |

### Cloth in bolts

A page is made of **swathes**: pieces of dyed cloth from edge to edge, one over the other. `.swathe` alone is the page, `.sheet` the pale one, and `.dye dye-gold`, `dye-cobalt`, `dye-navy` and `dye-first` (gold by day, night blue with gold letters by night) are the strong ones. A dye sets `--page`, `--ink`, `--act` and the rest again for what lies on it, so everything inside keeps using the same variables. Hence:

- A script reads its colours from **its own root element**, not from `documentElement`. The same toy may lie on white and on navy.
- What must look the same on every cloth, such as the frame of a window, uses `--paper` and `--hair`, which no dye changes.
- A swathe ends in a pinked edge, the zigzag that keeps cloth from fraying, with a line of stitches above it. Both come with the class. The teeth hang over the next swathe, so leave them room.
- Two swathes of the same dye in a row are sewn together: `sewn-on` on the second one.
- Two strong dyes next to each other are fine, three are not: put a pale one between. Every page opens with one dye, given as `dye` to `put()` in `site/build.mjs`, and its header has the same.

## Type

Geologica for everything but code. Headings are light (200–300) and very large (up to 4.75rem on the first page) with the sharp axis on (`"SHRP" 100`), like something cut with scissors. Text is 350 with the axis off. Martian Mono, narrow, for code and for numbers that change under your hand. Sentence case everywhere. Lines of text are at most 42rem wide.

## Layout

A grid of 12 columns inside `--edge`. On the first page a part is a *bolt*: its heading and its words on one side, its toy on the other or across the full width. Neighbouring parts do not repeat the same arrangement. Lists of pictures are a *quilt*: patches of different sizes in columns of different widths, sewn with stitches, not a grid of cards. Class names of the page and of a toy must differ: a part is `.of-NAME`, a toy has its own prefix. Corners are 0.75rem on things that hold a picture and 0.5rem on things you press. Nothing else is round.

## Motion

Follow the `ui-motion` skill. `site/motion.js` is its helper (`Motion.createSpring`): use it for whatever a hand moves. Every toy works by keyboard with real `button` and `input` elements, by touch without stopping the page from scrolling, and stands still but still works with `prefers-reduced-motion`.

Besides the toys, only thread moves by itself, once, when a visitor comes to it: the seam of a swathe is sewn from edge to edge, the name in the footer is stitched round, and the cloth of a news post is woven. `site/site.js` puts `came` on such a thing, and the end of `site/style.css` says how it moves. Nothing fades or slides in.

## Words

Plain, short, for a Rust developer who has five minutes. State numbers with their conditions, and state what is worse as openly as what is better. Every number on the site is in `BENCHMARKS.md`, `ROADMAP.md`, `CHANGELOG.md`, `docs/GUIDE.md` or one of the two comparisons.

Each page is also read by programs. `twin()` in `site/build.mjs` writes it as Markdown next to the HTML, so a page that says something only in a picture or in a toy says it in words too.

## How a toy is built

- One script per toy in `site/`, without packages and without imports, that finds its own elements by a `data-` attribute. The page already holds a picture or a table that says the same without the script.
- It draws nothing before it is near the view (`IntersectionObserver`), handles a change of size, and handles both tones.
- Pictures are PNG at two pixels per point, light and dark, on the `--sheet` colour, and only the tone in use is loaded. Frames that differ in a few places are kept as those places only, in WebP without a loss: `site/webp.mjs` makes them and compares every pixel.

## Check

```sh
node site/build.mjs
node .claude/skills/organza-site/scripts/check.mjs            # every page, 8 widths, both tones
node .claude/skills/organza-site/scripts/check.mjs index.html --shots DIR
```

It reports pages wider than the window, text that lies on a `data-apart` element or on other text, text that is cut off, low contrast, small text, small things to tap, broken pictures and console errors. Fix the page, not the check. Then look at the pictures yourself, at 390, 1180 and 1440, light and dark, and answer honestly:

1. With the logo covered, could this be another project's site? Then it is not done.
2. Is there one thing on the screen that you want to touch?
3. Where is the emptiest third of the page, and is it empty on purpose?
4. What would you take away?
