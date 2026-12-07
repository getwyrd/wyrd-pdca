## Summary
**User impact:** a finished multipart upload is never cleared out. Each one keeps
one of a limited number of upload slots for good, so finished uploads alone would
eventually cause new uploads to be refused. The S3 completion request is not
wired up yet (#670), so S3 clients cannot reach this today.

Simply adding expiry would not have been enough: the finish time was taken before
the slow work of completing, so a client repeating its "complete" request could
be told the upload does not exist.

This PR removes finished uploads two minutes after they are published, once no
cleanup is still owed for them, and starts those two minutes at publication
rather than when the completion request began.

## What to look at
- **The retry window is two minutes.** Within it, repeating the same completion
  request returns the original result. After it, and after cleanup, the upload is
  gone.
- **Slow metadata commits shorten the window.** The time the publishing commit
  takes to land comes off the two minutes. With default timeouts at least 70
  seconds remain on TiKV. A backend timeout set to two minutes or more can leave
  no retry window.
- **This caps sustained throughput.** With default settings, and cleanup that
  finishes within the window, each finished upload holds a slot for about 150
  seconds. With 46 slots that is about 18 completions a minute at most.
- **Operators will see a new non-zero exit.** A finished upload stamped by a
  different clock is never expired automatically. `wyrd custodian
  --reap-abandoned-uploads` now reports it as held and exits non-zero until it is
  expired with `wyrd mpu expire`. This includes the run after expiring one upload
  while another such upload remains.
- **To try it:** run `cargo test -p wyrd-server --test multipart_reaper_tombstone`.

## Root cause
The deployed reaper policy passed `Tombstone::Retain` to session retirement, so
no `Completed` session was ever deleted, and that input was one value for the
whole pass with no look at a session's stamp or clock. Separately, the caller of
`complete_upload` supplied `completed_at_millis` before the fence and segment
writes, so the stamp did not mark when publication happened.

## Fix
- **Per-session judgment.** A new `Tombstone::Window(millis)` variant judges each
  `Completed` session on the reaper context's clock and `clock_source`: inside
  the window, elapsed, foreign clock, or stamped ahead by more than `δ_clock`.
  `ReaperPolicy::default()` uses it with `W_TOMBSTONE_MILLIS` (2 minutes).
  `Retain` and `Elapsed` keep their meaning.
- **Teardown order.** Owned staging entries and retirement obligations are still
  drained before the record is deleted. They are also drained for held sessions.
- **Stamp at the flip.** `complete_upload` takes the session's clock instead of
  `PublishRequest::completed_at_millis`. A crate-private `publish_stamped` runs
  the segment phase, reads the clock once, and sends the flip with nothing
  awaited in between, all against one store. The completion record and response
  come from the same construction as the batch sent.
- **Docs.** Architecture sections 05, 06 and 08 describe the window, its latency
  cost and the holds.

**Test changes to existing behaviour.** In `multipart_operator_expire.rs`, two
legs now expect a non-zero one-shot exit because a foreign-clocked finished
session is held. One other leg now seeds a current timestamp, since its old one is
long past the window. `custodian_gc.rs` adapts to the new `complete_upload`
argument and corrects two stale comments. Other callers change only to pass a
clock.

## Verification
- **Claim:** an expired local session is deleted and frees exactly one slot, after
  its leftover staging entries are cleaned up; one inside the window is kept.
  - **Checked:** `crates/custodian/src/retirement.rs:456-482`,
    `crates/custodian/src/retirement/sessions.rs:939`.
  - **Test:** `crates/server/tests/multipart_reaper_tombstone.rs:419`, `:467`,
    `:507`, through the real `wyrd` binary. The two expiry tests fail without the
    fix and pass with it. The inside-window test is a guard and passes both ways.
- **Claim:** a foreign-clocked session keeps its record and slot, is named as
  held, and still has its owed cleanup done.
  - **Checked:** `crates/custodian/src/reaper.rs:985-1006`.
  - **Test:** the same file at `:574` and `:613`. Both fail without the fix; the
    second fails only on the missing "held" line, as cleanup already worked.
- **Claim:** the running custodian loop expires sessions, not only the one-shot.
  - **Checked:** `crates/server/src/custodian.rs:809`,
    `crates/custodian/src/reaper.rs:364`.
  - **Test:** the same file at `:841`. It fails without the fix, and also when the
    deployed input alone is put back to `Retain`.
- **Claim:** slow segment writes do not use up the retry window, and the recorded
  stamp is the one read at the commit's send.
  - **Checked:** `crates/core/src/staged_publication.rs:495-512`.
  - **Test:** `crates/core/tests/multipart_complete.rs:7207`, `:7264`, `:7326`
    (slow segments, delayed commit, commit landed but reported unknown). All fail
    when the stamp change is reverted. Only the first covers ordering against the
    segment writes.
- **Claim:** boundaries and clock identity are judged correctly.
  - **Test:** `crates/custodian/src/reaper/tests.rs:2431`, `:2466`, `:2501`.
- **Claim:** completion racing the reaper, and crashes during the final delete,
  converge with the correct slot count.
  - **Test:** `crates/dst/tests/custodian.rs:10856`, `:10862`, `:10868`
    (simulation, 50 seeds).
- **Full checks:** `cargo xtask ci` passes. The TiKV feature compiles; it was not
  run against a live TiKV service. Real-workload commit latency and admission
  load were not measured.

Fixes #1099
