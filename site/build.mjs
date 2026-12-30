// Builds the website into site/dist with Node alone: `node site/build.mjs`.
// The guide, the changelog, the roadmap and the comparison are read from the
// repository, and the code beside each picture from the example that drew it,
// so the site cannot say something else than the project does. The build stops
// at a link or a picture that leads nowhere.
import { cpSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";
import { escape, highlight, markdown, slug } from "./markdown.mjs";
import { NAMES, SCENES, asTables, results } from "./results.mjs";
import { weave } from "./weave.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..");
// The site is written beside the old one and takes its place at the end, so that
// a page that is open never finds half of it.
const dist = join(here, "dist");
const out = join(here, `dist-${process.pid}`);
process.on("exit", () => rmSync(out, { recursive: true, force: true }));
const GITHUB = "https://github.com/og-response/organza";
const ADDRESS = "https://og-response.github.io/organza/";
const read = (path) => readFileSync(join(repo, path), "utf8");

/** The skill for AI agents. The site has its files under skill/. */
const SKILL = "skills/organza/";

/** The code between `// sample: NAME` and `// end` of the example that draws the pictures. */
const samples = new Map(
  [...read("crates/organza-macos/examples/site.rs").matchAll(/^ {4}\/\/ sample: (\S+)\n([\s\S]*?)^ {4}\/\/ end$/gm)].map(
    ([, name, code]) => [name, code.replace(/^ {4}/gm, "").trimEnd()],
  ),
);

/** `key: value` lines between two `---`, then the text. */
function page(path) {
  const [, head, body] = read(path).match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  const fields = head.split("\n").map((line) => line.match(/^(\w+):\s*(.*)$/).slice(1));
  return { ...Object.fromEntries(fields), body };
}

const pages = new Map();
/** What each page says, as Markdown for a program that reads it. It has the page's address with `.md` after it. */
const twins = new Map();
const base = (path) => "../".repeat(path.split("/").length - 1);

// ---- What each page has around it

const NAV = [
  ["components/index.html", "Components"],
  ["guide/index.html", "Guide"],
  ["news/index.html", "News"],
  ["results.html", "Results"],
  ["compare.html", "Compare"],
  ["agents.html", "AI agents"],
];

const MARK = `<svg class="mark" viewBox="0 0 32 32" aria-hidden="true"><path class="mark-warp" d="M4 4h15l5 20H9z"/><path class="mark-weft" d="M13 8h15l-5 20H8z"/></svg>`;

/** The scripts and styles of the toys that a page has. Each is known by the attribute it looks for. */
const TOYS = [
  ["data-loom", "loom.js"],
  ["data-cloth", "cloth.js"],
  ["data-live=", "live.js"],
  ['data-toy="cells"', "cells.js", "cells.css"],
  ['data-toy="race"', "race.js", "race.css"],
  ['data-toy="stitches"', "choice.js", "stitches.js", "race.css", "results.css"],
  ['data-toy="scenes"', "choice.js", "scenes.js", "results.css"],
  ['data-toy="crossings"', "crossings.js", "results.css"],
  ['data-toy="screens"', "choice.js", "screens.js", "results.css"],
];

