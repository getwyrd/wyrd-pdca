# Result — issue 1140 / gateway-s3-lib-split

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/gateway-s3/src/lib.rs` is 7,294 lines: ~4,070 of production code (config, state, `S3Gateway`, query decoding, `MultipartOp`, access logging, and every S3 handler) plus a ~3,220-line inline `mod tests` from `lib.rs:4072`. Every change to the gateway reads the whole file, for the human and for each of the five model passes per PDCA round (getwyrd/wyrd#1139).
- Success criterion: `crates/gateway-s3/src/lib.rs` is split with behaviour unchanged: no file in `crates/gateway-s3/src/` over 2,500 lines, `lib.rs` under 1,000, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/gateway-s3/src/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: fail —                build, or it ran and failed).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — PDCA-DEFERRED: move-only refactor (brief declares Move-only: yes) — mutants of relocated code measure the existing suite

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.93s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The behavior-preserving split of `crates/gateway-s3/src/lib.rs` is incomplete: the tests pass, but two oversized inline test modules remain and formatter edits exceed the brief’s permitted changes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The organization invariant is measurable: root under 1,000 lines, files at most 2,500 lines, inline test modules at most 300 lines, unchanged behavior/API, and restricted edits (`brief.md:6`, `brief.md:17`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the patch reproduced the structural failure: 7,294-line root and 3,222-line root test module; a failing behavioral assertion is expressly unnecessary (`reviewer-structure.log:4`, `brief.md:21`). |
| C3 Change | FAIL | The strict move-only contract is exceeded by formatter reflow and removal of closure braces, although all 13 files stay within the allowed directory (`crates/gateway-s3/src/tests.rs:392`, `crates/gateway-s3/src/listing.rs:453`, `brief.md:17`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept the missing diff-coverage measurement: `cargo-llvm-cov` was unavailable, so coverage is unverified; real compilation and 97 tests pass, but the complete structural check remains red (`gate-logs/C4-diff-cov.log:10`, `reviewer-tests.log:183`, `reviewer-structure.log:49`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Finish extracting the remaining oversized test blocks: the promised crate-wide inline-test limit still fails with 453 lines in SigV4 and 686 in streaming (`crates/gateway-s3/src/sigv4.rs:818`, `crates/gateway-s3/src/streaming.rs:615`). |
| T1 Structure | FAIL | Production files still embed two test modules over the explicit 300-line ceiling; fixing only the former root module does not satisfy the accepted invariant (`crates/gateway-s3/src/sigv4.rs:818`, `crates/gateway-s3/src/streaming.rs:615`, `brief.md:6`). |
| T2 Shape | PASS | Operation-family modules keep the root small without changing public module paths; the root is 526 lines and the largest source file is 1,468 lines (`crates/gateway-s3/src/lib.rs:61`, `crates/gateway-s3/src/lib.rs:67`, `reviewer-structure.log:42`). |
| T3 Runtime | PASS | No changed runtime logic, clock source, protocol decision, or concurrency behavior was found in the moved blocks; all 97 S3 unit tests and S3 all-target clippy pass (`reviewer-move-audit.log:1`, `reviewer-tests.log:183`, `reviewer-clippy.log:71`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted later; their substantive audit is owed at publish, not at Check. Prior-art checks by affected path completed separately (`gate-logs/T4-contribution.log:10`, `reviewer-audit.log:5`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether Scope may permit formatter-induced reflow and equivalent punctuation changes, or require an extraction that preserves them: the patch passes formatting but violates the explicit no-reformat rule (`brief.md:17`, `crates/gateway-s3/src/tests.rs:392`, `crates/gateway-s3/src/tests/responses.rs:625`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the resulting operation-family boundaries reduce review/context cost enough after the outstanding structural requirement is met; line counts and green tests cannot decide maintainability (`brief.md:5`, `crates/gateway-s3/src/lib.rs:67`). |

The implementation concern is incomplete extraction, not a runtime regression. The scope exception and missing coverage measurement are separate human decisions.

- **The structural acceptance check stays red with the patch applied.** The disposable target identifies its base as `c4644a2d92a3a4058684ecf9b65172e86ca5b54b`, matching the brief, and `git apply --reverse --check patch.diff` succeeds. I used `git stash push --include-untracked`, counted every Rust source file and each top-level inline test module, then restored with `git stash pop`. The root shrank from 7,294 to 526 lines and its inline test block disappeared, but the unchanged SigV4 block spans lines 818–1270 (453 lines) and streaming spans 615–1300 (686 lines). These are within the brief’s explicit directory-wide success criterion, even though the original defect emphasizes `lib.rs`. Move those blocks to test-only files to complete the stated requirement. Source hashes before and after the stash cycle match (`reviewer-structure.log:52`); this is not a stale-target or patch-application failure.

- **Behavioral preservation has real evidence, while literal move-only compliance does not.** Contiguous source-span comparison and a token comparison retaining comments and string literals found the same production logic, with restricted visibility changes and a formatter-added trailing comma in `render_contents`. All 49 tests formerly in the root retain their names and assertions across the three test files (`reviewer-audit.log:4`). Differences include dedentation, escaped-string continuation indentation, wrapping, trailing commas, and the equivalent closure-brace removal at `crates/gateway-s3/src/tests.rs:392`; these are not claimed as runtime defects. They nevertheless exceed `brief.md:17`. No new capability probe or runtime guard was introduced, so the C5 symptom-guard trigger does not fire. Public root definitions remain in place, moved logging calls retain explicit targets, and the existing clock ownership annotations remain attached to their reads. No new API operation, persisted field, workflow, or destructive/concurrent path requires additional rubric coverage.

- **Independent checks pass, and the frozen logs explain the remaining gate statuses.** I independently ran `cargo test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-gateway-s3 --lib` (97 passed), S3 all-target clippy with `-D warnings`, workspace formatting, the source typo scan, `git diff --check`, and the xtask statics scanner. Compilation/build scratch stayed inside this review sandbox. The full workspace CI and TiKV feature checks are adjudicated from their frozen logs, not represented as full independent reruns. All seven supplied gate logs are readable; the instance-root wrappers were not available as target-checkout tools.

| Gate evidence | Adjudication |
|---|---|
| `gate-logs/C4-ci.log:32` | PASS from captured evidence: workspace clippy, build and tests, dependency checks, conformance/statics, and DST complete; S3 has 97 passing tests at line 2597 and CI reports success at line 5297. |
| `gate-logs/C4-verify.log:10` | Harness invocation failure: `--test responses` and `--test routing` request nonexistent integration targets. These are unit-test modules declared at `crates/gateway-s3/src/tests.rs:30`; the independent `--lib` run executes them successfully. This log does not establish a patch compile/test defect. |
| `gate-logs/C4-diff-cov.log:10` | NEEDS-HUMAN dependency caveat: the coverage tool was absent and no diff coverage was measured; compilation and test success do not replace that measurement. |
| `gate-logs/C5-mutants.log:10` | N/A: explicitly deferred for a move-only refactor; no mutation result is claimed. |
| `gate-logs/T4-batch-review.log:10` | PASS from captured evidence: three review passes report no findings. The independent structural audit above supplies the missed acceptance issue. |
| `gate-logs/T4-contribution.log:10` | N/A: contribution artifacts are absent by design and the mandatory substantive audit runs at publish. |
| `gate-logs/host-tikv.log:210` | PASS from captured evidence: both requested TiKV-feature clippy invocations complete; this establishes compilation, not a live-service integration run. |

Prior art was checked by actual affected paths. GitHub commit history through the declared base returned 41 commits for `crates/gateway-s3/src/lib.rs` and none for the twelve destination paths; the history contains no previous version of this split. A closed-PR search mentioning the source path returned 24 merged PRs. Separately, I enumerated all 25 closed/unmerged PRs returned for the repository and inspected their actual changed filenames: none overlaps any of the 13 patch paths. Evidence is recorded in `reviewer-path-history.json`, `reviewer-prior-art.json`, and `reviewer-audit.log:18`. No unresolved prior-art decision remains. The target’s `AGENTS.md:137` rubric was applied; no `INTEGRATION.md` exists in the supplied target, and pre-existing tracked deployment deferrals were not reopened.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1140 / gateway-s3-lib-split

**Bottom line:** I tried to show that this move-only split changes behaviour and could not. The two findings below are a doc-link problem the builder can fix, and a scope question for a human. The other bullets record what I checked and found clean.

## What I checked independently (all at `$PDCA_TARGET`, base `ede8be4` = c4644a2)

- **The patch is what was checked.** `git apply patch.diff` on a clean `git archive HEAD` gives exactly the `$PDCA_TARGET` working tree (`diff -r` is empty). `patch.diff` touches only `crates/gateway-s3/src/`, which meets brief criterion (ii).
- **Nothing was dropped or invented.** A line-for-line match of base `lib.rs` (7,294 lines) against the 13 post files covers every non-blank base line. The only lines left over are:
  - `use`/`mod` declarations.
  - `fn` → `pub(crate) fn` and field → `pub(crate)` widening. Each widened item is used outside its own module, for example the `AccessLogged {..}` struct literals at `crates/gateway-s3/src/tests.rs:678` and `:780`.
  - The `render_contents` signature re-wrap at `crates/gateway-s3/src/listing.rs:453-458`, which happens because the `pub(crate) ` prefix pushes the line past 100 columns.
  - rustfmt changes in the tests (next bullet).

  Comparing top-level items with whitespace ignored, the production code matches 1098/1098 and the tests match 478/478, apart from those cases.
- **Test edits are formatting only.** De-indenting the base test module by 4 and running `rustfmt --edition 2021` gives back all 65 top-level test functions byte-for-byte as they now appear in `tests.rs`, `tests/responses.rs` and `tests/routing.rs`. So the three token-level changes come from rustfmt, not from the builder, and change nothing:
  - closure braces dropped at `crates/gateway-s3/src/tests.rs:392`
  - trailing commas dropped at `crates/gateway-s3/src/tests/responses.rs:626` and `:710`

  No multi-line string literal changed. All 45 lines that sit inside a string are `\`-continuations, so de-indenting them cannot change the string's value.
- **No test lost.** `cargo test -p wyrd-gateway-s3 --lib -- --list` lists 97 tests on base and 97 on post, with identical names. The 49 crate-root tests are now split 11 / 23 / 15 across `tests`, `tests::responses` and `tests::routing`. Both `mod responses;` and `mod routing;` are declared (`crates/gateway-s3/src/tests.rs:30-31`), so neither file is silently left out of the build.
- **Tests pass after the move.** `cargo test -p wyrd-gateway-s3` reports 97 passed, 0 failed. I forced a rebuild of the post sources first, because a shared target dir otherwise re-lists the stale base binary.
- **No location-sensitive behaviour.**
  - Every `tracing` event in a moved module names its target explicitly (`access_log.rs:132`, `dispatch.rs:69`, `error.rs:128`, `error.rs:140`), so log targets and EnvFilter matching don't change.
  - There are no `module_path!`, `type_name`, `file!`, `include_*!` or `#[cfg]`-gated items in the moved code, and no glob imports in production modules.
  - Every public path resolves as before: `S3Config`, `S3Gateway`, `TlsIdentity` and `UNKNOWN_SERVER_VERSION` stay in `lib.rs:99-286`, and the five `pub mod`s are unchanged.
  - Nothing outside the crate refers to a relocated test path, and `.cargo/mutants.toml` has no path-keyed gateway entries.
