// The Markdown that the documents of this repository use, as HTML, and the
// colours of the code in it.

export const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The anchor that GitHub gives to a heading. */
export const slug = (s) =>
  s.toLowerCase().replace(/`/g, "").replace(/[^\p{L}\p{N}\s_-]/gu, "").trim().replace(/\s/g, "-");

const RUST = new RegExp(
  [
    /(?<c>\/\/[^\n]*)/,
    /(?<s>b?"(?:\\[\s\S]|[^"\\])*"|r#"[\s\S]*?"#|'(?:\\.|[^'\\\n])')/,
    /(?<a>#!?\[[^\]\n]*\])/,
    /(?<k>\b(?:as|break|const|continue|dyn|else|enum|false|fn|for|if|impl|in|let|loop|match|mod|move|mut|pub|ref|return|self|static|struct|super|true|type|unsafe|use|where|while)\b)/,
    /(?<n>\b(?:0x[0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?\.?)(?:[fiu]\d+)?)/,
    /(?<t>\b[A-Z]\w*\b)/,
    /(?<f>\b[a-z_]\w*(?=!?\())/,
  ].map((r) => r.source).join("|"),
  "g",
);
const PLAIN = /(?<c>(?:^|(?<=\s))#[^\n]*)|(?<s>"[^"\n]*")|(?<t>^\[[^\]\n]*\])/gm;

export function highlight(text, lang) {
  const rule = lang === "rust" ? RUST : ["toml", "sh", "bash"].includes(lang) ? PLAIN : null;
  if (!rule) return escape(text);
  let html = "";
  let from = 0;
  for (const found of text.matchAll(rule)) {
    const [kind] = Object.entries(found.groups).find(([, value]) => value !== undefined);
    html += `${escape(text.slice(from, found.index))}<i class="${kind}">${escape(found[0])}</i>`;
    from = found.index + found[0].length;
  }
  return html + escape(text.slice(from));
}

function inline(text, link) {
  const kept = [];
  const keep = (html) => `\u0000${kept.push(html) - 1}\u0000`;
  let s = text.replace(/(`+)([\s\S]*?[^`])\1(?!`)/g, (_, _ticks, code) => keep(`<code>${escape(code.replace(/\n/g, " ").trim())}</code>`));
  s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_, alt, src) => keep(`<img src="${escape(src)}" alt="${escape(alt)}">`));
  s = s.replace(/\\([\\*_[\]])/g, (_, sign) => keep(sign));
  s = escape(s).replace(/(\d) %/g, "$1\u00a0%").replace(/\(?\d[\d.,]*–\d[\d.,]*\)?/g, '<span class="as-one">$&</span>');
  s = s.replace(/\[((?:[^[\]]|\[[^\]]*\])*)\]\(([^)\s]+)\)/g, (_, label, to) => `${keep(`<a href="${link(to)}">`)}${label}${keep("</a>")}`);
  s = s.replace(/&lt;(https?:[^\s&]+)&gt;/g, (_, to) => keep(`<a href="${to}">${to}</a>`));
  s = s.replace(/\*\*([\s\S]+?)\*\*/g, "<strong>$1</strong>").replace(/(^|[\s(])\*([^\s*][^*]*)\*/g, "$1<em>$2</em>");
  while (/\u0000\d+\u0000/.test(s)) s = s.replace(/\u0000(\d+)\u0000/g, (_, i) => kept[i]);
  return s;
}

const ITEM = /^(\s*)([-*]|\d+\.)\s+(.*)$/;
const cells = (line) => line.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((cell) => cell.trim().replace(/\\\|/g, "|"));

/** `code` makes the HTML of a block of code, and `link` the address of a link. */
export function markdown(source, { link, code }) {
  const lines = source.replace(/<!--[\s\S]*?-->/g, "").split("\n");
  const say = (text) => inline(text, link);
  const inner = (text) => markdown(text, { link, code });
  let html = "";
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    let m;
    if (!line.trim()) {
      i++;
    } else if ((m = line.match(/^\s*```(\w*)/))) {
      const from = ++i;
      while (i < lines.length && !/^\s*```/.test(lines[i])) i++;
      html += code(lines.slice(from, i++).join("\n"), m[1]);
    } else if ((m = line.match(/^(#{1,6})\s+(.*)$/))) {
      const level = m[1].length;
      html += `<h${level} id="${slug(m[2])}">${say(m[2])}</h${level}>`;
      i++;
    } else if (/^\s*\|/.test(line) && /^\s*\|[\s:|-]+\|\s*$/.test(lines[i + 1] ?? "")) {
      const sides = cells(lines[i + 1]).map((c) => (/^:?-+:$/.test(c) ? ' class="right"' : ""));
      const row = (l, tag) => `<tr>${cells(l).map((c, n) => `<${tag}${sides[n] ?? ""}>${say(c)}</${tag}>`).join("")}</tr>`;
      html += `<div class="table" tabindex="0"><table><thead>${row(line, "th")}</thead><tbody>`;
      for (i += 2; i < lines.length && /^\s*\|/.test(lines[i]); i++) html += row(lines[i], "td");
      html += "</tbody></table></div>";
    } else if (/^>/.test(line)) {
      const from = i;
      while (i < lines.length && /^>/.test(lines[i])) i++;
      html += `<blockquote>${inner(lines.slice(from, i).map((l) => l.replace(/^>\s?/, "")).join("\n"))}</blockquote>`;
    } else if ((m = line.match(ITEM))) {
      const [, indent, sign] = m;
      const tag = /\d/.test(sign) ? "ol" : "ul";
      const start = tag === "ol" && sign !== "1." ? ` start="${parseInt(sign, 10)}"` : "";
      html += `<${tag}${start}>`;
      while (i < lines.length && (m = lines[i].match(ITEM)) && m[1].length === indent.length) {
        const text = [m[3]];
        const under = lines[i].length - m[3].length;
        for (i++; i < lines.length; i++) {
          const l = lines[i];
          const depth = l.search(/\S/);
          if (depth < 0) {
            const next = lines.slice(i).find((x) => x.trim());
            if (!next || next.search(/\S/) <= indent.length) break;
            text.push("");
          } else if (depth > indent.length) {
            text.push(l.slice(Math.min(depth, under)));
          } else if (ITEM.test(l) || !text.at(-1) || /^(#|```|\||>)/.test(l)) {
            break;
          } else {
            text.push(l);
          }
        }
        while (i < lines.length && !lines[i].trim() && ITEM.test(lines.slice(i).find((x) => x.trim()) ?? "")) i++;
        const body = inner(text.join("\n"));
        html += `<li>${/^<p>(?:(?!<p>)[\s\S])*$/.test(body) ? body.replace(/^<p>([\s\S]*?)<\/p>/, "$1") : body}</li>`;
      }
      html += `</${tag}>`;
    } else {
      const from = i;
      while (i < lines.length && lines[i].trim() && (i === from || !(/^(#{1,6}\s|```|>|\s*\|)/.test(lines[i]) || ITEM.test(lines[i])))) i++;
      html += `<p>${say(lines.slice(from, i).join("\n"))}</p>`;
    }
  }
  return html;
}
