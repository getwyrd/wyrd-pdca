# Result — issue 1280 / oversized-value-error-and-core-readers

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- Success criterion: `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: unverifiable —                why this slice has no isolable red (the cargo output is above).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.5% — 574 of 589 instrumentable changed lines executed (floor 80%); 589 of 1323 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — mutants-in-diff: PARTIAL — budget of 1800s reached; 23 of 150 mutants reported, 0 missed. The nightly full sweep covers 

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.81s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1280: contain refused oversized metadata values to their rows so startup, maintenance, and the approved multipart/gateway readers preserve their damaged-row behavior.

The scoped change is supported by independent red→green checks; no new implementation defect was found. Human judgment remains on the pending full-diff mutation evidence and fitness for the planned backend rollout. This review is advisory and does not gate acceptance.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria are falsifiable and the later scope decisions are explicit: server coverage and keeping this slice whole are authorized, so neither is new scope creep (`brief.md:9`, `brief.md:137`, `brief.md:151`). |
| C2 Reproduction (red pre-fix) | PASS | Removing the reader fix while retaining the new trait type and regression test produces 32 behavioral failures and 40 passes; every failure is on the refusing-store leg (`review-red.log:289`). |
| C3 Change | PASS | Row containment preserves the recovery floor, healthy-row processing, and the approved exact-byte safety exceptions; the final Abort and part-settling cases are covered (`crates/core/src/metadata/ops.rs:848`, `crates/core/src/multipart/abort.rs:544`, `crates/core/src/multipart/commit.rs:1053`). |
| C4 Verification (red→green) | PASS | The restored patch passes all 72 reader regressions and 1,535 tests across core, traits, and server, with zero failures and one existing ignored live-FDB test; frozen full CI also passes (`review-green-restored.log:1052`, `review-verification.log:4`, `gate-logs/C4-ci.log:6217`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether the eight caught targeted mutations suffice pending the settled-round sweep — `C5-mutants` is pending with no log, so a complete full-diff survival verdict is unavailable; this is an evidence gap, not an identified implementation defect (`check-gates.json:69`, `review-mutations.log:289`). |
| T1 Structure | PASS | Backend-independent error identity stays in the trait seam, and gateway callers share the core refusal helper; no concrete-backend dependency is introduced into production core (`crates/traits/src/lib.rs:343`, `crates/core/src/metadata/stored_value.rs:118`, `crates/server/src/lib.rs:1578`). |
| T2 Shape | PASS | The shared adapter distinguishes returned bytes from a refused row without changing store signatures or persisted formats; living docs cover named reads, bucket presence, and counter repair (`crates/core/src/metadata/stored_value.rs:16`, `docs/design/architecture/06-runtime-view.md:33`, `docs/design/architecture/06-runtime-view.md:102`, `docs/design/architecture/m4-first-deployment-blueprint.md:260`). |
| T3 Runtime | PASS | Refused rows retain their page slots and cursors, the merge advances through both lists, and existing retry bounds remain; pagination contract tests and the independent runtime suites pass (`crates/core/src/metadata/stored_value.rs:158`, `crates/core/src/metadata/stored_value.rs:304`, `crates/core/src/multipart/commit.rs:1124`, `review-verification.log:4`). |
| T4 Contribution | PASS | Affected-path merged history and all 28 returned closed/unmerged PR file lists were checked; the overlapping rejected monolith #647 was closed for size, already addressed by the accepted split and size decision; contribution-artifact auditing is separately N/A until publish (`review-prior-art.json:2`, `brief.md:151`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The final carry-forward cases have meaningful negative controls, exact orphan key/value assertions, and non-leaking error formatting; settled scope and error-classification exceptions are respected (`crates/core/tests/oversized_value_readers.rs:1104`, `crates/core/tests/oversized_value_readers.rs:1314`, `crates/core/tests/oversized_value_readers.rs:1489`, `crates/traits/src/lib.rs:2318`, `brief.md:158`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this reader preparation as fit for the planned #1282 rollout — no shipped backend raises the new error yet, so the passing refusal fixtures and temporary redb probe establish reader behavior, not deployed backend enforcement or cross-backend conformance (`brief.md:28`, `brief.md:138`, `review-redb-refusal.log:1`). |

Independent evidence supports the behavioral claim:

- **Red→green is executable.** I stashed the patch in the disposable target, applied only the trait additions and unchanged new regression test, and ran `cargo test -p wyrd-core --test oversized_value_readers`: 32 failed, 40 passed. I reversed those temporary additions and popped the stash. The restored regression suite passed 72/72. The frozen automatic red remains a compile failure, not a behavioral red (`gate-logs/C4-verify.log:15`); the independent experiment supplies that missing discriminator (`review-red.log:1`, `review-green-restored.log:1052`).
- **The requested guards and read positions discriminate.** Making each counter guard and each named-root guard unconditional fails both store legs. Making the prior-part comparison unconditional also fails both. Reverting the first session read fails both requested refusing-store scenarios; reverting the second part read or the Abort conflict translation fails its refusing-store regression. All eight edits were restored (`review-mutations.log:2`, `review-mutations.log:47`, `review-mutations.log:87`, `review-mutations.log:125`, `review-mutations.log:187`, `review-mutations.log:229`, `review-mutations.log:259`, `review-mutations.log:289`). The first prior-part mutation attempt failed compilation over unused bindings; only its corrected, executing retry counts.
- **The tests survive native-adapter refusal.** Temporarily classifying oversized results inside redb's `get`, `scan`, and `scan_page` leaves the unchanged 72 tests green, including their inspection and runtime detection logic. This probe does not establish pre-allocation memory enforcement or production backend conformance (`review-redb-refusal.log:1`, `review-redb-refusal.log:83`).
- **Broader checks pass.** `cargo test -p wyrd-core -p wyrd-traits -p wyrd-server --lib --tests` exits zero: 1,535 passed, zero failed, one ignored across 106 binaries. Formatting, docs lint, typos, cargo-machete, repository guards, conformance vectors, and the DST statics scanner also pass. `ci-dry-run` runs its repository guards, not the compiler/test commands it prints (`review-verification.log:4`, `review-scanners.log:11`).

The configured gate evidence is adjudicated as follows; frozen results are not represented as independent reruns:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured full run includes lint, docs render/link audit, fmt, clippy, build, tests, dependency walls, conformance, statics, and DST, ending successfully (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5456`, `gate-logs/C4-ci.log:6217`). |
| C4-verify | PASS | The frozen run is explicitly UNVERIFIABLE because reverting the new type prevents compilation; the independent type-retaining red and restored green establish the behavioral transition instead (`gate-logs/C4-verify.log:16`, `review-red.log:289`, `review-green-restored.log:1052`). |
| C4-diff-cov | PASS | The log reports 574/589 instrumentable changed lines executed, 97.5%, above its 80% floor; 734 changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1298`). |
| C5-mutants | NEEDS-HUMAN | Decide how to discharge the pending settled-round result — no full-diff report or log is supplied; the eight independent targeted mutations do not substitute for the full sweep (`check-gates.json:69`). |
| T4-batch-review | PASS | The captured three-pass review reports zero blocking findings; this is additional recorded evidence, not a substitute for this review (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | The PR description is absent by design at Check; the substantive artifact audit is explicitly rerun at publish, so no human clearance is requested for this deferred row (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both configured clippy commands complete successfully; this proves the selected feature builds, not a live TiKV service exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

Source citations are grounded in `$PDCA_TARGET`; evidence citations name files in this review directory. All 25 changed file blobs match `patch.diff` after the experiments, and reverse-apply validation succeeds (`review-target-state.log:1`). The self-contained snapshot omits the advisory-database gitlink needed to reconstruct the pinned dependency wall, so that wall is judged from the successful frozen CI log, not reported as a patch defect (`review-verification.log:9`). No `INTEGRATION.md` was found in the target (`review-target-state.log:5`).

Prior-art checking used the latest five merged-history commits per affected path and changed-file lists for all 28 closed/unmerged PRs returned by GitHub. The only overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647); its [closure explanation](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requires a smaller split. The current brief explicitly accepts this split child's size, so that objection is settled. Query URLs, commit summaries, and file intersections are retained in `review-prior-art.json:2`.

The C5 symptom-guard trigger does not fire: production branches classify an actual read refusal; they do not probe an assumed capability or mask a load-time side effect. The runtime capability probe is confined to the test leg required by the carry-forward (`crates/core/tests/oversized_value_readers.rs:92`). Remaining stopping reads such as staged publication's segment scan and Complete's part-summary scan remain within the explicitly accepted classification-only exclusions (`crates/core/src/staged_publication.rs:1131`, `crates/core/src/multipart/complete.rs:1253`, `brief.md:158`). No settled deferral is reopened.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Advisory review — adversary — NOT COMPLETED

<!-- pdca:leaf-status human-empty -->

Failure class: **substantive — needs a human.** The leaf ran but did not yield a usable verdict; do not assume an infra blip. See `check-advisory-adversary.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' returned non-zero exit status 143.); re-run it or adjudicate by hand.

