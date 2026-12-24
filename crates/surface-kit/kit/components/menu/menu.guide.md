---
group: Buttons and menus
when: several actions on one thing, or a right click on it
---
## Choose something else
- One or two actions: show them as buttons.
- A form or a paragraph: `<Popover>`.
- Moving between pages: links in a `<nav>`.
- A choice that is sent with a form: `<select>`.

## Keys
- The up and down arrows, Home and End move between items, and typing finds one by name.
- The right arrow opens a sub menu and the left arrow closes it.
- Escape closes the menu and returns to its button.

## Notes
- Give a long list one menu. Each row's trigger names it with `for`, and `from` is the address that fills it.
- Put `data-area` on the row, and a right click or a long press opens the menu too.
- An item is a link when it has an `href`.
