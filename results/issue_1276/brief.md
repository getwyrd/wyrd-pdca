# Brief — issue 1276 / streaming-put-late-lease-renewal

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** streaming-put-late-lease-renewal
- **Track:** alpha
- **Defect:** a streaming PUT accepts a lease renewal that landed after the lease had expired.
  Buffered PUTs do not, since #560. A renewal is judged against the clock before its metadata reads
  and its commit run. If those are slow, the batch can land after the earliest lease lapsed and
  extend a lease that was already dead. `InFlightLeases::renew_if_due`
  (`crates/core/src/write.rs:720-753`) checks for that by reading the clock again through its `then`
  argument. The buffered path passes its real clock (`write.rs:505`). The streaming path passes its
  old reading, `|| now_millis` (`write.rs:806`), so there the check can never fire.
  **What has changed since the issue was filed:** `dc7d416` (#557, 2026-12-23) made GC revoke an
  expired lease before it deletes any fragment, and a renewal after the revocation is refused. So the
  "object published over fragments being deleted" case in the issue is now closed by GC's side. What
  is left is the rule itself: on one PUT path a lapsed lease can still be revived (#490), and the
  streaming path's safety rests on GC's revocation alone.
- **Success criterion:** `write::stream_write_data`, when a renewal's batch lands **at** the earliest
  lease's expiry, returns an error that downcasts to `WriteError::LeaseLapsed`, writes no further
  chunk, and publishes nothing. When it lands one millisecond **before** the expiry, the upload
  completes and commits, and the object reads back byte-identical. The first leg is RED on
  `origin/main` (the call returns `Ok(plan)` and the commit publishes). GREEN with the fix.
- **Falsifiability:** RED is deterministic on the plain cargo runner: in-memory redb, `FsChunkStore` in
  a tempdir, a logical clock. The test's `MetadataStore` double advances the shared clock inside the
  commit of the first renewal batch, as `LateRenewal` does in
  `crates/core/tests/buffered_lease_renewal.rs:380-440`. On the red leg, drive `commit_overwrite` or
  `commit_create` on the `Ok` arm so that "publishes nothing" can fail, as
  `crates/core/tests/stream_lease_lapse.rs:180-186` does. The red was derived from the code at Plan,
  not run.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5, active for *Storage lifecycle /
  reclamation* in §6): a published map never names reclaimable bytes. Here: **every** PUT path counts
  a renewal only if it landed while every lease it extends was still live, on the write's one clock. A
  lapsed lease is never revived (#490). One clock per lifecycle (ADR-0009, AGENTS.md § Review rubric):
  the second reading comes from the caller's `now_fn`, never from another clock.
  **Plan-exit gate (lifecycle category).** (1) Scope names no mechanism. (2) The rule is stated over all
  PUT paths, which already share one implementation (`InFlightLeases`). This brings the last path under
  it. It adds no guard of its own.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1191, 1327
- **Ordering note:** 1191 and this brief both edit `docs/design/architecture/06-runtime-view.md` §6.1
  (different paragraphs, lines 26 and 22). 1327 and this brief both add to `crates/dst/tests/network.rs`.
  Nothing else is shared.
- **Surfaces:** data
- **Difficulty:** low (one function pair in `write.rs`, its docs, the clocks of existing tests, one
  simulation leg)
- **Scope:** bring the streaming PUT under the late-renewal rule the buffered PUTs follow. Included:
  - Remove the text that says the streaming path does not check "yet": the comment at
    `write.rs:802-805`, the `InFlightLeases` doc at `write.rs:680-681`, and the two mentions in
    `06-runtime-view.md:22` ("the streaming PUT, left unchanged by #560, does not re-check yet", and
    the sentence limiting the re-read to buffered PUTs).
  - `stream_write_data`'s doc says `now_fn` is read once per chunk. It is now also read after a
    renewal, so correct it there.
  - **Existing tests whose clock counts reads.** `crates/core/tests/stream_lease_renewal.rs:52-61` and
    `:138-143` return the next instant on every call, so one extra reading shifts them and the healthy
    test would fail for the wrong reason. Change only how those clocks advance (move the time when the
    source yields the next piece, or key it to the chunk). Every instant and assertion stays as it is.
    `crates/core/tests/stream_lease_lapse.rs` must pass unmodified.
  - One seeded simulation leg (the rubric asks for Tier-0 DST coverage on concurrent paths): a
    streaming PUT whose renewal lands around the first lease's expiry never publishes after a late
    one. It goes beside property 9, the buffered legs of #560, in `crates/dst/tests/network.rs:1081`
    onward and reuses their set-up. It runs under `cargo xtask dst` (50 seeds), which
    `cargo xtask ci` includes, never under a plain `cargo test`.
    **The leg must prove it reached the case.** GC often wins this race: it revokes the lease, the
    renewal is refused, and the unfixed code already aborts. A leg that only ever sees that, or only
    early renewals, passes without the fix. So, as `the_brink_leg_reaches_every_outcome_of_the_race`
    does (`network.rs:2119`), a sweep over fixed seeds counts the outcomes and **fails**
    unless each of these happened at least once: a renewal that landed in time and a PUT that
    committed; a renewal that **applied** with `at >= deadline` (`Applied::Renewed`, `PacedRun::late_renewal`);
    a renewal refused because GC had revoked first. In every run with an applied late renewal:
    the error is `WriteError::LeaseLapsed`, no D server receives a write for a later chunk, and
    nothing is published. The streaming PUT holds fewer leases at the brink than the buffered one, so
    the delays in `brink()` may need their own values. Do reverts the `write.rs` change once, sees this
    leg go red, and says so in `build-notes.md`.
  - Keep the public signature of `stream_write_data`. /
  **out of scope:** the buffered paths; the TTL and the half-TTL rule; GC's revocation and the sweep;
  the late-landing **fragment** write that `06-runtime-view.md:22` already names as open; multipart
  staging, which has its own renewal protocol; how the gateway words a `LeaseLapsed` answer.
- **Repro instruction:** on `origin/main`, write the at-the-deadline leg in the new file and run
  `cargo test -p wyrd-core --test stream_late_renewal`. `stream_write_data` returns `Ok` where an error
  is expected.
- **External dependencies:** none
- **Test file:** `crates/core/tests/stream_late_renewal.rs` (NEW file, `#![forbid(unsafe_code)]`; the
  at-the-deadline leg and the one-millisecond-earlier control). It uses only API on `origin/main`.
  Its clock must be an atomic read, not a read counter.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer to mirror:
  `lease_and_write`, `crates/core/src/write.rs:505`, which passes `&mut now_fn` as the second reading.
- **Prior-art check (triage cycles):** searched by path (`crates/core/src/write.rs`,
  `stream_lease_*.rs`) over merged history and closed PRs. PR #1273 (`9607256`, #560) added the check
  for buffered PUTs and left streaming alone on purpose. `dc7d416` (#557) and `f8976c0` hardened GC
  and the sweep. Nothing merged or rejected changes the streaming path. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/write.rs:898`: no test covers the new check at the second of the two call sites the patch changes, the one for a partial last chunk. The body at `crates/core/tests/stream_late_renewal.rs:44` is exactly three full chunks, and the simulation body is whole chunks with the late renewal at chunk 9, so every late renewal goes through `write.rs:887`. **Surviving mutant:** at the tail only, read the clock once (`let t = now_fn();`) and pass `move || t`, which restores the original defect there. All 869 `wyrd-core` tests and the 14 tests in the simulation's `network.rs` (20 seeds) still pass; I did not run the server crate against it. **Failing case it hides:** body `b"AAAABB"`, chunk size 4, renewal landing at `TTL`. With the mutant the upload commits and publishes; with the patch as written it is correctly refused. Running the existing at-the-deadline test on that body as well kills the mutant. The gate's "diff coverage 100%" does not show this gap, because it only records that the line ran, not that a late renewal reached it. The code is right today; this is a weak test, not a live bug.; `crates/dst/tests/network.rs:2260`: the new comment says the buffered PUT holds "sixteen" leases at the brink renewal. It holds **24**. I counted the keys in every applied brink renewal of both fixed-seed sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. `lease_and_write` refills its window while the held chunk waits, so all 24 chunks are leased by then, as the existing doc of `BRINK_CHUNK` ("re-reads all the object's leases") already says. The "nine" is right. Comment only; no assertion depends on it.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
