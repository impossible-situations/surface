---
group: Over the page
when: a question or a short task that has to be finished before going on
---
## Choose something else
- A few settings beside the button that opens them: `<Popover>`.
- A list of actions: `<Menu>`.
- Something people look at while they work: `<Panel>`.
- Asking before something is deleted: `<Confirm>`.

## Keys
- Escape closes it.
- Tab stays inside it, and closing it returns focus to the button that opened it.

## Notes
- `side="end"` makes it a sheet at the edge of the screen.
- Put `from="/books/3/edit"` on the trigger to fill it from the server.
- The handler opens one with `.open("id")`, and no script is written for it.
- Wrap a form's buttons in `<Dialog.Footer>`.
