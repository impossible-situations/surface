---
group: Fields
when: one line of text, an email, a date or a file, or several lines with `<textarea>`
---
## Choose something else
- A number: `<NumberField>`, because `type="number"` reads the same keys differently in each browser.
- A password: `<Password>`.
- A code from a message: `<Code>`.
- One answer from a list: `<select>` or `<Picker>`.

## Notes
- Put it in a `<Field>` for its label, hint and error.
- Set `autocomplete`, so the browser can fill it in.
- `kind="bare"` takes the look away, for an input inside another component.
