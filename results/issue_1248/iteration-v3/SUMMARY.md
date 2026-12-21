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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1248/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.52s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Recovery past the inode scan cap passes the exercised checks: #1248 restores gateway startup through bounded paging while preserving allocator floors and damaged-row attribution.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Startup availability and the required floor, attribution, fault-identity, and page-contract outcomes are explicit and executable; `brief.md:13`, `brief.md:26`, `brief.md:36`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the regression test produced seven assertion failures from the original scan-cap error, establishing the claimed startup defect; `reviewer-red.log:276`, `reviewer-red.log:319`. |
| C3 Change | PASS | The five-file change stays within the approved recovery, core page-validation, test, and living-doc surfaces; no persisted namespace or write-phase change requires Plan re-entry; `crates/core/src/metadata/ops.rs:791`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`, `brief.md:79`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently changed seven failures to seven passes; all four recovery-totality tests and 65 core metadata tests also pass, with Clippy and prose checks clean; `reviewer-green.log:13`, `reviewer-green.log:26`, `reviewer-core.log:161`, `reviewer-clippy.log:244`. |
| C5 Causal adequacy | PASS | Real capped redb exposes the original failure, and the counter is checked before allocation, so occupied-id skipping cannot conceal an incorrect recovered floor; paging removes the failing whole-list dependency without a capability fallback; `crates/server/tests/recovery_pages_past_scan_cap.rs:144`, `crates/server/tests/recovery_pages_past_scan_cap.rs:159`, `crates/core/src/metadata/ops.rs:800`. |
| T1 Structure | PASS | Recovery depends only on the metadata trait and one core validation seam; malformed-page rejection preserves the backend error identity and avoids a core-to-custodian dependency; `crates/core/src/metadata/paging.rs:26`, `crates/core/src/metadata/ops.rs:800`. |
| T2 Shape | PASS | The measured patch is 29,911 bytes across five files, within the under-30 KB budget, and leaves the explicitly excluded walkers and allocator untouched; `brief.md:61`, `brief.md:76`, `patch.diff:1`, `patch.diff:633`. |
| T3 Runtime | PASS | Recovery retains a bounded page, consumes terminal-page rows before stopping, and refuses broken continuation/order contracts; the deadline-bounded integration cases pass on real redb; `crates/core/src/metadata/ops.rs:794`, `crates/core/src/metadata/ops.rs:854`, `crates/core/src/metadata/paging.rs:55`, `crates/server/tests/recovery_pages_past_scan_cap.rs:83`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by affected file path across merged history and closed/rejected work — this artifact-only target exposes one synthetic commit and no historical review records, so the brief's lineage cannot establish that check; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:8`, `brief.md:88`. |
| T5 Judgment | PASS | The earlier missed-row cases now have identity-sensitive oracles: a later-page maximum, exact audit multiplicity, and a terminal-page maximum; the implementation also checks every row's order, so no additional implementation concern remains; `crates/server/tests/recovery_pages_past_scan_cap.rs:278`, `crates/server/tests/recovery_pages_past_scan_cap.rs:326`, `crates/core/src/metadata/paging.rs:61`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept bounded, non-snapshot recovery as meeting the intended deployment's startup needs — the executable cases establish functional behavior, while operational fitness remains the human sign-off decision; `brief.md:52`, `crates/core/src/metadata/ops.rs:735`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`. |

No implementation finding was identified. The remaining decisions concern historical review evidence and fitness-to-purpose; this report is advisory.

Source citations resolve inside `$PDCA_TARGET`, the disposable `target/` directory. Its synthetic commit is `9f0e394257f3acd8047f0ef3b5ed73af683d22f0`, labelled with pre-fix base `4565dba82fe24f00c95f094dd6ed9c28cf3f9660`. Every patch hunk passed `git apply --reverse --check` after replay. The original patched state was restored and no stash remains; there is no target-staleness caveat.

Independent evidence:

- **Red→green reproduced.** The red leg used `cargo test --offline --locked -p wyrd-server --test recovery_pages_past_scan_cap` with only production/doc changes stashed. It compiled and failed all seven assertions, rather than failing to build. After stash restoration, the same test plus `--test gateway_recover_totality` passed all eleven cases (`reviewer-red.log:259`, `reviewer-red.log:319`, `reviewer-green.log:26`).
- **The existing contracts remain exercised.** `cargo test --offline --locked -p wyrd-core --lib metadata::` passed 65 tests, including the page-contract and existing totality tests. `cargo clippy --offline --locked -p wyrd-core -p wyrd-server --tests -- -D warnings` passed (`reviewer-core.log:161`, `reviewer-clippy.log:244`).
- **The declared external dependencies were exercised.** Independent `cargo fmt --all -- --check`, `typos`, docs lint, and docs rendering all exited zero; rendering generated 100 pages and passed its link audit. Neither `typos` nor `docs-renderer` is an undischarged dependency (`reviewer-fmt.log:3`, `reviewer-typos.log:3`, `reviewer-docs-lint.log:3`, `reviewer-docs-render.log:4`).
- **Prior-art confirmation remains unavailable.** `git log --all -- <path>` was run separately for all five affected paths. The target contains exactly one commit and no remote; the new files have no history. The supplied brief discusses rejected #652/#687 work, but the supplied evidence does not establish a search of merged and closed/rejected work by every affected path (`reviewer-prior-art.log:3`, `reviewer-prior-art.log:6`, `brief.md:88`). No other checkout was inspected.

The broader frozen gates were adjudicated from their captured output, not claimed as independently re-run:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | The captured run includes fmt, workspace Clippy/build/tests, dependency checks, conformance, statics, and DST, ending with all checks passed; `gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5315`, `gate-logs/C4-ci.log:5987`. |
| C4-verify | PASS | Seven green tests and seven assertion-red tests are captured, consistent with the independent replay; `gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:77`. |
| C4-diff-cov | PASS | Captured coverage is 107/108 instrumentable changed lines (99.1%); 71 changed lines are unscored, and this includes the existing core suite rather than only the new integration test; `gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:995`. |
| T4-batch-review | PASS | The captured three passes report zero findings; this is review evidence, not proof of a historical prior-art search; `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-batch-review.log:13`. |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must re-run at publish, so no human clearance is owed for this deferral; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Both requested feature Clippy builds completed; this establishes compilation, not a live TiKV topology test; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`. |
| C5-mutants | N/A | The manifest schedules this non-gating row for the settled round and records it as pending; no mutation result is claimed for this round; `check-gates.json:70`, `check-gates.json:73`. |

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1248 (recovery reads `inode:` in pages)

