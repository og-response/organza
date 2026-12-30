---
title: Native apps in Rust that update only what changed
about: Organza is a GPU UI framework for macOS, Windows and Linux, and now also for a browser, iOS and Android. It has its own layout, text and widgets, and needs no other crate.
---
## Press a cell

Organza keeps the tree of your page and knows which part of it you touched. It writes only that part again. On Windows and Linux every other pixel stays where it was; on macOS the whole frame is still drawn.

{{cells}}

- **1.4 µs** to change the style of one cell in 10,000 rows
- **4 boxes** at most are laid out for a new text in one of 10,000 rows
- **4 µs** of a frame for each row that scrolls into a list of 100,000
- **0 frames** when nothing changes

## Say how the page looks, and change the state

`draw` describes the page for a state. A click changes the state, and Organza changes only the nodes that differ: a page of 1000 is described and compared in about 0.1 ms. Where that is too much, a setter changes one node directly.

{{counter}}

## Widgets you can press right here

Organza drew each of their states, and this page shows the one that fits what you do. They come with a light and a dark theme, work with the keyboard, and tell screen readers what they are.

{{widgets}}

## First on the screen

The same nine scenes in Organza, in GPUI Fast and in Zed's GPUI, on Windows 11 with a discrete GPU, on 22 December 2026.

{{race}}

A frame also takes 1.2 to 3.4 times less GPU time than in GPUI Fast. [What we measured since](news/2026-12-29-ahead-on-the-gpu.html) has every scene, and where Organza is still behind, and [the comparison](compare.html) lists what GPUI has and Organza does not.

## Next to Blood

Blood is a new language, and its own library draws windows on the GPU too. We wrote nine busy pages and a file browser in both, and measured them on one Mac.

{{blood}}

Organza takes 1.6 to 3.6 times less CPU time for a frame, because it changes only what differs. Without a GPU the gap is larger: 12 times on Linux and 40 on Windows. It has more controls ready: 42 kinds of the 65 we looked for, and Blood 31. Blood has been on the web and on phones for longer, and it checks a change sooner on a Mac and on Linux. [The comparison](compare-blood.html) has all of it, with the same counter in both.

## Hand it to your AI agent

Copy this. The agent reads [the skill](agents.html), takes the starter project and looks up each name in a list from the compiler, so it does not guess. Then it draws its window into a picture and looks at it.

{{agents}}

## News

{{news}}

## Before you choose it

Organza is young. This is what you would miss today:

- The browser, iOS and Android are new. Apps were used there in Chrome and in the simulators, not yet on a real phone.
- The Linux window has run only with a software GPU.
- Screen readers were tested through the system's own interfaces, not yet by hand.

The [roadmap](roadmap.html) says what comes next.
