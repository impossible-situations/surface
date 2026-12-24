---
group: Fields
when: one or many from a long list, or from one that the server searches
---
## Choose something else
- One from a short list: `<select>`.
- Words that are not in any list: `<Tags>`.
- Free text with suggestions: `<Combobox>`.

## Keys
- Typing narrows the list, and the up and down arrows move through it.
- Enter takes one, and Escape closes the list.
- Backspace in an empty field reaches the last one chosen, and again takes it off.

## Notes
- It sends the values, not the words.
- `from` asks an address with what was typed as `q`. The answer is a `<Picker.List>` with the Picker's id in `for`.
- With `many`, keep `<Picker.Chosen>` even when nothing is chosen.
