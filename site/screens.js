// The toy "one page, three screens": what the tests saw on an iPhone, on Android and in Chrome after each of their steps.
// A visitor chooses the step, and all three show it.
//
// The page provides:
//   <div data-toy="screens"> an <img data-of="iphone"> for each screen, with the first step in it </div>
//   results/<screen>-<step>.png
// - Without the script the first step is there.
// - motion.js and choice.js before this script, results.css.
(() => {
  const STEPS = [
    ["Open it", "open", "The page as it opens."],
    ["Tap a field", "tap", "A finger taps the first field: it gets the caret, and a phone brings its keyboard."],
    ["Type", "type", "The keyboard types into the field."],
    ["Scroll", "scroll", "A finger scrolls the list, which goes on by itself for a while."],
    ["Go dark", "dark", "The system changes to dark, and the page with it."],
  ];
  function start(root) {
    const screens = [...root.querySelectorAll("img[data-of]")];
    const says = Object.assign(document.createElement("p"), { className: "results-about" });
    says.setAttribute("aria-live", "polite");
    const go = (name) => {
      const [, step, words] = STEPS.find(([title]) => title === name);
      says.textContent = words;
      for (const screen of screens) {
        const next = Object.assign(new Image(), { src: `results/${screen.dataset.of}-${step}.png` });
        screen.dataset.step = step;
        next.decode().then(
          () => {
            // A slow picture does not take the place of one that was chosen after it.
            if (screen.dataset.step !== step) return;
            screen.src = next.src;
          },
          () => {},
        );
      }
    };
    const steps = choice("Step of the test", go);
    root.prepend(Object.assign(document.createElement("div"), { className: "choices" }));
    root.firstElementChild.append(steps.element);
    root.append(says);
    steps.set(STEPS.map(([name]) => name));
    says.textContent = STEPS[0][2];
    // The other steps come before a visitor asks for them.
    new IntersectionObserver(
      ([{ isIntersecting }], observer) => {
        if (!isIntersecting) return;
        observer.disconnect();
        for (const screen of screens) for (const [, step] of STEPS) new Image().src = `results/${screen.dataset.of}-${step}.png`;
      },
      { rootMargin: "300px" },
    ).observe(root);
  }
  document.querySelectorAll('[data-toy="screens"]').forEach(start);
})();
