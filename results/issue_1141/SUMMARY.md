# Result — issue 1141 / core-metadata-split

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/core/src/metadata.rs` is 5,914 lines: ~3,700 of production record types and codecs plus four inline test modules from `metadata.rs:3702` (~2,200 lines). Every metadata change reads the whole file, for the human and for each of the five model passes per round (getwyrd/wyrd#1139).
- Success criterion: `crates/core/src/metadata.rs` is split with behaviour unchanged: no file in `crates/core/src/metadata*` over 2,500 lines, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/core/src/metadata.rs and crates/core/src/metadata/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
- Repo + branch target: getwyrd/wyrd @ main (line numbers below are origin/main c4644a2)
- Scope: relocate code, nothing else. Permitted edits besides moved lines: `mod` / `use` declarations, `pub use` re-exports that keep every existing path compiling, and visibility widened to `pub(super)` / `pub(crate)` on a moved item that its old module still reaches. NOT permitted: renames, signature changes, reformatting, comment rewrites, reordering within a moved block, "while I'm here" fixes. Do the moves MECHANICALLY — extract line ranges with a script (sed/awk/python over exact line spans), never retype or regenerate code; record the script in build-notes.md so Check can replay it.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — PDCA-DEFERRED: move-only refactor (brief declares Move-only: yes) — mutants of relocated code measure the existing suite

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.75s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1141’s behavior-preserving split of `crates/core/src/metadata.rs`: structural red→green is confirmed; four formatting exceptions and incomplete full-CI evidence remain for sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The readability goal has measurable file/module limits, a fixed path boundary, and an explicit behavior-preservation contract (`brief.md:6`, `brief.md:17`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the patch reproduced a 5,914-line root and three inline test modules above 300 lines; the structural checker exited 1 (`reviewer-evidence/structure-red-green.log:4`). |
| C3 Change | FAIL | Four test-code reflows exceed the explicit no-reformatting scope, although expressions and assertions are unchanged (`brief.md:17`; `crates/core/src/metadata/placement_move.rs:386`, `:685`, `:738`; `crates/core/src/metadata/overwrite_modified_rule.rs:20`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a complete CI verdict and disposition unmeasured coverage — core tests/build pass, but CI is incomplete, the disposable target lacks the RustSec pin, and cargo-llvm-cov is absent (`reviewer-evidence/results.log:3`, `:5`, `:7`, `:8`, `:10`; `gate-logs/C4-ci.log:7`). |
| C5 Causal adequacy | PASS | Extraction removes the oversized-file cause directly; no capability probe or runtime guard was added, and all 3,550 nonblank production lines survive permitted wiring/visibility normalization (`reviewer-evidence/move-audit.log:44`; `crates/core/src/metadata.rs:26`). |
| T1 Structure | PASS | Seven private production modules preserve all 73 public names through root re-exports without changing crate dependency direction (`crates/core/src/metadata.rs:26`, `:34`; `reviewer-evidence/move-audit.log:45`). |
| T2 Shape | PASS | Restored patch passes the structural checker: root 267 lines, largest file 890, and all five test modules externalized; all 13 paths remain inside scope (`reviewer-evidence/structure-red-green.log:28`; `reviewer-evidence/move-audit.log:46`; `crates/core/src/metadata.rs:228`). |
| T3 Runtime | PASS | All 711 core tests pass independently; relocated production blocks preserve the existing codec, clock, transaction and await logic (`reviewer-evidence/results.log:3`; `reviewer-evidence/move-audit.log:30`, `:44`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so this deferred gate is neither green nor a finding (`gate-logs/T4-contribution.log:10`); path-specific prior art was checked (`reviewer-evidence/results.log:11`). |
| T5 Judgment | NEEDS-HUMAN | Approve the four formatter-required reflows as an explicit scope exception, or require another extraction layout — restoring only their old line breaks fails the pinned formatter (`reviewer-evidence/rustfmt-placement_move.log:1`; `reviewer-evidence/rustfmt-overwrite_modified_rule.log:1`; `brief.md:17`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept whether these record/operation boundaries sufficiently reduce metadata review effort — the size limits pass, but maintainability benefit still requires maintainer judgment (`brief.md:5`; `crates/core/src/metadata.rs:26`; `reviewer-evidence/structure-red-green.log:29`). |

The scope discrepancy is limited to four formatter-produced reflows. Three occur in `placement_move.rs` (the `padded` signature and two assignments), and one in `overwrite_modified_rule.rs` (the `seed` signature); two also remove optional trailing parameter commas. Rustfmt 1.96.0, using the repository’s Rust 2021 edition, independently produces exactly these changes from the original dedented test bodies. This supports a narrow scope amendment rather than a behavioral-defect claim. The other three test modules match exactly after one-level dedentation. See `reviewer-evidence/move-audit.log:3` and the two rustfmt logs. T5 is a human scope decision, not an implementation-bug routing request.

The verification gap is real, but the observed infrastructure failure is not caused by this patch. The frozen CI log stops after 7,200 seconds in server `request_capacity_planes` tests (`gate-logs/C4-ci.log:3429`); our rerun passed all seven of those tests (`reviewer-evidence/xtask-ci.log:3317`). Independent CI passed formatting, workspace Clippy/build, conformance and structural scanners, then encountered the disposable target’s missing `.github/advisory-db` gitlink. The exact advisory-pin test also fails with this patch stashed (`reviewer-evidence/base-advisory-pin.log:13`; `xtask/tests/advisory_db.rs:67`). RustSec auditing therefore remains unexercised. The 240-second reviewer run subsequently ended during DST, with `drain_ceiling_refusal_is_confirmed_on_the_segment` still running (`reviewer-evidence/xtask-ci.log:4642`). Obtain a full `cargo xtask ci` run in a checkout with the real advisory-db pin; neither timeout establishes a patch defect.

Other gate evidence is accounted for. The core rerun confirms the frozen green-only test result; no behavioral assertion-red is claimed for this organizational change (`gate-logs/C4-verify.log:172`). Both TiKV/server feature Clippy commands passed independently (`reviewer-evidence/results.log:9`). Coverage was not measured: both the frozen log and an independent command lookup confirm cargo-llvm-cov is missing (`gate-logs/C4-diff-cov.log:10`). Mutation testing is N/A for this declared move-only refactor (`gate-logs/C5-mutants.log:10`). The frozen batch review records three clean passes (`gate-logs/T4-batch-review.log:10`). Contribution validation remains N/A until its mandatory publish-time rerun.

Prior art was checked by affected path, including closed/rejected work. Paginated commits-by-path returned 26 changes to `crates/core/src/metadata.rs` and none to `crates/core/src/metadata/`. Inspecting all 25 closed-unmerged PR file lists identified only [PR #647](https://github.com/getwyrd/wyrd/pull/647) as touching these paths; its [closing comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) rejected the size of a functional segmented-map implementation, not this later module split. This brief explicitly accepts one file per move-only refactor (`brief.md:15`). Evidence is in `reviewer-evidence/prior-path-commits.tsv:1`, `reviewer-evidence/prior-directory-commits.json:1`, and `reviewer-evidence/prior-art.json:262`; no settled finding is reopened.

Source citations above are relative to `$PDCA_TARGET`; bundle/evidence citations are relative to this review directory. The supplied source blobs match the patch, so no stale-source assumption was needed. No `INTEGRATION.md` was supplied or found in the target. Both stash exercises restored the original patch; all 13 patched file hashes still match `patch.diff` (`reviewer-evidence/patch-integrity.log:14`). This report is advisory and does not gate acceptance.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1141 / core-metadata-split (move-only)

**Bottom line:** I could not refute the patch. The move is token-faithful and every check I replayed is green. One gating gate, `C4-ci`, never finished, but my replay narrows what it didn't run to steps this diff cannot affect. I found one literal exception to "no behaviour changes": the default tracing target of one counter event changes. A human needs to accept it or allow a one-line edit outside Scope.

All replays ran on the patched tree. `patch.diff` applied to base `c4644a2` gives the target worktree byte for byte (`diff -r` is clean).

## Findings

- NEEDS-HUMAN [human] — `check-gates.json:3` reports `"overall": "pass"`, but the gating row `check-gates.json:33-42` (`C4-ci`, `gating: true`) is `unverifiable` after its 7200 s timeout. The brief's success criterion (i), "`cargo xtask ci` is green", was never observed in a single run, so I think this rollup is unwarranted.
  - **Where it stopped:** `gate-logs/C4-ci.log:3429-3438` shows the run stuck in `crates/server/tests/request_capacity_planes.rs` (5 tests still running after 60 s).
  - **Never reached** (`xtask/src/main.rs:1743-1749`): the other 19 `wyrd-server` test files, the tests for telemetry, testkit, traits, validate and xtask, then cargo-machete, cargo-deny, conformance, statics, the orchestrator guard and the madsim DST leg.
  - **This is not a refutation; the hang is environmental.** On the patched tree, `request_capacity_planes` passes 7/7 in 0.24 s. It is a d-server gRPC and telemetry-flush test with no metadata involvement.
  - **What I replayed:**
    - Full `cargo test -p wyrd-server`: 56 binaries, 426 passed, 0 failed.
    - `RUSTFLAGS=--cfg madsim cargo clippy -p wyrd-dst --all-targets`: clean, and it recompiles `wyrd-core`.
    - `MADSIM_TEST_NUM=50 cargo test -p wyrd-dst`: 121 passed, 0 failed, 2 ignored.
    - The statics-gate search strings (`xtask/src/main.rs:1253-1262`) have zero hits in `crates/core/src/metadata*`.
  - **Still not replayed:** machete and deny (no manifest touched), conformance (chunk-format vectors), and the telemetry, testkit and traits tests (none of those crates depends on `wyrd-core`).
  - **Decision needed:** require a fresh `cargo xtask ci` on a quiet host before sign-off, or accept this replay. The verdict is provisional until then.

- NEEDS-HUMAN [human] — `crates/core/src/metadata/ops.rs:557-560` (base `metadata.rs:2692-2695`): `tracing::warn!(monotonic_counter.recovery_unaccounted_inode_row = 1_u64, action)` has no explicit `target:`, so its target comes from `module_path!()`.
  - **The change:** the target is `wyrd_core::metadata` on base and `wyrd_core::metadata::ops` after the patch. That changes the `target` field of this WARN event in the server's log output. A log query or alert keyed on the exact string `target="wyrd_core::metadata"` would stop matching.
  - **Impact is limited:**
    - The MetricsLayer is added without a filter (`crates/server/src/logging.rs:293`), so the Prometheus/OTLP counter is unaffected.
    - `EnvFilter` matches targets by prefix, so `RUST_LOG=wyrd_core::metadata=…` still selects it.
    - No test or doc pins the target.
    - It is the only event in the moved code without an explicit target; the events at `ops.rs:407` and `:561` set theirs.
  - **Decision needed:** this is the one concrete exception to the brief's invariant "no behaviour changes". Fixing it means adding `target: "wyrd_core::metadata"`, which is an edit Scope forbids. Either accept it as inherent to the move, or allow that one-line edit.

- Four hunks fall outside Scope's permitted-edit list. They are rustfmt reflows caused by the 4-space de-indent when the inline test modules became files:
  - `crates/core/src/metadata/placement_move.rs:386` (`fn padded`, base `:5156-5160`)
  - `placement_move.rs:685` (base `:5459-5460`)
  - `placement_move.rs:738` (base `:5513-5514`)
  - `crates/core/src/metadata/overwrite_modified_rule.rs:20` (`fn seed`, base `:5606-5610`)

  The tokens are identical apart from dropped trailing commas, which change nothing, and `cargo fmt --check` would fail without the reflows. `git diff --color-moved` will show them as un-moved lines. `build-notes.md` (withheld from me) should list them as non-moved hunks; if it doesn't, that is a gap in the notes, not in the code.

- The `T4-batch-review` pass is weak evidence. `gate-logs/T4-batch-review.log:10-13` shows 3 passes of 29–59 s, each using 749–1,227 reasoning tokens, returning "NO FINDINGS" on a 537 KB diff with 5,689 added lines. That is not credible as a full read, and none of the passes noticed `ops.rs:557`. The move-only property should rest on the mechanical checks below, not on that pass.

## Attempted to refute, could not

- **Move fidelity.** I compared the token multiset of base `metadata.rs` against all 13 new files. The only differences are:
  - 5 removed module wrappers (`mod x {` and `}`);
  - in `crates/core/src/metadata.rs`, the `mod` and `pub use x::*` declarations at `:26-40` and the five `#[cfg(test)] mod x;` lines at `:229-267`;
  - 7 `use super::*;` headers;
  - 7 `pub(super)` widenings;
  - the 4 reflows above.

  A whitespace-insensitive alignment of each file against base finds no reordered, duplicated or dropped block. Base and patch both have 46 test attributes, and the core unit-test binary still runs 79 tests under unchanged `metadata::<module>::` paths (`C4-ci.log:849-932`).
