# Adversarial review: issue 557 / gc-expired-lease-reclaim-races-publish

**Result:** I could not refute the core claim that no batch is answered `Committed` over bytes GC deleted. Two things do stand against the patch. The gating `C4-ci` failure is caused by the patch and is not a flake. The patch also adds a new wrong answer on TiKV: a PUT that published is reported to the client as failed.

I re-ran the evidence in scratch clones of `$PDCA_TARGET`, base and patched. Real TiKV was not run; the TiKV finding rests on the repo's simulated-TiKV model plus a read of the adapter.

## Findings

- NEEDS-HUMAN [human] — **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
  - **Evidence:** it passes on the base and fails on the patched tree. I raised its sweep from 64 to 3000 seeds, and 0 of 3000 reached the outcome it requires.
  - **Why:** the test requires at least one seed where GC deletes a fragment and a late renewal then still lands. That is the #557 defect itself. A renewal pins the exact bytes of every lease the write holds (`crates/core/src/metadata/pending.rs:244`), and GC now rewrites the lease before any delete (`crates/custodian/src/gc.rs:538`, `:2084`), so the outcome is unreachable by design.
  - **Decision needed:** the brief requires both "`cargo xtask ci` is green" and "no existing test may be edited to pass". Those two cannot both hold. The brief measured its rough version only against the `wyrd-custodian` tests, so it missed this one, and it says such a case goes to a human. Sending this back to Do without permission to edit the test would waste a round.
  - **Suggested edit if permitted:** turn the reach check into the new invariant (`reclaimed_first == 0`), keep the `committed` and `late_refused` checks, and correct the comments that describe the old order (`crates/dst/tests/network.rs:1514`, `:1696`, `:2086`; `crates/core/tests/buffered_lease_renewal.rs:499-501`).

- NEEDS-HUMAN [human] — **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
  - **Mechanism:** the writer's release is a blind delete whose error is propagated (`crates/core/src/write.rs:416`, and the gateway at `crates/server/src/lib.rs:435`). On TiKV a blind batch that loses a write race is an `Err` (`crates/metadata-tikv/src/lib.rs:1418-1420`; modelled at `crates/dst/tests/support/mod.rs:328`).
  - **Concrete case:** I ran the production sequence `stream_write_data`, `commit_create`, `release` beside `Reclaim` passes on the simulated-TiKV store, with a 100 ms TTL, GC's clock 1 ms ahead, a fragment write of 97 ms and the first pass at 3 ms. The PUT answers `Err(... blind (precondition-free) batch lost a write-write lock race ...)` while the object is published and reads back whole.
  - **Frequency in the probe:** out of 345 timings per skew, this happened 0, 2, 6 and 16 times at a GC clock lead of 0, 1, 2 and 5 ms. The base never returned an error in the same runs.
  - **Weight:** the window is narrow, it needs `--gc-expired-pending`, and it is far milder than the data loss it replaces. `release` could already fail on a store fault; what is new is that GC can now cause it.
  - **Decision needed:** the natural fix is on the writer's side (retry the release, or do not fail a PUT that has already committed), and the brief puts changes to what writers commit out of scope. Either widen the scope or file a tracking issue. The new DST property cannot see this, because its writer stops at the create and never releases (`crates/dst/tests/custodian.rs:8111`).

- **`C4-ci` left part of the DST tier unrun, and `C4-diff-cov` is unmeasured for the same reason.** `cargo test -p wyrd-dst` runs without `--no-fail-fast` (`xtask/src/main.rs:1811-1814`), so the binaries after `network.rs` never ran in the gate. I ran the full suite on the patched tree at seeds 1, 7 and 23 with `--no-fail-fast`: the brink leg was the only failure each time. The `C4-diff-cov` row says "the shipped test did not pass", but its log shows the same brink leg failing, not the new test file.

- **The `T4-batch-review` pass should not be read as clearing the patch.** All three passes answered "NO FINDINGS" on a change that deterministically breaks an existing test.

## Attempted to refute, could not

- **Red to green evidence.** The new test file drives the real `reconcile_step`, not a copy. `gate-logs/C4-verify.log` shows 10 of 13 tests red on the base for the stated reason (`Committed`, 0 of 3 fragments left). The 3 that stay green are legs (f), (g) and (h), which the brief declares green before and after. The row's wording "13 test(s) ran red" overstates this.
- **The DST property is a real test.** Run against the base `gc.rs`, both new property 22 tests fail with a batch answered `Committed` over deleted fragments. They pass on the patch.
- **Data loss, end to end.** In the same probe (1380 timings per tree), the base published an object with missing bytes 17 times and the patch 0 times.
- **Order of reads.** The revocation comes before both the staged and the reference readings, and the `retire:bytes:` read and the ledger window still follow the reference set (`crates/custodian/src/gc.rs:538` onwards). I found no interleaving where a landed batch is missed.
- **Unknown or lost revocation commits.** An `Err` ends the pass before anything is judged, and a conflict drops only the changed chunk after a one-by-one retry. Neither licenses a delete.
- **Reviving a revoked lease.** An expiry of 0 is refused at every clock reading by both the renewal and the commit guards. The only blind writer of a lease, `put_pending`, is called once per freshly minted chunk id.
- **Evidence kept until the last byte.** The entry is still deleted only once no fragment is held, and the `wyrd-custodian` test binaries I ran on the patched tree showed no failure.

<!-- pdca:leaf-complete -->
