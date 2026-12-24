# Comments and tests

A chosen value, copy, layout, name or rule is carried by the code that makes it, and needs
no comment explaining it and no test pinning it. Names, types and structure carry the
*what* and most of the *why*, and a skilled reader, human or agent, gets more from clear
code than from prose about it. Every comment is a second source of truth that the compiler
never checks and that rots when the code moves. Every test that restates a decision is a
second copy that fails only when someone changes the decision on purpose. Default to
neither.

## The bar for a comment

Zero comments is the target. A file with no comments is the expected outcome; do not add
one because a file looks bare. Do not budget a comment per function, per tricky line, or
per thing you happened to learn. The right number is however many survive the test below,
and that is usually none.

When in doubt, delete. A comment earns its place by preventing a concrete, likely mistake;
being true, relevant or helpful is not enough. "Might be nice to know" is a deletion. If you
find yourself weighing whether a comment is worth keeping, remove it.

When a comment is wrong, stale or too long, first ask whether it should exist at all, and
only then how to word it. A rewrite keeps a comment that never passed the bar, with fresher
prose and the same maintenance cost, and trimming an essay to three tight sentences is
still a loss when zero sentences was correct. Edit only after deletion has been considered
and rejected for a stated reason.

The bar applies to comments you did not write. Every time you touch a region, re-run the
test on the comments already there: a comment written against older code often does not
survive the change you are making, and keeping it because someone else wrote it is how a
file fills with noise. Deleting a stale comment is part of the change.

A diff that adds many comments most likely skipped the bar; the change is rarely that
subtle. Count them before committing, and trim them before a reviewer has to ask.

Write a comment only when the code cannot carry the point and a skilled reader would
otherwise get it wrong, which means one of these:

- A gotcha or external contract the code cannot show: a library's surprising default, a
  protocol quirk, an ordering a browser requires, a value pinned to a spec.
- Danger with real consequences: data loss, a panic path, a security edge.
- Units, or the meaning of a bare value, that the type does not carry (`micros` → µs since
  midnight).

Delete any other comment. First try to make the code say it, with a better name, a type, a
small function or an enum variant, and write a comment only when the language cannot.

## The durability gates

A comment is written once and read for years. Most bad comments were true when written and
became false later, silently, and the reader who trusted them had no way to tell. Each gate
below asks whether a comment will still be accurate, and still useful, when nobody
remembers writing it.

Put every candidate through every gate. A comment that fails any one gate is deleted, not
reworded until it passes; the commit message carries whatever context was worth keeping.

1. The year test asks whether the comment makes sense on its own to someone arriving in a
   year with no memory of this change. A comment that only parses next to the diff that
   introduced it belongs in the commit message.

2. The staleness test asks whether a plausible future edit could make the comment false
   without touching it. Every "currently", "for now", "at the moment", every count, and
   every claim about what another file does can rot while the code stays correct, and then
   the code is right and the prose is wrong.

