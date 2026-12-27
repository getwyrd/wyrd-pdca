Review #1282’s 100,000-byte metadata read ceiling: the production regression is verified, but two shared-conformance test defects need builder revision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The inclusive boundary, healthy-row preservation and backend obligations are measurable, with reader changes and a page byte budget explicitly excluded (`brief.md:7`, `brief.md:36`; `crates/traits/src/lib.rs:1499`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining its new test reproduced four oversized-read failures; the exact-ceiling control passed (`reviewer-red.log:107`; `crates/metadata-redb/tests/value_ceiling.rs:78`). |
| C3 Change | PASS | The production changes address retention at the store boundary and preserve cap/cursor semantics; the living architecture describes the changed contract (`crates/traits/src/lib.rs:664`, `crates/metadata-redb/src/lib.rs:211`, `docs/design/architecture/05-building-block-view.md:268`). |
| C4 Verification (red→green) | PASS | Restoring the fix passed 5/5 regressions; all four native feature lint checks and live FDB conformance passed; full CI is supported by its frozen successful log, with the local snapshot caveat below (`reviewer-green.log:16`, `reviewer-fdb-live.log:30`, `gate-logs/C4-ci.log:6514`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct the conformance assertions before treating them as backend obligations — they reject legal unordered scans and short pages; three independent counterchecks reproduce the two defects (`crates/metadata-conformance/src/lib.rs:1742`, `crates/metadata-conformance/src/lib.rs:1753`, `crates/metadata-conformance/src/lib.rs:1841`; `reviewer-counterchecks.log:61`). |
| T1 Structure | PASS | Shared admission and row accounting keep the backend implementations aligned without reversing the trait dependency direction (`crates/traits/src/lib.rs:684`, `crates/traits/src/lib.rs:710`; `AGENTS.md:158`). |
| T2 Shape | PASS | Formatting, linting and repository structure checks passed on the changed code; the new test forbids unsafe code (`reviewer-ci.log:21`, `reviewer-fdb-crate.log:59`, `reviewer-tikv-crate.log:83`; `crates/metadata-redb/tests/value_ceiling.rs:10`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation-only TiKV runtime evidence is sufficient for the stood-down fallback — no TiKV endpoint was configured, so native compilation does not establish live read refusal (`reviewer-environment.log:3`; `crates/metadata-tikv/tests/conformance.rs:27`; `brief.md:28`). |
| T4 Contribution | FAIL | The required review still has two confirmed, unresolved findings; its disposition is incomplete under the standing protocol, although contribution artifacts are legitimately deferred to publish (`gate-logs/T4-batch-review.log:13`; `AGENTS.md:221`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Scope and prior-art checks found no additional concern; adapted fallout tests still compare oversized bytes through preconditions or raw redb reads, preserving their original evidence (`crates/core/src/metadata/placement_move.rs:45`, `crates/metadata-redb/tests/redb_v4_compat.rs:272`; `reviewer-prior-art.json:3`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Ratify the per-value ceiling for alpha and disposition the page-byte-budget follow-up and skipped `draining_servers` rows — this change does not establish a total page-memory budget (`brief.md:167`; `crates/traits/src/lib.rs:1520`). |

Source citations under `crates/`, `docs/` and `AGENTS.md` refer to the supplied `$PDCA_TARGET`. The patch is applied coherently there; `git apply --reverse --check ../patch.diff` succeeded after the red→green run. No reviewed source was edited.

Two P2 findings account for the implementation verdict; both independently reproduce the frozen batch review’s findings.

1. **Unordered scans must remain conforming.** At `crates/metadata-conformance/src/lib.rs:1742` and `:1841`, the new clauses compare the refusal’s admissible rows directly with an ascending sequence. The trait explicitly leaves `scan` order unspecified (`crates/traits/src/lib.rs:1585`). A wrapper that only reverses redb’s scan results preserves every key/value and still fails both clauses (`reviewer-counterchecks.log:33`, `:47`). Sort the scan results before comparison and add a conforming unordered-scan control; retain the strict order checks for `scan_page`.

2. **A page limit does not require the first page to contain the entire prefix.** At `crates/metadata-conformance/src/lib.rs:1752`, the clause ignores `next` and demands the oversized key and all healthy rows in the first page. The contract permits at most the requested bound, with continuation while more may remain (`crates/traits/src/lib.rs:1592`, `:1621`). A wrapper that returns one row per page with the correct cursor passes the existing pagination checks but fails at `:1753` (`reviewer-counterchecks.log:28`, `:44`). Walk the continuation for limits 4 and 5, validating each page and eventual completeness, and include a valid short-page control.

The independent counterchecks are isolated from the target source in `pdca-reviewer-1282-counterchecks/src/lib.rs`. Reproduce from this report’s directory with `cargo +1.96.0 test --offline --manifest-path pdca-reviewer-1282-counterchecks/Cargo.toml`: two controls pass and three assertions fail, exposing the two conformance defects.

Gate evidence has the following limits and dispositions:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-verify | PASS | Independently rerun with the production diff stashed and restored: 4 failures/1 pass before, 5 passes after (`reviewer-red.log:107`, `reviewer-green.log:16`); agrees with `gate-logs/C4-verify.log:56`. |
| C4-ci | PASS | Frozen full run ends with all checks passed (`gate-logs/C4-ci.log:6514`). The independent full run completed with two failed check entries caused by the target-copy gitlink omission (`reviewer-ci.log:6014`); it is not an independently green full CI run. |
| C4-diff-cov | PASS | The supplied log records 368/374 instrumentable changed lines executed, 98.4%; 422 changed production lines were unscored (`gate-logs/C4-diff-cov.log:2945`). The instance-scoped wrapper is not among the inputs, so this measurement was read, not recomputed. |
| C5-mutants | N/A | Scheduled for the settled round, currently pending; no mutant-survival result is claimed (`check-gates.json:69`). |
| T4-batch-review | FAIL | Both reported defects were grounded in target source and reproduced independently; this is not a host failure (`gate-logs/T4-batch-review.log:13`, `reviewer-counterchecks.log:61`). |
| T4-contribution | N/A | PR/commit contribution artifacts are drafted after Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both native TiKV feature lint commands independently passed, including server selection arms (`reviewer-tikv-crate.log:83`, `reviewer-tikv-server.log:71`), agreeing with the frozen log. |

The independent reader regressions passed: 72 core cases and 123 custodian cases, including their plain-redb legs (`reviewer-ci.log:1689`, `:2541`). All three madsim conformance drivers passed (`reviewer-ci.log:5819`), and the remaining DST suite completed without a test failure.

The local full-CI limitation belongs to the disposable target, not this patch. Its index and base commit both omit `.github/advisory-db`, and the patch changes neither that path nor `.gitmodules` (`reviewer-environment.log:6`). Consequently `the_index_pins_the_rustsec_database_as_a_declared_submodule` fails and the advisory audit cannot prepare its pinned database (`reviewer-ci.log:5280`, `:5299`; `xtask/tests/advisory_db.rs:65`). The frozen full CI log supplies the successful audit evidence; no replacement pin or tool shim was introduced.

Native external dependencies were exercised beyond the supplied gates: FDB crate and server feature lint checks passed (`reviewer-fdb-crate.log:59`, `reviewer-fdb-server.log:106`), `libfdb_c.so` loaded, and the configured live FoundationDB cluster passed `cargo test --offline --locked -p wyrd-metadata-fdb --features fdb --test conformance trait_contract_against_fdb -- --exact --nocapture` (`reviewer-fdb-live.log:30`). That driver invokes both shared runners (`crates/metadata-fdb/tests/conformance.rs:136`, `:155`). TiKV remains the runtime evidence gap: set `WYRD_TIKV_PD_ENDPOINTS` to a test cluster and run `cargo test -p wyrd-metadata-tikv --features tikv --test conformance trait_contract_against_tikv -- --exact --nocapture` if live evidence is required at sign-off.

Prior-art review ran by all 22 affected file paths against history at the supplied base, and checked actual changed-file lists for all 28 closed, unmerged PRs (`reviewer-prior-art.json:3`). The only rejected-work path overlaps were [PR #647](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), closed because the segmented-map change needed splitting, and [PR #336](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816), withdrawn as a duplicate of ADR-0035. Neither rejects this store-level ceiling; their recorded dispositions are preserved in `reviewer-prior-art.json:524`.

<!-- pdca:leaf-complete -->
