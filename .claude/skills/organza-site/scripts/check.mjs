// Opens every page of site/dist in Chrome, at many widths and in both tones,
// and reports what a visitor would see broken. No packages: Node 22 and Chrome.
//   node check.mjs [page.html ...] [--widths 390,1440] [--tones light,dark] [--shots DIR] [--full]
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, extname, join, relative, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const dist = resolve(dirname(fileURLToPath(import.meta.url)), "../../../../site/dist");
const args = process.argv.slice(2);
const option = (name, or) => {
  const i = args.indexOf(name);
  return i < 0 ? or : args.splice(i, 2)[1];
};
const full = args.includes("--full");
if (full) args.splice(args.indexOf("--full"), 1);
const widths = option("--widths", "360,390,768,1024,1180,1280,1440,1920").split(",").map(Number);
const tones = option("--tones", "light,dark").split(",");
const shots = option("--shots");
const walk = (dir) => readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? walk(join(dir, f)) : [join(dir, f)]));
const pages = args.length ? args : walk(dist).filter((f) => f.endsWith(".html")).map((f) => relative(dist, f));
if (shots) mkdirSync(shots, { recursive: true });

const TYPES = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".webp": "image/webp", ".xml": "application/xml", ".md": "text/markdown", ".txt": "text/plain" };
const server = createServer((ask, answer) => {
  const file = join(dist, decodeURIComponent(new URL(ask.url, "http://x").pathname));
  if (!file.startsWith(dist) || !existsSync(file) || statSync(file).isDirectory()) return answer.writeHead(404).end();
  answer.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const site = `http://127.0.0.1:${server.address().port}/`;

const bin = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium"].find((p) => p && existsSync(p));
if (!bin) throw new Error("Chrome not found: set CHROME");
const profile = mkdtempSync(join(tmpdir(), "organza-site-"));
const chrome = spawn(bin, ["--headless=new", "--enable-gpu", "--ignore-gpu-blocklist", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", "--disable-background-timer-throttling", "--disable-features=CalculateNativeWinOcclusion", "--hide-scrollbars", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
process.once("exit", () => chrome.kill("SIGKILL"));

const socket = await new Promise((ok, no) => {
  let text = "";
  chrome.stderr.on("data", (d) => {
    const found = (text += d).match(/DevTools listening on (ws:\/\/\S+)/);
    if (found) ok(found[1]);
  });
  chrome.once("exit", () => no(new Error("Chrome closed before it was ready")));
});

/** Opens a window. A tab behind another one would draw nothing, and what waits for the view would sleep. */
const browser = new WebSocket(socket);
await new Promise((r) => browser.addEventListener("open", r, { once: true }));
let asked = 0;
function open() {
  const id = ++asked;
  browser.send(JSON.stringify({ id, method: "Target.createTarget", params: { url: "about:blank", newWindow: true } }));
  return new Promise((ok) => {
    const hear = ({ data }) => {
      const m = JSON.parse(data);
      if (m.id !== id) return;
      browser.removeEventListener("message", hear);
      ok(m.result.targetId);
    };
    browser.addEventListener("message", hear);
  });
}

/** Runs in the page. Shows each toy once, so that it comes alive, and goes back up. */
async function wake() {
  const toys = [...document.querySelectorAll("[data-live], [data-toy]")];
  for (const toy of toys) {
    toy.scrollIntoView({ block: "center", behavior: "instant" });
    await new Promise((r) => setTimeout(r, 60));
  }
  if (toys.length) await new Promise((r) => setTimeout(r, 400));
  scrollTo({ top: 0, behavior: "instant" });
  const still = toys.filter((toy) => !toy.querySelector("canvas")).map((toy) => toy.dataset.live ?? toy.dataset.toy);
  return still;
}

/** A window of its own, with `send` for commands and the errors that its page wrote. */
async function tab() {
  const ws = new WebSocket(`ws://${new URL(socket).host}/devtools/page/${await open()}`);
  await new Promise((r) => ws.addEventListener("open", r, { once: true }));
  let id = 0;
  const waiting = new Map();
  const t = { errors: [], loaded: null };
  ws.addEventListener("message", ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) {
      const [ok, no] = waiting.get(m.id);
      waiting.delete(m.id);
      m.error ? no(new Error(m.error.message)) : ok(m.result);
    } else if (m.method === "Page.loadEventFired") t.loaded?.();
    else if (m.method === "Runtime.exceptionThrown") t.errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    else if (m.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(m.params.type)) t.errors.push(m.params.args.map((a) => a.value ?? a.description).join(" "));
    else if (m.method === "Log.entryAdded" && m.params.entry.level === "error" && !/favicon/.test(m.params.entry.url ?? "")) t.errors.push(`${m.params.entry.text} ${m.params.entry.url ?? ""}`);
  });
  t.send = (method, params = {}) => new Promise((ok, no) => (waiting.set(++id, [ok, no]), ws.send(JSON.stringify({ id, method, params }))));
  for (const domain of ["Page", "Runtime", "Log"]) await t.send(`${domain}.enable`);
  await t.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  return t;
}

/** Runs in the page. Returns lines of text, each one a fault. */
function inspect() {
  const faults = new Set();
  const wide = document.documentElement.clientWidth;
  const name = (e) => {
    const words = (e.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 34);
    return `${e.tagName.toLowerCase()}${typeof e.className === "string" && e.className ? "." + e.className.trim().split(/\s+/)[0] : ""}${words ? ` "${words}"` : ""}`;
  };
  const seen = (e) => {
    const c = getComputedStyle(e);
    const r = e.getBoundingClientRect();
    return e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && c.clipPath === "none" && r.width > 0 && r.height > 0 && r.right > 0;
  };
  const scrolls = (e) => {
    for (let p = e.parentElement; p; p = p.parentElement) if (/auto|scroll|hidden|clip/.test(getComputedStyle(p).overflowX)) return true;
    return false;
  };
  if (document.documentElement.scrollWidth > wide + 1) faults.add(`the page is ${document.documentElement.scrollWidth - wide} px wider than the window`);
  for (const e of document.body.querySelectorAll("*")) if (seen(e) && e.getBoundingClientRect().right > wide + 1 && !scrolls(e)) faults.add(`${name(e)} runs out of the window`);

  // Each piece of text, as the boxes of its lines.
  const pieces = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const node = walker.currentNode;
    const e = node.parentElement;
    if (!node.data.trim() || /^(SCRIPT|STYLE|NOSCRIPT|TITLE|OPTION)$/.test(e.tagName) || !seen(e)) continue;
    const range = document.createRange();
    range.selectNodeContents(node);
    pieces.push({ e, boxes: [...range.getClientRects()].filter((r) => r.width > 1) });
  }
  const meet = (a, b, by = 2) => a.left < b.right - by && b.left < a.right - by && a.top < b.bottom - by && b.top < a.bottom - by;
  for (const apart of document.querySelectorAll("[data-apart]")) {
    if (!seen(apart)) continue;
    const box = apart.getBoundingClientRect();
    for (const { e, boxes } of pieces) if (!apart.contains(e) && !apart.parentElement.closest("[data-apart]") && boxes.some((r) => meet(r, box))) faults.add(`${name(e)} lies on ${apart.dataset.apart || name(apart)}`);
  }
  const big = pieces.filter(({ e }) => !e.closest("pre, .top, svg") && !scrolls(e));
  for (let i = 0; i < big.length; i++) {
    for (let j = i + 1; j < big.length && j < i + 60; j++) {
      if (big[i].e.contains(big[j].e) || big[j].e.contains(big[i].e)) continue;
      if (big[i].boxes.some((a) => big[j].boxes.some((b) => meet(a, b, 4)))) faults.add(`${name(big[i].e)} lies on ${name(big[j].e)}`);
    }
  }

  const rgba = (c) => {
    const probe = (rgba.canvas ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true }));
    probe.clearRect(0, 0, 1, 1);
    probe.fillStyle = c;
    probe.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
    return [r, g, b, a / 255];
  };
  const light = ([r, g, b]) => {
    const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  const phone = wide < 800;
  for (const { e } of pieces) {
    const c = getComputedStyle(e);
    const size = parseFloat(c.fontSize);
    if (size < 12 && !e.closest("[aria-hidden=true]")) faults.add(`${name(e)} is ${size} px small`);
    let under = [255, 255, 255];
    const grounds = [];
    for (let p = e; p; p = p.parentElement) grounds.push(rgba(getComputedStyle(p).backgroundColor));
    for (const [r, g, b, a] of grounds.reverse()) under = under.map((v, i) => v * (1 - a) + [r, g, b][i] * a);
    const [r, g, b, a] = rgba(c.color);
    const over = under.map((v, i) => v * (1 - a) + [r, g, b][i] * a);
    const [x, y] = [light(over), light(under)].sort((p, q) => q - p);
    const ratio = (x + 0.05) / (y + 0.05);
    if (ratio < (size >= 24 ? 3 : 4.5) && !e.closest("[disabled], [aria-disabled=true]")) faults.add(`${name(e)} has a contrast of ${ratio.toFixed(1)}`);
    if (c.overflowX === "hidden" && e.scrollWidth > e.clientWidth + 1 && c.textOverflow !== "ellipsis") faults.add(`${name(e)} is cut off`);
  }
  if (phone) {
    for (const e of document.querySelectorAll("a, button, input, summary")) {
      if (!seen(e) || (e.tagName === "A" && e.closest("p, li:not(nav li), td, h3"))) continue;
      const r = e.getBoundingClientRect();
      if (r.height < 32) faults.add(`${name(e)} is ${Math.round(r.height)} px high to tap`);
    }
  }
  for (const i of document.images) if (seen(i) && i.complete && !i.naturalWidth) faults.add(`the picture ${i.getAttribute("src")} is broken`);
  const top = document.querySelectorAll("h1").length;
  if (top !== 1) faults.add(`there are ${top} h1 headings`);
  return [...faults];
}

