// Writes skills/organza/references/api.md: every public item of the crates an
// app uses, one line each, with the first sentence of its documentation. An
// agent reads it so that it never has to guess a name.
//   node skills/api.mjs            writes the file
//   node skills/api.mjs --check    fails if the file is out of date
// The list comes from the compiler (rustdoc's JSON), so it cannot miss a
// method. That output is unstable: RUSTC_BOOTSTRAP lets the stable compiler
// write it, for the documentation only.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..");
const target = process.env.CARGO_TARGET_DIR ?? join(repo, "target");
const file = join(here, "organza/references/api.md");

const CRATES = [
  ["organza", "The core: nodes, styles, text, input. The same on every system."],
  ["organza-widgets", "Widgets drawn from a `Theme`."],
  ["organza-shaders", "Moving backgrounds for `El::bg_shader`."],
  ["organza-desktop", "The window on macOS, Windows and Linux, and `Headless`, which draws without one."],
  ["organza-markdown", "Markdown as selectable text."],
  ["organza-terminal", "A terminal, with a program that runs in it or with what the app feeds it."],
  ["organza-devtools", "The inspector of a running app, and what lets an agent use it. For debug builds."],
];
/** What an app needs first. The rest follows in the order of the crate. */
const FIRST = ["div", "text", "rich_text", "span", "text_input", "img", "icon", "canvas", "El", "Slot", "Ui", "Theme", "Value"];
/** For those who write a window or a renderer, not an app. */
const INNER = new Set(["font_tables", "hash", "scene", "Shelves", "Room", "Edge", "Shell", "Turn", "Wheel", "Renderer", "Text", "AccessNode", "FrameStats", "LayerKind", "Refine", "Handler", "Painter"]);

const args = (a) => {
  if (!a) return "";
  if (a.parenthesized) return `(${a.parenthesized.inputs.map(type).join(", ")})${a.parenthesized.output ? ` -> ${type(a.parenthesized.output)}` : ""}`;
  const list = [
    ...(a.angle_bracketed?.args ?? []).map((x) => (x.type ? type(x.type) : (x.lifetime ?? x.const?.expr ?? "_"))),
    ...(a.angle_bracketed?.constraints ?? []).map((c) => `${c.name} = ${c.binding.equality?.type ? type(c.binding.equality.type) : "_"}`),
  ];
  return list.length ? `<${list.join(", ")}>` : "";
};
const path = (p) => p.path.split("::").at(-1) + args(p.args);
const bound = (b) => (b.trait_bound ? path(b.trait_bound.trait) : (b.outlives ?? ""));
const bounds = (list) => list.map(bound).filter((b) => b && b !== "'static").join(" + ") || "'static";
function type(t) {
  const [[kind, v]] = Object.entries(t);
  switch (kind) {
    case "resolved_path": return path(v);
    case "generic": case "primitive": return v === "never" ? "!" : v;
    case "borrowed_ref": return `&${v.is_mutable ? "mut " : ""}${type(v.type)}`;
    case "tuple": return `(${v.map(type).join(", ")})`;
    case "slice": return `[${type(v)}]`;
    case "array": return `[${type(v.type)}; ${v.len}]`;
    case "impl_trait": return `impl ${bounds(v)}`;
    case "dyn_trait": return `dyn ${v.traits.map((x) => path(x.trait)).join(" + ")}`;
    case "qualified_path": return `${type(v.self_type)}::${v.name}`;
    case "function_pointer": return `fn(${v.sig.inputs.map(([, x]) => type(x)).join(", ")})${v.sig.output ? ` -> ${type(v.sig.output)}` : ""}`;
    default: throw new Error(`a type of the kind "${kind}" is new to this script`);
  }
}
function signature({ name, inner: { function: f } }, self = "") {
  const inputs = f.sig.inputs.map(([n, t]) => {
    if (n !== "self") return `${n}: ${type(t)}`;
    return t.generic ? "self" : `&${t.borrowed_ref?.is_mutable ? "mut " : ""}self`;
  });
  const generics = f.generics.params.filter((p) => p.kind.type && !p.kind.type.is_synthetic).map((p) => p.name + (p.kind.type.bounds.length ? `: ${bounds(p.kind.type.bounds)}` : ""));
  const where = f.generics.where_predicates.filter((w) => w.bound_predicate).map((w) => `${type(w.bound_predicate.type)}: ${bounds(w.bound_predicate.bounds)}`);
  const out = f.sig.output ? type(f.sig.output) : "";
  return `${self}${name}${generics.length ? `<${generics.join(", ")}>` : ""}(${inputs.join(", ")})${out ? ` -> ${out}` : ""}${where.length ? ` where ${where.join(", ")}` : ""}`;
}
/** The first sentence, on one line. */
const first = (docs) => {
  const text = (docs ?? "").split(/\n\s*\n/)[0].replace(/\s+/g, " ").trim().replace(/\[(`[^`]*`|[^\]]*)\](?:\([^)]*\))?/g, "$1");
  return text.match(/^.*?[.!?](?=\s+[A-Z`]|$)/)?.[0] ?? text;
};
const line = (code, docs) => `- \`${code}\`${first(docs) ? ` ${first(docs)}` : ""}`.trimEnd();

