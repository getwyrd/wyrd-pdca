# Adversarial review: issue 1298

Verdict: the central fix was **not refuted**. One edge-case regression was found and reproduced.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:978-979` and `:991-1000`: **the sweep now silently deletes an expired entry whose key names no chunk, which the base kept when nothing else was swept.** The base committed only `if !reclaimed.is_empty()` (base `write.rs:941`). The patch drops that guard, pushes every expired key into the batch, and uses `parse_pending_key` only to build the answer. I ran both versions over an in-memory store at `now = 1000`:
  - Store holds only `pending:not-a-chunk` with expiry 100. Base: `Ok([])`, entry kept. Patch: `Ok([])`, **entry deleted and reported nowhere**. This contradicts the new doc at `write.rs:930-931` ("returns the chunk ids of those it deleted") and is the rubric's "never silent success, silent skip" class.
  - Store holds `pending:7` revoked (expiry 0) and `pending:07` with expiry 100. Patch: `Ok([7])` while the revoked `pending:7` is still there, so the sweep reports as reclaimed a chunk it left to GC. Criterion (a) says it must not. The base also misread this key (it answered `[7, 7]`), but it did delete both entries.
  - GC already refuses such keys: `crates/custodian/src/gc.rs:2095-2100` requires `metadata::pending_key(chunk) == key`, names the entry to an operator and leaves it in place. The sweep can delete that entry first. The same check in the sweep, with the key reported in `skipped`, would close both cases. No test covers either one.
  - Severity is low: nothing in production calls the sweep, and a writer never spells such a key. If the base had another lease to sweep in the same call, it also deleted the unparseable key silently.

- Style nit, not worth a rebuild alone: two edited comments were not re-wrapped. `crates/custodian/src/gc.rs:52` is now 166 characters and `:2056` is 109, in blocks wrapped at about 100. rustfmt does not catch this.

## Attempted to refute, could not

- **Red→green proof.** Re-run: 4 of 4 pass with the patch and 4 of 4 fail with only `write.rs` reverted. The failures are on the defect itself: `crates/custodian/tests/gc_revoked_lease_sweep.rs:377` and `:414` (revoked or renewed chunks reported as swept) and `:438` (one commit of 501 operations). The test drives the production `reconcile_step` and `sweep_expired_leases`, not a copy.
- **Fix that only skips revoked entries.** With the precondition removed from `write.rs:923-925`, criterion (d) fails, and so do both seeded legs (`crates/dst/tests/custodian.rs:9003`, `:9013`), as the brief requires. C4-verify does not show this, because it never runs the seeded legs.
- **Fix that only adds the precondition.** With `!entry.is_revoked()` removed from `write.rs:978`, both seeded legs fail.
- **Fix without the one-by-one retry.** With `write.rs:998-1002` removed, both seeded legs fail, so one contested entry costing the rest of its batch would be caught.
- **Seeded legs passing vacuously.** Both pass on the patch at 50 seeds, the count the gate uses. `:9013` asserts that all three orders are reached, including a revocation between the sweep's read and its commit.
- **Commit bound.** `SWEEP_BATCH` is 250 entries at two operations each, which equals `MAX_BATCH_OPS`. The retry sends one entry per commit.
- **One definition of "revoked".** GC writes and tests it through `metadata::REVOKED_EXPIRY_MILLIS` and `is_revoked` (`gc.rs:2044`, `:2101`), and the stored bytes are unchanged.

## Limits of this review

- C5-mutants is still `pending` in `check-gates.json`. The three hand-made mutations above are not a substitute for that sweep.
- No networked backend was run. The conflict behaviour was exercised only on in-memory stores and the simulated-TiKV model.
- **Accidental write to the target:** one of my test runs built inside `$PDCA_TARGET` after a failed `cd`, and left a gitignored `target/` build directory there. No source file changed (`git status` lists only the patch's own five files). I left the directory for the harness to dispose of.

<!-- pdca:leaf-complete -->