### Advisory — code-review

No findings on either requested lens: no introduced correctness bug or actionable reuse, simplification, or efficiency issue identified in this diff.

Reviewed refusal merging and pagination, inode recovery and auditing, resolver restarts, multipart settlement, server presence checks, and the added regression tests against the read-only target. Settled scope decisions in the brief were respected.

Validation evidence: frozen CI passed, all 72 oversized-value reader tests passed, and diff coverage was 97.5%. The automated red leg was unverifiable because reverting the new type prevents compilation, as anticipated by the brief. No tests were rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment durability, lease/fence state and recovery audit; boundaries: gateway/core ↔ metadata/coordination and maintenance ↔ metadata (§14.1–§14.2).

No security findings. The diff extends existing defensive handling to oversized-row refusals; no weakened mitigation or threat-model mismatch was identified.

- Reclamation remains conservative: refused pending values are skipped, unreadable maps remain protected, and retirement routing refuses unreadable gate records (`crates/core/src/write.rs:927`, `crates/custodian/src/gc.rs:1472`, `crates/core/src/metadata/retirement.rs:204`; §14.5 Premature GC and Torn write / half-commit observable).
- Name-bound reads preserve failure attribution, and oversized entries still prevent bucket deletion; mutations requiring exact record bytes retain their preconditions (`crates/core/src/metadata/resolve.rs:785`, `crates/server/src/container_delete.rs:124`, `crates/server/src/container_delete.rs:209`; §14.5 A name's id issued again and A write racing a bucket's deletion).
- Error formatting omits stored values and escapes displayed keys (`crates/traits/src/lib.rs:372`, `crates/traits/src/lib.rs:394`; §14.4 Information disclosure). No dependency, build-script or CI-action changes widen the supply chain (§14.5 Supply-chain compromise).

