# Forms

Links and forms work with no script. These add to that.

## Forms the server draws

`draft="/ship/draft"` on a form posts all of it whenever an answer changes, and shows what comes back. A button whose `formaction` is the same address does so too, which is how a row is added or removed. What someone is typing is never overwritten, a section they closed stays closed, and answers arrive in the order they were asked for. With no script the same buttons work as page loads.

A handler answers with `ask.page(...)`, or `ask.refuse(...)` when something is wrong. `Wrong` holds what is wrong by field name, and a field shows it with `error="{wrong.at('email')}"`. The first field at fault takes the focus.

A field that depends on data, such as a form held as JSON, has a name the views do not show. Tell the build the names there can be, and it holds a release to them as it does the rest:

    surface::start(settings.forms(data::fields), models::views())

`data::fields` answers with a `Fields`: for each view, every name and choice its data can produce. `build` lists the forms it still cannot check.

A draft posts when a field is left. Add `data-eager` to post in each pause in the typing, for a form that checks as someone writes.

When a new release is out, a form that is half filled keeps what was typed while the page moves to it. The `keep` module skips passwords, files, `type="hidden"` inputs, card fields (`autocomplete="cc-..."`), `autocomplete="one-time-code"` fields, and anything with or inside `data-private`.

## Files

A form with a file field needs `enctype="multipart/form-data"` and the `upload` module. `<Sent />` in it shows how much has gone. `data-most` on the field is the most bytes one file may be, and is only there to save someone a wait: the handler decides.

```rust
async fn attach(ask: Ask, sent: Upload) -> Answer {
  let mut sent = sent.max_bytes(20_000_000);
  while let Some(part) = sent.next().await? {
    while let Some(bytes) = sent.chunk().await? { … }
  }
}
```

- The file arrives in pieces, so a handler that passes them on never holds a whole file.
- `detect_mime(&bytes)` says what a file is by how it begins. Its name and type are only what someone says it is.
- To refuse one part way, call `dismiss()` first. A browser that is still sending does not read the answer.
- Serve what people upload as a download, never as part of the site.

`<Signature name="signed" value="{signed}" label="…" />` takes a drawn signature. Its value is an SVG path, which the server has to check like any other text.

## Changes shown before their answer

Take the first that can do the job:

1. **Let the control show it.** A checkbox, number or choice already shows what was picked. `guess="change"` on its form sends it, and no answer changes the control while one is on its way. Changes made while one is out are sent together, as the last of them.
2. **Say what you expect.** `guess` on a form, with a `<template>` in the form or in the button that sends it:

        <template into="done" at="start" move="card-{id}"></template>   moves something on the page
        <template gone="card-{id}"></template>                          takes something off it
        <template into="lines">{mine}</template>                        adds a drawn row
        <template region="who-{id}">{next}</template>                   replaces something

   Draw the row to add with the same view as the others. Where its model holds `{words}`, the field named `words` is printed.
3. **Wait.** Show a total, a price or anything else only the server can work out when it arrives.

Guesses are taken off before an answer is shown and put back over it, so changes by other people can arrive in between. A refusal takes the guess back and returns what was typed. With no connection it is sent again, under the same `idempotency-key`, until it gets through. A handler has to do the work once for each key, which `ask.idempotency_key()` gives it. If a proxy or a crash answers in place of the handler, the page keeps the form as it is, and the next press carries the same key.

- Give a row `version="{version}"`, a number that rises with each change. An older copy never replaces a newer one.
- Give a button that comes and goes a `data-key`, so focus stays with the right one.
