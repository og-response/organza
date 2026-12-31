#!/usr/bin/env python3
"""Uses programs of this repository in real windows, as a user does, and takes pictures of the screen.

    python .github/live/live.py --out pictures [case ...]

A case is a file in `.github/live/cases`: a program and the steps to do with it. CONTRIBUTING.md says what a step can
be. The mouse and the keyboard are the system's own, and the pictures are of the screen, so a case shows what no test
without a window can: that the window opens, draws, and gets what is clicked and typed.

It takes the mouse and shows windows, so it runs in CI alone, or on Linux under `xvfb-run`.
"""

import argparse
import base64
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parent.parent
EXE = ".exe" if sys.platform == "win32" else ""
# How long a case may take once its program is built, in seconds, and how long a window may take to come.
CASE, WINDOW = 180, 30
# How many pixels of a picture have to be visibly other ones to call it a different one. A caret has fewer.
CHANGED = 40


def run(*command):
    done = subprocess.run([str(word) for word in command], capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise Failed(f"{command[0]}: {done.stderr.strip() or done.returncode}")
    return done.stdout


class Failed(Exception):
    pass


class Window:
    """A window: its number, its box on the screen, where its page starts in that, and its title."""

    def __init__(self, id, x, y, w, h, page, title):
        self.id, self.box, self.page, self.title = id, (x, y, w, h), page, title


class Mac:
    KEYS = {"enter": 36, "tab": 48, "space": 49, "backspace": 51, "escape": 53, "left": 123, "right": 124, "down": 125,
            "up": 126, "home": 115, "end": 119, "pageup": 116, "pagedown": 121, "delete": 117, "f1": 122, "f2": 120,
            "f5": 96, "f10": 109, "f11": 103, "f12": 111}
    KEYS |= dict(zip("asdfhgzxcv", range(10))) | {"b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
            "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46}
    HELD = {"shift": 1 << 17, "ctrl": 1 << 18, "alt": 1 << 19, "cmd": 1 << 20}

    def __init__(self):
        self.helper = Path(tempfile.mkdtemp()) / "mac"
        run("swiftc", "-O", HERE / "mac.swift", "-o", self.helper)
        # The machines of GitHub have Reduce Motion on, and with it nothing on a page moves.
        run("defaults", "write", "com.apple.universalaccess", "reduceMotion", "-bool", "false")
        told = run(self.helper, "trusted").split()
        if told != ["true", "true", "false"]:
            raise Failed("may use the mouse, sees the screen, reduces motion: " + ", ".join(told))

    def pids(self, program):
        return subprocess.run(["pgrep", "-f", f"^{re.escape(str(program))}"], capture_output=True, text=True).stdout.split()

    def windows(self, pids):
        out = []
        for line in run(self.helper, "windows", *pids).splitlines():
            id, x, y, w, h, bar, title = line.split("\t", 6)
            out.append(Window(id, *map(float, (x, y, w, h)), (0, float(bar)), title))
        return out

    def front(self, window, pids):
        run(self.helper, "front", pids[0])

    def is_front(self, window, pids):
        return run(self.helper, "active").strip() in pids

    def picture(self, box, to):
        run("screencapture", "-x", "-t", "png", *(["-R", ",".join(str(round(side)) for side in box)] if box else []), to)

    def move(self, x, y):
        run(self.helper, "move", x, y)

    def click(self, x, y, count, button, held):
        run(self.helper, "click", x, y, count, button, sum(self.HELD[name] for name in held))

    def drag(self, x, y, to_x, to_y, there):
        run(self.helper, "drag", x, y, to_x, to_y)
        there()
        run(self.helper, "drop", to_x, to_y)

    def scroll(self, dx, dy):
        run(self.helper, "scroll", dx, dy)

    def press(self, held, key):
        run(self.helper, "key", self.KEYS[key], sum(self.HELD[name] for name in held))

    def type(self, text):
        run(self.helper, "type", text)

    def bar(self, pids, titles):
        """Opens the menus on the way to an item of the menu bar. Returns its middle on the screen and its mark."""
        for deep in range(1, len(titles) + 1):
            end = time.monotonic() + 5
            while True:
                x, y, w, h, mark = run(self.helper, "bar", pids[0], *titles[:deep]).rstrip("\n").split("\t")
                if float(h) > 0:
                    break
                if time.monotonic() > end:
                    raise Failed(f"the menu bar does not show {titles[:deep]}")
                time.sleep(0.2)
            at = (float(x) + float(w) / 2, float(y) + float(h) / 2)
            if deep < len(titles):
                # A menu of the bar opens by a click, and one in a menu when the pointer rests there.
                self.click(*at, 1, "left", []) if deep == 1 else self.move(*at)
                time.sleep(0.8)
        return at, mark


class Windows:
    KEYS = {"enter": 0x0D, "tab": 0x09, "space": 0x20, "backspace": 0x08, "escape": 0x1B, "left": 0x25, "up": 0x26,
            "right": 0x27, "down": 0x28, "home": 0x24, "end": 0x23, "pageup": 0x21, "pagedown": 0x22, "delete": 0x2E}
    KEYS |= {f"f{n}": 0x6F + n for n in range(1, 13)} | {chr(c + 32): c for c in range(0x41, 0x5B)}
    # The command key of an app is Control here.
    HELD = {"shift": 0x10, "ctrl": 0x11, "alt": 0x12, "cmd": 0x11}

    def __init__(self):
        import ctypes
        from ctypes import wintypes

        self.ct, self.wt, self.user = ctypes, wintypes, ctypes.windll.user32
        self.user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))

        class Key(ctypes.Structure):
            _fields_ = [("key", wintypes.WORD), ("scan", wintypes.WORD), ("flags", wintypes.DWORD),
                        ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]

        class Mouse(ctypes.Structure):
            _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("data", wintypes.DWORD),
                        ("flags", wintypes.DWORD), ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]

        class Either(ctypes.Union):
            _fields_ = [("key", Key), ("mouse", Mouse)]

        class Input(ctypes.Structure):
            _fields_ = [("kind", wintypes.DWORD), ("of", Either)]

        self.Key, self.Mouse, self.Either, self.Input = Key, Mouse, Either, Input

    def send(self, **of):
        event = self.Input(1 if "key" in of else 0, self.Either(**of))
        if self.user.SendInput(1, self.ct.byref(event), self.ct.sizeof(event)) != 1:
            raise Failed("the system took no input")
        time.sleep(0.02)

    def mouse(self, flags, data=0):
        self.send(mouse=self.Mouse(0, 0, data & 0xFFFFFFFF, flags, 0, 0))

    def pids(self, program):
        listed = run("tasklist", "/FI", f"IMAGENAME eq {Path(program).name}", "/FO", "CSV", "/NH")
        return re.findall(r'^"[^"]*","(\d+)"', listed, re.M)

    def windows(self, pids):
        out = []

        def each(handle, _):
            pid = self.wt.DWORD()
            self.user.GetWindowThreadProcessId(self.wt.HWND(handle), self.ct.byref(pid))
            title = self.ct.create_unicode_buffer(256)
            self.user.GetWindowTextW(self.wt.HWND(handle), title, 256)
            if str(pid.value) in pids and self.user.IsWindowVisible(self.wt.HWND(handle)) and title.value:
                box, page = self.wt.RECT(), self.wt.POINT()
                # What is seen of the window: its rectangle has the wide edges to resize it by around that.
                self.ct.windll.dwmapi.DwmGetWindowAttribute(self.wt.HWND(handle), 9, self.ct.byref(box), 16)
                self.user.ClientToScreen(self.wt.HWND(handle), self.ct.byref(page))
                inside = (page.x - box.left, page.y - box.top)
                size = (box.right - box.left, box.bottom - box.top)
                out.append(Window(handle, box.left, box.top, *size, inside, title.value))
            return True

        kind = self.ct.WINFUNCTYPE(self.wt.BOOL, self.wt.HWND, self.wt.LPARAM)
        self.user.EnumWindows(kind(each), 0)
        return out

    def front(self, window, pids):
        # A program may only bring a window to the front after input of its own, and Alt counts as that.
        self.press([], "alt")
        self.user.SetForegroundWindow(self.wt.HWND(window.id))

    def is_front(self, window, pids):
        self.user.GetForegroundWindow.restype = self.ct.c_void_p
        return self.user.GetForegroundWindow() == window.id

    def picture(self, box, to):
        size = "$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds"
        if box:
            size = "$b = New-Object Drawing.Rectangle " + ",".join(str(round(side)) for side in box)
        run("powershell", "-NoProfile", "-Command", "$ErrorActionPreference = 'Stop';"
            "Add-Type -AssemblyName System.Windows.Forms, System.Drawing;" + size + ";"
            "$p = New-Object Drawing.Bitmap $b.Width, $b.Height;"
            "[Drawing.Graphics]::FromImage($p).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size);"
            f"$p.Save('{to}')")

    def move(self, x, y):
        self.user.SetCursorPos(round(x), round(y))
        self.mouse(0x0001)

    def click(self, x, y, count, button, held):
        self.move(x, y)
        down = 0x0008 if button == "right" else 0x0002
        for name in held:
            self.key(self.HELD[name], False)
        for _ in range(count):
            self.mouse(down)
            self.mouse(down * 2)
        for name in held:
            self.key(self.HELD[name], True)

    def drag(self, x, y, to_x, to_y, there):
        self.move(x, y)
        self.mouse(0x0002)
        for step in range(1, 21):
            self.move(x + (to_x - x) * step / 20, y + (to_y - y) * step / 20)
        there()
        self.mouse(0x0004)

    def scroll(self, dx, dy):
        # A notch of the wheel is 120, and moves a page by about 100 pixels.
        for flag, by in ((0x0800, -dy), (0x1000, dx)):
            for _ in range(round(abs(by) / 100)):
                self.mouse(flag, 120 if by > 0 else -120)

    def key(self, key, up):
        self.send(key=self.Key(key, self.user.MapVirtualKeyW(key, 0), 2 if up else 0, 0, 0))

    def press(self, held, key):
        keys = [self.HELD[name] for name in held] + [self.HELD.get(key) or self.KEYS[key]]
        for one in keys:
            self.key(one, False)
        for one in reversed(keys):
            self.key(one, True)

    def type(self, text):
        for unit in struct.unpack(f"<{len(text.encode('utf-16-le')) // 2}H", text.encode("utf-16-le")):
            self.send(key=self.Key(0, unit, 4, 0, 0))
            self.send(key=self.Key(0, unit, 6, 0, 0))


