// The app behind the curtain comes alive: press a weave in its list and the
// window shows it. Organza drew each of these windows ahead of time. Only the
// parts that a weave changes are kept, and only those of the weave you press
// are loaded. The page provides:
//   <div data-loom="wide" data-from="loom/"> the two <img> of the window </div>
// with the weave FIRST open. `loom.json` and the pictures are written by
//   cargo run --release -p organza-macos --example loom -- site/img DIR
//   node site/webp.mjs DIR site/loom
(() => {
  const FIRST = 5;
  const tone = () => (getComputedStyle(document.documentElement).colorScheme.includes("dark") ? "dark" : "light");
  const windows = [...document.querySelectorAll("[data-loom]")];
  if (!windows.length || !location.protocol.startsWith("http")) return;
  const from = windows[0].dataset.from;
  let list;
  let chosen = FIRST;

  /** The parts of one weave, ready to be shown at once. */
  const loaded = new Map();
  const load = (name, index, tone) => {
    const key = `${name}-${index}-${tone}`;
    if (!loaded.has(key)) {
      const all = list[name].parts.map((_, i) => {
        const image = Object.assign(new Image(), { src: `${from}${key}-${i}.webp` });
        return image.decode().then(() => image);
      });
      loaded.set(key, Promise.all(all));
      loaded.get(key).catch(() => loaded.delete(key));
    }
    return loaded.get(key);
  };

  function show(index) {
    chosen = index;
    for (const w of windows) {
      const { loom: name } = w.dataset;
      w.buttons.forEach((b, i) => b.setAttribute("aria-pressed", i === index));
      if (!w.offsetParent) continue;
      const now = tone();
      if (index === FIRST) {
        w.canvas.hidden = true;
        continue;
      }
      const whole = w.querySelector(`.on-${now}`);
      Promise.all([load(name, index, now), whole.decode()]).then(
        ([images]) => {
          // A slow picture must not replace that of a later press.
          if (chosen !== index || tone() !== now) return;
          const c = w.canvas.getContext("2d");
          c.drawImage(whole, 0, 0);
          images.forEach((image, i) => c.drawImage(image, list[name].parts[i][0] * 2, list[name].parts[i][1] * 2));
          w.canvas.hidden = false;
        },
        () => {},
      );
    }
  }

  async function wake() {
    list = await (await fetch(`${from}loom.json`)).json();
    for (const w of windows) {
      const { size, rows } = list[w.dataset.loom];
      w.canvas = Object.assign(document.createElement("canvas"), { width: size[0] * 2, height: size[1] * 2, hidden: true });
      w.canvas.setAttribute("aria-hidden", "true");
      const group = Object.assign(document.createElement("span"), { className: "loom-list" });
      group.setAttribute("role", "group");
      group.setAttribute("aria-label", "Weaves");
      w.buttons = rows.map(([name, x, y, wide, high], index) => {
        const button = Object.assign(document.createElement("button"), { type: "button", ariaLabel: name });
        button.addEventListener("click", () => show(index));
        button.addEventListener("pointerenter", () => index !== FIRST && load(w.dataset.loom, index, tone()).catch(() => {}));
        // The swatches of the small window are smaller than a finger: each gets the room around it.
        const [dx, dy] = w.dataset.loom === "small" ? [5.5, 16] : [0, 0];
        const share = (part, of) => `${(part / of) * 100}%`;
        Object.assign(button.style, { left: share(x - dx, size[0]), top: share(y - dy, size[1]), width: share(wide + 2 * dx, size[0]), height: share(high + 2 * dy, size[1]) });
        return button;
      });
      group.append(...w.buttons);
      w.append(w.canvas, group);
    }
    show(chosen);
  }

  const near = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    near.disconnect();
    // Without its files the window stays the picture that the page holds.
    wake().catch((error) => console.warn("loom:", error));
  });
  near.observe(windows[0].parentElement);
  document.addEventListener("tone", () => list && show(chosen));
  // The other window has its own pictures.
  matchMedia("(max-width: 48rem)").addEventListener("change", () => list && show(chosen));
})();
