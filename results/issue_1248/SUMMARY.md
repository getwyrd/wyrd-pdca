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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 99.1% — 107 of 108 instrumentable changed lines executed (floor 80%); 108 of 179 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 13 mutants tested in 60s: 13 caught

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.63s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1248: let gateway startup recover inode high-water marks beyond the scan cap using bounded pages, preserving damaged-row attribution and refusing invalid pages.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The startup failure and acceptance boundary are falsifiable: a real capped redb store, the floor before allocation, damaged boundaries, exact store faults and three invalid-page cases; `brief.md:14`, `brief.md:34`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix reproduced seven assertion failures caused by `ScanCapExceeded`, rather than a build failure; `reviewer-red.log:264`, `reviewer-red.log:321`. |
| C3 Change | PASS | Recovery retains key-first attribution and error propagation without changing persisted records or write phases; the required living architecture explanation is present; `crates/core/src/metadata/ops.rs:813`, `crates/core/src/metadata/paging.rs:33`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently changed seven failures to seven passes; all four prior totality regressions and both focused core tests also pass; `reviewer-green.log:18`, `reviewer-regressions.log:12`, `reviewer-regressions.log:109`, `reviewer-regressions.log:120`. |
| C5 Causal adequacy | PASS | The capped enumeration cause is removed, with no optional-capability fallback; pre-allocation floors and exact per-key audit events expose omitted later or terminal-page rows; `crates/core/src/metadata/ops.rs:800`, `crates/server/tests/recovery_pages_past_scan_cap.rs:159`, `crates/server/tests/recovery_pages_past_scan_cap.rs:326`. |
| T1 Structure | PASS | Page validation stays behind core's existing metadata trait seam, with no backend dependency or public API expansion; `crates/core/src/metadata.rs:31`, `crates/core/src/metadata/paging.rs:26`. |
| T2 Shape | PASS | The five-file patch is 29,942 bytes, within the under-30 KB budget, and leaves the excluded allocator and other page consumers unchanged; `reviewer-checks.log:2`, `brief.md:61`, `brief.md:76`. |
| T3 Runtime | PASS | Recovery retains at most one bounded page; checked row ordering and continuation progress prevent the specified repeated-page loops, including a stalled cursor behind advancing rows; `crates/core/src/metadata/ops.rs:794`, `crates/core/src/metadata/ops.rs:854`, `crates/core/src/metadata/paging.rs:61`, `crates/core/src/metadata/paging.rs:78`. |
| T4 Contribution | PASS | Independently checked all five affected paths against merged history and closed work, including the rejected predecessor and allocator-first decision; the publish-artifact audit remains N/A until publish; `reviewer-prior-art.json:2`, `reviewer-prior-art.json:662`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Failure tests distinguish the injected fault from scan-cap errors, reject broken pages before attribution or seeding, and impose a fixed deadline; exact row identities replace the earlier count-only oracle; `crates/server/tests/recovery_pages_past_scan_cap.rs:83`, `crates/server/tests/recovery_pages_past_scan_cap.rs:338`, `crates/server/tests/recovery_pages_past_scan_cap.rs:344`, `crates/server/tests/recovery_pages_past_scan_cap.rs:369`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept paged recovery's operational fitness with #1247 ordered ahead — real-store tests establish the specified behavior, while production-scale startup latency remains an operator judgment; `brief.md:55`, `crates/core/src/inode_alloc.rs:218`, `docs/design/architecture/m4-first-deployment-blueprint.md:225`. |

No patch defect was found. The independent red→green run, stronger row-level oracles and historical allocator prerequisite support the change; fitness-to-purpose remains the human decision.

