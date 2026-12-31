# Adversarial review — issue 1274, round 3

**Result: I could not refute the fix.** The brief's success criterion holds in every case I ran. One decision is left for the human (a wait with no limit) and one small test defect for the builder. Everything below was run on scratch copies of the target, with 4 build jobs.

## Findings

- NEEDS-HUMAN [human] — **After a metadata fault, one silent D server now keeps the PUT from ever answering. Before this patch the PUT answered at once.** The drain at `crates/core/src/write.rs:581` has no limit, and `connect_fanout` dials without a timeout (`crates/server/src/cli/store.rs:151`).
  - Failing case, reproduced: the store never answers fragment 0 of chunk 1, and a renewal read, a renewal commit or a lease fails. The base returned the metadata error at once. The patched code had not returned after 3 s, in all three cases.
  - This is three of the four blocking T4 findings. More iteration cannot settle it. The brief rules a deadline out of scope and assumes the chunk store bounds the wait, which is not true for this client. The patch documents the hang (`write.rs:518-520`, `06-runtime-view.md:34`) but names no follow-up issue, so the rubric's "deferrals are settled" rule does not cover it yet.
  - The exposure is narrow. The S3 front door uses the streaming PUT (`crates/gateway-s3/src/dispatch.rs:388`). `wyrd put` runs on a fixed clock, so no renewal ever comes due there (`crates/server/src/cli/store.rs:196-203`) and only a failed **lease** commit reaches the drain. The same silent D server already hangs a `wyrd put` that has no metadata fault, before and after this patch.
  - The choice: accept it with a tracking issue named in the code, or widen the scope so that `connect_fanout` uses `connect_with_timeout`. The second also changes `wyrd get` and the S3 role, which share that function (`put_get.rs:275`, `s3_role.rs:180`).

- NEEDS-HUMAN [impl] — **The seeded test counts GC deletions slightly later than it says it does** (`crates/dst/tests/network.rs:2155`). `reclaimed` is read after the lost commit has been awaited (`:2150-2154`), so a deletion made after the PUT answered is counted. The reach test calls this count "reclaiming fragments of the PUT before it answers" (`:2671`, `:2688`).
  - The T4 finding is correct, but the assertion does not pass for the wrong reason today. I sampled at both points over the 64 fixed seeds: 38 seeds had reclaimed something at the return, and the same 38 at the later point. Only seed 40 differed, 39 against 40.
  - Fix: move the `let reclaimed` line above the `in_flight` block.

- Note, not worth a round on its own: **one doc sentence is wrong for chunks of more than 30 fragments** (`crates/core/src/write.rs:500-502`, `06-runtime-view.md:28`). Both say that when a fragment write fails and no metadata call has, the PUT answers the fragment's error.
  - Counterexample, reproduced with RS(20,11): fragment 1 of chunk 1 fails on its first poll, fragment 0 is still open, and then a metadata call fails. The PUT answers the metadata error, although the fragment failed first. RS(2,1) answers the fragment error, as written.
  - "When a **chunk has ended** on a failed write and no metadata call has failed" would be exact. The behaviour itself is fine, and the default RS(6,3) is not affected.

## Attempts that did not refute it

- **Red→green, core test.** Reproduced. With only `write.rs` reverted, 2 of 6 tests fail, the first with 8 writes begun and 1 answered (`crates/core/tests/buffered_metadata_fault_drains.rs:397`). With the fix, all 6 pass. The test calls the public `lease_and_write`, not a copy. The other four tests are green on the base too. They guard the change, as the brief intends for (c) to (e).
- **Red→green, seeded leg.** The gate does not check this, so I did. With `write.rs` reverted, both new tests fail (`crates/dst/tests/network.rs:2652`). With the fix, `a_put_whose_metadata_call_fails_waits_out_its_writes_beside_gc` passes over 1,500 seeds, against the 50 that CI runs. I was looking for a seed where the chosen call is never reached and the `expect` panics, and found none.
- **Hand mutants of the fix.** `C5-mutants` is still pending, so I tried six against the core test. All six were caught: never setting the stop flag, checking it per chunk instead of per fragment, ending the drain at the first failed write, draining only for a lease fault, draining only for a renewal fault, and setting the flag on a refused renewal. The seeded leg also caught the first three.
- **Earlier rounds' defects.** The stop flag is now read as each fragment write begins (`write.rs:302`), and the 31-fragment case is covered at both levels. The object published beside the PUT is now checked fragment by fragment, not only by a read that could rebuild it.
- **The doc's claim about who dials without a timeout.** I suspected it left out the S3 gateway, which also uses `connect_fanout`. It does not: the gateway's buffered `put_object` serves only the demo and in-process callers (`crates/server/src/lib.rs:309`).

## On the gate evidence

- `C4-verify` and `C4-ci` agree with what I ran. I did not re-run the full `cargo xtask ci`.
- The `T4-batch-review` red is not evidence against the brief's criterion. Its four findings are the two NEEDS-HUMAN items above.

<!-- pdca:leaf-complete -->
