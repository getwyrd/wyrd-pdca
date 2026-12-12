# Disposition backtest runs (2026-12-12)

Same 40 rounds (`tune1-ids.json`: the 10 pilot rounds plus 30 sampled across all dispositions),
Opus 5.5 at high effort, one prompt version per run. Every record carries the human's decision,
the decision date and hindsight fields (rounds after, later Plan, how the bundle ended); none of
these were shown to the model.

| Run | Prompt | Agreement* | Escalated | Cost |
|---|---|---|---|---|
| pilot | model picks the disposition (10 rounds) | 7/10 | 9/10 | $1.33 |
| tune1 | + round-history and size rules | 27/40 | 11/40 | $5.54 |
| tune2 | + current size rule (150 KB logic), Do while the brief covers it | 29/40 | 8/40 | $5.43 |
| tune3 | model lists typed findings, code routes them | 19/40 | 17/40 | $7.12 |
| tune4 | + threatens core vs follow-up, slice_too_big | 15/40 (18/40 with the red-gate rule) | 8/40 | $7.27 |

\* Agreement with past decisions is background only: those decisions were a learning curve and
went to Plan too rarely. The measure is `marking-sheet-2.md`, the human's marking of finding kinds
and of core vs follow-up.

Open from tune4: 7–13 follow-ups per accepted round is too many; `risk_acceptance` is used as a
catch-all (86 follow-ups); red gating gates were judged follow-ups (now overridden in code).

## Brief contamination (found in review, fixed after these runs)

The brief shown for a round was the next archived brief or the current one, with later
carry-forward sections stripped. In-place edits made after the round (for example the
"iteration-12 amendment" inside `results/issue_257/brief.md:246`, shown to round 9) were not
stripped, so some rounds were judged against requirements written later. The record cannot
always recover the brief in force: the driver archives a brief only on iterate-plan, and git
holds only each bundle's final state.

Each round now carries `brief_status`: `exact` (archived at the end of that round, or the final
round), `later-edits` (the brief body names a later round), or `inexact` (no later reference
seen, but unnumbered edits would not show). `later-edits` rounds are excluded by default
(`--include-later-edits` to keep them). Of the 554 human-decided rounds: 270 exact, 189 inexact,
81 later-edits.

In these runs, 6 of the 40 tuning rounds were `later-edits` and 6 `inexact`. On tune4, agreement
was 14/26 on exact briefs, 1/6 on inexact and 0/6 on later-edits: the contamination mattered, and
future scoring should lead with the exact rounds.