- **The C4-verify "fail" is a harness misconfiguration, not a failing test.** The gate ran `cargo test -p wyrd-gateway-s3 --test responses --test routing` (`gate-logs/C4-verify.log`). That treats `src/tests/{responses,routing}.rs` as integration-test targets, but they are unit-test submodules, so cargo answers "no test target named `responses`". The gate never ran a test. The correct green leg is the lib-test run above, and it is green.
- **Line limits hold for every file the patch touches.** `lib.rs` is 526 lines. The largest new file is `tests/responses.rs` at 1,468 lines. The only inline test module in a touched production file is `lib.rs:525-526`.

## Findings

- NEEDS-HUMAN [impl] — **The split breaks 16 intra-doc links, against the workspace's `broken_intra_doc_links = "deny"` (`Cargo.toml:291`).**
  - Doc comments moved word-for-word into new modules still link by bare name to items that now live in sibling modules.
  - `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` goes from 7 errors on base to 23 on post.
  - The new failures:
    - `crates/gateway-s3/src/dates.rs:58`: `evaluate_conditionals`
    - `dates.rs:85` and `:334`: `iso8601`
    - `dates.rs:121`: `digits_or_empty`
    - `listing.rs:15`, `:19`, `:28` and `:442`: `http_date`
    - `listing.rs:632`: `AccessLogged` and `empty_response`
    - `bulk_delete.rs:23` and `:33`: `MAX_KEY_BYTES`
    - `dispatch.rs:33`: `MAX_DELETE_BODY_BYTES`
    - `access_log.rs:162`: `gateway_error_response`
    - `multipart.rs:10`: `parse_part_number`
    - `routing.rs:66`: `sigv4::canonical_query`
  - The fix fits within the brief's Scope without rewriting any comment: add `#[cfg(doc)] use crate::<module>::<item>;` declarations, which Scope permits as `use` declarations, in each affected module. That puts the names back in scope for rustdoc only.
  - Low severity: `cargo doc` already fails on base and no CI gate runs it. A human may waive this, but it is new link rot that this diff introduces.