- **Independent verification:** the disposable target identifies its base as `4565dba82fe24f00c95f094dd6ed9c28cf3f9660`. I stashed the two modified production files while retaining the new regression test, ran `cargo test --offline --locked -p wyrd-server --test recovery_pages_past_scan_cap`, restored the stash, and reran it: 0/7 passed before, 7/7 afterward. The four `gateway_recover_totality` tests, page-contract unit test and core totality test passed independently. Rustfmt and whitespace checks passed, and reverse-applying the bundle checks cleanly against the restored target; `reviewer-checks.log:5`, `reviewer-regressions.log:124`, `reviewer-regressions.log:130`. Rust used the pinned 1.96.0 toolchain with debug information disabled for these test builds. Source citations above resolve in `$PDCA_TARGET`; the patch was restored unchanged.
- **External dependencies were exercised:** real `typos`, docs lint and the renderer all passed locally. Rendering produced 100 pages and passed its link audit, so neither dependency listed in the brief remains undischarged; `reviewer-scanners.log:1`, `reviewer-scanners.log:4`, `reviewer-scanners.log:8`. The recovery fixture uses real redb and explicitly confirms its uncapped scan fails past the configured cap; it does not replace the storage behavior with a successful stub (`crates/server/tests/recovery_pages_past_scan_cap.rs:143`).
- **Frozen gate adjudication:** the instance-scoped orchestration wrappers are not part of this target, so the complete orchestrated suite and diff-coverage run are adjudicated from their captured logs, separately from my local reruns. `C4-ci` is PASS: its output includes build, clippy, tests, dependency scans, conformance and DST, ending with all checks passed (`gate-logs/C4-ci.log:5987`). `C4-verify` is PASS and agrees with the independent rerun (`gate-logs/C4-verify.log:77`). `C4-diff-cov` is PASS: 107/108 instrumentable changed lines executed, with the missed first-page error-description branch explicitly identified (`gate-logs/C4-diff-cov.log:991`). `host-tikv` is PASS for its two feature-compilation commands, not a live-service claim (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). `T4-batch-review` records three clean passes (`gate-logs/T4-batch-review.log:10`). `T4-contribution` is **N/A**: its artifacts are drafted later and its substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` remains pending for the settled round; no mutation result is claimed (`check-gates.json:69`).
- **Prior art and earlier findings:** the local target has only a synthetic commit, so I queried GitHub merged history and closed PRs by each affected path, following the move from `metadata.rs` into `metadata/ops.rs`; query results are preserved in `reviewer-prior-art.json`. The [#652 re-plan](https://github.com/getwyrd/wyrd/issues/652#issuecomment-5176758746) explicitly rejected coupling pagination to an unsafe allocator, and [merged #689](https://github.com/getwyrd/wyrd/pull/689) retained the single scan. [Closed, unmerged #647](https://github.com/getwyrd/wyrd/pull/647) is also recorded. This target contains the allocator's absent-inode claim precondition (`crates/core/src/inode_alloc.rs:218`). The current tests close the earlier gaps: cap 3 places id 12 beyond page one, all-row audit equality checks identity and multiplicity, and id 89 on the terminal page must seed floor 90 (`crates/server/tests/recovery_pages_past_scan_cap.rs:278`, `crates/server/tests/recovery_pages_past_scan_cap.rs:326`). The helper also rejects every out-of-prefix, repeated, backward or out-of-order key (`crates/core/src/metadata/paging.rs:62`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1248 (recovery reads `inode:` in pages)

**Verdict: I tried to refute the evidence, the walk, the page check and the reviewer's verdict, and could not.** No NEEDS-HUMAN items. Everything below was re-run in a scratch copy of `$PDCA_TARGET` (toolchain present: cargo 1.96).

## The evidence (red→green)

- Attempted: the red leg is fake or tests a parallel copy. **Could not refute.** I reverted `crates/core/src/metadata/ops.rs`, `crates/core/src/metadata.rs` and removed `paging.rs`, kept the test: all 7 tests fail, and the 3 C/D legs fail at `crates/server/tests/recovery_pages_past_scan_cap.rs:349` on `ScanCapExceeded`. That matches `gate-logs/C4-verify.log`. With the patch: 7/7 pass, plus 4/4 in `gateway_recover_totality.rs` and the core tests `each_clause_refuses_the_page_that_breaks_it` and `high_water_marks_is_total_over_records_it_cannot_read`. The tests drive the real `Gateway::recover` over a real capped redb store. The `Paged` wrapper only forwards to redb and records what it was asked; it does not stand in for the code under test.
- Attempted: the earlier rounds' surviving mutants still survive. **Could not refute.** Each was killed:
  - M1, the round-2 mutant (drop the rows of the final page, before `ops.rs:810`): killed by `every_row_is_read_once…` (`:326`, id 89 sits on the short last page `:333`) and by (B).
  - M2, the round-1 mutant (fold ids from page 1 only, `ops.rs:831`): killed by (A), where 12 sits on page 2 at cap 3 (`:283`), and by the every-row test.
- Attempted: new mutants of the walk and of the page check. All killed:
  - M3: skip folding page 1.
  - M6: resume from the page's last row and ignore `next`. Killed: an extra empty page breaks the exact page-sequence checks.
  - M7: skip the first row of every later page.
  - M10: keep the last parsed id instead of the max. Killed: the floor comes out as 10.
  - M8: off-by-one in the oversized-page check (`paging.rs:55`). Killed by D1.
  - M4: the custodian-style check, which accepts any `next` on a non-empty page (`paging.rs:80` guard forced true). Killed by D2 when the 60 s deadline (`:40`) fires. This is the gap the brief called out, and it is closed.
  - M5 and M11: drop the in-page row-order check (`paging.rs:69`), or drop the check of the first row against `after`. Both survive the server tests and are killed only by the unit test at `paging.rs:101`. That matches the unit test's own doc, and production backends cannot produce such a page, so I don't count it as a gap.
- Attempted: an over-broad assertion. (A) and (B) compare the **exact** page sequence. The every-row test compares the **exact** sorted list of audit events, one per row, so a row that is skipped or read twice changes it. C/D check error identity (`downcast_ref::<InjectedFault>`) or the exact message, not just `Err`. These are not count-based checks, so the rubric's "Absent or unsupported entries" rule is met.

## The fix

- Attempted: a real backend that the new, stricter `next == last key` rule (`paging.rs:80`) wrongly refuses. If one existed, recovery would break on every store above 1,024 inodes, which used to work through `scan`. **Could not refute.** redb (`crates/metadata-redb/src/lib.rs:252`), FDB (`crates/metadata-fdb/src/lib.rs:1898`), TiKV (`crates/metadata-tikv/src/lib.rs:1275`) and `test_double_scan_page` (`crates/testkit/src/lib.rs:871`) all build `next` with `page_cursor`, which gives exactly the last logical key. Every test double in `crates/server/tests` that implements `scan_page` forwards or uses the testkit helper; none is a stub that would make `recover` silently see an empty store.
- Attempted: a regression through `with_scan_cap(0)`. On an empty store, the old `scan` succeeded, while `scan_page` now returns `ZeroPageLimit`. Not reachable: no production code path calls `with_scan_cap`; only tests and the backend crates do.
- Attempted: the "harmless miss" claim (`ops.rs:732-741`). It holds. The allocator's claim commit carries `require_absent(inode_key(id))` (`crates/core/src/inode_alloc.rs:218`), and `seed_floor` only raises a readable counter (`inode_alloc.rs:357`). An id a concurrent gateway creates behind the cursor came from a counter that is already past it.
- Attempted: an infinite loop on a well-formed but growing store. The cursor moves strictly forward (`paging.rs:69`, `:80`), and every backend page is bounded by its own deadline (TiKV's `under_deadline`), so each await is bounded. On a finite store the walk ends.
- Observation, not a finding: no test runs a writer at the same time as the walk. The "harmless" argument rests on #1247's allocator tests, which cover a low or absent counter directly (`crates/server/tests/inode_allocator_safety.rs`). That is the same property, so I don't think the rubric's DST line is triggered: this is a read path whose only output is a hint.

## The verdict

- `check-gates.json` T4 row ("0 blocking"): the three review passes reasoned for only 592, 746 and 1,499 tokens (`gate-logs/T4-batch-review.log:10-12`), so on its own the clean T4 is thin evidence. The mutant runs above back it up, so I don't treat it as an unwarranted claim.
- `gate-logs/C4-diff-cov.log:991` MISS at `paging.rs:40`: the error text for a first page (no cursor) that breaks the contract is never exercised. It is a rendering branch only. Not worth a rebuild.
- Size: `patch.diff` is 29,942 bytes, under the brief's 30 KB budget (`brief.md:61`). Docs currency: the blueprint recovery sentence is updated.

Nothing found that needs a human or a rebuild.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No correctness findings introduced by this diff. The walk consumes terminal-page rows before stopping, preserves key-before-value attribution, and propagates store faults unchanged (`crates/core/src/metadata/ops.rs:791`). Page validation checks bounds, prefix, strict ordering, and continuation identity (`crates/core/src/metadata/paging.rs:48`). The regression test verifies every row's audit identity and a maximum inode on the final page (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`).
- No actionable reuse, simplification, or efficiency findings. Validation is centralized in core (`crates/core/src/metadata/paging.rs:26`), and recovery consumes bounded pages (`crates/core/src/metadata/ops.rs:800`).

