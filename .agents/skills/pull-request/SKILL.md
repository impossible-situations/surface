---
name: pull-request
description: Open a pull request (and shape commit subjects and bodies) with a semantic title that completes "If applied, this change will …", plus a minimal high-signal body — value and reason, never the what or where. Use when committing, or when the user asks to open, raise, or draft a PR, or says "/pull-request".
---

# Pull Request

Open a PR whose title and body carry the most context for the least reading. Assume a
reviewer who is competent but has no memory of the work. The title rule below governs
every commit subject on the branch too, and the durability bar that governs comments
governs every commit body and the PR body.

## Steps

1. Run the pre-PR gate below. It must pass before anything else.
2. Fetch the base, then diff the branch against the merge-base:
   `git diff $(git merge-base origin/<base> HEAD)...HEAD`. The base is the branch this
   work forked from, not a hardcoded `main`. Read enough to judge value and risk, not
   to narrate the changes.
3. Push the branch if it has no upstream. After a rebase, force-push with
   `--force-with-lease`.
4. Draft the title and body by the rules below, and write the body to a scratch file.
5. Open the PR with `gh pr create --title "<title>" --body-file <file> --base <base>`.
   Open it as a draft unless asked to mark it ready. For a user-facing change, capture
   a visual (see below) before opening, and embed it near the top of the body.

Never list what changed in which file; the diff already says that. The body explains
_why it matters_, _what could break_, and _how a human checks it works_.

## Pre-PR gate

Run the gate on the branch diff before drafting. Fix what fails, and do not open a PR
over a red gate.

1. Apply the comment and test rubric (`docs/comments.md`) to every comment and test the
   branch adds or changes. Delete comments that restate the code or narrate the change;
   keep only a non-obvious constraint a reader would otherwise "fix" into a bug. Never
   leave an asserted empirical fact a future reader would trust instead of verifying:
   state constraints, not conclusions. Delete a test that pins a decision rather than
   behaviour or a contract.
2. Sweep the prose. Run the `prose-sweep` skill over the branch diff, and over the
   drafted PR body before opening, deciding each pattern against `docs/writing.md`.
3. Run the build, format, and test commands of each stack the branch touched, as this
   repo has them (named in the brief, or in a `docs/wip/` file if the toolchain is
   still moving). Don't invent a stack run for a markdown change.
4. Clear `docs/wip/` of this work before the PR opens. That covers the feature
   directory the spec and tickets live in (`docs/wip/<feature>/`, `issues/` included),
   any flat `docs/wip/` note, and any design doc that existed only to land this work.
   Remove each, or rewrite the one that survives in totality as a durable doc
   elsewhere. Do not patch a development doc into a durable one, and do not carry
   tickets into the PR; they were the working record, not the deliverable.
   `git status docs/wip/` and the branch diff both come back clean of them.
5. For a docs-only change, still run the comment and test rubric, the prose sweep and
   the development-doc lifetime check.

Report a one-line gate summary. If anything failed and you couldn't fix it, stop and
surface it without opening the PR.

## Commits and titles

Commit subjects and PR titles are semantic. The **summary** (the words after `type:`
or `type(scope):`) must complete the phrase _"If applied, this change will …"_ —
imperative, no trailing period on the subject.

- Write the subject as `type: summary`. **The type is mandatory. A scope is optional and
  used only when necessary.**
- Types: `feat` `fix` `refactor` `test` `perf` `docs` `chore` `build` `ci`.
- Add a scope only when the type alone cannot locate the change, when two workstreams
  of the same type would otherwise collide. Prefer no scope. A scope names the area:
  `feat(auth): …`.
- Keep the subject short. Lead with the outcome, not the mechanism, and drop trailing
  qualifiers the subject doesn't need: `ignore host artifacts`, not
  `ignore host artifacts at the root`.
- Say the act in its plain verb — rename, remove, move, split, add — and stop.
  The reason it takes this shape belongs in the body, never the subject:
  `move the live-key limit onto the write`, not `hold the live-key limit
  where the clock is`.
- Name the change, never the iteration process: `record architecture`, not
  `record the architecture and open wave 0`. Waves, sessions, and plans are how work
  happens, not what it changes.