- NEEDS-HUMAN [human] — **One success criterion fails if read literally.** The brief's criterion "no inline `#[cfg(test)]` module over 300 lines left in a production file" (brief.md:6) does not hold across `crates/gateway-s3/src/`:
  - `crates/gateway-s3/src/sigv4.rs:817` opens a 454-line inline test module.
  - `crates/gateway-s3/src/streaming.rs:614` opens a 687-line one.

  The patch doesn't touch either file. #1139 has "one PR per file", so the criterion is most likely meant to cover only the pieces carved out of `lib.rs`, and those pass. The human should confirm that reading at sign-off, and confirm that `sigv4.rs` and `streaming.rs` are tracked under #1139, rather than recording the criterion as met crate-wide.
- NEEDS-HUMAN [human] — **The capability matrix's source citations now point at the wrong file, and no test catches it.**
  - `crates/validate/src/matrix.rs:250-253` (the `gw!` macro) builds every row's citation as `crates/gateway-s3/src/lib.rs:<line>`. The cited lines run from 855 to 3404 (`matrix.rs:286-336`).
  - After the split, `lib.rs` is 526 lines, so every citation points past the end of the file. The cited code now lives in other modules, for example the CopyObject refusal is at `crates/gateway-s3/src/dispatch.rs:190`.
  - `crates/validate/tests/capability_matrix.rs:320` and `:341` only check the citation's prefix and line-number text, so they stay green.
  - The line numbers were already wrong on base: it cites `:1865-1871`, but the code was at base `lib.rs:2049`. The split newly makes the file part wrong as well.
  - Fixing this means editing `crates/validate`, which the brief forbids (a "crate outside crates/gateway-s3/src/ needing an edit" counts as red). The right handling is to decline it here with a follow-up issue reference under #1139, not to fix it in this PR.

