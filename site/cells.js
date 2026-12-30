// The toy "change one cell": a table that Organza drew, at rest and with every cell changed.
// A pressed cell takes its pixels from the second picture, and only those that Organza's
// renderer draws again when that cell changes. Gold stitches show which they are.
//
// The page provides:
//   <div data-toy="cells" data-from="cells/">
//     <img class="on-light" src="cells/wide-light.png" width="736" height="542" loading="lazy" alt="…">
//     <img class="on-dark" src="cells/wide-dark.png" width="736" height="542" loading="lazy" alt="…">
//   </div>
// - `data-from` is where the files of site/cells are, seen from the page: cells.json and
//   {wide,narrow}-{light,dark}[-changed].png, all written by
//   `cargo run --release -p organza-macos --example cells -- site/cells`. Without it, "cells/".
// - The two <img> are what is there without the script. They leave once the toy is ready. The
//   element may also be empty.
// - Where the element is wider than 72rem, the switch and the count stand beside the table.
// - Opened from disk a page cannot fetch cells.json. Such a page holds it in the element, in
//   <script type="application/json">…</script>. It is used first when it is there.
// - cells.css, and motion.js before this script. Without motion.js the numbers jump.
// - The event `tone` on `document` when the colours of the page change.
(() => {
  /** Below this width of the toy, in CSS pixels, a finger would miss the rows of the wide table. */
  const NARROW = 656;
  const SEWN = 130;
  const HELD = 330;
  const GONE = 680;
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const make = (tag, props = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children);
    return e;
  };
  const comma = (n) => Math.round(n).toLocaleString("en-US");

  /** Loads a picture, and is ready when it can be drawn without a wait. */
  const load = (src) => {
    const picture = new Image();
    picture.src = src;
    return picture.decode().then(() => picture);
  };

  async function start(root) {
    const from = root.dataset.from ?? "cells/";
    const inside = root.querySelector('script[type="application/json"]');
    const data = inside ? JSON.parse(inside.textContent) : await (await fetch(`${from}cells.json`)).json();
    const names = data.columns;
    const across = names.length;
    const many = data.wide.cells.length;

    const changed = new Uint8Array(many);
    /** How often each cell was changed. The pixels that this cost follow from it, for either way to draw. */
    const times = new Uint32Array(many);
    let layout;
    let tone;
    let pictures;
    let isWhole = false;

    // ---- What is on the page

    const radio = (label, checked) => {
      const input = make("input", { type: "radio", name: `cells-${start.count}`, checked });
      return { input, label: make("label", {}, input, make("span", { textContent: label })) };
    };
    start.count = (start.count ?? 0) + 1;
    const part = radio("Only what changed", true);
    const whole = radio("The whole table", false);
    const mark = make("i", { className: "cells-mark" });
    const legend = make("legend", { className: "cells-unseen", textContent: "What is drawn again when a cell changes" });
    const choice = make("fieldset", { className: "cells-switch" }, legend, part.label, whole.label, mark);
    const count = make("p", { className: "cells-count" });
    const said = make("p", { className: "cells-unseen" });
    said.setAttribute("role", "status");
    const bar = make("div", { className: "cells-bar" }, choice, count);

    const picture = make("canvas");
    const thread = make("canvas", { className: "cells-thread" });
    const table = make("div", { className: "cells-table" }, picture, thread);
    table.setAttribute("role", "grid");
    table.setAttribute("aria-label", "Stock of a cloth shop. Press a cell to change it.");
    const buttons = [];
    for (let row = 0; row < many / across; row++) {
      const line = make("div");
      line.setAttribute("role", "row");
      for (let column = 0; column < across; column++) {
        const button = make("button", { type: "button", tabIndex: buttons.length ? -1 : 0 });
        const cell = make("div", {}, button);
        cell.setAttribute("role", "gridcell");
        line.append(cell);
        buttons.push(button);
      }
      table.append(line);
    }
    const name = (i) => buttons[i].setAttribute("aria-label", `${names[i % across]}: ${layout.cells[i].says[changed[i]]}`);

    // ---- The picture, which is only ever changed where a cell is

    const ink = picture.getContext("2d");
    const copy = (i) => {
      const [x, y, w, h] = layout.cells[i].drawn;
      ink.drawImage(pictures[changed[i]], x, y, w, h, x, y, w, h);
    };

    /** Shows the table for the width and the tone that the page has now. */
    async function dress() {
      const next = root.clientWidth < NARROW ? "narrow" : "wide";
      table.classList.toggle("cells-narrow", next === "narrow");
      const dark = getComputedStyle(document.documentElement).colorScheme.includes("dark");
      const key = `${next}-${dark ? "dark" : "light"}`;
      if (key === tone) return;
      tone = key;
      const pair = await Promise.all([load(`${from}${key}.png`), load(`${from}${key}-changed.png`)]);
      // Another width or tone was asked for while these came.
      if (key !== tone) return;
      pictures = pair;
      layout = data[next];
      [picture.width, picture.height] = layout.size;
      ink.drawImage(pictures[0], 0, 0);
      const [w, h] = layout.size;
      layout.cells.forEach((cell, i) => {
        if (changed[i]) copy(i);
        const [x, y, cw, ch] = cell.at;
        Object.assign(buttons[i].parentElement.style, { left: `${(x / w) * 100}%`, top: `${(y / h) * 100}%`, width: `${(cw / w) * 100}%`, height: `${(ch / h) * 100}%` });
        name(i);
      });
      flashes.length = 0;
      paint();
      tell(true);
    }

    /** Dresses it once more. When a picture does not come, the table stays as it is. */
    const again = () => dress().catch((error) => console.warn("cells:", error));

    // ---- The count

    const cost = () => {
      let pixels = 0;
      times.forEach((n, i) => (pixels += n * (isWhole ? layout.size[0] * layout.size[1] : layout.cells[i].drawn[2] * layout.cells[i].drawn[3])));
      return pixels;
    };
    const changes = () => times.reduce((a, b) => a + b, 0);
    const spoken = () => `${comma(changes())} ${changes() === 1 ? "change" : "changes"}`;
    const share = (pixels) => {
      const tables = pixels / (layout.size[0] * layout.size[1]);
      if (tables >= 0.995) {
        const about = tables < 9.95 ? String(Math.round(tables * 10) / 10) : comma(tables);
        return `${about} ${about === "1" ? "table" : "tables"}`;
      }
      return `${(tables * 100).toFixed(tables < 0.0995 ? 1 : 0)}% of the table`;
    };
    const [before, number, unit, after] = [make("span"), make("span"), make("small"), make("span")];
    const drawn = make("b", {}, number, unit);
    const colon = make("i");
    count.append(before, colon, drawn, after);
    const write = (pixels) => {
      const none = !changes();
      colon.textContent = none ? "" : ": ";
      before.textContent = none ? "" : spoken();
      number.textContent = none ? "0" : comma(pixels);
      unit.textContent = none ? "" : " pixels";
      after.classList.toggle("cells-none", none);
      after.textContent = none ? ` of ${comma(layout.size[0] * layout.size[1])} pixels drawn again` : `, ${share(pixels)}`;
    };
    /** The number on its way from what it said to what it has to say. */
    const way = { from: 0, to: 0, shown: 0 };
    const roll = window.Motion?.createSpring(1, {
      spring: "panel",
      precision: 0.002,
      onUpdate: (p) => write((way.shown = way.from + (way.to - way.from) * p)),
    });
    let quiet = 0;
    function tell(atOnce) {
      if (!layout) return;
      const pixels = cost();
      Object.assign(way, { from: way.shown, to: pixels });
      if (!roll) write(pixels);
      else if (atOnce) roll.jump(1);
      else {
        roll.jump(0);
        roll.set(1);
      }
      clearTimeout(quiet);
      if (changes()) quiet = setTimeout(() => (said.textContent = `${spoken()} drew ${comma(cost())} pixels, ${share(cost())}`), 900);
    }

    // ---- The stitches around what was drawn

    const needle = thread.getContext("2d");
    const flashes = [];
    let frame = 0;
    let gold = "";
    let shade = "";
    let glow = 0;

    /** A running stitch around a box, `sewn` of it, as a hand sews: no two stitches lie quite alike. */
    function stitch(x, y, w, h, sewn, size) {
      const corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]];
      let left = (w + h) * 2 * sewn;
      const lines = new Path2D();
      for (let side = 0; side < 4 && left > 0; side++) {
        const [[ax, ay], [bx, by]] = [corners[side], corners[side + 1]];
        const long = Math.hypot(bx - ax, by - ay);
        const n = Math.max(1, Math.round(long / (11 * size)));
        const [ux, uy, step] = [(bx - ax) / long, (by - ay) / long, long / n];
        for (let k = 0; k < n; k++) {
          const a = step * (k + 0.19);
          if (a > left) break;
          const b = Math.min(step * (k + 0.81), left);
          const lean = ((k + side) % 2 ? 0.35 : -0.35) * size;
          lines.moveTo(ax + ux * a - uy * lean, ay + uy * a + ux * lean);
          lines.lineTo(ax + ux * b + uy * lean, ay + uy * b - ux * lean);
        }
        left -= long;
      }
      needle.lineCap = "round";
      needle.strokeStyle = shade;
      needle.lineWidth = 3 * size;
      needle.stroke(lines);
      needle.strokeStyle = gold;
      needle.lineWidth = 1.9 * size;
      needle.stroke(lines);
    }

    function paint(now = performance.now()) {
      needle.clearRect(0, 0, thread.width, thread.height);
      const k = thread.width / layout.size[0];
      const size = thread.width / table.clientWidth;
      for (const flash of flashes) {
        const age = still.matches ? HELD : now - flash.at;
        const [x, y, w, h] = flash.box.map((v) => v * k);
        const inset = flash.isWhole ? 4 * size : 0;
        const left = age < HELD ? 1 : Math.max(0, 1 - (age - HELD) / (GONE - HELD));
        needle.globalAlpha = (flash.isWhole ? 0.5 : 1) * glow * Math.max(0, 1 - age / GONE) ** 2;
        needle.fillStyle = gold;
        needle.fillRect(x, y, w, h);
        needle.globalAlpha = left * left * (3 - 2 * left);
        stitch(x + inset, y + inset, w - 2 * inset, h - 2 * inset, Math.min(1, (age + 16) / SEWN), size);
      }
      needle.globalAlpha = 1;
    }

    function tick(now) {
      while (flashes.length && now - flashes[0].at >= GONE) flashes.shift();
      paint(now);
      frame = flashes.length ? requestAnimationFrame(tick) : 0;
    }

    function flash(i) {
      const box = isWhole ? [0, 0, ...layout.size] : layout.cells[i].drawn;
      const before = flashes.findIndex((f) => f.box === box || (isWhole && f.isWhole));
      const again = before >= 0 ? flashes.splice(before, 1)[0] : null;
      const now = performance.now();
      // The whole table keeps its seam while cell after cell changes, instead of blinking.
      flashes.push({ box, isWhole, at: again && isWhole ? Math.max(again.at, now - SEWN) : now });
      if (still.matches) {
        paint();
        clearTimeout(flash.off);
        flash.off = setTimeout(() => ((flashes.length = 0), paint()), GONE);
      } else if (!frame) frame = requestAnimationFrame(tick);
    }

    // ---- What a hand does

    function change(i) {
      changed[i] ^= 1;
      times[i]++;
      copy(i);
      name(i);
      flash(i);
      tell();
    }

    let here = 0;
    const stand = (i, focus) => {
      buttons[here].tabIndex = -1;
      buttons[(here = i)].tabIndex = 0;
      if (focus) buttons[i].focus();
    };

    /** The cell at a place in the window, or -1. */
    const at = (x, y) => {
      const box = table.getBoundingClientRect();
      const [px, py] = [((x - box.left) / box.width) * layout.size[0], ((y - box.top) / box.height) * layout.size[1]];
      return layout.cells.findIndex(({ at: [cx, cy, w, h] }) => px >= cx && px < cx + w && py >= cy && py < cy + h);
    };

    let hand = null;
    const sweep = (x, y) => {
      // A quick hand skips places between two events, and the cells there change too.
      const steps = Math.max(1, Math.ceil(Math.hypot(x - hand.x, y - hand.y) / 6));
      for (let s = 1; s <= steps; s++) {
        const i = at(hand.x + ((x - hand.x) * s) / steps, hand.y + ((y - hand.y) * s) / steps);
        if (i !== hand.cell && i >= 0) {
          change(i);
          stand(i);
        }
        hand.cell = i;
      }
      [hand.x, hand.y] = [x, y];
    };
    const begin = () => {
      hand.began = true;
      table.classList.add("cells-sweeping");
      table.setPointerCapture(hand.id);
      hand.cell = at(hand.x, hand.y);
      if (hand.cell < 0) return;
      change(hand.cell);
      stand(hand.cell);
    };
    table.addEventListener("pointerdown", (event) => {
      if (hand || event.button !== 0 || !layout) return;
      hand = { id: event.pointerId, x: event.clientX, y: event.clientY, cell: -1, began: false };
      // A finger may be about to scroll the page. It has to go sideways, or to leave again.
      if (event.pointerType !== "touch") begin();
    });
    table.addEventListener("pointermove", (event) => {
      if (hand?.id !== event.pointerId) return;
      if (!hand.began) {
        const [dx, dy] = [Math.abs(event.clientX - hand.x), Math.abs(event.clientY - hand.y)];
        if (dx < 5 || dx < dy) return;
        begin();
      }
      for (const point of event.getCoalescedEvents?.() ?? [event]) sweep(point.clientX, point.clientY);
      sweep(event.clientX, event.clientY);
    });
    const end = (event) => {
      // A button that a finger pressed loses the pointer to the table when a sweep begins.
      if (hand?.id !== event.pointerId || (event.type === "lostpointercapture" && event.target !== table)) return;
      if (!hand.began && event.type === "pointerup") begin();
      hand = null;
      table.classList.remove("cells-sweeping");
    };
    for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) table.addEventListener(type, end);
    // A press of a key, or of a program that reads the page aloud: a pointer has been heard already.
    table.addEventListener("click", (event) => {
      const i = buttons.indexOf(event.target);
      if (i >= 0 && event.detail === 0) change(i);
    });
    table.addEventListener("focusin", (event) => stand(Math.max(0, buttons.indexOf(event.target))));
    table.addEventListener("keydown", (event) => {
      const [row, column] = [Math.floor(here / across), here % across];
      const to = {
        ArrowLeft: [row, column - 1],
        ArrowRight: [row, column + 1],
        ArrowUp: [row - 1, column],
        ArrowDown: [row + 1, column],
        Home: [event.ctrlKey ? 0 : row, 0],
        End: [event.ctrlKey ? many / across - 1 : row, across - 1],
      }[event.key];
      if (!to || event.altKey || event.metaKey) return;
      event.preventDefault();
      const [r, c] = to;
      if (r < 0 || c < 0 || c >= across || r >= many / across) return;
      stand(r * across + c, true);
      // With Shift the keys sweep, as a pressed pointer does.
      if (event.shiftKey) change(here);
    });

    // ---- The switch

    const slide = window.Motion?.createSpring(0, { spring: "snap", onUpdate: (p) => lay(p) });
    let ends = [[0, 0], [0, 0]];
    const lay = (p) => {
      const mix = (a, b) => a + (b - a) * p;
      mark.style.transform = `translateX(${mix(ends[0][0], ends[1][0])}px)`;
      mark.style.width = `${mix(ends[0][1], ends[1][1])}px`;
    };
    /** As many whole stitches as fit under the label, a little closer or further apart. */
    const stitches = () => {
      const room = ends[Number(isWhole)][1] + 3.5;
      mark.style.maskSize = mark.style.webkitMaskSize = `${room / Math.round(room / 12)}px 3px`;
    };
    const measure = () => {
      ends = [part, whole].map(({ label }) => [label.offsetLeft, label.offsetWidth]);
      stitches();
      lay(slide ? slide.value : Number(isWhole));
    };
    choice.addEventListener("change", () => {
      isWhole = whole.input.checked;
      stitches();
      if (slide) slide.set(Number(isWhole));
      else lay(Number(isWhole));
      tell();
    });

    // ---- The page around it

    const colours = () => {
      const probe = getComputedStyle(root);
      const colour = (name) => probe.getPropertyValue(name).trim();
      const dark = probe.colorScheme.includes("dark");
      gold = colour("--gold");
      // The side of a stitch that is turned away from the light.
      shade = `color-mix(in srgb, ${gold} 72%, ${colour(dark ? "--page" : "--ink")})`;
      // The gold colours what is under it, and leaves the letters as they are.
      thread.style.mixBlendMode = dark ? "normal" : "multiply";
      glow = dark ? 0.15 : 0.42;
    };
    colours();
    await dress();
    root.querySelectorAll(":scope > img").forEach((img) => img.remove());
    root.append(make("div", { className: "cells-toy" }, bar, table, said));
    new ResizeObserver(() => {
      const dense = Math.min(3, devicePixelRatio || 1);
      const [w, h] = [Math.round(table.clientWidth * dense), Math.round(table.clientHeight * dense)];
      if (w && (thread.width !== w || thread.height !== h)) [thread.width, thread.height] = [w, h];
      measure();
      again();
      if (flashes.length) paint();
    }).observe(table);
    document.fonts?.ready.then(measure);
    document.addEventListener("tone", () => {
      colours();
      again();
    });
  }

  const near = new IntersectionObserver(
    (seen) => {
      for (const { isIntersecting, target } of seen) {
        if (!isIntersecting) continue;
        near.unobserve(target);
        // Without its files the toy stays the picture that the page holds.
        start(target).catch((error) => console.warn("cells:", error));
      }
    },
    { rootMargin: "500px" },
  );
  document.querySelectorAll('[data-toy="cells"]').forEach((root) => near.observe(root));
})();
