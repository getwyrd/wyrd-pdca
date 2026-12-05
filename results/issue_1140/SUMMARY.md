# Result — issue 1140 / gateway-s3-lib-split

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/gateway-s3/src/lib.rs` is 7,294 lines: ~4,070 of production code (config, state, `S3Gateway`, query decoding, `MultipartOp`, access logging, and every S3 handler) plus a ~3,220-line inline `mod tests` from `lib.rs:4072`. Every change to the gateway reads the whole file, for the human and for each of the five model passes per PDCA round (getwyrd/wyrd#1139).
- Success criterion: `crates/gateway-s3/src/lib.rs` is split with behaviour unchanged: no file in `crates/gateway-s3/src/` over 2,500 lines, `lib.rs` under 1,000, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/gateway-s3/src/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope. The two oversized inline test modules in files that already existed also move out: `sigv4.rs:817` (~453 lines) and `streaming.rs:614` (~686), since the 300-line limit covers the whole crate. No new rustdoc errors: `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` reports no more errors than on origin/main (7 there today), so no intra-doc link the move broke is left broken.
- Repo + branch target: getwyrd/wyrd @ main (line numbers below are origin/main c4644a2; re-check them if main has moved)
- Scope: relocate code, nothing else. Permitted edits besides moved lines: `mod` / `use` declarations, `pub use` re-exports that keep every existing path compiling, and rustfmt's reflow of a moved line (run `cargo fmt`, never hand-format), intra-doc link targets rewritten to the item's new path (only the bracketed link target inside a doc comment, for example `[`http_date`]` → `[`http_date`](crate::dates::http_date)`; never the prose), and visibility widened to `pub(super)` / `pub(crate)` on a moved item that its old module still reaches. NOT permitted: renames, signature changes, reformatting, comment rewrites, reordering within a moved block, "while I'm here" fixes. Do the moves MECHANICALLY — extract line ranges with a script (sed/awk/python over exact line spans), never retype or regenerate code; record the script in build-notes.md so Check can replay it.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: fail —                build, or it ran and failed).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — PDCA-DEFERRED: move-only refactor (brief declares Move-only: yes) — mutants of relocated code measure the existing suite

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.78s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1140: split the oversized S3 gateway and inline tests without changing behavior or public paths; no patch defect found, with coverage and fitness decisions remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish measurable organization limits from behavior/API preservation and explicitly permit the necessary visibility, import, formatting, and link edits (`brief.md:6`, `brief.md:17`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the patch reproduced the structural violation: 7,294-line `lib.rs` and inline test sections of 3,223/454/687 lines; a failing behavior assertion is not expected for this refactor (`review-structure.log:4`, `brief.md:21`). |
| C3 Change | PASS | All 17 changed paths stay inside the authorized source directory; all 311 non-import/module Rust items and 2,700 comment lines match under permitted transformations, with destination item order preserved (`review-move-audit.log:1`, `review-move-order.log:25`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept unmeasured diff coverage or require a tool-equipped rerun — `cargo-llvm-cov` is absent, so no changed-line coverage was measured; structural red→green, real compilation/tests, and rustdoc parity are independently established (`gate-logs/C4-diff-cov.log:10`, `review-tests-green.log:105`). |
| C5 Causal adequacy | PASS | Decomposition directly removes the oversized-file cause; preserved item bodies show no added capability probe, runtime guard, or weakened assertion (`crates/gateway-s3/src/lib.rs:67`, `review-move-audit.log:2`). |
| T1 Structure | PASS | Existing public modules and gateway types retain their root paths; new operation modules remain private and use the existing gateway traits (`crates/gateway-s3/src/lib.rs:61`, `crates/gateway-s3/src/lib.rs:85`, `crates/gateway-s3/src/lib.rs:196`). |
| T2 Shape | PASS | The recursive source audit meets every bound: root 526 lines, largest file 1,468, and largest remaining inline test module 106; formatting and whitespace checks pass (`crates/gateway-s3/src/lib.rs:526`, `review-structure.log:10`, `review-structure.log:27`, `review-ci.log:21`). |
| T3 Runtime | PASS | The same 97 unit tests pass before and after relocation; workspace build, simulation suites, and both TiKV feature compilations also succeed, supporting preserved runtime behavior (`review-tests-base.log:105`, `review-tests-green.log:105`, `review-ci.log:480`, `review-tikv.log:199`). |
| T4 Contribution | PASS | Merged history was checked by affected existing file path, and changed-file lists for all 25 closed/unmerged PRs contain no gateway source overlap; the recorded batch review is clean, while publication artifacts remain deferred as specified (`review-prior-art.json:4`, `review-prior-art.json:412`, `gate-logs/T4-batch-review.log:10`). |
| T5 Judgment | PASS | The patch remains within the accepted move-only scope, resolves the prior broken-link/oversized-test concerns, and leaves the settled citation repair to #1146; no implementation iteration is indicated (`brief.md:15`, `brief.md:36`, `review-move-audit.log:7`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the operation-family layout sufficiently reduces human/model review effort — the size and preservation checks establish correctness, but usefulness of the new navigation boundaries still needs maintainer judgment (`crates/gateway-s3/src/lib.rs:67`, `crates/gateway-s3/src/tests.rs:30`). |

Source citations resolve in `$PDCA_TARGET`; evidence and brief citations resolve in this reviewer directory. The supplied target matches the brief's c4644a2 base and accepts the patch in reverse-check mode. Stash/pop restored identical source hashes, and the final source still matches `patch.diff` (`review-structure.log:2`, `review-structure.log:31`).

Independent evidence supports the refactor without claiming a completely green local CI run. `cargo test -p wyrd-gateway-s3 --lib --offline` passed all 97 tests in both states; test identities match after accounting for relocated module prefixes. The syntax audit compared parsed Rust items, normalized only permitted visibility/link changes and escaped-line indentation, and used pinned rustfmt for remaining formatting differences; ordinary comments were compared separately. Item order within each destination follows its source order (`review-move-audit.log:1`, `review-move-order.log:25`).

The local CI failure is a target-state caveat, not a patch defect. `cargo xtask ci` completed with two failed steps, both caused by the synthetic snapshot omitting `.github/advisory-db`'s gitlink: the index assertion and advisory database pin check (`review-ci.log:4069`, `review-ci.log:4746`). Both the pre-fix commit and current index lack that entry, and the patch changes neither its declaration nor its test (`review-target-state.log:1`; `xtask/tests/advisory_db.rs:65`). Formatting, clippy, workspace build, conformance, statics/deployment scanners, and the simulation suite ran successfully. The frozen original-worktree log includes the advisory checks and ends with all checks passed (`gate-logs/C4-ci.log:4591`, `gate-logs/C4-ci.log:5297`). No replacement gitlink or tool shim was introduced.

Rustdoc has no regression. Running `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items --offline` in both states reports the same seven substantive diagnostics, plus the same final “could not document” summary: eight lines beginning `error`, rather than the brief's shorthand count of seven. Their messages and source locations are identical; no moved-module link adds a diagnostic (`review-doc-base.log:3`, `review-doc-green.log:56`).

- **C4-ci — PASS:** Frozen full run passes; independent rerun confirms compilation/scanners/simulation but is limited by the missing snapshot gitlink, as detailed above (`gate-logs/C4-ci.log:5297`, `review-ci.log:4746`).
- **C4-verify — N/A:** Behavioral red is inapplicable to this move-only task; the recorded FAIL comes from requesting nonexistent integration targets `responses`/`routing`, which are unit-test modules at `crates/gateway-s3/src/tests.rs:30`; the correct library invocation passes (`gate-logs/C4-verify.log:10`, `review-tests-green.log:105`).
- **C4-diff-cov — unverifiable; decision recorded under C4:** Accept the coverage gap or obtain a real measurement — the frozen log and independent `cargo llvm-cov --version` both establish that the tool is missing (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants — N/A:** The log explicitly defers mutation testing for `Move-only: yes`; relocated-code mutants would measure the pre-existing suite (`gate-logs/C5-mutants.log:10`).
- **T4-batch-review — PASS:** The frozen log records three completed clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** Contribution artifacts are absent by design; the substantive artifact audit must rerun at publish, so this deferred result requires no human clearance (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** Independently reran both recorded clippy commands against the actual TiKV/client and server feature builds; both finish successfully (`review-tikv.log:101`, `review-tikv.log:199`).

Prior-art review used GitHub commit history for `crates/gateway-s3/src/lib.rs`, `sigv4.rs`, and `streaming.rs`, closed-PR searches for those exact paths, and an exhaustive changed-file check of the 25 returned closed/unmerged PRs. None of those unmerged PRs changes any file under `crates/gateway-s3/src/`; no conflicting prior split was found. Query results and file lists are retained in `review-prior-art.json:4` and `review-prior-art.json:412`. The brief's #939 ordering constraint and #1146 tracked deferral remain settled scope boundaries.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1140 / gateway-s3-lib-split

**Verdict: not refuted.** I treated this as a move-only refactor and tried to show that it is not one: that it changes behaviour, loses or reorders code, drops tests, adds unpermitted edits, or breaks doc links. Every attack failed. I did all of it myself in a scratch clone at base `c4644a2` with `patch.diff` applied, using the real toolchain (cargo 1.97). None of it relies on the builder's framing. The one remaining item is a scope question about comments in other crates.

## Refutation attempts that failed

- **Hidden edits in the moved code: refuted, the move is clean.** I compared base `lib.rs` + `sigv4.rs` + `streaming.rs` with all 17 post files as multisets of tokens. I first stripped `use` / `mod` declarations, the `pub(crate)` keyword, and `](crate::…)` link targets.
  - What remains is three `mod tests { … }` wrappers, 4 trailing commas and one closure brace pair. All of it is rustfmt reflow.
  - A line-run mapping shows every new file is a few unbroken spans of base lines, kept in base order. For example, `crates/gateway-s3/src/dispatch.rs:23-37` comes from base `lib.rs:696-710` and `dispatch.rs:38-392` from base `lib.rs:1896-2250`. Nothing is reordered inside a span.
  - The only lines git does not mark as moved are `mod` / `use` lines (e.g. `lib.rs:67-75`), `pub(crate)` signatures, rewritten link targets, and rustfmt reflows (`listing.rs:453-458` `render_contents`, the dedented test lines).
- **The tests were retyped rather than moved: refuted.** I re-did the move by dedenting the base test modules and running `rustfmt --edition 2021`.
  - For `sigv4.rs` and `streaming.rs` the output is byte-identical to `crates/gateway-s3/src/sigv4/tests.rs` and `crates/gateway-s3/src/streaming/tests.rs`.
  - For `lib.rs`, the output matches `tests.rs:32-934` + `tests/routing.rs:3-808` + `tests/responses.rs:3-1468`, joined in base order. The only difference is two blank lines where the file was cut.
  - The closure brace removed at `tests.rs:392` (`with_default(&dispatch, || gateway_error_response(…))`) is rustfmt's own change, not a hand edit.
- **Tests lost or renamed: refuted.**
  - `cargo test -p wyrd-gateway-s3 --lib -- --list` lists 97 tests on base and 97 on post, with the same test function names. All 97 pass in my run, matching `gate-logs/C4-ci.log`.
  - 38 tests now live under `tests::routing::*` / `tests::responses::*` (`tests.rs:30-31`). The brief's "Test file" line asks for a single `tests.rs`, but that file would be about 3,220 lines, over the 2,500 cap, so the extra split is required.
  - A grep of the repo finds no reference to any of those 38 test names (validate matrix, docs, CI config, `.cargo/mutants.toml`).
  - The test-module allow `#![allow(clippy::disallowed_methods)]` at `tests.rs:3` also covers both child modules.
