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
