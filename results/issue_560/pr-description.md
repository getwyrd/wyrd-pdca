## Summary

**User impact:** Saving an object through the gateway's buffered upload fails with
a "conflict" error whenever writing the data takes longer than about 30 seconds,
even though the upload is still moving along. Trying again fails the same way.

This PR keeps the upload's temporary claim on its data alive while chunks keep
being written, so a slow but progressing upload now succeeds. An upload that has
really stalled still fails, and publishes nothing.

Who hits this today is limited. The S3 front door uses the streaming upload,
which already renews its claim. The `wyrd put` command uses a fixed clock, so
its claim never expires and it was not affected. The exposed caller is the
gateway's in-process buffered `put_object`, plus any future user of the core
write helpers with a real clock.

## What to look at

- The new shared step that writes the data and renews the claims:
  `lease_and_write` in `crates/core/src/write.rs`. All three buffered paths use
  it.
- **A trade-off to decide on:** a buffered upload now writes at most eight chunks
  at a time, instead of all at once. Without a limit, a slow link can finish
  every chunk together at the very end, too late to renew anything. The cost is
  extra waiting on high-latency storage. In a test with 158 chunks and a 20 ms
  delay per write, one upload went from about 77 ms to about 492 ms. That is not
  a production benchmark.
- To try it: `cargo test -p wyrd-core --test buffered_lease_renewal`. It uses a
  simulated slow disk and a simulated clock, so it needs no services.

## Root cause

The buffered paths leased every chunk once, at `now + TTL`, wrote all fragments,
and only then committed. The commit checks those leases at its own instant, so
any data phase longer than the TTL committed over lapsed leases.

## Fix

- One rule, `InFlightLeases`, now serves the buffered and streaming paths. Each
  chunk is leased as it is dispatched. When a chunk completes and half a TTL has
  passed since the last stamp, every held lease is renewed. A lapsed or swept
  lease is never revived.
- Buffered paths also read the clock again after a renewal lands. If it landed at
  or after the earliest expiry, the write stops with `Conflict`. The garbage
  collector (GC) may already be deleting that chunk's fragments, and the
  renewal's preconditions would not notice.
- On a refused or late renewal, no further chunk is started. Writes already in
  flight are waited for before the answer.
- `BUFFERED_WRITE_WINDOW = 8` bounds the chunks in flight.
- The public signatures of `write_new_object` and `write_new_object_placed` are
  unchanged. `lease_and_write` and `BUFFERED_WRITE_WINDOW` are new and public.
- The gateway's lost-commit answer moved into `lost_write`, so the early stop and
  a lost commit answer the same way.
- Architecture sections 5 and 6 are updated, and two CLI comments are corrected.

### Known limits, not fixed here

- **The streaming PUT does not yet re-check the clock after a renewal.** Its
  behavior is unchanged by this PR.
- **GC can keep a very late fragment with no record of it.** This needs a chunk
  whose own writes outlast its lease, after GC has reclaimed the chunk's other
  fragments and retired the lease. It applies when expired leases are reclaimed,
  which is not the default. The fix belongs in the GC sweep. The threat model
  (§14.5–14.7) does not mention this exception yet.
- **A metadata error during the data phase returns at once.** Fragment writes
  already in flight are dropped and may still land. The doc comment on
  `lease_and_write` says nothing is left running, which does not cover this case.
- **A chunk that takes half a TTL or more on its own is not protected.** Progress
  is counted per completed chunk, as on the streaming path.
- **The steady-progress simulation test relies on an unasserted ordering.** It
  expects success because every simulated storage server receives chunks in the
  same order. With independent orders, `Conflict` would be a correct answer and
  the test would fail.

## Verification

- **Claim:** a buffered create that keeps progressing for two TTLs or more
  commits, reads back byte-identical and releases its pending entries.
  - **Checked:** `crates/core/src/write.rs:469` (`lease_and_write`), used at
    `:550` and `:622`; `crates/server/src/lib.rs:316`.
  - **Test:** `crates/core/tests/buffered_lease_renewal.rs:242` and `:260` fail
    with `Conflict` without the fix and pass with it.
    `crates/server/src/lib.rs:1632` covers the gateway on the real clock, with a
    shortened TTL.
- **Claim:** a stalled write stops early, fails closed and publishes nothing.
  - **Checked:** `crates/core/src/write.rs:501`.
  - **Test:** `crates/core/tests/buffered_lease_renewal.rs:322`,
    `crates/server/src/lib.rs:1669`. The existing tests in
    `buffered_lease_lapse.rs` pass unmodified.
- **Claim:** a renewal that lands too late is never used to publish.
  - **Checked:** `crates/core/src/write.rs:742`.
  - **Test:** `crates/core/tests/buffered_lease_renewal.rs:554` and `:560`,
    `crates/server/src/lib.rs:1762`, and `crates/dst/tests/network.rs:2089` and
    `:2100` (seeded simulation with GC running alongside).
- **Claim:** the commit still checks the leases at its own instant.
  - **Test:** four boundary tests in `buffered_lease_renewal.rs`, for both
    helpers. These guard the new code; they are not evidence of the original bug.

All 11 tests in the new core file fail without the fix, but some only because
their scripted clock assumes the new sequence of clock reads. The two slow-create
tests above are the direct reproduction.

A full `cargo xtask ci` run passed during development. A later run hit a 30
minute time limit while `request_capacity_planes` was running; that test binary
passes when run alone. Please check CI on this PR before relying on the full
suite. No mutation testing was run on the final patch.

Fixes #560
