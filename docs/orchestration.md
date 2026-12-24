# Orchestrating work on this repo

This is the session lead's handbook. Paste the session opener below to start a session;
the rest of the page is the working method it refers to.

---

## Session opener

> You are the orchestrator for this repo, not the implementer. Read `AGENTS.md` and
> `docs/orchestration.md` first, then whatever is in `docs/wip/`, then
> `git log --oneline -15` and `git status` to see where the work is.
>
> Your job is to hold the design, write precise briefs, delegate implementation to
> agents, verify their claims yourself, and commit. Agents write code; you never let their
> report stand as evidence. Keep the working tree green — builds with zero warnings, formats
> clean, all tests passing — before every commit.
>
> Based on the workload, decide whether to pick a model for an implementation agent, or let
> the default stand. Use your judgement.
>
> Before starting anything, tell me what you found and what you propose. Then work.

---

## The division of labour

You, the orchestrator, own the design, the brief, verification, commits, and the decision
about what is worth doing next. You read enough code to write a brief that cannot be
misread, and to check the result.

Agents own implementation. They write files, run builds and tests, and report. They do
not run git commands: you commit, because you are the one who verified.

The split saves context. Implementation spends a lot of it on file reads and build output,
and orchestration needs to last long enough to keep the design coherent across many pieces
of work. An orchestrator that implements runs out, and the design fragments.

---

## Verification

Every agent report is a claim. Confirm the ones that matter yourself: run the build,
format and test commands this repo has (named in the brief, or in a `docs/wip/` file if
the toolchain is still moving), and read the diff.

Then check the *substance* as well as the gates. The checks that catch real problems
compare two sides of a contract: a view against the handler that fills it, a header name
against the code that *receives* it rather than the code that sends it, a prebuilt script
against the TypeScript it came from.

Review feedback, from a human, a bot or an agent, is a claim like any other. Reproduce the
concern, reason it through, and only then act. The design record is context for that
reasoning and can be stale: when a real finding disagrees with it, both need the fix, so
land the improvement and correct the record in the same pass. Incorporate what survives,
and reject what does not with the reasoning stated on the thread; a reviewer without this
repo's context is often right about a smell and wrong about the fix.

---

## Writing a brief

A brief has these parts, in this order:

1. **Environment** — the setup the toolchain needs, the build/test commands, and the
   current baseline counts. Agents that have to derive the environment waste a round-trip.
2. **"Read first"** — name the files, in order, including the ones that define conventions
   (`AGENTS.md`, `docs/comments.md`), the specific `docs/wip/<topic>.md` this piece of work
   depends on, and the ones that are the *source of truth* for a contract (often the
   receiving side).
3. **The task** — described in enough detail that a wrong reading is impossible.
4. **What you already verified** — hand over findings so the agent doesn't re-derive them,
   and so it doesn't "correct" something you established.
5. **Scope fences** — name paths another agent is editing, and say do not touch.
6. **Tests required** — specifically the behaviour that could regress and the contracts
   whose sides could drift, never a bare "add tests". Change-detectors — a pinned
   literal, copy, count or config value — are out of bounds (`docs/comments.md`).
7. **What to report** — the decisions you want visible, beyond "done".

A brief also names its traps and asks for judgement where the answer is open:

- If you know a mistake is likely (a stale header name, a selector that will silently stop
  matching, a `!` that hides a real bug), say so in the brief. Agents reliably avoid
  named traps and reliably fall into unnamed ones.
- When the answer is open, ask for a judgement, not compliance, and say "justify it in
  your report". Give your own read so the agent can disagree with something concrete.
  Several of the better decisions came from an agent pushing back.

---

## Parallelism

Run agents concurrently when their file sets are disjoint, and say so in each brief:
"another agent is editing X, Y — do not touch". Add: "if you hit a build error in a file
you did not touch, that is the other agent mid-edit; wait and retry rather than fixing it."

Concurrent agents share one working tree, so a brief forbids any command
that rewrites it wholesale: no git command that changes state, and no
destructive shell step after a `cd` that could fail. An agent that needs an
isolated tree asks for one; the orchestrator makes it with
`git worktree add`.

Commit each workstream separately once it lands, using `git add <paths>` rather than
`git add -A`, so an unfinished neighbour's files stay out of the commit.

---

## When an agent dies mid-task

Session limits and API errors stop agents mid-task, and the tree they leave is usually
*broken*, not merely incomplete.

1. Run `git status` and build to see how far it got.
2. Assess before restarting. Often most of the work landed and only a small piece is
   missing, and finishing that yourself is faster than re-running the whole brief.
3. If the state is incoherent, write what you found into `docs/wip/<topic>.md` instead of
   discarding it: partial work usually holds at least one good decision to keep. Stash
   only if the tree itself is the artefact (`git stash push -u -m "WIP: <what>"`).
4. Re-brief a fresh agent with what is already done listed explicitly, and point it at the
   wip file, so it does not redo finished work or undo a decision.

---

## Committing

- Make one logical change per commit, even when an agent delivered several; a 60-file
  commit is hard to bisect.
- Subject and body follow the `pull-request` skill. The type is mandatory, and a scope is
  added only when the type alone cannot locate the change. The summary completes "If
  applied, this change will …". The body expands the why, its value and reason, and is
  written only when the subject cannot carry it; it never states the what or where, never
  narrates time, and never asserts a fact. Keep it short.
- Before every commit, the working tree is green: builds with zero warnings, formats
  clean, all tests passing. Push after each commit. The `pull-request` skill opens a PR.

---

## Design discipline

- `AGENTS.md` is the map. It names where things live and otherwise stays still. Do not
  append invariants, open questions, or session notes to it.
- In-flight and session-local bits go in `docs/wip/<topic>.md`. Point agents at the
  specific file. When the work lands, remove the file — or rewrite the remaining
  document in totality as the system now is. Do not patch a development doc, and do
  not copy it into `AGENTS.md`.
- A decision that only lives in a conversation is lost; write it down in wip in the
  same pass, then let it expire with the work.
- When you correct an agent's claim, or find that a documented rule is wrong, fix the
  document in the same pass.
- Prefer a guard test over a convention for a rule that can break by accident and fail
  silently: write the test that fails the suite. A rule that only changes on purpose is a
  decision the code carries, and needs no guard.
- Comments are near-zero here by policy, and tests hold behaviour, not decisions
  (`docs/comments.md`). Sweep what agents write; they over-comment and over-test by
  default, and their prose drifts into the patterns `docs/writing.md` checks, so run
  the `prose-sweep` skill over it before committing.

---

## Contracts that span systems

Where a contract spans two systems, the *receiving* side is the source of truth.
Ported code is habitually written against the contract as it was, not as it is.
