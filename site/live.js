// The pictures of the widgets come alive: each answers to the mouse, to a finger and to the keys
// with pixels that Organza drew ahead of time. This script draws no pixel of its own. It chooses.
//
// The page provides:
//   <figure class="shot" data-live="button">
//     <img class="on-light" src="…/button-light.png" width="400" height="140" alt="Three buttons: …">
//     <img class="on-dark" src="…/button-dark.png" width="400" height="140" alt="…">
//   </figure>
// - `data-live` is one of the names in WIDGETS below. Others are left as they are.
// - The page shows the <img> of its tone and hides the other. They stay where they are and give
//   the size. Inside a link the picture answers only to the mouse above it, and the link works.
// - The folder `live/` beside this script: for each widget a JSON file and a picture for each tone,
//   written by `cargo run --release -p organza-macos --example live -- site/live site/img`.
// - The event `tone` on `document` when the colours of the page change.
// Without the folder, or opened from disk, the pictures stay still.
(() => {
  const WIDGETS =
    "button checkbox switch slider select menu dialog tooltip counter scroll-area virtual-list virtual-grid text-field";
  const FROM = new URL("live/", document.currentScript.src).href;
  if (!FROM.startsWith("http")) return;

  /** Organza draws 60 frames in a second, and two pixels for a point. */
  const FRAME = 1000 / 60;
  const PX = 2;
  /** A finger has to stay this long, in ms, to open the menu, and may move this far, in CSS pixels. */
  const HOLD = 500;
  const STILL = 8;
  /** A finger wants a control at least this high, in points: a phone shows them at 0.8 of their size. */
  const TALL = 44;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const clamp = (v, least, most) => Math.min(Math.max(v, least), most);
  const inside = ([x, y, w, h], at) => at.x >= x && at.x < x + w && at.y >= y && at.y < y + h;

  const files = new Map();
  /** The JSON file of a widget. Two pictures of one widget share it. */
  const known = (id) => {
    if (!files.has(id)) {
      files.set(
        id,
        fetch(`${FROM}${id}.json`).then((answer) => {
          if (!answer.ok) throw new Error(`${id}.json: ${answer.status}`);
          return answer.json();
        }),
      );
    }
    return files.get(id);
  };

  /** A part that looks different under the pointer, when pressed and in focus. */
  class Part {
    over = false;
    down = false;
    lit = false;
    /** After a press a tooltip stays away until the pointer comes back. */
    quiet = false;
    move = null;

    /** `state` is "on" or "off" for a part that has these. */
    constructor(live, spec, state = "") {
      Object.assign(this, { live, spec, state });
      this.goal = spec.looks[this.name()];
    }

    name() {
      const at = this.down ? (this.over ? "pressed" : "held") : this.over ? (this.quiet ? "hover quiet" : "hover") : "";
      const name = [this.state || (at ? "" : "rest"), at, this.lit && !this.down ? "focus" : ""].filter(Boolean).join(" ");
      return name in this.spec.looks ? name : name.replace(" quiet", "");
    }

    set(change) {
      Object.assign(this, change);
      const { looks, moves } = this.spec;
      const [from, to] = [this.goal, looks[this.name()]];
      if (to === from) return;
      const now = performance.now();
      const frames = calm.matches ? null : moves.find((m) => looks[m[0]] === from && looks[m[2]] === to)?.[3];
      let start = now;
      if (frames && this.move?.from === to) {
        // On the way there it is called back: go on from where the two moves look alike.
        const gone = clamp((now - this.move.start) / (this.move.frames.length * FRAME), 0, 1);
        start -= (1 - Math.cbrt(1 - (1 - gone) ** 3)) * frames.length * FRAME;
      }
      this.move = frames ? { from, start, frames } : null;
      this.goal = to;
      this.live.ask();
    }

    /** Changes to another part in the same place, without a move. */
    wear(spec) {
      this.spec = spec;
      this.goal = spec.looks[this.name()];
      this.move = null;
      this.live.ask();
    }

    /** Draws itself as it is at `now`, and tells whether it is still moving. */
    draw(now) {
      let tile = this.goal;
      if (this.move) {
        const i = Math.max(0, Math.floor((now - this.move.start) / FRAME));
        if (i < this.move.frames.length) tile = this.move.frames[i];
        else this.move = null;
      }
      this.live.tile(tile, ...this.spec.at);
      return this.move !== null;
    }
  }

  /** The letters of one size, each cut out of what Organza drew. */
  class Type {
    constructor({ size, letters, kern }) {
      this.unit = size / 2048;
      this.letters = letters;
      this.kern = new Map();
      for (const [a, by] of Object.entries(kern)) {
        for (const [closer, after] of Object.entries(by)) for (const b of after) this.kern.set(a + b, Number(closer));
      }
    }

    /** San Francisco lifts a colon between two capitals or digits, unless one is Latin and one Cyrillic. */
    static lifted(words) {
      return words.replace(/:/g, (colon, i) => {
        const beside = words.slice(Math.max(0, i - 1), i + 2);
        const apart = /[A-Z]/.test(beside) && /[А-ЯЁ]/.test(beside);
        return /^[0-9A-ZА-ЯЁ]:[0-9A-ZА-ЯЁ]$/.test(beside) && !apart ? "∶" : colon;
      });
    }

    /** Where each letter starts, in points, and where the last one ends. */
    stops(words) {
      let pen = 0;
      const out = [];
      const drawn = Type.lifted(words);
      for (let i = 0; i < drawn.length; i++) {
        pen += this.kern.get(drawn[i - 1] + drawn[i]) ?? 0;
        out.push(pen * this.unit);
        pen += this.letters[drawn[i]][0];
      }
      out.push(pen * this.unit);
      return out;
    }

    /** Draws `words` from `x` points on the line at `y` pixels. */
    draw(live, words, x, y) {
      const stops = this.stops(words);
      [...Type.lifted(words)].forEach((c, i) => {
        // Organza puts a letter on a whole pixel, in one of four looks for the rest.
        const at = (x + stops[i]) * PX;
        const px = Math.floor(at);
        const look = this.letters[c][1 + Math.min(3, Math.floor((at - px) * 4))];
        if (look) live.tile(look[0], px + look[1], y - look[2]);
      });
    }
  }

  /** One picture on the page, and what is laid over it. */
  class Live {
    near = false;
    frame = 0;
    tone = "";
    sheet = null;
    widget = null;

    constructor(host) {
      this.host = host;
      this.id = host.dataset.live;
      this.link = host.closest("a[href]");
      this.pictures = [...host.querySelectorAll("img")];
      const now = () => this.wake(true);
      host.addEventListener("pointerenter", now, { once: true });
      host.addEventListener("focusin", now, { once: true });
    }

    /** Loads what is needed to answer, and the pixels too unless the visitor saves data. */
    async wake(wanted = !navigator.connection?.saveData) {
      this.wanted ||= wanted;
      try {
        this.woken ??= this.build();
        await this.woken;
        await this.dress();
      } catch (why) {
        // The picture stays as it was.
        if (!this.failed) console.info(`live.js: ${this.id} stays still.`, why);
        this.failed = true;
      }
    }

    async build() {
      this.data = await known(this.id);
      const [w, h] = this.data.size;
      const box = document.createElement("div");
      box.className = "live-box";
      this.stage = document.createElement("div");
      this.stage.className = "live-stage";
      Object.assign(this.stage.style, { width: `${w}px`, height: `${h}px` });
      this.canvas = document.createElement("canvas");
      Object.assign(this.canvas, { width: w * PX, height: h * PX });
      this.canvas.setAttribute("aria-hidden", "true");
      this.pen = this.canvas.getContext("2d");
      box.append(this.canvas, this.stage);
      this.box = box;
      this.widget = KINDS[this.id](this, this.data);
      if (getComputedStyle(this.host).position === "static") this.host.style.position = "relative";
      if (this.link) {
        box.style.pointerEvents = "none";
        this.host.addEventListener("pointermove", (e) => e.pointerType !== "touch" && this.widget.above?.(this.at(e)));
        this.host.addEventListener("pointerleave", () => this.widget.above?.(null));
      } else {
        const alt = this.pictures.find((p) => p.alt)?.alt;
        this.host.setAttribute("role", "group");
        if (alt && !this.host.hasAttribute("aria-label")) this.host.setAttribute("aria-label", alt);
        for (const picture of this.pictures) picture.alt = "";
      }
      this.host.append(box);
      const sizes = new ResizeObserver(() => this.place());
      for (const e of [this.host, ...this.pictures]) sizes.observe(e);
      this.place();
    }

    /** Lays the stage exactly over the picture that the page shows. */
    place() {
      const picture = this.pictures.find((p) => p.getClientRects().length > 0);
      if (!this.box || !picture) return;
      const [w, h] = this.data.size;
      const [host, own, style] = [this.host.getBoundingClientRect(), picture.getBoundingClientRect(), getComputedStyle(picture)];
      const [wide, high] = [own.width / w, own.height / h];
      const k = { contain: Math.min(wide, high), cover: Math.max(wide, high) }[style.objectFit] ?? wide;
      const [x, y] = style.objectPosition.split(" ").map((part) => (part.endsWith("%") ? parseFloat(part) / 100 : 0.5));
      Object.assign(this.box.style, {
        left: `${own.left - host.left - this.host.clientLeft}px`,
        top: `${own.top - host.top - this.host.clientTop}px`,
        width: `${own.width}px`,
        height: `${own.height}px`,
        borderRadius: style.borderRadius,
      });
      const [left, top] = [(own.width - w * k) * x, (own.height - h * k) * y];
      this.stage.style.transform = `translate(${left}px, ${top}px) scale(${k})`;
      // The canvas is laid out as the picture is, without a transform, or it would stand part of a pixel beside it.
      const whole = style.objectFit === "fill";
      Object.assign(this.canvas.style, {
        left: `${whole ? 0 : left}px`,
        top: `${whole ? 0 : top}px`,
        width: `${whole ? own.width : w * k}px`,
        height: `${whole ? own.height : h * k}px`,
      });
    }

    /** Takes the pixels of the tone that the page shows now. */
    async dress() {
      const picture = this.pictures.find((p) => p.getClientRects().length > 0);
      if (!this.widget || !picture) return;
      const tone = picture.classList.contains("on-dark") ? "dark" : "light";
      if (tone !== this.tone) {
        // Until the others are here the still picture shows through.
        this.tone = "";
        this.sheet = null;
        this.box.classList.remove("live-on");
        this.place();
        if (!this.near || !this.wanted) return;
        this.tone = tone;
        const sheet = new Image();
        sheet.src = `${FROM}${this.id}-${tone}.png`;
        await sheet.decode();
        if (this.tone !== tone) return;
        this.sheet = sheet;
        this.paint(performance.now());
        this.box.classList.add("live-on");
      }
    }

    /** Asks for one more frame. Without a question nothing runs. */
    ask() {
      if (!this.sheet || this.frame) return;
      this.frame = requestAnimationFrame((now) => {
        this.frame = 0;
        if (this.sheet && this.paint(now)) this.ask();
      });
    }

    paint(now) {
      this.pen.imageSmoothingEnabled = false;
      return this.widget.paint(now);
    }

    /** Draws a tile of the sheet with its corner at a pixel, or stretched to a size. */
    tile(i, x, y, wide, high) {
      const [left, top, w, h] = this.data.tiles[i];
      this.pen.drawImage(this.sheet, left, top, w, h, x, y, wide ?? w, high ?? h);
    }

    /** Draws only inside a box of pixels. */
    within([x, y, w, h], draw) {
      this.pen.save();
      this.pen.beginPath();
      this.pen.rect(x, y, w, h);
      this.pen.clip();
      draw();
      this.pen.restore();
    }

    /** Where the pointer is on the stage, in points. */
    at(event) {
      const box = this.stage.getBoundingClientRect();
      const k = box.width / this.data.size[0];
      return { x: (event.clientX - box.left) / k, y: (event.clientY - box.top) / k };
    }

    /** Lays a real control, which nobody sees, over a part of the picture. */
    control(tag, name, [x, y, w, h], props = {}, attributes = {}) {
      const e = Object.assign(document.createElement(tag), props);
      if (tag === "button") e.type = "button";
      e.classList.add("live-part");
      if (name) e.setAttribute("aria-label", name);
      for (const [key, value] of Object.entries(attributes)) e.setAttribute(key, value);
      Object.assign(e.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
      // In a link there is only the link.
      if (!this.link) this.stage.append(e);
      return e;
    }

    /** Lets a part follow what happens to the control over it. */
    follow(part, control) {
      control.addEventListener("pointerenter", (e) => e.pointerType !== "touch" && part.set({ over: true }));
      control.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && part.set({ over: false, quiet: false }));
      control.addEventListener("pointerdown", (e) => {
        if (e.button !== 0 || control.disabled) return;
        const finger = e.pointerType === "touch";
        part.set({ over: true, down: true, lit: false, quiet: !finger });
        const done = (end) => {
          if (end.pointerId !== e.pointerId) return;
          for (const type of ["pointerup", "pointercancel"]) removeEventListener(type, done);
          part.set({ down: false });
          // A finger leaves nothing under it, once the button has come up.
          if (finger && !part.stays) setTimeout(() => part.set({ over: false }), end.type === "pointerup" ? 7 * FRAME : 0);
        };
        for (const type of ["pointerup", "pointercancel"]) addEventListener(type, done);
      });
      control.addEventListener("focus", () => {
        part.set({ lit: part.wish ?? control.matches(":focus-visible") });
        part.wish = undefined;
      });
      control.addEventListener("blur", () => part.set({ lit: false }));
    }

    /** Moves the focus to a control, in sight or not. */
    focus(control, part, lit) {
      if (part) part.wish = lit;
      if (document.activeElement === control) part?.set({ lit });
      control.focus({ preventScroll: true });
      if (part) part.wish = undefined;
    }

    /** What the mouse above a link does to the parts in it. */
    hover(parts) {
      return (at) => {
        for (const part of parts()) part.set({ over: at !== null && inside(part.spec.box, at) });
      };
    }
  }

  /** The parts over a picture that is the same otherwise. */
  const over = (live, parts, more = () => {}) => (now) => {
    live.tile(live.data.base, 0, 0);
    more(now);
    return parts.map((part) => part.draw(now)).some(Boolean);
  };
  /** Whether the last press was of a key. What a key opens shows the focus, and what a click opens does not. */
  let byKey = false;
  addEventListener("keydown", () => (byKey = true), true);
  addEventListener("pointerdown", () => (byKey = false), true);
  const letGo = { over: false, down: false, lit: false, quiet: false };
  const high = ([x, y, w, h]) => [x, y - Math.max(0, TALL - h) / 2, w, Math.max(TALL, h)];

  // ---- The widgets. Each gives a function that draws it, and one for a mouse above a link.

  function buttons(live, data) {
    const parts = [];
    for (const spec of data.parts) {
      const control = live.control("button", spec.name, high(spec.box), { disabled: spec.kind === "disabled" });
      if (control.disabled) continue;
      const part = new Part(live, spec);
      live.follow(part, control);
      parts.push(part);
    }
    return { paint: over(live, parts), above: live.hover(() => parts) };
  }

  function toggles(live, data) {
    const parts = data.parts.map((spec) => {
      // The first look is the one at the start.
      const part = new Part(live, spec, Object.keys(spec.looks)[0]);
      const role = spec.kind === "switch" ? { role: "switch" } : {};
      const props = { type: "checkbox", checked: part.state === "on", autocomplete: "off" };
      const control = live.control("input", spec.name || data.name, high(spec.box), props, role);
      live.follow(part, control);
      control.addEventListener("change", () => part.set({ state: control.checked ? "on" : "off" }));
      return part;
    });
    return { paint: over(live, parts), above: live.hover(() => parts) };
  }

  function slider(live, data) {
    const [x, y, w, h] = data.box;
    let value = data.value;
    let lit = false;
    let wish;
    const range = live.control("input", data.name, high(data.box), { type: "range", min: 0, max: 1, step: "any", autocomplete: "off" });
    // The mouse and the finger are answered here, so that a page can still be scrolled over it.
    const track = live.control("div", "", high(data.box), { className: "live-track" }, { "aria-hidden": "true" });
    range.style.pointerEvents = "none";
    const set = (next) => {
      value = clamp(next, 0, 1);
      range.value = value;
      range.setAttribute("aria-valuetext", `${Math.round(value * 100)}%`);
      live.ask();
    };
    set(value);
    // The middle of the knob goes this far, in points.
    const way = data.steps / PX;
    const to = (e) => set((live.at(e).x - x - (w - way) / 2) / way);
    range.addEventListener("input", () => set(Number(range.value)));
    range.addEventListener("keydown", (e) => {
      const steps = { ArrowLeft: -data.key, ArrowDown: -data.key, ArrowRight: data.key, ArrowUp: data.key, Home: -1, End: 1 };
      if (e.altKey || e.ctrlKey || e.metaKey || !(e.key in steps)) return;
      e.preventDefault();
      set(value + steps[e.key]);
    });
    const light = (is) => {
      lit = is;
      live.ask();
    };
    range.addEventListener("focus", () => light(wish ?? range.matches(":focus-visible")));
    range.addEventListener("blur", () => light(false));
    track.addEventListener("pointerdown", (start) => {
      if (start.button !== 0) return;
      // A finger may want to scroll the page: it has to go sideways first, or to tap.
      let held = start.pointerType !== "touch";
      const take = (e) => {
        held = true;
        track.setPointerCapture(start.pointerId);
        to(e);
      };
      if (held) {
        // The focus goes to the range, not to where the mouse would take it.
        track.addEventListener("mousedown", (e) => e.preventDefault(), { once: true });
        take(start);
      }
      wish = false;
      range.focus({ preventScroll: true });
      wish = undefined;
      light(false);
      const move = (e) => {
        if (e.pointerId !== start.pointerId) return;
        if (held) to(e);
        else if (Math.abs(e.clientX - start.clientX) > 3) take(e);
      };
      const end = (e) => {
        if (e.pointerId !== start.pointerId) return;
        if (e.type === "pointerup" && !held && Math.abs(e.clientY - start.clientY) < STILL) to(e);
        track.removeEventListener("pointermove", move);
        track.removeEventListener("pointerup", end);
        track.removeEventListener("pointercancel", end);
      };
      track.addEventListener("pointermove", move);
      track.addEventListener("pointerup", end);
      track.addEventListener("pointercancel", end);
    });
    const paint = () => {
      const at = Math.round(value * data.steps);
      const [, knob, back] = data.knob.findLast(([from]) => from <= at);
      const [left, top] = [x * PX, y * PX];
      live.tile(data.base, 0, 0);
      live.tile(data.empty, left, top);
      const [sx, sy, , tall] = data.tiles[data.full];
      const wide = at - back;
      if (wide > 0) live.pen.drawImage(live.sheet, sx, sy, wide, tall, left, top, wide, tall);
      live.tile(knob, left + wide, top);
      if (lit) live.tile(...data.ring);
    };
    return { paint };
  }

  function select(live, data) {
    let chosen = data.chosen;
    let open = true;
    /** Whether the field showed the focus when the list opened, and shows it again after. Unknown at the start. */
    let was = null;
    const field = new Part(live, data.fields[chosen]);
    const spec = (i) => data.rows[i * 2 + (i === chosen ? 1 : 0)];
    const rows = data.options.map((_, i) => new Part(live, spec(i)));
    const [w, h] = data.size;
    const away = live.control("div", "", [0, 0, w, h], { className: "live-plain" }, { "aria-hidden": "true" });
    const box = data.rows[0].box;
    const list = live.control("div", data.name, [box[0], box[1], box[2], box[3] * rows.length], {}, { role: "listbox" });
    const opener = live.control("button", "", high(data.fields[0].box), {}, { "aria-haspopup": "listbox" });
    const options = data.options.map((name, i) => {
      const e = live.control("div", name, [0, i * box[3], box[2], box[3]], { tabIndex: -1 }, { role: "option" });
      list.append(e);
      live.follow(rows[i], e);
      e.addEventListener("click", () => choose(i));
      return e;
    });

    const tell = () => {
      opener.setAttribute("aria-label", `${data.name}: ${data.options[chosen]}`);
      opener.setAttribute("aria-expanded", open);
      options.forEach((e, i) => e.setAttribute("aria-selected", i === chosen));
      list.hidden = away.hidden = !open;
      live.ask();
    };
    const show = () => {
      open = true;
      was = field.lit;
      field.set(letGo);
      rows.forEach((row, i) => (Object.assign(row, letGo), row.wear(spec(i))));
      tell();
      live.focus(options[chosen], rows[chosen], byKey);
    };
    const shut = () => {
      open = false;
      if (list.contains(document.activeElement)) live.focus(opener, field, was ?? rows.some((row) => row.lit));
      field.set({ over: opener.matches(":hover") });
      tell();
    };
    const choose = (i) => {
      chosen = i;
      field.wear(data.fields[i]);
      shut();
    };
    live.follow(field, opener);
    opener.addEventListener("click", () => (open ? shut() : show()));
    opener.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") show();
      else if (e.key === "Escape" && open) shut();
      else return;
      e.preventDefault();
    });
    away.addEventListener("click", shut);
    list.addEventListener("keydown", (e) => {
      if (e.altKey || e.ctrlKey || e.metaKey) return;
      const at = options.indexOf(document.activeElement);
      const last = options.length - 1;
      const starts = (i) => data.options[i].toLowerCase().startsWith(e.key.toLowerCase());
      let to;
      if (e.key === "ArrowDown") to = Math.min(at + 1, last);
      else if (e.key === "ArrowUp") to = Math.max(at - 1, 0);
      else if (e.key === "Home") to = 0;
      else if (e.key === "End") to = last;
      else if (e.key === "Enter" || e.key === " ") choose(at);
      else if (e.key === "Escape") shut();
      // The next stop of the Tab key is the one after the field.
      else if (e.key === "Tab") return shut();
      else if (e.key.length === 1) to = options.map((_, i) => (at + 1 + i) % options.length).find(starts);
      else return;
      e.preventDefault();
      if (to !== undefined) live.focus(options[to], rows[to], true);
    });
    tell();
    const paint = (now) => {
      live.tile(data.base, 0, 0);
      if (!open) return field.draw(now);
      live.tile(data.menus[chosen], data.over[0], data.over[1]);
      return rows.map((row) => row.draw(now)).some(Boolean);
    };
    return { paint, above: live.hover(() => rows) };
  }

  function menu(live, data) {
    const [w, h] = data.size;
    const [left, top, wide, tall] = data.box;
    let at = { x: left, y: top };
    let open = true;
    let since = -Infinity;
    /** The row in sight. The mouse and the keys move the same one. */
    let row = 0;
    const page = live.control("button", "Open the menu", [0, 0, w, h], { className: "live-plain live-own" }, { "aria-haspopup": "menu" });
    const list = live.control("div", data.name, data.box, { tabIndex: -1 }, { role: "menu" });
    const looks = data.rows.map(() => ({ down: false }));
    const items = data.rows.map((spec, i) => {
      const [x, y, rw, rh] = spec.box;
      const e = live.control("div", spec.name, [x - left, y - top, rw, rh], { className: "live-plain", tabIndex: -1 }, { role: "menuitem" });
      list.append(e);
      const mark = (is) => {
        row = is ? i : row === i ? -1 : row;
        if (is && list.contains(document.activeElement)) e.focus({ preventScroll: true });
        live.ask();
      };
      const press = (is) => {
        looks[i].down = is;
        live.ask();
      };
      e.addEventListener("pointerenter", () => mark(true));
      e.addEventListener("pointerleave", () => (mark(false), press(false)));
      e.addEventListener("pointerdown", (event) => event.button === 0 && press(true));
      e.addEventListener("pointerup", () => press(false));
      e.addEventListener("pointercancel", () => press(false));
      e.addEventListener("click", (event) => shut(event.detail === 0));
      e.addEventListener("focus", () => mark(true));
      return e;
    });

    const tell = () => {
      page.setAttribute("aria-expanded", open);
      list.hidden = !open;
      items.forEach((e, i) => (e.tabIndex = i === Math.max(row, 0) ? 0 : -1));
      live.ask();
    };
    const show = (point, lit) => {
      const near = (v, size, room) => Math.round(Math.max(data.margin, Math.min(v, room - size - data.margin)) * PX) / PX;
      at = { x: near(point.x, wide, w), y: near(point.y, tall, h) };
      open = true;
      since = performance.now();
      row = -1;
      looks.forEach((look) => (look.down = false));
      Object.assign(list.style, { left: `${at.x}px`, top: `${at.y}px` });
      tell();
      (lit ? items[0] : list).focus({ preventScroll: true });
    };
    const shut = (lit) => {
      const had = list.contains(document.activeElement);
      open = false;
      tell();
      if (had) page.focus({ preventScroll: true, focusVisible: lit });
    };

    let hold = 0;
    let held = false;
    page.addEventListener("pointerdown", (start) => {
      held = false;
      if (start.button !== 0) return;
      const point = live.at(start);
      const drop = (e) => {
        if (e.type === "pointermove" && Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) < STILL) return;
        clearTimeout(hold);
        for (const type of ["pointermove", "pointerup", "pointercancel"]) removeEventListener(type, drop);
      };
      for (const type of ["pointermove", "pointerup", "pointercancel"]) addEventListener(type, drop);
      clearTimeout(hold);
      hold = setTimeout(() => {
        held = true;
        show(point, false);
      }, HOLD);
    });
    page.addEventListener("click", (e) => {
      if (e.detail === 0) show({ x: left, y: top }, true);
      else if (open && !held) shut(false);
    });
    live.stage.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      // The keys ask for a menu this way too, and so does a long press of a finger, after `hold`.
      if (open && performance.now() - since < 2 * HOLD) return;
      clearTimeout(hold);
      held = true;
      if (!list.contains(e.target)) show(live.at(e), false);
    });
    page.addEventListener("keydown", (e) => {
      if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey) || e.key === "ArrowDown") show({ x: left, y: top }, true);
      else if (e.key === "Escape" && open) shut(true);
      else return;
      e.preventDefault();
    });
    list.addEventListener("keydown", (e) => {
      if (e.altKey || e.ctrlKey || e.metaKey) return;
      const last = items.length - 1;
      const starts = (i) => data.rows[i].name.toLowerCase().startsWith(e.key.toLowerCase());
      let to;
      if (e.key === "ArrowDown") to = Math.min(row + 1, last);
      else if (e.key === "ArrowUp") to = row < 0 ? last : Math.max(row - 1, 0);
      else if (e.key === "Home") to = 0;
      else if (e.key === "End") to = last;
      else if (e.key === "Escape") shut(true);
      else if (e.key === "Enter" || e.key === " ") row >= 0 && shut(true);
      else if (e.key.length === 1) to = items.map((_, i) => (row + 1 + i) % items.length).find(starts);
      else return;
      e.preventDefault();
      if (to !== undefined) items[to].focus({ preventScroll: true });
    });
    tell();
    const paint = () => {
      live.tile(data.base, 0, 0);
      if (!open) return;
      const [dx, dy] = [(at.x - left) * PX, (at.y - top) * PX];
      live.tile(data.menu, data.at[0] + dx, data.at[1] + dy);
      data.rows.forEach((spec, i) => {
        const look = looks[i].down ? "pressed" : i === row ? "hover" : "rest";
        live.tile(spec.looks[look], spec.at[0] + dx, spec.at[1] + dy);
      });
    };
    const above = (point) => {
      const i = point ? data.rows.findIndex((spec) => inside(spec.box, point)) : 0;
      if (i >= 0) row = i;
      live.ask();
    };
    return { paint, above };
  }

  function dialog(live, data) {
    let open = true;
    let was = null;
    const [w, h] = data.size;
    const again = new Part(live, data.again);
    const parts = data.parts.map((spec) => new Part(live, spec));
    const opener = live.control("button", data.again.name, high(data.again.box), {}, { "aria-haspopup": "dialog" });
    const away = live.control("div", "", [0, 0, w, h], { className: "live-plain" }, { "aria-hidden": "true" });
    const [x, y, pw, ph] = data.panel;
    const panel = live.control("div", data.name, data.panel, { className: "live-plain" }, { role: "dialog" });
    const controls = parts.map((part, i) => {
      const [bx, by, bw, bh] = part.spec.box;
      const e = live.control("button", part.spec.name, high([bx - x, by - y, bw, bh]));
      panel.append(e);
      live.follow(part, e);
      e.addEventListener("click", () => shut());
      return e;
    });
    live.follow(again, opener);
    const tell = () => {
      opener.hidden = open;
      panel.hidden = away.hidden = !open;
      live.ask();
    };
    const shut = () => {
      const had = panel.contains(document.activeElement);
      was ??= parts.some((part) => part.lit);
      open = false;
      parts.forEach((part) => part.set(letGo));
      opener.hidden = false;
      if (had) live.focus(opener, again, was);
      tell();
      again.set({ over: opener.matches(":hover") });
    };
    opener.addEventListener("click", () => {
      open = true;
      panel.hidden = false;
      was = again.lit;
      again.set(letGo);
      live.focus(controls[0], parts[0], byKey);
      tell();
    });
    away.addEventListener("click", shut);
    panel.addEventListener("keydown", (e) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      shut();
    });
    tell();
    const paint = (now) => {
      live.tile(open ? data.dialog : data.base, 0, 0);
      return (open ? parts : [again]).map((part) => part.draw(now)).some(Boolean);
    };
    return { paint, above: live.hover(() => parts) };
  }

  function tooltip(live, data) {
    const [spec] = data.parts;
    const part = new Part(live, spec);
    const control = live.control("button", spec.name, high(spec.box), {}, { "aria-description": data.tip });
    // The still picture shows the tip. It is there until somebody comes.
    part.set({ over: true });
    part.stays = true;
    let begun = false;
    const begin = () => {
      if (!begun) part.set({ over: false });
      begun = true;
    };
    live.box.addEventListener("pointerenter", begin);
    control.addEventListener("focus", begin);
    live.follow(part, control);
    // The focus of the keyboard shows the tip as well, and Escape takes both away.
    control.addEventListener("keydown", (e) => e.key === "Escape" && control.blur());
    // A finger that taps it leaves the tip there until the next tap somewhere else.
    addEventListener("pointerdown", (e) => e.pointerType === "touch" && e.target !== control && part.set({ over: false }));
    return { paint: over(live, [part]), above: (at) => part.set({ over: at === null || inside(spec.box, at) }) };
  }

  function counter(live, data) {
    let count = 0;
    const type = new Type(data.type);
    const [spec] = data.parts;
    const part = new Part(live, spec);
    const control = live.control("button", spec.name, high(spec.box));
    const said = live.control("div", "", [0, 0, 1, 1], { className: "live-said" }, { role: "status" });
    live.follow(part, control);
    control.addEventListener("click", () => {
      count = count < 9999 ? count + 1 : 0;
      said.textContent = count;
      live.ask();
    });
    const number = () => {
      const words = String(count);
      type.draw(live, words, (data.size[0] - type.stops(words).at(-1)) / 2, data.line);
    };
    return { paint: over(live, [part], number), above: live.hover(() => [part]) };
  }

  /** A real scroller without a look over `box` points, for `content` pixels, and where it is in pixels. */
  function scroller(live, name, box, content, thumb) {
    const most = content - box[3] * PX;
    const e = live.control("div", name, box, { className: "live-scroll live-own live-plain", tabIndex: 0 }, { role: "group" });
    const room = document.createElement("div");
    room.style.height = `${content / PX}px`;
    e.append(room);
    const top = () => clamp(Math.round(e.scrollTop * PX), 0, most);
    e.addEventListener("scroll", () => live.ask(), { passive: true });

    // A page that is scrolled with a wheel does not stop here: the list wakes when the mouse moves over it.
    const sleep = (is) => e.classList.toggle("live-asleep", is);
    let last = "";
    if (matchMedia("(hover: hover)").matches) {
      sleep(true);
      document.addEventListener("scroll", (event) => event.target === document && !e.matches(":focus") && sleep(true), { passive: true });
      e.addEventListener("pointermove", (event) => {
        const here = `${event.screenX} ${event.screenY}`;
        if (last && here !== last) sleep(false);
        last = here;
      });
      e.addEventListener("pointerleave", () => (last = ""));
      e.addEventListener("pointerdown", () => sleep(false));
      e.addEventListener("focus", () => sleep(false));
    }

    // The browser scrolls by wheel, by finger and by key. A mouse can also take the rows, or the thumb.
    e.addEventListener("pointerdown", (start) => {
      if (start.pointerType !== "mouse" || start.button !== 0) return;
      const from = top();
      const at = live.at(start);
      const travel = box[3] * PX - (thumb?.h ?? 0);
      const onThumb = thumb && at.x * PX >= thumb.x && Math.abs(at.y * PX - thumb.y - thumb.h / 2 - (travel * from) / most) < thumb.h / 2;
      const by = onThumb ? most / travel : -1;
      e.setPointerCapture(start.pointerId);
      const move = (event) => {
        e.scrollTop = (from + (live.at(event).y - at.y) * PX * by) / PX;
      };
      e.addEventListener("pointermove", move);
      e.addEventListener("lostpointercapture", () => e.removeEventListener("pointermove", move), { once: true });
    });
    return { top, most };
  }

  function scrollArea(live, data) {
    const type = new Type(data.type);
    const [, y, , tall] = data.view;
    const [tile, tx, ty] = data.thumb;
    const thumb = { x: tx, y: ty, h: data.tiles[tile][3] };
    const [bx, , bw] = data.box;
    const list = scroller(live, `${data.count} threads`, [bx, y / PX, bw, tall / PX], data.content, thumb);
    const paint = () => {
      const top = list.top();
      live.tile(data.base, 0, 0);
      live.within(data.view, () => {
        data.lines.forEach((line, i) => {
          if (line > top - 20 && line < top + tall + 40) type.draw(live, data.text.join(i + 1), data.x, y + line - top);
        });
      });
      // Organza puts the thumb between two pixels.
      live.pen.imageSmoothingEnabled = true;
      live.tile(tile, tx, ty + ((tall - thumb.h) * top) / list.most);
    };
    return { paint };
  }

  function virtualList(live, data) {
    const type = new Type(data.type);
    const [w, h] = data.size;
    const list = scroller(live, `${data.count.toLocaleString("en-US")} messages`, [0, 0, w, h], data.count * data.row);
    const paint = () => {
      const top = list.top();
      for (let i = Math.floor(top / data.row); i < data.count && i * data.row < top + h * PX; i++) {
        const y = i * data.row - top;
        live.tile(data.base[i % 2], 0, y, w * PX, data.row);
        type.draw(live, data.text.join(i + 1), data.x, y + data.line);
      }
    };
    return { paint };
  }

  function virtualGrid(live, data) {
    const type = new Type(data.type);
    const [w, h] = data.size;
    const list = scroller(live, `${data.count.toLocaleString("en-US")} swatches`, [0, 0, w, h], data.content);
    const paint = () => {
      const top = list.top();
      live.tile(data.base[0], 0, 0, w * PX, h * PX);
      for (let row = Math.max(0, Math.floor((top - data.top) / data.row)); data.top + row * data.row < top + h * PX; row++) {
        data.columns.forEach(([x, tile, pen, line], column) => {
          const i = row * data.columns.length + column;
          const y = data.top + row * data.row - top;
          if (i >= data.count) return;
          live.tile(tile, x, y);
          type.draw(live, data.text.join(i + 1), pen, y + line);
        });
      }
    };
    return { paint };
  }

  function textField(live, data) {
    const type = new Type(data.type);
    const [half, stop] = data.blink.map((s) => s * 1000);
    const CARET = 1.5;
    /** What a phone writes by itself, as Organza's sheet has it. */
    const plain = (s) => s.replace(/[‘’]/g, "'").replace(/[“”«»]/g, '"').replace(/[–—]/g, "-").replace(/\u00a0/g, " ");
    const can = (s) => [...plain(s)].filter((c) => c in type.letters && c !== "∶").join("");

    const fields = data.parts.map((spec) => {
      const part = new Part(live, spec);
      const props = { type: "text", value: spec.words, autocomplete: "off", spellcheck: false, maxLength: 200 };
      const input = live.control("input", spec.name, spec.box, props, { autocapitalize: "off", autocorrect: "off" });
      const field = { part, input, words: spec.words, from: 0, to: 0, caret: 0, scroll: 0, since: 0, timer: 0 };
      const hint = spec.words ? "" : data.placeholder;
      const lit = () => part.lit;

      const blink = () => {
        clearTimeout(field.timer);
        const gone = performance.now() - field.since;
        if (lit() && !calm.matches && gone < stop) field.timer = setTimeout(blink, half - (gone % half) + 1);
        live.ask();
      };
      const read = () => {
        const words = can(input.value);
        if (words !== input.value && !field.composing) {
          const [from, to] = [input.selectionStart, input.selectionEnd].map((i) => can(input.value.slice(0, i)).length);
          input.value = words;
          input.setSelectionRange(from, to);
        }
        const [from, to] = [input.selectionStart, input.selectionEnd].map((i) => Math.min(i, words.length));
        const caret = input.selectionDirection === "backward" ? from : to;
        if (words === field.words && from === field.from && to === field.to && caret === field.caret) return;
        Object.assign(field, { words, from, to, caret, since: performance.now() });
        // The least scroll that shows the caret.
        const stops = type.stops(words);
        const room = spec.view[2] / PX;
        const [start, end] = [stops[caret], stops[caret] + CARET];
        const near = start < field.scroll ? start : end > field.scroll + room ? end - room : field.scroll;
        field.scroll = clamp(near, 0, Math.max(0, stops.at(-1) + CARET - room));
        blink();
      };
      input.addEventListener("compositionstart", () => (field.composing = true));
      input.addEventListener("compositionend", () => ((field.composing = false), read()));
      input.addEventListener("input", read);
      input.addEventListener("keyup", read);
      input.addEventListener("select", read);
      document.addEventListener("selectionchange", () => document.activeElement === input && read());
      input.addEventListener("pointerenter", (e) => e.pointerType !== "touch" && part.set({ over: true }));
      input.addEventListener("pointerleave", () => part.set({ over: false }));
      input.addEventListener("focus", () => {
        part.set({ lit: true });
        field.since = performance.now();
        read();
        blink();
      });
      input.addEventListener("blur", () => {
        part.set({ lit: false });
        blink();
      });

      // The letters of the browser are of other widths, so the place of the caret is found here.
      const near = (e) => {
        const x = live.at(e).x - spec.view[0] / PX + field.scroll;
        const stops = type.stops(field.words);
        return stops.reduce((best, at, i) => (Math.abs(at - x) < Math.abs(stops[best] - x) ? i : best), 0);
      };
      const pick = (a, b) => {
        input.setSelectionRange(Math.min(a, b), Math.max(a, b), b < a ? "backward" : "forward");
        read();
      };
      let finger = false;
      input.addEventListener("pointerdown", (e) => (finger = e.pointerType === "touch"));
      input.addEventListener("click", (e) => finger && pick(near(e), near(e)));
      input.addEventListener("mousedown", (e) => {
        if (finger || e.button !== 0) return;
        e.preventDefault();
        input.focus({ preventScroll: true });
        const at = near(e);
        if (e.detail > 1) {
          const word = [...field.words.matchAll(/[\p{L}\p{N}_]+|[^\p{L}\p{N}_]+/gu)].find((m) => at < m.index + m[0].length);
          if (e.detail > 2 || !word) pick(0, field.words.length);
          else pick(word.index, word.index + word[0].length);
          return;
        }
        const anchor = e.shiftKey ? (field.caret === field.from ? field.to : field.from) : at;
        pick(anchor, at);
        const drag = (move) => pick(anchor, near(move));
        addEventListener("mousemove", drag);
        addEventListener("mouseup", () => removeEventListener("mousemove", drag), { once: true });
      });

      const [vx, vy, vw, vh] = spec.view;
      const draw = (now) => {
        const moving = part.draw(now);
        live.within([vx, vy, vw, vh], () => {
          const stops = type.stops(field.words);
          const px = (i) => (stops[i] - field.scroll) * PX;
          if (field.from < field.to) {
            // The first and the last column are covered in part.
            const [from, to] = [clamp(px(field.from), 0, vw), clamp(px(field.to), 0, vw)];
            const [first, last] = [Math.floor(from), Math.floor(to)];
            const column = (x, wide, part) => {
              live.pen.globalAlpha = part;
              if (part >= 0.5 && wide > 0) live.tile(data.chosen[0], vx + x, vy + data.chosen[1], wide);
              live.pen.globalAlpha = 1;
            };
            if (first === last) column(first, 1, to - from);
            else {
              column(first, 1, first + 1 - from);
              column(first + 1, last - first - 1, 1);
              column(last, 1, to - last);
            }
          }
          live.pen.globalAlpha = field.words ? 1 : 0.5;
          type.draw(live, field.words || hint, vx / PX - field.scroll, vy + spec.line);
          live.pen.globalAlpha = 1;
          const gone = performance.now() - field.since;
          const shown = calm.matches || gone >= stop || Math.floor(gone / half) % 2 === 0;
          if (lit() && shown) live.tile(data.caret[0], vx + Math.floor(px(field.caret)), vy + data.caret[1]);
        });
        return moving;
      };
      return { part, draw };
    });
    const paint = (now) => {
      live.tile(data.base, 0, 0);
      return fields.map((field) => field.draw(now)).some(Boolean);
    };
    return { paint, above: live.hover(() => fields.map((field) => field.part)) };
  }

  const KINDS = {
    button: buttons,
    checkbox: toggles,
    switch: toggles,
    slider,
    select,
    menu,
    dialog,
    tooltip,
    counter,
    "scroll-area": scrollArea,
    "virtual-list": virtualList,
    "virtual-grid": virtualGrid,
    "text-field": textField,
  };

  // ---- The start

  const all = [...document.querySelectorAll("[data-live]")]
    .filter((host) => WIDGETS.split(" ").includes(host.dataset.live) && host.querySelector("img"))
    .map((host) => new Live(host));
  if (all.length === 0) return;

  const style = document.createElement("style");
  style.textContent = `
    .live-box { position: absolute; overflow: hidden; }
    .live-stage { position: absolute; left: 0; top: 0; transform-origin: 0 0; font: 16px/1.25 system-ui; text-align: left; -webkit-touch-callout: none; -webkit-user-select: none; user-select: none; }
    .live-box > canvas { position: absolute; max-width: none; opacity: 0; pointer-events: none; }
    .live-on > canvas { opacity: 1; }
    .live-stage .live-part { all: unset; box-sizing: border-box; position: absolute; cursor: pointer; touch-action: manipulation; -webkit-tap-highlight-color: transparent; -webkit-touch-callout: none; }
    .live-stage .live-part:disabled, .live-stage .live-plain { cursor: default; }
    .live-stage .live-part[hidden] { display: none; }
    .live-stage .live-part[type=range] { opacity: 0; }
    .live-stage .live-track { touch-action: pan-y; }
    .live-stage .live-part[type=text] { cursor: text; color: transparent; caret-color: transparent; padding: 0 11px; -webkit-user-select: text; user-select: text; }
    .live-stage .live-part[type=text]::selection { color: transparent; background: transparent; }
    .live-stage .live-scroll { overflow: hidden auto; touch-action: pan-y; scrollbar-width: none; }
    .live-stage .live-scroll::-webkit-scrollbar { display: none; }
    .live-stage .live-asleep { overflow: hidden; }
    .live-stage .live-said { overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
    .live-stage .live-part:focus-visible { outline: 3px solid var(--gold, Highlight); outline-offset: -3px; }
    @media (forced-colors: none) { .live-on .live-part:not(.live-own):focus-visible { outline: none; } }
  `;
  document.head.append(style);

  const idle = window.requestIdleCallback ?? ((then) => setTimeout(then, 200));
  const of = new Map(all.map((live) => [live.host, live]));
  const sight = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        const live = of.get(target);
        live.near = isIntersecting;
        // In a link nothing is loaded before the mouse is there.
        if (isIntersecting && (!live.link || live.widget)) idle(() => live.wake());
      }
    },
    { rootMargin: "300px" },
  );
  for (const live of all) sight.observe(live.host);
  document.addEventListener("tone", () => all.forEach((live) => live.widget && live.wake()));
})();
