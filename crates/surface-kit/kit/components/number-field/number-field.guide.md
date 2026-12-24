---
group: Fields
when: a number that someone types or steps, such as copies or hours
---
## Choose something else
- A rough amount where the exact number matters less: `<Slider>`.
- A phone number or a code: `<input>`, because nobody adds one to it.

## Keys
- The up and down arrows step it. Page Up and Page Down take larger steps.

## Notes
- It is tidied when the field is left. A number outside `min` and `max` stops the form, and the field says why.
- Set `keyboard="decimal"` for parts of a number, or `text` if it can be negative.
- Check the number in the handler too.
