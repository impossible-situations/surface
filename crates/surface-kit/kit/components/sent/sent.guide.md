---
group: Fields
when: a form that takes files, to show how much has gone
---
## Choose something else
- Waiting for an answer with no files: nothing is needed, because the button shows that it is busy.

## Notes
- It shows only while files are being sent.
- The form needs `enctype="multipart/form-data"` and the `upload` module.
- Set `data-most` on the file field to the largest size allowed, and check it in the handler too.
