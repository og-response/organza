### album: passed

- ✓ the window opens
- ✓ `{"wait": 4.5}`
- ✓ `{"picture": "start"}`
- ✓ `{"click": [100, 249], "wait": 1.2}`
- ✓ `{"picture": "mountains", "differs": "start"}`
- ✓ `{"click": [100, 105], "wait": 1.2}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "enter", "wait": 1.4}`
- ✓ `{"picture": "opened", "differs": "mountains"}`
- ✓ `{"press": "right", "wait": 1.2}`
- ✓ `{"picture": "next", "differs": "opened"}`
- ✓ `{"click": [512, 300], "count": 2, "wait": 1}`
- ✓ `{"picture": "zoomed", "differs": "next"}`
- ✓ `{"press": "escape", "wait": 1.2}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "enter"}`
- ✓ `{"press": "tab", "wait": 1.2}`
- ✓ `{"picture": "spread", "differs": "zoomed"}`
- ✓ `{"press": "delete", "wait": 1.2}`
- ✓ `{"picture": "one-less", "differs": "spread"}`
- ✓ `{"press": "shift-tab"}`
- ✓ `{"press": "shift-tab"}`
- ✓ `{"press": "shift-tab"}`
- ✓ `{"press": "enter", "wait": 2.5}`
- ✓ `{"picture": "tour", "differs": "one-less"}`
- ✓ `{"press": "right", "wait": 2.5}`
- ✓ `{"press": "right", "wait": 2.5}`
- ✓ `{"picture": "tour-wall", "differs": "tour"}`
- ✓ `{"press": "escape", "wait": 1.2}`
- ✓ `{"picture": "end", "differs": "tour-wall"}`

Pictures: album-start.png, album-mountains.png, album-opened.png, album-next.png, album-zoomed.png, album-spread.png, album-one-less.png, album-tour.png, album-tour-wall.png, album-end.png

### assistant: passed

- ✓ the window opens
- ✓ `{"wait": 1.5}`
- ✓ `{"picture": "start"}`
- ✓ `{"click": [276, 320], "wait": 1.4}`
- ✓ `{"picture": "listens", "differs": "start"}`
- ✓ `{"wait": 4.5}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "enter", "wait": 1}`
- ✓ `{"picture": "attached", "differs": "listens"}`
- ✓ `{"press": "shift-tab"}`
- ✓ `{"press": "enter", "wait": 2.6}`
- ✓ `{"picture": "thinks", "differs": "attached"}`
- ✓ `{"wait": 2}`
- ✓ `{"picture": "speaks", "differs": "thinks"}`
- ✓ `{"wait": 8}`
- ✓ `{"picture": "done", "differs": "speaks"}`

Pictures: assistant-start.png, assistant-listens.png, assistant-attached.png, assistant-thinks.png, assistant-speaks.png, assistant-done.png

### backgrounds: passed

- ✓ the window opens
- ✓ `{"wait": 1}`
- ✓ `{"picture": "satin"}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "satin-later", "differs": "satin"}`
- ✓ `{"press": "right"}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "borealis", "differs": "satin-later"}`
- ✓ `{"click": [308, 548]}`
- ✓ `{"move": [640, 300]}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "pond-with-the-pointer", "differs": "borealis"}`
- ✓ `{"click": [538, 548]}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "mercury"}`

Pictures: backgrounds-satin.png, backgrounds-satin-later.png, backgrounds-borealis.png, backgrounds-pond-with-the-pointer.png, backgrounds-mercury.png

### boards: passed