**Verdict: I could not refute the fix.** I re-ran the red→green proof myself and tried eight
mutants of the walk and the page check, including the two that survived rounds 1 and 2.
The tests caught every one. I'm raising no NEEDS-HUMAN items. The three notes at the end are
informational only and need no rebuild.

## The evidence (re-run in a scratch copy of `$PDCA_TARGET`, `cargo 1.96.1`)

- Green: `recovery_pages_past_scan_cap` 7/7, `gateway_recover_totality` 4/4, and core's
  `paging::tests::each_clause_refuses_the_page_that_breaks_it` and
  `high_water_marks_is_total_over_records_it_cannot_read` both pass.
- Red: I reverted `crates/core/src/metadata.rs`, `crates/core/src/metadata/ops.rs` and the new
  `paging.rs` to the base and kept the test. All 7 tests fail at the same lines as
  `gate-logs/C4-verify.log`: `:281`, `:305` and `:332` fail with `ScanCapExceeded`, and the four
  (C)/(D) legs fail at `:349` ("not one scan's error"). The red is the defect the brief names.
- Production path, not a copy: the test drives `Gateway::recover`
  (`crates/server/src/lib.rs:224`), which calls `high_water_marks`
  (`crates/core/src/metadata/ops.rs:791`), then `paging::checked_page` (`ops.rs:800`), then the
  real redb `scan_page` (`crates/metadata-redb/src/lib.rs:252`) through a pass-through
  wrapper. The wrapper only swaps in a page after `inode:2` in the (C)/(D) legs.

## Refutation attempts (each mutant applied to the patched tree, then the suite re-run)

- Attempted: fold only page 1's ids, the round-1 surviving mutant, rebuilt for the new loop at
  `ops.rs:810`. **Caught** by (A) at
  `crates/server/tests/recovery_pages_past_scan_cap.rs:288`: at cap 3, id 12 is on page 2
  (`:283`). The every-row test catches it too.
- Attempted: drop the final page's rows (`if after.is_some() && next.is_none()`), the round-2
  surviving mutant. **Caught** by (B) (`:306`, damaged `inode:9` alone on the last page) and by
  `:333`/`:339` (89 on the last page).
- Attempted: skip the first row of every later page (an inclusive-cursor off-by-one).
  **Caught** by (A), (B) and the every-row test.
