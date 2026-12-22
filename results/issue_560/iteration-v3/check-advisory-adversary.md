# Check — adversarial review (issue #560, buffered-put-lease-keepalive)

Inputs: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. The citations below are to the target at `$PDCA_TARGET`, which has the patch applied in its working tree. I re-ran the tests in a scratch copy with `cargo --offline`.

**Evidence re-run.** I reproduced red→green myself. With `write.rs` reverted to `HEAD`, all 4 tests in `crates/core/tests/buffered_lease_renewal.rs` fail: 3 with `Conflict` where `Committed` was expected, and the stall leg with `puts 8 != 1`. With the fix, all 4 pass. So do the 3 unchanged `buffered_lease_lapse.rs` tests, the 4 `stream_lease_renewal.rs` tests and the 2 new `write::tests` unit tests. The tests call the production helpers (`write::write_new_object` and `write_new_object_placed`), not a copy, and the stall leg now counts puts, which closes the round-1 mutant hole. I found nothing wrong with the evidence as offered. The problems are in what it does not cover.

## Findings

- NEEDS-HUMAN [impl] — **T4's blocking finding is real, and it is a regression this patch introduces on the buffered paths, not old debt.** Location: `crates/core/src/write.rs:488`, which reaches `renew_if_due` at `write.rs:676` and then `metadata::renew_pending` at `crates/core/src/metadata/pending.rs:221-247`.
  - **The defect.** The renewal judges liveness at a `now` read *before* its read-back. The check at `pending.rs:240` compares against that stale instant. The batch's preconditions only pin the entry bytes (`pending.rs:244`). So a renewal whose sequential `get`s cross the old expiry still commits and extends a lease that had already lapsed. That is a lapsed lease revived, which the brief's invariant forbids (`brief.md:60`).
  - **Why it loses data.** The custodian GC under `ExpiredPendingPolicy::Reclaim` deletes fragments first. It blind-deletes the `pending:` entry only at the end of its pass (`crates/custodian/src/gc.rs:613-617`). A GC pass that lands inside the renewal's read-back therefore deletes the bytes, and the renewal still succeeds.
  - **Concrete case** (scratch probe, not committed). TTL 1000. EcScheme::None, 3 chunks. Each put advances the shared clock by 400. Each metadata `get` is a 150 ms hop, and the first hop at or past an expiry runs a GC-style reclaim of fragments under expired `pending:` entries, leaving the entries in place.
    - **With the fix:** `write_new_object` answers `Committed`, and `read_path` then fails with `committed chunk map references missing fragment …01f5`. It published over 3 GC-reclaimed fragments.
    - **On pre-fix `write.rs`, same probe:** `Conflict`, and nothing is published.
    - **Before the patch,** the buffered commit at `now ≥ expiry` refused. Now a stale renewal turns that into a live lease, and the commit lands over the missing bytes.
  - **Exposure today.** Reclaim is opt-in, behind an operator's attestation that no writers are running (`crates/server/src/cli/custodian_role.rs:173-187`). That comment says arming it by default "awaits the #490 lease-liveness work", and this patch is that work.
  - **Fix I tested in scratch.** In `lease_and_write`, take the earliest pre-renewal expiry, then re-read `now_fn()` after `renew_if_due`. If the new reading is at or past that expiry, answer `Conflict`. This keeps the one clock. It turns the probe into `Conflict`, and all 11 existing lease tests (4 renewal, 3 lapse, 4 stream) stay green.
  - Putting the check inside `InFlightLeases` would cover the streaming path as well; the scope question is in the next bullet.
- NEEDS-HUMAN [human] — **Scope decision for the fix above.** The same stale-instant renewal was already on the streaming path before this patch: `write.rs:745` goes through the same `renew_if_due`. The commit guard has a twin of it, `live_lease_guards` at `crates/core/src/metadata/pending.rs:264-282`, which is older and which this diff does not touch. Fixing it inside the shared `InFlightLeases` keeps the brief's "one lease-keeping rule" (`brief.md:68-70`), but it changes streaming behaviour, which the brief puts out of scope (`brief.md:94`). Fixing it only in `lease_and_write` stays in scope but lets the two paths' rules drift. Decide which, and whether the commit-guard twin gets a decline-with-issue reference.
- NEEDS-HUMAN [impl] — **The DST property-9 test cannot see the failure above, and its "fragments survive" assertion can never fail.**
  - The only reclaimer racing the PUT is `write::sweep_expired_leases` (`crates/dst/tests/network.rs:1418`). It deletes `pending:` entries only, never a fragment (`crates/core/src/write.rs:861-891`).
  - So in that test nothing ever calls `delete_fragment`, and the assertion "fragment … survives on its D server" (`network.rs:1590-1593`) holds whatever the code does.
  - The sweep deletes the entry, so the renewal's precondition (`pending.rs:244`) always catches the race the test sets up. That means `the_brink_leg_reaches_every_outcome_of_the_race` (`network.rs:1723`) never reaches the order the production GC uses: fragments first, entry last (`gc.rs:613-617`). That order is the one that loses data.
  - Under the rubric's test-fidelity rule (sim models mirror the production seam), make the sweeper reclaim fragments under expired entries before deleting them, or drive the real custodian GC pass under `Reclaim`. Then the brink leg can fail on the bug above.
- NEEDS-HUMAN [human] — **The brief overstates which production path this fixes, and the PR text should not repeat it.**
  - The brief says the helpers back the `wyrd put` CLI (`brief.md:15-16`, `:115`). Both CLI call sites pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`). Under that clock a lease never lapses, before or after the fix, so `wyrd put` never had #560.
  - For the CLI, the only change is the 8-chunk write window, which adds latency for no lease benefit.
  - The one buffered path with a moving clock is `Gateway::put_object` (`crates/server/src/lib.rs:313`), which "serves the CLI demo and in-process callers, not the S3 front door" (its doc comment). The patch's own wall-clock gateway tests do cover it, beyond what the brief required.
  - The human should confirm the user-impact claim before it goes into the PR description.
- **Not new: abandoned writes.** T4 also flagged that the DST stall delay runs before RPC dispatch (`network.rs:1219`), so abandoned writes never reach a D server. I agree it is a test gap. I am not raising it again; the human can settle it with the T4 log.

## Attempted to refute, could not

- **The streaming path is unchanged.** I compared the refactored `lease_write_chunk` (`write.rs:736-767`) with the `HEAD` version.
  - Both renew under the same condition and set `renew_at` to the same values.
  - Both encode, then lease, then fan out, in the same order.
  - `LeaseLapsed.chunks` carries the same set.
  - The id is now pushed before its fragments are written rather than after. Nothing observable changes, because a write error aborts the stream either way.
- **"Less than TTL/2 apart keeps every lease":** I could not break it.
  - Every in-flight chunk is in the renewal set.
  - `renew_at` is armed at the first lease.
  - The progress point before any lapse is later than `renew_at`, so a lapse is always caught at the next progress point (`write.rs:676-700`).
- **The brief's bands and edge cases hold.**
  - A stall of a TTL or more always reaches a refused renewal before any further dispatch.
  - A TTL of 0 or 1 answers the same as before.
  - An empty plan returns `Committed` with nothing leased.
- **Gateway error mapping.** The `lost_write` refactor (`crates/server/src/lib.rs:448-458`) keeps the `Conflict` vs `NoSuchContainer` mapping unchanged.

<!-- pdca:leaf-complete -->