## Claims I tested and could not refute

- I tried to break "behaviour unchanged" five ways and every attempt failed: name-resolution or trait-method drift, tracing target drift, string-literal whitespace drift, a lost or unwired test module, and a broken public path.
- "No test changed except in location" holds, apart from the rustfmt-required changes listed above.
- Check criterion (iii) needs every non-moved hunk listed in build-notes, which I was not given. The rustfmt test changes and the `render_contents` re-wrap will show as un-moved under `--color-moved`, so the reviewer should confirm build-notes lists them. Whether or not it does, none of them changes behaviour.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either requested lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Checked the module wiring at `crates/gateway-s3/src/lib.rs:67`, moved production blocks, retained public declarations, and test registration at `crates/gateway-s3/src/tests.rs:30`. All 49 relocated tests remain present and appear as passing in the frozen C4-ci log (97 S3 unit tests passed overall).

Validation used the supplied frozen evidence; gates were not rerun. C4-verify failed because its command selected `responses` and `routing` with `--test`, although these are unit-test submodules registered at `crates/gateway-s3/src/tests.rs:30`. C4-ci exercised both successfully. Diff coverage was unavailable; mutation testing was deferred for the move-only refactor.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object data, metadata/namespace, external access credentials, and audit/event records. Boundaries: Internet → S3 gateway (L1), and gateway → storage/namespace operations (§14.1–§14.2).