Reviewed the relevant abuse-case assertions (§14.6–§14.7) and the frozen `gate-logs/C4-ci.log`: the 72 oversized-value cases, name-binding, bucket-deletion, restore-gate and GC regression suites passed. No new uncovered defensive path was identified. The separate red/green gate is unverifiable because the pre-fix tree lacks the new types, as the brief anticipates. This was a reading review; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The full-diff mutation sweep is incomplete: only 23 of 150 mutants were reported before the budget ran out, and the reviewer asks the human whether its eight targeted mutations are enough evidence. | check-gates.json:69 | C5-mutants / reviewer \(C5 Causal adequacy\) |
| HUMAN | P2 | The advisory adversary leaf was killed \(exit status 143\) and produced no verdict. | check-advisory-adversary.error.log | advisory adversary |
| HUMAN | P2 | Five readers that were listed but not converted will answer differently for a refused value than for a damaged one once #1282 makes redb refuse \(commit.rs:1474, stage.rs slot/entry reads, create.rs:670, container\_delete.rs:212, abort.rs \`lost\` as called by the reaper\). | crates/core/src/multipart/commit.rs:1474 | build-notes.md \(NEEDS-HUMAN for #1282\) |
| IMPL | P3 | The automatic per-fix red→green gate is unverifiable because the red leg cannot compile without the net-new \`ValueCeilingExceeded\` type. | gate-logs/C4-verify.log:15 | C4-verify \(per-fix red-&gt;green\) |
| IMPL | P3 | Two existing tests, placement\_move.rs:457 and redb\_v4\_compat.rs:145, read oversized values back and go red once redb refuses them. | crates/core/src/metadata/placement\_move.rs:457 | build-notes.md \(NEEDS-HUMAN for #1282\) |
| IMPL | P3 | The size backstop fires again: the patch touches 23 production files against a threshold of 15. | size-signal.json | size backstop |

Proposed follow-up issues (IMPL P3):

* C4-verify: support a type-retaining red leg for patches that add a new type
* 1282: update placement\_move and redb\_v4\_compat fixtures that store values over the ceiling
* Size backstop: honour a recorded keep-whole decision instead of re-raising it

Notes: All gating gates pass: xtask ci, T4 batch review \(0 blocking\) and host-tikv. The 72 oversized-reader tests pass on both stores, and still pass on a temporary refusing redb. The reviewer, code review and security review found no implementation defects. The Bulk DeleteObjects behaviour change \(bulk\_delete.rs:252\) is unchanged from round 3 and nothing is deleted either way; it is not listed as a finding. A scratch directory left by an earlier round \(\`pdca-builder-1280-red\`\) still exists. The C5 gate row shows 'pass' in check-gates.md, but the reviewer describes it as pending; it is triaged here as a single HUMAN evidence question.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Decide whether the eight caught targeted mutations suffice pending the settled-round sweep — `C5-mutants` is pending with no log, so a complete full-diff survival verdict is unavailable; this is an evidence gap, not an identified implementation defect (`check-gates.json:69`, `review-mutations.log:289`).
- [x] Validation — fitness-to-purpose — Accept this reader preparation as fit for the planned #1282 rollout — no shipped backend raises the new error yet, so the passing refusal fixtures and temporary redb probe establish reader behavior, not deployed backend enforcement or cross-backend conformance (`brief.md:28`, `brief.md:138`, `review-redb-refusal.log:1`).
- [x] C5-mutants — Decide how to discharge the pending settled-round result — no full-diff report or log is supplied; the eight independent targeted mutations do not substitute for the full sweep (`check-gates.json:69`).
- [x] leaf produced no usable verdict (needs a human) — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' returned non-zero exit status 143.); re-run it or adjudicate by hand.
- [x] C4 per-fix red->green: this patch's test red pre-fix, green post-fix unverifiable —                why this slice has no isolable red (the cargo output is above).
- [x] size backstop — this slice is behaving oversized: patch touches 23 production file(s), 2 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- By / date: Eduard Ralph / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
- Follow-up, settle before #1282 lands: five readers answer differently for a refused value than for a damaged one (multipart/commit.rs:1474, stage.rs slot/entry reads, create.rs:670, server container_delete.rs:212, abort.rs `lost` as the reaper calls it); see build-notes.md, "NEEDS-HUMAN for #1282".