- ✓ the window opens
- ✓ `{"wait": 1}`
- ✓ `{"picture": "start"}`
- ✓ `{"drag": "Film of the boards", "to": ["Pick the typeface", 6, 140], "carried": "card-carried", "wait": 1}`
- ✓ `{"sees": {"values": {"Film of the boards": "Text(\"In work, 3 of 3\")"}}}`
- ✓ `{"drag": "Sort them", "to": ["Sort them", 14, 60], "carried": "node-carried", "wait": 1}`
- ✓ `{"drag": ["Draw the pages", 40, 0], "to": ["Draw the pages", 80, 0], "carried": "bar-carried", "wait": 1}`
- ✓ `{"sees": {"values": {"Draw the pages": "Text(\"5 – 8 January, 75%\")", "Build them": "Text(\"9 – 13 January, 30%\")"}}}`
- ✓ `{"picture": "moved", "differs": "start"}`
- ✓ `{"click": "Sketch the first page"}`
- ✓ `{"press": "space"}`
- ✓ `{"press": "right"}`
- ✓ `{"press": "space", "wait": 1}`
- ✓ `{"sees": {"values": {"Sketch the first page": "Text(\"In work, 1 of 4\")"}}}`
- ✓ `{"click": "Sort them", "button": "right", "wait": 1}`
- ✓ `{"picture": "menu", "differs": "moved"}`
- ✓ `{"press": "down"}`
- ✓ `{"press": "right"}`
- ✓ `{"press": "enter", "wait": 1}`
- ✓ `{"sees": {"values": {"Sort them": "Text(\"→ Report, Tell the team\")"}}}`
- ✓ `{"picture": "end", "differs": "moved"}`

Pictures: boards-start.png, boards-card-carried.png, boards-node-carried.png, boards-bar-carried.png, boards-moved.png, boards-menu.png, boards-end.png

### cards: passed

- ✓ the window opens
- ✓ `{"wait": 1}`
- ✓ `{"picture": "start"}`
- ✓ `{"click": [581, 73]}`
- ✓ `{"click": [377, 265], "wait": 2}`
- ✓ `{"picture": "plays", "differs": "start"}`
- ✓ `{"drag": [545, 380], "to": [565, 450]}`
- ✓ `{"drag": [825, 285], "to": [825, 222]}`
- ✓ `{"drag": [893, 265], "to": [893, 300]}`
- ✓ `{"click": [899, 130]}`
- ✓ `{"press": "left"}`
- ✓ `{"click": [760, 230], "wait": 1}`
- ✓ `{"picture": "set", "differs": "plays"}`
- ✓ `{"click": [194, 460], "wait": 0.2}`
- ✓ `{"picture": "on-the-way", "differs": "set"}`
- ✓ `{"move": [640, 480]}`
- ✓ `{"scroll": [0, 700], "wait": 1.5}`
- ✓ `{"picture": "end", "differs": "on-the-way"}`

Pictures: cards-start.png, cards-plays.png, cards-set.png, cards-on-the-way.png, cards-end.png

### chrome: passed

- ✓ the window opens
- ✓ `{"picture": "before"}`
- ✓ `{"move": [494, 18], "wait": 0.5, "on": "win32"}`
- ✓ `{"move": [492, 20], "wait": 2, "on": "win32"}`
- ✓ `{"picture": "layouts", "screen": true, "on": "win32"}`
- ✓ `{"move": [200, 200], "wait": 1, "on": "win32"}`
- ✓ `{"click": [200, 18], "button": "right", "wait": 1, "on": "win32"}`
- ✓ `{"picture": "menu", "differs": "before", "on": "win32"}`
- ✓ `{"press": "escape", "on": "win32"}`
- ✓ `{"picture": "closed", "on": "win32"}`
- ✓ `{"press": "alt-space", "wait": 1, "on": "win32"}`
- ✓ `{"picture": "keys", "differs": "closed", "on": "win32"}`
- ✓ `{"press": "escape", "on": "win32"}`
- ✓ `{"click": [494, 18], "wait": 1}`
- ✓ `{"picture": "maximized", "screen": true}`
- ✓ `{"click": [200, 18], "count": 2, "wait": 1}`
- ✓ `{"picture": "after"}`

Pictures: chrome-before.png, chrome-layouts.png, chrome-menu.png, chrome-closed.png, chrome-keys.png, chrome-maximized.png, chrome-after.png

### depth: passed

