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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 99.1% — 107 of 108 instrumentable changed lines executed (floor 80%); 108 of 179 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.53s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1248: let gateway recovery start beyond the inode scan cap by paging, while preserving the recovered allocator floor, damage attribution, and store-error propagation.

No implementation defect found. The independent rerun reproduced six assertion failures before the fix and six passes after restoration. Prior-art confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Startup availability, the exact pre-allocation floor, boundary damage, fault identity, and malformed-page refusal have explicit falsifiable criteria; `brief.md:12`, `brief.md:26`, `brief.md:34`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production fix while retaining the regression test produced six assertion failures caused by `ScanCapExceeded`, not compilation failure; `reviewer-red-green.log:271`, `reviewer-red-green.log:317`. |
| C3 Change | PASS | The change stays within the approved recovery walk, core page check, regression tests, and living architecture documentation; no allocator, persisted-schema, or write-phase changes; `crates/core/src/metadata/ops.rs:800`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`. |
| C4 Verification (red→green) | PASS | Restoring the fix turned the same six tests green; all four existing recovery-totality tests and both targeted core tests also passed independently; `reviewer-red-green.log:354`, `reviewer-green.log:268`, `reviewer-core-checks.log:98`, `reviewer-core-checks.log:108`. |
| C5 Causal adequacy | PASS | The cap-limited scan is removed rather than guarded; the later-page maximum, exact key sequence, and key-before-value floor now distinguish the previously missed regressions; `crates/core/src/metadata/ops.rs:800`, `crates/core/src/metadata/ops.rs:831`, `crates/server/tests/recovery_pages_past_scan_cap.rs:298`, `crates/server/tests/recovery_pages_past_scan_cap.rs:319`. |
| T1 Structure | PASS | Page validation stays behind the existing metadata trait in core, preserving dependency direction and avoiding backend coupling; `crates/core/src/metadata.rs:31`, `crates/core/src/metadata/paging.rs:26`. |
| T2 Shape | PASS | The five-file, 29,737-byte patch meets the under-30 KB budget and retains the agreed scope; formatting and whitespace checks passed; `brief.md:61`, `reviewer-context.log:2`, `reviewer-scanners.log:1`, `reviewer-scanners.log:5`. |
| T3 Runtime | PASS | A page is checked before row processing; bounds, ordering, prefix membership, and continuation prevent malformed-page repetition, while store errors retain their identity; `crates/core/src/metadata/paging.rs:33`, `crates/core/src/metadata/paging.rs:55`, `crates/core/src/metadata/paging.rs:78`, `crates/server/tests/recovery_pages_past_scan_cap.rs:384`. |
| T4 Contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish, so this is not an outstanding approval or a claimed green; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm prior-art review by affected file across merged and closed/rejected work — the available snapshot has one base commit and no remotes, and the brief's historical references do not establish that full search; `reviewer-context.log:6`, `reviewer-context.log:11`, `brief.md:88`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept paged recovery with an advisory allocator floor for the intended deployment — concurrent inserts can be missed, so safety depends on the existing occupied-id check rather than a snapshot; `crates/core/src/metadata/ops.rs:736`, `crates/core/src/inode_alloc.rs:215`, `crates/core/src/inode_alloc.rs:218`. |

Source citations above were checked in `$PDCA_TARGET`, the supplied disposable snapshot. Evidence-log and brief citations are relative to this review directory. Its base is `c225bef7f04906b49cff4b2d7b348d08f337917e`, representing upstream base `4565dba82fe24f00c95f094dd6ed9c28cf3f9660`; the prerequisite allocator is present. Reverse application checks succeed, the patch is restored, and no stash remains (`reviewer-context.log:4`, `reviewer-context.log:21`, `reviewer-scanners.log:3`). No stale-target or missing-tool caveat was encountered.

Independent verification supports the behavior under review:

- **Real reproduction:** `cargo test --offline --locked -p wyrd-server --test recovery_pages_past_scan_cap` failed all six tests with the tracked production fix stashed, then passed all six after `git stash pop`. The new paging module was unreferenced during the red leg. Both runs compiled successfully; the failures identify the old capped scan (`reviewer-red-green.log:4`, `reviewer-red-green.log:277`, `reviewer-red-green.log:338`).
- **Regression coverage:** the four `gateway_recover_totality` tests, the page-contract unit test, and the existing core totality test passed. The revised fixture places inode 12 on page two at cap 3; its exact page sequence checks identity and multiplicity. The damaged-row case independently checks the floor before allocation and all four audit identities (`crates/server/tests/recovery_pages_past_scan_cap.rs:303`, `crates/server/tests/recovery_pages_past_scan_cap.rs:329`, `crates/server/tests/recovery_pages_past_scan_cap.rs:340`).
- **Validators:** independent formatting, spelling, docs lint, the 100-page render/link audit, the statics scanner, conformance vectors, and targeted core/server Clippy with warnings denied all passed (`reviewer-scanners.log:5`, `reviewer-scanners.log:7`, `reviewer-scanners.log:9`, `reviewer-scanners.log:12`, `reviewer-core-checks.log:111`, `reviewer-core-checks.log:116`, `reviewer-core-checks.log:119`). The brief's `typos` and docs-renderer dependencies were exercised, not substituted.

The remaining gate verdicts rely on the supplied frozen logs, not a claim that the instance-scoped wrappers were rerun here:

- **C4-ci — PASS:** captured output includes formatting, Clippy, build, tests, dependency checks, conformance, statics, and DST, ending with all checks passed (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5260`, `gate-logs/C4-ci.log:5314`, `gate-logs/C4-ci.log:5986`).
- **C4-verify — PASS:** its six assertion-red/six-green result agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:67`).
- **C4-diff-cov — PASS:** 107/108 instrumentable changed lines executed, 99.1%; 71 changed lines were unscored and the initial-page error-context branch was missed. This is coverage evidence, not proof of every behavior (`gate-logs/C4-diff-cov.log:977`, `gate-logs/C4-diff-cov.log:990`).
- **T4-batch-review — PASS; host-tikv — PASS:** the frozen review reports three clean passes; the feature gate records successful TiKV and server Clippy compilation. It does not claim a live TiKV recovery run (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:3`, `gate-logs/host-tikv.log:213`).
- **C5-mutants — pending, not verified:** the configured mutation run is scheduled for the settled round; no mutation result is claimed here (`check-gates.json:69`). **T4-contribution — N/A:** the publish-time audit remains required (`gate-logs/T4-contribution.log:10`).

