---
group: Layout
when: the detail of one row, beside the list it came from
fills: page
---
## Choose something else
- A task that has to be finished first: `<Dialog>`.
- Two areas that people resize: `<Split>`.

## Notes
- It belongs in a `<Page>`, after its `<Page.Body>`.
- Its address is a page of its own, and `<Panel.Close>` links to the page without it. The back button then works.
- With little room it covers the page. `docked` puts it under the body instead.
