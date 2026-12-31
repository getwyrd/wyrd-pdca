# Adversarial review: issue 1181

**Verdict: the core fix is not refuted.** I found one gap in a claim the new test makes, and one limit on criterion (d) that a human should accept or reject.

How this was checked: I applied `patch.diff` to its base (`6c64510`) in a scratch clone and ran everything there. `$PDCA_TARGET` itself is checked out at another commit (`6ee83b6`) with unrelated edits, and the docs hunks do not apply to it. Line numbers below are for the patched source.

## Findings

- NEEDS-HUMAN [impl] — **The new test claims criterion (d) for a case where it fails, and its case table leaves that case out.** The header of `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:22-27` says (a)–(d) also hold when the drain's settlement record is damaged between two steps, for a position that a later step reads again. The table at `:1051-1054` runs only two combinations: `LongAfter`/`Clear` and `InsideTheDrain`/`OldReclaiming`.
  - **Failing case:** I ran the three missing repairs through the patch's own helper: `an_overwrite_beside(DamagedInTheDrain(Undecodable), Segmented, [(InsideTheDrain, Clear | OldLegacy | OldStructured)])`. All three fail at `:950`, "it goes too". The `OldReclaiming` control passes.
  - **What happens:** the operator repairs the mark, so the next step takes arm (b) or (c), writes a fresh mark and never looks at the damaged `vacated:` record. The obligation finishes. GC's swap requires that record to be absent (`crates/custodian/src/gc.rs:795`), so the fragment, its mark and the damaged record were all still there 500 graces later. They went only once the record was cleared by hand as well.
  - **Severity: low.** It takes two damaged rows, it holds only that one fragment, and GC names the record. `crates/custodian/src/retirement/marks.rs:80-83` documents the behaviour as intended, so the code comment and the test header contradict each other.
  - **Fix, either way:** correct the header and add a test that pins the real outcome (kept, named, gone once the record is cleared). Or delete the record when a fresh mark is written, as a mover's pre-mark already does (`crates/custodian/src/premark.rs:572`). The second option adds an operation per mark, so `MARKS_PER_STEP` would have to shrink.

- NEEDS-HUMAN [human] — **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:
  - **An unrelated obligation held for a human** (an untrusted placement in another chunk list). Object A drained and its damaged mark was cleared. After 200 graces its fragment and `vacated:` row were still there, while its two sibling fragments were gone.
  - **Healthy traffic only.** With one new removal landing before each GC pass and draining normally afterwards, the fragment was still there after 200 graces. In the deployed step GC runs before the retirement leg (`crates/custodian/src/reconciliation.rs:167`, `:214`), so a store with at least one routed removal per interval can starve settling indefinitely.
  - **Why it needs a decision:** `06-runtime-view.md:88` accepts this wait as extra care over a record an older custodian left. That reason does not cover a record the drain wrote, which names its own obligation. A mover settles its own record at once, but a drain never does, so GC is the only way out for these records. The new sentence at `06-runtime-view.md:96` ("it goes when its grace, counted from the drain, is over") does not mention the wait.
  - **Options:** accept the limit and say so at `:96`. Or, for a record whose event is a retirement token, wait only for that token's own obligation, as GC already does for marks (`retirement_draining` in `gc.rs`). The second option narrows a rule #1311 set, so it is not the builder's call alone.

## Unwarranted claim, no action required

- `crates/custodian/src/vacated.rs:227` cites ADR-0045 decision 3 as "a malformed record is never acted on". The ADR says "never act on **or rewrite** a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:58`), and `Debt::supersede` does rewrite one. The behaviour is defensible: the pre-mark at `premark.rs:572` already deletes such a record, and leaving it in place brings back the leak or the deadlock found in round 1. Only the citation is incomplete. The old bytes are lost, because the audit event carries the decode fault and not the value.

## Attempted and could not refute

- **The red→green proof.** Reproduced. With `crates/*/src` reverted and the test kept, 6 of 6 fail, all at `:890` "the drain never finishes". With the fix, 6 of 6 pass, and so do all 31 tests in `multipart_retirement_marks`. The test drives the production writers, `reconcile_step` and the real orphan-identity cleanup. All six red failures stop at the drain assertion, so the red run shows (a) failing on the base, not (b), (c) or (d) separately.
- **The round 1 deadlock** (a `reclaiming` mark beside a damaged record). It no longer occurs: the drain leaves its own record and goes on.
- **Races with GC or an operator between a step's read and its commit.** I traced these by reading, not by running them. The drain's record is written with no precondition on the mark, but the commit requires the obligation. In each ordering I tried, either the record or a mark at least as young still protects the fragment. Seeded simulation is deferred to #660, which is settled.
- **Other repair timings.** Every repair at every timing passed for a record damaged before the drain (segmented) and an old record (flat), as did every repair during or after the grace for a record damaged inside the drain.
- **Step bounds.** An owed position costs two reads and one operation, so the read budget runs out before the operation budget can.
- **Weak assertions.** The `C5-mutants` row is still pending, so I ran two narrow sweeps, one after the other, over the new drain functions: 26 mutants, 13 caught, 9 unviable, 4 missed. The four missed are all in the budget arithmetic at `marks.rs:733-734`. They are equivalent, because neither the operation nor the byte budget can bind there. The settled-round gate will probably list them, and they need no new test.

<!-- pdca:leaf-complete -->
