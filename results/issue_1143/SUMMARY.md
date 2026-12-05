# Result — issue 1143 / core-multipart-split

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/core/src/multipart.rs` is 6,773 lines — ~6,440 of production code even though `create`, `stage`, `complete`, `commit`, `abort`, `expire` already exist as submodules (`multipart.rs:174-179`) — plus four small inline test modules from `:6444`. Every multipart change reads the whole file, for the human and for each of the five model passes per round (getwyrd/wyrd#1139).
- Success criterion: `crates/core/src/multipart.rs` is split with behaviour unchanged: no file in `crates/core/src/multipart*` over 2,500 lines, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/core/src/multipart.rs and crates/core/src/multipart/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.39s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1143: the multipart file split preserves the reviewed code and meets the size limits; no implementation defect was found, with verification caveats and maintenance fitness left for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The maintenance problem has measurable size, scope, API-preservation and unchanged-test criteria, making the requested result falsifiable (`brief.md:6`, `brief.md:17`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing reproduced the structural failure: root 6,773 lines and stage 2,617; restoring yielded 203 and 2,421. A failing behavioral assertion is intentionally inapplicable (`reviewer-evidence.log:2`, `brief.md:21`, `patch.diff:5`). |
| C3 Change | PASS | All 14 affected target blobs match the supplied patch; exhaustive block comparison found only relocation, module/import wiring and 22 permitted visibility additions, preserving the authorized scope (`reviewer-evidence.log:5`, `reviewer-move-audit.log:1`, `target/crates/core/src/multipart.rs:181`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether the successful frozen full-CI run plus independent compile/test evidence suffices without measured diff coverage and with the review snapshot missing the RustSec gitlink — those limits prevent claiming a fully green independent gate (`gate-logs/C4-diff-cov.log:12`, `reviewer-ci.log:4828`, `gate-logs/C4-ci.log:5297`). |
| C5 Causal adequacy | PASS | The oversized source is actually decomposed, so the reading-cost cause is addressed directly; no added capability probe or runtime guard masks it (`target/crates/core/src/multipart.rs:181`, `reviewer-move-audit.log:1`). |
| T1 Structure | PASS | Existing callers retain the public multipart paths and phase modules; all 136 public root declaration names remain, with successful workspace compilation supporting compatibility (`target/crates/core/src/multipart.rs:174`, `target/crates/core/src/multipart.rs:193`, `reviewer-evidence.log:8`). |
| T2 Shape | PASS | Every one of the 19 multipart Rust files meets the 2,500-line ceiling; the largest is stage at 2,421, and the largest remaining inline test module is 130 lines (`target/crates/core/src/multipart/stage.rs:2421`, `target/crates/core/src/multipart/session.rs:922`, `reviewer-move-audit.log:39`). |
| T3 Runtime | PASS | Preserved executable bodies retain clock, serialization and transaction behavior; 711 core tests and 121 simulation tests passed independently, including the relocated deadline tests (`reviewer-core-test.log:228`, `reviewer-ci.log:4748`, `reviewer-move-audit.log:37`). |
| T4 Contribution | PASS | Path-based merged history and the changed-file lists of all 25 returned closed/unmerged PRs reveal no competing prior split; the frozen three-pass review is clean. Contribution-artifact auditing is separately N/A until publish (`reviewer-prior-history.json:1`, `reviewer-prior-closed.json:2`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The patch remains a behavior-preserving organizational change; no new protocol operation, persisted field, clock source, dependency seam or destructive path invokes additional rubric obligations (`target/AGENTS.md:145`, `target/AGENTS.md:169`, `reviewer-move-audit.log:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept whether this module grouping sufficiently reduces multipart reading and review effort — automated size and equivalence checks establish correctness, but cannot decide maintenance usability (`brief.md:5`, `target/crates/core/src/multipart.rs:181`). |

The independent checks support the requested refactor. The disposable target was stashed with untracked files included, the clean pre-fix tree was measured, and the patch was restored with every multipart file hash unchanged. Every nonblank moved root line was matched exactly once in its original block order, allowing only the declared visibility additions; the first 180 root lines are unchanged. The four original root test modules are unchanged, and the extracted stage tests differ only by removal of their enclosing module's indentation. Source-span mappings and every visibility adjustment are recorded in `reviewer-move-audit.log:1`. All source citations beginning `target/` resolve within `$PDCA_TARGET`; evidence citations resolve within this review directory.

