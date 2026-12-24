---
group: Buttons and menus
when: something a person does now, such as saving, opening or removing
---
## Choose something else
- Going to another page: `<a>`, with a `kind` if it should look like a button.
- Several actions on one thing: `<Menu>`.
- A setting that stays on or off: `<Switch>`.

## Notes
- Use one `primary` button on a page or in a dialog.
- Set `type="submit"` in a form. Without it, a button does not send the form.
- Give an `icon` button an `aria-label`.
- `kind="bare"` takes the look away, for a button inside another component.
