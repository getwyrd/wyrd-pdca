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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.72s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1164 fix restores whole-graph unmaintained-advisory checks in both configs; the exercised behavior passes, but the new scope explanation needs correction and live cargo-deny 0.22.x confirmation remains outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Both configs, active-setting regression checks, unchanged waivers, and the green-only gate arrangement have explicit acceptance criteria and recorded scope approval (`brief.md:9`, `brief.md:73`). |
| C2 Reproduction (red pre-fix) | PASS | The compiled patched regression fails against stashed pre-fix configs; explicit `workspace` also makes the bincode waiver unused on the real dependency graph (`reviewer-reproduction.log:12`, `reviewer-deny.log:54`). |
| C3 Change | PASS | The three-file patch stays within the approved config/test scope, preserves waivers, and asserts both keys independently (`deny.toml:83`, `deny-all-features.toml:58`, `xtask/tests/fdb_harness.rs:1326`). |
| C4 Verification (red→green) | PASS | Independent stash/pop and 12 single-key mutations establish regression sensitivity; all 30 affected-suite tests and both pinned-DB audits pass with cargo-deny 0.20.2; broader CI is supported by frozen evidence (`reviewer-reproduction.log:293`, `reviewer-fdb-harness.log:36`, `reviewer-deny.log:18`, `gate-logs/C4-ci.log:5298`). |
| C5 Causal adequacy | PASS | Explicit whole-graph scope removes reliance on the narrowed default; real bincode detection returns under `all`, and removing its waiver produces an unmaintained error; no capability probe or runtime symptom guard is introduced (`deny.toml:83`, `deny-all-features.toml:58`, `reviewer-deny.log:94`). |
| T1 Structure | PASS | The private helper remains in the existing integration-test file and adds no dependency, production seam, or architectural obligation (`xtask/tests/fdb_harness.rs:1233`, `patch.diff:34`). |
| T2 Shape | PASS | The check distinguishes active table settings from comments and misplaced keys, with positive and negative self-checks; independent formatting, typo, and diff checks pass (`xtask/tests/fdb_harness.rs:1236`, `xtask/tests/fdb_harness.rs:1348`). |
| T3 Runtime | PASS | Both actual dependency graphs audit successfully against pin `40f5be6`; neither emits an unused bincode/rustls-pemfile waiver warning, and only the documented chrono warning pair remains (`reviewer-deny.log:18`, `reviewer-deny.log:34`, `brief.md:43`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so the deferred row supplies no current artifact verdict (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Correct the new claim that `workspace` checks only Wyrd's own crates — it checks direct dependencies of workspace crates, so the rationale misstates the audit boundary (`deny.toml:79`, `deny-all-features.toml:55`; executable counterexample `reviewer-deny.log:186`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the PR's live cargo-deny 0.22.x CI result and accept the restored audit coverage — this reviewer exercised 0.20.2 with explicit scopes, so the changed-default tool version remains unexercised (`brief.md:30`, `brief.md:59`, `reviewer-deny.log:14`). |

The functional fix is supported by independent executable evidence. The patched test binary reads the checkout at runtime (`xtask/tests/fdb_harness.rs:59`): it failed after `git stash`, passed after `git stash pop`, and failed for removal, commenting-out, and `workspace` replacement of each key in each config while the other config stayed intact. The patch was restored byte-for-byte (`reviewer-reproduction.log:293`). Both advisory commands passed against the actual repository graphs and the exact database pin. On the default graph, explicit `workspace` produced two unused-advisory warnings; `all` produced only the existing chrono warning; `all` without ignores failed specifically on bincode (`reviewer-deny.log:54`, `reviewer-deny.log:77`, `reviewer-deny.log:94`).

The explanation needs a narrow factual correction. Cargo-deny's [official scope documentation](https://embarkstudios.github.io/cargo-deny/checks/advisories/cfg.html#unmaintained) defines `workspace` as direct dependencies of workspace crates; its [0.22.0 changelog](https://github.com/EmbarkStudios/cargo-deny/blob/main/CHANGELOG.md#0220---2026-11-19) confirms the default changed from `all`. A separate control using the real tool and pinned database reported RUSTSEC-2025-0141 for direct external dependency `bincode = "=1.3.3"` despite `unmaintained = "workspace"` (`reviewer-deny.log:186`). Update the newly added rationale to distinguish direct dependencies from deeper transitive dependencies; `all` remains the correct fix. The control demonstrates scope semantics, not live 0.22.x verification. No change to waivers or previously settled scope decisions is requested.

The broader-suite limitation belongs to the disposable target state. Its source patch matches the supplied diff, but its single-commit snapshot omits the `.github/advisory-db` gitlink. Consequently, independent `cargo test --offline --locked -p xtask` stopped at the pre-existing gitlink assertion (`xtask/tests/advisory_db.rs:67`, `reviewer-xtask.log:82`), not at changed code. The complete affected `fdb_harness` suite passes. The database clone was separately pinned to the SHA recorded by the frozen gate, permitting both real advisory audits. This is not a C4 patch failure.

The remaining frozen gate evidence has appropriate limits. `C4-ci` records formatting, lint/build/test, dependency audits, conformance, and final success (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:4594`, `gate-logs/C4-ci.log:5298`). `C4-verify` explicitly supplies green-only evidence (`gate-logs/C4-verify.log:100`); the independent reproduction above supplies the missing red. Diff coverage is N/A because no production Rust changed (`gate-logs/C4-diff-cov.log:12`), and mutation scanning generated no applicable mutants (`gate-logs/C5-mutants.log:11`). The batch review records three clean passes (`gate-logs/T4-batch-review.log:10`), and both TiKV clippy invocations finish successfully (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). No absent instance-root wrapper is treated as a defect.

Prior art was checked using all three affected paths in closed-work searches, including an explicit closed/unmerged search, with actual changed-file lists checked for [#544](https://github.com/getwyrd/wyrd/pull/544), [#1088](https://github.com/getwyrd/wyrd/pull/1088), and [#987](https://github.com/getwyrd/wyrd/pull/987). The #544 patch establishes the existing `unsound` assertion as precedent. Path-named searches returned 28 merged PRs and no closed/unmerged matches; the `unmaintained` search returned existing related work, with no competing implementation found. The queries and results are preserved in `reviewer-prior-art.json`. The supplied standing rubric was applied; no clock, protocol, persistence, global-state, or workflow-filter surface changes here. No `INTEGRATION.md` was supplied or present in the target to add further enumerated human-only items.

For the remaining human decision, inspect the PR's `rust` job running cargo-deny 0.22.x, or run `cargo deny --offline check advisories` and `cargo deny --offline --all-features --config deny-all-features.toml check advisories` on that version with the pinned database. Confirm both finish `advisories ok` and neither reports `advisory-not-detected` for RUSTSEC-2025-0141 or RUSTSEC-2025-0134 (`brief.md:59`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1164 (deny-unmaintained-scope-all)

**Verdict: I tried to refute the fix and could not.** I attacked the red→green evidence, the `[advisories]` parser helper, the claim about live cargo-deny 0.22 behaviour, and both advisory walls (pinned DB and newest DB). Each attack failed. What remains is one scope question for a human (the wall still fails *open* on a dead waiver) and some notes on gate rows that overstate their evidence.

## Evidence I re-ran myself (red→green)

- **The four briefed REDs reproduce, and each is red for its own config.** I ran these against the patched tree at `xtask/tests/fdb_harness.rs:1331,1338`, changing one file at a time while the other stayed correct:
  - `deny.toml:83`: removed → RED; commented out → RED; set to `"workspace"` → RED; moved under `[licenses]` → RED.
  - `deny-all-features.toml:58`: removed → RED; commented out → RED; set to `"workspace"` → RED.
  - `unsound` commented out in `deny.toml:77` → RED; commented out in `deny-all-features.toml:53` → RED.
  - Every RED names the right file and key: "`<file>` must set `unmaintained = "all"` in `[advisories]`".
  - **Control:** the pre-fix test, with `deny.toml`'s `unsound` line commented out, is **green**. So the substring weakness the patch claims to close was real, and the hardening is not cosmetic.
- **The C4-verify gate gives no red; the gate table overstates it.** The C4-verify row in `check-gates.json` is labelled "red pre-fix, green post-fix: pass". Its log ends `PASS (green-only) … can't isolate the per-fix RED` (`gate-logs/C4-verify.log`). No gate ever observed a red. This is not a refutation: the reds in the bullet above are mine and they hold. But the reviewer must not cite that row as red→green evidence.
- **The C4-ci deny walls cannot tell the fixed tree from the unfixed one.** The C4-ci deny steps ran with the host's cargo-deny 0.20.2. On 0.20.2 an unset `unmaintained` already means `all`, so the pre-fix tree prints the same `advisories ok` (`gate-logs/C4-ci.log:4599-4637`). That green shows nothing regressed. It is not evidence for the fix.

## The live cargo-deny 0.22 behaviour (deferred off-Check in the brief), now verified

- I built cargo-deny **0.22.3** (the latest release) in scratch. In its source, `src/advisories/cfg.rs:455` sets `unmaintained.unwrap_or(Scope::Workspace)`, and its CHANGELOG 0.22.0 entry (PR#924) says the same, so the premise is confirmed. Results on the pinned DB `40f5be6`:

  | Config | Default graph (`deny.toml`) | All-features graph (`deny-all-features.toml`) |
  |---|---|---|
  | Key unset | Behaves exactly like `"workspace"`: `advisory-not-detected` for RUSTSEC-2025-0141 | `advisory-not-detected` for RUSTSEC-2025-0134 and RUSTSEC-2025-0141 |
  | `"workspace"` with an empty `ignore` | **`advisories ok`**: bincode passes silently | — |
  | `"all"` with an empty `ignore` | `error[unmaintained]` for bincode (RUSTSEC-2025-0141) | — |
  | Patched configs (`deny.toml:83`, `deny-all-features.toml:58`) | Only the out-of-scope RUSTSEC-2026-0543 pair (`unknown-advisory` + `advisory-not-detected`), as the brief predicts | Same |

  The full `check` on the patched `deny.toml` under 0.22.3 passes: advisories, bans, licenses and sources all ok. That covers the item the brief left to the PR's CI.
- **The patch does not newly break the newest-DB jobs.** I ran both walls under `all` on the newest advisory-db (`7720381`, 2026-12-05), with 0.20.2 and with 0.22.3. `all` adds no new unmaintained error. Both walls do fail there, but on RUSTSEC-2026-0592 (`url`, a vulnerability). That failure happens under `workspace` and `all` alike, so it is not caused by this diff. I'm noting it only so the next `advisories.yml` or `release.yml:55` (`needs: advisories`) red is not pinned on this patch.

## Attacks on the helper (`xtask/tests/fdb_harness.rs:1233-1251`)

- **False accepts (the dangerous direction): none realistic found.** I tried these:
  - A key line under a sub-table or another table: rejected (`:1238`).
  - A key line before `[advisories]`: rejected.
  - A key line only inside a comment: rejected.
  - A duplicate key, e.g. `"workspace"` then `"all"`: the helper accepts it, but cargo-deny refuses to parse duplicate keys, so the wall fails closed anyway.
  - The only false accept I can build is a TOML multi-line `"""` string inside `[advisories]` that contains the line `unmaintained = "all"`. Nobody makes that edit by accident.
- **False rejects, all fail-closed.** These are valid TOML that cargo-deny reads as `all`, but the helper rejects them, so the test goes red with a clear message:
  - `unmaintained = 'all'` (single quotes; verified RED),
  - `[ advisories ]`,
  - a quoted key `"unmaintained" = "all"`,
  - a dotted `advisories.unmaintained`.

  These are not safety defects, so I am not raising them.
- **Mutation check, done by hand because `C5-mutants` reported "No mutants to filter".** The helper lives in a test file, so the C5 gate never mutated it. I applied 7 mutants myself and the self-check (`:1348-1386`) killed 5:
  - substring body;
  - no comment stripping;
  - any table header counts as `[advisories]`;
  - starting already inside `[advisories]`;
  - "un-commenting" lines instead of stripping comments.

  Two survive: `v.contains("all")` and `k.ends_with(key)`. Both behave the same as the original for every value cargo-deny accepts (`all | workspace | transitive | none`) and every real key, so I am not filing them.

## The one finding

- NEEDS-HUMAN [human] — **The wall still fails open on a dead waiver. This patch fixes the two keys we know about, not the class.** On both versions, `advisory-not-detected` is only a warning, so a narrowed scope still ends in `advisories ok` (`gate-logs/C4-ci.log:4612-4618`; my 0.22.3 run gave `workspace` + empty `ignore` → `advisories ok`). The only guard is a text lint of the `unsound` and `unmaintained` keys (`xtask/tests/fdb_harness.rs:1331,1338`). That will not catch the next silent narrowing by some other route: a new scoped default, a renamed scope value, or a graph change that strands a waiver.
  - **A behavioural guard exists.** cargo-deny's `[advisories] unused-ignored-advisory` defaults to `Warn` (`cfg.rs:438-440` in 0.22.3). I verified that both 0.20.2 and 0.22.3 accept `unused-ignored-advisory = "deny"`, and that it turns the `workspace` regression into `error[advisory-not-detected]` for RUSTSEC-2025-0141. That error does not depend on any key name.
  - **It cannot land today.** With `all`, the setting would also fail on the RUSTSEC-2026-0543 waiver, which the pinned DB does not know yet. So it has to wait for the pin bump, and the brief excluded both that warning and other 0.22 changes from scope.
  - Under the rubric's out-of-scope rule, this should be declined in the PR with a reference to a follow-up issue. Raise that issue so the deferral is recorded. This is not a reason to rework this diff.

## Where the reviewer might have rationalized

- **`T4-batch-review`:** three "NO FINDINGS" passes, each with about 214–352 reasoning tokens (`gate-logs/T4-batch-review.log`). That is a shallow pass. Its silence is not evidence that the parser edge cases or the live 0.22 behaviour were examined. The checks in this file do examine them, and they hold.

## Housekeeping disclosure

- Building cargo-deny 0.22.3 (`cargo install --root <scratch>`) also downloaded its sources into the shared `~/.cargo/registry` cache, which is outside my roots. I did not delete them: it is a shared cache. My scratch directory (the tree copy, build dirs, both advisory-db clones and the 0.22.3 binary) has been removed.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness defects found. `deny.toml:83` and `deny-all-features.toml:58` actively set the intended scope. The helper at `xtask/tests/fdb_harness.rs:1233` checks comments, table boundaries, and exact key/value pairs; the assertions and synthetic cases at `xtask/tests/fdb_harness.rs:1330` exercise the intended behavior.
- No actionable reuse, simplification, or efficiency findings. Both keys and both configs share the small helper at `xtask/tests/fdb_harness.rs:1233`; no equivalent reusable helper was found in xtask.

Validation: both target configs parsed successfully with the expected advisory scopes. Frozen C4-ci evidence records the extended test and both advisory checks passing. C4-verify is green-only, as agreed in the brief; builds and independent mutation runs were not repeated during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: dependency admission in CI, indirectly protecting §14.1 assets; no runtime trust-boundary changes (§14.2).

- No security findings. `deny.toml:83` and `deny-all-features.toml:58` strengthen the advisory wall by explicitly covering unmaintained dependencies across each audited graph. The diff changes no waivers, dependencies, features, build scripts, or CI permissions (§14.5 Supply-chain compromise; §14.7 Supply-chain).
- `xtask/tests/fdb_harness.rs:1233` checks the active advisory-table setting; the loop at `xtask/tests/fdb_harness.rs:1326` applies it to both configs and both advisory classes. Synthetic assertions at `xtask/tests/fdb_harness.rs:1348` reject absent, commented, narrower-scope, and misplaced settings. No weakened defence or missing abuse-case coverage identified for this diff (§14.6–§14.7). The threat model still describes the mitigation accurately.

Frozen `gate-logs/C4-ci.log` records both advisory walls and the extended test passing. `gate-logs/C4-verify.log` provides green-only evidence, not an isolated pre-fix failure. This was a reading review; no builds or tests were run.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Correct the new claim that `workspace` checks only Wyrd's own crates — it checks direct dependencies of workspace crates, so the rationale misstates the audit boundary (`deny.toml:79`, `deny-all-features.toml:55`; executable counterexample `reviewer-deny.log:186`).
- [ ] Validation — fitness-to-purpose — Confirm the PR's live cargo-deny 0.22.x CI result and accept the restored audit coverage — this reviewer exercised 0.20.2 with explicit scopes, so the changed-default tool version remains unexercised (`brief.md:30`, `brief.md:59`, `reviewer-deny.log:14`).
- [ ] **The wall still fails open on a dead waiver. This patch fixes the two keys we know about, not the class.** On both versions, `advisory-not-detected` is only a warning, so a narrowed scope still ends in `advisories ok` (`gate-logs/C4-ci.log:4612-4618`; my 0.22.3 run gave `workspace` + empty `ignore` → `advisories ok`). The only guard is a text lint of the `unsound` and `unmaintained` keys (`xtask/tests/fdb_harness.rs:1331,1338`). That will not catch the next silent narrowing by some other route: a new scoped default, a renamed scope value, or a graph change that strands a waiver.
- [ ] **The prescribed assertion precedent does not guarantee the promised regression protection.** `brief.md:8` promises failure if either config returns to the default; `brief.md:26,34` directs Do to mirror the existing #543 assertion. In the target, `xtask/tests/fdb_harness.rs:1297` uses raw `cfg.contains(...)`, and its reader (`:59-61`) preserves comments. In-memory checks against both target configs showed that adding then commenting out `unmaintained = "all"` satisfies the analogous substring assertion while TOML parsing confirms `[advisories].unmaintained` is unset. The local deny run would also remain green under the 0.20.2 caveat already acknowledged at `brief.md:12`. Revise the brief to require a comment/section-aware assertion of the active setting, within the existing test. Require RED when either config's setting is removed or commented out independently, keeping the other config correct; reverting both together (`brief.md:27`) cannot establish protection for each one.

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
- Iteration delta (if iterating): Fix the rationale comment in deny.toml:79 and deny-all-features.toml:55. The `workspace` scope checks the workspace crates AND their direct dependencies, not "only Wyrd's own crates" (counterexample: reviewer-deny.log:186). Say exactly what `workspace` covers and why `all` is needed: the waived crates (bincode via madsim, chrono via madsim-tonic, rustls-pemfile) are transitive, deeper than direct. If the same wording is in the `unsound` comment, correct it there too. The general fail-open on a dead waiver (advisory-not-detected is only a warning) is out of scope, deferred to getwyrd/wyrd#1166; mention it in one line in the comment. No other change.
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