The independent full CI run is **not green**, for a demonstrated snapshot limitation rather than a patch defect. Both the synthetic base tree and its index lack `.github/advisory-db`; the existing test explicitly requires that gitlink (`target/xtask/tests/advisory_db.rs:65`). This caused one test failure and prevented the advisory wall from starting (`reviewer-ci.log:4152`, `reviewer-ci.log:4830`). The patch contains no change to that path. Native formatting, workspace clippy/build, docs checks, conformance, statics and deployment guards succeeded. The run recorded 2,548 passing tests, one failure and 16 ignored tests; its simulation portion passed 121 tests with two existing ignores. Cargo stopped the workspace test sequence at the advisory test failure, so this is not represented as a complete workspace-test pass. Separately, all 711 core tests and both TiKV/server feature checks passed (`reviewer-evidence.log:12`, `reviewer-tikv.log:102`, `reviewer-tikv.log:201`).

The frozen full-CI evidence supplies the successful complete run: 2,760 passing tests, 16 ignored, workspace build/lint, dependency checks and simulation, ending in `xtask ci: all checks passed` (`gate-logs/C4-ci.log:5297`). Diff coverage remains unmeasured: the frozen gate exited 77 because `cargo-llvm-cov` was absent, and the independent tool check also reports it unavailable (`gate-logs/C4-diff-cov.log:7`, `reviewer-coverage-tool.log:1`). C4 therefore asks for acceptance of that evidence limitation, not repair of a demonstrated multipart defect.

Each configured gate was adjudicated from its actual output:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Frozen full run completed successfully; independent rerun has the documented missing-gitlink snapshot caveat (`gate-logs/C4-ci.log:5297`, `reviewer-ci.log:4828`). |
| C4-verify | PASS | Frozen result is explicitly green-only, appropriate to the brief's move-only posture; independent core run passed all 711 tests. No behavioral red→green is claimed (`gate-logs/C4-verify.log:172`, `brief.md:21`, `reviewer-evidence.log:12`). |
| C4-diff-cov | NEEDS-HUMAN | Accept unmeasured diff coverage for this move-only refactor, or require measurement before sign-off — the required tool was absent (`gate-logs/C4-diff-cov.log:12`). |
| C5-mutants | N/A | Explicitly deferred for move-only code: mutation testing would measure the existing suite, not this relocation (`gate-logs/C5-mutants.log:10`). |
| T4-batch-review | PASS | Three recorded passes report no findings and the aggregate reports zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Publication artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both native feature-check commands completed successfully in the frozen log and independent rerun (`gate-logs/host-tikv.log:210`, `reviewer-tikv.log:201`). |

The prior-art investigation was completed by affected path. GitHub history at base `c4644a2d92a3a4058684ecf9b65172e86ca5b54b` contains 30 commits for `crates/core/src/multipart.rs`, five for `crates/core/src/multipart/stage.rs`, and none for the 12 new paths. Every returned closed/unmerged PR's actual changed-file list was checked against all 14 affected paths; none overlaps. The query and results are retained in `reviewer-prior-history.json:1` and `reviewer-prior-closed.json:2`. No unrelated checkout or builder rationale was consulted, and the target patch remains unchanged.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1143 / core-multipart-split

**Verdict: I could not refute this. I raise no NEEDS-HUMAN items.** The patch is move-only, and I checked that mechanically rather than trusting the gates. All references below are to the target at `$PDCA_TARGET`: the base commit `01b4857` (= origin/main `c4644a2`) with `patch.diff` applied. I applied `patch.diff` to a clean `git archive HEAD` copy and got a tree byte-identical to `$PDCA_TARGET/crates`, so the evidence below is about the patch itself.

## Refutation attempts (each failed)

- **Retyped or dropped code — not found.**
  - I compared the multiset of `+` lines against the `-` lines across all of `patch.diff`, normalising only `pub(super) `/`pub(crate) `.
  - Outside `stage.rs`, the match is **byte-exact**. The only unmatched lines are 11× `mod x;` and 11× `pub use x::*;` (`crates/core/src/multipart.rs:181-203`), 11× `use super::*;` (line 1 of each new file), two blank lines, and `mod tests;` (`crates/core/src/multipart/stage.rs:2421`).
  - Nothing was removed without being re-added.
