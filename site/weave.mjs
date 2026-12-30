// Weaves small pictures of cloth, as PNG, with nothing but Node. The pattern
// follows from a name, so a news post keeps its cloth for good. It is woven as
// on a loom: the threading says which shaft holds a warp thread, the tie-up
// which shafts a treadle lifts, and the treadling which treadle each weft uses.
import { deflateSync } from "node:zlib";

/** Numbers that look random and are the same for the same name. */
function chance(name) {
  let s = 2166136261;
  for (const c of name) s = Math.imul(s ^ c.charCodeAt(0), 16777619);
  return () => {
    s = Math.imul(s ^ (s >>> 15), 2246822507) + 0x6d2b79f5;
    return ((s ^ (s >>> 13)) >>> 0) / 4294967296;
  };
}

const ORDERS = {
  straight: (i, n) => i % n,
  point: (i, n) => (i % (2 * n - 2) < n ? i % (2 * n - 2) : 2 * n - 2 - (i % (2 * n - 2))),
  herringbone: (i, n) => (Math.floor(i / (2 * n)) % 2 ? n - 1 - ((i + 1) % n) : i % n),
  rosepath: (i, n) => [0, 1, 2, 3, 0, 3, 2, 1, 0, 3, 2, 1, 0, 1, 2, 3].map((x) => x % n)[i % 16],
};

function crc(bytes) {
  let c = ~0;
  for (const b of bytes) {
    c ^= b;
    for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
  }
  return ~c >>> 0;
}

function png(width, height, rgb) {
  const rows = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) rgb.copy(rows, y * (width * 3 + 1) + 1, y * width * 3, (y + 1) * width * 3);
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(rows, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
}

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** A piece of cloth `across` × `down` threads, each thread `size` pixels wide. */
export function weave(name, { across, down, size, warp, weft, order, shafts }) {
  const next = chance(name);
  const names = Object.keys(ORDERS);
  const n = shafts ?? [4, 6, 8][Math.floor(next() * 3)];
  const thread = ORDERS[order ?? names[Math.floor(next() * names.length)]];
  const tread = next() < 0.6 ? thread : ORDERS[names[Math.floor(next() * names.length)]];
  // Each treadle lifts the same run of shafts, moved on by one: a twill.
  const lift = Math.max(1, Math.round(n * (0.3 + next() * 0.35)));
  const extra = n > 4 && next() < 0.6 ? lift + 1 : -1;
  const up = (shaft, treadle) => {
    const k = (shaft - treadle + n * 4) % n;
    return k < lift || k === extra;
  };
  const [a, b] = [rgb(warp), rgb(weft)];
  const [w, h] = [across * size, down * size];
  const out = Buffer.alloc(w * h * 3);
  for (let y = 0; y < h; y++) {
    const j = Math.floor(y / size), fy = (y % size + 0.5) / size - 0.5;
    for (let x = 0; x < w; x++) {
      const i = Math.floor(x / size), fx = (x % size + 0.5) / size - 0.5;
      const over = up(thread(i, n), tread(j, n));
      // The thread on top is round across its width and dips where it goes under the next one.
      const [round, along] = over ? [fx, fy] : [fy, fx];
      const beside = over ? up(thread(i, n), tread(along < 0 ? j + down * n - 1 : j + 1, n)) : !up(thread(along < 0 ? i + across * n - 1 : i + 1, n), tread(j, n));
      const dip = beside ? 0 : Math.max(0, Math.abs(along) - 0.18) * 0.9;
      const light = 1.06 - 1.5 * round * round - 0.16 * round - dip;
      const c = over ? a : b;
      for (let k = 0; k < 3; k++) out[(y * w + x) * 3 + k] = Math.max(0, Math.min(255, c[k] * light));
    }
  }
  return png(w, h, out);
}
