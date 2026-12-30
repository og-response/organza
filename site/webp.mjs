// Turns PNG files into WebP without a loss, with the encoder that Chrome has.
// A woven pattern repeats, and WebP finds the repeats: such a picture becomes
// many times smaller. Each file is read back and compared pixel by pixel.
//   node site/webp.mjs FROM_DIR TO_DIR
// If FROM_DIR has loom.json, a picture NAME-….png is cut into the parts that it
// lists for NAME, in points of two pixels, and each part becomes a file. What
// lies outside the parts has to be the same in all pictures of one tone.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [from, to] = process.argv.slice(2);
const bin = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"].find((p) => p && existsSync(p));
if (!bin) throw new Error("Chrome not found: set CHROME");
const profile = mkdtempSync(join(tmpdir(), "organza-webp-"));
const chrome = spawn(bin, ["--headless=new", "--no-first-run", "--disable-extensions", "--force-color-profile=srgb", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
process.once("exit", () => chrome.kill("SIGKILL"));
const port = await new Promise((ok, no) => {
  let text = "";
  chrome.stderr.on("data", (d) => {
    const found = (text += d).match(/listening on ws:\/\/[^:]+:(\d+)/);
    if (found) ok(found[1]);
  });
  chrome.once("exit", () => no(new Error("Chrome closed before it was ready")));
});
const target = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let id = 0;
const waiting = new Map();
ws.addEventListener("message", ({ data }) => {
  const m = JSON.parse(data);
  waiting.get(m.id)?.(m);
  waiting.delete(m.id);
});
const run = (expression) =>
  new Promise((ok, no) => {
    waiting.set(++id, (m) => (m.result.exceptionDetails ? no(new Error(m.result.exceptionDetails.exception?.description)) : ok(m.result.result.value)));
    ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
  });

/** Runs in Chrome. Gives the parts of a picture, and the rest of it as one number. */
async function convert(png, parts) {
  const pixels = async (url) => {
    const image = new Image();
    image.src = url;
    await image.decode();
    const canvas = Object.assign(document.createElement("canvas"), { width: image.naturalWidth, height: image.naturalHeight });
    const c = canvas.getContext("2d", { willReadFrequently: true });
    c.drawImage(image, 0, 0);
    return [canvas, c.getImageData(0, 0, canvas.width, canvas.height).data];
  };
  const [whole] = await pixels(`data:image/png;base64,${png}`);
  const from = whole.getContext("2d");
  const files = [];
  for (const [x, y, w, h] of parts ?? [[0, 0, whole.width / 2, whole.height / 2]]) {
    const part = Object.assign(document.createElement("canvas"), { width: w * 2, height: h * 2 });
    const c = part.getContext("2d", { willReadFrequently: true });
    c.drawImage(whole, -x * 2, -y * 2);
    const before = c.getImageData(0, 0, part.width, part.height).data;
    const url = part.toDataURL("image/webp", 1);
    const [, after] = await pixels(url);
    if (!url.startsWith("data:image/webp") || before.some((v, i) => v !== after[i])) throw new Error("WebP changed a pixel");
    files.push(url.slice(url.indexOf(",") + 1));
    from.clearRect(x * 2, y * 2, w * 2, h * 2);
  }
  let rest = 0;
  for (const v of from.getImageData(0, 0, whole.width, whole.height).data) rest = (Math.imul(rest, 31) + v) | 0;
  return { files, rest };
}

mkdirSync(to, { recursive: true });
const list = existsSync(join(from, "loom.json")) ? readFileSync(join(from, "loom.json"), "utf8") : "";
if (list) writeFileSync(join(to, "loom.json"), list);
const loom = list && JSON.parse(list);
const rests = new Map();
let [was, is] = [0, 0];
for (const file of readdirSync(from).filter((f) => f.endsWith(".png"))) {
  const png = readFileSync(join(from, file));
  const [name, tone] = [file.split("-")[0], file.match(/(light|dark)/)?.[0]];
  const parts = loom?.[name]?.parts;
  const { files, rest } = await run(`(${convert})("${png.toString("base64")}", ${JSON.stringify(parts)})`);
  if (parts && rest !== (rests.get(name + tone) ?? rest)) throw new Error(`${file} differs outside its parts`);
  rests.set(name + tone, rest);
  was += png.length;
  for (const [i, text] of files.entries()) {
    const webp = Buffer.from(text, "base64");
    writeFileSync(join(to, file.replace(/\.png$/, `${parts ? `-${i}` : ""}.webp`)), webp);
    is += webp.length;
  }
}
console.log(`${Math.round(was / 1024)} KB of PNG, ${Math.round(is / 1024)} KB of WebP`);
chrome.kill();
await sleep(200);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
process.exit(0);