- ✓ the window opens
- ✓ `{"wait": 4}`
- ✓ `{"picture": "ring"}`
- ✓ `{"drag": [480, 290], "to": [280, 290]}`
- ✓ `{"wait": 2}`
- ✓ `{"picture": "ring-turned", "differs": "ring"}`
- ✓ `{"scroll": [0, 3000], "at": [480, 290]}`
- ✓ `{"wait": 1}`
- ✓ `{"move": [800, 580]}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "cards", "differs": "ring-turned"}`
- ✓ `{"drag": [150, 350], "to": [60, 350]}`
- ✓ `{"wait": 2}`
- ✓ `{"click": [800, 330]}`
- ✓ `{"wait": 2}`
- ✓ `{"move": [580, 200]}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "cards-used", "differs": "cards"}`
- ✓ `{"click": [480, 580]}`
- ✓ `{"picture": "loading", "differs": "cards-used"}`

Pictures: depth-ring.png, depth-ring-turned.png, depth-cards.png, depth-cards-used.png, depth-loading.png

### devtools: passed

- ✓ the window opens
- ✓ `{"picture": "start"}`
- ✓ `{"tool": "type", "args": {"target": "New task", "text": "Feed the cat", "submit": true}, "says": "3 tasks left"}`
- ✓ `{"tool": "click", "args": {"target": "Call Ada"}, "says": "2 tasks left"}`
- ✓ `{"tool": "picture", "as": "by-the-agent"}`
- ✓ `{"picture": "after-the-agent", "differs": "start"}`
- ✓ `{"click": "New task"}`
- ✓ `{"type": "Typed by hand"}`
- ✓ `{"click": "Add"}`
- ✓ `{"tool": "page", "says": "Typed by hand"}`
- ✓ `{"press": "f12"}`
- ✓ `{"opens": "Inspector"}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "inspector", "window": "Inspector"}`
- ✓ `{"click": [60, 20], "window": "Inspector"}`
- ✓ `{"click": "Add"}`
- ✓ `{"tool": "page", "says": "3 tasks left"}`
- ✓ `{"top": "Inspector"}`
- ✓ `{"picture": "picked", "window": "Inspector", "differs": "inspector"}`
- ✓ `{"drag": [300, -14], "to": [300, 260], "window": "Inspector"}`
- ✓ `{"picture": "marked", "differs": "after-the-agent"}`
- ✓ `{"press": "f12"}`
- ✓ `{"closes": "Inspector"}`
- ✓ `{"tool": "stop", "says": "The app closed"}`

Pictures: devtools-start.png, devtools-by-the-agent.png, devtools-after-the-agent.png, devtools-inspector.png, devtools-picked.png, devtools-marked.png

### effects: passed

- ✓ the window opens
- ✓ `{"wait": 2}`
- ✓ `{"picture": "start"}`
- ✓ `{"move": [150, 205]}`
- ✓ `{"wait": 1}`
- ✓ `{"picture": "lens", "differs": "start"}`
- ✓ `{"move": [571, 289], "wait": 1.5}`
- ✓ `{"picture": "ring", "differs": "lens"}`
- ✓ `{"click": [571, 289], "wait": 0.05}`
- ✓ `{"picture": "changing", "differs": "ring"}`
- ✓ `{"wait": 2}`
- ✓ `{"picture": "changed", "differs": "ring"}`
- ✓ `{"click": [571, 289], "wait": 0.3}`
- ✓ `{"picture": "changing-again"}`
- ✓ `{"move": [130, 420], "wait": 1}`
- ✓ `{"picture": "light", "differs": "changed"}`
- ✓ `{"click": [480, 445], "wait": 0.05}`
- ✓ `{"picture": "sparks"}`

Pictures: effects-start.png, effects-lens.png, effects-ring.png, effects-changing.png, effects-changed.png, effects-changing-again.png, effects-light.png, effects-sparks.png

### everyday: passed

