# Brief — issue 1298 / lease-sweep-keeps-revoked-entries

- **Slug:** lease-sweep-keeps-revoked-entries
- **Track:** alpha
- **Defect:** `write::sweep_expired_leases` deletes every `pending:` entry whose expiry is at or
  before `now` (`crates/core/src/write.rs:918-948`). Since #557 an entry can also be one GC has
  **revoked**: GC sets its expiry to 0 before it deletes any of the chunk's bytes, and keeps the entry
  until the chunk's last fragment is gone (`crates/custodian/src/gc.rs:46-60`, `:393-402`). The sweep
  reads that 0 as "expired long ago" and deletes the entry. Fragments GC had not deleted yet are then
  named by no record, so GC keeps them on disk for good. The sweep also deletes by key alone, with no
  condition on the value it read (`write.rs:922`, `:934-942`). So an entry it read as an ordinary
  expired lease, and that GC revokes before the sweep's commit, is deleted all the same.
- **Success criterion:** `crates/custodian/tests/gc_revoked_lease_sweep.rs` passes, RED on the base
  and GREEN with the change. Driving the production `reconcile_step` and
  `write::sweep_expired_leases` over one metadata store and a fragment fleet, it shows:
  (a) a GC pass under `ExpiredPendingPolicy::Reclaim` that revokes an expired lease but leaves the
  chunk's fragments (asserted first: the entry's value changed, the fragments are on disk) is followed
  by a sweep, at the pass's instant and again at a much later one. Each sweep answers `Ok`, does not
  list the chunk as reclaimed, and leaves the entry byte-identical;
  (b) once what held the fragments is gone, the next GC pass deletes every fragment of the chunk and
  then its entry;
  (c) in the same store, ordinary leases written after the first pass are swept as today: one expired
  exactly at `now` and one with expiry 1 are deleted and reported, one with expiry `now + 1` stays;
  (d) **an entry that changes between the sweep's read and its commit** is left as it now is. A
  test-local `MetadataStore` wrapper lets others act once, straight after the sweep's read of
  `pending:` returns. The store holds three leases the sweep reads as expired at 101: X with expiry
  100, Y and Z with expiry 101. In that gap a real GC pass at 100 under `Reclaim`, held as in (a),
  revokes X, and a writer whose clock reads 100 renews Y to a much later expiry through
  `metadata::renew_pending`. The sweep answers `Ok` and reports only Z. Z is gone, X is
  byte-identical to what GC wrote, Y to what the writer wrote. Once the hold is gone, the next GC pass deletes X's fragments and then X;
  (e) **bounded commits:** a sweep over more than `MAX_BATCH_OPS` expired leases deletes and reports
  every one, and no commit it sends carries more than `MAX_BATCH_OPS` preconditions, puts and deletes
  together (`crates/core/src/multipart/knobs.rs:283`).
  A seeded leg in `crates/dst/tests/custodian.rs` also races the sweep against a held GC pass and
  asserts that a lease whose revocation committed keeps its entry, whichever side commits first.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner. On the base the sweep in (a) returns the chunk and
  deletes the entry, and the pass in (b) leaves the fragments on disk. In (d) the base deletes X, Y
  and Z, and in (e) it sends one commit with every delete in it. A fix that only skips entries it read
  as revoked still fails (d). The seeded leg runs under `cargo xtask dst`, not in the per-fix gate;
  `build-notes.md` records it red against that partial fix. To make a pass revoke without
  reclaiming, plant one row under `retire:bytes:`: while any is present GC reclaims nothing on an
  expired lease (`gc.rs:600`, `:2140`), and deleting the row ends the hold. The test uses only API the
  base already has; it must not name a symbol this patch adds, or the red leg cannot compile.
- **Production reach:** nothing in production calls the sweep; only tests in `core`, `server` and `dst`
  do. The fix protects a later caller. GC's own behaviour does not change.
