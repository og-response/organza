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

### glass: passed

- ✓ the window opens
- ✓ `{"picture": "before"}`
- ✓ `{"scroll": [0, 300], "at": [200, 200]}`
- ✓ `{"picture": "after", "differs": "before"}`

Pictures: glass-before.png, glass-after.png
