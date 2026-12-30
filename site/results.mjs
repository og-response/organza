// Reads the numbers of the page "Results" from the tables of BENCHMARKS.md and docs/COMPARISON-BLOOD.md, so the page
// cannot say something else than they do. It stops the build when a table is not where it was.

export const NAMES = {
  Spinner: "Spinner",
  ScrollSidebar: "Scroll the sidebar",
  ScrollPage: "Scroll a page",
  ScrollTable: "Scroll a table",
  RefreshTable: "Refresh a table",
  ScrollList: "Scroll a list",
  WorkspaceQuotes: "Trading: quotes",
  WorkspaceScroll: "Trading: scroll",
  WorkspaceHover: "Trading: hover",
};
export const SCENES = Object.values(NAMES);

const cells = (line) => line.split("|").slice(1, -1).map((cell) => cell.trim());

/** The nine rows of the first table after `mark` that has all of `heads` in its first line. */
function table(text, mark, ...heads) {
  const from = text.indexOf(mark);
  if (from < 0) throw new Error(`No "${mark}" for the results`);
  const lines = text.slice(from).split("\n");
  const at = lines.findIndex((line) => line.startsWith("|") && heads.every((head) => cells(line).some((cell) => cell.startsWith(head))));
  if (at < 0) throw new Error(`After "${mark}" no table has ${heads.join(", ")}`);
  const names = cells(lines[at]);
  const rows = new Map();
  for (let i = at + 2; lines[i]?.startsWith("|"); i++) {
    const [name, ...rest] = cells(lines[i]);
    rows.set(NAMES[name] ?? name, rest);
  }
  /** The numbers of one column, a list for each scene. */
  return (head, pick = (cell) => cell.split("/")) => {
    const column = names.findIndex((name) => name.startsWith(head)) - 1;
    if (column < 0) throw new Error(`After "${mark}" no column is called ${head}`);
    return SCENES.map((scene) => {
      const row = rows.get(scene);
      if (!row) throw new Error(`After "${mark}" there is no ${scene}`);
      return [pick(row[column], row, column)].flat().map((value) => Number(String(value).match(/[\d.]+/)?.[0] ?? NaN));
    });
  };
}

