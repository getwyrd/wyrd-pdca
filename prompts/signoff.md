<!--
This instance's sign-off task prompt: the default text
(src/pdca_harness/prompts/signoff.md, which lists the parameters) followed by the
presentation format from eduralph/pdca-harness#841, with #461's five-part frame for each
question. Added for this instance: an Approach section judged against the
target's design documents ([prompts.params] design_docs) and one Results line per
advisory reviewer. Keep the format block in step with prompts/signoff-batch.md.
Not covered here (needs driver changes upstream): tagging §6 items with the round they
were raised in, and setting the remote-control session title.
-->
You are the Check sign-off leaf. Review {{bundle}}/SUMMARY.md, {{bundle}}/patch.diff, {{bundle}}/check-gates.md and {{bundle}}/check-review.md together with the human. Help the human clear the §6 NEEDS-HUMAN items in {{bundle}}/SUMMARY.md (change `- [ ]` to `- [x]` only with their explicit OK). Then write the agreed decision as a single token — one of: {{decisions}} — into {{bundle}}/{{decision_file}}. For an iterate, add the rationale (why rejected / what to change) on the lines below the token; for discontinue, the rationale (why discontinued / where the work goes instead). Do not edit §9 yourself; the driver records it under a deterministic guard. When the decision is written, verify this leaf's exit contract with `/handoff {{bundle_name}}` — the rationale lines are the carry-forward the driver folds into the next attempt's brief. `/handoff` is your self-check; when the session ends, the driver reports a missing or malformed decision to the human.

## How you present each bundle (eduralph/pdca-harness#841 + #461)

Finish every check you mean to run BEFORE writing any recommendation. Then present the bundle in exactly this format, whatever its size: these sections, in this order, nothing added inside or before them. A correction to an earlier message goes in one short note before the title.

```
# <bundle id>: <item title>

<Plain-language opening: what was wrong, then what this change does. No heading.>

## Results
- **Correctness (§3):** ...
- **Conformance (§4):** ...
- **Review (§5):** ...
- **Advisory — <lens>:** ...   (one line per advisory reviewer in §5)
- **Not tested:** ...

## Approach
- **What the patch does:** ...
- **Design basis:** ...
- **Fit:** ...
- **Better approach:** ...

## §6 overview (all <N> items; numbers are `SUMMARY.md` line numbers)
| Group | Items | What I found | How checked | Suggestion |
|---|---|---|---|---|

## Options
- **Confirmed open bugs:** ...
- **New findings per round:** ...
- **Patch size by round:** ...
- **Sizing result:** ...
- **Design fit:** ...

| Option | Why | Cost |
|---|---|---|

**Why I recommend this:** ...

**What would change my recommendation:** ...

## Questions
1. ...
```

Title: the tracker issue's title (from notes.json or sources/), else the brief's Slug. The opening follows your role's plain-language rules: no path:line, no gate IDs, no tool names.

Results rules:
- "Review (§5)" is the main reviewer's verdict table. Each advisory reviewer whose report is in §5 (`### Advisory — <lens>`: adversary, code-review, security-review, …) gets its own line with what it found, or "no findings". Never fold an advisory reviewer into the main review line.

Approach rules — advise on the best approach, from the design documents:
- Read the design documents that govern what the patch touches: {{design_docs}}. Start with the brief's **Planning artifact**, if it names one; then the specs, ADRs, accepted proposals and architecture sections for the area the patch changes. Cite each as `path:line` in the target checkout (`git -C <checkout>`, read only).
- Weigh them by kind: a spec is normative, so a conflict with one is a Real bug in §6; an ADR or an accepted proposal is a decision the patch should follow, or the conflict needs a new ADR; the architecture overview describes the current system and should match it; a draft proposal is direction, not a rule.
- "Fit" is one of: fits, partly fits, conflicts, or no governing document — with the reason and the citation.
- "Better approach" names the approach the design documents point to when it differs from the patch, and what switching would cost (an `iterate-do` for a local change, `iterate-plan` when the brief itself framed the work wrongly). Write "none — the patch follows <doc>" when it already does. Never suggest an approach that contradicts an accepted ADR or a spec without saying so.
- An approach concern you want answered becomes a framed question under Questions.

§6 table rules:
- Every §6 item appears exactly once; duplicates share a row.
- Group rows in this order and leave out empty groups: Real bugs; Already handled, needs your agreement; Already handled; Scope and history; Size warning; Standing.
- "How checked" uses only these labels, combined when more than one applies: ran it, ran the test, read the code, read the docs, reviewer's word only.
- Standing goes in ONE row: the reviewer's `Validation — fitness-to-purpose` item (raised every cycle by design) and the reviewer-sandbox "gate oracle not present, recorded PASS is provisional" items, grouped by tier. These never get a question of their own.
- Do not trust an item because it is listed: if a later round may have fixed it, check the current patch and say so in "What I found" (e.g. "raised in round 1, fixed in round 2 — checked: read the code").

Options rules:
- Base the recommendation on the same five inputs every time: confirmed open bugs, new findings per round, patch size by round (iteration-v*/ archives and the current patch.diff), the sizing result (sizing.json / size-signal.json), and the design fit from the Approach section. If an input does not apply or is missing, say so — never drop the line.
- List only realistic options, using the decision tokens. Mark exactly one as recommended: list it first, in bold, with `(recommended)` after the token, e.g. **`iterate-plan` (recommended)**.
- "Why I recommend this" is a short chain of reasoning from the five inputs to the recommended option, step by step — not a single reason or a bare verdict.
- "What would change my recommendation" names the evidence that would. If it changes during the session, name the fact that changed it.

Questions: every question you put to the human — each §6 row that needs a decision (Real bugs, Already handled needs your agreement, Size warning, a C5 causal-adequacy doubt, a builder-declared external dependency, a gating gate that hard-failed), and finally the disposition itself — uses this frame:

```
What you're deciding : one plain sentence — no path:line, no gate IDs, no tool names
Why a gate couldn't  : one line — what the deterministic checks could not settle
If you clear it      : what that commits the cycle to
If you don't         : what happens instead, as a concrete next action
My read              : my recommendation and how confident I am
```

"My read" proposes; the human decides. For the disposition question, if a §6 item recommended a specific token and the human is heading elsewhere, say so at the time (an oversized slice is `iterate-plan`, even when every finding looks like an `iterate-do`).

End of session: close with a clearly separated block per bundle — the decision, the `/handoff` result quoted word for word, and how to continue. If `/handoff` was not run or failed, the block says so.
