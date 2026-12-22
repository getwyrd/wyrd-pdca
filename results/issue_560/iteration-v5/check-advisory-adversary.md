# Adversarial review — issue 560 / buffered-put-lease-keepalive

Scope: `patch.diff`, `brief.md`, `check-gates.json` and `gate-logs/`, grounded on `$PDCA_TARGET`. I ran probes and mutants on a throwaway copy of the target (`cargo test --offline`, wyrd-core and wyrd-server `--lib`). The copy has since been deleted.

- NEEDS-HUMAN [impl] — **Two safety-critical early returns are not covered by any test; removing either one lets a torn object be published.** The locations are `crates/core/src/write.rs:613-617` (the placed helper) and `crates/server/src/lib.rs:314-325` (the gateway). In both, I replaced the `if lease_and_write(..) != Committed { return .. }` check with `let _ = lease_and_write(..).await?;`.
  - With the placed mutant, every wyrd-core test binary still passed: `buffered_lease_renewal` 10/10, `buffered_lease_lapse` 3/3, `write::tests`, and all the others.
  - With the gateway mutant, all 89 `wyrd-server --lib` tests still passed, including both new #560 gateway tests.
  - **The concrete failing case** uses the existing `LateRenewal` fixture (`crates/core/tests/buffered_lease_renewal.rs:354-443`), sent through `write_new_object_placed` instead: 8 chunks a quarter TTL apart, with the first renewal landing TTL/2 late.
    - The real code answers `Conflict` after 2 puts and publishes nothing.
    - The mutant answers `Committed` and the key resolves, but the read fails with "committed chunk map references missing fragment". Six of the eight chunks were never written.
  - **Why no existing test sees it.** The stall tests use a renewal that is *refused*. A refused renewal leaves the leases lapsed, so the commit guard refuses on its own and the early return makes no difference. Only a renewal that *lands late* extends the leases far enough for the commit guard to pass. That case is tested only for the plain helper (`buffered_lease_renewal.rs:452`).
  - **Fix:**
    - Add a placed leg to `a_renewal_that_lands_at_the_deadline_stops_the_write`.
    - Add a gateway unit test beside `lib.rs:1656`. It needs a `MetadataStore` wrapper that sleeps in real time on the renewal batch until it lands past the test's shortened TTL. Assert `GatewayError::Conflict`, that `resolve` returns `None`, and that no fragment is written after the renewal.
