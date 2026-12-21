# Result — issue 1248 / recovery-pages-inode-walk

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a gateway on a store merely too large to scan never starts. `metadata::
  high_water_marks` walks `inode:` with one `scan` (`crates/core/src/metadata/ops.rs:695`). That
  scan fails with `ScanCapExceeded` past `SCAN_CAP = 2^20` (`crates/traits/src/lib.rs:286`), so
  `Gateway::recover` (`crates/server/src/lib.rs:222-230`) fails.
- Success criterion: the NEW file `crates/server/tests/recovery_pages_past_scan_cap.rs`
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: `high_water_marks` walks `inode:` in bounded `scan_page` pages instead of one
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 99.1% — 115 of 116 instrumentable changed lines executed (floor 80%); 116 of 254 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.87s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1248: make gateway startup recovery page through `inode:` beyond the scan cap; one test correction and a patch-size decision remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance distinguishes startup success, the floor before allocation, damaged-row attribution, later-page faults and malformed continuations; `brief.md:14`, `brief.md:32`, `brief.md:39`. |
| C2 Reproduction (red pre-fix) | PASS | Independently compiled the new test against the supplied pre-fix base: all six assertions failed because recovery returned `ScanCapExceeded`; `pdca-reviewer-1248-runtime/red.log:262`, `pdca-reviewer-1248-runtime/red.log:312`. |
| C3 Change | PASS | The five changed files stay within the recovery walk, one core helper, regression tests and the living architecture description; no allocator protocol or persisted format changes; `crates/core/src/metadata/ops.rs:800`, `crates/core/src/metadata/paging.rs:36`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`. |
| C4 Verification (red→green) | PASS | Independent rerun gives six red→six green and four existing totality tests green; frozen full CI passes, while the independent full-CI attempt encounters the target copy's missing advisory gitlink, detailed below; `pdca-reviewer-1248-runtime/green.log:268`, `pdca-reviewer-1248-runtime/green.log:280`, `gate-logs/C4-ci.log:5986`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Strengthen the exactly-once test oracle — twelve rows, last key `inode:9` and floor 13 still permit a duplicate `inode:1` and missing `inode:2`, contrary to the standing rubric; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`, `AGENTS.md:190`. |
| T1 Structure | PASS | Core retains the narrow `MetadataStore` seam and a single page validator; concrete backend composition remains in the server test; `crates/core/src/metadata/paging.rs:36`, `crates/server/tests/recovery_pages_past_scan_cap.rs:172`. |
| T2 Shape | NEEDS-HUMAN | Approve a size-budget exception or require reduction — `patch.diff` is 44,038 bytes against the brief's under-30 KB budget, increasing the agreed review surface without adding functional scope; `brief.md:61`, `patch.diff:337`. |
| T3 Runtime | PASS | Real-redb runs cross the cap successfully; each injected later-page fault or contract breach stops after its second request and leaves the counter unset; page residency is bounded to 1,024 rows; `crates/server/tests/recovery_pages_past_scan_cap.rs:524`, `crates/core/src/metadata/ops.rs:839`. |
| T4 Contribution | FAIL | The frozen batch reports three copies of the same still-present test gap, with no recorded disposition; the rubric requires fixing or rejecting it with a reason; `gate-logs/T4-batch-review.log:13`, `AGENTS.md:221`. |
| T5 Judgment | PASS | Path-based merged-history and closed/rejected-work checks ran; the prior allocator-first restriction is met by the supplied target's occupied-id check and guarded claim; `crates/core/src/inode_alloc.rs:218`, `crates/core/src/inode_alloc.rs:314`; prior-art evidence below. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the restored startup behavior for intended large-store deployments — real-redb regressions establish functional behavior at reduced caps; operational fitness remains a sign-off decision; `brief.md:14`, `docs/design/architecture/m4-first-deployment-blueprint.md:225`. |

Source citations resolve in `$PDCA_TARGET`; bundle and rerun evidence paths resolve in the review directory. The supplied target is usable: the patch reverse-application check succeeds, the new tests compile on its base, and the prerequisite allocator is present. No source changes were made beyond temporarily stashing and restoring the supplied patch.

