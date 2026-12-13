# Finding triage — types, priorities, and who handles what

Decided 2026-12-12 (Eduard Ralph, in session). This is the reference for sorting every open
finding a Check round produces. The triage step (`src/pdca_harness/finding_triage.py`) gives this
document to the model **as its rubric**, word for word: change the definitions here and the
classifier follows. The routing table at the end is implemented in code, not by the model.

Prototype in this instance (getwyrd/wyrd-pdca), upstream need: eduralph/pdca-harness#1151.
`[finding_triage].route` in pdca.toml picks how far it reaches:

- **shadow** (default): the triage is shown in SUMMARY §5 and changes nothing — the
  auto-iterate decision and §6 are exactly as before.
- **live**: `pdca flow`'s auto-iterate follows the routing below instead of today's rule.
  It reads the triage Check stored; if that is missing, failed or stale, today's rule
  decides that round. The size backstop and `max_auto_iters` still stop the loop, and the
  engine still never accepts.

## Types

Every finding gets exactly one type.

| Type | What makes a finding this type | Test to apply |
|---|---|---|
| **IMPL** | The code or its tests do not do what the brief already decides. Red gating gates and test gaps belong here. | Could a builder fix it without choosing anything the brief leaves open? |
| **DESIGN** | The brief's decisions are wrong, missing or ambiguous: the fix needs a choice the brief should state — an interface, a behaviour, an invariant, a trade-off. | Would two competent builders fix it differently, and both defensibly? |
| **HUMAN** | It needs authority, not analysis: accepting a risk, changing scope or priority, splitting or stopping the work, security posture, cost, a commitment outside this repo. | Does the answer depend on what the human wants rather than on what is correct? |

A finding that is outside the brief's scope, already tracked elsewhere, or a duplicate of a
finding already rejected is **IMPL P3** (a follow-up at most), not a reason to stop.

## Priorities

| | IMPL | DESIGN |
|---|---|---|
| **P0** | The core is broken: the success criterion fails, data loss or corruption, a security hole, a red gating gate. | The approach cannot meet the success criterion, or is unsafe as designed. |
| **P1** | The core works in the main case, but a realistic case is wrong or unproven, or an invariant breaks under plausible conditions. | The decision fixes something hard to reverse: a public interface, a data or wire format, compatibility, other bundles. |
| **P2** | An edge case, hardening or non-core behaviour is wrong; the effect stays local. | A local, reversible choice inside this slice: internal structure, error-handling style, which of two equivalent approaches. |
| **P3** | Polish: cleanup, docs, naming, extra tests beyond the criterion. | Cosmetic: naming, layout, wording. |

HUMAN findings carry a priority too (how much it matters), but every HUMAN finding goes to
the human whatever its priority.

## Who handles what

| | P0 | P1 | P2 | P3 |
|---|---|---|---|---|
| **IMPL** | engine rebuilds | engine rebuilds | engine rebuilds | follow-up issue |
| **DESIGN** | human | human | AI decides | AI decides |
| **HUMAN** | human | human | human | human |

- **AI decides (DESIGN P2/P3):** the triage states the decision and its reason. It is written
  into the brief as a marked "AI-decided" note, the engine rebuilds, and §6 lists every AI
  decision so the human can overrule one at sign-off.
- **Follow-up issue (IMPL P3):** the triage proposes a title; the item does not hold the round.

## Routing a round (deterministic code)

In this order:

1. Any **DESIGN P0/P1** → stop for the human (rebuilding against a brief with an open
   P0/P1 design issue wastes a round).
2. Any **IMPL P0–P2**, any **DESIGN P2/P3** (its AI decision goes into the brief), or a red
   gating gate → the engine rebuilds. HUMAN findings beside it are held for the handover, as
   today (#409).
3. Any **HUMAN** finding → stop for the human.
4. Otherwise → ready for the human's accept, with the IMPL P3 follow-ups listed and every
   earlier AI decision in §6 for overrule. The engine never accepts on its own (C6).

A DESIGN P2/P3 choice the patch already makes, defensibly, is not an open finding: only a
choice the patch has not made (or made indefensibly) is listed, so it always means a rebuild.

`[driver].max_auto_iters` stays as a backstop on rebuilds, not as their trigger.

Whenever the live route hands over instead of rebuilding (a stop, a rebuild the spent cap
turned into a stop, the size backstop, an unreadable ledger), every DESIGN P0/P1 and HUMAN
finding the triage raised is added to §6 as an open row, `<summary> at <path:line>
(finding triage: <type> <priority>)`, unless the row is already there. The shared accept
guard does the same before it reads §6, so an accept recorded in the bundle and `pdca
signoff --accept` are held too. C6 then refuses an accept until the human has ticked each
one, so a finding only the triage raised cannot be accepted past unseen (#349).
