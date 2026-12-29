# ADR-[NUMBER]: [Descriptive Title of the Decision]

> **📝 Instructions:**
>
> - **Number:** Use an incremental 4-digit sequence (0001, 0002, 0003...)
> - **File:** `adr-NNNN-kebab-case-slug.md`, in `docs/adrs/`
> - **Title:** Be clear and specific about which decision is being documented
> - **Format:** Use present-tense verbs or nouns (e.g. "Use of Redis Pub/Sub", "Choice of the NoSQL Database")
>
> **Example titles:**
>
> - "Adoption of Kubernetes for Container Orchestration"
> - "Use of Event Sourcing for Auditing"
> - "Migration from Monolith to Microservices"

**Status:** [Proposed | Accepted | Superseded by ADR-NNNN | Deprecated]
**Date:** [YYYY-MM-DD]
**Version:** 1.0

---

## Context

> **📝 Instructions:** Describe the scenario, problem or need that motivated this architectural decision. Explain:
>
> - **What is the current problem?** (existing situation, difficulties, limitations)
> - **Why does this matter?** (impact on the business, users, team)
> - **What are the requirements/constraints?** (technical, business, regulatory)
> - **What is the technical and business context?** (current system, integrations, volume)
>
> **Tip:** Be factual and objective. Provide quantitative data when possible (e.g. request volume, current response time, number of users).

### Suggested structure:

**Current Situation:**  
[Describe the current state of the system/process and its limitations]

**Problem:**  
[Explain clearly which problem needs to be solved]

**Impact:**  
[Detail how this problem affects users, the business or operations]

**Requirements:**

- [Requirement 1: e.g. Must support X requests/second]
- [Requirement 2: e.g. Maximum latency of Y milliseconds]
- [Requirement 3: e.g. Must be compatible with the existing infrastructure]

**Constraints:**

- [Constraint 1: e.g. Limited budget]
- [Constraint 2: e.g. Implementation time < 3 months]
- [Constraint 3: e.g. Must use the technology stack already adopted]

**Technical Context:**  
[Information about the current architecture, integrations, dependencies]

---

## Decision

> **📝 Instructions:** Describe clearly which decision was made. Be specific and direct.
>
> - **WHAT** will be done (technology, pattern, chosen approach)
> - **HOW** it will be implemented (high-level view)
> - **WHERE** it will be applied (scope - whole system, specific module, etc.)
> - **WHEN** it will be implemented (now, gradually, in the future)

### Suggested structure:

**Main Decision:**  
[Describe the decision made clearly and directly. E.g. "We will adopt Redis Pub/Sub as the messaging mechanism for asynchronous communication between services"]

**Technical Rationale:**  
[Explain why this is the best technical choice given the context]

**Scope of Application:**  
[Define where and how this decision will be applied]

- **Coverage:** [Whole system | Module X | New development]
- **Timeline:** [Immediate | Gradual | Next version]
- **Exceptions:** [Cases where this decision does NOT apply]

**Implementation Details (optional):**

- [Detail 1: e.g. Redis cluster configuration]
- [Detail 2: e.g. Naming convention for channels/topics]
- [Detail 3: e.g. Retry and error handling strategy]

**Owners:**  
[Team or people responsible for the implementation]
Example: Transactional Sales Squad + Infrastructure Squad

---

## Alternatives Considered

> **📝 What else was evaluated:** List other options and why they were discarded.

1. **[Alternative 1]**: [Why it was rejected]
2. **[Alternative 2]**: [Why it was rejected]
3. **[Alternative 3]**: [Why it was rejected]

### Comparison of Alternatives

> **📝 Tip:** Use a comparison table when evaluating multiple options

| Criterion                  | [Chosen Decision]     | [Alternative 1]       | [Alternative 2]       | [Alternative 3]       |
| -------------------------- | --------------------- | --------------------- | --------------------- | --------------------- |
| **Complexity**             | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     |
| **Cost**                   | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     |
| **Performance**            | [Poor/Good/Excellent] | [Poor/Good/Excellent] | [Poor/Good/Excellent] | [Poor/Good/Excellent] |
| **Maturity**               | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     |
| **Time to Market**         | [Long/Medium/Fast]    | [Long/Medium/Fast]    | [Long/Medium/Fast]    | [Long/Medium/Fast]    |
| **Scalability**            | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     |
| **Community Support**      | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     | [Low/Medium/High]     |
| **Fit with Current Stack** | [Poor/Good/Excellent] | [Poor/Good/Excellent] | [Poor/Good/Excellent] | [Poor/Good/Excellent] |

---

## Consequences

> **📝 Instructions:** List this decision's impacts. Be honest and realistic about pros and cons.
>
> - **Positive** consequences (benefits, expected improvements)
> - **Negative** consequences (trade-offs, limitations, risks)
> - **Neutral** consequences (changes that are neither good nor bad)
>
> **Important:** Every decision has trade-offs. Documenting the negative ones shows architectural maturity.

### Positive ✅

> **📝 Tip:** Be specific about the benefits. Use metrics when possible.

- **[Benefit 1]**: [Description of the positive impact]
  - _Example: 40% reduction in API response time_

- **[Benefit 2]**: [Description of the positive impact]
  - _Example: Simplification of the architecture, removing 3 intermediate components_

- **[Benefit 3]**: [Description of the positive impact]
  - _Example: Operating cost reduced by USD 500/month_

- **[Benefit 4]**: [Description of the positive impact]
  - _Example: Improves the user experience by eliminating timeouts_

- **[Benefit 5]**: [Description of the positive impact]
  - _Example: Makes onboarding new developers easier (familiar technology)_

---

### Negative ⚠️

> **📝 Tip:** Be transparent about limitations and risks. Identify mitigation plans when possible.

- **[Trade-off 1]**: [Description of the negative impact]
  - _Example: Messages can be lost in case of failure (no delivery guarantee)_
  - **Mitigation:** [How to minimize this impact, if possible]

- **[Trade-off 2]**: [Description of the negative impact]
  - _Example: There is no event history or replay_
  - **Mitigation:** [Strategy for dealing with this limitation]

- **[Trade-off 3]**: [Description of the negative impact]
  - _Example: Temporal coupling between publisher and subscriber_
  - **Mitigation:** [How to minimize or accept this risk]

- **[Trade-off 4]**: [Description of the negative impact]
  - _Example: Increases the monitoring surface (one more service to observe)_
  - **Mitigation:** [Implementation of dedicated dashboards and alerts]

- **[Trade-off 5]**: [Description of the negative impact]
  - _Example: Dependency on additional infrastructure (Redis cluster)_
  - **Mitigation:** [HA setup and backup strategies]

---

### Neutral ℹ️

> **📝 Instructions:** List changes that are simply different, without being better or worse, but that have a direct impact on how the services will be implemented

- [Change 1: e.g. Need to learn a new tool/technology]
- [Change 2: e.g. Change in the deploy process]
- [Change 3: e.g. Change in the data structure/schemas]
- [Change 4: e.g. Need for additional authentication between services]

---

## Prior Art

> **📝 Instructions:** Where does the idea come from? List the papers, specifications, articles and other projects this decision builds on, each with a link and what was taken from it, or what is different here. Leave the section out when there is no such source.

- [Title of the Source](https://example.com), by [Author]: [What was taken from it]
  - _Example: [Damped Springs](https://www.ryanjuckett.com/damped-springs/), by Ryan Juckett: the oscillator solved for its three cases_

---

## References

- [Link 1]
- [Link 2]