The builder-fixable concern is one weak assertion, not three separate defects. At `crates/server/tests/recovery_pages_past_scan_cap.rs:355`, the collected keys are checked only for length and final key. Replacing `inode:2` with a second `inode:1` preserves those checks, multiple pages and maximum id 12. The independent assertion witness confirms these predicates remain true while complete-sequence equality is false (`pdca-reviewer-1248-runtime/assertion-witness.log:2`). Compare the complete expected byte-ordered sequence for ids 1 through 12 against `read`. This witness tests the assertion's logic; it is not evidence that real redb returned a duplicate. The production walk itself removes the capped-scan cause, preserves key-before-value attribution and validates continuations before processing rows (`crates/core/src/metadata/ops.rs:804`, `crates/core/src/metadata/ops.rs:844`, `crates/core/src/metadata/paging.rs:43`). The capability-probe/load-time-guard smell-test does not fire.

Independent verification establishes the requested red→green:

- Base: local `e8e44fd2928f0bd904fb88ff1a5b46fab69c4b36`, labelled `pre-fix base 4565dba82fe24f00c95f094dd6ed9c28cf3f9660`. Stashed the tracked production/doc changes, kept the new regression test, and ran `cargo test --locked -p wyrd-server --test recovery_pages_past_scan_cap`: six assertion failures, exit 101 (`pdca-reviewer-1248-runtime/red.log:274`).
- Restored the patch and ran `cargo test --locked -p wyrd-server --test recovery_pages_past_scan_cap --test gateway_recover_totality`: six new and four existing tests passed, exit 0 (`pdca-reviewer-1248-runtime/green.log:260`). Cargo caches, build outputs and test temporary files were confined to the harness-owned review directory.
- Independently reran `cargo fmt --all -- --check`, `typos`, docs lint and docs rendering: all passed; rendering produced 100 pages and passed its link audit (`pdca-reviewer-1248-runtime/docs-render.log:2`). The brief's `typos` and `docs-renderer` dependencies were exercised, without substitutes.

The independent full-CI run has a target-copy caveat, not a confirmed patch defect. `cargo xtask ci` reaches a failure in the unchanged `xtask/tests/advisory_db.rs:67`: `.github/advisory-db` is absent from the synthetic target's Git index and HEAD. The same missing gitlink prevents the advisory database audit (`pdca-reviewer-1248-runtime/ci.log:4638`, `pdca-reviewer-1248-runtime/ci.log:4656`). The patch does not touch that path. The frozen original-worktree log explicitly shows the pinned database fetched and all dependency-wall checks passing (`gate-logs/C4-ci.log:5265`, `gate-logs/C4-ci.log:5291`, `gate-logs/C4-ci.log:5313`). The independent full-CI run finished with exit 1 and exactly these two failed checks; its remaining stages, including DST, completed without additional failed checks (`pdca-reviewer-1248-runtime/ci.log:5329`). It must not be described as wholly green.

The remaining frozen evidence supports only these claims:

