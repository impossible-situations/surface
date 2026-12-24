---
name: overview
description: Write or revise an overview — a README that says what Surface or one of its parts is, why it exists, its goals, what it can do and its non-goals. Use when asked to write, rewrite, tighten or review a README, an overview, a purpose or goals document or a "what is this" page, for the repo, a crate or an example, or when a review of one says it reads like marketing, explains internals, or makes claims that may not hold.
---

# Overview

An overview tells a reader with no memory of the work what a system is and
what it lets them do. It stays still while the system changes beneath it:
what moves with each release lives in the guides and the code, and every
sentence is true of the system and checkable against them.

Every sentence also follows `docs/writing.md`. The `prose-sweep` skill
checks it before commit.

## Shape

An overview has these sections, in this order:

| Section | Holds |
| --- | --- |
| Opening, before any header | One sentence naming what it is and what for, then its parts as bullets, each led by the part's name |
| Why it exists | One sentence of what it does, an act per clause |
| Goals | Bullets, each a sentence stating a quality it holds itself to |
| What it can do | Bullets, each a sentence stating an outcome an author or a person using an app gets, named by the use (saving a form, opening a menu), never by route |
| Non-goals | Bullets, each a sentence naming what is out of scope, the first naming the decisions that belong to an app |

The repository's own README adds three sections after these, because it is
the first page a new author reads: Start an app, Guides and Licence.

Each goal, capability and non-goal is a sentence with the thing as its
subject. A part in the opening list leads with its own name, such as
`surface-kit` or `cargo-surface`, because that name is what a reader scans
for.

## Content

- Say why it exists and what an author gets. A sentence that would change
  when the implementation changes belongs to a guide or the code.
- State the quality a setting serves, and leave out limits, ports and
  settings. Those live in `docs/development.md` and `docs/releases.md`.
- Leave out measured figures. A figure moves with each release, so it lives
  on the measures page beside the method that reproduces it.
- Link a fact another document owns. `AGENTS.md` is the map, so link a
  document inline only where a claim rests on it.
- Use Surface's own vocabulary, never another framework's: view, part,
  param, island, behaviour, kit, block, draft, guess, patch, read, topic,
  release.
- Make each claim hold for every app, and say which claims need a script.

## Doing it

1. Gather from the sources of truth: the guides in `docs/` for what the
   framework does, `crates/cargo-surface/skills/surface/SKILL.md` for what an author
   does, and the suites in `tests/` for what is held. A claim no source
   supports stays out.
2. Draft in the shape above.
3. Sweep every sentence. Is it true of the system and checkable? Would
   it survive a change of implementation? Does another document own it?
   Then sweep the file with the `prose-sweep` skill, deciding each pattern
   against `docs/writing.md`. Cut or narrow until each answer is right.

## Before and after

| Before | After |
| --- | --- |
| A blazing-fast, type-safe, server-first web framework with a tiny runtime, islands and a headless UI kit. | Surface is a page framework for Rust services: it checks HTML views against typed data when an app is built, and draws them on the server. |
| - **Type safety.** End to end. | A view that names data its model does not have fails the check, which names the file, the line and a fix. |
| The runtime is only a few kilobytes. | *(cut: the measures page holds the figure)* |
| Built on modern HTML rather than JavaScript. | A menu, a dialog or a fold uses the browser's own element wherever one does the job. |
| - **Client-side apps.** Out of scope. | Apps that draw in the browser or work offline are out of scope: every page is drawn on the server. |
