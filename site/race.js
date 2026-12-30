// The toy "the race": a table of measurements as cloth on looms, one loom for each program.
// The warp lies there, and the weft is laid in, thread after thread, as far as the number goes.
//
// The page provides:
//   <div data-toy="race"> the table of the measurements </div>
// - The table has the programs in its first row and one measure in each row after it. The
//   numbers are read from its cells: "185 ms", or "0.20–0.61 ms" for a range. The first
//   program is the one that is woven in blue and gold. A row may say of itself what it
//   measures, in `data-about` of its first cell.
// - The table stays in the page for programs that read it aloud, and it is what is there
//   without the script.
// - race.css, and motion.js before this script. Without motion.js the cloth is there at once.
// - The event `tone` on `document` when the colours of the page change.
(() => {
  /** What the tabs say of a measure, found by the words of its row. */
  const MEASURES = [
    [/start/i, "Start", "From the start of the program to its first frame, slowed down ten times."],
    [/cpu/i, "CPU time", "For one frame. The close weave ends at the lightest of nine scenes, the open one at the heaviest."],
    [/memory/i, "Memory", "Private memory of a program that has nothing to do."],
    [/file/i, "Program", "Size of the program file."],
  ];
  /** How much slower than it was measured a race runs. */
  const SLOWER = 10;
  /** Between two threads, in CSS pixels. A screen with few pixels cannot show the finer one. */
  const pitch = (dense) => (dense < 1.5 ? 3 : 2.5);
  /** How many of the last weft threads still lie loose while the cloth grows. */
  const LOOSE = 9;
  /** In the open part of a range only one weft of this many is there. */
  const OPEN = 3;
  /** How much longer a loom is than its longest cloth. */
  const SPARE = 1.03;

  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const make = (tag, props = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children);
    return e;
  };
  /** A number from 0 to 1 that is always the same for the same thread. */
  const chance = (n) => {
    const v = Math.sin(n * 127.1 + 11.7) * 43758.5453;
    return v - Math.floor(v);
  };

  // ---- Colours

  const probe = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgb = (colour) => {
    probe.fillStyle = colour;
    probe.fillRect(0, 0, 1, 1);
    return [...probe.getImageData(0, 0, 1, 1).data].slice(0, 3);
  };
  const mix = (a, b, share) => a.map((v, i) => v + (b[i] - v) * share);
  /** A thread of a colour: itself, in its own shade, and where the light falls on it. */
  const thread = (base, dark, light) => ({ base, deep: mix(base.map((v) => v * 0.5), dark, 0.12), lit: mix(base, light, 0.8) });

  /** The colours of the cloth that the toy lies on. */
  function dyes(root) {
    const style = getComputedStyle(root);
    const [page, ink, soft, line, warp, gold] = ["--page", "--ink", "--soft", "--line", "--warp", "--gold"].map((name) => rgb(style.getPropertyValue(name)));
    const [dark, light] = style.colorScheme.includes("dark") ? [page, ink] : [ink, page];
    return {
      own: { warp: thread(warp, dark, light), weft: thread(gold, dark, light) },
      other: { warp: thread(mix(line, soft, 0.42), dark, light), weft: thread(mix(line, soft, 0.16), dark, light) },
    };
  }

  // ---- One loom

  /** Draws the cloth on `canvas`. Only what changed since the last time is drawn again. */
  function loom(canvas, seed) {
    const c = canvas.getContext("2d");
    let [w, h, dense, threads, edge, P] = [0, 0, 1, 0, 0, 0];
    let [waves, folds, slacks, hues, thicks, tints] = [];
    let dye;
    /** What the canvas holds: the weft threads up to the end of the close part and of the open one, and how loose the last lie. */
    let has = null;

    /** The pixels from column `x0` to `x1` of a cloth with `laid` weft threads, which is open after `tight` of them. */
    function weave(x0, x1, { tight, laid, loose }) {
      x0 = Math.max(0, Math.floor(x0));
      x1 = Math.min(w, Math.ceil(x1));
      if (x1 <= x0) return;
      const image = c.createImageData(x1 - x0, h);
      const out = image.data;
      const firstLoose = Math.max(0, laid - LOOSE - 4);
      let [r, g, b, a] = [0, 0, 0, 0];
      /** Lays a piece of a thread over what is there: `cross` is the place across it, from -1 to 1. */
      const put = ({ base, deep, lit }, cross, slope, lift, along, fold, tone, radius, alpha) => {
        const nz = Math.sqrt(Math.max(0, 1 - cross * cross));
        const twist = 0.07 * Math.sin((along / dense) * 1.9 + cross * 2.2);
        const light = Math.max(0, 0.8 * nz - 0.42 * cross - 0.3 * slope);
        const part = Math.min(1, (0.3 + 0.92 * light + twist) * (0.6 + 0.4 * lift) * (1 + 0.34 * fold) * tone);
        const shine = Math.max(0, nz * (1 - Math.abs(slope + 0.25)) - 0.5) * lift * (0.35 + 0.95 * Math.max(0, fold));
        const cover = alpha * Math.min(1, Math.max(0, (1 - Math.abs(cross)) * radius * P + 0.35));
        const left = 1 - cover;
        r = r * left + (deep[0] + (base[0] - deep[0]) * part + (lit[0] - base[0]) * shine) * cover;
        g = g * left + (deep[1] + (base[1] - deep[1]) * part + (lit[1] - base[1]) * shine) * cover;
        b = b * left + (deep[2] + (base[2] - deep[2]) * part + (lit[2] - base[2]) * shine) * cover;
        a = a * left + cover;
      };
      for (let y = 0; y < h; y++) {
        const down = (y + 0.5 - edge) / (threads * P);
        const arc = 1 - (2 * down - 1) ** 2;
        // The last thread lies in a bow until it is beaten into the cloth.
        const bow = loose * (1.5 + 1.6 * arc);
        const fell = (laid + bow) * P;
        /** Where the middle of a weft thread lies. The last ones are further and further apart. */
        const lies = (k) => (k + 0.5 + bow * Math.max(0, (k - laid + 1 + LOOSE) / LOOSE) ** 2) * P;
        let near = firstLoose;
        let [here, next] = [lies(near), lies(near + 1)];
        // The folds are waves along the cloth, each moved a little from row to row.
        const [s1, c1, s2, c2, s3, c3] = [down * 1.3, down * -1.9, down * -0.9].flatMap((v) => [Math.sin(v), Math.cos(v)]);
        for (let x = x0; x < x1; x++) {
          const px = x + 0.5;
          const v = (y + 0.5 - edge - waves[x]) / P;
          const inside = v >= 0 && v < threads;
          const wovenHere = px < fell && laid > 0;
          if (!inside && !wovenHere) continue;
          const i = Math.floor(v);

          // The weft thread that is nearest.
          let j = Math.floor(px / P);
          let fu = px / P - j - 0.5;
          if (loose > 0 && j > laid - LOOSE - 3) {
            while (near < laid - 1 && 2 * px > here + next) [here, next] = [next, lies(++near + 1)];
            j = near;
            fu = laid ? (px - here) / P : 1e9;
          }
          const isOpen = j >= tight;
          let there = j < laid && Math.abs(fu) < 0.5;
          let pick = j;
          if (isOpen && there) {
            pick = tight + Math.floor((j - tight) / OPEN);
            there = (j - tight) % OPEN === OPEN - 1;
          }
          const isCloth = wovenHere && j < laid;
          // How the cloth hangs: where the blue is turned to the light, the gold is turned away.
          const f = x * 6;
          const turn = 0.66 * (folds[f] * c1 + folds[f + 1] * s1) + 0.34 * (folds[f + 2] * c2 + folds[f + 3] * s2);
          const hang = 1 + 0.16 * (folds[f + 4] * c3 + folds[f + 5] * s3);
          r = g = b = a = 0;
          if (inside) {
            const over = (i + pick) % 2 === 0 ? 1 : -1;
            const warp = () => layWarp(px, v, i, isCloth, isOpen, over, fu, turn, hang, fell, loose, put);
            if (over < 0 || !there) warp();
            if (there) {
              const thick = (0.45 - 0.07 * turn) * thicks[pick];
              const cross = (fu - 0.04 * Math.sin(y / (dense * 9) + pick * 2.1)) / thick;
              const fv = v - i - 0.5;
              const lift = 0.5 - 0.5 * over * Math.cos(Math.PI * fv);
              if (Math.abs(cross) < 1.15) put(dye.weft, cross, over * Math.sin(Math.PI * fv) * 0.9, lift, y, -turn, tints[pick] * hang, thick, 1);
              if (over > 0) warp();
            }
          } else if (isCloth && !isOpen) {
            // At the edges each weft thread turns round the last warp and comes back.
            const top = v < 0;
            const first = top ? 2 * Math.floor(px / (2 * P)) : 2 * Math.floor((px / P - 1) / 2) + 1;
            if (first >= 0 && first + 1 < Math.min(laid, tight) && !(loose > 0 && first > laid - LOOSE - 3)) {
              const far = Math.hypot(px / P - first - 1, (top ? v : v - threads) * 1.5);
              const cross = (far - 0.5) / 0.3;
              if (Math.abs(cross) < 1.15) put(dye.weft, cross, 0, 0.7, px, -turn, hang, 0.3, 1);
            }
          }
          if (a > 0) {
            const at = (y * (x1 - x0) + x - x0) * 4;
            out[at] = r / a;
            out[at + 1] = g / a;
            out[at + 2] = b / a;
            out[at + 3] = a * 255;
          }
        }
      }
      c.putImageData(image, x0, 0);
    }

    /** The warp thread `i` at one place: under or over the weft, and thin where nothing holds it yet. */
    function layWarp(px, v, i, isCloth, isOpen, over, fu, turn, hang, fell, loose, put) {
      if (!isCloth && i % 2) return;
      /** How far the warp has left the cloth here, from 0 to 1. */
      const free = Math.max(0, 1 - (fell - px) / (LOOSE * P));
      const bare = isCloth ? loose * free * Math.sqrt(free) : 1;
      const sway = 0.05 * Math.sin(px / (dense * 23) + i * 1.7 + seed);
      const full = isOpen ? 0.3 : (0.42 + 0.06 * turn) * slacks[i + 2];
      const thick = full + (0.17 - full) * bare;
      const cross = (v - i - 0.5 - sway) / thick;
      if (Math.abs(cross) >= 1.15) return;
      const wave = Math.cos(Math.PI * Math.max(-0.5, Math.min(0.5, fu)));
      const lift = isCloth ? 0.5 + 0.5 * over * wave : 0.6;
      const slope = isCloth ? -over * Math.sin(Math.PI * fu) * 0.9 : 0;
      put(dye.warp, cross, slope, lift, px, isCloth ? turn : 0, hues[i + 2] * hang, thick, 1 - (i % 2 ? 1 : 0.4) * bare);
    }

    return {
      get wide() {
        return w;
      },
      /** Takes the size that the page gives it. All of it is drawn the next time. */
      fit(colours) {
        dense = Math.min(3, devicePixelRatio || 1);
        const [cw, ch] = [canvas.clientWidth, canvas.clientHeight];
        [w, h] = [Math.round(cw * dense), Math.round(ch * dense)];
        [canvas.width, canvas.height] = [w, h];
        P = pitch(dense) * dense;
        threads = Math.floor((ch - 6) / pitch(dense) / 2) * 2 - 1;
        edge = (h - threads * P) / 2;
        // No cloth lies quite straight, and no two threads are the same.
        waves = Float32Array.from({ length: w }, (_, x) => dense * (Math.sin(x / (dense * 83) + seed * 3) + 0.5 * Math.sin(x / (dense * 31) + seed)));
        slacks = Float32Array.from({ length: threads + 4 }, (_, i) => 0.94 + 0.12 * chance(i + seed * 31));
        hues = Float32Array.from({ length: threads + 4 }, (_, i) => 0.94 + 0.12 * chance(i * 3.7 + seed));
        const picks = { length: Math.ceil(w / P) + 1 };
        thicks = Float32Array.from(picks, (_, j) => 0.95 + 0.1 * chance(j + seed * 17));
        tints = Float32Array.from(picks, (_, j) => 0.95 + 0.1 * chance(j * 1.9 + seed));
        folds = new Float32Array(w * 6);
        for (let x = 0; x < w; x++) {
          const at = (x + 0.5) / dense;
          [at / 37 + seed, at / 15.1 + seed * 2.3, at / 61 + seed * 1.7].forEach((v, i) => folds.set([Math.sin(v), Math.cos(v)], x * 6 + i * 2));
        }
        dye = colours;
        has = null;
      },
      /** Shows the cloth as far as `close` and `end`, in pixels of the canvas. */
      show(close, end, loose) {
        if (!w) return;
        const next = { tight: Math.round(close / P), laid: Math.round(end / P), loose };
        if (!has) weave(0, w, next);
        else if (has.tight !== next.tight || has.laid !== next.laid || has.loose !== loose) {
          const isRange = has.tight !== has.laid || next.tight !== next.laid;
          const from = Math.min(isRange ? Math.min(has.tight, next.tight) - OPEN : Infinity, Math.min(has.laid, next.laid) - LOOSE - 4);
          weave(from * P, (Math.max(has.laid, next.laid) + 4) * P, next);
        }
        has = next;
      },
    };
  }

  // ---- The toy

  function start(root) {
    const source = root.querySelector("table");
    const [head, ...body] = [...source.rows].map((row) => [...row.cells].map((cell) => cell.textContent.trim()));
    const programs = head.slice(1);
    const measures = body.map(([row, ...cells], i) => {
      const own = source.rows[i + 1].cells[0].dataset.about;
      const [, name, about] = (own ? null : MEASURES.find(([found]) => found.test(row))) ?? [null, row, own ?? ""];
      const values = cells.map((text) => {
        const [, low, high, unit] = text.match(/([\d.]+)(?:\s*[–-]\s*([\d.]+))?\s*(.*)/);
        return { text, unit, low: Number(low), high: Number(high ?? low) };
      });
      return { name, about, values, most: Math.max(...values.map((v) => v.high)), isTime: name === "Start" };
    });

    const id = `race-${(start.count = (start.count ?? 0) + 1)}`;
    const tabs = measures.map(({ name }, i) => {
      const tab = make("button", { type: "button", id: `${id}-tab-${i}`, textContent: name, tabIndex: i ? -1 : 0 });
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-controls", id);
      return tab;
    });
    const mark = make("i", { className: "race-mark" });
    const list = make("div", { className: "race-tabs" }, ...tabs, mark);
    list.setAttribute("role", "tablist");
    list.setAttribute("aria-label", "Measure");
    const again = make("button", { type: "button", className: "race-again", textContent: "Race again" });
    const words = make("span");
    const about = make("p", { className: "race-about" }, words, " ", make("b", { textContent: "Less is better." }));
    const lanes = programs.map((name, i) => {
      const canvas = make("canvas", { className: "race-loom" });
      canvas.setAttribute("aria-hidden", "true");
      const value = make("span", { className: "race-value" });
      const lane = make("div", { className: "race-lane" }, make("span", { className: "race-name", textContent: name }), canvas, value);
      return { lane, canvas, value, loom: loom(canvas, i * 2.4 + 0.7), low: 0, high: 0, loose: 0, springs: [] };
    });
    const panel = make("div", { className: "race-lanes", id }, ...lanes.map(({ lane }) => lane));
    panel.setAttribute("role", "tabpanel");

    let now = 0;
    /** The time at which the race began, or 0. */
    let began = 0;
    let frame = 0;
    let waits = 0;

    // Lengths are shares of the loom, so that they hold when its width changes.
    const share = (value) => value / (measures[now].most * SPARE);
    const draw = (l) => l.loom.show(l.low * l.loom.wide, l.high * l.loom.wide, l.loose);
    const done = (l, i) => {
      l.lane.classList.add("race-done");
      l.value.textContent = measures[now].values[i].text;
    };
    const stop = () => {
      cancelAnimationFrame(frame);
      clearTimeout(waits);
      began = frame = waits = 0;
      for (const l of lanes) l.springs.forEach((spring) => spring.stop());
    };
    /** The cloths go to their lengths by springs, from wherever they are. */
    const settle = (lengths, response) => {
      lanes.forEach((l, i) => {
        const [low, high] = lengths[i];
        if (!window.Motion || still.matches) {
          [l.low, l.high, l.loose] = [low, high, 0];
          return draw(l);
        }
        const [lowFrom, highFrom] = [l.low, l.high];
        const spring = Motion.createSpring(0, {
          spring: { response, bounce: 0 },
          precision: 0.0008,
          onUpdate: (p) => {
            l.low = lowFrom + (low - lowFrom) * p;
            l.high = highFrom + (high - highFrom) * p;
            l.loose = p === 1 ? 0 : Math.min(1, 6 * (1 - p));
            draw(l);
          },
        });
        l.springs = [spring];
        spring.set(1);
      });
    };
    const finish = () => {
      stop();
      const { values } = measures[now];
      lanes.forEach((l, i) => {
        [l.low, l.high, l.loose] = [share(values[i].low), share(values[i].high), 0];
        done(l, i);
        draw(l);
      });
    };

    function tick(time) {
      const { values } = measures[now];
      const passed = (time - began) / SLOWER;
      let running = 0;
      lanes.forEach((l, i) => {
        const whole = values[i].high;
        const at = Math.max(0, Math.min(whole, passed));
        // Once the thread is cut, the last ones are beaten into the cloth.
        const beaten = Math.max(0, (passed - whole) * SLOWER) / 220;
        if (beaten >= 1 && l.loose === 0) return;
        running++;
        l.loose = passed < whole ? 1 : Math.max(0, 1 - beaten) ** 2;
        l.low = l.high = still.matches ? (passed >= whole ? share(whole) : 0) : share(at);
        if (still.matches) l.loose = 0;
        draw(l);
        if (passed >= whole) done(l, i);
        else l.value.textContent = `${Math.floor(at)} ${values[i].unit}`;
      });
      if (running) frame = requestAnimationFrame(tick);
      else began = frame = 0;
    }
    function race() {
      stop();
      const { values } = measures[now];
      lanes.forEach((l, i) => {
        l.lane.classList.remove("race-done");
        l.value.textContent = `0 ${values[i].unit}`;
      });
      const isWoven = lanes.some((l) => l.high > 0);
      settle(lanes.map(() => [0, 0]), 0.3);
      waits = setTimeout(() => {
        lanes.forEach((l) => {
          l.springs.forEach((spring) => spring.stop());
          l.loose = 1;
        });
        began = performance.now();
        frame = requestAnimationFrame(tick);
      }, isWoven ? 420 : 160);
    }

    /** A measure that is no time is not raced: its cloths grow together. */
    function show() {
      stop();
      lanes.forEach(done);
      settle(measures[now].values.map((v) => [share(v.low), share(v.high)]), 0.6);
    }

    // ---- The tabs

    let ends = tabs.map(() => [0, 0]);
    const lay = (x, width) => {
      mark.style.transform = `translateX(${x}px)`;
      mark.style.width = `${width}px`;
    };
    const slide = ["x", "width"].map(() => window.Motion?.createSpring(0, { spring: "snap", onUpdate: () => lay(slide[0].value, slide[1].value) }));
    const underline = (atOnce) => {
      ends = tabs.map((tab) => [tab.offsetLeft, tab.offsetWidth]);
      // As many whole stitches as fit, a little closer or further apart.
      const room = ends[now][1] + 3.5;
      mark.style.maskSize = mark.style.webkitMaskSize = `${room / Math.round(room / 12)}px 3px`;
      if (!slide[0]) lay(...ends[now]);
      else slide.forEach((spring, i) => (atOnce ? spring.jump(ends[now][i]) : spring.set(ends[now][i])));
    };
    const choose = (next, isFirst) => {
      now = next;
      tabs.forEach((tab, i) => {
        tab.setAttribute("aria-selected", String(i === now));
        tab.tabIndex = i === now ? 0 : -1;
      });
      panel.setAttribute("aria-labelledby", tabs[now].id);
      words.textContent = measures[now].about;
      again.classList.toggle("race-away", !measures[now].isTime);
      underline(isFirst);
      if (isFirst) return;
      if (measures[now].isTime) race();
      else show();
    };
    list.addEventListener("click", (event) => {
      const next = tabs.indexOf(event.target);
      if (next >= 0 && next !== now) choose(next);
    });
    list.addEventListener("keydown", (event) => {
      const last = tabs.length - 1;
      const next = { ArrowRight: now === last ? 0 : now + 1, ArrowLeft: now ? now - 1 : last, Home: 0, End: last }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      tabs[next].focus();
      if (next !== now) choose(next);
    });
    again.addEventListener("click", race);

    // ---- The page around it

    // The table is there to be read aloud, not to be scrolled: the keys pass it by.
    root.querySelectorAll("[tabindex]").forEach((child) => child.removeAttribute("tabindex"));
    [...root.children].forEach((child) => child.classList.add("race-unseen"));
    root.prepend(make("div", { className: "race-toy" }, list, about, panel, again));
    const dress = () => {
      const { own, other } = dyes(root);
      lanes.forEach((l, i) => {
        l.loom.fit(i ? other : own);
        draw(l);
      });
    };
    choose(0, true);
    lanes.forEach((l, i) => (l.value.textContent = `0 ${measures[0].values[i].unit}`));
    dress();
    let width = root.clientWidth;
    new ResizeObserver(() => {
      underline(true);
      if (root.clientWidth === width) return;
      width = root.clientWidth;
      dress();
    }).observe(root);
    document.fonts?.ready.then(() => underline(true));
    document.addEventListener("tone", dress);

    let isFresh = true;
    new IntersectionObserver(
      ([{ isIntersecting, intersectionRatio }]) => {
        if (isFresh && intersectionRatio >= 0.6) {
          isFresh = false;
          if (measures[now].isTime) race();
          else show();
        } else if (!isIntersecting && (began || waits)) finish();
      },
      { threshold: [0, 0.6] },
    ).observe(panel);
  }

  const near = new IntersectionObserver(
    (seen) => {
      for (const { isIntersecting, target } of seen) {
        if (!isIntersecting) continue;
        near.unobserve(target);
        start(target);
      }
    },
    { rootMargin: "400px" },
  );
  document.querySelectorAll('[data-toy="race"]').forEach((root) => near.observe(root));
})();
