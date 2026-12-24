---
name: prose-sweep
description: Read prose for the patterns docs/writing.md checks, keep each only where it earns its place, and rewrite the rest plainly. Use before committing a change that adds or edits a doc, skill, API error or log message, comment, commit body or pull request body; when asked to sweep, copy-edit, tighten or clean up writing across a set of files or the whole repo; or when a review says prose reads as mannered, coy or padded.
---

# Prose sweep

This sweep applies `docs/writing.md` by reading. The person or agent sweeping
reads each paragraph whole and decides each pattern against that document's
tables. It runs beside the comment sweep in `docs/comments.md`, and the pull
request skill's pre-PR gate runs it over the branch.

No search replaces the reading. Most of these patterns span sentences, and
whether a use earns its place depends on what a reader would otherwise get
wrong. A search for them misses most instances and flags uses that should
stay, which invites edits made to clear a match.

## A change

1. List the files the change touches that hold prose:
   `git diff --name-only <base>`, kept to docs, skills, and code files whose diff adds or edits a
   comment or a string a person or an agent reads (error messages, log
   lines, refusal reasons). Add the commit messages and
   the drafted pull request body.
2. Read each changed paragraph whole, with the paragraph before and after
   it. In code, read each changed comment and string.
3. Check each paragraph against the tables in `docs/writing.md`. These
   questions find most instances:
   - Could someone who did not know the change have written this
     sentence, where it claims detail? Then it carries none.
   - Does a summary list each item, where its scope in a sentence would
     do?
   - Does a sentence open with what something is not, or set up a reading
     to knock down?
   - Does a sentence call something the key, real, actual or one thing
     where it could say what the thing does?
   - Does a table, figure, median or log do the act, or hold an intent?
   - Does "those", "the sixth" or "it" point further back than the last
     sentence?
   - Does a header tease or argue where it could name the topic?
   - Does a paragraph end on a line that restates, generalises or moralises?
   - Is there a run of fragments, or an image where a literal word exists?
   - Does a bold phrase, "Note:" or a count lead a sentence or a list?
   - Is there a "rather than", "so that", intensifier or rhetorical question?
4. Decide each instance. Write the plain rewrite, then keep the original
   only if it meets that row's "earns its place" column and says more than
   the rewrite. Delete first: a closer, a significance line or an aphorism
   usually has no content to keep.
5. Check the structure. Within each document the same job uses the same
   structure, as "Consistent structures" in `docs/writing.md` sets out. Where
   a change adds to a document, follow the structure it already uses.
6. Read a substantially changed document once from the top for its job, as
   the person who opened it to do one thing. Fix contradictions, repeats and
   orphaned references.
7. Run the checks `AGENTS.md` names for each stack the change touched.

## The whole repo

A full run applies the same reading to every file, split so each reader
holds a set small enough to read whole.

1. Partition the corpus by document class into disjoint sets: the README
   and method docs, the design records in `docs/`, and repo skills. Split a
   set further when one reader cannot read it whole.
2. Give each set to a fresh reader, not the author of the text, with
   `docs/writing.md`, this skill and the set's own conventions, such as a
   skill's output formats or a protocol's own terms. An author reads past their own patterns.
3. Each reader changes how the text is written and never what it claims,
   and reports each pattern it kept with the row that earns its place, the
   structure it chose for each job in each document, and any claim it
   suspects is wrong.
4. Review each set's diff before committing it, reading the kept patterns
   first, and run the set's checks. Commit each set on its own.

## Scope

Rewrite how a sentence is written, never what it claims. If a claim looks
wrong, check it against the code and fix it as its own change, or report it.
A rewrite of text that a person or an agent acts on, such as a tool
description or a help page an operator follows, keeps every instruction it
carried.
