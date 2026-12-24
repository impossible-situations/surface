---
group: Choices
when: a rough amount, or a lowest and a highest, where seeing the scale helps
---
## Choose something else
- An exact number: `<NumberField>`.
- A few fixed steps: `<Segments>`.

## Keys
- The arrows move a thumb by one step, and Home and End go to the ends.

## Notes
- Give it one `<Slider.Thumb>` or two. Two never cross.
- Numbers are written as `{20}`, because they are values and not text.
- The thumbs are range inputs, so they are sent with no script. The script draws the bar between them.
