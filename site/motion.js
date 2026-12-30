/*
 * motion.js: springs, scrubbable scenes and a rolling counter. No dependencies.
 * Plain script on purpose: it works from file:// and can be pasted into a page.
 * Browser: window.Motion. Node: require('./motion.js').
 */
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.Motion = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  // response: rough seconds to arrive. bounce: 0 = no overshoot, towards 1 = more.
  const PRESETS = Object.freeze({
    track: Object.freeze({ response: 0.16, bounce: 0 }),
    snap: Object.freeze({ response: 0.34, bounce: 0.15 }),
    panel: Object.freeze({ response: 0.45, bounce: 0 }),
    pop: Object.freeze({ response: 0.4, bounce: 0.4 }),
  });

  const clamp = (x, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, x));
  const lerp = (a, b, p) => a + (b - a) * p;
  /** Progress of t through [start, end], clamped to 0..1. */
  const progress = (t, start, end) => (end <= start ? (t >= end ? 1 : 0) : clamp((t - start) / (end - start)));
  /** Gentle start and stop without overshoot. For opacity and colour. */
  const smooth = (p) => { p = clamp(p); return p * p * (3 - 2 * p); };

  function resolve(config) {
    const c = typeof config === 'string' ? PRESETS[config] : config;
    if (!c) throw new Error(`Unknown spring preset: ${config}`);
    const { response, bounce = 0 } = c;
    if (!(response > 0) || !(bounce >= 0 && bounce < 1)) {
      throw new Error('A spring needs response > 0 and 0 <= bounce < 1');
    }
    return { response, bounce };
  }

  /**
   * Exact spring state at time t in seconds. Solved, not simulated, so the
   * result never depends on frame rate or on which frames came before.
   */
  function springAt(t, { from = 0, to = 1, velocity = 0, spring = 'snap' } = {}) {
    const { response, bounce } = resolve(spring);
    if (t <= 0) return { value: from, velocity };
    const w = (2 * Math.PI) / response;
    const zeta = 1 - bounce;
    const x0 = from - to;
    if (zeta === 1) {
      const b = velocity + w * x0;
      const e = Math.exp(-w * t);
      return { value: to + e * (x0 + b * t), velocity: e * (velocity - w * b * t) };
    }
    const a = zeta * w;
    const wd = w * Math.sqrt(1 - zeta * zeta);
    const b = (velocity + a * x0) / wd;
    const e = Math.exp(-a * t);
    const cos = Math.cos(wd * t);
    const sin = Math.sin(wd * t);
    return {
      value: to + e * (x0 * cos + b * sin),
      velocity: e * (velocity * cos - (a * b + x0 * wd) * sin),
    };
  }

  const prefersReducedMotion = () =>
    typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  /**
   * Spring for interactive UI. Retargeting mid-flight keeps the velocity.
   * precision: distance from the target, in the value's own units, that counts as arrived.
   * With reduced motion the value jumps straight to its target.
   */
  function createSpring(initial, { spring = 'snap', onUpdate = () => {}, precision = 0.01 } = {}) {
    let config = resolve(spring);
    let value = initial, velocity = 0, target = initial;
    let from = initial, v0 = 0, startedAt = 0, frame = 0;

    const sample = (now) => {
      ({ value, velocity } = springAt((now - startedAt) / 1000, { from, to: target, velocity: v0, spring: config }));
    };
    const stop = () => { if (frame) { cancelAnimationFrame(frame); frame = 0; } };
    const jump = (next) => {
      stop();
      value = target = from = next;
      velocity = v0 = 0;
      onUpdate(value, velocity);
    };
    const tick = () => {
      sample(performance.now());
      if (Math.abs(value - target) < precision && Math.abs(velocity) < precision * 10) return jump(target);
      frame = requestAnimationFrame(tick);
      onUpdate(value, velocity);
    };

    return {
      get value() { return value; },
      get velocity() { return velocity; },
      get target() { return target; },
      /** Move to next. options.spring changes this spring only; options.velocity is units per second. */
      set(next, options = {}) {
        if (options.spring) config = resolve(options.spring);
        if (prefersReducedMotion()) return jump(next);
        const now = performance.now();
        if (frame) sample(now);
        from = value;
        v0 = options.velocity ?? velocity;
        target = next;
        startedAt = now;
        if (!frame) frame = requestAnimationFrame(tick);
      },
      jump,
      /** Freeze where it is, for example when the user grabs the element. */
      stop() { stop(); velocity = v0 = 0; target = from = value; },
    };
  }

  /** Value at time t from [[time, value], ...], sorted by time. */
  function keyframes(t, frames, ease = smooth) {
    if (t <= frames[0][0]) return frames[0][1];
    for (let i = 1; i < frames.length; i++) {
      const [t1, v1] = frames[i];
      const [t0, v0] = frames[i - 1];
      if (t < t1) return lerp(v0, v1, ease(progress(t, t0, t1)));
    }
    return frames[frames.length - 1][1];
  }

  /** Playback for a scene whose draw(t) depends on nothing but t (seconds). */
  function createScene({ duration, draw, loop = true, onTime = () => {} }) {
    let time = 0, frame = 0, last = 0;
    const show = () => { draw(time); onTime(time); };
    const pause = () => { if (frame) { cancelAnimationFrame(frame); frame = 0; } };
    const tick = (now) => {
      time += Math.max(0, now - last) / 1000;
      last = now;
      const ended = time >= duration;
      if (ended) time = loop ? time % duration : duration;
      frame = ended && !loop ? 0 : requestAnimationFrame(tick);
      show();
    };
    return {
      duration,
      get time() { return time; },
      get playing() { return frame !== 0; },
      seek(t) { time = clamp(t, 0, duration); show(); },
      play() {
        if (frame) return;
        if (time >= duration) time = 0;
        last = performance.now();
        frame = requestAnimationFrame(tick);
      },
      pause,
    };
  }

  /**
   * Rolling counter. Returns a function that shows a number.
   * Text goes in through textContent, so a custom format cannot inject markup.
   */
  function createCounter(el, { format = (n) => String(n), spring = 'panel' } = {}) {
    const doc = el.ownerDocument;
    const make = (css, text) => {
      const node = doc.createElement('span');
      node.style.cssText = css;
      if (text !== undefined) node.textContent = text;
      return node;
    };
    const spoken = make('position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap');
    const visual = make('display:inline-flex;line-height:1.2;font-variant-numeric:tabular-nums;white-space:pre');
    visual.setAttribute('aria-hidden', 'true');
    el.replaceChildren(spoken, visual);
    if (getComputedStyle(el).position === 'static') el.style.position = 'relative';

    const isDigit = (c) => c >= '0' && c <= '9';
    let slots = []; // aligned from the right, so units stay units when the length changes

    const buildSlot = (char) => {
      if (!isDigit(char)) return { char, node: make('', char) };
      const node = make('display:inline-block;height:1.2em;overflow:hidden');
      const strip = make('display:block;will-change:transform');
      for (let d = 0; d < 10; d++) strip.append(make('display:block;height:1.2em', String(d)));
      node.append(strip);
      const move = (v) => { strip.style.transform = `translateY(${-v * 1.2}em)`; };
      const roll = createSpring(Number(char), { spring, precision: 0.002, onUpdate: move });
      move(Number(char));
      return { char, node, roll };
    };

    return (number) => {
      const text = format(number);
      spoken.textContent = text;
      const chars = [...text].reverse();
      const next = chars.map((char, i) => {
        const old = slots[i];
        if (old && old.roll && isDigit(char)) { old.roll.set(Number(char)); old.char = char; return old; }
        return old && old.char === char ? old : buildSlot(char);
      });
      slots.filter((s) => !next.includes(s)).forEach((s) => s.roll && s.roll.stop());
      slots = next;
      visual.replaceChildren(...next.map((s) => s.node).reverse());
    };
  }

  return { PRESETS, clamp, lerp, progress, smooth, springAt, createSpring, keyframes, createScene, createCounter, prefersReducedMotion };
});
