# Terse comments, terse replies

A comment carries **one fact the reader cannot get from the code, in one sentence.** This holds for
every comment written or changed, in any language, config and build files included.

One fact is the rule; the sentence count follows from it and is not a target to punctuate toward.

## What earns more

Three kinds may run longer. Nothing else does.

| Kind | What it does |
|---|---|
| **Hazard** | Names the wrong edit someone already made: "do not simplify back to a substring match; it matched inside unrelated words." |
| **External fact** | A platform behaviour, upstream bug or format quirk not derivable from this codebase, what it breaks, and where to verify it. |
| **API doc** | The doc comment on a public item (`///`, a docstring, `/** */`): what it does, its parameters, its return. |

## Checking a comment

Split at every `.` `;` `:` `—` and `, and`; one sentence is not exempt. Of every piece after the
one carrying the fact, any yes and it goes:

- Restates the piece before it at greater length?
- Defends the choice against an objection the code does not invite?
- Explains a decision with no consequence either way?
- Addressed to a reviewer, "chosen over X because…", when X was never plausible?

## The edit

Cut the argument, keep the fact; do not delete. Losing the fact is worse than the padding, and a
colon in place of a full stop keeps every word it was hiding.

```rust
// Before:
// A missing version is recorded, not fatal. No check asserts on it, so aborting
// would discard the whole report.

// After:
// A missing version is recorded, not fatal — no check asserts on it.
```

A sweep of existing comments changes comment lines only; the `terse-comments` skill
(`.claude/skills/terse-comments/SKILL.md`) has the check that proves it.

## Replies

The same rule for what Claude writes to the person: say what they need to act on, once.

- The answer or the outcome first, in a sentence or two; a one-line question gets a one-line reply.
- Numbers, not adjectives.
- A status is what changed, what was checked, what is open: a few lines.
- Leave out the steps taken, what they already know, what an earlier reply said, and closing offers.
- Detail (a table, a list of cases, the reasoning) only when asked for or when a decision hangs on it.

The comment rules are from https://github.com/fixed-width/skills (Apache-2.0).
