---
group: Choices
when: picking any number from a short list, or agreeing to a statement
---
## Choose something else
- One setting that applies at once: `<Switch>`.
- One choice only: `<Segments>` or `<select>`.
- Many choices from a long list: `<Picker>`.

## Notes
- Boxes with the same `name` are sent as a list.
- Put a group in a `<fieldset>` with a `<legend>`, so its question is read with each box.
- `<Check.All>` ticks every box of one name. Its script loads when it comes into view, because it shows a mark when only some are ticked.
