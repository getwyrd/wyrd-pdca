# Brief — issue 557 / gc-expired-lease-reclaim-races-publish

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers are `origin/main`
> `00f4f49`.

- **Slug:** gc-expired-lease-reclaim-races-publish
- **Track:** alpha
- **Defect:** a GC pass that reclaims expired-lease garbage (`ExpiredPendingPolicy::Reclaim`) can
  delete the bytes of an object whose lease-conditional commit succeeds during that pass. The
  object is then published over missing fragments. In `gc::reconcile`
  (`crates/custodian/src/gc.rs:493`) the pass:
  1. reads the committed reference set (`referenced_fragments`, called at `:527`, scan `:1388`);
  2. then reads which leases have expired (`expired_pending_chunks`, `:553-556`, `:2001-2021`);
  3. deletes the bytes of an unreferenced chunk with an expired lease (`:883`);
  4. only at the end deletes that chunk's `pending:` entry (`:613-617`).
  The writer's commit pins the exact bytes of each `pending:` entry (`live_lease_guards`,
  `crates/core/src/metadata/pending.rs:264-285`; `create_leased`, `metadata/ops.rs:48-77`). GC does
  not change those bytes until step 4, so nothing GC does in steps 1–3 can make the commit fail. A
  lease renewal (`renew_pending`, `pending.rs:221-248`) pins the same bytes and has the same hole.
  The deployed role defaults to `Defer` and does not run this input; `--gc-expired-pending` arms it.
- **Success criterion:** `crates/custodian/tests/gc_expired_lease_race.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with `ExpiredPendingPolicy::Reclaim` over
  test-local stores that let a writer act at a chosen point inside the pass. The writer's clock reads
  one millisecond before its lease's expiry; the pass runs at the expiry. The rule each leg asserts:
  **if the writer's batch answered `Committed`, every fragment of that chunk is still on disk after
  the pass; if the bytes are gone, the writer was answered `Conflict`.** Legs:
  (a) `create_leased` lands right after the pass's `inode:` scan;
  (b) `create_leased` lands right after the pass's `pending:` scan;
  (c) `create_leased` is tried once the pass has deleted the chunk's first fragment;
  (d) `renew_pending` lands right after the pass's `pending:` scan;
  (e) `renew_pending` is tried once the pass has deleted the chunk's first fragment.
  Three more legs guard what the fix must not break (green before and after):
  (f) **no evidence lost:** with several fragments of one chunk, a store fault on the second delete
  ends the pass; every fragment still on disk is still named by the ledger, and a later pass with no
  fault reclaims all of them and then removes the entry;
  (g) **one loser costs only itself:** when one chunk's writer wins, the other expired chunks of the
  same pass are still reclaimed;
  (h) **`Defer` is unchanged:** the pass writes nothing to any `pending:` entry.
  A seeded property in `crates/dst/tests/custodian.rs` races a commit and a renewal against a pass at
  the expiry boundary, asserts the same rule, and shows its seeds reach both outcomes (writer wins,
  GC wins). `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner, no service needed. Measured at Plan with a
  throwaway test of legs (a)–(e) on `00f4f49`: **5 of 5 fail**, each with the writer answered
  `Committed` and the bytes gone. The DST property runs under `cargo xtask ci` (`--cfg madsim`).
  C4-verify scores its red leg on the added file only.
- **Invariant to restore:** a durable byte is, at every instant, either protected by a record that
  names it or evidenced for reclamation, and never both published and reclaimed. For leased bytes:
  **once GC may delete any byte of a chunk, no batch that pins that chunk's lease can commit any
  more; any such batch that did commit is visible to the reading GC judges the chunk by; and until
  the chunk's last byte is gone, a durable record still names it as garbage.** It holds for every
  batch that pins a lease (create, both overwrites, renewal), for a pass that dies at any point, and
  for a chunk whose fragments take several passes. Source: `docs/principles.md` §5 C-1; proposal 0005
  (`0005:294-295`, never reclaim a referenced fragment); proposal 0016 `0016:1312-1338`, which
  already holds the same rule for marked fragments.
  **Plan-exit gate:** Scope names no mechanism. Guarding one module cannot meet the invariant: a
  check on the writer's side cannot see a delete GC has not recorded, and a re-check in GC cannot
  stop a commit that lands after it.
