// The toy "all nine pages": a quilt of nine patches, one for each page that was measured. In each a woven bar for every
// program is as long as its number. A visitor chooses the rival, the computer and what was measured.
//
// The page provides:
//   <script type="application/json" id="results"> the measurements, as site/results.mjs reads them </script>
//   <div data-toy="scenes" data-against="GPUI" data-place="Windows" data-measure="CPU time"> the same as tables </div>
// - The tables are what is there without the script.
// - motion.js and choice.js before this script, results.css.
(() => {
  const make = (tag, props = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...children);
    return e;
  };
  /** Two numbers that are this near are level: single runs of one program differ by more. */
  const LEVEL = 0.03;
  const times = (v) => (v >= 9.95 ? Math.round(v) : v < 1.095 ? v.toFixed(2) : v.toFixed(1).replace(/\.0$/, ""));

  /** What the nine patches say together. */
  function verdict(rows, programs, isMore) {
    const lists = programs.map((name, i) => [name, i]).slice(1);
    if (isMore) {
      const range = (i) => rows.map((row) => row[i]).sort((a, b) => a - b).filter((_, k) => k % 8 === 0).join(" to ");
      return `Organza draws ${range(0)} frames a second, ${lists.map(([name, i]) => `${name} ${range(i)}`).join(", ")}.`;
    }
    const all = lists.map(([name, i]) => compare(rows.map((row) => row[i] / row[0]), name));
    return all.every(([isLess]) => isLess) ? `${all.map(([, words], i) => (i ? words.replace(" takes", "") : `${words} as much as Organza`)).join(", ")}.` : `${all.map(([isLess, words]) => (isLess ? `${words} as much` : words)).join(". ")}.`;
  }
  function compare(shares, name) {
    const less = shares.filter((v) => v > 1 + LEVEL).length;
    const level = shares.filter((v) => Math.abs(v - 1) <= LEVEL).length;
    if (less === 9) {
      const [low, high] = [times(Math.min(...shares)), times(Math.max(...shares))];
      return [true, `${name} takes ${low === high ? low : `${low} to ${high}`} times`];
    }
    const rest = 9 - less - level;
    return [false, `Organza takes less than ${name} in ${less} of 9${level ? `, as much in ${level}` : ""}${rest ? `, more in ${rest}` : ""}`];
  }

  function start(root) {
    const { scenes, sets } = JSON.parse(document.getElementById("results").textContent);
    let set = sets[0];
    let measure = set.measures[0];
    const places = () => sets.filter((s) => s.against === against.value).map((s) => s.place);
    const pick = () => {
      set = sets.find((s) => s.against === against.value && s.place === place.value);
      what.set(set.measures.map((m) => m.name));
      measure = set.measures.find((m) => m.name === what.value);
      show();
    };
    const against = choice("Against", () => {
      place.set(places());
      pick();
    });
    const place = choice("Computer", pick);
    const what = choice("Look at", pick);
    const says = make("p", { className: "results-says" });
    says.setAttribute("aria-live", "polite");
    const about = make("p", { className: "results-about" });
    const patches = scenes.map((name) => {
      const bars = [0, 1, 2].map((i) => {
        const [bar, value, program] = [make("i"), make("b"), make("span")];
        const label = make("span", { className: "bar-label" }, value, " ", program);
        return { row: make("div", { className: "bar-row" }, bar, label), bar, value, program, label, now: 0, from: 0, to: 0 };
      });
      return { bars, patch: make("section", { className: "bar-patch" }, make("h3", { textContent: name }), ...bars.map((b) => b.row)) };
    });
    const quilt = make("div", { className: "bar-quilt" }, ...patches.map((p) => p.patch));
    root.replaceChildren(make("div", { className: "choices" }, against.element, place.element, what.element), says, quilt, about);

    const all = patches.flatMap((p) => p.bars);
    /** How long the longest bar can be: its words stand behind it. */
    let room = 0;
    const draw = (p) => {
      for (const b of all) {
        b.now = b.from + (b.to - b.from) * p;
        b.bar.style.clipPath = `inset(0 ${(1 - b.now) * 100}% 0 0 round 2px)`;
        b.label.style.transform = `translateX(${b.now * room}px)`;
      }
    };
    const spring = window.Motion?.createSpring(1, { spring: { response: 0.55, bounce: 0 }, precision: 0.0005, onUpdate: draw });
    const go = () => {
      for (const b of all) b.from = b.now;
      if (!spring) return draw(1);
      spring.jump(0);
      spring.set(1);
    };
    const measureRoom = () => {
      // The bars of all patches have one scale, also where a patch has less room.
      quilt.style.removeProperty("--room");
      room = Math.min(...patches.map((p) => p.bars[0].bar.clientWidth));
      quilt.style.setProperty("--room", `${room}px`);
      draw(1);
    };

    let isSeen = false;
    function show() {
      const { rows, unit, more } = measure;
      const most = Math.max(...rows.flat());
      patches.forEach(({ bars }, k) =>
        bars.forEach((b, i) => {
          const value = rows[k][i];
          b.row.hidden = value === undefined;
          b.to = isSeen && value !== undefined ? value / most : 0;
          b.value.textContent = value === undefined ? "" : `${value} ${unit}`;
          b.program.textContent = set.programs[i] ?? "";
        }),
      );
      says.textContent = verdict(rows, set.programs, more);
      about.replaceChildren(`${measure.about} ${more ? "More is better." : "Less is better."} ${set.about} `, make("a", { href: set.source, textContent: "The numbers" }), ".");
      go();
    }

    against.set([...new Set(sets.map((s) => s.against))], root.dataset.against);
    place.set(places(), root.dataset.place);
    set = sets.find((s) => s.against === against.value && s.place === place.value);
    what.set(set.measures.map((m) => m.name), root.dataset.measure);
    pick();
    new ResizeObserver(measureRoom).observe(quilt);
    new IntersectionObserver(
      ([{ isIntersecting }], observer) => {
        if (!isIntersecting) return;
        observer.disconnect();
        isSeen = true;
        show();
      },
      { rootMargin: "0px 0px -25% 0px" },
    ).observe(quilt);
  }

  document.querySelectorAll('[data-toy="scenes"]').forEach(start);
})();
