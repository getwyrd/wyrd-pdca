# Result — issue 1164 / deny-unmaintained-scope-all

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: cargo-deny 0.22.0 changed the default of an unset `[advisories] unmaintained` from `all` to `workspace`, which means only advisories against wyrd's own crates. CI installs the latest cargo-deny (0.22.x) through `taiki-e/install-action` with no version pin (`.github/workflows/ci.yml:109-111` at `359fbbe`, now install-action v2.90.11). Neither advisory config sets the key: `deny.toml`'s `[advisories]` (`:61-89`) and `deny-all-features.toml`'s (`:41-…`). Every crate wyrd links is transitive, so in CI both advisory walls now report no unmaintained advisories at all. The waivers that exist only because transitive unmaintained crates used to be reported have gone dead: bincode RUSTSEC-2025-0141 (`deny.toml:79-83`, `deny-all-features.toml:108`), chrono RUSTSEC-2026-0543 (`deny.toml:84-88`, `deny-all-features.toml:109`) and rustls-pemfile RUSTSEC-2025-0134 (`deny-all-features.toml:136`). This is the same blind spot #543 closed for `unsound`.
- Success criterion: 
  - **Config.** Both `deny.toml` and `deny-all-features.toml` set `unmaintained = "all"` as an active (uncommented) key inside their `[advisories]` table. Each has a comment giving the reason: the `unsound = "all"` reasoning, citing #1164.
  - **Test.** The existing #543 test `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception` in `xtask/tests/fdb_harness.rs` asserts the **active** setting, not a substring. Its check strips `#` comments, looks only between the `[advisories]` header and the next table header, and requires a key line `unmaintained = "all"`. It must fail when EITHER config, independently (with the other config left correct):
    - has the line removed,
    - has it commented out, or
    - has it set to another value (e.g. `"workspace"`).
  - **Self-check.** The test proves its own check is not a substring match: the same helper is run on in-test synthetic config strings (commented-out, absent, `"workspace"`, and the key placed under a different table) and must reject each, and accept the real line.
  - **`unsound`.** The existing `unsound = "all"` check in the same loop goes through the same helper, because it shares the weakness (`:1297` is a raw `cfg.contains`).
  - **Deny walls.** On the pinned advisory DB, at `origin/main` = `359fbbe`, both walls stay `advisories ok` with the existing waivers unchanged:
    - `cargo deny --offline check advisories` (default graph),
    - `cargo deny --offline --all-features --config deny-all-features.toml check advisories`.

    The waiver for RUSTSEC-2025-0141 is *used*: there is no `advisory-not-detected` warning for it.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - **Configs.** Set `unmaintained = "all"` in `[advisories]` of `deny.toml` and of `deny-all-features.toml`, next to each file's `unsound = "all"` (`deny.toml:77`, `deny-all-features.toml:53`). Give each a reason comment citing #1164.
  - **Test helper.** In `xtask/tests/fdb_harness.rs`, add a small private helper that answers "does this config's `[advisories]` table actively set `<key> = "all"`?". It strips each line's `#` comment, considers only the lines between `[advisories]` and the next line that starts with `[`, and compares the trimmed key line. Hand-roll it over the string `read()` (`:59-62`) already returns. Do **not** add a `toml` dev-dependency.
  - **Test loop.** Route the existing `unsound` check and the new `unmaintained` check through the helper in the existing `for (name, cfg)` loop of `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`. Use the same message style. Add the synthetic self-check of the helper inside that same test function.

  **Out of scope:**
  - Any `ignore` entry. No waiver is added, removed or reworded: on the pinned DB, `all` surfaces nothing the existing waivers do not cover.
  - The `unknown-advisory` / `advisory-not-detected` warning for RUSTSEC-2026-0543. The pinned DB (2026-10-28) predates that ID. It is a warning on base, it is unchanged by this fix, and the next pin bump clears it.
  - The CI workflow and its cargo-deny version. #1154 owns the install-action bump.
  - Any other cargo-deny 0.22 default change.
  - Any other substring check in `fdb_harness.rs` (e.g. the waiver-inheritance `contains("RUSTSEC-2025-0141")` at `:1280-1284`).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1164 restores whole-graph unmaintained-advisory checks in both deny configurations; no implementation defect was found, but whole-tree and cargo-deny 0.22.x verification remain open.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Both configurations and the shared active-setting assertion have explicit acceptance criteria and approved scope; the carry-forward correction supersedes the earlier inaccurate scope description (`brief.md:9`, `brief.md:73`, `brief.md:80`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing both configuration fixes while retaining the regression test produces the expected missing-setting failure; restoring them passes (`reviewer-evidence/red-green.log:35`, `reviewer-evidence/red-green.log:69`; `xtask/tests/fdb_harness.rs:1339`). |
| C3 Change | PASS | Both advisory policies explicitly cover the whole graph, with parsed ignore lists unchanged from base; the revised rationale addresses the prior review (`deny.toml:79`, `deny.toml:86`, `deny-all-features.toml:55`, `deny-all-features.toml:62`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a complete whole-tree gate result before sign-off — focused red→green succeeds, but the frozen CI gate timed out after 7200 seconds in server tests, leaving later stages unverified (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3430`, `reviewer-evidence/red-green.log:381`). |
| C5 Causal adequacy | PASS | The actual dependency graph regains transitive advisory detection: narrowing scope makes bincode/rustls-pemfile ignores unused, while whole-graph scope uses them; no capability probe or runtime symptom guard is introduced (`reviewer-evidence/deny.toml-workspace.log:8`, `reviewer-evidence/deny-all-features.toml-workspace.log:10`, `reviewer-evidence/deny-default-no-ignore.log:2`; `deny.toml:86`). |
| T1 Structure | PASS | The change respects the existing configuration/test boundary, with one private shared helper and no new dependency or production seam (`xtask/tests/fdb_harness.rs:1233`, `xtask/tests/fdb_harness.rs:1326`). |
| T2 Shape | PASS | Commented, absent, narrowed, and misplaced settings cannot satisfy the intended check; all 12 independent key/config mutations fail, and formatting, spelling, and xtask clippy pass (`xtask/tests/fdb_harness.rs:1362`, `reviewer-evidence/red-green.log:73`, `reviewer-evidence/summary.log:6`). |
| T3 Runtime | N/A | No application runtime, concurrency, clock, protocol, or persistence behavior changes; the Rust additions are confined to the integration test (`xtask/tests/fdb_harness.rs:1233`, `xtask/tests/fdb_harness.rs:1264`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so the deferred row is neither green nor a human blocker (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The approved scope and settled #1166 deferral are respected; merged history was checked by all three affected paths, and none of the 25 closed-unmerged PRs touches those paths (`brief.md:80`, `deny.toml:85`, `reviewer-evidence/prior-art.json:2`, `reviewer-evidence/prior-art.json:420`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm fitness on CI's actual cargo-deny 0.22.x — that dependency version was not exercised; local behavioral evidence uses 0.20.2 with explicit scopes, so the live default-change outcome remains owed (`reviewer-evidence/summary.log:12`, `.github/workflows/ci.yml:109`, `brief.md:59`). |

Source citations without an evidence-directory prefix are relative to `$PDCA_TARGET`; bundle and log citations are relative to this report. The target's tracked diff is byte-identical to `patch.diff` after all temporary mutations (`reviewer-evidence/summary.log:3`).

The independent checks support the fix on the real dependency graph. The entire affected harness passes: 30 tests, including the synthetic helper cases (`reviewer-evidence/fdb-harness.log:36`). Removing, commenting, or changing either `unmaintained` or `unsound` to `workspace`, independently in each file, produces exit 101; the final restored tree passes (`reviewer-evidence/red-green.log:73`, `reviewer-evidence/red-green.log:373`). Both unchanged-waiver configurations return `advisories ok` using cargo-deny 0.20.2 and RustSec commit `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239` (`reviewer-evidence/advisory-db-pin.log:2`, `reviewer-evidence/deny.toml-all.log:14`, `reviewer-evidence/deny-all-features.toml-all.log:18`). Only the pre-existing chrono unknown/unused warnings remain. Removing the default ignores produces the bincode error and exit 1 (`reviewer-evidence/deny-default-no-ignore.log:2`). The corrected direct-dependency wording agrees with the [official cargo-deny scope definition](https://embarkstudios.github.io/cargo-deny/checks/advisories/cfg.html#unmaintained).

The outstanding verification is not a demonstrated patch defect. The frozen whole-tree log reaches workspace tests and stops with five `request_capacity_planes` tests still running; it contains no completed deny/conformance/DST result (`gate-logs/C4-ci.log:573`, `gate-logs/C4-ci.log:3435`). Separately, my full `cargo test -p xtask` attempt fails because this disposable copy omits the advisory-db gitlink required by the unchanged test at `xtask/tests/advisory_db.rs:67` (`reviewer-evidence/xtask-tests.log:82`). The pinned database was fetched into the disposable target for the direct advisory checks; no missing gitlink was fabricated and no test was weakened. This is a target-state caveat, not a C4 FAIL.

The remaining frozen rows have readable evidence and do not require missing-oracle escalation:

- **C4-verify — PASS, green-only in the frozen run:** the log shows the xtask suites passing and explicitly disclaims an isolated red (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:100`). The independent config-stash and mutation runs above supply the relevant red legs.
- **C4-diff-cov / C5-mutants — N/A:** there are no production Rust lines to measure and no generated mutants; these results do not independently establish behavioral coverage (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C5-mutants.log:11`).
- **T4-batch-review / host-tikv — PASS from frozen evidence:** three review passes report no findings, and both feature clippy invocations finish successfully (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). These were not independently rerun. Contribution validation remains N/A until its mandatory publish rerun.

Prior art is settled for this review. Path-filtered merged history at `359fbbe` confirms the #543/#544 precedent and later waiver/database changes; closed PR searches used each affected filename and `unmaintained`. A separate changed-file audit of all 25 returned closed-unmerged PRs found zero matching paths, including renamed paths (`reviewer-evidence/prior-art.json:138`, `reviewer-evidence/prior-art.json:420`). No rejected competing implementation was found. The dead-ignore fail-open concern remains resolved for this patch by the tracked #1166 deferral.

The two sign-off decisions have concrete completion steps. Run `cargo xtask ci` in a complete checkout and retain its final result, investigating the server-test timeout if it recurs. For fitness validation, inspect the PR's `rust` job or run `cargo deny --version`, `cargo xtask advisories`, and both advisory commands from `brief.md:17` with the actual 0.22.x tool and pinned database: both walls must finish successfully, and neither RUSTSEC-2025-0141 nor RUSTSEC-2025-0134 may appear in an `advisory-not-detected` warning. The existing chrono warning is explicitly outside this patch's scope (`brief.md:43`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1164 (`deny-unmaintained-scope-all`)

**Verdict: I could not refute the fix.** I re-ran the evidence on the production path myself, including on the cargo-deny version CI actually resolves (0.22.3), and attacked the helper, the comments and the gate rollup. Only one gate-process claim needs a human decision. Everything else held.

- **Red→green of the test, re-run (could not refute).** In a scratch copy of `$PDCA_TARGET`, `cargo test -p xtask --test fdb_harness the_shipped_artifact_wall_carries_no_off_by_default_backend_exception` passes on the patched tree. It goes RED with the pre-fix `deny.toml`/`deny-all-features.toml` (`git stash` of the two configs only), failing at `xtask/tests/fdb_harness.rs:1339`. I also broke `deny.toml:86` and `deny-all-features.toml:62` one file at a time, with the other file left correct. Five breakages per file: line removed, commented out, set to `"workspace"`, set to `"transitive"`, and moved under a new `[graph]` table after `[advisories]`. All ten runs are RED and name the broken file. Commenting out `unsound = "all"` at `deny.toml:78` or `deny-all-features.toml:54` is RED as well. The commented-out variants are exactly the ones the old raw `cfg.contains` would have passed. The test reads the real configs through `read()`; it does not check a mirror or a copy.
- **Production-path red→green on cargo-deny 0.22.3 (could not refute; the brief's "deferred off-Check" claim is now shown locally).** I built cargo-deny 0.22.3 (released 2026-12-03, the latest 0.22.x) from crates.io into scratch. Then I ran it `--offline` against advisory-db pinned at `40f5be6fb12e…` (2026-10-28), the brief's pin:
  - **Default wall, before the fix:** `advisory-not-detected` for RUSTSEC-2025-0141 and RUSTSEC-2026-0543.
  - **Default wall, patched:** only RUSTSEC-2026-0543.
  - **All-features wall, before the fix:** `advisory-not-detected` for RUSTSEC-2025-0134, RUSTSEC-2025-0141 and RUSTSEC-2026-0543.
  - **All-features wall, patched:** only RUSTSEC-2026-0543.
  - All four runs end in `advisories ok`.
  - **Patched default config with `ignore = []`:** `error[unmaintained]: Bincode is unmaintained … RUSTSEC-2025-0141`. So under 0.22, `all` really does surface the transitive crate.
  - **Falsifiability (a) on 0.20.2:** reproduces as briefed (`workspace`: 0141 + 0543; `all`: 0543 only).
  - The remaining 0543 warning is the brief's declared out-of-scope pin artefact.
- NEEDS-HUMAN [human] — **`check-gates.json` rolls up `"overall": "pass"` although the gating C4-ci row is `unverifiable` (7200 s timeout).** `gate-logs/C4-ci.log:3430-3439` shows the run hung in `cargo test --workspace`, in `crates/server/tests/request_capacity_planes.rs` (five tests running for more than 60 s). That was before the xtask tests and before any `cargo deny` step. So no Check gate ever ran the deny walls, and the brief's "Deny walls" success criterion had no gate evidence in this bundle. The rollup overstates what was verified. This is not a refutation of the fix:
  - the hanging test is in a file this diff does not touch (the diff is two TOMLs plus `xtask/tests/fdb_harness.rs`), so it looks like an environment fault;
  - C4-verify ran `cargo test -p xtask` green;
  - I reproduced both walls on 0.20.2 and 0.22.3 above.

  A human should decide whether to accept with C4-ci provisional or re-run it. The C4-ci steps that never ran are the rest of the workspace tests, deny for licenses/bans/sources, machete and conformance.
- **Comment accuracy after the iteration-1 carry-forward (could not refute).** The comments at `deny.toml:79-85` and `deny-all-features.toml:55-61`, and the test comment and messages at `xtask/tests/fdb_harness.rs:1314-1345`, now say that `workspace` means DIRECT dependencies of our crates. That matches cargo-deny 0.22.3's own filter (crate source `src/advisories.rs`, the `Scope::Workspace` arm): a hit counts only if one of the crate's direct dependents is a workspace member. Its CHANGELOG puts the default flip in 0.22.0 (PR#924), as the comment says. `cargo tree -i <crate> --all-features --target all` confirms each waived crate sits at depth 2 or more:
  - bincode ← madsim ← wyrd-dst / madsim-etcd-client / …
  - chrono ← madsim-tonic ← wyrd-proto / wyrd-chunkstore-grpc
  - rustls-pemfile ← tonic 0.10.2 ← tikv-client 0.4.0 ← wyrd-metadata-tikv

  So "TRANSITIVE, deeper than that" holds. No stale "only our own crates" wording remains anywhere else in the repo. The #1166 fail-open is the single line the carry-forward asked for, and it is a settled deferral, so I don't re-raise it.
- **False-accept attacks on `advisories_scope_is_all` (`xtask/tests/fdb_harness.rs:1233-1251`) (could not refute).**
  - Duplicate key: `unmaintained = "all"` followed by `unmaintained = "workspace"`. The helper returns true on the first line, but cargo-deny 0.20.2 refuses the config (`failed to parse config … duplicate key: unmaintained`), so the wall fails closed.
  - Valid TOML spellings the helper doesn't parse (`[ advisories ]`, `'all'`, quoted keys, top-level dotted `advisories.unmaintained`) make the test reject a correct config. That direction is fail-closed (a red test), not a silent pass.
  - Comment stripping can't eat the inspected value, because the four valid scope values contain no `#`.
  - I found no config text the helper accepts while cargo-deny would run with a scope other than `all`, apart from a multi-line string literal carrying the line, which is contrived.
- **Informational only, not a refutation and not routed back.** The self-check at `xtask/tests/fdb_harness.rs:1350-1390` tests value strictness only against `"workspace"`. I compiled a standalone copy of the helper and changed its comparison to `v.trim() != "\"workspace\""`. That regression passes every synthetic case and both real configs, but it accepts `unmaintained = "none"`, which turns the scope off entirely. C5-mutants cannot see this, because cargo-mutants does not mutate `tests/*.rs` (`gate-logs/C5-mutants.log`: "No mutants to filter"). Adding `"none"` to the reject list would close it. The brief's self-check spec (commented out / absent / `"workspace"` / other table) is met as written, and today's helper correctly rejects `"transitive"` on the real configs, as verified above.
- **Rubric and scope sweep (nothing to raise).** No `toml` dev-dependency was added. The checks stay in the existing test function and loop. No `ignore` entry and no workflow was touched. None of the rubric's recurring defect classes (protocol input, grammar strictness, serialization identity, transactions, await discipline, probes, test fidelity, workflow edits) applies to a cargo-deny config plus a static test. Docs currency is not triggered, because the change adds no port, API operation, RPC, CLI flag or persisted field.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues. Both configs actively set `unmaintained = "all"` (`deny.toml:86`, `deny-all-features.toml:62`). The shared helper checks the advisory table, strips comments, and matches the complete key/value (`xtask/tests/fdb_harness.rs:1233`); both scope assertions use it, with positive and negative synthetic cases (`xtask/tests/fdb_harness.rs:1330`, `xtask/tests/fdb_harness.rs:1350`).

Validation: independently parsed both target configs as TOML. Frozen C4-verify evidence reports passing xtask tests (green-only). C4-ci remains unverifiable after its 7200-second timeout in server capacity tests; this review does not establish a completed CI or deny-wall run.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: supply-chain integrity protecting §14.1 assets through build-time dependency admission (§14.3, §14.5, §14.7); no runtime §14.2 boundary changes.

No security findings. The diff strengthens the existing supply-chain defence.

- `deny.toml:86` and `deny-all-features.toml:62` explicitly enable whole-graph unmaintained-advisory checks. Existing unsound-advisory scope and waivers remain intact; no dependency, feature, build script or CI action is added. This supports §14.5 **Supply-chain compromise** and the §14.7 **Supply-chain** test mapping without requiring a threat-model update.
- `xtask/tests/fdb_harness.rs:1233`, `xtask/tests/fdb_harness.rs:1326` and `xtask/tests/fdb_harness.rs:1362` strengthen regression protection: both configurations must actively set both scopes, and synthetic cases reject commented, absent, narrowed and misplaced settings. The helper reads repository configuration, introduces no runtime untrusted-input boundary, and preserves the relevant defence-testing intent of §14.6–§14.7.

Evidence limit: `gate-logs/C4-verify.log` records passing xtask tests with green-only verification. `gate-logs/C4-ci.log` records a 7,200-second timeout during workspace tests, before advisory-wall results; this review therefore does not claim both walls passed. No builds or tests were run for this reading review.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Obtain a complete whole-tree gate result before sign-off — focused red→green succeeds, but the frozen CI gate timed out after 7200 seconds in server tests, leaving later stages unverified (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3430`, `reviewer-evidence/red-green.log:381`).
- [x] Validation — fitness-to-purpose — Confirm fitness on CI's actual cargo-deny 0.22.x — that dependency version was not exercised; local behavioral evidence uses 0.20.2 with explicit scopes, so the live default-change outcome remains owed (`reviewer-evidence/summary.log:12`, `.github/workflows/ci.yml:109`, `brief.md:59`).
- [x] **`check-gates.json` rolls up `"overall": "pass"` although the gating C4-ci row is `unverifiable` (7200 s timeout).** `gate-logs/C4-ci.log:3430-3439` shows the run hung in `cargo test --workspace`, in `crates/server/tests/request_capacity_planes.rs` (five tests running for more than 60 s). That was before the xtask tests and before any `cargo deny` step. So no Check gate ever ran the deny walls, and the brief's "Deny walls" success criterion had no gate evidence in this bundle. The rollup overstates what was verified. This is not a refutation of the fix:
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [x] **The prescribed assertion precedent does not guarantee the promised regression protection.** `brief.md:8` promises failure if either config returns to the default; `brief.md:26,34` directs Do to mirror the existing #543 assertion. In the target, `xtask/tests/fdb_harness.rs:1297` uses raw `cfg.contains(...)`, and its reader (`:59-61`) preserves comments. In-memory checks against both target configs showed that adding then commenting out `unmaintained = "all"` satisfies the analogous substring assertion while TOML parsing confirms `[advisories].unmaintained` is unset. The local deny run would also remain green under the 0.20.2 caveat already acknowledged at `brief.md:12`. Revise the brief to require a comment/section-aware assertion of the active setting, within the existing test. Require RED when either config's setting is removed or commented out independently, keeping the other config correct; reverting both together (`brief.md:27`) cannot establish protection for each one.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted 2026-12-07. C4-ci timeout is the known request_capacity_planes hang #835 (gate-logs/C4-ci.log:3430-3439), not reachable from a deny.toml/deny-all-features.toml/xtask-test patch; focused red->green passes. cargo-deny 0.22 (CI's version) fitness is owed to the PR's own CI run. The rollup reporting overall pass with C4-ci unverifiable is a wyrd-pdca gate defect, tracked separately. Plan-review item (comment-aware assertion) resolved: patch strips # comments before matching (fdb_harness.rs).
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