- **Broken or retargeted intra-doc links, or unneeded visibility widening: refuted.**
  - `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` gives 7 errors on base and 7 on post, the same set (`lib.rs:5-6`, `sigv4.rs:365`, `streaming.rs:35/137/190`).
  - Every rewritten link target points at the item the bare name used to resolve to.
  - `object.rs:463` `digits_or_empty` is the only widened item that no other module calls. When I made it private again, rustdoc went to 8 errors (unresolved link at `dates.rs:121`), so the brief's doc criterion requires that widening.
  - Every other `pub(crate)` item is used from another module or from the tests.
- **Behaviour changes caused by moving code between modules: none found.**
  - Every log event in the moved code sets an explicit `target:` (`access_log.rs:132`, `dispatch.rs:69`, `error.rs:128/140`), so moving it doesn't change the event's target. The one event without a target (`lib.rs:403`, the duration histogram) stays in the crate root.
  - The server's log formatter emits no file or module path.
  - The crate has no features and no non-test `cfg` gates. No moved code uses `include_*!`, insta snapshots or `type_name`.
  - The new files import no trait that base `lib.rs` did not already import, so no method call can quietly resolve to a different trait.
  - The `pub` items in `lib.rs` are identical (`lib.rs:61-65`, `99-286`). The compile-time `const _` assertion in `bulk_delete.rs:57` still compiles.
