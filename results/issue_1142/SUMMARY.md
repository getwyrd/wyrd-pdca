# Result — issue 1142 / server-cli-split

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/server/src/cli.rs` is 5,468 lines: ~3,970 of production code (backend selection, the D-server connector, argument parsing, every subcommand body) plus a ~1,500-line inline `mod tests` from `cli.rs:3971`. Every CLI change reads the whole file (getwyrd/wyrd#1139).
- Success criterion: `crates/server/src/cli.rs` is split with behaviour unchanged: no file in `crates/server/src/cli*` over 2,500 lines, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/server/src/cli.rs and crates/server/src/cli/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.85s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The server CLI split removes the 5,468-line monolith without a reproduced functional regression, but exceeds the brief’s strict no-reformat scope and leaves verification caveats for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The maintenance outcome is falsifiable: bounded files, unchanged public paths and behavior, and changes confined to the CLI subtree (`brief.md:6`, `brief.md:15`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing independently restored the structural defect: 5,468 lines and an inline test module; no failing behavioral assertion is required for this refactor (`reviewer-red-green.log:5`, `brief.md:19`). |
| C3 Change | FAIL | Literal scope compliance fails: four function signatures and four test expressions were rewrapped beyond relocation/visibility changes, despite the explicit reformatting prohibition (`brief.md:15`, `target/crates/server/src/cli/args.rs:4`, `target/crates/server/src/cli/tests.rs:94`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether the remaining evidence is sufficient — diff coverage is unavailable, the frozen health-probe failure did not reproduce, and the disposable base lacks the gitlink needed for the dependency audit (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-verify.log:144`, `reviewer-ci.log:4832`). |
| C5 Causal adequacy | PASS | Extraction directly removes the oversized-module cause; production moves account for every nonblank line after visibility/wrap normalization, with no added capability probe or runtime guard (`target/crates/server/src/cli.rs:48`, `reviewer-move-audit.log:7`). |
| T1 Structure | PASS | All 18 original public CLI items remain reachable at their original paths; the split stays within server composition and introduces no new crate or dependency seam (`target/crates/server/src/cli.rs:59`, `target/crates/server/src/cli.rs:158`). |
| T2 Shape | PASS | The root is 346 lines, the largest file is 1,492 lines, and the production root now declares external tests; every file meets the 2,500-line ceiling (`reviewer-red-green.log:46`, `target/crates/server/src/cli.rs:345`). |
| T3 Runtime | PASS | Independent server tests passed 426/426, pinned workspace compilation and DST passed, and both FDB/etcd and TiKV/etcd server feature checks compiled; no changed clock, transaction or await logic was found (`reviewer-server-test.log:351`, `reviewer-ci.log:317`, `reviewer-fdb.log:124`, `reviewer-tikv.log:117`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit remains mandatory at publish, so this deferred gate creates no human clearance item (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether to authorize the eight formatter-only deviations or require a revised extraction — they preserve behavior but exceed the expressly approved move-only scope (`brief.md:15`, `reviewer-move-audit.log:1`, `reviewer-test-moves.diff:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | The maintainer must judge whether the backend/role/argument boundaries make routine CLI changes easier to navigate; line counts and passing tests cannot establish that maintenance benefit (`brief.md:5`, `target/crates/server/src/cli.rs:48`). |

Scope is the sole patch finding. The four production wraps are at `target/crates/server/src/cli/args.rs:4`, `target/crates/server/src/cli/args.rs:57`, `target/crates/server/src/cli/backend.rs:155`, and `target/crates/server/src/cli/backend.rs:169`. The four test wraps are at `target/crates/server/src/cli/tests.rs:94`, `target/crates/server/src/cli/tests.rs:140`, `target/crates/server/src/cli/tests.rs:324`, and `target/crates/server/src/cli/tests.rs:1466`. These are layout changes, not changed parameter types or assertions. Pinned rustfmt applied to the exact dedented original test body reproduces the new test file, including all 38 tests (two feature-gated); the production comparison finds no other unmatched content. This is a scope decision, not a causal implementation defect, so T5 is not tagged `[impl]`.

Independent verification supports the refactor, with the following limits:

- **PASS — structure, compilation and runtime checks.** `git stash push --include-untracked` restored the base; `git stash pop` restored identical hashes for every patch file. The structural criterion changed from red to green. The initial Rust 1.97 server run passed 426 tests with one ignored. The subsequent repository-pinned Rust 1.96 `cargo xtask ci` passed formatting, workspace Clippy/build, the server tests, conformance, statics, deployment checks and DST. Separate pinned `cargo clippy -p wyrd-server --features fdb,etcd --tests` and `--features tikv,etcd --tests` both exited zero. See `reviewer-red-green.log:1`, `reviewer-ci.log:4`, `reviewer-ci.log:4175`, `reviewer-fdb.log:125`, and `reviewer-tikv.log:118`.
- **Target-state caveat — independent full CI exited 1.** Its failed advisory-db test and dependency-pin check share one cause: `.github/advisory-db` is absent from both the synthetic base tree and index. That absence predates the patch and is outside its file set (`reviewer-target-state.log:1`, `target/xtask/tests/advisory_db.rs:65`, `reviewer-ci.log:4155`). The run recorded 2,548 passing tests, one failure and 16 ignored; the workspace test command stopped before all remaining suites. It is not a fresh full-CI pass. The frozen original-worktree gate does show the complete dependency audit and successful CI conclusion (`gate-logs/C4-ci.log:4591`, `gate-logs/C4-ci.log:5297`). No patch-caused C4 failure is established by the copied repository’s missing metadata.
- **NEEDS-HUMAN — mixed frozen verification and absent coverage.** C4-verify genuinely failed after the patch: Health/Watch returned `Unimplemented` at `target/crates/server/tests/health_probe.rs:711` (`gate-logs/C4-verify.log:144`). All 13 health-probe tests passed independently on the stashed base; the failing test also passed in the full patched server run and pinned workspace run (`reviewer-red-green.log:13`, `reviewer-server-test.log:606`, `reviewer-ci.log:3288`). Its original failure was not reproduced or assigned a proven cause. Separately, `cargo-llvm-cov` is genuinely absent, confirmed by a fresh invocation (`reviewer-coverage.log:2`); no changed-line coverage measurement exists. Neither gap is presented as verified green.
- **PASS/N/A — remaining frozen gates.** The TiKV gate records successful real compilation of both metadata and server selection arms (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). The batch-review log records three clean passes (`gate-logs/T4-batch-review.log:10`); the instance-root wrapper was adjudicated from that captured output. Mutation analysis is **N/A**, explicitly deferred because this is move-only, not evidence that mutants were killed (`gate-logs/C5-mutants.log:10`). Contribution auditing is **N/A** until its mandatory publish rerun (`gate-logs/T4-contribution.log:10`). All supplied gate logs were readable.

The affected-path prior-art check is complete. At the brief’s base, the [cli.rs history query](https://api.github.com/repos/getwyrd/wyrd/commits?path=crates%2Fserver%2Fsrc%2Fcli.rs&sha=c4644a2d92a3a4058684ecf9b65172e86ca5b54b&per_page=100) returned 60 commits, and the CLI directory had no history. I also fetched the changed-file lists for all 25 results of the closed/unmerged PR query: none touched `crates/server/src/cli.rs` or `crates/server/src/cli/`. No prior rejected split was found (`reviewer-prior-art.log:1`; full evidence in `reviewer-prior-art.json`).

All source citations were checked in `$PDCA_TARGET`; the supplied standing rubric was applied. No `INTEGRATION.md` exists in that target. The patch is restored, the stash is empty, and review artifacts remain inside the harness-owned working directory. This report is advisory and does not authorize publication or acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1142 (server-cli-split)

Scope: try to show the split of `crates/server/src/cli.rs` is not a pure move, breaks a public path, or changes behaviour. All `path:line` below are on `$PDCA_TARGET` (patched working tree; the base is `HEAD`, which matches origin/main c4644a2).

## Bottom line

I could not refute the fix. I made seven independent attempts (A1–A7); none landed. There is one real but tiny observable difference (a log `target` string), raised below for the human to accept. Neither NEEDS-HUMAN item is `[impl]`: the builder could fix neither without breaking the brief's Scope.

## Findings

- NEEDS-HUMAN [human] — **One observable runtime difference: a log event's `target` changes.** The brief's invariant says "no behaviour changes", and that is literally false in one place. `crates/server/src/cli/store.rs:283` (`tracing::warn!(monotonic_counter.recovery_unreadable_inode_counter = 1_u64)`, previously base `cli.rs:2603`) is the only `tracing` macro in the moved code without an explicit `target:`. Every other event (`custodian_role.rs:243`, `dserver_role.rs:318`, `mpu.rs:167`, `mpu.rs:410`, `s3_role.rs:103`, `store.rs:285`) pins its target. This one defaults to `module_path!()`, so the log record's `target` field changes from `wyrd_server::cli` to `wyrd_server::cli::store`.
  - **Impact is nil in practice.** `EnvFilter` matches targets by prefix, so any directive written against `wyrd_server::cli` or a parent still selects it. The OTel `MetricsLayer` does not filter on target (`crates/telemetry/src/lib.rs:127`, composed unfiltered). Nothing in the repo (docs, deploy, tests) references `wyrd_server::cli` as a log target or references this counter's name.
  - **The builder can't fix it within Scope.** Pinning `target: "wyrd_server::cli"` would be a non-permitted edit, so this needs a human to accept it. Recommended disposition: accept, and mention it in the PR description.
- **C4-verify's red is not the one the brief predicted, but the patch didn't cause it.** The brief (Verification posture) says C4-verify "has no red here by design", i.e. no failing test to flip before the fix. The log shows something else: the **post-fix GREEN leg failed** on `health_probe::checks_still_answer_with_watch_streams_held_open` (`crates/server/tests/health_probe.rs:711`, gRPC `Unimplemented`). A reviewer reading the row as "fail by design" would be right for the wrong reason. I cleared the patch anyway:
  - The test never touches `cli`. It drives `DServer::bind` in-process.
  - It reserves its probe port with a bind-then-drop helper (`health_probe.rs:73-80`), a known race where another test's gRPC server can take the port, which fits a peer that returns `Unimplemented` for `Watch`.
  - The same test passed in C4-ci (`gate-logs/C4-ci.log:3293`).
  - I re-ran `--test health_probe` on the patched tree 3/3 green (13/13 each time).
  - The flake predates this patch and is out of scope; if it isn't already tracked, file it separately.
- **Evidence gap in the gates; I closed it and found nothing.** No Check gate compiled `wyrd-server --features fdb,etcd`. C4-ci builds default features only, and `host-tikv` covers only `tikv,etcd`. The moved `#[cfg(feature = "fdb")]` arms in `backend.rs`, `custodian_role.rs`, `store.rs` and `args.rs` are what the production FDB stack runs (`xtask/src/lib.rs:115-137`). I ran `cargo clippy -p wyrd-server --tests` with each of `fdb`, `etcd`, `tikv`, `fdb,etcd` and `tikv,fdb,etcd`: all clean, zero warnings. With `tikv,fdb,etcd`, `cargo test -p wyrd-server --lib cli::` passes 40/40, including the 4 backend-gated tests now in `crates/server/src/cli/tests.rs`.
- **Informational only (not raised for action): a misplaced doc comment moved files, verbatim.** `crates/server/src/cli/dserver_role.rs:3-4` holds the 2-line "Resolve the metadata backend from config…" doc fragment. In base (`cli.rs:185-186`) it was already attached to the health-bind function rather than to `resolve_backend`, which is now `backend.rs:65` and has no doc. The move carried it over unchanged, which is right under "no comment rewrites", but it now sits in a different file from the function it describes. Worth a follow-up issue; not this PR.

## Refutation attempts that failed

- **A1 — Is it really move-only?** I compared every original line against the new files (ignoring whitespace), in order. All 5,468 base lines land in exactly one destination, with no duplicates and no losses. The only lines that aren't moved verbatim are:
  - the `mod` / `use` / `pub use` declarations (`crates/server/src/cli.rs:48-79`, `:345-346`, and `use super::*;` at line 1 of each submodule);
  - the `pub(super)` widenings on moved items and their fields;
  - rustfmt re-wrapping, forced by the 4-column dedent of `tests` and the longer `pub(super)` signatures (`cargo fmt --check` gates CI). The wrapped spots are `args.rs:4-8`, `args.rs:57-60`, `backend.rs:155-157`, `backend.rs:169-170`, `tests.rs:94`, `tests.rs:140-141`, `tests.rs:324` and `tests.rs:1467`. Tokens are identical apart from rustfmt's trailing commas in the 3 signatures it now splits one parameter per line.
- **A2 — Did any `#[cfg]` or doc comment come loose at a cut?** I inspected all 19 cut points. Every cut falls on a blank line or at the start of a doc block. No `#[cfg(feature = …)]` or `#[cfg(any(test, …))]` was separated from its item.
- **A3 — Did a public path break?** Base `cli.rs` has 18 top-level `pub` items (plus one `pub(crate)`, `LEASE_TTL_MILLIS`, which stays in `cli.rs`). `run` stays in `cli.rs`; the other 17 are re-exported at `crates/server/src/cli.rs:59-68`. Nothing was widened to `pub`.
- **A4 — Did any test change, disappear or get renamed?** The test bodies are the same lines in the same order. `cargo test -p wyrd-server --lib -- --list` gives the same 86 tests in base and patched builds, all still under `cli::tests::`. `#[cfg(test)] mod tests;` is at `cli.rs:345-346`.
- **A5 — Could glob imports change name resolution?** The submodules see exactly what the old single module saw: `use super::*` brings in all of `cli`'s imports, nothing else is imported, and the std prelude ranks below glob imports in both cases. An ambiguity would have been a compile error, and every feature combination compiles (above).
- **A6 — Did any file path or path-keyed config go stale?**
  - CI path filters use `crates/server/**` (`.github/workflows/fdb-conformance.yml:43`, `fdb-image.yml:40`), so there's no blind spot.
  - `xtask/tests/readme_dev_section.rs:73` still finds `Some("demo")` in `cli.rs`.
  - The `.cargo/mutants.toml` `cli\.rs:375` exclusion and the roughly 80 `cli.rs:NNN` citations elsewhere were already stale on base (for example, `chunk_id_minter` was at base `cli.rs:2621`). That's existing debt, not something this diff introduced.
- **A7 — Did rustdoc get worse?** I ran `cargo doc -p wyrd-server --no-deps --document-private-items` on base and on the patch. The diagnostics are the same multiset: 20 pre-existing link diagnostics in `cli` files, none new, none lost.

Size criteria: the largest file is `crates/server/src/cli/tests.rs` at 1,492 lines (limit 2,500). No inline `#[cfg(test)]` module is left in a production file. `patch.diff` touches only `crates/server/src/cli.rs` and `crates/server/src/cli/`.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. The public CLI paths are preserved by the re-exports at `crates/server/src/cli.rs:59`; comparison against the patch's original source found unchanged implementation and test logic, with internal visibility and extraction-related formatting changes. The relocated tests remain connected through `crates/server/src/cli.rs:345` and retain their assertions and feature conditions in `crates/server/src/cli/tests.rs:1`.
- No actionable reuse, simplification, or efficiency findings in the module split at `crates/server/src/cli.rs:48`; no duplicated implementation or additional runtime work was introduced.

Validation context: frozen `C4-ci` and `host-tikv` passed. `C4-verify` failed at the health Watch assertion in `crates/server/tests/health_probe.rs:711`; that same test passed in `C4-ci` and exercises the unchanged DServer path directly. There is no evidence tying that failure to this diff. Diff coverage was unavailable, and mutation testing was deferred for the move-only refactor. No builds were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment data, metadata/commit state, leases/fencing, S3 credentials, audit events. Boundaries: admin CLI, Internet→gateway, gateway/custodian→D servers, metadata/coordination (§14.1–14.2; relocation only).

- No security findings; no security effect identified in this diff. Comparing the supplied patch with the target shows relocated code plus module wiring, visibility changes and whitespace/line wrapping. Private modules and public re-exports preserve the existing entry points (`crates/server/src/cli.rs:48`, `crates/server/src/cli.rs:59`). No dependency, feature, build-script, CI-action or unsafe-code additions affect §14.5 Supply-chain compromise or Malformed / malicious fragment parse.
- The relocated defences retain their checks and ordering: expired-pending GC defaults to deferral (`crates/server/src/cli/custodian_role.rs:184`); restore grace and reconstruction fencing remain passed through (`crates/server/src/cli/custodian_role.rs:843`, `crates/server/src/cli/custodian_role.rs:1104`); S3 credentials remain required and chunk-size validation precedes opening storage (`crates/server/src/cli/s3_role.rs:23`, `crates/server/src/cli/s3_role.rs:168`). These preserve the existing §14.5 Premature GC, Split-brain custodian, External-principal impersonation and Write-path DoS protections. No boundary or mitigation change requires a threat-model update.
- All 40 relocated test bodies and their attributes retain their assertions, including rejection of invalid chunk sizes before storage access (`crates/server/src/cli/tests.rs:503`, `crates/server/src/cli/tests.rs:593`). No weakened assertion or new abuse-case coverage requirement was identified under §14.6–14.7.

Read-only review; no builds or tests run. Frozen evidence records C4-ci passing, but C4-verify fails at the unchanged health-probe Watch assertion (`crates/server/tests/health_probe.rs:711`); that test directly exercises DServer rather than the relocated CLI. Diff coverage was unavailable. These limitations do not establish a security regression in this diff.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Decide whether the remaining evidence is sufficient — diff coverage is unavailable, the frozen health-probe failure did not reproduce, and the disposable base lacks the gitlink needed for the dependency audit (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-verify.log:144`, `reviewer-ci.log:4832`).
- [x] T5 Judgment — Decide whether to authorize the eight formatter-only deviations or require a revised extraction — they preserve behavior but exceed the expressly approved move-only scope (`brief.md:15`, `reviewer-move-audit.log:1`, `reviewer-test-moves.diff:1`).
- [x] Validation — fitness-to-purpose — The maintainer must judge whether the backend/role/argument boundaries make routine CLI changes easier to navigate; line counts and passing tests cannot establish that maintenance benefit (`brief.md:5`, `target/crates/server/src/cli.rs:48`).
- [x] **One observable runtime difference: a log event's `target` changes.** The brief's invariant says "no behaviour changes", and that is literally false in one place. `crates/server/src/cli/store.rs:283` (`tracing::warn!(monotonic_counter.recovery_unreadable_inode_counter = 1_u64)`, previously base `cli.rs:2603`) is the only `tracing` macro in the moved code without an explicit `target:`. Every other event (`custodian_role.rs:243`, `dserver_role.rs:318`, `mpu.rs:167`, `mpu.rs:410`, `s3_role.rs:103`, `store.rs:285`) pins its target. This one defaults to `module_path!()`, so the log record's `target` field changes from `wyrd_server::cli` to `wyrd_server::cli::store`.
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [x] size backstop — this slice is behaving oversized: production logic is 436 KB, tests 65 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted. §6 cleared:
  (1) Evidence is sufficient for a move-only refactor. Wyrd CI was green, batch review and host-tikv passed, the adversary compiled every fdb/etcd/tikv feature combination clean, and every span is accounted for by split.py. C4-verify's failure is a pre-existing port-race flake in health_probe.rs (bind-then-drop): it passed in C4-ci and 3/3 on a re-run.
  (2) Formatter-only deviations are accepted: rustfmt reflows moved lines, and that is unavoidable.
  (3) The backend/role/argument/subcommand files follow the brief's seams, and cli.rs is now 346 lines.
  (4) Log target change accepted (decided by the human): the counter event at cli/store.rs:283 now reports target wyrd_server::cli::store instead of wyrd_server::cli. EnvFilter matches by prefix, the metrics layer doesn't filter on target, and nothing references the old target. Noted in the PR description.
  (5) Diff coverage is unmeasured: cargo-llvm-cov is not installed on this host.
  (6) The size backstop fires on relocated code; the brief keeps the size on purpose ("Size budget: accepted — move-only refactor").
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph (delegated to Claude) / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