- No security findings; this diff has no security effect. The module split preserves authentication before body consumption (`crates/gateway-s3/src/dispatch.rs:49`), bounded buffering and integrity verification before bulk deletion (`crates/gateway-s3/src/bulk_delete.rs:169`, `crates/gateway-s3/src/bulk_delete.rs:177`), and XML escaping (`crates/gateway-s3/src/error.rs:38`). These retain the relevant defences under §14.4 Gateway tampering/information disclosure and §14.5 External-principal impersonation / Write-path DoS. Production function comparison found only internal visibility and formatting changes; no dependency, TLS, unsafe-code, or trust-boundary change requires a threat-model update.
- Abuse-case assertions remain active: rejected query routes still assert that no write or delete occurred (`crates/gateway-s3/src/tests/routing.rs:761`), and attacker-controlled error text remains covered by the markup-injection regression (`crates/gateway-s3/src/tests/responses.rs:17`). No abuse-case coverage was removed or weakened by relocation (§14.6–§14.7).

Reading-only review against the target threat model, SECURITY.md, relevant ADRs, patch, brief, and frozen gate evidence. No build or tests were run. `gate-logs/C4-ci.log` records all 97 S3 unit tests passing, including relocated modules. The separate C4-verify invocation failed because it requested those unit-test modules as integration targets; diff coverage was unavailable and mutation testing was deferred for the move-only refactor.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Decide whether to accept the missing diff-coverage measurement: `cargo-llvm-cov` was unavailable, so coverage is unverified; real compilation and 97 tests pass, but the complete structural check remains red (`gate-logs/C4-diff-cov.log:10`, `reviewer-tests.log:183`, `reviewer-structure.log:49`).
- [ ] C5 Causal adequacy — Finish extracting the remaining oversized test blocks: the promised crate-wide inline-test limit still fails with 453 lines in SigV4 and 686 in streaming (`crates/gateway-s3/src/sigv4.rs:818`, `crates/gateway-s3/src/streaming.rs:615`).
- [ ] T5 Judgment — Decide whether Scope may permit formatter-induced reflow and equivalent punctuation changes, or require an extraction that preserves them: the patch passes formatting but violates the explicit no-reformat rule (`brief.md:17`, `crates/gateway-s3/src/tests.rs:392`, `crates/gateway-s3/src/tests/responses.rs:625`).
- [ ] Validation — fitness-to-purpose — Confirm that the resulting operation-family boundaries reduce review/context cost enough after the outstanding structural requirement is met; line counts and green tests cannot decide maintainability (`brief.md:5`, `crates/gateway-s3/src/lib.rs:67`).
- [ ] `gate-logs/C4-diff-cov.log:10`
- [ ] **The split breaks 16 intra-doc links, against the workspace's `broken_intra_doc_links = "deny"` (`Cargo.toml:291`).**
- [ ] **One success criterion fails if read literally.** The brief's criterion "no inline `#[cfg(test)]` module over 300 lines left in a production file" (brief.md:6) does not hold across `crates/gateway-s3/src/`:
- [ ] **The capability matrix's source citations now point at the wrong file, and no test catches it.**
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [ ] size backstop — this slice is behaving oversized: patch is 637 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Re-plan: (1) also extract the inline test modules of sigv4.rs (453 lines) and streaming.rs (686), because the success criterion covers the whole crate; (2) permit rewriting intra-doc link paths to the moved items' new modules, because 16 links break under broken_intra_doc_links = deny; (3) permit rustfmt reflow of moved lines; (4) the capability-matrix citations are out of scope and tracked in getwyrd/wyrd#1146.
- By / date: Eduard Ralph (delegated to Claude) / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
