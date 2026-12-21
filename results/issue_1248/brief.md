# core: recovery reads inode: in pages (687.4)

> Do reads ONLY this file. Last of four children of #687, split at Plan round 2 on 2026-12-17.
> Builds on child-3: the allocator no longer hands out an occupied id, so the recovered floor is
> a starting point, not a safety property. Line numbers are getwyrd/wyrd @ `origin/main`
> `41ef9cf`; re-locate them on your base.

- **Slug:** recovery-pages-inode-walk
- **Track:** alpha
- **Defect:** a gateway on a store merely too large to scan never starts. `metadata::
  high_water_marks` walks `inode:` with one `scan` (`crates/core/src/metadata/ops.rs:695`). That
  scan fails with `ScanCapExceeded` past `SCAN_CAP = 2^20` (`crates/traits/src/lib.rs:286`), so
  `Gateway::recover` (`crates/server/src/lib.rs:222-230`) fails.
- **Success criterion:** the NEW file `crates/server/tests/recovery_pages_past_scan_cap.rs`
  passes, driving only API public on `origin/main` (`Gateway::{new, recover}`,
  `wyrd_server::cli::alloc_inode`, `RedbMetadataStore` incl. `with_scan_cap`). The store is a
  real redb store opened with `with_scan_cap(k)` (or a wrapper around one) holding more than `k`
  committed `inode:` records, so `scan(b"inode:")` answers `ScanCapExceeded` while `scan_page`
  works and the walk spans several pages. **`meta:next_inode` is deleted before recovery** in
  every leg (a counter left above the records would make the floor check pass whatever the walk
  did). Use inode ids whose decimal order differs from their byte order, since pages arrive in
  byte order and `inode_key` is `inode:{id}` in decimal (`crates/core/src/metadata.rs:57`): at
  least the ids 1 through 12, so the last key in byte order is `inode:9` while the highest id
  is 12, and ids 10–12 sit above that wrong floor.
  - **(A)** `Gateway::recover()` returns `Ok(())`. **Then, before any allocation**, read
    `meta:next_inode` from the quiescent store and assert it parses to exactly (highest stored
    inode id + 1), the floor an uncapped store seeds (`crates/server/src/lib.rs:229` passes the
    mark's successor to the seeder). This is the binding check of the walk: the allocation
    alone cannot show it, because child-3's allocator skips occupied ids, so a walk that kept
    the last parsed id (9 → floor 10) would still see the next allocation return 13. After that,
    as an additional check, the next `alloc_inode` returns that same value.
  - **(B)** Damaged `inode:` rows that fall on a page boundary are attributed on the audit seam
    and skipped, as #652's totality rules require (key before value), and (A)'s floor still
    holds, checked the same way: `meta:next_inode` read right after recovery, before any
    allocation.
  - **(C)** A store fault injected on a later page (a wrapper's `scan_page` answers an error
    after the first page) propagates from `recover` as **that** error. Assert the error's
    identity, not merely `Err`: `ScanCapExceeded` does not satisfy this leg.
  - **(D)** A page that breaks `scan_page`'s contract makes `recover` return an error naming
    the broken page, within a fixed test timeout, never an accepted page or a loop. Again assert
    the error, not merely `Err`. Separate cases, each its own wrapper: **(D1)** a page with more
    rows than the limit asked for; **(D2)** a page whose rows move forward but whose returned
    cursor stalls: called with `after = inode:2`, it answers rows ending at `inode:3` and
    `next = inode:2`, so its last row passes a "last row > after" check while the walk would
    repeat forever; **(D3)** an empty page with `next = Some(..)`.

  #652's `crates/server/tests/gateway_recover_totality.rs` stays green.
- **Falsifiability:** assertion-red, in-process. On the base (main + children 1–3) `recover`
  returns `ScanCapExceeded` before reading a row: (A) and (B) fail on `Err`, and (C) and (D) fail
  because the error is `ScanCapExceeded`, not the injected fault or a page-contract error. Record
  the base commit and RED counts in `build-notes.md`.
- **Invariant to restore:** recovery reads `inode:` in bounded pages, and the floor it derives is
  a starting point, not a safety property (parent invariant (v)).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 4. Depends on child-3, and through it on child-1 and child-2. A paged
  floor can land below a live id (`scan_page` gives no snapshot, `crates/traits/src/lib.rs:1061`).
  That is harmless only because child-3's allocator skips occupied ids.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** small: one walk, one core page check, docs, one new test file. Under 30 KB.
- **Scope:** `high_water_marks` walks `inode:` in bounded `scan_page` pages instead of one
  `scan`. It keeps #652's totality rules: key before value, damaged rows attributed and skipped,
  a store fault propagates. The page sanity check is written once, in core. The custodian's
  `checked_page` (`crates/custodian/src/gc.rs:2255-2292`) is the model for its shape and error
  text, but **not** for what it checks: it judges a non-empty page only by its last row being
  past `after` and hands `next` back unchecked (`gc.rs:2277-2280`, `:2291`), so it accepts
  (D2). The core check validates the continuation itself against the contract
  (`crates/traits/src/lib.rs:1387-1389`, clause 3): the page holds at most `limit` rows; a
  non-empty page's last key is past `after`, and its `next` is `None` or exactly
  `Some(last key returned)`; an empty page's `next` is `None`. The walk continues from `next`
  only after that check. Fixing the custodian's helper stays out of scope. The function's doc
  (`ops.rs:666-693`) states why a key missed by paging is now harmless, citing child-3's
  allocator. Update the recovery sentence of
  `docs/design/architecture/m4-first-deployment-blueprint.md` (`:219-223`).
  / out of scope: moving the custodian onto the core check, or the other ad-hoc page loops
  (`resolve.rs:240`, `multipart/complete.rs:1253`, `staged_publication.rs:1131`); the allocator;
  everything #652 shipped.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases. If the invariant cannot be met without either, stop, say so in `build-notes.md`, and
  return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), wrap a redb store so `scan` answers
  `ScanCapExceeded`, and call `Gateway::recover()`: it returns that error.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/recovery_pages_past_scan_cap.rs` (new)
- **Citations expected:** cite `path:line` on the target branch for every change. Peer
  callsites: `checked_page` (`gc.rs:2261`); the paging loop in `resolve.rs:240`.
- **Prior-art check (triage cycles):** parent #687 (bundle `results/issue_687/`; siblings
  #1245 child-1, #1246 child-2, #1247 child-3, per `split-lineage.json`). #652 v5–v7 paged this walk before
  the allocator was safe, and that is why they were rejected. Round 1's leg 6 and its paged walk
  (`results/issue_687/iteration-v1/patch.diff`, `ops.rs`) drew no finding of their own: the
  review passed "recovery retains bounded page validation" (`iteration-v1/check-review.md:11`),
  and the adversary found no input that breaks its page check
  (`iteration-v1/check-advisory-adversary.md:9`). That check had the same gap as the custodian's
  (finding 2 of this plan review), so do not copy it unchanged.
- **Disposition hint:** likely-fix
- **Depends on:** 1247

Plan-review response: both findings accepted and the brief revised: (A) and (B) now read `meta:next_inode` straight after recovery and before any allocation, on an id 1–12 fixture where byte order puts `inode:9` last, so a walk that keeps the last parsed id fails; the core page check must validate `next` itself (`None` or exactly the last key returned, per `traits/src/lib.rs:1387-1389`) and not just copy `checked_page`, and (D) is split into an oversized page (D1), rows that move forward with a stalled cursor (D2), and an empty page with `next = Some` (D3). The round-1 paging evidence is now cited by file:line.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Strengthen the exactly-once test oracle — twelve rows, last key `inode:9` and floor 13 still permit a duplicate `inode:1` and missing `inode:2`, contrary to the standing rubric; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`, `AGENTS.md:190`.; T2 Shape — Approve a size-budget exception or require reduction — `patch.diff` is 44,038 bytes against the brief's under-30 KB budget, increasing the agreed review surface without adding functional scope; `brief.md:61`, `patch.diff:337`.; **The floor check does not show that ids on later pages reach the mark. A mutant that drops them passes every test.** The brief calls (A)'s `meta:next_inode` read "the binding check of the walk". Under `CAP = 4` (`crates/server/tests/recovery_pages_past_scan_cap.rs:67`) the pages are `[1,10,11,12] [2,3,4,5] [6,7,8,9] []`, so the highest id (12, `:63`) is always on the **first** page. Concrete failing case: I changed `crates/core/src/metadata/ops.rs:813-815` to `if after.is_none() { max_inode = max_inode.max(id); }`. That walk still fetches every page but ignores every id after page 1. All 6 new tests passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The floor is still 13, (B)'s audit events still fire (attribution runs before the fold), and the "several pages" and `read.len() == 12` checks (`:355-364`) pass. Those checks count what the `Recorded` wrapper *handed out* (`:286`, `:308`), not what the walk folded into the mark. For the same reason, the T4 gate's blocking fix (compare the full key sequence at `:361`) is needed but does **not** close this gap. cargo-mutants (C5, deferred) will not generate this mutant either. Fix: run (A) under a cap that puts 12 off page 1. For example, `CAP = 3` gives `[1,10,11] [12,2,3] [4,5,6] [7,8,9]`, and the last key is still `inode:9`. Or add a fixture whose highest id sorts onto a later page. (B) can keep `CAP = 4` for its boundary layout.; **The page check only looks at the last row, but the walk's doc says it refuses "rows that do not move past the cursor".** `contract_breach` (`crates/core/src/metadata/paging.rs:79`, `:86-87`) checks `page.last()` against `after` and against `next`, and nothing else. In scratch I added unit cases, and `contract_breach` returned `None` (page accepted) for each of these, with `after = p:2`:; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`: The assertion claiming that recovery reads every record exactly once checks only `read.len() == 12`. Repeating one healthy key and omitting another can preserve that count, the highest id (`12`), and the last key (`inode:9`), so the remaining assertions still pass. Compare the flattened keys against the complete byte-sorted sequence of `inode_key(1..=12)` to verify identity and multiplicity, as the rubric requires. The frozen batch review reports this same gap three times; it is one finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — **A walk that skips the rows of the final page passes every test.** I added one line before `crates/core/src/metadata/ops.rs:810`: `let page = if after.is_some() && next.is_none() { Vec::new() } else { page };`. This walk fetches the last page, which has `next = None`, and then reads none of its rows. This is a common paging bug: the loop breaks on `next == None` before it handles the page it just got. All 6 tests in `recovery_pages_past_scan_cap.rs` still passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The reasons:. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by affected file path across merged history and closed/rejected work — this artifact-only target exposes one synthetic commit and no historical review records, so the brief's lineage cannot establish that check; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:8`, `brief.md:88`.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