/** Every measurement that the page can show. */
export function results(benchmarks, blood) {
  const panels = table(benchmarks, "### Each panel drawn once", "2×, before");
  const mac = table(benchmarks, "### Against GPUI Fast of 29 December", "Frames a second", "CPU p95");
  const card = table(benchmarks, "The discrete GPU:", "GPU time per frame");
  const warp = table(benchmarks, "WARP, without a video card:", "GPU time per frame");
  const linux = table(benchmarks, "### Linux once more, 30 December 2026", "Main thread");
  const three = table(benchmarks, "### All three again, 30 December 2026", "Windows, fps");
  const own = table(blood, "## The same busy pages in both", "Instructions");
  const time = table(blood, "CPU time for a frame, in ms:", "Mac", "Linux", "Windows");
  const other = (cell) => cell.split("/").reverse();

  // The table of frames and memory has two heads: a system is two columns wide.
  const wide = blood.slice(blood.indexOf("Frames a second, of 120 that were asked for")).split("\n").filter((line) => line.startsWith("|"));
  const pairs = (column) => SCENES.map((scene) => {
    const line = wide.slice(0, 12).find((row) => cells(row)[0] === scene);
    if (!line) throw new Error(`docs/COMPARISON-BLOOD.md: no frames for ${scene}`);
    return cells(line)[column].match(/[\d.]+/g).map(Number).reverse();
  });

  const GPUI = ["Organza", "GPUI Fast", "GPUI"];
  const BLOOD = ["Organza", "Blood"];
  const of = (path, hash) => `https://github.com/og-response/organza/blob/main/${path}#${hash}`;
  const cpu = (rows, about) => ({ name: "CPU time", unit: "ms", about, rows });
  const gpu = (rows, about) => ({ name: "GPU time", unit: "µs", about, rows });
  const memory = (rows, about) => ({ name: "Memory", unit: "MB", about, rows });
  const frames = (rows, asked, about) => ({ name: "Frames", unit: "fps", more: true, asked, about, rows });
  const sets = [
    {
      against: "GPUI", place: "Mac", programs: GPUI.slice(0, 2), source: of("BENCHMARKS.md", "against-gpui-fast-of-29-december"),
      about: "A Mac with an M5 Max and a display of 120 Hz, on 29 December 2026. Zed's GPUI was not measured that day.",
      measures: [
        cpu(mac("CPU p95"), "Main thread, for one frame. 95 of 100 frames took less."),
        gpu(panels("2×, before", (cell, row, column) => [cell.split("→")[1], row[column + 2]]), "For one frame at two pixels per point."),
        memory(mac("Memory"), "The whole program while it draws the page."),
        frames(mac("Frames a second"), 120, "Drawn, of 120 that the display shows. The quotes and the table have fewer to show."),
      ],
    },
    {
      against: "GPUI", place: "Windows", programs: GPUI, source: of("BENCHMARKS.md", "warp-and-a-discrete-gpu-30-december-2026"),
      about: "A PC with 16 threads and a discrete GPU, through a remote session, on 30 December 2026.",
      measures: [
        cpu(card("CPU time per frame"), "The whole program, for one frame."),
        gpu(card("GPU time per frame"), "For one frame. Another program used about a third of the GPU."),
        memory(card("Private bytes"), "Private bytes while it draws the page."),
      ],
    },
    {
      against: "GPUI", place: "Windows, no GPU", programs: GPUI, source: of("BENCHMARKS.md", "warp-and-a-discrete-gpu-30-december-2026"),
      about: "The same PC, but the processor draws, as on a server or in a virtual machine.",
      measures: [
        cpu(warp("CPU time per frame"), "The whole program, for one frame."),
        memory(warp("Private bytes"), "Private bytes while it draws the page."),
        frames(three("Windows, fps"), 60, "Drawn, of 60 that were asked for, on a machine of GitHub with 4 threads."),
      ],
    },
    {
      against: "GPUI", place: "Linux, no GPU", programs: GPUI, source: of("BENCHMARKS.md", "linux-once-more-30-december-2026"),
      about: "A machine of GitHub with 4 threads and a software GPU, on 30 December 2026.",
      measures: [
        cpu(linux("Main thread"), "Main thread, for one frame, the median."),
        memory(linux("Memory"), "The whole program while it draws the page."),
        frames(linux("Frames a second"), 60, "Drawn, of 60 that were asked for. GPUI waits 16 ms after a frame, which makes 62."),
      ],
    },
    {
      against: "Blood", place: "Mac", programs: BLOOD, source: of("docs/COMPARISON-BLOOD.md", "the-same-busy-pages-in-both"),
      about: "A Mac with an M5 Max. Both drew into a texture, without a window.",
      measures: [
        cpu(own("CPU time", other), "The whole program, for one frame."),
        { ...gpu(own("GPU time", other), "For one frame. In four pages the ranges of the two overlap."), unit: "ms" },
        memory(own("Memory", other), "The whole program while it draws the page."),
      ],
    },
    {
      against: "Blood", place: "Windows, no GPU", programs: BLOOD, source: of("docs/COMPARISON-BLOOD.md", "the-same-pages-on-three-systems"),
      about: "A machine of GitHub, on 30 December 2026. Blood was not measured on Windows with a GPU.",
      measures: [
        cpu(time("Windows", other), "The whole program, for one frame."),
        memory(pairs(6), "The whole program while it draws the page."),
        frames(pairs(5), 120, "Drawn, of 120 that were asked for. The quotes and the table have fewer to show."),
      ],
    },
    {
      against: "Blood", place: "Linux, no GPU", programs: BLOOD, source: of("docs/COMPARISON-BLOOD.md", "the-same-pages-on-three-systems"),
      about: "A machine of GitHub with a software GPU, on 30 December 2026.",
      measures: [
        cpu(time("Linux", other), "The whole program, for one frame."),
        memory(pairs(4), "The whole program while it draws the page."),
        frames(pairs(3), 120, "Drawn, of 120 that were asked for. The quotes and the table have fewer to show."),
      ],
    },
  ];
  for (const { against, place, programs, measures } of sets)
    for (const { name, rows } of measures)
      if (rows.some((row) => row.length !== programs.length || row.some((value) => !(value > 0)))) throw new Error(`${against}, ${place}, ${name}: ${JSON.stringify(rows)}`);
  return sets;
}

/** The same numbers as Markdown. */
export const asTables = (sets) =>
  sets
    .map(({ against, place, about, programs, measures }) => `### ${place}, against ${against}\n\n${about} Each cell is ${programs.join(" / ")}.\n\n| Page | ${measures.map((m) => `${m.name}, ${m.unit}`).join(" | ")} |\n| --- |${" --- |".repeat(measures.length)}\n${SCENES.map((scene, i) => `| ${scene} | ${measures.map((m) => m.rows[i].join(" / ")).join(" | ")} |`).join("\n")}`)
    .join("\n\n");
