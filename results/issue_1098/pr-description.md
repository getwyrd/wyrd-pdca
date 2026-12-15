## Summary
**User impact:** if the server finishing a multipart upload crashes part-way, the upload is stuck for good. The client cannot finish it or cancel it, and it keeps taking up one of the limited upload slots and storage. Once enough uploads are stuck, every new multipart upload is refused with "slow down".

This PR makes the background cleanup task (the multipart reaper) end such uploads by itself. Normally it reopens the upload after 15 minutes so the client can try again. An upload older than 30 days is cancelled and cleaned up instead.

## What to look at
- **The new behaviour.** `wyrd custodian --data-dir <dir> --reap-abandoned-uploads` now acts on uploads stuck in `Completing`. The main change is in `crates/custodian/src/reaper.rs`, and the new end-to-end tests are in `crates/server/tests/multipart_reaper_completing.rs`.
- **Clock safety.** An upload stamped by a clock the reaper does not read is left alone and reported, for an operator to abort.
- **A timing limit you should know about.** Cleanup writes are sized on the assumption of 5 ms per database operation. That was measured here, and it only holds when the database is close to its client (figures under Known limits). No value was changed.

## Root cause
The reaper judged only `Open` sessions and skipped every later state. A completer that died after moving a session to `Completing` left no actor to move it on, and a foreign-clocked `Completing` session was skipped without being reported as held.

## Fix
- A `Completing@E` session older than `W_session` (30 days) goes to `Aborting@E+1` in one batch that installs both teardown obligations. This is judged first, whatever the age of its Complete.
- Otherwise, once its Complete is older than `W_completing` (15 minutes), it goes to `Open@E+1`, and only that attempt's segment records are queued for removal. The epoch bump makes any late publish from the old completer conflict.
- Both follow the clock and profile checks already applied to `Open` sessions. A foreign-clocked `Completing` session is now held and named.
- `G_orphan` (60 s) is now a `wyrd-custodian` constant, read by the deployed GC pass. Compile-time checks keep it above both late-write deadlines and no shorter than either lease TTL.
- Adds a batch-budget calibration for FoundationDB and TiKV, run by `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance`.

## Known limits
- **Latency.** Slowest of five runs for a full 500-operation batch, against a 2.5 s budget, on a replicated cluster on one host with emulated network delay:

  | Client round trip | FoundationDB | TiKV |
  |---|---|---|
  | 1.5 ms | not run | 2.28 s |
  | 2 ms | 0.70 s | **2.66 s** |
  | 8 ms | 2.40 s | not run |
  | 10 ms | **2.94 s** | not run |

  Both measured batches are half guard reads and half writes. The doc comment on `SLOWEST_OP_MILLIS` says FoundationDB holds up to about 8 ms; that is shown only for this mix, and a batch with more reads would take longer. Changing the budget belongs to #655.
- **Retries.** The reopened upload has used one Complete attempt, even if the dead attempt wrote nothing.
- **Idle uploads.** Reopening does not count as progress. An upload already close to the 7-day idle limit can be cancelled on a following pass, before the client retries. This follows proposal 0016 as written.
- **Crash-test gap.** The simulated crash tests count an upload's parts as kept if either the `part:` or the `psum:` record survives, so they would miss the loss of just one. The end-to-end rollback test checks the kept records, without crashes.

## Verification
- **Claim:** a stale `Completing` session returns to `Open` and its attempt's segments drain; an over-age one goes straight to `Aborting`, including when its Complete is recent; a fresh one is untouched.
  - **Checked:** `crates/custodian/src/reaper.rs:1113-1147`, `crates/core/src/multipart/session.rs:576-582`.
  - **Test:** `crates/server/tests/multipart_reaper_completing.rs:570`, `:659`, `:667`, `:733`; boundary ticks in `crates/custodian/src/reaper/tests.rs:845`.
- **Claim:** foreign-clocked sessions are held and named, and a mismatched profile changes nothing.
  - **Checked:** `crates/custodian/src/reaper.rs:969-1001` (the foreign-clock hold; the profile check is the existing one for the whole pass).
  - **Test:** `crates/server/tests/multipart_reaper_completing.rs:777`, `:841`.
- **Claim:** teardown waits for GC, can be repeated safely, and releases the upload slot exactly once.
  - **Test:** `crates/server/tests/multipart_reaper_completing.rs:911`, `:1005`.
- **Claim:** `G_orphan` has one owner and the same value as before.
  - **Checked:** `crates/custodian/src/gc.rs:335-342`, `crates/server/src/custodian.rs:123-140`.
  - **Test:** `crates/custodian/tests/gc.rs:1844`.
- **Claim:** a crash at any step of either exit converges, and both orders of the Complete/rollback race are safe (subject to the crash-test gap above).
  - **Test:** the `reaper_completing_*` tests in `crates/dst/tests/custodian.rs:12617-12655`.
- **Red to green:** without the fix, 7 of the 8 new end-to-end tests fail; with it, all 8 pass. The eighth (mismatched profile) passes either way, because nothing acted on these sessions before; it fails if the profile check is removed.
- **Full gate:** `cargo xtask ci` passes. The database calibration is not part of it.

Fixes #1098