Validation evidence: frozen logs report seven regression tests green and all seven assertion-red without the fix, four existing recovery-totality tests green, and the core page-contract test green. Review used the supplied inputs and read-only target source; builds were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: inode metadata/namespace and recovery audit records (§14.1); boundary: gateway startup/core (L1) ↔ zonal metadata authority (L4) (§14.2).

No security findings or weakened defences identified. The security effect is availability hardening through bounded recovery reads.

- `crates/core/src/metadata/ops.rs:800` requests bounded pages; `crates/core/src/metadata/paging.rs:33` propagates store failures and validates row count, prefix, strict ordering and continuation before returning any rows. Invalid pages stop recovery before counter seeding. Existing damaged-record attribution remains intact at `crates/core/src/metadata/ops.rs:815`. This preserves the metadata boundary and improves resistance to resource exhaustion and non-progressing walks (§14.4 Denial of service; ADR-0045).
- Paging's lack of a snapshot does not remove an identity defence: the recovered mark remains a hint, while allocation still commits with `require_absent(inode_key(id))` at `crates/core/src/inode_alloc.rs:218`. The changed walk processes the terminal page and takes the numeric maximum at `crates/core/src/metadata/ops.rs:831`. The architecture documents the concurrency assumption at `docs/design/architecture/m4-first-deployment-blueprint.md:225` (§14.5 “A name's id issued again under a read or write of that name”). No threat-model update is needed for this implementation change.
- Abuse-case assertions cover malformed page contracts (`crates/core/src/metadata/paging.rs:117`), refusal without seeding (`crates/server/tests/recovery_pages_past_scan_cap.rs:344`), and attribution plus the maximum on the terminal page (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`). Existing ID-reuse protection still explicitly rejects serving another object's bytes at `crates/server/tests/name_binding_across_id_reuse.rs:789` (§14.6–§14.7). No missing abuse-case test identified for the changed defence.

Read-only review of the target and frozen evidence; no builds or tests run. Frozen C4-ci reports the page-validation test, all seven new recovery tests, four existing recovery-totality tests and 39 ID-reuse tests passing. C4-verify records all seven new tests failing before the fix and passing afterward. No dependency, feature, build-script or CI-action changes are present.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept paged recovery's operational fitness with #1247 ordered ahead — real-store tests establish the specified behavior, while production-scale startup latency remains an operator judgment; `brief.md:55`, `crates/core/src/inode_alloc.rs:218`, `docs/design/architecture/m4-first-deployment-blueprint.md:225`.
- [x] **The allocation assertion can hide an incorrect recovered floor.** `brief.md:19–24` deletes the counter and uses the next allocation to prove the numeric maximum was recovered, but `brief.md:44–46` explicitly requires child-3's allocator to skip occupied ids. A permitted fixture containing ids 1 through 12 has numeric maximum 12 and byte-order final id 9. A faulty walk that assigns each parsed id instead of taking the maximum would seed 10; the promised allocator could then skip occupied ids 10–12 and return 13, passing (A), including its byte-order precaution. The current maximum calculation is `crates/core/src/metadata/ops.rs:714`; recovery passes its successor to the seeder at `crates/server/src/lib.rs:229`. Revise (A) and (B) to read and assert `meta:next_inode == highest_stored_id + 1` immediately after recovery, before allocation, on the quiescent fixture. Keep the allocation assertion as an additional check.
- [x] **The prescribed page-check model does not enforce (D)'s continuation-cursor guarantee.** `brief.md:31–34` requires rejection of a cursor that fails to advance, while `brief.md:53–54` directs Do to model the check on the custodian helper. At `crates/custodian/src/gc.rs:2277–2280`, a nonempty page is accepted based on its last row being greater than `after`; the helper returns `next` unchecked at line 2291. For example, `after = inode:2`, a page ending at `inode:3`, and `next = inode:2` passes that check and can repeat indefinitely. The actual contract requires `Some(last key returned)` (`crates/traits/src/lib.rs:1387–1389`). Revise the brief to require validating the returned continuation itself, including its agreement with the last row and advancement beyond `after`, and explicitly test a forward-moving row paired with a stalled cursor, separately from an oversized page. This can stay within the new core helper; changing the custodian remains out of scope.
- [x] T5 Judgment — Confirm prior-art review by affected file across merged and closed/rejected work — the available snapshot has one base commit and no remotes, and the brief's historical references do not establish that full search; `reviewer-context.log:6`, `reviewer-context.log:11`, `brief.md:88`.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
