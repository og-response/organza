---
title: Organza for AI agents
about: A skill, the signature of every public name, tested examples and a starter project. An agent does not guess here, and it can look at the window it made.
---
## Install the skill

The prompt above works at once. In a project that you keep, give the agent the skill as files.

For Claude Code:

```sh
mkdir -p .claude/skills/organza
curl -L https://github.com/og-response/organza/archive/main.tar.gz | tar xz --strip-components=3 -C .claude/skills/organza organza-main/skills/organza
```

Codex reads the same files from `.agents/skills/organza`. For any other agent, put one line into the `AGENTS.md` of your project:

```text
The windows of this app are made with Organza. Before you write any, read https://og-response.github.io/organza/skill/SKILL.md
```

## What is in it

{{files}}

The list of names comes from the compiler, so it cannot name a method that is not there. A program in the repository builds every example and the starter project, runs their tests and draws the picture.

## An agent that sees its window

Organza can draw an app into a picture with no window and no display. So an agent need not hope that the page looks right:

1. It writes a part and runs `cargo check`.
2. It runs the app with `--shot out.png`, opens the picture and looks at it, in light and in dark.
3. It presses and types in a test that needs no window, no GPU and no fonts, and takes a few milliseconds.

{{made}}

## Did it help?

{{tests}}

## Every page as Markdown

- Put `.md` after the address of any page of the guide, the components, the news and the comparisons: [layout.html.md](guide/layout.html).
- [llms.txt](llms.txt) lists all of them, each with one line about it.
- [llms-full.txt](llms-full.txt) has the skill, the examples, the guide, the components and every public name in one file.

## To change Organza itself

An agent that works in the repository of Organza reads [AGENTS.md](https://github.com/og-response/organza/blob/main/AGENTS.md) there: what to run, what a change needs, and where things are.
