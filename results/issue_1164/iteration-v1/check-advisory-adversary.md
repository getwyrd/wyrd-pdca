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
