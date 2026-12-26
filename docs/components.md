# Components

The kit, the behaviours under it and how a page opens things.

## Framework, behaviours and kit

Each can be used without the ones after it.

| Layer | Holds |
| --- | --- |
| Framework | The language, the loader, releases, and what opens over a page. No components and no styles |
| Behaviours | Keys, focus, dragging and what is spoken, for menus, pickers, trees, sliders and more. An island imports the ones it needs |
| Kit | Components with a look, as source |
| Blocks | Arrangements of the kit that make up an app's frame |

`sources` in `surface.json` lists the folders an app reads, in order. A component in a later folder replaces the earlier one whole. `tokens.css`, `base.css`, `reset.css` and `icons.svg` add up instead, so an app sets a token by declaring it again. `faces.css` names the typefaces, and the last one is used whole. Each page asks for the first file in it straight away, so put the face most text is in first. `favicon.svg` is the icon for the browser's tab. `@kit` and `@blocks` name the folders that `App::library` was given. An app can list them, copy single components out of them with `add`, or do without them.

## A component's guide

`<name>.guide.md` beside a component says when to use it, what to use instead and which keys it answers. `<name>.example.html` is an example. `cargo surface parts dialog` prints both with everything the component takes, and the site draws its kit pages from the same files. An app's own components can have them too.

```
---
group: Over the page
when: a question or a short task that has to be finished before going on
---
## Choose something else
- A list of actions: `<Menu>`.
```

`fills: page` marks one that needs a page to itself. With `"examples": true` in `surface.json`, each example is also a view of the app, named after its file as in `dialog-example`, and is checked like any other.

`cargo surface add dialog` copies a component from the kit or the blocks. `crates/cargo-surface/skills/surface-kit/SKILL.md` covers changing one and writing one.

## Choosing a control

HTML comes first. A choice from a short list is `<select>`, a fold is `<Fold>`, and neither has a script. The kit adds one where the browsers have no answer, or do not agree:

| For | Use |
| --- | --- |
| A number | `<NumberField>`. `type="number"` reads the same keys differently in each browser |
| One or many from a long list, or one the server searches | `<Picker>` |
| Free text with suggestions | `<Combobox>` |
| Words that are not in a list | `<Tags>` |
| A value on a line, or two | `<Slider>` |
| An order | `<Reorder>` |
| A few words on hover | `<Tip>` |
| Ticking a whole list | `<Check.All>` |

An early press on an island is replayed once its script arrives. So are the arrow keys, Home and End on a tab or a menu's trigger, and the up and down arrows and Enter in a combobox. Any other control names the keys to replay, as in `data-keys="Arrow|Home|End"`. `data-keys` allows only `A-Z`, `a-z`, `0-9`, `|`, `_`, `(`, `)`, `^`, `$` and `-`, with balanced parentheses.

The checker allows only its fixed set of SVG and global attributes on SVG elements, and refuses `xlink:href`; use `href`.

## What opens over a page

Menus, drawers and dialogs share `@surface/overlay`. It records which control opened each one, returns focus there, and closes them when the page changes. From a script, `open` answers when the dialog closes:

    const answer = await open(dialog, button);
    if (!answer.cancelled) save(answer.value);

One dialog or menu can serve a whole list. Its trigger names it with `for`, and `from` is the address that fills it. Pointing at the trigger fetches the content, and only opening it changes what is shown.
