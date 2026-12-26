# Result — issue 1303 / rebalance-names-unreadable-drain-records

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when rebalance meets a drain record (`desired:dserver:<id>`) it cannot read, it skips
  the record and says nothing. `draining_servers` (`crates/custodian/src/desired_state.rs:167-184`)
  drops a value that is not UTF-8, is no known lifecycle, or that the store refuses to return as too
  large. Rebalance (`crates/custodian/src/rebalance.rs:180-183`) then answers `Satisfied` when no
  other drain is recorded. The operator never learns that the drain is stalled. Destinations exclude
  only the readable drains (`rebalance.rs:557`), so evacuating another server can put fragments on
  the one being retired.
- Success criterion: `crates/custodian/tests/unreadable_drain_record.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with a rebalance context, and shows for an
  unreadable record of server S:
  (a) **alone:** the pass answers `Blocked`, not `Satisfied`, and one audit event names the record's
  key. That holds whether S holds fragments or not;
  (b) **not a destination:** with a readable drain on server 1 and S free, the evacuated fragment
  goes to another free server. When S has the only free failure domain, nothing is written to S, the
  fragment stays, and the pass answers `Blocked`;
  (c) **the readable drains are still carried out:** with readable drains on both sides of S's
  record in key order, both servers are emptied in that same pass, which still answers `Blocked`;
  (d) **hold only:** while S has no readable record, fragments on S stay where they are, and the
  record is unchanged byte for byte;
  (e) **recovery:** once the record is replaced by a readable lifecycle, the next pass empties S.
  Once it is deleted instead, the next pass answers `Satisfied`, and S may be chosen again;
  (f) **two rows for one server:** `desired:dserver:2` and `desired:dserver:02` both name server 2.
  With one readable and the other not, whichever is which, that pass empties server 2, never chooses
  it as a destination, names the unreadable row's key, leaves both rows unchanged and answers
  `Blocked`.
  Cases (a) to (d) run for a short value that does not decode, for one that is not UTF-8, and for
  100,001 bytes on a store that refuses them. (a) also runs for a key under the prefix that names no
  server (`desired:dserver:x`). `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: rebalance's silent loss of a drain request it cannot read, and the false `Satisfied`
  and the unsafe destinations that follow from it. / out of scope: emptying a server whose record is
  unreadable (Decision 1); `reconciliation_status` and the multipart staging writer
  (`crates/core/src/multipart/stage.rs:1121`), which already treat any record as a request; the
  drain fence on a committed move's own commit, and the drain filter for repairs of committed objects,
  which 0016 requires and the code lacks (#1120 owns both); rewriting or
  deleting a damaged record; making stores refuse values (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.1% — 49 of 51 instrumentable changed lines executed (floor 80%); 51 of 117 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1303/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.73s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1303 fix addresses silently skipped unreadable drain requests without a confirmed implementation defect; mutation evidence, prior-art confirmation, and fitness-to-purpose remain for sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required operator outcome is explicit: report and hold unreadable requests, exclude their servers as destinations, honor readable aliases, and answer `Blocked`; scope and recovery decisions are settled (`brief.md:12`, `brief.md:54`, `brief.md:79`). |
| C2 Reproduction (red pre-fix) | PASS | The frozen red leg executes all eight tests and fails on behavioral assertions, including `Satisfied` or `Changed` instead of `Blocked`, establishing the reported false certification rather than a compile failure (`gate-logs/C4-verify.log:15`, `gate-logs/C4-verify.log:31`, `gate-logs/C4-verify.log:97`). |
| C3 Change | PASS | The requested behavior and public listing compatibility are preserved within scope; the only added test file exercises the existing reconciliation entry point, and the living architecture description is updated (`patch.diff:18`, `patch.diff:575`, `patch.diff:791`). |
| C4 Verification (red→green) | PASS | Frozen logs establish eight green tests, the matching behavioral red leg, successful CI, and 49/51 instrumentable changed lines covered; the stale supplied target prevents an independent executable rerun and is a target-state caveat (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:97`, `gate-logs/C4-ci.log:6408`, `gate-logs/C4-diff-cov.log:50`, `reviewer-checks.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN | Assess the scheduled settled-round mutation results before concluding mutant adequacy — `C5-mutants` is pending with no log, and the stale target prevents an independent run; direct cause removal and multi-record regression coverage are supported, but surviving-mutant results are unknown (`check-gates.json:69`, `patch.diff:55`, `patch.diff:755`). |
| T1 Structure | PASS | The change preserves the public readable-drain map and existing custodian/metadata/move boundaries; unreadable rows retain their identity separately from numeric server aliases (`patch.diff:18`, `patch.diff:22`, `patch.diff:65`, `patch.diff:153`, `patch.diff:205`). |
| T2 Shape | PASS | The six-file diff stays on the specified surface, adds exactly one test file, and passes independent spelling, added-line whitespace, and new-test format checks using the target's toolchain (`reviewer-checks.log:19`, `reviewer-checks.log:29`, `reviewer-checks.log:93`). |
| T3 Runtime | PASS | The exercised cases cover holding existing placements, excluding even the sole free destination, continuing readable drains, and recovery; this change adds no clock source or concurrent work, and the established move path remains in use (`patch.diff:159`, `patch.diff:659`, `patch.diff:680`, `patch.diff:700`, `gate-logs/C4-ci.log:2999`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the prior-art conclusion by affected path, including closed/rejected work — the brief records that search, but its results are not supplied and stale local merged history cannot establish them; this matters to avoiding a previously rejected approach (`brief.md:72`, `reviewer-checks.log:35`, `reviewer-checks.log:77`). |
| T5 Judgment | PASS | The prior implementation concern is resolved by testing four unreadable rows together, per-key audit/preservation, and exclusion of both held servers; the explicit #1120 and #1282 boundaries remain settled (`brief.md:116`, `patch.diff:584`, `patch.diff:755`, `patch.diff:203`, `patch.diff:338`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept report-and-hold as operationally sufficient and accept the adapter-validation limit — no shipped store's oversized-value refusal was exercised, so that leg rests on a synthetic typed-error wrapper; #1282 owns real adapter enforcement (`brief.md:79`, `patch.diff:337`, `patch.diff:341`). |

No builder-fixable concern is established by this review. The previous missing-multiple-records case is now concrete: `every_unreadable_row_is_named_and_its_server_is_held` combines two spellings for server 2, another held server, and an invalid key, rotating all three damage types. It runs both without and with a readable drain, checks each row's exact bytes and one naming event, verifies the resulting placements, and checks that neither held destination received the other object's fragments (`patch.diff:584`, `patch.diff:755`). The frozen CI and coverage runs both execute it successfully (`gate-logs/C4-ci.log:3007`, `gate-logs/C4-diff-cov.log:29`).

The causal repair removes the information loss at the drain-read boundary. Readable aliases remain actionable while unreadable rows independently prevent certification and contribute their parseable server IDs to destination exclusion (`patch.diff:55`, `patch.diff:128`, `patch.diff:145`, `patch.diff:168`). This is input classification, not a capability probe masking a load-time side effect; the C5 symptom-guard trigger does not apply. Diagnostics escape the stored key and avoid copying the damaged value into the fault (`patch.diff:78`, `patch.diff:132`). Existing clock, pre-mark, and commit mechanisms remain unchanged. The late-drain race is explicitly deferred to #1120 and is not re-raised here (`patch.diff:203`).

Execution confidence comes from the frozen logs, with these precise limits:

- **PASS — C4-ci:** the captured run includes spelling, documentation lint/render, format, clippy, build, workspace tests, dependency checks, conformance, statics, and madsim checks, ending with all checks passed (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5694`, `gate-logs/C4-ci.log:5957`, `gate-logs/C4-ci.log:6408`). Both existing `drain_records_are_read_past_a_damaged_one` variants and both `rebalance_passes_a_drain_record` variants remain green (`gate-logs/C4-ci.log:2428`, `gate-logs/C4-ci.log:2470`).
- **PASS — C4-verify and C4-diff-cov:** eight tests execute green and eight fail behaviorally with production reverted; coverage is 96.1% of 51 instrumentable changed lines, with 66 changed lines unscored. The two missed lines belong to the public listing wrapper, whose existing tests run in CI (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:97`, `gate-logs/C4-diff-cov.log:35`, `gate-logs/C4-diff-cov.log:48`, `patch.diff:14`). This is not a claim of 96.1% coverage of all changed text.
- **PASS — T4-batch-review and host-tikv:** the supplied log records three clean review passes, and both requested TiKV-feature clippy invocations finish successfully. This establishes compilation, not a live TiKV refusal test (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **N/A — T4-contribution:** `pr-description.md` is absent by design at Check; the substantive artifact audit is explicitly owed at publish. This deferred row is neither a failure nor a human-clearance item (`gate-logs/T4-contribution.log:10`).
- **NEEDS-HUMAN — C5-mutants:** no mutation execution or report is supplied; the row explicitly schedules it for the settled round. No surviving or killed mutant result can be inferred from the ordinary tests or coverage (`check-gates.json:69`).

The target-state caveat is independently confirmed. `$PDCA_TARGET` was clean on initial inspection at `00e8c932fe756ef151cb5ceb56a7821d3804a8f1`, with Git metadata pointing into the shared repository, not a self-contained patched copy. Its drain reader still uses the older scan path, and the existing `oversized_value_readers.rs` file is absent. Read-only `git apply --check` consequently fails on the missing prerequisite context (`reviewer-checks.log:1`, `reviewer-checks.log:10`). I did not stash, apply changes, or compile a different patch against that tree. Changed-code citations therefore use `patch.diff`, as required for a stale target. No target applicability or compilation defect is attributed to this patch. A completion-time status check shows untracked `.claude/` configuration entries and `.mcp.json` that appeared during review; tracked files still have no changes against HEAD, and those untracked entries were left untouched (`reviewer-checks.log:98`).

Independent checks passed where meaningful: `typos` over the patch, added-line whitespace inspection, and `rustfmt --edition 2021 --check` over the extracted new test via stdin under the target's pinned toolchain (`reviewer-checks.log:21`, `reviewer-checks.log:29`, `reviewer-checks.log:93`). The first rustfmt attempt selected the scratch directory's default toolchain, which lacked the component; rerunning under the target's toolchain succeeded. This was an environment-selection issue, not a source defect (`reviewer-checks.log:23`). Recent merged history was inspected separately for all six affected paths; no closed/rejected PR search result exists in the supplied evidence, so the recorded triage conclusion remains for confirmation (`reviewer-checks.log:35`, `reviewer-checks.log:77`).

Fitness remains a human decision even though the regression assertions are automated. The local fixture can exhibit the forbidden destination and false-certification behavior, but the oversized refusal is injected by `Store`; it does not demonstrate a shipped adapter returning that error (`patch.diff:337`). Accepting that evidence limit does not reopen #1282 as implementation work for this patch. Tier-1 disk-fault or live-cluster observation can remain follow-up for this custodian change: no storage-write, deadline, or concurrency mechanism is introduced here, and those privileged tests were not exercised by these logs (`gate-logs/C4-ci.log:2995`, `gate-logs/C4-ci.log:3518`). On a correctly based checkout, the focused executable check is `cargo test -p wyrd-custodian --test unreadable_drain_record`; it should execute all eight tests. No GUI or visual-reproduction claim is involved.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1303

**Result:** I could not refute the fix. The behaviour holds on every input I tried. I did find two
small defects in the operator signal it adds.

Line numbers are for `bd13ee0` plus `patch.diff`, in a scratch clone. `$PDCA_TARGET` is checked out
at `00e8c93`, which predates that base (no `rows_under` in `desired_state.rs`), so they do not match
that checkout.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/rebalance.rs:882`: no test covers the new counter
  `rebalance_unreadable_drain_records` or the action `unreadable-drain-record` (`:885`), yet
  `docs/design/architecture/06-runtime-view.md:45` publishes both names. **Failing case:** I deleted
  the counter line, and `unreadable_drain_record`, `oversized_value_readers` and `rebalance` all
  stayed green. Blanking the `fault` text also stays green (first two suites). The cause is
  `Audit::naming` (`crates/custodian/tests/unreadable_drain_record.rs:195`), which accepts any audit
  event with any field equal to the key. The repo already treats this as a gap for the sibling event
  in the same loop: `crates/custodian/tests/segmented_map_rebalance.rs:459` says an action check
  alone leaves the counter "free to be dropped or renamed", and that the counter "is what an
  operator's alert is wired to". `C5-mutants` will not catch it: the mutant
  `emit_unreadable_drain -> ()` does not build under `-D warnings`. Fix: in `blocked_pass`, assert
  the action, and one counter tick per unreadable row.
- NEEDS-HUMAN [impl] — `crates/custodian/src/rebalance.rs:888`: the audit message gives a wrong
  remedy for a key that names no server. It says the pass certifies nothing "until the record is
  written again or deleted". **Failing case:** I put `not-a-lifecycle`, then `draining`, then
  `decommissioning` under `desired:dserver:x`. Every pass answered `Blocked` with the same message.
  Only deleting the row clears it. The patch's own test shows this too: it expects `Blocked` for the
  value `draining` under that key (`unreadable_drain_record.rs:361`). The doc comment at `:879` says
  the same. Low severity, since the `fault` field gives the true cause. Fix: say that a row whose
  key names no server can only be deleted.

## What I tried and could not break

- **Red→green.** Reproduced: 8 of 8 fail on `bd13ee0`, 8 of 8 pass with the patch, all through the
  production `reconcile_step`. One limit: every red stops at the same line (`:325`, the `Blocked`
  answer), so the red leg never reaches the placement assertions. I tested those by mutation.
- **Hand mutations, one at a time.** Each of these turns the new test red:
  - the held server is not excluded as a destination (fails exactly the destination cases);
  - only the first unreadable row is named, or only its server is held (the round 1 finding, now
    covered);
  - no row is named;
  - held servers are emptied too;
  - the hold wins over a readable row for the same server;
  - a key that names no server is skipped.
- **`cargo mutants` on this diff.** 11 mutants: 4 caught, 0 missed, 7 did not build. I read the
  build logs of two of the 7, and both failed on unused variables under `-D warnings`. A clean C5
  row therefore covers only 4 mutants.
- **Other key spellings.** An unreadable `desired:dserver:+2` or `desired:dserver:0002` holds
  server 2 and is named.
- **Store fault after the drain read.** With the `inode:` scan failing, the pass returns the error
  and the record is still named once, as the comment at `rebalance.rs:187` claims. No test pins that
  order: naming the rows after the scan stays green. Not worth a round by itself.

## Notes, not sign-off items

- `reconciliation_status` can disagree with the loop about a held server. With the loop at
  `Blocked`, it answers `Pending` if the server holds fragments and `Satisfied` if it holds none.
  Its docs say `Pending` means an evacuation "is running and will finish"
  (`crates/custodian/src/desired_state.rs:115`), which is not true of a held server. The brief puts
  this query out of scope and the patch does not change it, so it belongs in a follow-up issue.
- No deployed role runs rebalance today. Nothing outside tests builds a `RebalanceContext`, and its
  own doc says so (`rebalance.rs:95`). The PR's user-impact line should not imply that running
  clusters are affected.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No actionable findings on either lens: no introduced correctness bugs or worthwhile reuse, simplification, or efficiency changes identified in the supplied diff.

Checked unreadable-record classification, readable alias precedence, destination exclusion, blocked outcomes, per-key audit attribution, and regression assertions, including multiple unreadable rows in one pass. Frozen evidence records all eight regression tests failing before the fix and passing afterward, the existing drain-reader tests passing, and `cargo xtask ci` passing. No tests were rerun.

Review limitation: `$PDCA_TARGET` at `00e8c93` does not match the patched snapshot: `crates/custodian/src/desired_state.rs:162` still contains the scan-based implementation, and the new regression file is absent. New code was reviewed from `patch.diff`; surrounding behavior was checked only in the supplied target. Execution conclusions rely on the frozen gate logs.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: desired-state and placement metadata, fragment durability, audit/event log (§14.1); boundaries: admin/management → zonal metadata → custodian → D servers (§14.2).

- No security findings. The diff strengthens fail-closed handling at the existing drain-read boundary (`crates/custodian/src/desired_state.rs:162`, `crates/custodian/src/rebalance.rs:178`): unreadable rows withhold certification, remain unchanged, and exclude identifiable servers from destinations while readable requests still proceed. This preserves the maintenance boundary and improves audit attribution (§14.2 Custodian; §14.4 core Tampering/Repudiation; ADR-0011 and ADR-0045 decision 3). The new lifecycle diagnostics report lengths rather than stored values, and record names use the existing byte-escaping helper (`crates/custodian/src/gc.rs:2017`).
- No weakening of the adjacent §14.5 mitigations was found. Destination filtering still uses the existing topology filter (`crates/core/src/placement.rs:147`); fragment verification, atomic repointing and destination pre-marks remain intact (`crates/custodian/src/rebalance.rs:594`, `crates/custodian/src/rebalance.rs:623`, `crates/custodian/src/rebalance.rs:677`). Entry fencing remains intact (`crates/custodian/src/reconciliation.rs:158`). These preserve the catalog's fragment-corruption, torn-write, premature-GC and split-brain defences. No dependency, workflow, credential, TLS or tenant-boundary changes appear in the diff.

The new tests assert record preservation, attribution of every unreadable row, destination exclusion, refusal when no safe destination remains, readable aliases and recovery. Existing referenced-fragment, grace-window and stale-leader assertions remain intact (§14.6–§14.7). Frozen `C4-verify` evidence reports all eight new tests green with the fix and red without it; `C4-ci` reports the existing safety tests passing. No newly missing abuse-case test or threat-model wording update was identified. This was a reading review; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test covers the new counter \`rebalance\_unreadable\_drain\_records\` or the action \`unreadable-drain-record\`, though the runtime-view doc publishes both names; \`Audit::naming\` accepts any event with any field equal to the key. | crates/custodian/src/rebalance.rs:882 | check-advisory-adversary |
| IMPL | P2 | The unreadable-drain audit message says the pass certifies nothing "until the record is written again or deleted", which is wrong for a key that names no server: only deleting it clears the block. | crates/custodian/src/rebalance.rs:888 | check-advisory-adversary |
| HUMAN | P2 | The deployed custodian never runs rebalance, so this fix does not yet reach an operator, and the PR's user-impact line must not imply that running clusters are affected. | crates/server/src/custodian.rs:547-556 | deferred-findings \(earlier round\) / check-advisory-adversary |
| IMPL | P3 | \`reconciliation\_status\` disagrees with the loop for a held server: it answers \`Pending\` \(documented as "will finish"\) or \`Satisfied\` while rebalance answers \`Blocked\`. | crates/custodian/src/desired\_state.rs:115 | check-advisory-adversary |
| IMPL | P3 | No test pins that unreadable rows are named before a later store fault \(an \`inode:\` scan error\) aborts the pass, as the comment at rebalance.rs:187 claims. | crates/custodian/src/rebalance.rs:187 | check-advisory-adversary |
| HUMAN | P3 | The prior-art conclusion \(no earlier attempt, including closed or rejected PRs by affected path\) could not be independently confirmed from the supplied evidence. | brief.md:72 | check-review \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* reconciliation\_status reports Pending/Satisfied for a server held by an unreadable drain record
* Test that unreadable drain rows are named before a store fault aborts the rebalance pass

Notes: The criterion test runs 8/8 red on the base and 8/8 green with the patch, \`cargo xtask ci\` passes, and diff coverage is 96.1%. The two IMPL P2 items are operator-signal gaps the builder can fix without new decisions: a counter/action assertion in \`blocked\_pass\` and corrected message wording for no-server keys. The §6 item on two keys naming one server is already settled by the brief \(Decision 1: the readable row wins, tested by case \(f\)\) and the patch covers it, so it is not listed as open; the human can close it. C5-mutants is pending for the settled round, so it is not a finding. The adversary's own \`cargo mutants\` run gave 4 caught and 7 unbuildable out of 11, so a clean C5 row will cover few mutants. The validation row's limit \(the oversized refusal is exercised only via a synthetic wrapper\) is owned by #1282.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Assess the scheduled settled-round mutation results before concluding mutant adequacy — `C5-mutants` is pending with no log, and the stale target prevents an independent run; direct cause removal and multi-record regression coverage are supported, but surviving-mutant results are unknown (`check-gates.json:69`, `patch.diff:55`, `patch.diff:755`).
- [ ] T4 Contribution — Confirm the prior-art conclusion by affected path, including closed/rejected work — the brief records that search, but its results are not supplied and stale local merged history cannot establish them; this matters to avoiding a previously rejected approach (`brief.md:72`, `reviewer-checks.log:35`, `reviewer-checks.log:77`).
- [ ] Validation — fitness-to-purpose — Accept report-and-hold as operationally sufficient and accept the adapter-validation limit — no shipped store's oversized-value refusal was exercised, so that leg rests on a synthetic typed-error wrapper; #1282 owns real adapter enforcement (`brief.md:79`, `patch.diff:337`, `patch.diff:341`).
- [ ] `crates/custodian/src/rebalance.rs:882`: no test covers the new counter `rebalance_unreadable_drain_records` or the action `unreadable-drain-record` (`:885`), yet `docs/design/architecture/06-runtime-view.md:45` publishes both names. **Failing case:** I deleted the counter line, and `unreadable_drain_record`, `oversized_value_readers` and `rebalance` all stayed green. Blanking the `fault` text also stays green (first two suites). The cause is `Audit::naming` (`crates/custodian/tests/unreadable_drain_record.rs:195`), which accepts any audit event with any field equal to the key. The repo already treats this as a gap for the sibling event in the same loop: `crates/custodian/tests/segmented_map_rebalance.rs:459` says an action check alone leaves the counter "free to be dropped or renamed", and that the counter "is what an operator's alert is wired to". `C5-mutants` will not catch it: the mutant `emit_unreadable_drain -> ()` does not build under `-D warnings`. Fix: in `blocked_pass`, assert the action, and one counter tick per unreadable row.
- [ ] `crates/custodian/src/rebalance.rs:888`: the audit message gives a wrong remedy for a key that names no server. It says the pass certifies nothing "until the record is written again or deleted". **Failing case:** I put `not-a-lifecycle`, then `draining`, then `decommissioning` under `desired:dserver:x`. Every pass answered `Blocked` with the same message. Only deleting the row clears it. The patch's own test shows this too: it expects `Blocked` for the value `draining` under that key (`unreadable_drain_record.rs:361`). The doc comment at `:879` says the same. Low severity, since the `fault` field gives the true cause. Fix: say that a row whose key names no server can only be deleted.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The hold policy and readable-drain policy conflict when two keys name the same server.** `brief.md:20-22` requires readable drains to proceed while fragments on unreadable-record server S stay in place; Decision 1 (`brief.md:73-75`) repeats the hold. The tracker likewise says “Every readable drain record is still acted on in the same pass” (`notes.json`, Expected Behavior). On target `bd13ee0`, `crates/core/src/metadata.rs:482-487` parses the suffix directly as a numeric server id (`u64`, `crates/traits/src/lib.rs:66`), so both `desired:dserver:02` and `desired:dserver:2` name server 2. With `draining` at the former and `not-a-lifecycle` at the latter, the current reader inserts server 2 from the readable row (`crates/custodian/src/desired_state.rs:171-179`), and evacuation planning selects its fragments (`crates/custodian/src/rebalance.rs:429-434`). The brief's cases cover distinct servers but never this overlap: honoring the readable row violates the unconditional hold, while holding violates the readable-drain promise. Specify which rule takes precedence and add this paired-record case to the criterion, keeping the public listing compatibility required by `brief.md:86-88` explicit.
- [ ] `crates/server/src/custodian.rs:547-556`, `:841-850`, `:947-956`: the deployed custodian never runs rebalance, so this fix does not yet reach an operator.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the prior-art conclusion by affected path, including closed/rejected work — the brief records that search, but its results are not supplied and stale local merged history cannot establish them; this matters to avoiding a previously rejected approach (`brief.md:72`, `reviewer-checks.log:35`, `reviewer-checks.log:77`).; `crates/custodian/src/rebalance.rs:882`: no test covers the new counter `rebalance_unreadable_drain_records` or the action `unreadable-drain-record` (`:885`), yet `docs/design/architecture/06-runtime-view.md:45` publishes both names. **Failing case:** I deleted the counter line, and `unreadable_drain_record`, `oversized_value_readers` and `rebalance` all stayed green. Blanking the `fault` text also stays green (first two suites). The cause is `Audit::naming` (`crates/custodian/tests/unreadable_drain_record.rs:195`), which accepts any audit event with any field equal to the key. The repo already treats this as a gap for the sibling event in the same loop: `crates/custodian/tests/segmented_map_rebalance.rs:459` says an action check alone leaves the counter "free to be dropped or renamed", and that the counter "is what an operator's alert is wired to". `C5-mutants` will not catch it: the mutant `emit_unreadable_drain -> ()` does not build under `-D warnings`. Fix: in `blocked_pass`, assert the action, and one counter tick per unreadable row.; `crates/custodian/src/rebalance.rs:888`: the audit message gives a wrong remedy for a key that names no server. It says the pass certifies nothing "until the record is written again or deleted". **Failing case:** I put `not-a-lifecycle`, then `draining`, then `decommissioning` under `desired:dserver:x`. Every pass answered `Blocked` with the same message. Only deleting the row clears it. The patch's own test shows this too: it expects `Blocked` for the value `draining` under that key (`unreadable_drain_record.rs:361`). The doc comment at `:879` says the same. Low severity, since the `fault` field gives the true cause. Fix: say that a row whose key names no server can only be deleted.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
