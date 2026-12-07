# Specifications

`docs/specs/` describes the end state of this service: one specification per component,
plus `architecture.md` for the stack. `docs/specs/README.md` indexes them.

Write specifications in the present tense, describing the application as it is. They are
not a logbook: no chronology, no "used to be X, now Y", no decision history, no migration
steps, no dated filenames. A reader must learn what the service does, never how it got
there.

- Behaviour, contracts and thresholds belong in the component specifications. Where one
  states a value, header name or status code, that value is normative.
- Framework and library choices belong in `architecture.md`, each with what it is used
  for and a **Consequence** line wherever the choice constrains code elsewhere.
- Do not name crates in the component specifications. They describe what the service
  does, not what it is built from.
- Do not record why something is *not* used. The one exception is a deliberate departure
  from common practice, worth stating so it is not silently reverted.
- Be brief. State a thing once, plainly, and move on. No restating a point in different
  words, no justifying the obvious.
- Keep them current. A change in behaviour updates its specification in the same commit
  as the code, and a new component gets a specification and an index entry.
- When a specification and the code disagree, say so rather than quietly following one of
  them.

Continue implementing tasks, but do not commit in between. Never commit anything yourself!

# Code

Don't document/leak discussions and how we got somewhere. Focus on the goal of the code and useful tips for the user of that part of the code.

# Build

Don't be too eager on reimplementing things from crates. Look in recent versions or online whether there isn't a different solution for it provided by the crate we are currently using.

Use serde where possible for deserialization or serialization, unless there is a clear win to hand-roll it yourself.

# Static analysis

Once everything is working, run cargo clippy and fix the remarks. Only suppress warning after I have given consent to do so.
