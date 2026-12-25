# The tour

One file for each site, read by the bar and the overview. The sites do not know about it.

| Field | Holds |
| --- | --- |
| `site` | The name `main.rs` gives the site |
| `name`, `about`, `href` | How the site is listed, in one short line, and where it opens |
| `from` | The folder it is in, and anything to know before using it |
| `unlocks` | What it shows about the framework, one sentence each |
| `stops` | The pages worth explaining. `path` matches a page and those under it, and `*` stands for one step of a path. Each has a `name`, an `about` and its `notes`, and an `href` to open when `path` is not an address |

A note has a `title`, a `text` of one or two sentences and, where it helps, the `code` that does it.