- ✓ the window opens
- ✓ `{"wait": 2}`
- ✓ `{"picture": "start"}`
- ✓ `{"click": [620, 53], "wait": 1}`
- ✓ `{"picture": "days", "differs": "start"}`
- ✓ `{"press": "escape", "wait": 1}`
- ✓ `{"drag": [118, 324], "to": [330, 324], "wait": 1}`
- ✓ `{"picture": "moved", "differs": "days"}`
- ✓ `{"drag": [739, 195], "to": [700, 195], "wait": 1}`
- ✓ `{"picture": "price", "differs": "moved"}`
- ✓ `{"wait": 10}`
- ✓ `{"click": [780, 620], "wait": 1.5}`
- ✓ `{"picture": "picture", "differs": "price"}`
- ✓ `{"press": "escape", "wait": 1.5}`
- ✓ `{"click": [955, 53], "wait": 1.5}`
- ✓ `{"picture": "night", "differs": "picture"}`
- ✓ `{"click": [852, 53], "wait": 1.5}`
- ✓ `{"press": "right", "wait": 1.5}`
- ✓ `{"picture": "tour", "differs": "night"}`

Pictures: everyday-start.png, everyday-days.png, everyday-moved.png, everyday-price.png, everyday-picture.png, everyday-night.png, everyday-tour.png

### files: passed

- ✓ the window opens
- ✓ `{"wait": 1}`
- ✓ `{"picture": "start"}`
- ✓ `{"drag": [50, 20], "to": [300, 20], "carried": "tab-carried", "wait": 1, "on": "win32"}`
- ✓ `{"picture": "tab-moved", "differs": "start"}`
- ✓ `{"move": [170, 20], "wait": 1.5, "on": "win32"}`
- ✓ `{"picture": "tooltip", "differs": "tab-moved"}`
- ✓ `{"click": [170, 20], "button": "right", "wait": 1, "on": "win32"}`
- ✓ `{"picture": "menu", "differs": "tooltip"}`
- ✓ `{"press": "escape", "wait": 1}`
- ✓ `{"press": "cmd-f"}`
- ✓ `{"type": "o", "wait": 1}`
- ✓ `{"picture": "found", "differs": "tab-moved", "in": [20, 170, 400, 60]}`
- ✓ `{"press": "escape", "wait": 1}`
- ✓ `{"drag": [858, 300], "to": [500, 300], "wait": 1.5}`
- ✓ `{"picture": "narrow", "differs": "start"}`
- ✓ `{"click": [431, 20], "wait": 1.5, "on": "win32"}`
- ✓ `{"picture": "maximized", "screen": true, "on": "win32"}`

Pictures: files-start.png, files-tab-carried.png, files-tab-moved.png, files-tooltip.png, files-menu.png, files-found.png, files-narrow.png, files-maximized.png

### glass: passed

- ✓ the window opens
- ✓ `{"picture": "before"}`
- ✓ `{"scroll": [0, 300], "at": [200, 200]}`
- ✓ `{"picture": "after", "differs": "before"}`

Pictures: glass-before.png, glass-after.png

### live_data: passed

- ✓ the window opens
- ✓ `{"wait": 2.5}`
- ✓ `{"picture": "start"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "right"}`
- ✓ `{"press": "right", "wait": 2}`
- ✓ `{"picture": "place", "differs": "start"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "home"}`
- ✓ `{"press": "right", "wait": 1}`
- ✓ `{"picture": "day", "differs": "place"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "right", "wait": 1.6}`
- ✓ `{"picture": "december", "differs": "day"}`
- ✓ `{"press": "tab"}`
- ✓ `{"press": "right", "wait": 1}`
- ✓ `{"picture": "ribbon", "differs": "december"}`

Pictures: live_data-start.png, live_data-place.png, live_data-day.png, live_data-december.png, live_data-ribbon.png

### motion: passed

