---
name: surface-kit
description: Chooses, restyles, changes and writes components in a Surface app. Use when a view needs a control or a layout, when an app should have its own look, when a component from the kit has to work differently, or when a new component is needed.
---

# Make the kit your own

The kit is a set of components kept as source: a view, its styles and sometimes a script. An app uses them from the kit, or keeps a copy of one and changes it. This covers choosing a component, setting the look, changing one and writing one.

## Choose a component

`cargo surface parts` lists every component the app has. `cargo surface parts dialog` prints one in full: what it is for, what to use instead, its keys, an example and everything it takes. Read that before using a component for the first time.

Take the first of these that does the job.

1. An HTML element. The kit styles `button`, `a`, `input`, `textarea`, `select` and `time`, and a few more.
2. A component from the kit, or from the blocks, which are larger pieces made of the kit. An app has the blocks when `@blocks` is in `sources` in `surface.json` and `.library(BLOCKS)` is in `main.rs`.
3. A copy of a component, changed.
4. A new component.

## Set the look

Colours, sizes, spaces and speeds are tokens. Declare one again in `app/theme/tokens.css`, and every component follows it. Declare only what differs from the kit.

```css app/theme/tokens.css
:root {
  --hue: 32;
  --accent: light-dark(oklch(0.5 0.13 32), oklch(0.78 0.11 32));
  --on-accent: light-dark(oklch(0.99 0 0), oklch(0.2 0.02 32));
  --radius: 0.125rem;
  --font: Georgia, serif;
}
```

- `cargo surface styles` lists the tokens there are.
- Give each colour a light and a dark value with `light-dark()`.
- `--hue` tints the greys. `--accent` is for the main button, focus and what is chosen.
- `--fast`, `--slow` and `--wait` are zero for people who ask for less motion, so never write a duration yourself.
- Add icons to `app/theme/icons.svg`, as `<symbol id="anchor" viewBox="0 0 24 24">`. One with the same id as the kit's replaces it.

## Change a component

Set a token or a parameter first. Copy a component only when neither can do it.

1. Run `cargo surface add dialog`. It copies the folder to `app/ui/dialog/`, and lists any tokens or icons the app has to add.
2. Change the copy. It replaces the kit's everywhere, including inside other components.
3. Run `cargo surface check`. It names every page that uses a part or a parameter you removed.
4. Change `dialog.guide.md` and `dialog.example.html` to match.

- A page cannot style a component from outside. Give the component a parameter, and style that.
- A copy does not follow later changes to the kit.
- To go back to the kit's, delete the folder.

## Write a component

Give it a folder of its own, such as `app/ui/stages/`. The file has the component's name in small letters, and every file name in the app is different.

```html app/ui/stages/stages.view.html
<part name="Stages" about="how far something has come, as named steps in order">
  <param name="label">
  <param name="now">
  <ol class="root" aria-label="{label}"><children /></ol>
</part>
<part name="Stages.Step" required about="one step; it is marked when its name is the one in now">
  <param name="name">
  <li class="step" aria-current="{Stages.now == name ? 'step' : 'false'}"><children /></li>
</part>
```

```css app/ui/stages/stages.css
.root {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2) var(--space-6);
}
.step {
  padding-block-start: var(--space-2);
  border-block-start: var(--bar) solid var(--line);
  color: var(--quiet);
}
.step[aria-current="step"] {
  border-color: var(--accent);
  color: var(--ink);
}
```

- Start from the HTML element that does the most, such as `<details>`, `<dialog>`, `popover` or a radio button.
- Say in `about` what the part is for. `parts` and the checker print it.
- A `<param>` with no `default` is required. List the choices with `values="plain good bad"`, or give a type with `takes="number"`, `bool`, `moment`, `money`, `list` or `view`.
- `<children />` is where the content goes. A part reads its parent's parameters as `{Stages.now}`.
- `required` and `once` on a part are checked where the component is used.
- Put a state in an attribute and style the attribute. A class name is fixed text, and belongs to its own file.
- Write roles and `aria-` attributes in the markup, so they are right before any script loads.
- The checker allows only its fixed set of SVG and global attributes on SVG elements, and refuses `xlink:href`; use `href`.

## Add a script

Most components need none. Write one for keys, dragging or drawing that HTML and the server cannot do.

A tag with a hyphen is an island. Its script has the tag's name and sits beside the view. It loads when a pointer or focus first reaches the element, and an early press is replayed.

```html
<count-words class="root"><textarea aria-label="Your words" data-part="text" on-input="count()"></textarea> <output data-part="total"></output></count-words>
```

```ts count-words.ts
import { island } from "@surface/island";

island("count-words", (host, parts, signal) => ({
  count() {
    parts.total.value = String(parts.text.value.split(/\s+/).filter(Boolean).length);
  },
}));
```

- Take the hard parts from the framework, such as `@surface/roving` for arrow keys, `@surface/listbox` for a list under a field, `@surface/menu`, `@surface/hover`, `@surface/reorder`, `@surface/splitter`, `@surface/tree`, `@surface/typeahead` and `@surface/say` for screen readers.
- Pass `signal` to every listener.
- Open a dialog with `open` from `@surface/overlay`, never with `showModal`.
- List the keys in `data-keys="Arrow|Home"`, so one pressed before the script loads is replayed. `data-keys` allows only `A-Z`, `a-z`, `0-9`, `|`, `_`, `(`, `)`, `^`, `$` and `-`, with balanced parentheses.
- The control has to work, or be a plain form field, with no script.

## Write its guide

Two files beside the view tell people and agents when to use the component. `cargo surface parts stages` prints both.

```md app/ui/stages/stages.guide.md
---
group: Status and messages
when: showing which of a few named steps something has reached
---
## Choose something else
- One state in a word: `<Chip>`.

## Notes
- Name the steps as the people doing them would.
```

```html app/ui/stages/stages.example.html
<Stages label="Repair" now="mend">
  <Stages.Step name="in">Booked in</Stages.Step>
  <Stages.Step name="mend">Being mended</Stages.Step>
  <Stages.Step name="out">Ready to collect</Stages.Step>
</Stages>
```

- `when` finishes the sentence “Use it for …”.
- Name the component to use instead, for each case that is close but not right.
- Write a `## Keys` part when it has a script that answers keys.

## Before finishing

1. `cargo surface check` has no faults.
2. Open a page that uses it in light and in dark, and at 320 pixels wide.
3. Use it with the keyboard alone. Focus is always visible, and never lost.
4. Turn scripts off. What it does is still possible, or its form can still be sent.
5. `/dev/layout` shows nothing covered, cut off or too small to press.