The prior-art investigation queried all five affected paths and returned only the synthesized base commit; it cannot establish merged or closed/rejected history. The supplied brief does identify the rejected #652 paging attempts and #687 lineage, but their underlying historical evidence is not in this bundle (`reviewer-context.log:11`, `brief.md:88`). This is the T5 decision above, not a patch defect. The standing rubric was applied; no additional `INTEGRATION.md` was present in the supplied target (`reviewer-context.log:23`).
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1248 (recovery reads `inode:` in pages)

Verdict: the production fix holds up. I could not break `high_water_marks` or `checked_page`. One test gap remains, and it is the same kind of gap round 1 flagged: the tests do not prove that the walk reads the rows of the **last** page of a multi-page walk.

## Finding

- NEEDS-HUMAN [impl] — **A walk that skips the rows of the final page passes every test.** I added one line before `crates/core/src/metadata/ops.rs:810`: `let page = if after.is_some() && next.is_none() { Vec::new() } else { page };`. This walk fetches the last page, which has `next = None`, and then reads none of its rows. This is a common paging bug: the loop breaks on `next == None` before it handles the page it just got. All 6 tests in `recovery_pages_past_scan_cap.rs` still passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The reasons:
  - In (A), the last page is empty (`crates/server/tests/recovery_pages_past_scan_cap.rs:308`, where 12 rows at cap 3 end on a full page).
  - In (B), the last page is `[9]` (`:329`). That row is healthy and is not the highest id, so neither the floor nor the audit list depends on it.
  - The page check at `:308-312` compares what the `Paged` wrapper *handed out*, not what the walk *read*. So the test's claim that "recovery reads every record exactly once" (`:299`, `:311`) is not what the test shows.

  In production, such a walk would silently skip up to 1,023 rows. A damaged row there would never be attributed, which breaks #652's totality and the rubric's "never silent skip" rule. If the highest id's key sorts last (e.g. ids 1–99, where `inode:99` is both last and highest), the mark would also drop.

  **Fix, which I checked:** in (B), also damage `inode:9` after `:325` with `write_raw(&db, &inode_key(9), UNDECODABLE)`, and add `["undecodable-inode-record", "inode:9"]` to the expected audit list. With that change, the mutant fails (B) and the patched code passes it.

