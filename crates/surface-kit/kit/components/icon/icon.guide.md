---
group: Status and messages
when: a small picture that helps someone find a control again
---
## Choose something else
- A state: `<Chip>`, which has words.

## Notes
- Screen readers skip it. Put words beside it, or an `aria-label` on its button.
- Add your own to `app/theme/icons.svg`. The build checks each name, and a release holds only the icons it uses.
- When data chooses the icon, make an enum with `view::names!`.
