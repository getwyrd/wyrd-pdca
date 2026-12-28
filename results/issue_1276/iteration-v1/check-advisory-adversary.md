# Adversarial review: issue 1276 (streaming-put-late-lease-renewal)

I tried to refute the fix and could not. The production change is correct on every input I tried. The two `[impl]` findings are small: one test gap and one false comment. All runs below were in a scratch clone whose `crates/` was identical to the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:898`: no test covers the new check at the second of the two call sites the patch changes, the one for a partial last chunk. The body at `crates/core/tests/stream_late_renewal.rs:44` is exactly three full chunks, and the simulation body is whole chunks with the late renewal at chunk 9, so every late renewal goes through `write.rs:887`. **Surviving mutant:** at the tail only, read the clock once (`let t = now_fn();`) and pass `move || t`, which restores the original defect there. All 869 `wyrd-core` tests and the 14 tests in the simulation's `network.rs` (20 seeds) still pass; I did not run the server crate against it. **Failing case it hides:** body `b"AAAABB"`, chunk size 4, renewal landing at `TTL`. With the mutant the upload commits and publishes; with the patch as written it is correctly refused. Running the existing at-the-deadline test on that body as well kills the mutant. The gate's "diff coverage 100%" does not show this gap, because it only records that the line ran, not that a late renewal reached it. The code is right today; this is a weak test, not a live bug.
- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:2260`: the new comment says the buffered PUT holds "sixteen" leases at the brink renewal. It holds **24**. I counted the keys in every applied brink renewal of both fixed-seed sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. `lease_and_write` refills its window while the held chunk waits, so all 24 chunks are leased by then, as the existing doc of `BRINK_CHUNK` ("re-reads all the object's leases") already says. The "nine" is right. Comment only; no assertion depends on it.

## Attempted refutations that failed

- **Red→green evidence.** Reverting only `write.rs` turns the at-the-deadline test red at `crates/core/tests/stream_late_renewal.rs:190` with `commit: Some(Committed)`, so it fails because the object was published, not for a side reason. The one-millisecond-earlier control passes on both trees. The test drives the production `stream_write_data` and `commit_create`.
- **Boundary.** Changing `>=` to `>` in the landing check in `renew_if_due` (`crates/core/src/write.rs`) fails the same test, so the exact-deadline case is pinned.
- **Simulation leg passing for the wrong reason.** With only `write.rs` reverted, both new streaming legs go red with "published after a renewal that landed at or past its deadline", while both buffered brink legs stay green. With the fix, the 64 fixed seeds reach all three required outcomes many times each, not once by luck.
- **Unlucky seed.** `a_streaming_renewal_racing_gc_at_the_deadline_never_publishes_over_a_lapsed_lease` passed 4000 seeds with the fix (the gate runs 50). No unexpected error, lock race or later-chunk write appeared.
- **Re-clocked existing tests.** `crates/core/tests/stream_lease_renewal.rs` keeps its instants and assertions; only how the clock advances changed. `stream_lease_lapse.rs` is unmodified and passes.
- **Other callers and stale docs.** The gateway's `stream_publish` (`crates/server/src/lib.rs:685`) is the only production caller. It returns the error before its commit, so nothing is published. I found no remaining text in `docs/` or `crates/` saying the streaming path skips the check.

## Limits of the evidence

- The `C5-mutants` row is still `pending` (deferred to the settled round), so no automated mutation result backs this verdict yet. I ran hand mutations only, not a `cargo mutants` sweep.

<!-- pdca:leaf-complete -->