- Make one logical change per commit.

Good: `feat: keep the agent file a map`
(If applied, this change will keep the agent file a map)

Bad: `feat: changes to AGENTS.md and docs/`
Bad: `Point the durable record at AGENTS.md` — missing type; still a legal summary,
but not the house shape.

The PR title follows the same rule for the whole change; it is not a concatenation of
commit subjects.

Merge by squash. A PR is one discrete unit of work and lands as one commit whose
subject is the PR title; the branch's commit sequence is working record, not history.

## Commit body

The body expands on the why, and only when the subject cannot carry it. Omit it when
the subject is the why.

Write the value, and the reason the change takes this shape: the trap avoided, the
alternative rejected, the constraint that forced it. Leave out the what and the where,
which the diff already shows: no file paths, no module names, no "updated X to Y".

A commit body follows `docs/writing.md`, and the comment bar applies, because a future
reader will lean on it:

- Write nothing temporal: no "now", "currently", "recently", "after this", and no
  play-by-play of how it was reached.
- Leave out an asserted fact a reader would trust instead of checking. State the
  constraint or the reason, not a snapshot ("verified that X holds", "this can never be
  null").
- Cut any line that does not change what a reader would do.

## PR body

Order: value → visual (if any) → risk/areas → schema → test script. Keep every
section as short as it can be while still standing alone. The commit-body bar applies
to every sentence: why, not what; not temporal; not an asserted fact.

### Value

Write 1–3 sentences on what the user or system gets, at the altitude of the whole
change: its kind, its scope, and any part that changes its risk. List no individual
fixes; the commits do. Each sentence states something true of the system now, never how
the work was found or that a document now explains something.

### Visual

For a user-facing change only, show a before/after screenshot for a focused change, or
a short walkthrough of the single highest-impact change for a larger feature. Embed the
file. If the change is not user-facing, skip this section entirely.

### Risk and areas

Write one line for the whole change. Do **not** tag individual test sections with
their own risk or area.

```
**Risk:** medium · **Areas:** docs
```

- Risk ∈ {low, medium, high} — assessed blast radius if it's wrong.
- Areas name where the change lands, in the vocabulary the layout already has —
  never a coined label.

### Schema

If the change edits the schema of record, say what apply does and flag anything
irreversible or lock-taking. If it does not, omit the section.

### Test script

The test script tells a non-technical person how to verify the key features by hand.

- Give each key feature one `###` section, not one per file or per endpoint. Cover the
  features that matter, not every action; users are capable.
- Under each heading, write a **single sentence** stating what that case is meant to
  prove.
- Follow it with a 2-column steps/expected table. Group the steps into the few
  meaningful ones, and give the assertion and expected outcome, not every tap.
- If a change has **no user-facing or user-reachable way to test**, say so in one line
  and note that automated tests cover it; don't invent a manual path. If the **whole**
  PR is untestable by hand, reduce the section to a single such line with no headings.

## Test-script shape

```markdown
## Test Script

### Prerequisites

- <only what's actually needed>

### <the case>

Proves <what this case is meant to prove>.

| Steps | Expected |
| ----- | -------- |
| …     | …        |
```

## Length

Write the least prose that still gives context, direction, and rationale. If a line
doesn't help a reviewer decide or a tester act, cut it.

## Leave out

The body describes _this change_, for a reviewer and a tester. Cut anything else:

- Follow-ups and deferred work stay out: no "not in this PR", no "next branch", no
  advisories to chase later. Track those elsewhere; a PR body is about what's here.
- Test-harness and CI caveats stay out. Don't explain why something can't be
  unit-tested or which env flag makes a check a no-op; if there's no manual path, the
  test-script rule already covers it in one line.
- File paths, module names, and symbols stay out. Say what changed in plain terms,
  not `docs/foo.md`; the diff names files, and the body names behaviour.
- Doc and config pointers stay out of the prose. Don't cite a rubric filename in a
  sentence; state the outcome ("comments cut to the rubric"), not where the rubric
  lives.
- The mechanism stays out unless a reviewer needs it to judge risk; name the outcome.
