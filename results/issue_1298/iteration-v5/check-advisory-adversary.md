# Adversarial review: issue 1298

I could not break the fix. One finding: a documented error path has no test. The shipped code on that path is correct.

## Finding

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:973`, test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:582`: **no test covers a store fault on the one-at-a-time retry.** The doc comment says "A store error ends the call" (`write.rs:934`). The fault test fails commit 2 of a sweep with no conflict (`gc_revoked_lease_sweep.rs:586`), so it only reaches the whole-batch commit at `write.rs:967`. Failing case: I replaced the `?` at `:973` so that an `Err` counts as "not deleted". All 6 tests in this file, the `wyrd-core` and `wyrd-custodian` suites, and both new DST legs (50 seeds) stayed green. With three expired leases, one released in the read-to-commit gap and commit 3 failing, that version answers `Ok([3])` and leaves `pending:2` in place with no error. That is the silent success the rubric's *Absent or unsupported entries* class forbids. The shipped code answers `Err` in the same run, after 3 commits. Fix: add that case to the fault test. `Tap` already supports it: set `fault_on: Some(3)` over `Tap::with_gap`. This is a small test gap, not a behaviour defect.

## Attempted and could not refute

- **Red→green evidence.** I reproduced it in a scratch clone: 6 of 6 tests fail with the three production files reverted, and 6 of 6 pass with the patch. The tests drive the production `reconcile_step` and `sweep_expired_leases`, not a copy. Three of the six reds come from the shared operation-count check (`gc_revoked_lease_sweep.rs:156`). That is the claim of the plain large-sweep test, but not of the changed-entry test or the store-fault test, so I checked those two separately with the mutants below.
- **Partial fixes.** Skipping revoked entries without the condition on the bytes read fails (d) and the changed-entry test. Keeping the condition but not skipping revoked entries fails (a) and the misspelled-key test. Both partial fixes also turn both seeded legs red.
- **Round 4 findings.** Both are closed. Stopping after the first conflicted batch now fails `e_a_changed_entry_costs_a_large_sweep_only_itself`. Re-encoding the bytes read now fails that test and (c).
- **Other mutants.** These all go red: `<` for `<=` at the expiry boundary, no key-spelling check, stopping at the first lone conflict, dropping `reclaimed` from the error, and swallowing a whole-batch error. One more survives this file, and I do not count it as a defect: a sweep that sends every lease in its own commit. It is slower but still correct, and the brief sets only an upper bound on a commit.
- **Seeded legs.** Both pass on 400 seeds, so the leg that asserts every commit order is reached did not flake.
- **Revoked value against real leases.** I looked for a production writer that could stamp an ordinary lease with expiry 0, which the sweep would now never delete. I found none: the CLI's clock reads 0, but it adds a 60,000 ms lease time.
- **Other sweeps of `pending:`.** In production code, only this sweep, GC's own retirement (`crates/custodian/src/gc.rs:639`) and a writer's release (`crates/core/src/metadata/pending.rs:202`) delete these entries. The brief allows the last two.
- **Batch bound.** Each lease costs one precondition and one delete, so 250 leases make exactly `MAX_BATCH_OPS`. This is the same bound GC uses for its conditional commits (`crates/custodian/src/gc.rs:214`).

## Not checked

- I did not run the sweep against a real TiKV or FoundationDB. The seeded legs use the simulated TiKV model.
- `C5-mutants` is still pending in `check-gates.json`. My mutants were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->
