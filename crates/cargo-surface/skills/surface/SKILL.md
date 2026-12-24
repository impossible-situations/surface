---
name: surface
description: Builds and changes web apps made with Surface, a Rust framework that draws checked HTML views on the server. Use when a project has a surface.json, when a file ends in .view.html, or when someone asks for a new Surface app.
---

# Working with Surface

Surface draws pages on the server from views and typed data. A view is HTML in a `.view.html` file. Its data is a Rust struct, and an axum handler joins the two. `cargo surface check` compares views, styles and data, so run it after every change to one of them and fix what it names.

## Starting an app

Rust 1.97 or later is needed. Node is not.

```sh
cargo install --git https://github.com/impossible-situations/surface cargo-surface
cargo surface new shelf
cd shelf
cargo surface dev
```

The new app is a reading list with two pages and two forms. Read `src/main.rs`, `src/models.rs` and both views before changing them, then turn them into what was asked for.

## Commands

| Command | Does |
| --- | --- |
| `cargo surface dev` | Runs the app on port 4400 and updates the open page when a file is saved |
| `cargo surface check` | Reads every view, and names the file, line and fix for each fault |
| `cargo surface parts` | Lists the components, and what each one takes |
| `cargo surface parts dialog` | Says when to use one, its keys and what it takes, with an example |
| `cargo surface styles` | Lists the tokens and the classes |
| `cargo surface add dialog` | Copies a component from the kit into the app, where it can be changed |
| `cargo surface build` | Makes a release, which `cargo surface serve` runs |

Run `parts` before writing a component, because the kit may have it. To choose, restyle, change or write a component, follow `KIT.md` in a new app, or the `surface-kit` skill.

## Adding a page

1. Write the view in `app/pages/<name>/<name>.view.html`, with its styles in `<name>.css` beside it.
2. Add a struct for its data in `src/models.rs`, deriving `Model`.
3. Add `page::<Struct>("<name>")` to the list given to `App::new`.
4. Add a route whose handler ends with `ask.page(&[("main", ask.view("<name>", &model))], document)`.
5. Add its address to `layout.pages` in `surface.json`.
6. Run `cargo surface check`.

## Writing a view

```html
<main id="main" class="root" data-key="shelf">
  <h1>Reading list</h1>
  <p>{left.count('book', 'books')} to read</p>
  <ul>
    <li each="book in books" data-key="{book.id}"><a href="/books/{book.id}">{book.title}</a></li>
  </ul>
  <p if="books.is_empty()">Nothing here yet.</p>
</main>
```

- `{name}` prints a value, escaped. `if` and `each` go on the element they apply to.
- A lowercase tag is that HTML element. The kit styles some of them, such as `button`, which takes `kind="primary"`.
- A capitalised tag is a component, and `<Dialog.Title>` is a part of `Dialog`.
- Give anything that repeats an `id` or a `data-key`, so an answer can leave out what has not changed.
- The kit's colours follow the device's light or dark setting. To keep a person's own choice, list its cookie in `surface.json`: `"remembers": { "scheme": ["light", "dark"] }`. Every page then has `data-scheme` before it is painted.
- Put a state in an attribute, such as `data-read="{book.read}"`, and style that. Class names are fixed text.
- A stylesheet applies to its own view. Colours, spaces and sizes are tokens, such as `var(--space-4)`. Set your own in `app/theme/tokens.css`.
- Give every control a name. Put a field in `<Field>` with a `<Field.Label>`, and say what is wrong with it in `error`.
- Use `<NumberField>` for a number, `<select>` for a short list and `<Picker>` for a long one.
- Use `Moment` and `Money` from `surface::view` in models. A `Moment` prints in the reader's time zone.

## Adding behaviour

Use the first of these that does the job.

1. HTML and CSS: `popover`, `<dialog>`, `<details>`, `:has()`. The kit's `Dialog`, `Menu` and `Fold` are built on them.
2. A link or a form. The handler answers with the page, and the browser changes only the parts that differ.
3. `draft="/address"` on a form posts it on each change and draws it again. Use it when fields depend on each other.
4. `guess` on a form shows the expected result before the answer. Never guess a total or a price.
5. A live view, which runs in the browser. Use it when the page has to respond without the server.
6. An island: a `.ts` file beside the view, for pointer, focus or drawing work. It needs esbuild, from `npm install --save-dev esbuild`.

Links and forms work with no script. Keep it that way: write the form and its handler first.

## Handlers

- `ask.page(&[("main", view)], document)` answers with a page, or with the parts of it that changed.
- `ask.refuse(…)` takes the same and says that a form was wrong. Pass back what the person typed.
- `ask.answer().toast("Saved")` adds a notice, and `.open("id")` opens a dialog.
- Check what a form sends in its handler, even where the view already limits it.

## Before finishing

1. `cargo surface check` has no faults.
2. `cargo surface build` works. It also checks the size budgets in `surface.json`.
3. Run the app, open each page you changed and use each form, once with a wrong answer.
4. With `cargo surface dev` running, open `/dev/layout`. It shows every address in `layout.pages` at several widths, and names what does not fit.