class Linux:
    NAMES = {"enter": "Return", "tab": "Tab", "backspace": "BackSpace", "escape": "Escape", "left": "Left", "up": "Up",
             "right": "Right", "down": "Down", "home": "Home", "end": "End", "pageup": "Prior", "pagedown": "Next",
             "delete": "Delete", "cmd": "ctrl"} | {f"f{n}": f"F{n}" for n in range(1, 13)}

    pids = Mac.pids

    def windows(self, pids):
        out = []
        for pid in pids:
            found = subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", pid], capture_output=True, text=True)
            for id in found.stdout.split():
                at = dict(line.split("=") for line in run("xdotool", "getwindowgeometry", "--shell", id).splitlines())
                size = (float(at[name]) for name in ("X", "Y", "WIDTH", "HEIGHT"))
                out.append(Window(id, *size, (0, 0), run("xdotool", "getwindowname", id).strip()))
        return out

    def front(self, window, pids):
        run("xdotool", "windowraise", window.id, "windowfocus", "--sync", window.id)

    def is_front(self, window, pids):
        return run("xdotool", "getwindowfocus").strip() == window.id

    def picture(self, box, to):
        crop = ["-crop", "{2}x{3}+{0}+{1}".format(*map(round, box)), "+repage"] if box else []
        run("import", "-window", "root", *crop, to)

    def move(self, x, y):
        run("xdotool", "mousemove", round(x), round(y))

    def click(self, x, y, count, button, held):
        self.move(x, y)
        keys = [self.NAMES.get(name, name) for name in held]
        for key in keys:
            run("xdotool", "keydown", key)
        run("xdotool", "click", "--repeat", count, "--delay", 40, 3 if button == "right" else 1)
        for key in keys:
            run("xdotool", "keyup", key)

    def drag(self, x, y, to_x, to_y, there):
        self.move(x, y)
        run("xdotool", "mousedown", 1)
        for step in range(1, 21):
            self.move(x + (to_x - x) * step / 20, y + (to_y - y) * step / 20)
        there()
        run("xdotool", "mouseup", 1)

    def scroll(self, dx, dy):
        for by, back, on in ((dy, 4, 5), (dx, 6, 7)):
            for _ in range(round(abs(by) / 100)):
                run("xdotool", "click", on if by > 0 else back)

    def press(self, held, key):
        run("xdotool", "key", "+".join(self.NAMES.get(name, name) for name in [*held, key]))

    def type(self, text):
        run("xdotool", "type", "--delay", 20, text)