- ✓ the window opens
- ✓ `{"wait": 2}`
- ✓ `{"picture": "start"}`
- ✓ `{"move": [500, 728], "wait": 1}`
- ✓ `{"picture": "bar", "differs": "start"}`
- ✓ `{"click": [500, 40], "wait": 1}`
- ✓ `{"picture": "island", "differs": "bar"}`
- ✓ `{"press": "escape", "wait": 1}`
- ✓ `{"drag": [292, 303], "to": [450, 303]}`
- ✓ `{"drag": [782, 293], "to": [782, 360], "wait": 1.5}`
- ✓ `{"picture": "set", "differs": "island"}`
- ✓ `{"click": [313, 590], "wait": 1.5}`
- ✓ `{"picture": "opened", "differs": "set"}`
- ✓ `{"click": [30, 400], "wait": 1.5}`
- ✓ `{"click": [838, 599]}`
- ✓ `{"press": "enter", "wait": 1.2}`
- ✓ `{"picture": "held", "differs": "opened"}`
- ✓ `{"press": "escape"}`
- ✓ `{"click": [702, 598], "wait": 3}`
- ✓ `{"picture": "published", "differs": "held"}`

Pictures: motion-start.png, motion-bar.png, motion-island.png, motion-set.png, motion-opened.png, motion-held.png, motion-published.png

### rolyn: passed

- ✓ the window opens
- ✓ `{"wait": 1.5}`
- ✓ `{"picture": "home"}`
- ✓ `{"move": [300, 450]}`
- ✓ `{"scroll": [0, 700], "wait": 1.5}`
- ✓ `{"picture": "foot", "differs": "home"}`
- ✓ `{"scroll": [0, -900], "wait": 1}`
- ✓ `{"click": [495, 38], "wait": 1}`
- ✓ `{"picture": "controls", "differs": "foot"}`
- ✓ `{"click": [803, 154], "wait": 0.5}`
- ✓ `{"click": [286, 159]}`
- ✓ `{"click": [157, 327]}`
- ✓ `{"click": [50, 409]}`
- ✓ `{"drag": [333, 448], "to": [430, 448]}`
- ✓ `{"move": [960, 600], "wait": 1}`
- ✓ `{"picture": "used", "differs": "controls"}`
- ✓ `{"click": [577, 38], "wait": 1}`
- ✓ `{"picture": "work", "differs": "used"}`
- ✓ `{"click": [360, 144], "wait": 0.5}`
- ✓ `{"picture": "menu", "differs": "work"}`
- ✓ `{"press": "escape", "wait": 0.5}`
- ✓ `{"click": [920, 144], "wait": 0.5}`
- ✓ `{"picture": "dialog", "differs": "menu"}`
- ✓ `{"press": "escape", "wait": 0.5}`
- ✓ `{"click": [946, 38], "wait": 1.5}`
- ✓ `{"picture": "work-at-night", "differs": "dialog"}`
- ✓ `{"click": [495, 38], "wait": 1}`
- ✓ `{"picture": "night", "differs": "work-at-night"}`
- ✓ `{"click": [412, 38], "wait": 1.5}`
- ✓ `{"picture": "home-at-night", "differs": "night"}`

Pictures: rolyn-home.png, rolyn-foot.png, rolyn-controls.png, rolyn-used.png, rolyn-work.png, rolyn-menu.png, rolyn-dialog.png, rolyn-work-at-night.png, rolyn-night.png, rolyn-home-at-night.png

### studio: passed

