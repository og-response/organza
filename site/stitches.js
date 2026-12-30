// The toy "one stitch for each frame": a needle for each program sews for two seconds, at the rate at which that
// program drew. It moves only when a frame came, so a visitor sees the wait and does not have to picture it.
//
// The page provides:
//   <script type="application/json" id="results"> the measurements, as site/results.mjs reads them </script>
//   <div data-toy="stitches" data-against="GPUI" data-place="Linux, no GPU" data-scene="Trading: scroll"> a table </div>
// - The table is what is there without the script.
// - motion.js and choice.js before this script, results.css.
(() => {
  /** For how long the needles sew. The seam of each second is a row of its own. */
  const SECONDS = 2;
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const make = (tag, props = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children);
    return e;
  };

  function start(root) {
    const { scenes, sets } = JSON.parse(document.getElementById("results").textContent);
    const sewn = sets.filter((set) => set.measures.some((m) => m.name === "Frames"));
    const framesOf = (set) => set.measures.find((m) => m.name === "Frames");

    let scene = Math.max(0, scenes.indexOf(root.dataset.scene));
    let set = sewn[0];
    const places = () => sewn.filter((s) => s.against === against.value).map((s) => s.place);
    const pick = () => {
      set = sewn.find((s) => s.against === against.value && s.place === place.value);
      show();
      sew();
    };
    const against = choice("Against", () => {
      place.set(places());
      pick();
    });
    const place = choice("Computer", pick);
    const page = make("select", { className: "pick" }, ...scenes.map((name, i) => make("option", { value: i, textContent: name, selected: i === scene })));
    page.addEventListener("change", () => {
      scene = Number(page.value);
      show();
      sew();
    });
    const again = make("button", { type: "button", className: "race-again", textContent: "Sew again" });
    again.addEventListener("click", () => sew());
    const about = make("p", { className: "results-about" });
    const lanes = [0, 1, 2].map((i) => {
      const canvas = make("canvas");
      canvas.setAttribute("aria-hidden", "true");
      const [name, value] = [make("b"), make("span")];
      const lane = make("div", { className: "seam-lane" }, make("p", {}, name, value), canvas);
      return { i, lane, name, value, canvas, c: canvas.getContext("2d"), fps: 0, drawn: -1 };
    });
    const list = make("div", { className: "seam-lanes" }, ...lanes.map((l) => l.lane));
    root.replaceChildren(make("div", { className: "choices" }, against.element, place.element, make("label", { className: "choice" }, make("span", { className: "choice-label", textContent: "Page" }), page), again), list, about);

    // ---- The thread

    let dye = {};
    const dress = () => {
      const style = getComputedStyle(root);
      dye = Object.fromEntries(["ink", "soft", "gold", "page", "line"].map((name) => [name, style.getPropertyValue(`--${name}`).trim()]));
      for (const l of lanes) {
        const dense = Math.min(3, devicePixelRatio || 1);
        const [w, h] = [l.canvas.clientWidth, l.canvas.clientHeight];
        if (!w) continue;
        [l.canvas.width, l.canvas.height] = [Math.round(w * dense), Math.round(h * dense)];
        l.c.setTransform(dense, 0, 0, dense, 0, 0);
        Object.assign(l, { w, h, drawn: -1 });
        draw(l, time);
      }
    };

    /** Where the needle comes out after `n` frames: the row, and how far along it. */
    const comesOut = (l, n) => {
      const seconds = Math.min(SECONDS, n / l.fps);
      const row = Math.min(SECONDS - 1, Math.floor(seconds + 1e-9));
      return [row, seconds - row];
    };
    const NEEDLE = 46;
    function draw(l, seconds) {
      if (!l.w || !l.fps) return;
      const n = Math.min(Math.round(l.fps * SECONDS), Math.floor(seconds * l.fps + 1e-6));
      if (n === l.drawn) return;
      l.drawn = n;
      const { c, w, h } = l;
      const span = w - NEEDLE - 4;
      const step = span / l.fps;
      const thick = Math.min(l.i ? 5 : 6, Math.max(1.4, step * 0.42));
      const y = (row) => (h / SECONDS) * (row + 0.3);
      c.clearRect(0, 0, w, h);
      c.lineCap = "round";
      const colour = l.i ? dye.soft : dye.gold;
      for (let k = 0; k < n; k++) {
        const [row, from] = comesOut(l, k);
        const x = 3 + from * span;
        const long = Math.max(0.6, Math.min(step * 0.7, span - from * span) - thick);
        // A long stitch hangs: nothing holds it to the cloth on the way.
        const sag = Math.max(0, Math.min(h / SECONDS / 2.6, (step - 24) * 0.14));
        const line = (dy, width, style, alpha) => {
          c.globalAlpha = alpha;
          c.strokeStyle = style;
          c.lineWidth = width;
          c.beginPath();
          c.moveTo(x + thick / 2, y(row) + dy);
          c.quadraticCurveTo(x + thick / 2 + long / 2, y(row) + dy + sag * 2, x + thick / 2 + long, y(row) + dy);
          c.stroke();
        };
        if (thick > 2.4) line(1.6, thick, "#000", 0.28);
        line(0, thick, colour, 1);
        if (thick > 2.4) line(-thick * 0.2, thick * 0.24, "#fff", 0.5);
      }
      c.globalAlpha = 1;
      // The needle stands where the last frame left it.
      const [row, along] = comesOut(l, n);
      const [x, at] = [3 + along * span, y(row)];
      c.fillStyle = dye.ink;
      c.beginPath();
      c.moveTo(x + 1, at - 2.4);
      c.quadraticCurveTo(x + NEEDLE * 0.7, at - 2.2, x + NEEDLE, at);
      c.quadraticCurveTo(x + NEEDLE * 0.7, at + 2.2, x + 1, at + 2.4);
      c.arc(x + 1, at, 2.4, Math.PI / 2, -Math.PI / 2);
      c.fill();
      c.fillStyle = dye.page;
      c.fillRect(x + 3, at - 0.7, 8, 1.4);
    }

    let [time, began, frame] = [SECONDS, 0, 0];
    const tick = (now) => {
      time = Math.min(SECONDS, Math.max(0, (now - began) / 1000));
      for (const l of lanes) draw(l, time);
      frame = time < SECONDS ? requestAnimationFrame(tick) : 0;
    };
    function sew() {
      cancelAnimationFrame(frame);
      for (const l of lanes) l.drawn = -1;
      if (still.matches) {
        time = SECONDS;
        for (const l of lanes) draw(l, time);
        return;
      }
      time = 0;
      began = performance.now() + 120;
      frame = requestAnimationFrame(tick);
    }
    function show() {
      const { rows, about: said, asked } = framesOf(set);
      lanes.forEach((l, i) => {
        const name = set.programs[i];
        l.lane.hidden = !name;
        l.fps = name ? rows[scene][i] : 0;
        l.drawn = -1;
        l.name.textContent = name ?? "";
        l.value.textContent = name ? `${l.fps} frames a second` : "";
      });
      about.textContent = `${set.about} ${said}${asked > 60 ? " A screen with 60 Hz shows you half of the stitches at a time." : ""}`;
    }

    against.set([...new Set(sewn.map((s) => s.against))], root.dataset.against);
    place.set(places(), root.dataset.place);
    set = sewn.find((s) => s.against === against.value && s.place === place.value);
    show();
    let width = 0;
    new ResizeObserver(() => {
      if (list.clientWidth === width) return;
      width = list.clientWidth;
      dress();
    }).observe(list);
    document.addEventListener("tone", dress);
    let isFresh = true;
    new IntersectionObserver(
      ([{ intersectionRatio }]) => {
        if (!isFresh || intersectionRatio < 0.6) return;
        isFresh = false;
        sew();
      },
      { threshold: 0.6 },
    ).observe(list);
  }

  document.querySelectorAll('[data-toy="stitches"]').forEach(start);
})();
