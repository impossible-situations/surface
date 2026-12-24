---
group: Fields
when: a first and a last day, such as a booking or a report
---
## Choose something else
- One day: `<input type="date">`.
- A moment with a time: `<input type="datetime-local">`.

## Keys
- The arrows move by a day or a week, and Home and End go to the ends of the week.
- Page Up and Page Down change the month, or the year with Shift.
- Escape gives up a range that has only its first day.

## Notes
- The two date fields work with no script. The calendar fills them in.
- Turn what it sends into moments with `ask.reader.day(d, end)`, because a day is not always 24 hours long.