- **Reordering within a moved block — not found.**
  - I aligned each new file against the old `multipart.rs` with `difflib`. Every file is one contiguous, in-order span, or two:
    - `error.rs` = old `:180-959`
    - `keys.rs` = `:960-1700`
    - `admission.rs` = `:1701-2170` + `:6744-6773`
    - `fence.rs` = `:2170-2283`
    - `session.rs` = `:2284-3094` + `:6441-6742`
    - `slot.rs` = `:3094-3220`
    - `part.rs` = `:3221-3533`
    - `retire.rs` = `:3534-4882`
    - `owned.rs` = `:4883-5171`
    - `answers.rs` = `:5172-5797`
    - `knobs.rs` = `:5798-6439`
  - Old `:1-179` stays as the module root. No line is lost, so no attribute or doc comment ended up attached to a different item.
- **Visibility widened beyond Scope — not found.**
  - There are 22 widenings, all private → `pub(super)`, e.g. `crates/core/src/multipart/admission.rs:19,42-46,100,212`, `crates/core/src/multipart/part.rs:14,75,108` and `crates/core/src/multipart/retire.rs:135,1178,1199`.
  - A `pub(super)` item in `multipart::<x>` is visible in exactly the scope a private item in `multipart` was: `multipart` and its descendants. So nothing became reachable that wasn't before.
  - Every `pub(crate)` in the new files was already `pub(crate)` on main.
- **A public path broke, or something became newly public — not found.**
  - I ran `cargo doc -p wyrd-core` before and after. `all.html` lists the **same 194** `multipart::*` items at the same paths. The extra HTML files after the patch are only rustdoc's redirect stubs for the private submodules.
  - The old file had no `#[doc(hidden)]`, `#[macro_export]` or `cfg`-gated public items that this check could miss.
- **The stage test dedent is not a pure move — refuted.**
  - `crates/core/src/multipart/stage/tests.rs:1-195` equals old `stage.rs:2422-2616` with exactly 4 leading spaces removed (`diff` is clean).
  - It contains no multi-line or raw string literals, so the dedent cannot change any string value.
  - The module path `multipart::stage::tests` is unchanged.
- **Tests pass for the wrong reason, or some went missing — not found.**
  - There are 11 multipart unit tests before and 11 after.
  - I re-ran `cargo test -p wyrd-core --lib multipart` on the patched copy: 11 passed, under the new paths `multipart::session::{open_teardown,flip_records,segment_cursor}::*` and `multipart::admission::admission_release::*`, with byte-identical bodies (`crates/core/src/multipart/session.rs:816-1114`, `crates/core/src/multipart/admission.rs:472-501`).
  - Nothing pins the old test paths: no nextest filter, no `.cargo/mutants.toml` entry for multipart, no `proptest-regressions/` and no insta snapshots.
- **Moved code depends on its file or module location — not found.**
  - The moved code has no `module_path!`, `file!`/`line!`, `type_name`, `include_str!`/`include_bytes!`, `#[path]`, `macro_rules!` or tracing macros.
  - The old `multipart.rs` had no inner `#![...]` lint attributes that would stop applying.
  - Name resolution is unchanged: no explicit `use` was added except `use super::*`, and the parent's private imports (`multipart.rs:156-172`) reach each child through it.
- **Intra-doc links broke — not found.**
  - CI does not run `cargo doc`, so I did, before and after, with and without `--document-private-items` and with `-W rustdoc::all`.
  - The warnings are identical (24/23 before, 24/23 after, all pre-existing). Two of them now point at the new locations (`knobs.rs:124`, `stage.rs:55`), with the same text.
- **Moved code escapes a repo guard — not found.**
  - The ADR-0035 statics gate scans `crates/core/src` recursively (`xtask/src/main.rs:1230-1231,1302-1314`), so the new `multipart/*.rs` files are covered.
  - No xtask guard hard-codes `multipart.rs`.
- **Success criterion:**
  - The largest file is `stage.rs` at 2,421 lines; the root is 203.
  - The largest inline test module is `flip_records`, about 133 lines.
  - The diff touches only `crates/core/src/multipart.rs` and `crates/core/src/multipart/`. ✓

## Where the gate rows claim more than they show (no action needed)

- **C4-verify "pass"** (`check-gates.json` row `C4-verify`) is **green-only**. Its own log says "PASS (green-only) … the per-fix RED can't be isolated". The brief already says there is no red by design. Treat it as a duplicate of C4-ci, not as red→green evidence. The behaviour-preservation claim actually rests on the byte-identity checks above.
- **T4-batch-review "0 blocking"** came from three passes of about 820–1,290 reasoning tokens each over a 689 KB diff. That is too little to have checked the move line by line, so it doesn't count as move evidence. The mechanical checks above stand in for it.

