# Writing

This applies to every piece of prose someone reads in or from this repo:

- design records, guides, the README;
- skills and their references;
- API error messages and log lines;
- comments, commit messages and pull request bodies;
- what an agent writes to the person it is working for.

Each sentence states something true about the system, in plain words, with
the thing it is about as its subject. Comments add their own rules
(`docs/comments.md`).

## Plain statements

- Say what the thing is or does. Write the positive fact and leave out the
  alternative nobody proposed.
- Make the actor the subject. A person, a client, a service or a function
  does the act. When the point is a number, state the number.
- Name things where they appear. Write "the five rows from the ledger"
  where "those five" would send the reader back, and define a term where it
  first appears.
- Write whole sentences. Merge a run of fragments into one sentence that
  says how its parts relate.
- Name the topic in a header. A header is a noun phrase a reader can scan
  for, such as "Rate limits" or "Open gaps".
- Lead with the fact. Put the point in the first sentence of a paragraph,
  bullet or reply, with no label, preamble or count in front of it.
- Stop when the point is made. Leave out a closing line that restates,
  generalises or adds a moral to what came before.
- Use literal words. A figure of speech that needs decoding hides a claim
  the reader could check.

## Information and altitude

A summary sits at the altitude of the reader's decision: the kind of
change, its scope, and anything that changes its risk. It does not list
each item; the commits, the diff or the sections below do. A pull request
that fixes several small inconsistencies says so in a sentence and names
only the fix a reviewer must weigh.

Below that altitude, a sentence earns its place by telling the reader a
fact they could not have written without knowing the subject. If someone
who did not know the change could have written a sentence that claims
detail, it carries none: replace it with the fact it points at, or cut it.

## Patterns to check

Each pattern below reads as considered writing and often carries less than
it seems to. None is banned outright: each has a place, named in the last
column. Every use is checked against that column, and against the plain
rewrite beside it, before it stays. When the plain statement says the same
thing, the plain statement wins.

| Pattern | Example | Plain rewrite | Earns its place when |
| --- | --- | --- | --- |
| Negation-first reveal | It is not a wrong answer. It is a non-answer. | It returns no answer. | It corrects a misreading readers actually hold, and the next sentence says what the misreading costs. |
| Significance designation | It is the leg that answers the actual question. | This leg measures time to first token. | The reader must choose among items and the ranking is the point; name the measure (the slowest step, the only write). |
| Abstraction agency | Median hides it. The table shows it. | The median is 40 ms because 3% of requests are slow; the p99 column lists them. | A record really holds the thing: the log records, the audit trail lists. Never give an artefact intent (hides, knows, wants). |
| Deferred noun | Five of those six rows are one cluster. The sixth is not. | Rows 1 to 5 come from one host and row 6 from another. | The noun was named in the sentence just before and nothing else could be meant. |
| Coy or thesis-shaped header | What "exhausted" means · The one gap that does clear the bar | Exhaustion · Open gaps | A how-to page is titled by its task (Rotate a client key), or a troubleshooting page is headed by the question its reader arrives with. |
| Aphoristic closer | It is the kind of number that looks like evidence and is not. | The figure comes from one run with no error bars. | Almost never. A principle that other sections rely on is a rule; state it plainly, first. |
| Straw-man knockdown | "It thinks twice as long" is the obvious reading, and it is wrong. | It spends the extra time waiting in the queue. | Readers really make that reading (a review made it, a support thread shows it); say who and what it costs. |
| Fragment cadence | Six legs. One GPU, one server build, one sampler, one question set. | All six legs ran on one GPU with the same server build, sampler and question set. | Table cells, list items naming literal things, and headings. |
| Dressed metaphor | That is information loss wearing the costume of a style fix. | The change drops the units, so the values can no longer be compared. | It is the field's own term (bearer, handshake, fingerprint, sealed, leak), not a fresh image. |
| Label-first framing | **The hole:** patch accepts a stale draft as current. | A patch accepts a stale draft as a current one. | The label is the literal name of the thing defined (a field, command, route, cookie, setting), or a key-value line such as a pull request's risk line. |

Related patterns get the same check:

| Pattern | Example | Plain rewrite | Earns its place when |
| --- | --- | --- | --- |
| Foil | Proofs are checked by identity rather than the surface. | Identity checks the proofs. | A reader would otherwise do the other thing, and the sentence says what doing it costs. |
| Announced list | Three things matter here: | *(start with the first item)* | The count is itself information the reader acts on, such as a fixed set of required fields. |
| Justification tail | The key is sealed, so that no store is needed. | The key is sealed into the session. | The reason changes what a reader does; give it its own sentence. |
| Intensifier or hedge | This is genuinely the simplest fix. | This is the smallest fix. | A hedge marks real uncertainty a reader must weigh; then say what is uncertain. |
| Rhetorical question | Why does this matter? Because tokens leak. | A leaked token works for whoever holds it. | It is a header or title phrased as the question a reader arrives with. |
| Provenance narration | The sweep's readers found places where a document disagreed with the code. | *(cut)* | The history changes what a reader does, such as a regression's cause, or it names a summary's scope in a phrase. |
| Meta-description | The journey contract now says what a wrong sign-in code does. | A wrong code counts against the sent code's attempt budget. | Never in a summary. A link to a document names what the document holds. |
| Generic correctness | The record keeps each paragraph under the section that owns it. | *(cut, or name the sections that moved)* | Never. |
| Mechanism as value | Each place is declared once, and the screen and the help both read its label. | Renaming a tab fails the help build. | The mechanism is the subject, as in a design record or a review of it. |
| Itemised summary | The contract now says X, the record keeps Y, and the guide asks for Z. | Fixes inconsistencies between the docs, help and code. | An item changes what a reviewer checks or risks; give that one its sentence. |

## Consistent structures

Most of these patterns stand in for structure. Within one document, the
same job gets the same structure every time:

- A term and its meaning go in a table, or in a list where each item leads
  with the literal name.
- A section's parts are sub-headers, never bold leads on paragraphs.
- An item that needs explaining is a bullet whose sentence has the item as
  its subject.
- Steps are numbered imperative sentences.
- A contrast that prevents a mistake is one sentence naming the mistake and
  its cost.

When a document already uses one of these for a job, a change follows it.
When a document mixes them for the same job, the sweep picks one and
applies it throughout.

## Sweep before commit

A change that adds or edits prose is swept before it is committed, in the
same pass as the comment sweep. The `prose-sweep` skill sets out the
procedure, for a change and for a full run over the repo:

1. Read each changed paragraph whole, with the paragraph before and after
   it, and each changed comment or string a person or an agent reads.
2. Check it against the tables above. Write the plain rewrite of each
   instance, and keep the original only if it meets its "earns its place"
   column and says more than the rewrite.
3. Check that the same job uses the same structure throughout the document.
4. Read a substantially changed document once from the top for its job.

The sweep is a reading, not a search. Most of these patterns span sentences,
and whether a use earns its place depends on what a reader would otherwise
get wrong, which no pattern match can tell.

The pull request skill's pre-PR gate runs this sweep over the branch diff,
the pull request body included.
