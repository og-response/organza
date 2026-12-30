// A row of choices of which one holds, with a running stitch under it that slides to the next one.
// Used by the toys of the results. The choices are real radio buttons, so the arrow keys work by themselves.
//
//   const place = choice("Computer", (value) => …);
//   place.set(["Mac", "Linux"], "Mac");   // what there is to choose, and what holds now
//   root.append(place.element);
(() => {
  let count = 0;
  window.choice = (label, onChange) => {
    const name = `choice-${++count}`;
    const row = Object.assign(document.createElement("div"), { className: "choice-row" });
    const mark = Object.assign(document.createElement("i"), { className: "choice-mark" });
    const element = Object.assign(document.createElement("fieldset"), { className: "choice" });
    const legend = Object.assign(document.createElement("legend"), { textContent: label });
    element.append(legend, row);

    let now = null;
    const at = { x: 0, y: 0, wide: 0 };
    const lay = () => {
      mark.style.transform = `translate(${at.x}px, ${at.y}px)`;
      mark.style.width = `${at.wide}px`;
    };
    const springs = Object.keys(at).map((key) => [
      key,
      window.Motion?.createSpring(0, {
        spring: "snap",
        onUpdate: (value) => {
          at[key] = value;
          lay();
        },
      }),
    ]);
    const underline = (atOnce) => {
      const words = row.querySelector("input:checked + span");
      if (!words?.offsetWidth) return;
      const end = { x: words.offsetLeft, y: words.offsetTop + words.offsetHeight, wide: words.offsetWidth };
      // As many whole stitches as fit, a little closer or further apart.
      const room = end.wide + 3.5;
      mark.style.maskSize = mark.style.webkitMaskSize = `${room / Math.max(1, Math.round(room / 12))}px 3px`;
      for (const [key, spring] of springs) {
        if (!spring) at[key] = end[key];
        else if (atOnce) spring.jump(end[key]);
        else spring.set(end[key]);
      }
      if (!window.Motion) lay();
    };
    row.addEventListener("change", (event) => {
      now = event.target.value;
      underline();
      onChange(now);
    });
    new ResizeObserver(() => underline(true)).observe(row);
    document.fonts?.ready.then(() => underline(true));

    return {
      element,
      get value() {
        return now;
      },
      /** Offers `values`. If the one that held is not among them, `first` holds. */
      set(values, first = now) {
        const isSame = row.childElementCount === values.length + 1 && values.every((value, i) => row.children[i].textContent === value);
        now = values.includes(first) ? first : values[0];
        if (!isSame) {
          row.replaceChildren(
            ...values.map((value) => {
              const input = Object.assign(document.createElement("input"), { type: "radio", name, value });
              const option = document.createElement("label");
              option.append(input, Object.assign(document.createElement("span"), { textContent: value }));
              return option;
            }),
            mark,
          );
        }
        for (const input of row.querySelectorAll("input")) input.checked = input.value === now;
        underline(!isSame);
      },
    };
  };
})();
