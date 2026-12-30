### devtools: failed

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
- ✓ `{"picture": "picked", "window": "Inspector", "differs": "inspector"}`
- ✓ `{"picture": "marked", "differs": "after-the-agent"}`
- ✓ `{"picture": "screen", "screen": true}`
- ✓ `{"press": "f12"}`
- ✗ `{"closes": "Inspector"}`: Failed: the window Inspector is still there

Pictures: devtools-start.png, devtools-by-the-agent.png, devtools-after-the-agent.png, devtools-inspector.png, devtools-picked.png, devtools-marked.png, devtools-screen.png, devtools-failed.png