- **Size limits: hold.**
  - `lib.rs` is 526 lines and the largest file is `tests/responses.rs` at 1,468.
  - The inline test modules left in production files are all small: `checksum.rs:233` (about 105 lines), `crypto.rs:86`, `request_id.rs:87`.
  - `patch.diff` touches only `crates/gateway-s3/src/`.
- **The reviewer's verdict:** I found no claim in `check-gates.json` or the brief that the evidence doesn't support.
  - The `C4-verify` "fail" row (`gate-logs/C4-verify.log`) is not caused by the patch. The harness ran `cargo test --test responses --test routing`, mistaking the new unit-test submodules under `src/tests/*.rs` for integration-test targets. The brief says no red-to-green check applies to a move.
  - `C4-diff-cov` could not run because `cargo-llvm-cov` is not installed. That does not matter for a move-only change.

## For the human

- NEEDS-HUMAN [human] — This diff makes some comments in other crates point at the wrong file, and the tracking issue #1146 doesn't cover them. The brief scopes #1146 to `crates/validate/src/matrix.rs` only. These comments name `crates/gateway-s3/src/lib.rs`, but the code they mean has moved:
  - `crates/server/tests/multipart_gateway_seam.rs:78` names `MultipartOp::selector`, now at `multipart.rs:42`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs:607` names `xml_escape`, now at `error.rs:14`.
  - `crates/server/tests/request_capacity_planes.rs:25` describes the body-completion deferral, now in `access_log.rs` (`AccessLogged`, `:74`).

  Also, the test at `crates/validate/tests/capability_matrix.rs:320` asserts that every matrix citation starts with `crates/gateway-s3/src/lib.rs:`, so it has to change in the same PR as the #1146 fix. The brief forbids edits outside `crates/gateway-s3/src/`, so this needs a decision, not a builder fix: widen #1146 to cover these, or open a sibling issue. Comments that cite line numbers, such as `s3_client_smoke_verbs.rs:4561` (`lib.rs:935-944`), were already stale on base and are not raised here.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the module wiring at `crates/gateway-s3/src/lib.rs:67` and test registration at `crates/gateway-s3/src/lib.rs:525`, `crates/gateway-s3/src/tests.rs:30`, `crates/gateway-s3/src/sigv4.rs:817`, and `crates/gateway-s3/src/streaming.rs:614`. All 17 patch postimages match the target source. Comparison of 281 function definitions found only behavior-preserving formatting differences; public declarations and explicit tracing targets are preserved.

Validation uses frozen gate evidence: C4-ci passed, including all 97 gateway unit tests. C4-verify failed because its command names the relocated unit-test modules as integration targets; the CI log confirms those modules executed successfully. Diff coverage was unavailable. No builds were rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object data, metadata/namespace, external access credentials, and request audit records; boundaries: Internet → gateway (L1) and gateway → storage/namespace operations (§14.1–§14.2).

No security effect found in this diff. No findings requiring adjudication.

- The module split preserves authentication before body consumption (`crates/gateway-s3/src/dispatch.rs:49`), bounded bulk-delete buffering (`crates/gateway-s3/src/bulk_delete.rs:77`), and body-integrity verification before deletion (`crates/gateway-s3/src/bulk_delete.rs:177`). Comparing the target with patch preimages found unchanged production logic; differences are module/import wiring, crate-local visibility, documentation links, and formatting. No weakening of §14.5 External-principal impersonation or Write-path DoS / resource exhaustion was found. The crate-wide unsafe prohibition remains at `crates/gateway-s3/src/lib.rs:59`; no dependency or build configuration changes occur.
- Logging fields and explicit logging targets survive relocation (`crates/gateway-s3/src/access_log.rs:131`, `crates/gateway-s3/src/error.rs:127`). No additional disclosure or loss of request evidence was introduced (§14.4 Gateway Information disclosure / Repudiation). The move changes no modeled boundary or mitigation requiring a threat-model update.
- Existing rejection assertions remain intact: stale signatures (`crates/gateway-s3/src/sigv4/tests.rs:154`), forged trailer signatures (`crates/gateway-s3/src/streaming/tests.rs:420`), cumulative trailer limits (`crates/gateway-s3/src/streaming/tests.rs:585`), and unsupported routes reaching no write (`crates/gateway-s3/src/tests/routing.rs:760`). The relocation introduces no abuse-case coverage gap (§14.6–§14.7).

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` records all 97 gateway unit tests passing, including relocated rejection tests. `C4-verify` failed by selecting nonexistent integration-test targets (`responses`/`routing`); that invocation failure does not show these unit tests were lost. Diff coverage was unavailable and mutation testing was deferred for the move-only refactor.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Decide whether to accept unmeasured diff coverage or require a tool-equipped rerun — `cargo-llvm-cov` is absent, so no changed-line coverage was measured; structural red→green, real compilation/tests, and rustdoc parity are independently established (`gate-logs/C4-diff-cov.log:10`, `review-tests-green.log:105`).
- [x] Validation — fitness-to-purpose — Decide whether the operation-family layout sufficiently reduces human/model review effort — the size and preservation checks establish correctness, but usefulness of the new navigation boundaries still needs maintainer judgment (`crates/gateway-s3/src/lib.rs:67`, `crates/gateway-s3/src/tests.rs:30`).
- [x] This diff makes some comments in other crates point at the wrong file, and the tracking issue #1146 doesn't cover them. The brief scopes #1146 to `crates/validate/src/matrix.rs` only. These comments name `crates/gateway-s3/src/lib.rs`, but the code they mean has moved:
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [x] size backstop — this slice is behaving oversized: production logic is 557 KB, tests 173 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted (decided by the human). §6 cleared:
  (1) Diff coverage is unmeasured (cargo-llvm-cov is not installed). Accepted for a move-only refactor: C4-ci is green, batch review found 0 blocking, host-tikv passed, and rustdoc reports the same 7 errors as on base.
  (2) Fitness for purpose: the operation-family layout is accepted. lib.rs is now under 1,000 lines, and the inline test modules are out of sigv4.rs and streaming.rs.
  (3) Out-of-crate comments that the move makes stale (multipart_gateway_seam.rs:78, s3_client_smoke_verbs.rs:607, request_capacity_planes.rs:25) and the capability_matrix.rs:320 prefix test are folded into getwyrd/wyrd#1146, which is out of scope here.
  (4) Diff coverage: same as (1).
  (5) The size backstop fires on relocated code; the brief keeps the size on purpose ("Size budget: accepted").
  C4-verify's FAIL is a harness misread, not a patch defect. run-verify.sh treated the moved unit-test files src/tests/responses.rs and src/tests/routing.rs as integration-test targets and ran `--test responses`, a target that doesn't exist. Those tests are compiled into the library, and C4-ci ran them green.
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