- **Constraints found at Plan:** both were tried in a throwaway clone.
  1. **The issue's own fix direction is not enough.** Deleting the `pending:` entry first and keeping
     the read order still fails (a) and (b). A commit does not change the `pending:` entry (the
     release is a later, separate commit), so GC's step on the ledger succeeds after it, and the
     reference set read before it does not show the new object. What GC judges the chunk by must be
     read after the point from which no pinned batch can commit.
  2. **Deleting the entry before the bytes breaks the evidence rule.** With the reads in the right
     order, (a)–(e) pass but at least 9 existing tests fail (3 in `gc_ledger_walk.rs`, 6 in
     `retirement_routing.rs`), among them
     `d2_an_expired_leases_entry_outlives_every_fragment_it_accounts_for`
     (`gc_ledger_walk.rs:1168-1236`). Those tests are right.
  A change that meets both exists: a rough version passed (a)–(e) and all other `wyrd-custodian`
  tests. So **no existing test may be edited to pass**. If one seems to need it, that is a
  NEEDS-HUMAN item.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1281
- **Ordering note:** 1281 edits the same function (`expired_pending_chunks`, `gc.rs:2006`) and
  `reconcile`, so the two must not build on the same base. 1280 touches `crates/core/src/write.rs`
  only in `sweep_expired_leases`, which this brief leaves alone, so no conflict is declared there.
  Intake at authoring: alpha 4 of 6, this brief is the 5th. No override.
- **Surfaces:** data
- **Difficulty:** medium (one production function and its callees in one crate, but every PUT path's
  commit and renewal depends on the result)
- **Do model:** opus
- **Scope:** remove the race between GC's expired-lease reclaim and every batch that pins a lease, in
  `crates/custodian/src/gc.rs`. Also in scope, because the change makes them false:
  the arm's comment (`gc.rs:874-877`) and module doc; `InFlightLeases`' reason
  (`crates/core/src/write.rs:669-670`, comment only); the stale citation at
  `crates/core/src/metadata/pending.rs:261` (comment only); and
  `docs/design/architecture/06-runtime-view.md:22`, which says "GC retires the pending entry only
  after the fragments, the renewal's preconditions still hold" (`AGENTS.md`, "Docs currency").
  Ledger writes stay in bounded commits (`CLEANUP_BATCH`, `CONDITIONAL_BATCH`), and a commit whose
  result is unknown licenses no delete. The order the module doc sets for the staged class, the
  reference set, the `retire:bytes:` read and the window must still hold; argue it in
  `build-notes.md` for any read that moves. /
  out of scope: changing the default from `Defer`, or the `--gc-expired-pending` flag; the
  streaming PUT's missing clock re-check (#1276; leave its "yet" wording); a fragment write that
  lands after its chunk was reclaimed (known gap, stated in `06-runtime-view.md:22`);
  `write::sweep_expired_leases`, which deletes no bytes; the `orphan:` path; any change to what the
  writers commit or pin.
- **Repro instruction:** on `origin/main`, seed `pending:<chunk>` with expiry 100 through
  `metadata::put_pending` and one fragment on one server. Wrap the store so that, when its `inode:`
  scan has returned, it runs `metadata::create_leased(.., &[chunk], 99)` on the inner store. Run
  `reconcile_step` at 100 with `Reclaim`. The create answers `Committed` and the fragment is gone.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/gc_expired_lease_race.rs` (NEW, `#![forbid(unsafe_code)]`,
  the patch's only added `*/tests/*.rs`). Call only API that exists on `origin/main`: a test naming a
  symbol the fix adds cannot build on the red leg and is scored UNVERIFIABLE.