/** The items of a crate, with what it passes on from another one left out. */
function items(d) {
  const found = [];
  const walk = (ids, prefix) => {
    for (const id of ids) {
      const item = d.index[id];
      if (!item) continue;
      const [[kind, v]] = Object.entries(item.inner);
      if (kind === "use") {
        const to = d.index[v.id];
        if (to) found.push([to, prefix]);
        else if (d.system) found.push(...items(d.system).filter(([x]) => x.name === v.name && !d.known.has(x.name)));
      } else if (kind === "module") {
        if (!INNER.has(item.name)) walk(v.items, `${prefix}${item.name}::`);
      } else {
        found.push([item, prefix]);
      }
    }
  };
  walk(d.index[d.root].inner.module.items, "");
  return found.filter(([item]) => !INNER.has(item.name));
}

function describe(d, [item, prefix]) {
  const [[kind, v]] = Object.entries(item.inner);
  const name = prefix + item.name;
  const methods = (impls) =>
    impls.map((id) => d.index[id]?.inner.impl).filter((i) => i && !i.trait).flatMap((i) => i.items.map((id) => d.index[id])).filter((i) => i?.inner.function && i.visibility === "public" && !/^For a platform crate/.test(i.docs ?? ""));
  const constants = (impls) =>
    impls.map((id) => d.index[id]?.inner.impl).filter((i) => i && !i.trait).flatMap((i) => i.items.map((id) => d.index[id])).filter((i) => i?.inner.assoc_const && i.visibility === "public").map((c) => line(`${item.name}::${c.name}: ${type(c.inner.assoc_const.type)}`, c.docs));
  if (kind === "function") return { short: line(signature(item, prefix), item.docs) };
  if (kind === "constant") return { short: line(`${name}: ${type(v.type)}`, item.docs) };
  if (kind === "type_alias") return { short: line(`type ${name} = ${type(v.type)}`, item.docs) };
  if (kind === "macro") return { short: line(`${name}!`, item.docs) };
  if (kind === "struct") {
    const fields = (v.kind.plain?.fields ?? []).map((id) => d.index[id]).filter((f) => f?.visibility === "public");
    const all = methods(v.impls);
    const isNew = v.impls.some((id) => d.index[id]?.inner.impl.trait?.path === "Default");
    const head = `### ${name}\n\n${first(item.docs)}${isNew ? " Has `Default`." : ""}`;
    const own = fields.map((f) => line(`.${f.name}: ${type(f.inner.struct_field)}`, f.docs));
    // Nearly all methods of an element take it and give it back.
    const chain = (m) => m.inner.function.sig.inputs[0]?.[0] === "self" && m.inner.function.sig.output?.generic === "Self";
    const said = all.map((m) => line(signature(m).replace(/\(self(?:, )?/, "(").replace(chain(m) ? / -> Self$/ : /$^/, "").replace(/^/, m.inner.function.sig.inputs[0]?.[0] === "self" ? "." : `${item.name}::`), m.docs));
    return { long: [head, [...own, ...constants(v.impls), ...said].join("\n")].filter(Boolean).join("\n\n") };
  }
  if (kind === "enum") {
    const variants = v.variants.map((id) => d.index[id]).map((x) => {
      const k = x.inner.variant.kind;
      const of = k === "plain" ? "" : k.tuple ? `(${k.tuple.map((id) => (id === null ? "_" : type(d.index[id].inner.struct_field))).join(", ")})` : ` { ${k.struct.fields.map((id) => `${d.index[id].name}: ${type(d.index[id].inner.struct_field)}`).join(", ")} }`;
      return [`${x.name}${of}`, x.docs];
    });
    // What a variant holds is told with it. Plain names that say it all stay on one line.
    const isPlain = v.variants.every((id) => d.index[id].inner.variant.kind === "plain");
    const told = isPlain ? ` One of ${variants.map(([code]) => `\`${code}\``).join(", ")}.` : `\n\n${variants.map(([code, docs]) => line(`${item.name}::${code}`, docs)).join("\n")}`;
    const all = constants(v.impls).concat(methods(v.impls).map((m) => line(`${m.inner.function.sig.inputs[0]?.[0] === "self" ? "." : `${item.name}::`}${signature(m).replace(/\(self(?:, )?/, "(")}`, m.docs)));
    return { long: `### ${name}\n\n${first(item.docs)}${told}${all.length ? `${isPlain ? "\n" : ""}\n${all.join("\n")}` : ""}` };
  }
  if (kind === "trait") {
    const all = v.items.map((id) => d.index[id]).filter((i) => i.inner.function).map((m) => line(`fn ${signature(m)}${m.inner.function.has_body ? " { … }" : ""}`, m.docs));
    return { long: `### trait ${name}\n\n${first(item.docs)}${all.length ? `\n\n${all.join("\n")}` : ""}` };
  }
  return {};
}

