// Builds what we tell people and agents to write: every block of Rust in
// SKILL.md, references/recipes.md and docs/GUIDE.md, and the starter project
// with its tests and its picture. Against this checkout and offline. A block that
// names organza_macos is built on a Mac alone.
//   node skills/check.mjs [--keep-pictures DIR]
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..");
const work = join(process.env.CARGO_TARGET_DIR ?? join(repo, "target"), "skill-check");
const pictures = process.argv.includes("--keep-pictures") ? process.argv[process.argv.indexOf("--keep-pictures") + 1] : null;
const crate = (name) => `${name} = { path = ${JSON.stringify(join(repo, "crates", name))} }`;
const cargo = (dir, ...args) => execFileSync("cargo", args, { cwd: dir, stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: join(work, "target"), RUSTFLAGS: "-D warnings -A dead_code" } });
const ours = readFileSync(join(repo, "Cargo.lock"));

rmSync(join(work, "blocks"), { recursive: true, force: true });
rmSync(join(work, "starter"), { recursive: true, force: true });
mkdirSync(join(work, "blocks/src"), { recursive: true });
const files = ["skills/organza/SKILL.md", "skills/organza/references/recipes.md", "docs/GUIDE.md"];
let all = "";
let count = 0;
let left = 0;
for (const file of files) {
  let title = "";
  let code = null;
  for (const [n, line] of readFileSync(join(repo, file), "utf8").split("\n").entries()) {
    if (code === null) {
      title = line.match(/^#+ (.*)/)?.[1] ?? title;
      if (line === "```rust") code = [];
    } else if (line === "```") {
      const text = code.join("\n");
      // It names a crate that is not ours, and a program has one of them.
      if (text.includes("#[global_allocator]")) {
        code = null;
        continue;
      }
      if (process.platform !== "darwin" && text.includes("organza_macos")) {
        left++;
        code = null;
        continue;
      }
      const name = `b${++count}`;
      writeFileSync(join(work, `blocks/src/${name}.rs`), `// ${file}, line ${n + 1 - code.length}: ${title}\n${text}\n`);
      all += `mod ${name};\n`;
      code = null;
    } else code.push(line);
  }
}
writeFileSync(join(work, "blocks/src/lib.rs"), all);
writeFileSync(join(work, "blocks/Cargo.toml"), `[package]\nname = "blocks"\nversion = "0.0.0"\nedition = "2024"\n\n[dependencies]\n${["organza", "organza-desktop", "organza-macos", "organza-widgets", "organza-markdown", "organza-files", "organza-shaders", "organza-terminal", "organza-reload", "organza-devtools"].map(crate).join("\n")}\n\n[workspace]\n`);
writeFileSync(join(work, "blocks/Cargo.lock"), ours);
cargo(join(work, "blocks"), "test", "-q", "--offline");

cpSync(join(here, "organza/assets/starter"), join(work, "starter"), { recursive: true });
const toml = join(work, "starter/Cargo.toml");
writeFileSync(toml, readFileSync(toml, "utf8").replace(/^(organza[\w-]*) = \{ git.*$/gm, (_, name) => crate(name)));
writeFileSync(join(work, "starter/Cargo.lock"), ours);
cargo(join(work, "starter"), "test", "-q", "--offline");
// An app has no rustfmt.toml. Without this one, that of the repository counts when the target is inside it.
writeFileSync(join(work, "starter/rustfmt.toml"), "");
cargo(join(work, "starter"), "fmt", "--check");
for (const [name, ...more] of [["light"], ["dark", "--dark"]]) {
  const file = join(work, `starter-${name}.png`);
  cargo(join(work, "starter"), "run", "-q", "--offline", "--", "--shot", file, ...more);
  if (statSync(file).size < 2000) throw new Error(`${file} is empty`);
  if (pictures) copyFileSync(file, join(pictures, `starter-${name}.png`));
}
console.log(`${count} blocks and the starter project build, and its tests pass${left ? `. ${left} are for a Mac alone` : ""}`);