- **Citations expected:** path:line on the target branch for every change. Peer for "recorded before
  destroyed", with bounded commits and one loser costing only itself: `Sweep::record_intents` and
  `destroy`, `crates/custodian/src/gc.rs:931-983`. Peers for the tests: the in-memory stores and
  `elect` in `crates/custodian/tests/gc.rs:60-215`; the seeded race
  `prop_gc_reclaim_intent_never_publishes_over_deleted_bytes` and its reach check,
  `crates/dst/tests/custodian.rs:3740-3930`.
- **Prior-art check (triage cycles):** searched by path (`crates/custodian/src/gc.rs`). Merged: #565
  (#490, lease-conditional commit), #559 (deployed `Defer` default), #1273 (#560, buffered renewal
  re-check). Closed unmerged: only #647, unrelated (segmented maps). Open PRs: none. Related open
  issue: #1276.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen
during the cycle. The PR MUST NOT be marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the reported path-based merged/closed prior-art disposition — the brief lists it, but the supplied single-commit target has no remote or search transcript with which to independently settle duplicate or rejected work (`brief.md:112`, `review-target-state.log:10`).; C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — **No test pins the value that makes a revoked lease dead to the CLI writer.** `REVOKED_EXPIRY_MILLIS` must be 0 (`crates/custodian/src/gc.rs:402`), because the CLI stamps and commits on a clock fixed at 0 (`crates/server/src/cli.rs:109`). The new tests only use a writer 1 ms behind the pass (`crates/custodian/tests/gc_expired_lease_race.rs`, `WRITER_NOW = EXPIRY - 1`; the DST property does the same).; C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 6 — carry-forward (from the previous attempt)
- Sign-off rationale: The production fix is sound: keep it as it is. The only blocker is the existing test `the_brink_leg_reaches_every_outcome_of_the_race` (`crates/dst/tests/network.rs:2122`), which requires the bug to be reachable. **The human authorizes an exception to the brief's "no existing test may be edited", for `crates/dst/tests/network.rs` only.** Every other existing test stays unedited. What to change next: - Put the `network.rs` edit from the appendix of the previous attempt's `build-notes.md` (archived in `iteration-v6/`) into `patch.diff`. It does three things: asserts at every seed that no renewal lands once GC has deleted a fragment of the object; replaces the `reclaimed_first >= 1` reach check with one that some seed's renewal is refused because GC revoked a lease first; and corrects the comments that describe the old order. Keep the `committed` and `late_refused` reach checks and the publication safety assertions. - Change nothing else. The brief's scope is otherwise unchanged. Checked at sign-off, in scratch clones of `3e2b556`: patch + that edit gives `cargo xtask ci` exit 0, all checks passed; the unfixed base + that edit fails 2 tests in `network.rs` ("a renewal landed after GC had deleted a fragment of the object"). Settled by the human, do not address here: the possible false error on TiKV when a lease release meets GC's revocation, and the outdated comments in `crates/server`. Both are follow-ups.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The production fix is sound: keep it as it is. The only blocker is the existing test `the_brink_leg_reaches_every_outcome_of_the_race` (`crates/dst/tests/network.rs:2122`), which requires the bug to be reachable.

  **The human authorizes an exception to the brief's "no existing test may be edited", for `crates/dst/tests/network.rs` only.** Every other existing test stays unedited.

  What to change next:
  - Put the `network.rs` edit from the appendix of the previous attempt's `build-notes.md` (archived in `iteration-v6/`) into `patch.diff`. It does three things: asserts at every seed that no renewal lands once GC has deleted a fragment of the object; replaces the `reclaimed_first >= 1` reach check with one that some seed's renewal is refused because GC revoked a lease first; and corrects the comments that describe the old order. Keep the `committed` and `late_refused` reach checks and the publication safety assertions.
  - Change nothing else. The brief's scope is otherwise unchanged.

  Checked at sign-off, in scratch clones of `3e2b556`: patch + that edit gives `cargo xtask ci` exit 0, all checks passed; the unfixed base + that edit fails 2 tests in `network.rs` ("a renewal landed after GC had deleted a fragment of the object").

  Settled by the human, do not address here: the possible false error on TiKV when a lease release meets GC's revocation, and the outdated comments in `crates/server`. Both are follow-ups.
- Failing gate: C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- Full previous attempt preserved in `iteration-v6/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