- ✓ the window opens
- ✓ `{"wait": 2}`
- ✓ `{"picture": "start"}`
- ✓ `{"move": [250, 37], "wait": 1.2}`
- ✓ `{"picture": "places", "differs": "start", "in": [310, 70, 200, 200]}`
- ✓ `{"click": [330, 170], "wait": 2}`
- ✓ `{"picture": "osaka", "differs": "start", "in": [170, 80, 150, 24]}`
- ✓ `{"drag": [540, 270], "to": [935, 270], "wait": 1}`
- ✓ `{"picture": "moved", "differs": "osaka", "in": [380, 190, 600, 270]}`
- ✓ `{"click": [602, 508], "wait": 1.2}`
- ✓ `{"picture": "render", "differs": "moved", "in": [30, 490, 620, 150]}`
- ✓ `{"click": [925, 503], "wait": 1}`
- ✓ `{"drag": [822, 610], "to": [772, 610], "wait": 1}`
- ✓ `{"picture": "round", "differs": "render", "in": [690, 530, 270, 110]}`
- ✓ `{"wait": 6}`
- ✓ `{"drag": [200, 508], "to": [520, 508], "wait": 1.2}`
- ✓ `{"picture": "tiles", "differs": "round", "in": [30, 490, 300, 150]}`
- ✓ `{"click": [955, 36], "wait": 1.5}`
- ✓ `{"picture": "day", "differs": "tiles", "in": [500, 10, 300, 50]}`

Pictures: studio-start.png, studio-places.png, studio-osaka.png, studio-moved.png, studio-render.png, studio-round.png, studio-tiles.png, studio-day.png

### system_glass: passed

- ✓ the window opens
- ✓ `{"click": [100, 43]}`
- ✓ `{"picture": "dark"}`
- ✓ `{"picture": "dark-on-the-desktop", "screen": true}`
- ✓ `{"click": [100, 85]}`
- ✓ `{"picture": "light", "differs": "dark"}`
- ✓ `{"click": [100, 170]}`
- ✓ `{"picture": "without", "differs": "light"}`
- ✓ `{"click": [100, 128]}`
- ✓ `{"picture": "light-again", "differs": "without"}`
- ✓ `{"click": [100, 170]}`
- ✓ `{"picture": "without-again", "differs": "light-again"}`

Pictures: system_glass-dark.png, system_glass-dark-on-the-desktop.png, system_glass-light.png, system_glass-without.png, system_glass-light-again.png, system_glass-without-again.png

### system_glass_bare: passed

- ✓ the window opens
- ✓ `{"click": [100, 43], "on": "win32"}`
- ✓ `{"picture": "dark", "on": "win32"}`
- ✓ `{"picture": "dark-on-the-desktop", "screen": true, "on": "win32"}`
- ✓ `{"click": [100, 85], "on": "win32"}`
- ✓ `{"picture": "light", "differs": "dark", "on": "win32"}`
- ✓ `{"click": [100, 170], "on": "win32"}`
- ✓ `{"picture": "without", "differs": "light", "on": "win32"}`
- ✓ `{"click": [100, 128], "on": "win32"}`
- ✓ `{"picture": "light-again", "differs": "without", "on": "win32"}`

Pictures: system_glass_bare-dark.png, system_glass_bare-dark-on-the-desktop.png, system_glass_bare-light.png, system_glass_bare-without.png, system_glass_bare-light-again.png

### tables: passed