- `C4-verify`: six green and six assertion-red tests, matching the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:67`).
- `C4-diff-cov`: 115/116 instrumentable changed lines executed, 99.1%; 138 changed lines were unscored, and existing core tests/co-located test lines contribute to the figure (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:977`). This is not exhaustive semantic coverage.
- `host-tikv`: both specified feature-enabled Clippy invocations completed; this establishes compilation, not a live-service run (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- `T4-contribution`: **N/A** — contribution artifacts are absent by design; their substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`).
- `C5-mutants`: pending for the settled round, not a completed green or a claim that no mutants survive (`check-gates.json:69`).

Prior-art checks covered all five affected paths in main's commit history and closed-PR searches; results are saved in `pdca-reviewer-1248-runtime/prior-art.json`. They found the metadata module split, merged recovery-totality work [PR #689](https://github.com/getwyrd/wyrd/pull/689), and [closed PR #647](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), whose affected-file list includes `crates/core/src/metadata.rs`. The two new paths had no main-history or closed-PR search matches. The maintainer's [#652 re-plan](https://github.com/getwyrd/wyrd/issues/652#issuecomment-5176758746) explicitly rejected premature paging because its non-snapshot floor required allocator safety first. That prerequisite is present in the supplied target; this patch leaves the allocator and the separate custodian helper unchanged. The prior [#687 DST exception discussion](https://github.com/getwyrd/wyrd/issues/687#issuecomment-5194474817) concerns allocator-protocol changes, which this diff does not make.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1248 (recovery pages `inode:`)

**Verdict:** the fix itself holds up. I could not find an input that makes the paged walk loop, skip a stable key, refuse a legal page, or wrap a store fault. The weak spot is the test that is supposed to prove the walk counts every page: it does not prove that.

**What I re-ran.** I copied the target into scratch and built it there.
- GREEN: `cargo test -p wyrd-server --test recovery_pages_past_scan_cap` passed 6 of 6 on the patched tree.
- RED: I reverted `crates/core/src/metadata.rs` and `crates/core/src/metadata/ops.rs` to the base and kept the test. All 6 tests failed, and every failure was `ScanCapExceeded` ("interim per-listing cap of 4/5 keys"). That matches `gate-logs/C4-verify.log` and the brief's falsifiability claim. The red→green evidence is genuine, and the tests drive the production `Gateway::recover` path, not a copy of it.

## Findings

- NEEDS-HUMAN [impl] — **The floor check does not show that ids on later pages reach the mark. A mutant that drops them passes every test.** The brief calls (A)'s `meta:next_inode` read "the binding check of the walk". Under `CAP = 4` (`crates/server/tests/recovery_pages_past_scan_cap.rs:67`) the pages are `[1,10,11,12] [2,3,4,5] [6,7,8,9] []`, so the highest id (12, `:63`) is always on the **first** page. Concrete failing case: I changed `crates/core/src/metadata/ops.rs:813-815` to `if after.is_none() { max_inode = max_inode.max(id); }`. That walk still fetches every page but ignores every id after page 1. All 6 new tests passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The floor is still 13, (B)'s audit events still fire (attribution runs before the fold), and the "several pages" and `read.len() == 12` checks (`:355-364`) pass. Those checks count what the `Recorded` wrapper *handed out* (`:286`, `:308`), not what the walk folded into the mark. For the same reason, the T4 gate's blocking fix (compare the full key sequence at `:361`) is needed but does **not** close this gap. cargo-mutants (C5, deferred) will not generate this mutant either. Fix: run (A) under a cap that puts 12 off page 1. For example, `CAP = 3` gives `[1,10,11] [12,2,3] [4,5,6] [7,8,9]`, and the last key is still `inode:9`. Or add a fixture whose highest id sorts onto a later page. (B) can keep `CAP = 4` for its boundary layout.

- NEEDS-HUMAN [impl] — **The page check only looks at the last row, but the walk's doc says it refuses "rows that do not move past the cursor".** `contract_breach` (`crates/core/src/metadata/paging.rs:79`, `:86-87`) checks `page.last()` against `after` and against `next`, and nothing else. In scratch I added unit cases, and `contract_breach` returned `None` (page accepted) for each of these, with `after = p:2`:
  - `[p:1, p:3]` with `next = p:3` (a row behind the cursor, re-yielded);
  - `[p:5, p:3]` with `next = p:3` (rows out of byte order);
  - `[p:3, zz]` with `next = zz` (a row outside the prefix).

  The walk still ends: the cursor strictly increases, which is what the brief asked for. But `crates/core/src/metadata/ops.rs:773-776` states the walk refuses "rows that do not move past the cursor". The loop comment at `ops.rs:817-818` ("resumes strictly past every row it just read") is false for the out-of-order page. On such a store, a damaged `inode:1` re-yielded behind the cursor is attributed twice. That breaks "At most one event per row" (`ops.rs:843`) and the one-repair-obligation-per-row rule. A foreign key like `zz` is attributed as an `inode:` row. Smallest fix: reword both comments to say "a last row that does not move past the cursor". The stronger fix is an O(n) check that the rows are strictly ascending, carry the prefix, and that the first row is past `after`.

- **Minor, not a blocker.** D2's red run against the custodian-style check works, but it is expensive. I disabled the `next == last` clause (`paging.rs:87`), which makes the check equivalent to `gc.rs:2277-2280`. D2 then failed correctly at the 60 s `RECOVER_BUDGET` (`recovery_pages_past_scan_cap.rs:76`), but peak RSS (resident memory) reached about 2.2 GB in a debug build. The reason: the looping walk writes two `warn` lines per pass into an unbounded `Capture` (`:87`), and the stuck worker thread keeps writing after the test panics. Child-3's test caps its capture for exactly this reason (`crates/server/tests/inode_allocator_safety.rs:60`). On a faster or smaller CI runner this could OOM (run out of memory) rather than fail cleanly. It still goes red, so this is a robustness nit.

## Tried and could not refute

- **Would the stricter `next == last` check refuse a legal page?** No. All three production backends derive `next` with `page_cursor`, which gives `Some(last)` or `None`: redb `crates/metadata-redb/src/lib.rs:294`, FDB `crates/metadata-fdb/src/lib.rs:1934`, TiKV `crates/metadata-tikv/src/lib.rs:1353`.
- **Does the error from (C) get wrapped on the way out?** No. `paging.rs` passes `scan_page`'s error up with a plain `?`, and `Gateway::recover` (`crates/server/src/lib.rs:223-230`) adds nothing. The downcast to `InjectedFault` is a real identity check.
- **Is the fix incomplete because startup scans something else?** No. `recover` only runs `high_water_marks` and `seed_floor`, and `serve_s3` calls nothing else at startup that scans (`crates/server/src/cli/s3_role.rs:458`).
- **Regression with `with_scan_cap(0)`?** An empty store would now get `ZeroPageLimit` where the old `scan` returned an empty list. But `with_scan_cap` is only called from tests, so production can't hit this.
- **Can paging without a snapshot rewind the counter or cause a collision?** No. `seed_floor` only raises the counter (`crates/core/src/inode_alloc.rs:370`), and child-3's `a_put_commits_after_the_counter_is_lowered_to_a_live_id` covers what a low floor leads to.
- **Do D1–D3 really tell a refusal apart from a loop?** Yes. `pages == 2` plus the timeout does that, and D2 really does catch the custodian-style check (shown above).
- **Diff coverage:** the one missed line, `paging.rs:49`, is only the text of a refusal on the first page. Not raised.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/recovery_pages_past_scan_cap.rs:361`: The assertion claiming that recovery reads every record exactly once checks only `read.len() == 12`. Repeating one healthy key and omitting another can preserve that count, the highest id (`12`), and the last key (`inode:9`), so the remaining assertions still pass. Compare the flattened keys against the complete byte-sorted sequence of `inode_key(1..=12)` to verify identity and multiplicity, as the rubric requires. The frozen batch review reports this same gap three times; it is one finding.

No additional production-correctness or reuse/simplification/efficiency findings. Reviewed the target source and frozen gate evidence; no tests were rerun. The recorded CI, six red-to-green regressions, and existing recovery-totality tests pass.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and audit/event log; boundary: gateway (L1) → zonal metadata store (L4), per threat-model §14.1–§14.2.

No security findings or weakened defences identified in this diff.

- Recovery checks page size, forward progress, continuation identity and empty-page termination before processing rows; store errors propagate without seeding a partial floor (`crates/core/src/metadata/paging.rs:43`, `crates/core/src/metadata/ops.rs:804`). This improves recovery availability without weakening the metadata boundary (§14.2; §14.4 Denial of service).
- Paging can miss concurrent insertions, but the recovered floor remains a hint: the allocator still requires inode absence atomically when claiming an id (`crates/core/src/inode_alloc.rs:218`). Damaged records retain key-first attribution (`crates/core/src/metadata/ops.rs:844`). No regression found against §14.5 “A name's id issued again under a read or write of that name” or §14.1 audit integrity. The changed recovery behavior is documented (`docs/design/architecture/m4-first-deployment-blueprint.md:224`); no threat-model update is needed.
- The new refusal tests assert error identity, no processing of invalid-page rows, and no seeded counter (`crates/server/tests/recovery_pages_past_scan_cap.rs:524`). They supplement the existing §14.7 name-reuse coverage; no missing security abuse-case test identified for this change.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` records passing paging, recovery-totality and name-binding tests; `gate-logs/C4-verify.log` records all six new tests failing before the fix and passing afterward. This advisory does not override the separate T4 review-gate failure.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Strengthen the exactly-once test oracle — twelve rows, last key `inode:9` and floor 13 still permit a duplicate `inode:1` and missing `inode:2`, contrary to the standing rubric; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`, `AGENTS.md:190`.
- [ ] T2 Shape — Approve a size-budget exception or require reduction — `patch.diff` is 44,038 bytes against the brief's under-30 KB budget, increasing the agreed review surface without adding functional scope; `brief.md:61`, `patch.diff:337`.
- [ ] Validation — fitness-to-purpose — Approve the restored startup behavior for intended large-store deployments — real-redb regressions establish functional behavior at reduced caps; operational fitness remains a sign-off decision; `brief.md:14`, `docs/design/architecture/m4-first-deployment-blueprint.md:225`.
- [ ] **The floor check does not show that ids on later pages reach the mark. A mutant that drops them passes every test.** The brief calls (A)'s `meta:next_inode` read "the binding check of the walk". Under `CAP = 4` (`crates/server/tests/recovery_pages_past_scan_cap.rs:67`) the pages are `[1,10,11,12] [2,3,4,5] [6,7,8,9] []`, so the highest id (12, `:63`) is always on the **first** page. Concrete failing case: I changed `crates/core/src/metadata/ops.rs:813-815` to `if after.is_none() { max_inode = max_inode.max(id); }`. That walk still fetches every page but ignores every id after page 1. All 6 new tests passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The floor is still 13, (B)'s audit events still fire (attribution runs before the fold), and the "several pages" and `read.len() == 12` checks (`:355-364`) pass. Those checks count what the `Recorded` wrapper *handed out* (`:286`, `:308`), not what the walk folded into the mark. For the same reason, the T4 gate's blocking fix (compare the full key sequence at `:361`) is needed but does **not** close this gap. cargo-mutants (C5, deferred) will not generate this mutant either. Fix: run (A) under a cap that puts 12 off page 1. For example, `CAP = 3` gives `[1,10,11] [12,2,3] [4,5,6] [7,8,9]`, and the last key is still `inode:9`. Or add a fixture whose highest id sorts onto a later page. (B) can keep `CAP = 4` for its boundary layout.
- [ ] **The page check only looks at the last row, but the walk's doc says it refuses "rows that do not move past the cursor".** `contract_breach` (`crates/core/src/metadata/paging.rs:79`, `:86-87`) checks `page.last()` against `after` and against `next`, and nothing else. In scratch I added unit cases, and `contract_breach` returned `None` (page accepted) for each of these, with `after = p:2`:
- [ ] `crates/server/tests/recovery_pages_past_scan_cap.rs:361`: The assertion claiming that recovery reads every record exactly once checks only `read.len() == 12`. Repeating one healthy key and omitting another can preserve that count, the highest id (`12`), and the last key (`inode:9`), so the remaining assertions still pass. Compare the flattened keys against the complete byte-sorted sequence of `inode_key(1..=12)` to verify identity and multiplicity, as the rubric requires. The frozen batch review reports this same gap three times; it is one finding.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- [ ] **The allocation assertion can hide an incorrect recovered floor.** `brief.md:19–24` deletes the counter and uses the next allocation to prove the numeric maximum was recovered, but `brief.md:44–46` explicitly requires child-3's allocator to skip occupied ids. A permitted fixture containing ids 1 through 12 has numeric maximum 12 and byte-order final id 9. A faulty walk that assigns each parsed id instead of taking the maximum would seed 10; the promised allocator could then skip occupied ids 10–12 and return 13, passing (A), including its byte-order precaution. The current maximum calculation is `crates/core/src/metadata/ops.rs:714`; recovery passes its successor to the seeder at `crates/server/src/lib.rs:229`. Revise (A) and (B) to read and assert `meta:next_inode == highest_stored_id + 1` immediately after recovery, before allocation, on the quiescent fixture. Keep the allocation assertion as an additional check.
- [ ] **The prescribed page-check model does not enforce (D)'s continuation-cursor guarantee.** `brief.md:31–34` requires rejection of a cursor that fails to advance, while `brief.md:53–54` directs Do to model the check on the custodian helper. At `crates/custodian/src/gc.rs:2277–2280`, a nonempty page is accepted based on its last row being greater than `after`; the helper returns `next` unchecked at line 2291. For example, `after = inode:2`, a page ending at `inode:3`, and `next = inode:2` passes that check and can repeat indefinitely. The actual contract requires `Some(last key returned)` (`crates/traits/src/lib.rs:1387–1389`). Revise the brief to require validating the returned continuation itself, including its agreement with the last row and advancement beyond `after`, and explicitly test a forward-moving row paired with a stalled cursor, separately from an oversized page. This can stay within the new core helper; changing the custodian remains out of scope.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Strengthen the exactly-once test oracle — twelve rows, last key `inode:9` and floor 13 still permit a duplicate `inode:1` and missing `inode:2`, contrary to the standing rubric; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`, `AGENTS.md:190`.; T2 Shape — Approve a size-budget exception or require reduction — `patch.diff` is 44,038 bytes against the brief's under-30 KB budget, increasing the agreed review surface without adding functional scope; `brief.md:61`, `patch.diff:337`.; **The floor check does not show that ids on later pages reach the mark. A mutant that drops them passes every test.** The brief calls (A)'s `meta:next_inode` read "the binding check of the walk". Under `CAP = 4` (`crates/server/tests/recovery_pages_past_scan_cap.rs:67`) the pages are `[1,10,11,12] [2,3,4,5] [6,7,8,9] []`, so the highest id (12, `:63`) is always on the **first** page. Concrete failing case: I changed `crates/core/src/metadata/ops.rs:813-815` to `if after.is_none() { max_inode = max_inode.max(id); }`. That walk still fetches every page but ignores every id after page 1. All 6 new tests passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The floor is still 13, (B)'s audit events still fire (attribution runs before the fold), and the "several pages" and `read.len() == 12` checks (`:355-364`) pass. Those checks count what the `Recorded` wrapper *handed out* (`:286`, `:308`), not what the walk folded into the mark. For the same reason, the T4 gate's blocking fix (compare the full key sequence at `:361`) is needed but does **not** close this gap. cargo-mutants (C5, deferred) will not generate this mutant either. Fix: run (A) under a cap that puts 12 off page 1. For example, `CAP = 3` gives `[1,10,11] [12,2,3] [4,5,6] [7,8,9]`, and the last key is still `inode:9`. Or add a fixture whose highest id sorts onto a later page. (B) can keep `CAP = 4` for its boundary layout.; **The page check only looks at the last row, but the walk's doc says it refuses "rows that do not move past the cursor".** `contract_breach` (`crates/core/src/metadata/paging.rs:79`, `:86-87`) checks `page.last()` against `after` and against `next`, and nothing else. In scratch I added unit cases, and `contract_breach` returned `None` (page accepted) for each of these, with `after = p:2`:; `crates/server/tests/recovery_pages_past_scan_cap.rs:361`: The assertion claiming that recovery reads every record exactly once checks only `read.len() == 12`. Repeating one healthy key and omitting another can preserve that count, the highest id (`12`), and the last key (`inode:9`), so the remaining assertions still pass. Compare the flattened keys against the complete byte-sorted sequence of `inode_key(1..=12)` to verify identity and multiplicity, as the rubric requires. The frozen batch review reports this same gap three times; it is one finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
