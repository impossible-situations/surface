---
group: Fields
when: every control in a form that has a label
---
## Choose something else
- `<Check>`, `<Switch>`, `<Segments>` and `<Slider>` have their own labels.

## Notes
- It joins the label, the hint and the error to the control. Do not write `for`, `id` or `aria-describedby` yourself.
- Set `error` from the handler with `error="{wrong.at('email')}"`. The first field with an error takes the focus.
