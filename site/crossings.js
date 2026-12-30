// The toy "one crossing for each test": a cloth with as many crossings as tests that passed. Each place where they ran is
// a piece of it with a weave of its own. Pressing a name lifts its piece out of the cloth and says what ran there.
//
// The page provides:
//   <div data-toy="crossings"> a table: where, how many passed, what ran there, a link to the run </div>
// - The table is what is there without the script.
// - results.css. The event `tone` on `document` when the colours of the page change.
(() => {
  const SECONDS = 1.8;
  /** How many crossings lie side by side, and how small one can be, in CSS pixels. */
  const ACROSS = 220;
  const SMALLEST = 4.2;
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const make = (tag, props = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children);
    return e;
  };
  /** Says if the warp thread `i` lies over the weft thread `j`: tabby, twill, herringbone, basket, satin and broken twill. */
  const WEAVES = [
    (i, j) => (i + j) % 2 === 0,
    (i, j) => (i + j) % 4 < 2,
    (i, j) => ((Math.floor(i / 8) % 2 ? i : -i) + j + 800) % 4 < 2,
    (i, j) => (Math.floor(i / 2) + Math.floor(j / 2)) % 2 === 0,
    (i, j) => (i * 2 + j) % 5 === 0,
    () => false,
  ];

  const probe = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgb = (colour) => {
    probe.fillStyle = colour;
    probe.fillRect(0, 0, 1, 1);
    return [...probe.getImageData(0, 0, 1, 1).data].slice(0, 3);
  };

  function start(root) {
    const pieces = [...root.querySelector("table").rows].slice(1).map((row) => {
      const [name, passed, what, run] = [...row.cells];
      return { name: name.textContent, count: Number(passed.textContent), what: what.textContent, run: run.querySelector("a") };
    });
    const total = pieces.reduce((sum, p) => sum + p.count, 0);
    let from = 0;
    for (const p of pieces) from = p.end = (p.from = from) + p.count;

    const canvas = make("canvas", { className: "crossings-cloth" });
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", `A cloth with ${total} crossings, one for each test`);
    const count = make("p", { className: "crossings-count" });
    const number = make("b", { textContent: total.toLocaleString("en") });
    count.append(number, " tests");
    const says = make("p", { className: "results-about" });
    says.setAttribute("aria-live", "polite");
    const names = pieces.map((p, i) => {
      const button = make("button", { type: "button" }, make("span", { textContent: p.name }), " ", make("b", { textContent: p.count.toLocaleString("en") }));
      button.addEventListener("click", () => lift(chosen === i ? -1 : i));
      return button;
    });
    const list = make("div", { className: "crossings-names" }, ...names);
    root.replaceChildren(count, canvas, list, says);

    const c = canvas.getContext("2d");
    let [cols, rows, cell, chosen, laid] = [0, 0, 0, -1, 0];
    /** The whole cloth, drawn once, and the same with what was not chosen gone pale. */
    let whole = null;

    function weave() {
      const dense = Math.min(3, devicePixelRatio || 1);
      const wide = canvas.clientWidth;
      if (!wide) return;
      cols = Math.floor(wide / Math.max(SMALLEST, wide / ACROSS));
      rows = Math.ceil(total / cols);
      cols = Math.ceil(total / rows);
      cell = Math.max(2, Math.round((wide / cols) * dense));
      [canvas.width, canvas.height] = [cols * cell, rows * cell];
      canvas.style.aspectRatio = `${cols} / ${rows}`;
      const style = getComputedStyle(root);
      const [warp, weft, ground] = ["--warp", "--gold", "--page"].map((name) => rgb(style.getPropertyValue(name)));
      const image = c.createImageData(canvas.width, canvas.height);
      let piece = 0;
      for (let n = 0; n < total; n++) {
        while (n >= pieces[piece].end) piece++;
        const [i, j] = [Math.floor(n / rows), n % rows];
        const isOver = WEAVES[piece % WEAVES.length];
        const over = isOver(i, j);
        const isPale = chosen >= 0 && chosen !== piece;
        for (let y = 0; y < cell; y++) {
          for (let x = 0; x < cell; x++) {
            const [fx, fy] = [(x + 0.5) / cell - 0.5, (y + 0.5) / cell - 0.5];
            const [across, along] = over ? [fx, fy] : [fy, fx];
            const isLong = over ? isOver(i, j + (along < 0 ? -1 : 1)) : !isOver(i + (along < 0 ? -1 : 1), j);
            const dip = isLong ? 0 : Math.max(0, Math.abs(along) - 0.18) * 0.9;
            const light = 1.05 - 1.5 * across * across - 0.16 * across - dip;
            const at = ((j * cell + y) * canvas.width + i * cell + x) * 4;
            for (let k = 0; k < 3; k++) {
              const thread = (over ? warp : weft)[k] * light;
              image.data[at + k] = isPale ? ground[k] + (thread - ground[k]) * 0.16 : thread;
            }
            image.data[at + 3] = 255;
          }
        }
      }
      whole = document.createElement("canvas");
      [whole.width, whole.height] = [canvas.width, canvas.height];
      whole.getContext("2d").putImageData(image, 0, 0);
      show();
    }
    function show() {
      if (!whole) return;
      c.clearRect(0, 0, canvas.width, canvas.height);
      const wide = Math.round(cols * laid) * cell;
      if (wide) c.drawImage(whole, 0, 0, wide, canvas.height, 0, 0, wide, canvas.height);
      number.textContent = Math.min(total, Math.round(cols * laid) * rows).toLocaleString("en");
    }
    function lift(i) {
      chosen = i;
      names.forEach((button, n) => button.setAttribute("aria-pressed", String(n === i)));
      const p = pieces[i];
      says.replaceChildren(p ? `${p.what}. ` : "Each place has a weave of its own.");
      if (p) says.append(make("a", { href: p.run.href, textContent: "See the run" }));
      weave();
    }
    canvas.addEventListener("click", (event) => {
      const box = canvas.getBoundingClientRect();
      const n = Math.floor(((event.clientX - box.left) / box.width) * cols) * rows + Math.floor(((event.clientY - box.top) / box.height) * rows);
      const i = pieces.findIndex((p) => n < p.end);
      lift(chosen === i ? -1 : i);
    });

    laid = still.matches ? 1 : 0;
    let width = 0;
    new ResizeObserver(() => {
      if (root.clientWidth === width) return;
      width = root.clientWidth;
      weave();
    }).observe(root);
    document.addEventListener("tone", weave);
    lift(-1);
    if (laid) return;
    new IntersectionObserver(
      ([{ intersectionRatio }], observer) => {
        if (intersectionRatio < 0.4) return;
        observer.disconnect();
        const began = performance.now();
        const tick = (now) => {
          laid = Math.min(1, Math.max(0, (now - began) / 1000 / SECONDS));
          show();
          if (laid < 1) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      },
      { threshold: 0.4 },
    ).observe(canvas);
  }

  document.querySelectorAll('[data-toy="crossings"]').forEach(start);
})();