## Refutation attempts that failed

- **Red→green evidence.** I copied the target to scratch and ran `cargo test -p wyrd-server --test recovery_pages_past_scan_cap`. With the patch: 6/6 pass. With `ops.rs` and `metadata.rs` taken from `HEAD`, `paging.rs` removed, and the test kept: 6/6 fail. (A) and (B) fail on `ScanCapExceeded` at `:306`/`:328`, and (C)/(D) fail on the "not one scan's error" assertion. This matches `gate-logs/C4-verify.log`. The test runs the real path, `Gateway::recover` → `high_water_marks` → `paging::checked_page`, over a real redb store. `Paged` forwards every page except the one deliberately broken, so nothing in production is mocked out.
- **Cursor check.** I made `contract_breach` accept any `next` (`crates/core/src/metadata/paging.rs:79`). (D2) and (D3) then fail, but only by hitting the 60 s `RECOVER_BUDGET` (`:40`). So the legs do separate a last-row-only check (the custodian's style) from the real one. The round-1 mutant that folds only page 1 is now caught by (A): at cap 3, id 12 is on page 2 (`:308`). That case I checked by reasoning, not by running it.
- **Could the stricter check refuse a valid page and block startup?** No. redb, FDB, TiKV and the testkit double all build `next` with the shared `page_cursor` (`crates/traits/src/lib.rs:562`). That function returns `Some(last key)` or `None`, and every backend reads one page inside one read, so its rows come back sorted. No conforming store can fail `contract_breach`. Every test wrapper that `recover()` runs over forwards `scan_page` unchanged (`inode_allocator_safety.rs`, `gateway_recover_totality.rs`, `gateway_multi_writer.rs`).
- **Unbounded waits (rubric: await discipline).** The walk now makes many store calls instead of one `scan`. The trait contract requires every store operation to finish (`crates/traits/src/lib.rs:1334`), and each page strictly moves past the last one, so the loop ends on a finite store.
- **"A missed record is harmless" (doc at `ops.rs:741-748`).** I checked this against the allocator from #1247. `allocate` skips any id that already has an `inode:` record (`crates/core/src/inode_alloc.rs:314`), and `seed_floor` never lowers a counter it can read. A record another gateway creates behind the cursor was allocated from that counter, so the seed does nothing for it. The claim holds.
- **Scan cap of 0.** `scan_page` with cap 0 raises `ZeroPageLimit`, so in theory recovery on an empty store could now fail where one `scan` used to succeed. But nothing in `crates/server/src` sets a scan cap, so production cannot reach this. Not raised.
- **Review gates.** The T4 batch review came back clean. The size is 29,737 bytes, under the 30 KB budget. The one line coverage misses (`paging.rs:40`, the error text for a page with no cursor) is cosmetic. I found no claim in `check-gates.json` beyond the test-strength gap above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Reviewed the paged walk (`crates/core/src/metadata/ops.rs:791`), page-contract validation (`crates/core/src/metadata/paging.rs:26`), and regression assertions (`crates/server/tests/recovery_pages_past_scan_cap.rs:303` and `crates/server/tests/recovery_pages_past_scan_cap.rs:346`), grounded on `$PDCA_TARGET`.

Validation used the frozen gate evidence, without rerunning builds: all six new tests pass with the fix and fail with the production fix reverted; the four existing recovery-totality tests pass; CI passes. Mutation testing remains deferred as recorded in `check-gates.json`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and recovery audit events (§14.1); boundary: gateway (L1) ↔ zonal metadata (L4) through `MetadataStore` (§14.2).

- **No security findings.** The patch improves startup availability without weakening a defence. The walk requests bounded pages (`crates/core/src/metadata/ops.rs:800`); page size, prefix, strict key order and continuation are checked before processing rows (`crates/core/src/metadata/paging.rs:55`). Store faults propagate, and recovery seeds no partial result (`crates/server/src/lib.rs:224`). Damaged records retain key-first accounting and audit attribution (`crates/core/src/metadata/ops.rs:815`). These preserve the metadata integrity and audit protections in §14.1 and §14.4.
- Paging's lack of a snapshot does not remove the allocator's occupied-inode check or its commit precondition (`crates/core/src/inode_alloc.rs:314`, `crates/core/src/inode_alloc.rs:218`). No weakening of §14.5 “A name's id issued again under a read or write of that name” was identified. The deployment description records the paging semantics (`docs/design/architecture/m4-first-deployment-blueprint.md:224`); no threat-model correction is needed.
- Abuse-case coverage checks rejected page shapes, preserved store-error identity, and absence of counter seeding after failure (`crates/core/src/metadata/paging.rs:101`, `crates/server/tests/recovery_pages_past_scan_cap.rs:346`). No missing abuse-case test was identified for this change (§14.6–§14.7). Frozen `gate-logs/C4-ci.log` reports the page-check unit test, all six new recovery tests and all four existing recovery-totality tests passing; `gate-logs/C4-verify.log` records six failures without the fix and six passes with it. Review was read-only; no builds or tests were run.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm prior-art review by affected file across merged and closed/rejected work — the available snapshot has one base commit and no remotes, and the brief's historical references do not establish that full search; `reviewer-context.log:6`, `reviewer-context.log:11`, `brief.md:88`.
- [ ] Validation — fitness-to-purpose — Accept paged recovery with an advisory allocator floor for the intended deployment — concurrent inserts can be missed, so safety depends on the existing occupied-id check rather than a snapshot; `crates/core/src/metadata/ops.rs:736`, `crates/core/src/inode_alloc.rs:215`, `crates/core/src/inode_alloc.rs:218`.
- [ ] **A walk that skips the rows of the final page passes every test.** I added one line before `crates/core/src/metadata/ops.rs:810`: `let page = if after.is_some() && next.is_none() { Vec::new() } else { page };`. This walk fetches the last page, which has `next = None`, and then reads none of its rows. This is a common paging bug: the loop breaks on `next == None` before it handles the page it just got. All 6 tests in `recovery_pages_past_scan_cap.rs` still passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The reasons:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The allocation assertion can hide an incorrect recovered floor.** `brief.md:19–24` deletes the counter and uses the next allocation to prove the numeric maximum was recovered, but `brief.md:44–46` explicitly requires child-3's allocator to skip occupied ids. A permitted fixture containing ids 1 through 12 has numeric maximum 12 and byte-order final id 9. A faulty walk that assigns each parsed id instead of taking the maximum would seed 10; the promised allocator could then skip occupied ids 10–12 and return 13, passing (A), including its byte-order precaution. The current maximum calculation is `crates/core/src/metadata/ops.rs:714`; recovery passes its successor to the seeder at `crates/server/src/lib.rs:229`. Revise (A) and (B) to read and assert `meta:next_inode == highest_stored_id + 1` immediately after recovery, before allocation, on the quiescent fixture. Keep the allocation assertion as an additional check.
- [ ] **The prescribed page-check model does not enforce (D)'s continuation-cursor guarantee.** `brief.md:31–34` requires rejection of a cursor that fails to advance, while `brief.md:53–54` directs Do to model the check on the custodian helper. At `crates/custodian/src/gc.rs:2277–2280`, a nonempty page is accepted based on its last row being greater than `after`; the helper returns `next` unchecked at line 2291. For example, `after = inode:2`, a page ending at `inode:3`, and `next = inode:2` passes that check and can repeat indefinitely. The actual contract requires `Some(last key returned)` (`crates/traits/src/lib.rs:1387–1389`). Revise the brief to require validating the returned continuation itself, including its agreement with the last row and advancement beyond `after`, and explicitly test a forward-moving row paired with a stalled cursor, separately from an oversized page. This can stay within the new core helper; changing the custodian remains out of scope.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — **A walk that skips the rows of the final page passes every test.** I added one line before `crates/core/src/metadata/ops.rs:810`: `let page = if after.is_some() && next.is_none() { Vec::new() } else { page };`. This walk fetches the last page, which has `next = None`, and then reads none of its rows. This is a common paging bug: the loop breaks on `next == None` before it handles the page it just got. All 6 tests in `recovery_pages_past_scan_cap.rs` still passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The reasons:. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
