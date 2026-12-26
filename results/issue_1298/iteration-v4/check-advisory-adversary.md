# Adversarial review: issue 1298, lease-sweep-keeps-revoked-entries

**Verdict:** I could not refute the fix. I found no input that makes the shipped sweep delete a
revoked or changed entry. I did find two properties the patch documents that no test pins. Both are
small test additions; the production code is right in both cases.

All runs were in a scratch copy of the target, never in the target itself.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:985-999`, tests at
  `crates/custodian/tests/gc_revoked_lease_sweep.rs:295` and `:340`: **no test covers a lost commit
  in a sweep that needs several commits.** The doc comment (`write.rs:943-944`) and the brief's Scope
  both say a changed entry "costs only itself" and every other expired lease of the call is still
  deleted and reported. Leg (d) has three leases, so one batch. Leg (e) has 501 leases and no
  conflict. The two are never combined. Failing case: I added `break;` after the lone-retry loop, so
  the sweep stops at the first batch that loses, leaves every later expired lease in place, and still
  answers `Ok`. All 5 tests in this file, the whole `wyrd-core` suite and both new DST legs (50
  seeds) stayed green. Fix: renew or revoke one lease of the first batch in the read-to-commit gap of
  the large sweep, then assert that every other lease is gone and reported.
- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:919-924` and `:971`: **"the raw bytes the sweep read,
  never a re-encoding of them" is not tested.** Every ordinary lease in the new tests is written with
  `metadata::encode`, so its raw bytes and its re-encoding are identical. The decoder accepts other
  spellings on purpose, for a mixed-version fleet (`crates/core/src/metadata/pending.rs:48`). Failing
  case: I made `:971` keep `metadata::encode(&entry)` instead of `read`. The 5 tests and the whole
  `wyrd-core` suite stayed green. An expired `{"lease_expiry_millis":100,"written_by":"a later
  build"}` was then never swept and never reported, because its commit always answers `Conflict` and
  the sweep treats that as no fault. The shipped code sweeps it correctly. Fix: add one expired lease
  in such a spelling to a leg. This is the rubric's *Serialization identity* class, and it can go in
  the same change as the finding above.

## Attempted, could not refute

- **The red→green evidence holds.** The 5 tests pass in my copy with the fix. I did not re-run the
  base leg; `gate-logs/C4-verify.log` shows all 5 red there, each on its own property and none on a
  compile error. The tests call the production `reconcile_step` and `sweep_expired_leases`, not
  copies.
- **The partial fix is caught.** I kept the skip of revoked entries and removed the precondition
  (`write.rs:924`). Leg (d) went red, and so did both DST legs, one of them on the order
  `[SweepRead, Revoked, Swept]`. This confirms the brief's falsifiability claim without
  `build-notes.md`.
- **The DST legs are not flaky on the seeds I tried.** I looked for a schedule where both sides lose
  the lease ("nobody had it", `crates/dst/tests/custodian.rs:8863`) or where
  `prop_lease_sweep_reaches_every_order` (`:8975`) misses an order. 2,000 seeds and then 40,000 more
  all passed. `gate-logs/C4-ci.log` also shows both legs run and green under the gate's 50 seeds.
- **Spurious `Conflict`.** A lock held by another transaction can answer `Conflict` for an entry that
  did not change, and the sweep then leaves it without a report. It would have to hit both the whole
  batch and the lone retry, a later sweep takes the entry, and GC's own `revoke_expired_leases`
  behaves the same way. Not a defect of this diff.
- **Revoked spelling, malformed keys and result order.** A revoked entry in a non-canonical spelling
  is still recognised and left. Misspelled keys are now tested expired, live and revoked. The doc
  comment says "in no particular order" (`write.rs:931`).
- **Not raised.** The brief defers the fragments of ordinary expired leases (#1302) and revoked
  entries GC never retires (#1301). I treated both as settled.

## Limits of the evidence

- `C5-mutants` is still pending in `check-gates.json`, so nothing there speaks to mutation strength
  yet. The two mutants above are hand-written; do not assume the C5 sweep will generate either one.

<!-- pdca:leaf-complete -->
