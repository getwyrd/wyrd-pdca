## Summary
**User impact:** A streaming upload that stalls on a slow metadata store could be
reported as successful even though the temporary protection on its
already-written data had run out partway through. Buffered uploads already refuse
this case. No data loss is known: since #557, garbage collection revokes expired
protection before deleting anything. Until now, streaming uploads relied on that
safeguard alone.

This PR makes streaming uploads apply the same rule as buffered ones. An upload
that renews its protection too late now fails, publishes nothing and has to be
retried.

## What to look at
The change is small: after renewing, a streaming upload now checks the time again
instead of reusing the time from before the renewal. Most of the diff is tests and
documentation.

- The fix is in `crates/core/src/write.rs`, function `lease_write_chunk`. The
  public signature of `stream_write_data` is unchanged.
- To try it: `cargo test -p wyrd-core --test stream_late_renewal`. The test
  slows down one renewal so that it lands exactly when the protection expires, or
  one millisecond earlier.
- The simulation test runs under `cargo xtask dst`, not under a plain
  `cargo test`.
- Not changed: the message text of `WriteError::LeaseLapsed` still says the lease
  "could not be renewed". In the new case the renewal was applied, but too late.
  Rewording it is left for a follow-up.

## Root cause
`InFlightLeases::renew_if_due` reads the clock a second time, after the renewal
has landed, to detect a late one. The streaming path passed it `|| now_millis`,
the reading taken before the renewal, so that check could never fire.

## Fix
- `lease_write_chunk` now takes the write's clock (`now_fn`) instead of a single
  reading. It reads it as the chunk arrives and hands the same clock to
  `renew_if_due` for the second reading, as the buffered path does.
- Both call sites in `stream_write_data` pass the clock: whole chunks and the
  partial last chunk.
- Doc comments and `06-runtime-view.md` §6.1 no longer say the streaming path
  skips the check.
- In `stream_lease_renewal.rs`, two test clocks advanced on every read, so the
  extra read would have shifted them. They now advance when the body yields a
  piece. Instants and assertions are unchanged.

## Verification
- **Claim:** a renewal landing at the earliest lease's expiry fails the streaming
  upload with `WriteError::LeaseLapsed`, writes no further chunk and publishes
  nothing. One landing a millisecond earlier lets the upload commit and read back
  byte-identical.
- **Checked:** `crates/core/src/write.rs:804-805` – the second reading now comes
  from the caller's clock. `write.rs:887` and `write.rs:898` – both call sites
  pass it.
- **Test:** `crates/core/tests/stream_late_renewal.rs` – both expiry-time cases
  (whole chunks, and a partial last chunk) fail without the fix because the
  object is published, and pass with it. The two one-millisecond-earlier controls
  pass both ways.
- **Race with GC:** `crates/dst/tests/network.rs:2294` and `:2303` – a simulated
  streaming upload renewing while GC runs. The fixed-seed sweep fails unless it
  sees an in-time renewal that commits, a late renewal that was applied, and a
  renewal refused because GC got there first. Both tests fail without the fix.
  They send whole chunks only, so the partial last chunk is covered by the core
  test.
- **Gate:** `cargo xtask ci` passes.

Fixes #1276