const rustdoc = (crate) => {
  execFileSync("cargo", ["rustdoc", "-q", "--offline", "-p", crate, "--lib", "--", "-Z", "unstable-options", "--output-format", "json"], { cwd: repo, stdio: "inherit", env: { ...process.env, RUSTC_BOOTSTRAP: "1", CARGO_TARGET_DIR: target } });
  return JSON.parse(readFileSync(join(target, `doc/${crate.replaceAll("-", "_")}.json`)));
};
const known = new Set();
const parts = CRATES.map(([crate, about]) => {
  const d = rustdoc(crate);
  // The window has the same functions on each system: those of this one are read.
  if (crate === "organza-desktop") Object.assign(d, { known, system: rustdoc({ darwin: "organza-macos", win32: "organza-windows" }[process.platform] ?? "organza-linux") });
  const place = ([item]) => (FIRST.indexOf(item.name) + 1 || 99);
  const own = items(d).filter(([x]) => !/^For a platform crate/.test(x.docs ?? ""));
  for (const [x] of own) known.add(x.name);
  const all = own.map((x, i) => [x, i]).sort(([a, i], [b, j]) => place(a) - place(b) || i - j).map(([x]) => describe(d.index[x[0].id] === x[0] ? d : d.system, x));
  const short = all.flatMap((x) => x.short ?? []), long = all.flatMap((x) => x.long ?? []);
  return `## ${crate}\n\n${about}\n\n${short.join("\n")}\n\n${long.join("\n\n")}`;
});
const text = `# Organza: every public name

Written by \`node skills/api.mjs\` from the sources: do not change it by hand. If a method is not here, it does not exist.
Search it before you write a call (\`grep -n "padding" api.md\`). A method that starts with a dot is called on a value of
the type above it. If no result is shown, it gives the value back, so calls chain. Lengths are \`f32\` in points.

${parts.join("\n\n").replace(/\n{3,}/g, "\n\n")}
`;
if (process.argv.includes("--check")) {
  if (!existsSync(file) || readFileSync(file, "utf8") !== text) {
    console.error("skills/organza/references/api.md is out of date: run node skills/api.mjs");
    process.exit(1);
  }
} else {
  writeFileSync(file, text);
  console.log(`${text.split("\n").length} lines, ${Math.round(text.length / 1024)} KB`);
}