const found = new Map();
const jobs = tones.flatMap((tone) => pages.flatMap((page) => widths.map((width) => ({ tone, page, width }))));
const total = jobs.length;
async function work() {
  const t = await tab();
  for (let job; (job = jobs.shift()); ) {
    const { tone, page, width } = job;
    t.errors.length = 0;
    const height = width < 800 ? 844 : 900;
    await t.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: shots ? 2 : 1, mobile: width < 800 });
    await t.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: tone }] });
    const loaded = new Promise((r) => (t.loaded = r));
    await t.send("Page.navigate", { url: site + page });
    await Promise.race([loaded, sleep(8000)]);
    await t.send("Runtime.evaluate", { expression: "document.fonts.ready.then(() => 1)", awaitPromise: true });
    await sleep(shots ? 2600 : 250);
    const woken = await t.send("Runtime.evaluate", { expression: `(${wake})()`, returnByValue: true, awaitPromise: true });
    const asleep = woken.result.value.filter((id) => existsSync(join(dist, "live", `${id}.json`)) || /^(cells|race)$/.test(id));
    if (asleep.length) t.errors.push(`does not come alive: ${asleep.join(", ")}`);
    const { result, exceptionDetails } = await t.send("Runtime.evaluate", { expression: `(${inspect})()`, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception.description);
    for (const fault of [...result.value, ...t.errors.map((e) => `console: ${e.slice(0, 160)}`)]) {
      const key = `${page}: ${fault}`;
      found.set(key, [...(found.get(key) ?? []), `${width}${tone === "dark" ? "d" : ""}`]);
    }
    if (shots) {
      const { cssContentSize } = await t.send("Page.getLayoutMetrics");
      const clip = { x: 0, y: 0, width, height: full ? Math.min(cssContentSize.height, 12000) : height, scale: 0.5 };
      if (full) {
        // Walk down the page once, so that what waits for the view is drawn.
        await t.send("Runtime.evaluate", { expression: `(async () => { for (let y = 0; y < document.body.scrollHeight; y += 600) { scrollTo({ top: y, behavior: "instant" }); await new Promise((r) => setTimeout(r, 120)); } scrollTo({ top: 0, behavior: "instant" }); await new Promise((r) => setTimeout(r, 400)); })()`, awaitPromise: true });
      }
      const { data } = await t.send("Page.captureScreenshot", { format: "png", clip, captureBeyondViewport: full });
      writeFileSync(join(shots, `${page.replace(/\.html$/, "").replaceAll("/", "-")}-${width}-${tone}.png`), Buffer.from(data, "base64"));
    }
  }
}
await Promise.all(Array.from({ length: shots ? 2 : 6 }, work));
chrome.kill();
server.close();
await sleep(300);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });

// A fault that many pages have is one fault: it is in what they share.
const shared = new Map();
for (const [key, at] of found) {
  const [, page, fault] = key.match(/^(\S+): ([\s\S]*)$/);
  const all = shared.get(fault) ?? { pages: [], at: new Set() };
  all.pages.push(page);
  at.forEach((a) => all.at.add(a));
  shared.set(fault, all);
}
const lines = [...shared].map(([fault, { pages: on, at }]) => `${on.length > 3 ? `${on.length} pages` : on.join(", ")}: ${fault}  [${[...at].sort((a, b) => parseInt(a) - parseInt(b)).join(" ")}]`).sort();
console.log(lines.join("\n") || "Nothing to report.");
console.log(`${lines.length} faults in ${total} views of ${pages.length} pages`);
process.exit(lines.length ? 1 : 0);