/** The text of a page for an agent. Its links lead to the texts of the other pages. */
function twin(path, title, text, link = (to) => to) {
  const root = base(path);
  let isCode = false;
  const lines = text.trim().split("\n").map((line) => {
    if (/^\s*```/.test(line)) isCode = !isCode;
    if (isCode) return line;
    return line.replace(/\]\(([^)\s]+)\)/g, (_, to) => {
      const next = link(to);
      if (/^[a-z]+:/.test(next) || next.startsWith("#")) return `](${next})`;
      const [file, hash] = next.split("#");
      const whole = posix.normalize(posix.join(posix.dirname(path), file));
      return `](${ADDRESS}${whole}${whole.endsWith(".html") ? ".md" : ""}${hash ? `#${hash}` : ""})`;
    });
  });
  twins.set(`${path}.md`, `# ${title}\n\n${lines.join("\n")}\n`);
  const name = posix.basename(path);
  return `<p class="twin"><button type="button" data-twin="${name}.md">Copy page for an AI agent</button><a href="${name}.md">Read as Markdown</a></p>`;
}

/** `dye` colours the head of the page and the bar above it. */
function put(path, { title, about, main, body = "", at = "", dye = "" }) {
  const toys = TOYS.filter(([mark, script]) => main.includes(mark) && existsSync(join(here, script)));
  const files = [...new Set(toys.flatMap(([, ...names]) => names))].filter((name) => existsSync(join(here, name)));
  const root = base(path);
  const nav = NAV.map(([to, name]) => {
    const here = at === to ? ' aria-current="page"' : "";
    return `<a href="${root}${to}"${here}>${name}</a>`;
  }).join("");
  pages.set(
    path,
    `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(about)}">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(about)}">
<meta property="og:image" content="${ADDRESS}img/cloth-light.jpg">
<link rel="icon" href="${root}icon.svg" type="image/svg+xml">
<link rel="alternate" type="application/atom+xml" title="Organza news" href="${root}news/feed.xml">${twins.has(`${path}.md`) ? `
<link rel="alternate" type="text/markdown" title="This page as Markdown" href="${posix.basename(path)}.md">` : ""}
<link rel="describedby" type="text/plain" title="For AI agents" href="${root}llms.txt">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Geologica:wght,SHRP@200..700,0..100&family=Martian+Mono:wdth,wght@75..100,300..600&display=swap">
<link rel="stylesheet" href="${root}style.css">${files.filter((f) => f.endsWith(".css")).map((f) => `<link rel="stylesheet" href="${root}${f}">`).join("")}
<script>try{const t=localStorage.getItem("organza-tone");if(t)document.documentElement.dataset.tone=t}catch{}</script>
</head>
<body class="${body}">
<a class="skip" href="#main">Skip to the text</a>
<header class="top${dye ? ` dye dye-${dye}` : ""}">
<a class="brand" href="${root}index.html">${MARK}<span>Organza</span></a>
<nav aria-label="Site">${nav}<a class="out" href="${GITHUB}">GitHub</a></nav>
<button class="tone" type="button" aria-label="Switch between light and dark"><svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="7.25"/><path d="M10 2.75a7.25 7.25 0 0 1 0 14.5z"/></svg></button>
</header>
<main id="main">
${main}
</main>
<footer class="foot dye dye-navy"><svg class="sewn" viewBox="0 0 1000 262" aria-hidden="true"><text x="500" y="204" text-anchor="middle" textLength="968">Organza</text><text class="sewing" x="500" y="204" text-anchor="middle" textLength="968">Organza</text></svg>
<p>Organza is free under the Apache License 2.0. Every app and widget on this site was drawn by it.</p>
<nav aria-label="More"><a href="${GITHUB}">GitHub</a><a href="${root}roadmap.html">Roadmap</a><a href="${root}changelog.html">Changelog</a><a href="${root}results.html">Results</a><a href="${root}news/feed.xml">News feed</a><a href="${root}llms.txt">llms.txt</a><a href="${GITHUB}/issues">Report a problem</a></nav>
</footer>
<script src="${root}motion.js"></script><script src="${root}site.js"></script>${files.filter((f) => f.endsWith(".js")).map((f) => `<script src="${root}${f}"></script>`).join("")}
</body>
</html>
`,
  );
}

/** The picture in both tones, as large as it is in a window: it has two pixels for each point. */
const picture = (root, name, alt) =>
  ["light", "dark"]
    .map((tone) => {
      const head = readFileSync(join(here, `img/${name}-${tone}.png`)).subarray(16, 24);
      const size = `width="${head.readUInt32BE(0) / 2}" height="${head.readUInt32BE(4) / 2}"`;
      return `<img class="on-${tone}" src="${root}img/${name}-${tone}.png" ${size} alt="${escape(alt)}" loading="lazy">`;
    })
    .join("");

function code(text, lang = "rust") {
  return `<div class="code"><button class="copy" type="button">Copy</button><pre tabindex="0"><code>${highlight(text, lang)}</code></pre></div>`;
}

function sample(name) {
  if (!samples.has(name)) throw new Error(`site.rs has no sample "${name}"`);
  return code(samples.get(name));
}

const day = (date) =>
  new Date(`${date}T12:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

/** A list of links in groups, with a field that narrows it. */
function side(root, label, groups, now) {
  const lists = groups
    .map(([name, links]) => {
      const items = links.map(([to, text]) => `<li><a href="${root}${to}"${to === now ? ' aria-current="page"' : ""}>${escape(text)}</a></li>`);
      return `<section><h2>${escape(name)}</h2><ul>${items.join("")}</ul></section>`;
    })
    .join("");
  return `<aside class="side"><details open><summary>${label}</summary><input type="search" placeholder="Find in ${label.toLowerCase()}" aria-label="Find in ${label.toLowerCase()}">${lists}<p class="none" hidden>Nothing has that name.</p></details></aside>`;
}

/** Marks each "yes", "partly" and "no" of a comparison, and lays all of them out as threads above the tables. `sides` names its columns. */
function tally(html, sides) {
  if (!html.includes("<td>yes")) return html;
  const rows = [];
  const marked = html.replace(/<table>[\s\S]*?<\/table>/g, (table) => {
    const body = table.replace(/<tr>(<td>[\s\S]*?)<\/tr>/g, (row, cells) => {
      const [name, ...said] = cells.split(/(?=<td>)/);
      const has = said.map((c) => c.match(/^<td>(yes|partly|experimental|not found|no|macOS, Windows and Linux|macOS)\b/)?.[1]).map((w) => ({ experimental: "partly", macOS: "partly", "macOS, Windows and Linux": "yes" })[w] ?? w);
      if (!has.every(Boolean)) return row;
      const plain = name.replace(/<[^>]+>/g, "").trim();
      const id = `has-${slug(plain)}`;
      rows.push({ id, plain, has, first: false });
      return `<tr id="${id}">${name}${said.map((c, i) => c.replace("<td>", `<td class="has"><i class="${kind(has[i])}" aria-hidden="true"></i>`)).join("")}</tr>`;
    });
    rows.push(null);
    return body.replace("<table>", '<table class="versus">');
  });
  const all = rows.filter(Boolean);
  const line = (name, i) => {
    const full = all.filter((r) => r.has[i] === "yes").length, half = all.filter((r) => r.has[i] === "partly").length;
    const threads = rows.map((r) => (r ? `<a href="#${r.id}" title="${escape(`${r.plain}: ${r.has[i]}`)}" tabindex="-1"><i class="${kind(r.has[i])}"></i></a>` : '<span class="gap"></span>')).join("");
    return `<div><strong>${name}<span>${full} yes, ${half} partly</span></strong><div class="threads" aria-hidden="true">${threads}</div></div>`;
  };
  const order = sides.map((name, i) => [name, i]).sort(([a], [b]) => (b === "Organza") - (a === "Organza"));
  return { marked, picture: `<div class="tally">${order.map(([name, i]) => line(name, i)).join("")}<p class="legend">Each thread is one of ${all.length} features below. Whole: yes. Half: partly. Empty: no, or not found.</p></div>` };
}
function kind(word) {
  return word.startsWith("no") ? "none-of-it" : word;
}

/** To the page before and the page after. */
function turns(root, before, after, label) {
  const turn = (to, word, name) => (to ? `<a class="${name}" href="${root}${to.path}"><span>${word}</span>${escape(to.title)}</a>` : "<span></span>");
  return `<nav class="turn" aria-label="${label}">${turn(before, "Before this", "before")}${turn(after, "Next", "after")}</nav>`;
}

/** The headings of a long page, to stand beside it. */
function within(body) {
  const heads = [...body.replace(/^```[\s\S]*?^```/gm, "").matchAll(/^### (.*)$/gm)].map(([, title]) => title.replaceAll("`", ""));
  if (heads.length < 2) return "";
  return `<nav class="within" aria-label="On this page"><p>On this page</p><ul>${heads.map((h) => `<li><a href="#${slug(h)}">${escape(h)}</a></li>`).join("")}</ul></nav>`;
}

// ---- The guide, one page for each part

const GUIDE = [
  ["Start", ["Your first app", "A page that follows from its state", "Layout", "Text", "Rich text", "Selecting text", "Markdown"]],
  ["Look", ["Widgets and themes", "State paints and transitions", "Motion", "Images and icons", "Canvas", "System glass"]],
  ["Input", ["Input and focus", "Keys", "Drag", "Menus", "Overlays and dialogs", "File dialogs", "Notifications", "Lists"]],
  ["The app", ["A window with its own title bar", "More windows than one", "A window in another program", "Updates from other threads", "Folders", "Timers and frames", "Accessibility", "Testing headless"]],
  ["Other screens", ["In a browser", "On iOS", "On Android", "Fingers"]],
  ["Cost", ["What costs what", "Memory at rest", "An allocator on Windows", "A smaller program file"]],
];

const [guideIntro, ...guideParts] = read("docs/GUIDE.md").split(/^## /m);
const parts = guideParts.map((part) => {
  const [title, ...rest] = part.split("\n");
  return { title, path: `guide/${slug(title)}.html`, body: rest.join("\n") };
});
const known = new Set(GUIDE.flatMap(([, titles]) => titles));
const rest = parts.filter((part) => !known.has(part.title));
if (rest.length) GUIDE.push(["More", rest.map((part) => part.title)]);
const part = (title) => {
  const found = parts.find((p) => p.title === title);
  if (!found) throw new Error(`docs/GUIDE.md has no part "${title}"`);
  return found;
};
const guideLinks = GUIDE.map(([name, titles]) => [name, titles.map((title) => [part(title).path, title])]);
const guideOrder = GUIDE.flatMap(([, titles]) => titles.map(part));

/** Where each heading of the guide went. */
const anchors = new Map();
for (const p of parts) {
  anchors.set(slug(p.title), p.path);
  for (const [, title] of p.body.replace(/^```[\s\S]*?^```/gm, "").matchAll(/^###+ (.*)$/gm)) anchors.set(slug(title), `${p.path}#${slug(title)}`);
}

/** Where a link in a file of the repository leads on the site. `dir` is the folder of the file. */
const links = (root, dir) => (to) => {
  if (/^[a-z]+:/.test(to)) return to;
  if (to.startsWith("#")) return dir === "docs" && anchors.has(to.slice(1)) ? root + anchors.get(to.slice(1)) : to;
  const [file, hash] = posix.normalize(posix.join(dir, to)).split("#");
  if (file === "docs/GUIDE.md") return root + (anchors.get(hash) ?? "guide/index.html");
  const own = { "CHANGELOG.md": "changelog.html", "ROADMAP.md": "roadmap.html", "docs/COMPARISON.md": "compare.html", "docs/COMPARISON-BLOOD.md": "compare-blood.html", "docs/COMPARISON-BAMBOUI.md": "compare-bamboui.html" };
  return own[file] ? root + own[file] : `${GITHUB}/blob/main/${file}${hash ? `#${hash}` : ""}`;
};

for (const [i, p] of guideOrder.entries()) {
  const root = base(p.path);
  put(p.path, {
    title: `${p.title} – Organza guide`,
    about: `${p.title}, in the guide to Organza, a native UI framework for Rust.`,
    at: "guide/index.html",
    body: "with-side",
    main: `${side(root, "Guide", guideLinks, p.path)}<article class="text"><h1>${escape(p.title)}</h1>${twin(p.path, p.title, p.body, links(root, "docs"))}${markdown(p.body, { link: links(root, "docs"), code })}
${turns(root, guideOrder[i - 1], guideOrder[i + 1], "Guide pages")}</article>${within(p.body)}`,
  });
}
/** What each part of the guide is good for, on its list. */
const FOR = {
  "Your first app": "From an empty project to a window with a counter.",
  "A page that follows from its state": "Describe the page for a state, and change only the state.",
  Layout: "Blocks, rows, columns and grids.",
  Text: "Size, weight, colour, wrapping, and an ellipsis where it ends.",
  "Rich text": "Several styles in one paragraph.",
  "Selecting text": "Let people mark text on the page and copy it.",
  Markdown: "Draw a document, or an answer that is still streaming in.",
  "Widgets and themes": "Buttons, fields and the rest, in light and dark.",
  "State paints and transitions": "How a node looks under the pointer, pressed and in focus.",
  Motion: "Curves and springs for what changes.",
  "Images and icons": "Load a picture, fit it to its box, use the built-in icons.",
  Canvas: "Lines, polygons and arcs that you draw yourself.",
  "System glass": "The system’s own material behind a panel or the window.",
  "Input and focus": "Clicks, double presses, tab order, and controls that are off.",
  Keys: "Shortcuts, chords and undo.",
  Drag: "Follow a press, or carry something and drop it.",
  Menus: "The menu bar of the app.",
  "Overlays and dialogs": "What lies above the page, and how it closes.",
  "File dialogs": "Ask for a file or a folder.",
  Notifications: "Tell the user something outside of the window.",
  Lists: "100,000 rows, of which only those in view exist.",
  "A window with its own title bar": "Size, title, zoom and the fonts you ship.",
  "More windows than one": "Open another window, and tell its page something.",
  "A window in another program": "Open Organza where another framework runs the app.",
  "Updates from other threads": "Bring the result of slow work back to the page.",
  Folders: "Read a folder, follow its changes, change it.",
  "Timers and frames": "Do something later, or at each refresh of the display.",
  Accessibility: "What a screen reader reads, and how to name things.",
  "Testing headless": "Press keys and save pictures with no window.",
  "In a browser": "The same program in a canvas, drawn by WebGPU.",
  "On iOS": "The same program on an iPhone or an iPad.",
  "On Android": "The same program on a phone or a tablet with Android.",
  Fingers: "What a touch does, and what a page should not rely on.",
  "What costs what": "Which change draws, which one lays out.",
  "Memory at rest": "How a window gives its memory back.",
  "An allocator on Windows": "Why to choose your own, and how.",
  "A smaller program file": "Settings for an app that ships.",
};
put("guide/index.html", {
  title: "Organza guide",
  about: "How to use Organza: a first app, then each feature with an example that compiles.",
  at: "guide/index.html",
  dye: "gold",
  main: `<div class="swathe dye dye-gold"><header class="head"><h1>Guide</h1><p class="lead">A first app, then each feature with a short example. Each example is a whole function or program that compiles against this repository.</p></header></div>
<div class="wide">${guideLinks.map(([name, list]) => `<section class="chapter"><h2>${name}</h2><ul>${list.map(([to, text]) => `<li><a href="../${to}">${escape(text)}</a>${FOR[text] ? `<p>${escape(FOR[text])}</p>` : ""}</li>`).join("")}</ul></section>`).join("")}
<section class="chapter crates"><h2>The crates</h2><div>${markdown(guideIntro.slice(guideIntro.indexOf("- `")), { link: links("../", "docs"), code })}</div></section></div>`,
});

// ---- Components

const components = readdirSync(join(here, "components"))
  .filter((file) => file.endsWith(".md"))
  .map((file) => ({ ...page(`site/components/${file}`), id: file.slice(0, -3), path: `components/${file.slice(0, -3)}.html` }))
  .sort((a, b) => a.order - b.order);
const kinds = [...new Set(components.map((c) => c.group))];
const componentLinks = kinds.map((kind) => [kind, components.filter((c) => c.group === kind).map((c) => [c.path, c.title])]);

const still = (root, c, tag = "span") => `<${tag} class="shot" data-live="${c.id}">${picture(root, c.id, c.alt)}</${tag}>`;

for (const c of components) {
  const more = c.guide ? `<p class="more"><a href="../${anchors.get(c.guide) ?? fail(`${c.id}: the guide has no "${c.guide}"`)}">More about this in the guide</a></p>` : "";
  const [notes, ...extra] = c.body.split(/^(?=## )/m);
  const said = `${c.about}\n\n\`\`\`rust\n${samples.get(c.id)}\n\`\`\`\n\n${c.body.replace(/^\{\{sample:(\S+)\}\}$/gm, (_, name) => `\`\`\`rust\n${samples.get(name)}\n\`\`\``)}${c.guide ? `\n\n[More about this in the guide](../${anchors.get(c.guide)})` : ""}`;
  const i = components.indexOf(c);
  put(c.path, {
    title: `${c.title} – Organza components`,
    about: c.about,
    at: "components/index.html",
    body: "with-side",
    main: `${side("../", "Components", componentLinks, c.path)}<article class="text part"><h1>${escape(c.title)}</h1><p class="lead">${escape(c.about)}</p>${twin(c.path, c.title, said)}
${still("../", c, "figure")}
<div class="use"><div class="how">${sample(c.id)}</div><div class="notes">${markdown(notes, { link: (to) => to, code })}${more}</div></div>
${markdown(extra.join(""), { link: (to) => to, code }).replace(/<p>\{\{sample:(\S+)\}\}<\/p>/g, (_, name) => sample(name))}
${turns("../", components[i - 1], components[i + 1], "Component pages")}</article>`,
  });
}
function fail(why) {
  throw new Error(why);
}

/** Pieces sewn together in three stacks of different widths, so that the seams do not meet. */
const quilt = (root, stacks) =>
  `<div class="quilt">${stacks
    .map((ids) => {
      const patches = ids.map((id) => {
        const c = components.find((c) => c.id === id) ?? fail(`there is no component "${id}"`);
        return `<div class="patch">${still(root, c)}<a href="${root}${c.path}">${escape(c.title)}</a></div>`;
      });
      return `<div class="stack">${patches.join("")}</div>`;
    })
    .join("")}</div>`;

const QUILTS = {
  Widgets: [
    ["button", "table", "switch", "date-picker", "avatar", "toast", "tabs", "card", "scroll-area", "progress", "split-pane", "key-cap", "empty-state", "code-editor"],
    ["dialog", "combobox", "slider", "badge", "tree", "text-field", "accordion", "meter", "rolling-number", "tooltip", "radio-group", "number-field", "divider", "select", "color-picker"],
    ["theme", "command-palette", "icon-button", "menu", "calendar", "segmented", "callout", "popover", "text-area", "drawer", "skeleton", "checkbox", "terminal"],
  ],
  Elements: [
    ["text", "icons", "virtual-list"],
    ["grid", "image", "virtual-grid"],
    ["markdown", "effects", "rich-text", "canvas"],
  ],
};
for (const c of components) if (!QUILTS[c.group]?.flat().includes(c.id)) fail(`${c.id} has no place in the quilt of ${c.group}`);

put("components/index.html", {
  title: "Organza components",
  about: "Every widget and element of Organza, with a picture that it drew and the code that made it.",
  at: "components/index.html",
  dye: "cobalt",
  main: `<div class="swathe dye dye-cobalt"><header class="head"><h1>Components</h1><p class="lead">Organza drew all of them, from the code on their pages. Widgets are methods of a <a href="theme.html">Theme</a> and return an element, so you can chain more on them.</p></header></div>
${kinds.map((kind, i) => `<section class="swathe sheet kind${i ? " sewn-on" : ""}"><h2>${kind}</h2>${quilt("../", QUILTS[kind])}</section>`).join("")}
<div class="wide"><section class="kind missing"><h2>Not in Organza yet</h2><p class="measure">Time fields, a colour picker, breadcrumbs, a sidebar, charts and menus inside menus. You can build them from the elements above. To say which one you need first, <a href="${GITHUB}/issues">open an issue</a>.</p></section></div>`,
});

// ---- News

const news = readdirSync(join(here, "news"))
  .filter((file) => file.endsWith(".md"))
  .sort()
  .reverse()
  .map((file) => ({ ...page(`site/news/${file}`), date: file.slice(0, 10), path: `news/${file.slice(0, -3)}.html` }));

/** Each post has a cloth of its own, woven from its name. */
const COLOURS = [
  { light: ["#2743d6", "#f5ae0a"], dark: ["#6f86ff", "#ffc23d"] },
  { light: ["#16235f", "#f5ae0a"], dark: ["#20307c", "#ffc23d"] },
  { light: ["#f5ae0a", "#fff1cc"], dark: ["#ffc23d", "#4a3d2b"] },
  { light: ["#16235f", "#2743d6"], dark: ["#20307c", "#8fa2ff"] },
  { light: ["#dfe6fb", "#f5ae0a"], dark: ["#263270", "#ffc23d"] },
];
const woven = new Map();
function cloth(root, n, i, shape) {
  const [across, down] = shape === "band" ? [232, 26] : [44, 34];
  const colours = COLOURS[(news.length - 1 - i) % COLOURS.length];
  return ["light", "dark"]
    .map((tone) => {
      const file = `woven/${n.path.slice(5, -5)}-${shape}-${tone}.png`;
      if (!woven.has(file)) woven.set(file, weave(n.path, { across, down, size: 10, warp: colours[tone][0], weft: colours[tone][1] }));
      return `<img class="on-${tone}" src="${root}${file}" width="${across * 5}" height="${down * 5}" alt="" loading="lazy">`;
    })
    .join("");
}
const teaser = (root, n) => `<li><a class="cut" href="${root}${n.path}" tabindex="-1" aria-hidden="true">${cloth(root, n, news.indexOf(n), "cut")}</a><div><time datetime="${n.date}">${day(n.date)}</time><h3><a href="${root}${n.path}">${escape(n.title)}</a></h3><p>${escape(n.about)}</p></div></li>`;

for (const [i, n] of news.entries()) {
  put(n.path, {
    title: `${n.title} – Organza news`,
    about: n.about,
    at: "news/index.html",
    main: `<div class="band">${cloth("../", n, i, "band")}</div><article class="text alone"><p class="when"><a href="index.html">News</a>, <time datetime="${n.date}">${day(n.date)}</time></p><h1>${escape(n.title)}</h1><p class="lead">${escape(n.about)}</p>${twin(n.path, n.title, `${n.date}. ${n.about}\n\n${n.body}`)}${markdown(n.body, { link: (to) => to, code })}
${turns("../", news[i + 1], news[i - 1], "News posts").replace("Before this", "Earlier").replace("<span>Next", "<span>Later")}</article>`,
  });
}
put("news/index.html", {
  title: "Organza news",
  about: "What changed in Organza, by the day the work landed.",
  at: "news/index.html",
  dye: "navy",
  main: `<div class="swathe dye dye-navy"><header class="head"><h1>News</h1><p class="lead">What changed, by the day the work landed. Every small change is in the <a href="../changelog.html">changelog</a>.</p></header></div><div class="wide"><ol class="posts">${news.map((n) => teaser("../", n)).join("")}</ol></div>`,
});
const feed = `<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>Organza news</title><id>${ADDRESS}</id><link href="${ADDRESS}news/"/><link rel="self" href="${ADDRESS}news/feed.xml"/><updated>${news[0].date}T12:00:00Z</updated><author><name>Organza</name></author>
${news.map((n) => `<entry><title>${escape(n.title)}</title><id>${ADDRESS}${n.path}</id><link href="${ADDRESS}${n.path}"/><updated>${n.date}T12:00:00Z</updated><summary>${escape(n.about)}</summary></entry>`).join("\n")}
</feed>
`;

// ---- Pages that are files of the repository

function file(path, source, title, about) {
  const text = read(source).replace(/^# .*\n/, "");
  const link = links("", posix.dirname(source));
  put(path, { title: `${title} – Organza`, about, body: "file", main: `<article class="text alone"><h1>${title}</h1>${twin(path, title, text, link)}${markdown(text, { link, code })}</article>` });
}
file("changelog.html", "CHANGELOG.md", "Changelog", "Every notable change to Organza.");
file("roadmap.html", "ROADMAP.md", "Roadmap", "What Organza has, what comes next and what comes after 0.1.");

/** The same small app in Blood and in Organza, as a table that race.js turns into cloth. */
const blood = read("docs/COMPARISON-BLOOD.md");
const bloodRows = (start) => {
  const row = blood.split("\n").find((line) => line.startsWith(`| ${start}`)) ?? fail(`docs/COMPARISON-BLOOD.md has no row "${start}"`);
  const [theirs, ours] = row.split("|").slice(2, 4).map((cell) => cell.match(/[\d.]+/)[0]);
  return [ours, theirs];
};
/** The lightest and the heaviest of the nine scenes, for a column of "Blood / Organza". */
const bloodScenes = (name) => {
  const lines = blood.split("\n");
  const head = lines.findIndex((line) => line.startsWith("| Scene |"));
  const column = lines[head]?.split("|").findIndex((cell) => cell.trim().startsWith(name)) ?? -1;
  if (column < 0) fail(`docs/COMPARISON-BLOOD.md has no scenes with "${name}"`);
  const scenes = [];
  for (let i = head + 2; lines[i].startsWith("|"); i++) scenes.push(lines[i].split("|")[column].match(/[\d.]+/g));
  if (scenes.length !== 9) fail(`docs/COMPARISON-BLOOD.md has ${scenes.length} scenes, and the page says nine`);
  return [1, 0].map((side) => [...scenes].map((scene) => scene[side]).sort((x, y) => x - y)).map((all) => `${all[0]}–${all.at(-1)}`);
};
const WEAVES = "The close weave ends at the lightest of nine scenes, the open one at the heaviest.";
const BLOOD = {
  cpu: ["CPU", "ms", `CPU time for one frame. ${WEAVES}`, () => bloodScenes("CPU time")],
  gpu: ["GPU", "ms", `GPU time for one frame. ${WEAVES}`, () => bloodScenes("GPU time")],
  work: ["Instructions", "M", `Millions of them, for one frame. ${WEAVES}`, () => bloodScenes("Instructions")],
  memory: ["Memory", "MB", "The physical footprint of a window that has nothing to do.", () => bloodRows("Memory at rest")],
  start: ["Start", "ms", "From the start of the program to its window, slowed down ten times. The five runs of each overlap, so nobody wins.", () => bloodRows("From the start to the window")],
  opening: ["CPU", "ms", "CPU time of all cores together, up to three seconds after the window shows. The five runs of each overlap, so nobody wins.", () => bloodRows("CPU time up to three seconds")],
  program: ["Program", "MB", "A release build. Built for size, the one of Organza has 1.21 MB.", () => bloodRows("Program file")],
};
const bloodRace = (...names) => {
  const rows = names.map((name) => {
    const [title, unit, about, read] = BLOOD[name];
    return `<tr><td data-about="${escape(about)}">${title}</td>${read().map((value) => `<td>${value} ${unit}</td>`).join("")}</tr>`;
  });
  return `<div data-toy="race"><div class="table"><table><thead><tr><th></th><th>Organza</th><th>Blood</th></tr></thead><tbody>${rows.join("")}</tbody></table></div></div>`;
};

/** A comparison: what it is about and who it is with, then the text of the file. */
const COMPARED = [["compare.html", "GPUI"], ["compare-blood.html", "Blood"], ["compare-bamboui.html", "BamboUI"]];
function versus(path, source, other, about, sides, text, change) {
  const link = links("", "docs");
  const whole = twin(path, `Organza and ${other}`, read(source).replace(/^# .*\n/, ""), link);
  const { marked, picture } = tally(markdown(text, { link, code }), sides);
  const others = COMPARED.map(([to, name]) => `<a href="${to}"${to === path ? ' aria-current="page"' : ""}>${name}</a>`).join("");
  put(path, {
    title: `Organza and ${other} – Organza`,
    about,
    at: "compare.html",
    dye: "navy",
    body: "file",
    main: `<div class="swathe dye dye-navy"><header class="head"><h1>Organza and ${other}</h1><div class="lead"><p>${escape(about)}</p><nav class="beside" aria-label="Compared with"><span>Compare with</span>${others}</nav></div></header></div>
<article class="text alone">${whole}${change(marked, picture)}</article>`,
  });
}
versus(
  "compare.html",
  "docs/COMPARISON.md",
  "GPUI",
  "GPUI is the framework of the Zed editor, and the nearest relative of Organza. Here is what each one has, feature by feature.",
  ["Organza", "GPUI"],
  // The places in the sources are for a reader of the file, and make the tables too wide for a page.
  read("docs/COMPARISON.md").replace(/^# .*\n/, "").replace(/^(\|.*)\|[^|\n]*\|$/gm, "$1|").replace(/\*\*How to read it\.\*\*[\s\S]*?(?=\n\nGPUI has more)/, `The file and line behind each claim are in [the comparison on GitHub](${GITHUB}/blob/main/docs/COMPARISON.md).`),
  (html, picture) => html.replace("</p>", `</p>${picture}`),
);
versus(
  "compare-blood.html",
  "docs/COMPARISON-BLOOD.md",
  "Blood",
  "Blood is a young language whose own library draws windows on the GPU too. We wrote the same pages in both and measured them.",
  ["Blood", "Organza"],
  blood.replace(/^# .*\n/, "").replace("```text\nfn draw", "```rust\nfn draw"),
  (html, picture) => {
    const paired = html
      .replace(/(<h2 id="the-same-small-app-in-both">.*?<\/h2>)/, `$1${bloodRace("memory", "start", "opening", "program")}`)
      .replace(/(<h2 id="the-same-busy-pages-in-both">.*?<\/h2>)/, `$1${bloodRace("cpu", "gpu", "work")}`)
      .replace(/(<h2 id="the-libraries">.*?<\/h2>)/, `$1${picture}`)
      .replace(/<p>Blood, from the documents of <code>ui<\/code>:<\/p>(<div class="code">[\s\S]*?<\/div>)<p>Organza:<\/p>(<div class="code">[\s\S]*?<\/div>)/, '<div class="pair"><section><h3>Blood</h3>$1</section><section><h3>Organza</h3>$2</section></div>');
    for (const [name, mark] of [["the first race", 'both</h2><div data-toy="race"'], ["the second race", 'pages in both</h2><div data-toy="race"'], ["the threads", 'class="tally"'], ["the two programs", 'class="pair"']]) if (!paired.includes(mark)) fail(`docs/COMPARISON-BLOOD.md: no place for ${name}`);
    return paired;
  },
);
versus(
  "compare-bamboui.html",
  "docs/COMPARISON-BAMBOUI.md",
  "BamboUI",
  "BamboUI is a young framework for C++ that draws on the GPU too. We wrote its authors' own two benchmark pages with Organza and measured both.",
  ["BamboUI", "Organza"],
  read("docs/COMPARISON-BAMBOUI.md").replace(/^# .*\n/, ""),
  (html, picture) => {
    const pictured = html.replace(/(<h2 id="what-each-one-has">.*?<\/h2>)/, `$1${picture}`);
    if (!pictured.includes('class="tally"')) fail("docs/COMPARISON-BAMBOUI.md: no place for the threads");
    return pictured;
  },
);

// ---- For AI agents

const wish = page("site/agents/prompt.md");
/** What a visitor copies and gives to an agent. */
const prompt = () => {
  const text = `Read ${ADDRESS}skill/SKILL.md and use it. Then make me an app with Organza: ${wish.body.trim()}`;
  return `<div class="prompt"><p>${escape(text)}</p><button class="go" type="button" data-copy>Copy the prompt</button></div>`;
};
/** The app that an agent made from the prompt, in both tones. */
const made = (root) => `<figure class="made"><div class="window"><span class="bar" aria-hidden="true"><i></i><i></i><i></i></span>${["light", "dark"].map((tone) => `<img class="on-${tone}" src="${root}agents/made-${tone}.png" width="960" height="640" alt="${escape(wish.alt)}" loading="lazy">`).join("")}</div><figcaption>${escape(wish.made)}</figcaption></figure>`;
const kilobytes = (...names) => `${Math.round(names.reduce((sum, name) => sum + read(SKILL + name).length, 0) / 1024)} KB`;
const count = (name, what) => (read(SKILL + name).match(what) ?? []).length;

const agents = page("site/agents.md");
const forAgents = {
  files: () => `| File | What it has | Size |\n| --- | --- | ---: |\n${[
    ["SKILL.md", "How an app is built, what goes wrong most often, CSS and what it is called here, and how to check the result", ["SKILL.md"]],
    ["references/api.md", `${count("references/api.md", /^- `/gm)} public names, each with its signature and one sentence`, ["references/api.md"]],
    ["references/recipes.md", `${count("references/recipes.md", /^## /gm)} whole pieces to copy: a form, a dialog, a menu, a long list, a chart, a thread`, ["references/recipes.md"]],
    ["assets/starter/src/main.rs", "A small finished app with a model, a page, a picture and tests", ["assets/starter/src/main.rs", "assets/starter/src/model.rs", "assets/starter/Cargo.toml"]],
  ].map(([name, what, files]) => `| [${name.includes("starter") ? "assets/starter" : name}](skill/${name}) | ${what} | ${kilobytes(...files)} |`).join("\n")}`,
  made: () => "",
  tests: () => read("site/agents/tests.md").trim(),
};
const agentsText = agents.body.replace(/^\{\{(\w+)\}\}$/gm, (_, name) => forAgents[name]());
put("agents.html", {
  title: "Organza for AI agents",
  about: agents.about,
  at: "agents.html",
  dye: "gold",
  body: "file",
  main: `${((whole) => `<div class="swathe dye dye-gold"><header class="head"><h1>${escape(agents.title)}</h1><p class="lead">${escape(agents.about)}</p></header><div class="wide">${prompt()}</div></div>
<article class="text alone">${whole}${markdown(agents.body.replace("{{made}}", "MADE").replace(/^\{\{(\w+)\}\}$/gm, (_, name) => forAgents[name]()), { link: (to) => to, code }).replace("<p>MADE</p>", made(""))}</article>`)(twin("agents.html", agents.title, `${agents.about}\n\n${agentsText}`))}`,
});

// ---- The first page

const home = page("site/home.md");
const loom = ["", "-small"].map((size) => {
  const has = existsSync(join(here, `img/loom${size}-light.png`));
  return `<span class="${size ? "narrow" : "roomy"}" data-loom="${size ? "small" : "wide"}" data-from="loom/">${picture("", has ? `loom${size}` : "markdown", "Loom, an app for weaving patterns: a list of drafts, the woven cloth of one of them in blue and gold, and its settings")}</span>`;
});
const blocks = {
  cells: () => `<div data-toy="cells" data-from="cells/">${["light", "dark"].map((tone) => `<img class="on-${tone}" src="cells/wide-${tone}.png" width="736" height="542" loading="lazy" alt="A table of cloths with their colour, width, metres left, price and sales">`).join("")}</div>`,
  counter: () => still("", { id: "counter", alt: "A window with the number 0 and a button that says Add one" }, "figure") + sample("counter"),
  widgets: () => quilt("", [["button", "menu", "slider", "switch"], ["dialog", "select", "tooltip"], ["virtual-list", "markdown"]]) + `<p class="all wide"><a class="go quiet" href="components/index.html">See all ${components.length} components</a></p>`,
  blood: () => bloodRace("cpu", "gpu", "memory", "start", "program"),
  agents: () => prompt() + made(""),
  race: () => `<div data-toy="race">${markdown(read("site/news/2026-12-22-measured-on-windows.md").match(/^\|[\s\S]*?(?=\n\n)/m)[0], { link: (to) => to, code })}</div>`,
  news: () => `<ol class="posts">${news.slice(0, 4).map((n) => teaser("", n)).join("")}</ol><p class="all"><a href="news/index.html">All news</a></p>`,
};
/** The cloth that each part of the first page is made of. */
const DYES = { cells: "dye dye-cobalt", counter: "", widgets: "sheet", race: "dye dye-navy", blood: "dye dye-navy sewn-on", agents: "dye dye-gold", news: "", last: "sheet" };
/** A part of the first page: its words, and the thing that shows them to be true. */
const bolt = (text, blocks, DYES) => {
  const name = text.match(/\{\{(\w+)\}\}/)?.[1];
  const [words, after = ""] = text.split(/^\{\{\w+\}\}$/m);
  const html = (t) => markdown(t, { link: (to) => to, code });
  const [head, ...rest] = html(words).split(/(?<=<\/h2>)/);
  const thing = name ? `<div class="thing">${blocks[name]()}</div>` : "";
  // A quilt goes from edge to edge of the window.
  const isWide = name === "widgets";
  return `<section class="swathe ${DYES[name ?? "last"]}"><div class="bolt of-${name ?? "last"}"><header>${head}<div class="words">${rest.join("")}</div></header>${isWide ? "" : thing}${after.trim() ? `<div class="after">${html(after)}</div>` : ""}</div>${isWide ? thing : ""}</section>`;
};
put("index.html", {
  title: "Organza – a native UI framework for Rust",
  about: home.about,
  body: "home",
  dye: "first",
  main: `<div class="swathe pelmet dye dye-first"><div class="opening"><h1>${escape(home.title)}</h1><p class="lead">${escape(home.about)}</p><p class="do"><a class="go" href="guide/your-first-app.html">Make your first app</a><a class="go quiet" href="agents.html">Give it to an AI agent</a></p></div></div>
<div class="swathe sheet"><div class="stage" data-cloth><div class="window" data-apart="the app"><span class="bar" aria-hidden="true"><i></i><i></i><i></i></span>${loom.join("")}</div></div>
<p class="drawn"><span>Organza drew the app: press a weave in its list. Your browser hangs the cloth: pull it, or</span> <button type="button" data-pull>close the curtain</button></p></div>
${home.body.split(/^(?=## )/m).filter((t) => t.trim()).map((t) => bolt(t, blocks, DYES)).join("\n")}`,
});
twin("index.html", home.title, `${home.about}\n\n${home.body.replace(/^\{\{\w+\}\}\n\n?/gm, "").replace(/^## News\n+/m, "")}`);

// ---- What was measured

const measured = page("site/results.md");
const sets = results(read("BENCHMARKS.md"), blood);
const plain = (text) => markdown(text, { link: links("", ""), code });
/** The table of the roadmap: where, against whom, our number, theirs, and how it stands. */
const behind = read("ROADMAP.md").match(/^\| Where \| Against [\s\S]*?(?=\n\n)/m)?.[0] ?? fail("ROADMAP.md has no table of where Organza is behind");
const tests = read("site/results/tests.md").trim();
const again = "```sh\ngit clone https://github.com/og-response/organza && cd organza\ncargo build --release -p organza-perf\ntarget/release/organza-perf --headless --auto --json report.json\npython3 bench/ci_summary.py report.json\n```";
/** The roadmap calls the scenes as the program does, the page as a visitor does. */
const say = (text) => plain(text.replace(/\b[A-Z][a-z]+[A-Z][a-zA-Z]+\b|\bSpinner\b/g, (name) => (NAMES[name] ? `“${NAMES[name]}”` : name))).replace(/^<p>|<\/p>$/g, "");
const forResults = {
  stitches: () => {
    const [name, scene] = ["Linux, no GPU", "Trading: scroll"];
    const rows = sets.flatMap((set) => set.measures.filter((m) => m.name === "Frames").map((m) => `| ${set.place}, against ${set.against} | ${set.programs.map((program, i) => `${program} ${m.rows[SCENES.indexOf(scene)][i]}`).join(", ")} |`));
    return `<script type="application/json" id="results">${JSON.stringify({ scenes: SCENES, sets }).replace(/</g, "\\u003c")}</script><div data-toy="stitches" data-against="GPUI" data-place="${name}" data-scene="${scene}">${plain(`| Computer | Frames a second in "${scene}" |\n| --- | --- |\n${rows.join("\n")}`)}</div>`;
  },
  scenes: () => `<div data-toy="scenes" data-against="GPUI" data-place="Windows" data-measure="CPU time">${plain(asTables(sets))}</div>`,
  behind: () => `<ul class="behind">${behind.split("\n").slice(2).map((line) => {
    const [where, rival, ours, theirs, state] = line.split("|").slice(1, -1).map((cell) => say(cell.trim()));
    const other = rival === "both" ? "GPUI, GPUI Fast" : rival;
    return `<li><strong>${where}</strong><dl><dt>Organza</dt><dd>${ours}</dd>${theirs ? `<dt>${other}</dt><dd>${theirs}</dd>` : ""}</dl><p>${theirs ? "" : `Against ${other}. `}${state[0].toUpperCase()}${state.slice(1)}.</p></li>`;
  }).join("")}</ul>`,
  crossings: () => `<div data-toy="crossings">${plain(tests)}</div>`,
  screens: () => {
    const image = (of, wide, high, alt) => `<img data-of="${of}" src="results/${of}-open.png" width="${wide}" height="${high}" alt="${alt}" loading="lazy">`;
    const what = "buttons, two text fields, switches, sliders, a select and a list";
    return `<div data-toy="screens"><div class="screens"><figure><div class="phone">${image("iphone", 600, 1302, `The page on an iPhone: ${what}`)}</div><figcaption>iPhone</figcaption></figure><figure><div class="phone">${image("android", 600, 1334, "The same page on Android")}</div><figcaption>Android</figcaption></figure><figure><div class="window"><span class="bar" aria-hidden="true"><i></i><i></i><i></i></span>${image("chrome", 1040, 1520, "The same page in Chrome")}</div><figcaption>Chrome</figcaption></figure></div></div>`;
  },
  again: () => plain(again),
};
const OF_RESULTS = { stitches: "dye dye-navy sewn-on", scenes: "", behind: "sheet", crossings: "dye dye-cobalt", screens: "", again: "sheet" };
const asText = { stitches: "", scenes: asTables(sets), behind, crossings: tests, screens: "", again };
put("results.html", {
  title: "Results – Organza",
  about: measured.about,
  at: "results.html",
  dye: "navy",
  body: "results",
  main: `${((copy) => `<div class="swathe dye dye-navy"><header class="head"><h1>${escape(measured.title)}</h1><div class="lead"><p>${escape(measured.about)}</p>${copy}</div></header></div>`)(twin("results.html", measured.title, `${measured.about}\n\n${measured.body.replace(/^\{\{(\w+)\}\}$/gm, (_, name) => asText[name])}`, links("", "")))}
${measured.body.split(/^(?=## )/m).filter((t) => t.trim()).map((t) => bolt(t, forResults, OF_RESULTS)).join("\n")}`,
});
put("404.html", {
  title: "No such page – Organza",
  about: "This page does not exist.",
  body: "lost",
  dye: "first",
  main: `<div class="swathe pelmet dye dye-first"><div class="opening"><h1>There is nothing behind this one</h1><p class="lead">The page may have moved. Look for it in the <a href="guide/index.html">guide</a>, among the <a href="components/index.html">components</a>, or in the <a href="news/index.html">news</a>.</p></div></div><div class="stage" data-cloth="shut"></div>`,
});

// ---- Write it all, and follow every link

/** What an agent finds first: what Organza is, the skill, and one line about each page. */
const at = (path) => `${ADDRESS}${path}.md`;
const llms = `# Organza

> ${home.about} A \`View\` describes a page for its state, and only the nodes that differ are changed. Setters change single nodes directly.

- Not on crates.io yet: depend on \`${GITHUB}\` with git, or on a path.
- An app uses \`organza\` (elements, text, input), \`organza-desktop\` (\`run\`, \`Headless\`) and \`organza-widgets\` (\`Theme\` and its widgets).
- Handlers change the state with \`view.on(|s: &mut State| …)\`, and \`draw\` runs again. There is no macro and no signal.
- Lengths are \`f32\`: \`.gap(8.)\`. A \`div()\` is a block, as in CSS: \`gap\` needs \`.flex_row()\` or \`.flex_col()\`.
- To write an app, read the skill first. If a method is not in api.md, it does not exist.

## Skill

- [SKILL.md](${ADDRESS}skill/SKILL.md): how an app is built, what goes wrong most often, how to check the result
- [api.md](${ADDRESS}skill/references/api.md): every public name with its signature
- [recipes.md](${ADDRESS}skill/references/recipes.md): whole pieces that compile
- [The starter project](${ADDRESS}skill/assets/starter/src/main.rs): with its [model](${ADDRESS}skill/assets/starter/src/model.rs) and [Cargo.toml](${ADDRESS}skill/assets/starter/Cargo.toml)

## Guide

${guideLinks.flatMap(([, list]) => list.map(([to, text]) => `- [${text}](${at(to)})${FOR[text] ? `: ${FOR[text]}` : ""}`)).join("\n")}

## Components

${components.map((c) => `- [${c.title}](${at(c.path)}): ${c.about}`).join("\n")}

## Optional

- [Everything in one file](${ADDRESS}llms-full.txt)
- [Results](${at("results.html")}): every measurement against GPUI, GPUI Fast and Blood, and where Organza is behind
- [Organza and GPUI](${at("compare.html")})
- [Organza and Blood](${at("compare-blood.html")})
- [Organza and BamboUI](${at("compare-bamboui.html")})
- [Roadmap](${at("roadmap.html")}): what is missing today and what comes next
- [Changelog](${at("changelog.html")})
${news.map((n) => `- [${n.title}](${at(n.path)}): ${n.about}`).join("\n")}
`;
const skill = (name) => read(SKILL + name).replace(/^---\n[\s\S]*?\n---\n/, "").trim();
/** One file for an agent that reads once: each document begins with its address. */
const whole = [
  [`${ADDRESS}skill/SKILL.md`, skill("SKILL.md")],
  [`${ADDRESS}skill/references/recipes.md`, skill("references/recipes.md")],
  [`${ADDRESS}skill/assets/starter/src/main.rs`, `\`\`\`rust\n${read(`${SKILL}assets/starter/src/main.rs`).trim()}\n\`\`\``],
  ...[...guideOrder, ...components].map((p) => [at(p.path), twins.get(`${p.path}.md`).trim()]),
  [`${ADDRESS}skill/references/api.md`, skill("references/api.md")],
].map(([from, text]) => `<!-- ${from} -->\n\n${text}`).join("\n\n");

mkdirSync(out, { recursive: true });
const files = ["style.css", "site.js", "motion.js", "icon.svg", "img", ...TOYS.flatMap(([, ...names]) => names), "live", "cells", "loom", "results"];
for (const name of files) if (existsSync(join(here, name))) cpSync(join(here, name), join(out, name), { recursive: true });
mkdirSync(join(out, "woven"));
for (const [name, picture] of woven) writeFileSync(join(out, name), picture);
pages.set("news/feed.xml", feed);
for (const [path, html] of pages) {
  mkdirSync(dirname(join(out, path)), { recursive: true });
  writeFileSync(join(out, path), html);
}
for (const [path, text] of twins) {
  mkdirSync(dirname(join(out, path)), { recursive: true });
  writeFileSync(join(out, path), text);
}
writeFileSync(join(out, "llms.txt"), llms);
writeFileSync(join(out, "llms-full.txt"), `${whole}\n`);
cpSync(join(repo, SKILL), join(out, "skill"), { recursive: true });
mkdirSync(join(out, "agents"), { recursive: true });
for (const tone of ["light", "dark"]) cpSync(join(here, `agents/made-${tone}.png`), join(out, `agents/made-${tone}.png`));
writeFileSync(join(out, ".nojekyll"), "");

const broken = [];
for (const [path, html] of pages) {
  for (const [, to] of html.matchAll(/(?:href|src)="([^"]*)"/g)) {
    if (/^[a-z]+:/.test(to)) continue;
    const [target, hash] = to.split("#");
    const file = target ? posix.normalize(posix.join(posix.dirname(path), target)) : path;
    const there = pages.has(file) ? pages.get(file) : existsSync(join(out, file)) ? "" : null;
    if (there === null || (hash && !there.includes(`id="${hash}"`))) broken.push(`${path}: ${to}`);
  }
}
// The texts for agents name their pages by the whole address.
for (const [path, text] of [...twins, ["llms.txt", llms], ["llms-full.txt", whole]]) {
  for (const [, to] of text.matchAll(/\]\((https:\/\/[^)\s]+)\)/g)) if (to.startsWith(ADDRESS) && !existsSync(join(out, to.slice(ADDRESS.length).split("#")[0]))) broken.push(`${path}: ${to}`);
}
if (broken.length) {
  console.error(`Links that lead nowhere:\n  ${broken.join("\n  ")}`);
  process.exit(1);
}
rmSync(dist, { recursive: true, force: true });
renameSync(out, dist);
console.log(`${pages.size} pages in ${dist}`);
