---
group: Over the page
when: telling someone that their session has ended, without losing their work
---
## Choose something else
- Someone who was never signed in: send them to the sign in page.

## Notes
- Put it in every page that needs an account. A handler opens it with `ask.answer().open("signed-out").signed_out()`.
- What was typed stays in the page, and can be sent again after signing in.