## Notes outside this diff's scope (not refutations, not NEEDS-HUMAN)

- **Stale citations into `multipart.rs`.** Comments still cite `multipart.rs:<line>`, e.g. `crates/custodian/src/reconstruction/staged.rs:640` (`:2491`), `crates/custodian/tests/staged_protection.rs:649,675,1715`, `crates/core/src/multipart/complete.rs:232,1001` (`:2276-2285`) and `docs/design/proposals/draft/0017-blackbox-validation-tool.md:938` (`:1139-1144`).
  - These were **already wrong on main**: old `:2491` is `WALL_CLOCK_SOURCE` and old `:2276-2285` is `require_canonical`.
  - After the move they all point past the end of the 203-line root.
  - The brief forbids edits outside the multipart paths, so this is a candidate follow-up issue (re-anchor the citations to item names), not a defect in this patch.
- **The module header still says "this file".** `crates/core/src/multipart.rs:5-8,104` says "This file is deliberately pure … use only what this file defines" and "This file is the key grammar plus the record shapes". It now describes the module, not the 203-line file. The brief's Scope forbids rewriting comments, so this is correct as shipped; a follow-up could reword it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues. The re-exports preserve existing public paths (`crates/core/src/multipart.rs:193`), and the extracted staging tests remain wired under `cfg(test)` (`crates/core/src/multipart/stage.rs:2420`). Mechanical comparison against the diff confirmed unchanged moved code and test bodies apart from visibility adjustments and extraction indentation. Frozen `C4-ci` evidence records all nine relocated tests passing; no build was rerun for this review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, lease/fencing state, and fragment liveness; boundaries: metadata decoding in L4, multipart admission, and custodian retirement/GC inputs (§14.1–§14.2).

- No security findings; this diff has no security effect. The relocated production blocks preserve their contents and ordering apart from module wiring and visibility needed within the existing multipart scope (`crates/core/src/multipart.rs:181`). Admission bounds (`crates/core/src/multipart/admission.rs:212`), canonical-byte validation (`crates/core/src/multipart/fence.rs:105`), ownership checks (`crates/core/src/multipart/owned.rs:263`), and session/epoch validation (`crates/core/src/multipart/session.rs:757`) remain intact. No defence is weakened against §14.5 Write-path DoS / resource exhaustion, Torn write / half-commit observable, or Premature GC.
- Abuse-case assertions remain intact: malformed admission records are refused (`crates/core/tests/multipart_budget_admission.rs:212`), referenced fragments remain protected (`crates/custodian/tests/gc.rs:288`), and the relocated deadline test still rejects starting expired work (`crates/core/src/multipart/stage/tests.rs:184`). No new test gap or threat-model update is warranted by these moves (§14.6–§14.7).

Read-only review of the patch, target source, security policy, threat model, and relevant ADRs. Frozen `gate-logs/C4-ci.log` records passing relevant tests and the overall CI gate. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Decide whether the successful frozen full-CI run plus independent compile/test evidence suffices without measured diff coverage and with the review snapshot missing the RustSec gitlink — those limits prevent claiming a fully green independent gate (`gate-logs/C4-diff-cov.log:12`, `reviewer-ci.log:4828`, `gate-logs/C4-ci.log:5297`).
- [x] Validation — fitness-to-purpose — Accept whether this module grouping sufficiently reduces multipart reading and review effort — automated size and equivalence checks establish correctness, but cannot decide maintenance usability (`brief.md:5`, `target/crates/core/src/multipart.rs:181`).
- [x] C4-diff-cov — Accept unmeasured diff coverage for this move-only refactor, or require measurement before sign-off — the required tool was absent (`gate-logs/C4-diff-cov.log:12`).
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [x] size backstop — this slice is behaving oversized: production logic is 666 KB, tests 7 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted. §6 cleared:
  (1) Evidence is sufficient for a move-only refactor: Wyrd CI was green in 369 s, batch review and host-tikv passed, and every span is verified line for line (build-notes `verify_spans.py`).
  (2) The module grouping follows the file's own numbered section banners, and the largest file is now 2,421 lines (stage.rs), so the review cost the split was for goes down.
  (3)+(4) Diff coverage is unmeasured because cargo-llvm-cov is not installed on this host. That's an install gap, and moved code carries its existing tests unchanged.
  (5) The size backstop fires on relocated code; the brief keeps the size on purpose ("Size budget: accepted — move-only refactor").
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph (delegated to Claude) / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
