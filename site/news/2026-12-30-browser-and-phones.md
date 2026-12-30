---
title: The same app in a browser and on a phone
about: An app made with Organza now also runs in a browser, on iOS and on Android. And Organza is measured next to Blood on three systems.
---
An app made with Organza is one program with a `main`. Until now it opened a window on macOS, Windows or Linux. The same program now also runs in three other places:

- **In a browser.** WebGPU draws the page in a canvas. An example with buttons, fields and a list is a file of 0.98 MB.
- **On iOS.** Metal draws it, as on a Mac.
- **On Android.** Vulkan draws it, as on Linux. The app for a phone is a file of 1.29 MB.

You build it for another target and change nothing in the page. A finger scrolls, clicks, drags, and opens a context menu when it rests. The keyboard on the screen comes when a field has the focus. A page at rest needs no processor there either. Screen readers find the page in all three: VoiceOver, TalkBack and the one next to a browser get each button, field and slider with its name, and can press and set them.

The guide has the steps: [in a browser](../guide/in-a-browser.html), [on iOS](../guide/on-ios.html), [on Android](../guide/on-android.html).

## What to know

All three are new. Our tests use the page in Chrome, in Apple's simulator and in Android's emulator. They also read what the system tells a screen reader. Nobody has tried them on a real phone yet, or listened to a screen reader there. File dialogs and notifications are not there, and an app has one page and no more windows.

## Next to Blood

Blood is a language with a UI library of its own. We ran the same nine pages in both on the machines of GitHub, five rounds each. This is the processor time that Blood takes for a frame, divided by Organza's:

| | Blood ÷ Organza |
| --- | --: |
| A virtual Mac | 3.0 |
| Linux without a graphics card | 12.5 |
| Windows without a graphics card | 40.3 |

Without a graphics card the processor draws, and Organza draws again only what changed. Blood is ahead in other things: its regular expressions, TOML and Markdown are 1.6 to 3.5 times faster than the usual crates of Rust, and it checks a small change sooner on a Mac and on Linux. [The comparison](../compare-blood.html) has all of it.

Two more things changed since yesterday. On a Mac a long animation wakes the program about once a frame and not twice. And an app can open more windows than one.
