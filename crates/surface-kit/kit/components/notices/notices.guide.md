---
group: Status and messages
when: a short message that something worked, which goes away by itself
---
## Choose something else
- Something that needs reading or an answer: `<Alert>` or `<Dialog>`.
- What is wrong with a form: `error` on the `<Field>`.

## Notes
- Put `<Notices />` in the page once. A handler adds one with `ask.answer().toast("Saved")`.
- Never put anything in a notice that people need later.
- A form sent with no script gets a whole page back, so the notice is not shown.