- ✓ the window opens
- ✓ `{"picture": "1-icons"}`
- ✓ `{"click": "Bolero 15:05"}`
- ✓ `{"click": "Doina 3:08", "held": ["cmd"]}`
- ✓ `{"click": "Fugue 4:06", "held": ["cmd"]}`
- ✓ `{"sees": {"selected": ["Bolero 15:05", "Doina 3:08", "Fugue 4:06"]}}`
- ✓ `{"picture": "2-several-rows", "differs": "1-icons"}`
- ✓ `{"click": "Air 5:12"}`
- ✓ `{"click": "Canon 4:34", "held": ["shift"]}`
- ✓ `{"press": "shift-down"}`
- ✓ `{"sees": {"selected": ["Air 5:12", "Bolero 15:05", "Canon 4:34", "Doina 3:08"]}}`
- ✓ `{"press": "cmd-a"}`
- ✓ `{"sees": {"selected": ["Air 5:12", "Bolero 15:05", "Canon 4:34", "Doina 3:08", "Elegy 7:01", "Fugue 4:06"]}}`
- ✓ `{"click": "Air 5:12"}`
- ✓ `{"click": "Canon 4:34", "held": ["cmd"]}`
- ✓ `{"drag": "Canon 4:34", "to": ["Elegy 7:01", 0, 12], "carried": "3-rows-carried"}`
- ✓ `{"sees": {"order": ["Bolero 15:05", "Doina 3:08", "Elegy 7:01", "Air 5:12", "Canon 4:34", "Fugue 4:06"], "selected": ["Air 5:12", "Canon 4:34"]}}`
- ✓ `{"picture": "4-rows-moved"}`
- ✓ `{"click": "Aubade"}`
- ✓ `{"click": "Etude", "held": ["cmd"]}`
- ✓ `{"drag": "Etude", "to": "Morning", "carried": "5-items-carried-into-a-folder"}`
- ✓ `{"sees": {"order": ["Evening", "Morning"], "gone": ["Aubade", "Etude"]}}`
- ✓ `{"click": "Morning"}`
- ✓ `{"press": "right"}`
- ✓ `{"sees": {"order": ["Evening", "Morning", "Aubade", "Etude"]}}`
- ✓ `{"picture": "6-items-in-the-folder"}`
- ✓ `{"press": "left"}`
- ✓ `{"sees": {"gone": ["Aubade", "Etude"]}}`
- ✓ `{"press": "right"}`
- ✓ `{"drag": "Aubade", "to": ["Evening", 0, -11]}`
- ✓ `{"sees": {"order": ["Aubade", "Evening", "Morning", "Etude"]}}`
- ✓ `{"click": "Doina 3:08", "button": "right"}`
- ✓ `{"click": "Repeat"}`
- ✓ `{"click": "Doina 3:08", "button": "right"}`
- ✓ `{"sees": {"checked": ["Repeat"]}}`
- ✓ `{"move": "Sort by", "wait": 1}`
- ✓ `{"move": "Title"}`
- ✓ `{"move": "Order", "wait": 1}`
- ✓ `{"sees": {"checked": ["Repeat", "Title", "Rising"]}}`
- ✓ `{"picture": "7-submenus-and-check-marks"}`
- ✓ `{"click": "Falling"}`
- ✓ `{"sees": {"order": ["Fugue 4:06", "Elegy 7:01", "Doina 3:08", "Canon 4:34", "Bolero 15:05", "Air 5:12"], "selected": ["Aubade", "Canon 4:34", "Air 5:12"]}}`
- ✓ `{"click": "Doina 3:08", "button": "right"}`
- ✓ `{"press": "down"}`
- ✓ `{"press": "down"}`
- ✓ `{"press": "right"}`
- ✓ `{"press": "down"}`
- ✓ `{"sees": {"checked": ["Repeat", "Title"]}}`
- ✓ `{"press": "enter"}`
- ✓ `{"sees": {"order": ["Bolero 15:05", "Elegy 7:01", "Air 5:12", "Canon 4:34", "Fugue 4:06", "Doina 3:08"], "selected": ["Aubade", "Air 5:12", "Canon 4:34"]}}`
- ✓ `{"click": "Length"}`
- ✓ `{"sees": {"order": ["Doina 3:08", "Fugue 4:06", "Canon 4:34", "Air 5:12", "Elegy 7:01", "Bolero 15:05"], "selected": ["Aubade", "Canon 4:34", "Air 5:12"]}}`
- ✓ `{"picture": "8-sorted-by-a-title"}`
- ✓ `{"click": "Length ▲"}`
- ✓ `{"sees": {"order": ["Bolero 15:05", "Elegy 7:01", "Air 5:12", "Canon 4:34", "Fugue 4:06", "Doina 3:08"], "selected": ["Aubade", "Air 5:12", "Canon 4:34"]}}`

Pictures: tables-1-icons.png, tables-2-several-rows.png, tables-3-rows-carried.png, tables-4-rows-moved.png, tables-5-items-carried-into-a-folder.png, tables-6-items-in-the-folder.png, tables-7-submenus-and-check-marks.png, tables-8-sorted-by-a-title.png