- NEEDS-HUMAN [human] — **The patch does not deliver the brief's "less than TTL/2 apart keeps the leases" promise (`brief.md:56-60`) once a renewal takes any time at all.**
  - **Why:** a renewal comes due at the first progress point at or after the last stamp plus TTL/2 (`write.rs:736`, `:761`). It counts only if it lands before `lapses_at` (`write.rs:733`). So the time it has to land is `TTL − (now − last stamp)`, and that shrinks towards 0 when progress points fall just under TTL/2 apart in step with the first lease.
  - **Probe** (TTL 30 000; first chunk completes at 14 999, the next 14 999 later):
    - A renewal that lands 2 ms after it is issued gives `Conflict` after 2 puts. With 0 ms the write commits.
    - Gaps of 0.45 TTL with a 0.1 TTL renewal (3 s at the gateway's TTL) also give `Conflict`.
  - **The streaming path behaves differently.** It accepts the same inputs, because its renewal check passes `|| now_millis` (`write.rs:792`). So the paths share `InFlightLeases`, but they no longer accept the same writes, which is weaker than the "one lease-keeping rule" the brief asks for (`brief.md:68-70`).
  - **The patch narrows the promise in its docs** instead (`write.rs:652`, and "does not catch a late renewal yet" at `write.rs:667`). No tracking issue is cited for that gap.
  - **The hazard this check guards against only exists under `ExpiredPendingPolicy::Reclaim`** (`crates/custodian/src/gc.rs:553-556`). The deployed policy is `Defer`. So the deployed gateway pays a liveness cost at the boundary for a race it cannot hit.
  - The success criterion's cadence holds up: with TTL/4 gaps and a renewal taking TTL/4 − 1, the write still commits.
  - **Decision needed:** either accept the narrowed promise (and amend the issue/brief to match), or renew earlier. Renewing earlier changes the shared streaming rule, which the brief froze.
- NEEDS-HUMAN [human] — **The gating T4 blocker (`crates/dst/tests/network.rs:1720`) is real, but it cannot be closed honestly within this brief's scope.**
  - **How GC behaves:** under `Reclaim`, GC deletes a chunk's `pending:` entry once it has reclaimed the fragments its listing showed (`gc.rs:613-616`). `held()` (`gc.rs:1264-1268`) only counts fragments that were *listed*. A fragment that lands afterwards, with no mark and no lease, is kept forever with no record pointing at it (`gc.rs:889`).
  - **So the test the blocker asks for would go red because of GC, not this patch.** A test that lets GC run while one chunk's fragments land at different times would fail.
  - **The same race exists on `main`.** A stalled buffered write waits out its in-flight fragments while GC reclaims; a crashed client does the same.
  - **The custodian sweep is out of scope** (`brief.md:94-97`).
  - **What the builder can fix is wording that claims more than is true.** Two places say a late fragment is still covered by its lease: `docs/design/architecture/06-runtime-view.md:22` ("the lease left behind is what lets GC reclaim it") and `network.rs:1685-1687` / `:2007` ("still evidenced by its chunk's lease"). Both hold only until GC deletes that lease.
  - **Recommendation:**
    - Decline the T4 finding with a reference to a new issue: GC needs a late-write deadline for `pending:` entries, like `LATE_WRITE_DEADLINE_MILLIS` for marks.
    - Fix the wording.
  - Another Do round aimed at T4 as written would either reach into the custodian or keep failing.
- NEEDS-HUMAN [impl] — **Two CLI comments are now wrong.** `crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` say "Both clock reads return the CLI's fixed logical zero". `write_new_object` now reads the clock once per chunk lease (`write.rs:483`), once per completed chunk (`:494`), and again at the commit. Behaviour is unchanged, because a clock fixed at 0 never reaches `renew_at`; only the comment needs updating.
- Production reach (context for sign-off, not a defect). The CLI passes `|| NOW_MILLIS` (`store.rs:197`, `put_get.rs:124`), so #560 could never happen through `wyrd put`. On that path the fix changes only latency, through the 8-chunk window. The brief's "Production reach" (`brief.md:115-117`) therefore overstates what the core helpers reach. The one production path whose behaviour actually changes is `Gateway::put_object`: the CLI-demo / in-process buffered PUT, not the S3 front door (`lib.rs:295`).
- Evidence audit of `check-gates.json` C4-verify ("10 test(s) ran red"):
  - **Four tests are genuine #560 reproductions:** `slow_buffered_create…`, `slow_buffered_placed…`, `chunks_just_under_half…` and `…lands_just_before_the_deadline…`. They drive the production helpers over a real `FsChunkStore` and redb, not a copy, and they are sound.
  - **Two are red because of the new early stop, not the defect.** `stalled…` fails on puts 8 vs 1, and `…lands_at_the_deadline…` on puts 8 vs 2.
  - **The four commit-instant tests are red on `main` only because of how their clock fixture works.** `commit_instant_clock` (`buffered_lease_renewal.rs:527`) switches value on its *third* read, and `main` reads the clock only twice. So on `main` no lease ever lapsed at the commit, and `main`'s #490 check is correct.
    - These tests are valid guards for the patched code: they catch a mutant that commits at time 0.
    - They are not red→green evidence.
    - Their `reads == 3` assertions (`:612`, `:653`) will break on any change to how many times the clock is read.
- Pre-existing, not filed as a finding. The commit's lease guard (`crates/core/src/metadata/ops.rs:59`, `pending.rs:264-281`) reads `now` before its reads and batch, the same late-landing shape as the renewal, and a publication cannot be undone. The patch makes this less likely by leaving more than TTL/2 of margin at the last progress point. It also only matters under `Reclaim`.
- Refutation attempts that failed:
  - **The streaming path behaves exactly as before.** The order of encode, `put_pending` and write, the `renew_at` arming, and the `LeaseLapsed` payload are all unchanged. Its `|| now_millis` check cannot fire, because `lapses_at` is the true minimum expiry, which `renew_pending` has just checked.
  - **`lapses_at` is tracked correctly** across renewals and new leases (`write.rs:737`, `:764`).
  - **The `>=` at the deadline matches the sweep's `expiry <= now`.**
  - **No single-stamp buffered path remains in production code.** Only the bench and custodian tests call `intent` / `write_fragments`.
  - **A renewal store error comes back as `Err`, never as a clean `Conflict`.**
  - **The new DST and gateway tests ran green in C4-ci** (`gate-logs/C4-ci.log:3328`, `:3332`, `:5964-5968`).

<!-- pdca:leaf-complete -->
