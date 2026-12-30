---
title: A terminal, a code editor, and changes without a restart
about: You save a change of the code and the open window shows it. And three new widgets are ready, among them a terminal for the shell of the user.
---
You save the file, and the window that is open shows the change a moment later. What the user did stays: the count is what it was, and the open tab is still open. One macro does it, `organza_reload::view!`, and a program that you ship has nothing of it. [The guide](../guide/a-page-that-follows-from-its-state.html#change-the-code-while-the-app-runs) has the steps.

Three widgets are new:

- A [terminal](../components/terminal.html). The shell of the user runs in it, or any other program, on macOS, Windows and Linux. Without a program it shows what the app gives it, such as the output of a build.
- A [code editor](../components/code-editor.html) with colours, line numbers and undo.
- A [colour picker](../components/color-picker.html) with an area, strips for the hue and the opacity, a code, and ready colours.

## What they cost

Measured on an M5 Max, in the time of the processor for the change and the frame after it, without the graphics processor:

| | Time |
| --- | --- |
| Type a letter in the terminal | 14 µs |
| Write a whole screen of 94 by 29 in it, with colours | 127 µs |
| Give it another width, with 10,000 rows that scrolled away | 3 to 4 ms |
| Scroll 100,000 lines of code | 14 µs |

A program that prints a million numbers is done after a second, and the page goes on at its rate meanwhile.

## What to know

The terminal shows no pictures and no links, and a program in it cannot read the clipboard. A browser and a phone run no programs, so there it shows only what the app gives it. When you change a type of the app, and not only its page, the app starts again by itself.