- **Invariant to restore:** a sweep deletes a `pending:` entry only while the entry still holds the
  exact expired, unrevoked value the sweep read. The rule behind it: every fragment on disk is, at
  every instant, protected by a record that names it or evidenced for reclamation. So a revoked
  `pending:` entry is removed only by the GC that revoked it, once the chunk's last fragment is gone, and no sweep of the `pending:`
  namespace deletes it before then. (A writer's release is not such a sweep: it follows a commit that
  published the chunk, so the object names the fragments.) Source: `docs/principles.md` §5 C-1 (maintainer's rule, 2026-07-25);
  `docs/design/architecture/06-runtime-view.md:22` ("The revoked entry stays, naming the chunk as
  garbage, until the chunk's last fragment is gone"). The accepted design has GC take over from this
  sweep (proposal 0005:288, "promote the test-invoked stand-in into a running loop").
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1281
- **Ordering note:** both edit `crates/custodian/src/gc.rs`, and 1281 changes the same function,
  `revoke_expired_leases`; both also add to `crates/dst/tests/custodian.rs`. Neither needs the other's result, so this only keeps them in different waves.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** the sweep destroys the one record that names a revoked chunk's leftover fragments. What
  value means "revoked" must have **one** definition, used by both GC and the sweep. Today it is a
  private constant in the custodian (`gc.rs:402`), which `wyrd-core` cannot depend on, so the
  definition belongs in core beside the entry it describes (`crates/core/src/metadata/pending.rs`).
  Its value stays 0 and the stored bytes do not change. Update the doc comments that describe the
  sweep: its own (`write.rs:902-917`), the module's (`write.rs:22-25`) and the `lease_expiry_millis`
  field's. The sweep has no chunk store, so it cannot tell whether fragments remain; it leaves every
  revoked entry to GC, and the doc comment says so. Leaving one is not a fault: it must not add to
  `UnreadablePendingEntries`.
  An entry that changed after the sweep read it is not the sweep's to delete, whoever changed it. It
  costs only itself: every other expired lease of the call is still deleted and reported. It is not a
  fault either: it is left out of the result and out of `UnreadablePendingEntries`, and a later sweep
  or GC pass judges it afresh. A store error still ends the call, as today, but what earlier commits
  of the call deleted stays deleted. The sweep's doc comment states all of this, and stops saying "in
  one atomic commit"; the doc of `UnreadablePendingEntries` (`write.rs:972-975`) stops saying that
  every readable expired lease was reclaimed.
  / out of scope: the fragments of an **ordinary** expired lease, which the sweep still leaves on disk
  with no record when it deletes the entry (`write.rs:905-906` says so,
  and (c) keeps it), tracked in #1302: put `// deferred: #1302` where the sweep deletes the entry; when GC itself revokes or retires an entry, including an
  entry GC has no fragment to reclaim for: a chunk with none on disk, or one a committed object names
  because its writer died between commit and release (`05-building-block-view.md:274`). GC retires an
  entry only in a pass that also reclaims a fragment of its chunk (`gc.rs:646-650`), so such an entry
  stays. That is today's GC, tracked in #1301, not this change; the sweep's doc comment must not claim otherwise; removing the sweep or hiding it from non-test callers
  (tests in three crates use it); `sweep_pending`, a writer's release of its own leases; arming
  `ExpiredPendingPolicy::Reclaim` anywhere; the architecture docs, which already state the rule.
- **Repro instruction:** seed a chunk's fragments and a `pending:` entry with expiry 100, plus one row
  under `retire:bytes:`. Run a GC pass at 100 under `Reclaim`: the entry's expiry becomes 0 and the
  fragments stay. Call `sweep_expired_leases(&meta, 100)`: it returns the chunk and the entry is gone.
  Delete the `retire:bytes:` row and run GC again: the fragments are still there.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/gc_revoked_lease_sweep.rs` (NEW, `#![forbid(unsafe_code)]`,
  the patch's only added `*/tests/*.rs`). It lives in `custodian` because that crate can drive both the
  real GC pass and the core sweep. The seeded leg is appended to the existing
  `crates/dst/tests/custodian.rs` (`AGENTS.md:204-205` asks for one on a destructive or concurrent path).
- **Citations expected:** path:line on the target branch for every change. Do may open these peers: how
  GC tells a revoked entry apart, `gc.rs:2111`; how GC commits per-entry conditions in bounded batches
  and takes a lost one alone, `gc.rs:2117-2133`, with the reason for the bound at `gc.rs:197-212`; a
  store wrapper that acts right after a scan returns,
  `crates/custodian/tests/gc_expired_lease_race.rs:305-385`; the seeded peer that races a GC pass
  against a writer, `crates/dst/tests/custodian.rs:2692`; a small rig that runs `reconcile_step` over in-memory
  stores, `crates/custodian/tests/gc_expired_lease_race.rs:560-640`; the same hold driven by a real
  obligation, `crates/custodian/tests/retirement_routing.rs:2173`.
- **Prior-art check (triage cycles):** searched by path (`write.rs`, `pending.rs`, `gc.rs`) and by
  tracker text, open and closed. No earlier attempt and no open PR. #557 / PR #1291 introduced the
  revoked entry and left the sweep unchanged; #1280 / PR #1293 last touched the sweep, for oversized
  values only.
- **Disposition hint:** likely-fix

## Plan review

Plan-review response: the finding holds and the brief is revised. Overlapping calls are in scope, not
excluded: the invariant, criterion (d) and Scope now cover an entry that changes between the sweep's
read and its commit, and Scope says what the sweep reports for it. Criterion (e) follows from that: a
condition per entry doubles the operations of a commit, so the commit needs a bound.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/write.rs:978-979` and `:991-1000`: **the sweep now silently deletes an expired entry whose key names no chunk, which the base kept when nothing else was swept.** The base committed only `if !reclaimed.is_empty()` (base `write.rs:941`). The patch drops that guard, pushes every expired key into the batch, and uses `parse_pending_key` only to build the answer. I ran both versions over an in-memory store at `now = 1000`:. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Reconcile the promised key ordering with conforming unordered stores — the production sweep returns `[2, 10, 1]` where its documented contract requires `[1, 10, 2]`, and the ordered fixtures conceal this case (`crates/core/src/write.rs:927`, `crates/core/src/write.rs:984`, `crates/traits/src/lib.rs:1442`; `pdca-reviewer-1298-work/ordering-probe.log:2`).; `crates/core/src/write.rs:927`: **the doc comment promises the reclaimed ids "in key order", and the code does not deliver that.** `MetadataStore::scan` says "Order is unspecified" (`crates/traits/src/lib.rs:1442-1443`). The sweep keeps whatever order the scan returned (`write.rs:968`, `:984`). Failing case: on a store backed by a `HashMap`, the shape of the double the sweep already runs over at `crates/core/tests/mutation_regressions.rs:34` and `:244`, six leases expired at `now` came back as `[2, 6, 1, 4, 3, 5]`. The same comment also says the sweep works "in any scan order" (`:961`). The brief asks for no order, so either drop ", in key order" or sort `expired` by key before batching. This confirms both blocking findings in the red `T4-batch-review` row; they are one defect.; `crates/custodian/tests/gc_revoked_lease_sweep.rs:480-504`: **the skip of a misspelled key is tested only for expired entries.** The doc comment says "any value under a key no writer spells" is skipped and reported (`write.rs:953`). So a store holding only a *live* lease at `pending:07` now makes the sweep return `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. I changed the sweep to check the key only when the entry is expired and unrevoked, and all 5 tests in this file still passed. Add a live and a revoked entry under a misspelled key to that test. The behaviour itself matches GC, which names such keys whatever their expiry (`crates/custodian/src/gc.rs`, `revoke_expired_leases`), so only the test is missing.; `crates/core/src/write.rs:989`: The newly documented key-order guarantee (`crates/core/src/write.rs:927`) is not enforced. `rows_under` preserves scan order (`crates/core/src/metadata/stored_value.rs:129`), and `MetadataStore::scan` explicitly leaves ordering unspecified (`crates/traits/src/lib.rs:1442`). A conforming scan returning `pending:2` before `pending:1` makes the sweep report `[2, 1]`. The new tests use ordered stores, so they miss this. Either sort expired leases by raw key before batching and test an unordered scan, or remove the unnecessary ordering promise. This is one defect, reported twice in the frozen T4 review.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior-art clearance across merged history and closed/rejected work — the brief records a search, but the supplied target has only a synthetic base commit and no search-result evidence to independently settle it (`brief.md:104`; `pdca-reviewer-1298-work/source-audit.log:7`).. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/core/src/write.rs:985-999`, tests at `crates/custodian/tests/gc_revoked_lease_sweep.rs:295` and `:340`: **no test covers a lost commit in a sweep that needs several commits.** The doc comment (`write.rs:943-944`) and the brief's Scope both say a changed entry "costs only itself" and every other expired lease of the call is still deleted and reported. Leg (d) has three leases, so one batch. Leg (e) has 501 leases and no conflict. The two are never combined. Failing case: I added `break;` after the lone-retry loop, so the sweep stops at the first batch that loses, leaves every later expired lease in place, and still answers `Ok`. All 5 tests in this file, the whole `wyrd-core` suite and both new DST legs (50 seeds) stayed green. Fix: renew or revoke one lease of the first batch in the read-to-commit gap of the large sweep, then assert that every other lease is gone and reported.; `crates/core/src/write.rs:919-924` and `:971`: **"the raw bytes the sweep read, never a re-encoding of them" is not tested.** Every ordinary lease in the new tests is written with `metadata::encode`, so its raw bytes and its re-encoding are identical. The decoder accepts other spellings on purpose, for a mixed-version fleet (`crates/core/src/metadata/pending.rs:48`). Failing case: I made `:971` keep `metadata::encode(&entry)` instead of `read`. The 5 tests and the whole `wyrd-core` suite stayed green. An expired `{"lease_expiry_millis":100,"written_by":"a later build"}` was then never swept and never reported, because its commit always answers `Conflict` and the sweep treats that as no fault. The shipped code sweeps it correctly. Fix: add one expired lease in such a spelling to a leg. This is the rubric's *Serialization identity* class, and it can go in the same change as the finding above.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — `crates/core/src/write.rs:973`, test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:582`: **no test covers a store fault on the one-at-a-time retry.** The doc comment says "A store error ends the call" (`write.rs:934`). The fault test fails commit 2 of a sweep with no conflict (`gc_revoked_lease_sweep.rs:586`), so it only reaches the whole-batch commit at `write.rs:967`. Failing case: I replaced the `?` at `:973` so that an `Err` counts as "not deleted". All 6 tests in this file, the `wyrd-core` and `wyrd-custodian` suites, and both new DST legs (50 seeds) stayed green. With three expired leases, one released in the read-to-commit gap and commit 3 failing, that version answers `Ok([3])` and leaves `pending:2` in place with no error. That is the silent success the rubric's *Absent or unsupported entries* class forbids. The shipped code answers `Err` in the same run, after 3 commits. Fix: add that case to the fault test. `Tap` already supports it: set `fault_on: Some(3)` over `Tap::with_gap`. This is a small test gap, not a behaviour defect.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
