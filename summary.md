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

### glass: passed

- ✓ the window opens
- ✓ `{"picture": "before"}`
- ✓ `{"scroll": [0, 300], "at": [200, 200]}`
- ✓ `{"picture": "after", "differs": "before"}`

Pictures: glass-before.png, glass-after.png