- Attempted: drop the last row of every full page. **Caught** by (B) and the every-row test.
- Attempted: resume from the last row and ignore `next = None`. **Caught**, because the exact
  page sequence at `:306` has no trailing empty page.
- Attempted: the custodian-style check the brief warns about (accept any `next` on a non-empty
  page) at `crates/core/src/metadata/paging.rs:80`. **Caught** by the unit test and by (D2) at
  `recovery_pages_past_scan_cap.rs:387`. (D2) fails through the 60 s deadline, so the loop
  really does happen without the check.
- Attempted: accept an empty page that carries a cursor (`paging.rs:87`). **Caught** by (D3)
  (also via the deadline) and by the unit test.
- Attempted: drop the row-to-row order check (`paging.rs:76`). **Caught** by the unit test
  only. The patch says so on purpose: no conforming store reaches that branch through redb.
- Attempted: find a page a *conforming* backend could return that the stricter check
  (`next` must be `None` or exactly the last key, `paging.rs:80`) would wrongly refuse. That
  would be a new way to stop the gateway, which breaks #652's totality rule. **None found.**
  redb (`metadata-redb/src/lib.rs:252-293`), FDB (`metadata-fdb/src/lib.rs:1898-1934`) and TiKV
  (`metadata-tikv/src/lib.rs:1275-1349`) all build `next` with `page_cursor`, which returns the
  last returned logical key. Each fills one page in byte order inside one transaction, so rows
  are strictly increasing and past `after`. The testkit double (`test_double_scan_page`) and
  the server-test doubles that `recover` runs over (`inode_allocator_safety.rs:610`, `:1262`;
  `gateway_multi_writer.rs:75`) forward or use the same helpers. The C4-ci run is green over
  them.
- Attempted: show that a mark lowered by paging is *not* harmless. This would need the walk
  to miss a record whose id is above a counter it then lowers. `seed_floor` only raises a
  readable counter under compare-and-set (`crates/core/src/inode_alloc.rs:357-378`). Any record
  created during the walk came from an allocation that already moved the counter past it. And
  `allocate` checks `require_absent(inode_key(id))` regardless (`inode_alloc.rs:218`). No
  failing case.
- Attempted: a cap-0 store (`with_scan_cap(0)`). An *empty* store used to recover and would
  now get `ZeroPageLimit`. Not reachable: no production composition calls `with_scan_cap`
  (only tests do), so I'm not raising it.

## Where the reviewer might have rationalized

- The T4 gate's "0 blocking" (`gate-logs/T4-batch-review.log`) came from three short codex
  passes of about 1.5k reasoning tokens each, so I don't lean on it. The mutant results above
  are the independent evidence. The round-1 and round-2 findings (oracle too weak to catch
  "fold only page 1" or "skip the last page", and a count-based check) are now caught by
  exact per-page key sequences (`:283`, `:306`, `:333`) and a per-key audit check (`:338`).

## Informational (no action needed, not NEEDS-HUMAN)

- `crates/core/src/metadata/paging.rs:40`: the error text for a broken *first* page
  (`after = None`, "the start of the prefix") is the one changed line the tests never run
  (`gate-logs/C4-diff-cov.log`, "MISS paging.rs:40"). It only formats a string, so this is a
  coverage gap, not a defect.
- `crates/core/src/metadata/ops.rs:767` says a refused page keeps "the walk ... bounded and
  ends". Strictly rising keys only guarantee an end because a real store is finite. A store
  that kept making up ever-longer keys (`inode:3`, `inode:30`, `inode:300`, …) with `next` set
  to the last key would pass every check forever. No real backend can do that, and the brief's
  (D) list doesn't ask for it, so I'm not treating it as a defect.
- `recovery_pages_past_scan_cap.rs:40`: if the page check regresses, (D2)/(D3) fail only after
  the 60 s deadline, and the looping worker thread keeps spinning until the test binary exits.
  It still fails correctly, just slowly.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens.

