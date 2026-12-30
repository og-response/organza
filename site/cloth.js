// A curtain of shot organza over whatever [data-cloth] holds: two veils on a
// rod that can be pulled aside. The page provides the element and, if
// it likes, a button with [data-pull] that opens and closes the curtain. Without WebGL 2
// the page is the same without the cloth. When the cloth hangs still, no frame
// is drawn.
(() => {
  const VERTEX = `#version 300 es
  layout(location=0) in vec3 at; layout(location=1) in vec3 normal; layout(location=2) in vec2 thread;
  uniform vec2 size, shift; out vec3 n; out vec2 st;
  void main() {
    n = normal; st = thread;
    float near = 1. + at.z * .0006;
    vec2 p = (at.xy + shift - size * vec2(.5, .3)) * near + size * vec2(.5, .3);
    gl_Position = vec4(p.x / size.x * 2. - 1., 1. - p.y / size.y * 2., 0., 1.);
  }`;
  const FRAGMENT = `#version 300 es
  precision highp float;
  in vec3 n; in vec2 st; out vec4 color;
  uniform vec3 warp, weft, seam, shade; uniform vec2 cloth; uniform float dense, sheen, pitch, shadow, gather;
  // How much of a pixel the threads cover: a row of stripes, averaged over the pixel.
  float laid(float x, float wide) {
    float w = max(fwidth(x), 1e-4); vec2 e = vec2(x + w * .5, x - w * .5);
    vec2 sum = floor(e) * wide + min(fract(e), vec2(wide));
    // Threads finer than a pixel are one even tone, or they would shimmer.
    return mix(clamp((sum.x - sum.y) / w, 0., 1.), wide, max(smoothstep(.45, .95, w), gather));
  }
  void main() {
    vec3 m = normalize(n);
    float flat_ = max(abs(m.z), .3);
    if (shadow > 0.) { color = vec4(shade, 1.) * shadow * (1. - exp(-.5 / flat_)); return; }
    float turn = m.x + .35 * m.y;
    float side = smoothstep(-.85, .75, turn + .12 * sin(st.x * .006 + st.y * .003));
    float across = laid(st.x / pitch, .5), down = laid(st.y / pitch, .5);
    float a = across * mix(.18, 1., side), b = down * mix(1., .18, side);
    // A hem at the foot and a selvedge at each side: the cloth is folded over there.
    float hem = max(step(cloth.y - 26., st.y), max(step(st.x, 9.), step(cloth.x - 9., st.x)));
    float cover = 1. - (1. - dense * a) * (1. - dense * b);
    cover = 1. - pow(1. - cover, (1. + hem) / flat_);
    vec3 c = (warp * a + weft * b) / max(a + b, 1e-3);
    float lit = dot(m, normalize(vec3(-.45, -.35, .82)));
    c *= .8 + .3 * lit;
    float glint = pow(max(dot(m, normalize(vec3(-.62, -.18, .76))), 0.), 26.) + .6 * pow(max(dot(m, normalize(vec3(.7, .1, .7))), 0.), 60.);
    c = mix(c, vec3(1.), glint * sheen);
    cover = min(cover + glint * sheen * .25, .97);
    float stitch = step(abs(st.y - cloth.y + 26.), 1.1) * step(fract(st.x / 13.), .6);
    c = mix(c, seam, stitch); cover = max(cover, stitch * .95);
    color = vec4(c * cover, cover);
  }`;
  const ACROSS = 260, DOWN = 30, COLUMNS = 26, ROWS = 12, PLEATS = 9;
  const clamp = (x, a, b) => Math.min(b, Math.max(a, x));

  for (const stage of document.querySelectorAll("[data-cloth]")) hang(stage);

  function hang(stage) {
    const canvas = document.createElement("canvas");
    canvas.className = "cloth";
    canvas.setAttribute("aria-hidden", "true");
    const gl = canvas.getContext("webgl2", { alpha: true, antialias: true, premultipliedAlpha: true });
    const pull = document.querySelector("[data-pull]");
    // Without the cloth there is nothing to pull, so the line that says so goes too.
    const without = () => pull?.closest("p").remove();
    if (!gl || !window.Motion) return without();

    const program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.error(gl.getProgramInfoLog(program));
      return without();
    }
    gl.useProgram(program);
    const uniform = Object.fromEntries(["size", "shift", "warp", "weft", "seam", "shade", "cloth", "dense", "sheen", "pitch", "shadow", "gather"].map((name) => [name, gl.getUniformLocation(program, name)]));

    const order = new Uint16Array((ACROSS - 1) * (DOWN - 1) * 6);
    // Fold after fold, each from top to foot, so that a fold lies whole over the one before it.
    for (let i = 0, k = 0; i < ACROSS - 1; i++) {
      for (let j = 0; j < DOWN - 1; j++) {
        const a = j * ACROSS + i;
        order.set([a, a + 1, a + ACROSS, a + 1, a + ACROSS + 1, a + ACROSS], k);
        k += 6;
      }
    }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, order, gl.STATIC_DRAW);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

    // Each veil has an edge that slides on the rod, as a share of the width,
    // and a coarse net of how far the cloth is from where it hangs at rest.
    const veil = (side, phase) => ({
      side, phase,
      edge: 0, was: 0,
      x: new Float32Array(COLUMNS * ROWS), z: new Float32Array(COLUMNS * ROWS),
      vx: new Float32Array(COLUMNS * ROWS), vz: new Float32Array(COLUMNS * ROWS),
      points: new Float32Array(ACROSS * DOWN * 8),
      buffer: gl.createBuffer(),
    });
    const veils = [veil(-1, 0.6), veil(1, 2.9)];
    const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

    let wide = 0, high = 0, dots = 1;
    const shut = 0.53;
    const drawn = () => (wide < 700 ? 0.075 : 0.095);

    /** Where thread `u` of a veil hangs from the rod. */
    const rod = (v, u) => (v.side < 0 ? (-0.02 + (v.edge + 0.02) * u) * wide : (1.02 - (v.edge + 0.02) * (1 - u)) * wide);

    function shape(v) {
      const width = (v.edge + 0.02) * wide;
      const length = wide * 0.86;
      const crowd = Math.max(length / width, 1.02);
      const deep = (width / (PLEATS * 4.44)) * Math.sqrt(crowd * crowd - 1);
      // More than this and the cloth would fold back over itself, which this net is too coarse for.
      const fold = clamp((crowd - 1) * 0.42, 0.3, 0.6);
      const p = v.points;
      for (let j = 0; j < DOWN; j++) {
        const t = j / (DOWN - 1);
        // Pinched at the rod, free below it, and a little wider at the foot.
        const free = 0.3 + 0.7 * Math.min(1, t * 3.2) + 0.12 * t;
        const row = t * (ROWS - 1), r0 = Math.min(row | 0, ROWS - 2), rf = row - r0;
        for (let i = 0; i < ACROSS; i++) {
          const u = i / (ACROSS - 1);
          // No two pleats are alike: some are wide, some shallow, and they wander on their way down.
          const turn = 6.2832 * PLEATS * u + v.phase + 1.5 * Math.sin(8.3 * u + v.phase) + 0.9 * Math.sin(19 * u + 2 * v.phase) + (0.9 * Math.sin(2.2 * t + 7 * u + v.phase) + 0.5 * Math.sin(3.7 * t - 13 * u)) * t;
          const own = 0.72 + 0.28 * Math.sin(12.7 * u + 3 * v.phase) + 0.14 * Math.sin(31 * u + v.phase + 1.4 * t);
          const col = u * (COLUMNS - 1), c0 = Math.min(col | 0, COLUMNS - 2), cf = col - c0, at = r0 * COLUMNS + c0;
          const mix = (f) => (f[at] * (1 - cf) + f[at + 1] * cf) * (1 - rf) + (f[at + COLUMNS] * (1 - cf) + f[at + COLUMNS + 1] * cf) * rf;
          const o = (j * ACROSS + i) * 8;
          p[o] = rod(v, u) + (width / (6.2832 * PLEATS)) * fold * free * own * Math.sin(turn) + mix(v.x);
          p[o + 1] = t * (high - 20) + Math.sin(turn) * 6 * t + 9 * t * Math.sin(5 * u + v.phase);
          p[o + 2] = deep * free * own * Math.cos(turn) + mix(v.z);
          p[o + 6] = u * length;
          p[o + 7] = t * high;
        }
      }
      for (let j = 0; j < DOWN; j++) {
        for (let i = 0; i < ACROSS; i++) {
          const o = (j * ACROSS + i) * 8;
          const l = i ? o - 8 : o, r = i < ACROSS - 1 ? o + 8 : o, a = j ? o - ACROSS * 8 : o, b = j < DOWN - 1 ? o + ACROSS * 8 : o;
          const ux = p[r] - p[l], uy = p[r + 1] - p[l + 1], uz = p[r + 2] - p[l + 2];
          const vx = p[b] - p[a], vy = p[b + 1] - p[a + 1], vz = p[b + 2] - p[a + 2];
          const x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
          const s = 1 / (Math.hypot(x, y, z) || 1);
          p[o + 3] = x * s;
          p[o + 4] = y * s;
          p[o + 5] = z * s;
        }
      }
    }

    /** One step of the net. The rod drags the cloth along, its weight pulls it back. */
    function step(v, dt) {
      const slid = v.edge - v.was;
      v.was = v.edge;
      let loud = 0;
      for (let j = 1; j < ROWS; j++) {
        const t = j / (ROWS - 1), up = (1.12 - t + 0.5 / ROWS) * 950, low = (1.12 - t - 0.5 / ROWS) * 950;
        for (let i = 0; i < COLUMNS; i++) {
          const o = j * COLUMNS + i, u = i / (COLUMNS - 1);
          const moved = slid * wide * (v.side < 0 ? u : u - 1) * Math.min(1, t * 1.5) * 0.8;
          v.x[o] = clamp(v.x[o] - moved, -wide * 0.2, wide * 0.2);
          for (const [d, s] of [[v.x, v.vx], [v.z, v.vz]]) {
            const under = j < ROWS - 1 ? low * (d[o + COLUMNS] - d[o]) : 0;
            const left = i ? d[o - 1] : d[o], right = i < COLUMNS - 1 ? d[o + 1] : d[o];
            s[o] += (up * (d[o - COLUMNS] - d[o]) + under + 420 * (left + right - 2 * d[o]) - 3.4 * s[o]) * dt;
          }
        }
      }
      for (let o = COLUMNS; o < v.x.length; o++) {
        v.x[o] += v.vx[o] * dt;
        v.z[o] += v.vz[o] * dt;
        loud = Math.max(loud, Math.abs(v.vx[o]) + Math.abs(v.vz[o]), Math.abs(v.x[o]) * 2);
      }
      return loud;
    }

    let colors;
    const read = () => {
      const style = getComputedStyle(document.documentElement);
      const of = (name) => {
        const n = parseInt(style.getPropertyValue(name).trim().slice(1), 16);
        return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
      };
      const dark = of("--page")[0] < 0.5;
      colors = { warp: of("--warp"), weft: of("--gold"), ink: dark ? [0.01, 0.02, 0.09] : of("--ink"), dark };
    };

    function draw() {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.uniform2f(uniform.size, wide, high);
      gl.uniform2f(uniform.cloth, wide * 0.86, high);
      gl.uniform1f(uniform.dense, colors.dark ? 0.58 : 0.6);
      gl.uniform1f(uniform.sheen, colors.dark ? 0.42 : 0.7);
      gl.uniform1f(uniform.pitch, dots > 1 ? 1.9 : 3);
      gl.uniform3fv(uniform.shade, colors.ink);
      for (const v of veils) {
        shape(v);
        gl.bindBuffer(gl.ARRAY_BUFFER, v.buffer);
        gl.bufferData(gl.ARRAY_BUFFER, v.points, gl.DYNAMIC_DRAW);
      }
      for (const shadow of [colors.dark ? 0.32 : 0.1, 0]) {
        for (const v of veils) {
          gl.bindBuffer(gl.ARRAY_BUFFER, v.buffer);
          for (const [i, n, o] of [[0, 3, 0], [1, 3, 12], [2, 2, 24]]) {
            gl.enableVertexAttribArray(i);
            gl.vertexAttribPointer(i, n, gl.FLOAT, false, 32, o);
          }
          gl.uniform1f(uniform.shadow, shadow);
          // Pushed together, the cloth lies in so many layers that single threads are lost.
          gl.uniform1f(uniform.gather, clamp((0.34 - v.edge) / 0.16, 0, 1));
          gl.uniform2f(uniform.shift, shadow ? 14 : 0, shadow ? 10 : 0);
          // The two veils are one cloth, hung the other way round.
          gl.uniform3fv(uniform.warp, v.side < 0 ? colors.warp : colors.weft);
          gl.uniform3fv(uniform.weft, v.side < 0 ? colors.weft : colors.warp);
          gl.uniform3fv(uniform.seam, v.side < 0 ? colors.weft : colors.warp);
          gl.drawElements(gl.TRIANGLES, order.length, gl.UNSIGNED_SHORT, 0);
        }
      }
    }

    let frame = 0, last = 0, seen = false, held = null, due = 0;
    const springs = veils.map((v) => Motion.createSpring(shut, { spring: { response: 1.5, bounce: 0 }, precision: 0.0004, onUpdate: (x) => ((v.edge = x), wake()) }));
    const wake = () => {
      if (!frame && seen && wide) {
        last = 0;
        frame = requestAnimationFrame(tick);
      }
    };
    function tick(now) {
      const passed = last ? Math.min((now - last) / 1000, 0.05) : 1 / 60;
      last = now;
      due += passed;
      let loud = 0;
      while (due > 0) {
        for (const v of veils) loud = Math.max(loud, step(v, 1 / 120));
        due -= 1 / 120;
      }
      if (still()) for (const v of veils) for (const f of [v.x, v.z, v.vx, v.vz]) f.fill(0);
      draw();
      const moving = springs.some((s, i) => Math.abs(s.target - veils[i].edge) > 0.0004);
      frame = seen && (loud > 1.2 || moving || held) && !(still() && !moving && !held) ? requestAnimationFrame(tick) : 0;
    }

    const say = (open) => pull && (pull.textContent = open ? "close the curtain" : "open the curtain");
    function go(open, spring = { response: 1.5, bounce: 0 }) {
      springs.forEach((s) => s.set(open ? drawn() : shut, { spring }));
      say(open);
    }
    pull?.addEventListener("click", () => go(!veils.some((v, i) => springs[i].target < 0.4)));

    // ---- The hand

    const where = (e) => {
      const box = stage.getBoundingClientRect();
      return [e.clientX - box.left, e.clientY - box.top];
    };
    const under = (x) => veils.findIndex((v) => (v.side < 0 ? x < v.edge * wide + 14 : x > wide - v.edge * wide - 14));
    let hand = null;
    stage.addEventListener("pointerdown", (e) => {
      if (e.button) return;
      const [x] = where(e);
      const i = under(x);
      if (i < 0) return;
      held = { i, x, edge: veils[i].edge, id: e.pointerId, past: [[e.timeStamp, x]] };
      springs[i].stop();
      stage.setPointerCapture(e.pointerId);
      stage.dataset.held = "";
      wake();
    });
    stage.addEventListener("pointermove", (e) => {
      const [x, y] = where(e);
      if (hand && !still()) {
        const dx = clamp(x - hand[0], -60, 60), dy = clamp(y - hand[1], -60, 60);
        for (const v of veils) {
          for (let j = 1; j < ROWS; j++) {
            for (let i = 0; i < COLUMNS; i++) {
              const o = j * COLUMNS + i;
              const ax = rod(v, i / (COLUMNS - 1)) + v.x[o] - x, ay = (j / (ROWS - 1)) * high - y;
              const near = Math.exp(-(ax * ax + ay * ay) / 13000);
              v.vx[o] += dx * near * 3.2;
              v.vz[o] += (Math.abs(dx) + Math.abs(dy)) * near * 4;
            }
          }
        }
        if (under(x) >= 0) wake();
      }
      hand = [x, y];
      if (held) {
        const v = veils[held.i];
        held.past = [...held.past, [e.timeStamp, x]].filter(([t]) => e.timeStamp - t < 80);
        const to = held.edge - ((x - held.x) / wide) * v.side;
        const inside = clamp(to, 0.07, 0.62);
        springs[held.i].jump(inside + (to - inside) * 0.25);
      } else stage.dataset.over = under(x) >= 0 ? "cloth" : "";
    });
    const drop = () => {
      if (!held) return;
      const { i, past } = held;
      const [a, b] = [past[0], past.at(-1)];
      const speed = b[0] > a[0] ? (-((b[1] - a[1]) / wide) * veils[i].side * 1000) / (b[0] - a[0]) : 0;
      held = null;
      delete stage.dataset.held;
      springs[i].set(clamp(veils[i].edge + speed * 0.16, drawn(), shut), { velocity: speed, spring: { response: 0.8, bounce: 0.1 } });
      say(springs.some((s) => s.target < 0.4));
    };
    stage.addEventListener("pointerup", drop);
    stage.addEventListener("pointercancel", drop);
    stage.addEventListener("pointerleave", () => (hand = null));

    // ---- Size, tone and view

    new ResizeObserver(() => {
      wide = stage.clientWidth;
      high = stage.clientHeight;
      dots = Math.min(devicePixelRatio || 1, 2);
      canvas.width = Math.round(wide * dots);
      canvas.height = Math.round(high * dots);
      for (const v of veils) v.was = v.edge;
      if (seen) draw();
    }).observe(stage);
    document.addEventListener("tone", () => (read(), draw()));
    canvas.addEventListener("webglcontextlost", () => canvas.remove());

    read();
    for (const v of veils) v.edge = v.was = shut;

    stage.append(canvas);
    let first = true;
    new IntersectionObserver(([entry]) => {
      seen = entry.isIntersecting;
      if (!seen) return;
      wide ||= stage.clientWidth;
      high ||= stage.clientHeight;
      wake();
      if (first) {
        first = false;
        if (stage.dataset.cloth === "shut") return say(false);
        if (still()) return springs.forEach((s) => s.jump(drawn())), say(true);
        setTimeout(() => go(true, { response: 2.6, bounce: 0 }), 500);
      }
    }).observe(stage);
    say(true);

  }
})();