- **Visibility and public API.** Each widening is needed by a sibling or child test module: `inode.rs:131`, `:207`, `pending.rs:264`, `resolve.rs:865`, `:878`, `segmented.rs:389`, `:428`. Nothing became `pub`. Every new module is private, so no new public path appears. The glob re-exports cannot collide, because these items already shared one namespace. The workspace builds with no edit outside `crates/core/src/metadata.rs` and `crates/core/src/metadata/`.
- **Name resolution.** `use super::*` gives each child the parent's explicit imports at glob priority, which beats the std prelude, so names like `Result` still resolve to `wyrd_traits::Result`. Workspace clippy (lints set `all = "deny"`) passes with no warnings (`C4-ci.log:32-320`).
- **Behaviour that depends on module paths.** The moved code has no `type_name`, `module_path!`, `#[instrument]` or doctests. Serde attribute paths compile in place. The explicit target pinned by the test at `overwrite_modified_rule.rs:298` is unchanged. The only hit is finding 2.
- **Rustdoc.** The workspace sets `broken_intra_doc_links = "deny"` (`Cargo.toml:291`), but no CI step runs `cargo doc`, so I ran `cargo doc -p wyrd-core --no-deps` on base and on the patch. Both fail with the identical set of 23 errors. They already exist on base: 14 of them were in `metadata.rs` and now sit in `inode.rs`, `ops.rs` and `pending.rs`. The move adds no broken link. I'm not filing this existing debt.
- **Limits and scope.** The largest file is 890 lines (`resolve.rs`) and `metadata.rs` is 267. No inline `#[cfg(test)]` module is left in a production file. The patch touches only `crates/core/src/metadata.rs` and `crates/core/src/metadata/`. No workflow, mutants, typos or CODEOWNERS path filter names `metadata.rs`.
- **Stale line citations.** About 57 external `core/src/metadata.rs:NNNN` citations across 22 files now point into a 267-line module root. They were already wrong on base (for example `:93`, `:333-341` and `:2069-2083` don't hold the cited content), so this is existing drift and I'm not filing it.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

The module declarations and re-exports (`crates/core/src/metadata.rs:26`, `crates/core/src/metadata.rs:34`) preserve the existing public paths. Comparison against the patch's original source found unchanged production bodies and literals, with module plumbing and scoped visibility changes. All 46 relocated tests remain registered (`crates/core/src/metadata.rs:228`), retain their names and assertions, and appear as passing in the frozen C4-ci output.

Validation limitation: the frozen evidence records successful workspace clippy/build and core tests, but C4-ci timed out after 7,200 seconds during server request-capacity tests. Full CI completion remains unverified; this is not evidence of a defect introduced by the split.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, lease/orphan state, fragment durability and audit events; boundaries: zonal metadata and custodian maintenance (§14.1–14.2).

No security findings. No security effect was found in this diff.

- The split preserves the existing defences: atomic lease-conditioned publication (`crates/core/src/metadata/ops.rs:42`), orphan marking in the deletion transaction (`crates/core/src/metadata/ops.rs:159`), expired-lease refusal (`crates/core/src/metadata/pending.rs:239`), canonical orphan decoding (`crates/core/src/metadata/orphan.rs:192`), and placement CAS/bounds checks (`crates/core/src/metadata/resolve.rs:751`). These retain §14.5 Torn write / half-commit, Premature GC and Clock skew protections. Production blocks match the pre-move implementation apart from imports and module-local visibility; no dependency, unsafe-code, credential, transport or authorization surface is added. No threat-model update is needed.
- Abuse-case assertions remain intact (§14.6–14.7): all 46 relocated tests preserve their bodies/assertions, allowing dedentation and four formatting changes. Examples include malformed orphan rejection (`crates/core/src/metadata/orphan_mark_codec.rs:100`) and seeded placement races (`crates/core/src/metadata/placement_move.rs:793`). Existing tests still assert referenced-fragment retention (`crates/custodian/tests/gc.rs:326`), reader-safe grace (`crates/custodian/tests/gc.rs:851`) and exact-deadline commit refusal (`crates/core/tests/stream_lease_lapse.rs:358`). No new abuse-case coverage gap is introduced by this relocation.

Reading-only review against the target threat model, SECURITY.md and relevant ADRs. Frozen `gate-logs/C4-ci.log` records all 46 relocated tests and the cited GC/lease tests passing, but the overall CI gate timed out after 7,200 seconds; full CI remains unverifiable. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Obtain a complete CI verdict and disposition unmeasured coverage — core tests/build pass, but CI is incomplete, the disposable target lacks the RustSec pin, and cargo-llvm-cov is absent (`reviewer-evidence/results.log:3`, `:5`, `:7`, `:8`, `:10`; `gate-logs/C4-ci.log:7`).
- [x] T5 Judgment — Approve the four formatter-required reflows as an explicit scope exception, or require another extraction layout — restoring only their old line breaks fails the pinned formatter (`reviewer-evidence/rustfmt-placement_move.log:1`; `reviewer-evidence/rustfmt-overwrite_modified_rule.log:1`; `brief.md:17`).
- [x] Validation — fitness-to-purpose — Accept whether these record/operation boundaries sufficiently reduce metadata review effort — the size limits pass, but maintainability benefit still requires maintainer judgment (`brief.md:5`; `crates/core/src/metadata.rs:26`; `reviewer-evidence/structure-red-green.log:29`).
- [x] `check-gates.json:3` reports `"overall": "pass"`, but the gating row `check-gates.json:33-42` (`C4-ci`, `gating: true`) is `unverifiable` after its 7200 s timeout. The brief's success criterion (i), "`cargo xtask ci` is green", was never observed in a single run, so I think this rollup is unwarranted.
- [x] `crates/core/src/metadata/ops.rs:557-560` (base `metadata.rs:2692-2695`): `tracing::warn!(monotonic_counter.recovery_unaccounted_inode_row = 1_u64, action)` has no explicit `target:`, so its target comes from `module_path!()`.
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [x] size backstop — this slice is behaving oversized: production logic is 521 KB, tests 3 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted. §6 cleared:
  (1) CI verdict: the earlier C4-ci timeout (7,200 s) was environmental. The run overlapped another build, and request_capacity_planes passed 7/7 in 0.24 s on the reviewer's and adversary's re-runs. A full gate re-run on this exact patch is green: C4-ci passed in 297 s, C4-verify passed, T4-batch-review had 0 blocking findings, and host-tikv passed. The reviewer's "CI incomplete" text predates that re-run.
  (2) The same holds for the "overall pass but C4-ci unverifiable" item: C4-ci is now pass.
  (3) The formatter reflows are accepted. rustfmt requires them, and restoring the old line breaks fails the pinned formatter.
  (4) Fitness for purpose: the split by record kind and operation (orphan, inode, chunk_map, segmented, pending, ops, resolve) gives a 267-line root and a largest file of 890 lines. Accepted.
  (5) Log target change accepted (decided by the human, as on #1142): the recovery_unaccounted_inode_row event at metadata/ops.rs:557 now reports target wyrd_core::metadata::ops instead of wyrd_core::metadata. EnvFilter matches targets by prefix, and the metrics layer doesn't filter on target. Noted in the PR description.
  (6) Diff coverage is unmeasured: cargo-llvm-cov is not installed on this host.
  (7) The size backstop fires on relocated code; the brief keeps the size on purpose ("Size budget: accepted — move-only refactor").
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph (delegated to Claude) / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
