// The switch between light and dark, the buttons that copy code, a prompt or a whole page for an AI agent, and the field
// that narrows a list of links.
const page = document.documentElement;

/** Tells what is drawn by scripts that the colours of the page are different now. */
const changed = () => document.dispatchEvent(new CustomEvent("tone"));
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", changed);

document.querySelector(".tone").addEventListener("click", () => {
  const system = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  const next = (page.dataset.tone ?? system) === "dark" ? "light" : "dark";
  page.dataset.tone = next;
  changed();
  try {
    localStorage.setItem("organza-tone", next);
  } catch {
    // Without storage the choice holds for this page.
  }
});

for (const button of document.querySelectorAll(".copy")) {
  button.addEventListener("click", async () => {
    let said = "Copied";
    try {
      await navigator.clipboard.writeText(button.parentElement.querySelector("code").textContent);
    } catch {
      said = "Select the code to copy it";
    }
    button.textContent = said;
    setTimeout(() => (button.textContent = "Copy"), 1600);
  });
}

/** Puts text on the clipboard that may still have to be fetched, and says so on the button. */
async function copy(button, text, failed) {
  const label = (button.dataset.label ??= button.textContent);
  try {
    // Safari wants the promise within the press itself.
    if (window.ClipboardItem) await navigator.clipboard.write([new ClipboardItem({ "text/plain": text.then((t) => new Blob([t], { type: "text/plain" })) })]);
    else await navigator.clipboard.writeText(await text);
    button.textContent = "Copied";
  } catch {
    button.textContent = failed;
  }
  setTimeout(() => (button.textContent = label), 1800);
}
for (const button of document.querySelectorAll("[data-twin]")) {
  const get = async () => {
    const answer = await fetch(button.dataset.twin);
    if (!answer.ok) throw new Error(answer.statusText);
    return answer.text();
  };
  button.addEventListener("click", () => copy(button, get(), "Open the Markdown to copy it"));
}
for (const button of document.querySelectorAll("[data-copy]")) {
  button.addEventListener("click", () => copy(button, Promise.resolve(button.previousElementSibling.textContent), "Select the text to copy it"));
}

for (const side of document.querySelectorAll(".side")) {
  // On a narrow window the list starts closed, above the text.
  if (matchMedia("(max-width: 62rem)").matches) side.querySelector("details").open = false;
  side.querySelector("input").addEventListener("input", (event) => {
    const wanted = event.target.value.trim().toLowerCase();
    let left = 0;
    for (const group of side.querySelectorAll("section")) {
      let shown = 0;
      for (const item of group.querySelectorAll("li")) {
        item.hidden = !item.textContent.toLowerCase().includes(wanted);
        if (!item.hidden) shown++;
      }
      group.hidden = shown === 0;
      left += shown;
    }
    side.querySelector(".none").hidden = left > 0;
  });
}

// Beside a long page, the heading that you are reading is marked.
const within = document.querySelector(".within");
if (within) {
  const links = new Map([...within.querySelectorAll("a")].map((a) => [a.hash.slice(1), a]));
  const heads = [...links.keys()].map((id) => document.getElementById(id));
  const mark = () => {
    const now = heads.findLast((h) => h.getBoundingClientRect().top < 140);
    for (const [id, link] of links) now?.id === id ? link.setAttribute("aria-current", "true") : link.removeAttribute("aria-current");
  };
  addEventListener("scroll", mark, { passive: true });
  mark();
}

// Seams are sewn and cloths are woven when a visitor comes to them, once. style.css says how.
if (window.IntersectionObserver && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  /** What is made when each of these is in view. The seam of a swathe lies at its end, so it has a mark there. */
  const makes = new Map();
  for (const swathe of document.querySelectorAll(".swathe.dye")) {
    const seam = Object.assign(document.createElement("i"), { className: "seam" });
    swathe.append(seam);
    makes.set(seam, swathe);
  }
  for (const cloth of document.querySelectorAll(".cut, .band, .threads, .sewn")) makes.set(cloth, cloth.matches(".sewn") ? cloth.closest(".foot") : cloth);
  for (const threads of document.querySelectorAll(".threads")) threads.querySelectorAll("i").forEach((thread, i, all) => thread.style.setProperty("--after", `${((i / all.length) * 0.9).toFixed(3)}s`));
  page.classList.add("sews");
  const comes = new IntersectionObserver(
    (seen) => {
      for (const { isIntersecting, target } of seen) {
        if (!isIntersecting) continue;
        comes.unobserve(target);
        // A cloth is woven when its picture is there, or a visitor would see only the end of it.
        const picture = target.matches(".cut, .band") && [...target.querySelectorAll("img")].find((img) => img.offsetWidth);
        const begin = () => makes.get(target).classList.add("came");
        if (!picture) begin();
        else Promise.race([picture.decode(), new Promise((late) => setTimeout(late, 1200))]).then(begin, begin);
      }
    },
    { rootMargin: "0px 0px -8% 0px" },
  );
  for (const thing of makes.keys()) comes.observe(thing);
}