3. The enforcement test asks whether a type or a name can hold the point instead; where one
   can, make it and delete the comment. Behaviour that can break by accident, or a contract
   between two independently edited sides, is held by a test ([Tests](#tests)). Anything
   else is a decision the code already carries: delete the comment, and write no test in
   its place. Prose is the weakest available enforcement and the only one that silently
   stops being true.

   This gate has no exception for "the reader needs to know before they start". Anyone
   authoring here should arrive with that context already, from a design doc or the schema
   itself. A comment carrying orientation shows that the docs are missing it: fix them and
   delete the comment. Inline prose is the worst home for context needed *before* reading
   the code, because a reader finds it only by reading the code.

4. The reader-damage test asks whether a future reader who trusted the sentence without
   checking would ship a bug if it were wrong. If so, the point must be enforced (gate 3)
   or not stated as fact. A confidently wrong comment is worse than no comment, because it
   displaces the check the reader would otherwise have done.

5. The changelog test asks whether the comment says *why we changed it* or *why it is this
   way*. Reasons, alternatives considered, what broke before and what a previous version
   did are history, and git holds history with a date and an author. A comment holding
   history has no date, no author and no way to expire.

6. The redundancy test asks whether the fact is already stated somewhere with a stronger
   claim to it: the schema, a sibling declaration, a design doc, the name right beneath it.
   With two copies of one fact, one is updated and one is not, and the reader cannot tell
   which they are looking at.

7. The specificity test asks whether the comment names a measurement, a row count, a
   filename, a timestamp or a person, each a snapshot of one moment. Keep the *constraint*
   they demonstrated ("a day is not always 24 hours, so add days on the calendar") and drop
   the evidence ("off by an hour on 5 April").

Expect most comments to fail a gate.

## Asserted facts

A comment that states a claim as established fact — "the fence guards this write", "this
can never be null here", "verified: X holds", "safe because Y never happens" — is
load-bearing from the moment it is written, which is gate 4. The next reader, human or
agent, trusts it in place of re-checking, builds on it, and inherits the error if it was
wrong, wrong in isolation, or made wrong by a later change, because the comment skipped the
independent verification that reader would otherwise have done.

- Do not encode empirical findings, test results or "I checked and…" claims in a comment.
  They were true for one code state at one moment, and the comment cannot tell a future
  reader whether they still are. A fact that must hold is held the way gate 3 says; a
  decision is already stated by the code. Neither goes in prose.
- State a constraint as a constraint. The imperative that keeps the code correct ("MUST NOT
  run once per page — each listener holds a connection for as long as it lives") tells the
  reader what to preserve; a claimed observation about current behaviour ("this only runs
  at startup") invites them to trust a snapshot.
- Attribute an external contract to its source. "the HTML parser ends an open `<p>` at a
  `<div>`, so the view must not put one there" is checkable and durable;
  "returns empty here because I traced it" is neither.
- When a claim is load-bearing but unenforceable, hedge honestly and point at what would
  break it — "assumes the caller still holds the lease; not re-checked here" — so the
  reader knows to verify it. Never state an assumption as a fact.

## Comments to delete

- Anything the code already says, such as doc-comments on self-evident fields, consts and
  functions (`/// For logs/ledger.` over `id: &str`). If the name, type and signature
  convey it, the doc is noise. Most of the cutting happens here.
- Design and architecture essays. A long file or type header narrating how a subsystem
  works belongs in `docs/`, or nowhere if the code reads cleanly. A one-line file note
  stays only if it earns its place; do not restate the design the code already expresses,
  and never justify a structural choice the code already proves.
- History, change and discovery: "used to", "now lives in", "we reworked", "verified live",
  "this bit us", "the fix for X". Git holds history; describe what *is*.
- References to anything that no longer exists.
- Structural dividers that only announce what the reader can see.
- Incidental service names. Where the code works against a capability, say "the store" or
  "the proxy" and do not name the deployment target. Keep a service-specific value only when
  it is a real external contract correctness depends on.

## Tests

A test confirms behaviour that could regress by accident, or catches two independently
edited sides of a contract drifting apart without anyone noticing. Nothing else earns one.
A test that fails only when a decision changes on purpose is edited in the same commit as
the decision: it caught nothing and cost a second edit.

These earn a test:

- Behaviour that can regress — a flow, a refusal, a fold, a race, an input crossing a
  boundary — asserted as the outcome a caller sees.
- A contract between independently edited sides: a handler against its view, the server's
  answer against the script that applies it, a generated artefact against the code that
  consumes it.
- A rule scan that catches a real accident, such as a request struct that silently accepts
  unknown fields or a secret committed inline. The scan holds the rule, never a literal the
  code happens to contain.

These never earn one:

- A change-detector: a pinned literal, copy, config value, count or naming form
  (`assert_eq!(limit.hits, 10)`, a menu's item count, a page's heading text); a hand-kept
  list checked against itself; a regex over source or docs for decided content.
- A guard against the unlikely: a fact the compiler, types or linter already hold; a
  re-test of a library (serde round-tripping its own derive); a trivial getter or
  `Display` string; exact error prose; an unreachable path.

Shape:

- One case table over a family of near-identical tests. A new case is a row.
- A visual baseline is a regression test. Re-baselining is the review: read the image
  diff before accepting it.
- The bar applies to tests already there. Deleting a change-detector in a region you
  touch is part of the change. Test count is not coverage.

## Design explanation

Architectural rationale lives as one canonical statement in a doc, never scattered across
file headers. In-flight bits go in `docs/wip/<topic>.md`. When a sweep removes a design
essay from code, delete it if a doc already makes the point, or move it to wip for the work
that still needs it. A useful explanation is moved, never dropped, and never parked in
`AGENTS.md`, which is the map and holds no design.

## Language specifics

- A doc-comment (`///`, JSDoc, rustdoc) on a public item meets the same bar as any other
  comment: document the item only when its contract is surprising given the signature. An
  obvious getter, field or constructor gets no doc.
- Prefer a precise type or an enum over a comment describing the set of valid values.
- State a gotcha once, without hedging. If you find yourself explaining twice, the code
  needs restructuring, not more words.

## Views, styles and scripts

The same bar applies: tags, class names, tokens and parameters are the documentation.

- A component's guide says when to use it and which keys it answers. That goes in
  `<name>.guide.md`, which the site and `cargo surface parts` print, never in a comment in
  its view.
- A style worked around one engine's fault keeps a comment naming the engine and the fault,
  because nothing else in the file shows why the rule is there.

## Docs (`docs/*.md`, `docs/wip/`)

How a doc, or a comment, is written follows `docs/writing.md`.

Describe the system as it *is*, with no changelog prose, no "recently switched", no
"verified on <date>", and no defence of a past decision against an alternative nobody is
proposing. A design doc records intent and shape — the boundaries, the trust model, what
talks to what and why — never an individual decision the code already carries, and
never the play-by-play of how it was reached.

Development docs expire with the work, under the same bar as comments. A file that
existed to land a feature is removed when the feature lands, or rewritten in totality if
it still has to exist. Do not patch a paragraph, do not graduate a sentence into
`AGENTS.md`, and do not leave a half-true document that was true of the brief. Delete
first; a rewrite states what is, from the start.

`docs/wip/` is the default home for in-flight bits; keep no diary there and no second
`AGENTS.md`. Method docs (`docs/comments.md`, `docs/orchestration.md`) are not development
docs.
