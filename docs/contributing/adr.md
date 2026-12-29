# ADRs — Architecture Decision Records

Aratu's architectural decisions are recorded in `docs/adrs/`, in English, following
`docs/adrs/adr-template.md`.

## When to write an ADR

Write one when the decision **outlives the task** and a future developer would ask "why this way?":

- Choice between libraries or approaches with a real trade-off
- Performance technique that makes the code less obvious
- Structural convention of the project (what lives where)
- Performance hypothesis that was measured and discarded
- Reversal of an earlier decision

Do not write one for a task carried out with no fork in the road. An ADR records a **decision**, not
a changelog.

## Format

- File: `docs/adrs/adr-NNNN-kebab-case-slug.md`, 4-digit incremental numbering.
- Sections: Context, Decision, Alternatives Considered, Consequences, Prior Art, References.
- Copy the structure of the template, but **remove the instruction blocks** (`> 📝 ...`) and the
  bracketed examples.

## How to write

**Be concrete.** An ADR is worth the specifics it preserves:

- Measured numbers, not adjectives: "moving a quad uploads 1,024 bytes", not "uploads little"
- Device, build and command for each number
- Exact versions when the behavior depends on them

**Record what was rejected and why.** It is the most consulted part: it keeps anyone from walking
the discarded path again. An optimization that did not pay off is a decision too.

**Negative consequences are mandatory.** Every decision has a cost. Include the mitigation when
there is one, and when there is none, say so too.

**Say where the idea came from.** `Prior Art` names what a decision builds on: a paper, a
specification, an article, another project. Each entry has a link, and a few words on what was taken
from it, what is different here, or that it is one of the alternatives.

- Open the link before citing it, and say no more than the page does.
- Cite the source itself, and not somebody who writes about it.
- A decision that came out of a measurement, or that has no source outside of the project, has no
  such section. A made-up source is worse than none.

**Status.** An ADR starts as `Accepted` (or `Proposed`, if still under discussion). When a decision
is superseded, mark the old one as `Superseded by ADR-NNNN` instead of deleting it.

## Cross-references

Related ADRs cite each other in the References section, which also has the code, the benchmarks and
the documentation of what is called. The conventions in `docs/contributing/` cite the number of the
ADR they came from.