def pixels(path):
    """The size of a PNG and its rows without their filters."""
    data = Path(path).read_bytes()
    at, parts, (w, h, depth, kind) = 8, [], struct.unpack(">IIBB", data[16:26])
    while at < len(data):
        long, name = struct.unpack(">I4s", data[at:at + 8])
        if name == b"IDAT":
            parts.append(data[at + 8:at + 8 + long])
        at += long + 12
    step = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[kind] * depth // 8 or 1
    raw, wide, rows, last = zlib.decompress(b"".join(parts)), 0, [], None
    wide = (w * {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[kind] * depth + 7) // 8
    last = bytearray(wide)
    for y in range(h):
        how, row = raw[y * (wide + 1)], bytearray(raw[y * (wide + 1) + 1:(y + 1) * (wide + 1)])
        for x in range(wide if how else 0):
            a, b, c = row[x - step] if x >= step else 0, last[x], last[x - step] if x >= step else 0
            near = a + b - c
            add = (0, a, b, (a + b) // 2, min((abs(near - a), 0, a), (abs(near - b), 1, b), (abs(near - c), 2, c))[2])
            row[x] = (row[x] + add[how]) & 255
        rows.append(bytes(row))
        last = row
    return (w, h), step, rows


def changed(before, after, part):
    """How many pixels in a part of the picture, its left, upper, right and lower side, are visibly other ones: by more
    than 8 of 255 in one of their parts."""
    (size, step, rows), (other, _, now) = before, after
    if size != other:
        return size[0] * size[1]
    left, top, right, bottom = part
    return sum(any(abs(a - b) > 8 for a, b in zip(old[x:x + step], new[x:x + step]))
               for old, new in zip(rows[top:bottom], now[top:bottom]) if old != new
               for x in range(left * step, right * step, step))


def is_blank(picture):
    """Whether the middle of the picture, without the title bar and the edges, has one colour."""
    (w, h), step, rows = picture
    seen = set()
    for row in rows[h // 6:h - 10]:
        seen.update(row[x * step:(x + 1) * step] for x in range(10, w - 10))
        if len(seen) > 1:
            return False
    return True


class Agent:
    """The MCP server of organza-devtools, which starts the program in a window and uses it from the inside."""

    def __init__(self, program, args):
        server = [ROOT / "target/debug" / f"organza-mcp{EXE}", program, *args]
        self.server = subprocess.Popen(server, stdin=subprocess.PIPE, stdout=subprocess.PIPE, cwd=ROOT, text=True,
                                       encoding="utf-8")
        self.ask("initialize", {"protocolVersion": "2025-11-25"})

    def ask(self, method, params):
        ask = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
        try:
            self.server.stdin.write(json.dumps(ask) + "\n")
            self.server.stdin.flush()
        except OSError as err:
            raise Failed(f"the server is gone: {err}")
        line = self.server.stdout.readline()
        if not line:
            raise Failed("the server is gone")
        return json.loads(line)["result"]

    def tool(self, name, args):
        """What the tool says, and its picture if it gives one."""
        result = self.ask("tools/call", {"name": name, "arguments": args})
        words = "\n".join(part["text"] for part in result["content"] if part["type"] == "text")
        if result["isError"]:
            raise Failed(f"{name}: {words}")
        return words, next((part["data"] for part in result["content"] if part["type"] == "image"), None)


class Case:
    def __init__(self, path, system, out):
        self.name, self.system, self.out = path.stem, system, out
        self.what = json.loads(path.read_text(encoding="utf-8"))
        self.program = ROOT / "target/debug" / ("examples" if "example" in self.what else "")
        self.program /= self.what.get("example") or self.what["bin"]
        self.program = Path(f"{self.program}{EXE}")
        self.agent, self.app, self.pictures, self.taken = None, None, {}, []

    def build(self):
        kind = "example" if "example" in self.what else "bin"
        command = ["cargo", "build", "--locked", "-p", self.what["package"], f"--{kind}", self.what[kind]]
        subprocess.run(command, cwd=ROOT, check=True)
        if self.what.get("agent"):
            subprocess.run(["cargo", "build", "--locked", "-p", "organza-devtools", "--bin", "organza-mcp"], cwd=ROOT, check=True)

    def start(self):
        args = self.what.get("args", [])
        if self.what.get("agent"):
            self.agent = Agent(self.program, args)
            print(self.agent.tool("start", {"window": True})[0])
        else:
            told = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE, "text": True, "encoding": "utf-8"}
            self.app = subprocess.Popen([self.program, *args], cwd=ROOT, **(told if self.what.get("tells") else {}))
        window = self.window(None)
        time.sleep(1)
        # The keys go to the window from the first step on. A system may refuse to give them, but not to a click.
        pids = self.system.pids(self.program)
        self.system.front(window, pids)
        time.sleep(1)
        if not self.system.is_front(window, pids):
            (x, y, w, _), (_, bar) = window.box, window.page
            if bar:
                self.system.click(x + w / 2, y + bar / 2, 1, "left", [])
                time.sleep(1)
            if not self.system.is_front(window, pids):
                raise Failed("the window is not the active one")

    def stop(self):
        for program in (self.app, self.agent and self.agent.server):
            if program:
                program.kill()
                program.wait()

    def window(self, title):
        """The window with this title, or the program's first one. It waits until there is one."""
        end = time.monotonic() + WINDOW
        while time.monotonic() < end:
            pids = self.system.pids(self.program)
            if self.app and self.app.poll() is not None:
                raise Failed(f"the program ended with {self.app.returncode}")
            found = self.system.windows(pids) if pids else []
            if sys.platform == "darwin" and self.what.get("title_bar") is False:
                # macOS does not tell another program that the page begins at the top of the window.
                for window in found:
                    window.page = (0, 0)
            # Without a name it is the window that came first, which has the smallest number on each of the systems.
            found.sort(key=lambda window: int(window.id))
            found = [window for window in found if title is None or window.title == title]
            if found:
                self.first = getattr(self, "first", None) or found[0].id
                return next((window for window in found if title is None and window.id == self.first), found[0])
            time.sleep(0.2)
        raise Failed(f"no window {title or ''} came in {WINDOW} seconds")

    def told(self):
        """What the program says of its page: role, label, is it selected, is it open, value, and box of each element."""
        try:
            self.app.stdin.write("\n")
            self.app.stdin.flush()
        except OSError as err:
            raise Failed(f"the program is gone: {err}")
        nodes = []
        for line in self.app.stdout:
            if line == "end\n":
                return nodes
            role, label, selected, _, value, *box = line.rstrip("\n").split("\t")
            nodes.append((role, label, selected == "yes", value, tuple(map(float, box))))
        raise Failed("the program is gone")

    def sees(self, wanted):
        """Checks what the page shows: `order` from the top, all that is `selected` or `checked`, what is `gone`, and the
        words of some, `values`."""
        end = time.monotonic() + 5
        while True:
            items = [node for node in self.told() if node[0].endswith("Item")]
            have = {"order": [node[1] for node in items if node[1] in wanted.get("order", [])],
                    "selected": [node[1] for node in items if node[2]],
                    "checked": [node[1] for node in items if node[3] == "Toggled(true)"],
                    "gone": [name for name in wanted.get("gone", []) if name not in (node[1] for node in items)],
                    "values": {node[1]: node[3] for node in items if node[1] in wanted.get("values", {})}}
            if all(have[what] == names for what, names in wanted.items()):
                return
            if time.monotonic() > end:
                raise Failed(f"the page has {({what: have[what] for what in wanted})}")
            time.sleep(0.2)

    def spot(self, at, title):
        """A place of the page on the screen: two numbers from its top left, or the label of an element for an agent or
        a program that tells, which may have after it how far from the middle of that the place is."""
        if self.what.get("tells") and (isinstance(at, str) or isinstance(at[0], str)):
            label, dx, dy = (at, 0, 0) if isinstance(at, str) else at
            box = next((node[4] for node in self.told() if node[1] == label and node[0].endswith(("Item", "Button"))), None)
            if not box:
                raise Failed(f"the page has no {label}")
            at = (box[0] + box[2] / 2 + dx, box[1] + box[3] / 2 + dy)
        elif isinstance(at, str):
            words = self.agent.tool("inspect", {"target": at})[0]
            box = re.search(r"([\d.]+) × ([\d.]+) at ([-\d.]+), ([-\d.]+)", words)
            if not box:
                raise Failed(f"no place in: {words}")
            w, h, x, y = map(float, box.groups())
            at = (x + w / 2, y + h / 2)
        window = self.window(title)
        return window.box[0] + window.page[0] + at[0], window.box[1] + window.page[1] + at[1]

    def picture(self, step, name=None):
        name = name or step["picture"]
        path = self.out / f"{self.name}-{name}.png"
        window = None if step.get("screen") else self.window(step.get("window"))
        self.system.picture(window and window.box, path)
        self.taken.append(path.name)
        picture = self.pictures[name] = pixels(path)
        if is_blank(picture):
            raise Failed(f"{name} has one colour")
        if step.get("differs"):
            # A picture of a screen with two pixels to a point has twice the title bar.
            (wide, high), scale = picture[0], picture[0][1] / window.box[3] if window else 1
            part = (0, round(window.page[1] * scale) if window else 0, wide, high)
            if "in" in step:
                (x, y, w, h), (left, top) = step["in"], window.page if window else (0, 0)
                part = [round(side * scale) for side in (left + x, top + y, left + x + w, top + y + h)]
                if part[2] > wide or part[3] > high:
                    raise Failed(f"{name} is {wide} by {high} pixels, and {step['in']} is not all in it")
            count = changed(self.pictures[step["differs"]], picture, part)
            print(f"{name}: {count} pixels are other than in {step['differs']}")
            if count < CHANGED:
                raise Failed(f"{name} looks the same as {step['differs']}: {count} pixels changed")

    def step(self, step):
        system, title = self.system, step.get("window")
        if "picture" in step:
            return self.picture(step)
        if "tool" in step:
            words, picture = self.agent.tool(step["tool"], step.get("args", {}))
            print(words)
            if picture:
                path = self.out / f"{self.name}-{step.get('as', 'agent')}.png"
                path.write_bytes(base64.b64decode(picture))
                self.taken.append(path.name)
            if step.get("says", "") not in words:
                raise Failed(f"{step['tool']} does not say {step['says']!r}: {words}")
            return
        if "click" in step:
            system.click(*self.spot(step["click"], title), step.get("count", 1), step.get("button", "left"),
                         step.get("held", []))
        elif "move" in step:
            system.move(*self.spot(step["move"], title))
        elif "drag" in step:
            system.drag(*self.spot(step["drag"], title), *self.spot(step["to"], title),
                        lambda: "carried" in step and (time.sleep(0.5), self.picture({}, step["carried"])))
        elif "scroll" in step:
            if "at" in step:
                system.move(*self.spot(step["at"], title))
            system.scroll(*step["scroll"])
        elif "press" in step:
            *held, key = step["press"].split("-")
            system.press(held, key)
        elif "type" in step:
            system.type(step["type"])
        elif "sees" in step:
            return self.sees(step["sees"])
        elif "bar" in step:
            at, mark = system.bar(system.pids(self.program), step["bar"])
            if "marked" not in step:
                system.click(*at, 1, "left", [])
            elif step["marked"] != bool(mark):
                raise Failed(f"the mark is {mark!r}")
        elif "opens" in step:
            self.window(step["opens"])
        elif "closes" in step:
            end = time.monotonic() + WINDOW
            while any(window.title == step["closes"] for window in system.windows(system.pids(self.program))):
                if time.monotonic() > end:
                    raise Failed(f"the window {step['closes']} is still there")
                time.sleep(0.2)
        elif "top" in step:
            # Both systems list the windows from the front to the back.
            titles = [window.title for window in system.windows(system.pids(self.program))]
            if sys.platform != "linux" and titles[:1] != [step["top"]]:
                raise Failed(f"the windows from the front are {titles}")
        elif "wait" not in step:
            raise Failed("no such step")
        time.sleep(step.get("wait", 0.5))

    def go(self):
        """Does the steps, and returns a line for each and why the last one failed, if it did."""
        lines, late = [], []

        def end():
            late.append(True)
            self.stop()

        watch = threading.Timer(CASE, end)
        watch.start()
        words = "start"
        try:
            self.start()
            lines.append("✓ the window opens")
            for step in self.what["steps"]:
                if step.get("on", sys.platform) != sys.platform:
                    continue
                words = json.dumps(step, ensure_ascii=False)
                print(f"{self.name}: {words}", flush=True)
                self.step(step)
                lines.append(f"✓ `{words}`")
            return lines, None
        except (Failed, OSError, KeyError, subprocess.SubprocessError) as err:
            why = f"took more than {CASE} seconds" if late else f"{type(err).__name__}: {err}"
            lines.append(f"✗ `{words}`: {why}")
            try:
                self.picture({"screen": True}, "failed")
            except (Failed, OSError, subprocess.SubprocessError) as err:
                print(err)
            return lines, why
        finally:
            watch.cancel()
            self.stop()


def main():
    parse = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parse.add_argument("cases", nargs="*", help="names of cases, all by default")
    parse.add_argument("--out", type=Path, default=Path("live-pictures"))
    asked = parse.parse_args()
    if "CI" not in os.environ and not (sys.platform == "linux" and os.environ.get("XAUTHORITY", "").startswith("/tmp/xvfb-run")):
        sys.exit("This takes the mouse and shows windows on the screen. It runs in CI, or on Linux under xvfb-run.")
    asked.out = asked.out.resolve()
    asked.out.mkdir(parents=True, exist_ok=True)
    system = {"darwin": Mac, "win32": Windows}.get(sys.platform, Linux)()
    paths = [HERE / "cases" / f"{name}.json" for name in asked.cases] or sorted((HERE / "cases").glob("*.json"))
    cases = [Case(path, system, asked.out) for path in paths]
    for case in cases:
        case.build()
    failed, report = [], []
    for case in cases:
        lines, why = case.go()
        failed += [case.name] if why else []
        report += [f"### {case.name}: {'failed' if why else 'passed'}", "", *(f"- {line}" for line in lines), "",
                   "Pictures: " + ", ".join(case.taken), ""]
    text = "\n".join(report)
    (asked.out / "summary.md").write_text(text, encoding="utf-8")
    print(text)
    sys.exit(f"failed: {', '.join(failed)}" if failed else 0)


if __name__ == "__main__":
    if sys.platform == "win32":
        sys.stdout.reconfigure(encoding="utf-8")
    main()