- **Correctness:** The walk consumes terminal-page rows before stopping and preserves key-before-value accounting (`crates/core/src/metadata/ops.rs:794`). The page check rejects oversized, out-of-prefix, non-increasing, and invalid-continuation pages before processing their rows (`crates/core/src/metadata/paging.rs:55`).
- **Test fidelity:** The all-row audit assertion checks identity and multiplicity, and the final-page maximum checks that terminal rows contribute to the seeded floor (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`). No actionable test defect found.
- **Reuse / simplification / efficiency:** No actionable finding within scope. The check is centralized in core (`crates/core/src/metadata/paging.rs:26`); migrating the existing custodian helper is explicitly outside this diff's scope.

Validation evidence: frozen logs record all seven new tests passing and failing with production changes reverted, the four existing recovery-totality tests passing, and `cargo xtask ci` passing. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: metadata/namespace and recovery audit events (§14.1); gateway (L1) ↔ zonal metadata (L4) (§14.2).

No findings. No weakened defence or adverse security effect identified in this diff.

- Recovery requests bounded pages and validates their size, prefix, strict key order and continuation before processing rows; backend errors propagate unchanged (`crates/core/src/metadata/ops.rs:800`, `crates/core/src/metadata/paging.rs:33`). This preserves metadata integrity and improves startup availability (§14.4 Tampering / Denial of service).
- Non-snapshot paging can understate the floor, but allocation still requires the inode key absent at commit (`crates/core/src/inode_alloc.rs:218`); recovery still derives the maximum from keys before decoding values (`crates/core/src/metadata/ops.rs:815`). No weakening of §14.5 “A name’s id issued again under a read or write of that name” was found. The paging caveat is documented (`docs/design/architecture/m4-first-deployment-blueprint.md:225`).
- Abuse-case assertions cover malformed pages, unchanged store-error identity, no floor seeded after failure, and attribution of every damaged row including the terminal page (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`, `crates/server/tests/recovery_pages_past_scan_cap.rs:344`). Existing ID-reuse assertions still forbid foreign reads and overwrites (`crates/dst/tests/concurrency.rs:741`; §14.6–§14.7). No missing abuse-case test identified for this diff.

Reading review only. Frozen gate evidence records all seven new tests passing, failing before the fix, and existing recovery, allocator and ID-reuse regressions passing. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm prior art by affected file path across merged history and closed/rejected work — this artifact-only target exposes one synthetic commit and no historical review records, so the brief's lineage cannot establish that check; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:8`, `brief.md:88`.
- [ ] Validation — fitness-to-purpose — Accept bounded, non-snapshot recovery as meeting the intended deployment's startup needs — the executable cases establish functional behavior, while operational fitness remains the human sign-off decision; `brief.md:52`, `crates/core/src/metadata/ops.rs:735`, `docs/design/architecture/m4-first-deployment-blueprint.md:224`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The allocation assertion can hide an incorrect recovered floor.** `brief.md:19–24` deletes the counter and uses the next allocation to prove the numeric maximum was recovered, but `brief.md:44–46` explicitly requires child-3's allocator to skip occupied ids. A permitted fixture containing ids 1 through 12 has numeric maximum 12 and byte-order final id 9. A faulty walk that assigns each parsed id instead of taking the maximum would seed 10; the promised allocator could then skip occupied ids 10–12 and return 13, passing (A), including its byte-order precaution. The current maximum calculation is `crates/core/src/metadata/ops.rs:714`; recovery passes its successor to the seeder at `crates/server/src/lib.rs:229`. Revise (A) and (B) to read and assert `meta:next_inode == highest_stored_id + 1` immediately after recovery, before allocation, on the quiescent fixture. Keep the allocation assertion as an additional check.
- [ ] **The prescribed page-check model does not enforce (D)'s continuation-cursor guarantee.** `brief.md:31–34` requires rejection of a cursor that fails to advance, while `brief.md:53–54` directs Do to model the check on the custodian helper. At `crates/custodian/src/gc.rs:2277–2280`, a nonempty page is accepted based on its last row being greater than `after`; the helper returns `next` unchecked at line 2291. For example, `after = inode:2`, a page ending at `inode:3`, and `next = inode:2` passes that check and can repeat indefinitely. The actual contract requires `Some(last key returned)` (`crates/traits/src/lib.rs:1387–1389`). Revise the brief to require validating the returned continuation itself, including its agreement with the last row and advancement beyond `after`, and explicitly test a forward-moving row paired with a stalled cursor, separately from an oversized page. This can stay within the new core helper; changing the custodian remains out of scope.
- [ ] T5 Judgment — Confirm prior-art review by affected file across merged and closed/rejected work — the available snapshot has one base commit and no remotes, and the brief's historical references do not establish that full search; `reviewer-context.log:6`, `reviewer-context.log:11`, `brief.md:88`.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by affected file path across merged history and closed/rejected work — this artifact-only target exposes one synthetic commit and no historical review records, so the brief's lineage cannot establish that check; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:8`, `brief.md:88`.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
