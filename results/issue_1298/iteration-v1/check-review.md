The #1298 fix preserves revoked and concurrently changed pending leases so the sweep cannot erase GC's reclamation evidence; no implementation defect was found, with human fitness sign-off and a local target-state caveat remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract distinguishes GC-owned records, ordinary expiry, concurrent changes and bounded commits, and matches the existing reclamation invariant (`brief.md:11`; `docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining its tests compiled successfully and failed all four regressions for the expected behavioral reasons (`review-red.log:7`; `review-red.log:16`; `review-red.log:31`). |
| C3 Change | PASS | The five-file patch stays within the agreed ownership contract; GC policy, expiry-zero representation and production activation remain unchanged (`crates/core/src/metadata/pending.rs:15`; `crates/custodian/src/gc.rs:2042`; `crates/core/src/write.rs:942`). |
| C4 Verification (red→green) | PASS | Restoring the fix independently passed all four regressions; frozen full CI passes, while the local full-CI rerun has the missing-gitlink caveat documented below (`review-restored-green.log:12`; `gate-logs/C4-ci.log:6243`; `review-ci.log:4972`). |
| C5 Causal adequacy | PASS | Reclamation evidence survives both existing revocations and intervening revocations/renewals, unrelated expired leases progress, and GC subsequently removes fragments before their entry (`crates/custodian/tests/gc_revoked_lease_sweep.rs:377`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:414`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:337`). |
| T1 Structure | PASS | The common lease-state definition belongs in core without reversing the custodian dependency, and both consumers use it (`crates/core/src/metadata/pending.rs:127`; `crates/core/src/write.rs:978`; `crates/custodian/src/gc.rs:2101`). |
| T2 Shape | PASS | Exact stored bytes remain the comparison identity and malformed values still surface through the existing explicit error channel; no encoding migration is required (`crates/core/src/write.rs:924`; `crates/core/src/write.rs:973`; `crates/core/src/write.rs:1004`). |
| T3 Runtime | PASS | The 501-lease and injected-fault tests establish bounded commits and retained earlier progress; seeded simulation also exercises every contested ordering (`crates/custodian/tests/gc_revoked_lease_sweep.rs:427`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:448`; `crates/dst/tests/custodian.rs:9013`; `review-ci.log:5571`). |
| T4 Contribution | N/A | Commit/PR contribution artifacts are intentionally drafted after Check; their substantive audit is owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Independent affected-path searches covered merged history and closed/unmerged work without finding a competing revoked-sweep fix; tracked #1301/#1302 deferrals remain settled (`review-prior-art.log:1`; `crates/core/src/write.rs:922`; `crates/core/src/write.rs:940`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Maintainer must accept fitness for #1298's preventive scope — the sweep currently has no production caller, so passing lifecycle regressions establish correctness without establishing deployed impact (`brief.md:45`; `crates/core/src/write.rs:929`). |

Source citations resolve inside `$PDCA_TARGET`; evidence citations resolve in this review directory. The supplied patch reverse-checks cleanly against the target, and the production files were restored byte-for-byte after the red run (`review-context.log:11`). No implementation changes were made.

The independent red→green run used `cargo test --offline --locked -p wyrd-custodian --test gc_revoked_lease_sweep`. The base deleted the revoked chunk, deleted both changed leases, submitted a 501-operation commit and missed the injected second-commit failure. The restored fix passed all four tests. The held-retirement fixture therefore demonstrably exposes the forbidden behavior; its successful result does not rest on a topology incapable of reproducing the bug. The seeded `lease_sweep_never_takes_a_revoked_entry` and `lease_sweep_reaches_every_order` tests also passed locally (`review-ci.log:5547`; `review-ci.log:5571`).

The completed local `CARGO_NET_OFFLINE=true cargo xtask ci` rerun exited 1 with exactly two failed checks, both caused by the absent advisory gitlink (`review-ci.log:5700`). Its result must not be presented as green. Its synthetic base lacks `.github/advisory-db` in both HEAD and the index, and this patch does not touch that path (`review-context.log:30`). Consequently the index assertion and advisory-pin preparation fail (`review-ci.log:4972`; `review-ci.log:4990`). This is a target-state limitation, not a C4 patch defect: the frozen run actually pinned the advisory database and passed all three dependency-wall invocations (`gate-logs/C4-ci.log:5488`; `gate-logs/C4-ci.log:5511`; `gate-logs/C4-ci.log:5530`; `gate-logs/C4-ci.log:5533`). No missing external dependency underlies the four regression tests.

The remaining frozen gate evidence supports only the following claims:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Frozen full run completed successfully, including both new DST tests (`gate-logs/C4-ci.log:6090`; `gate-logs/C4-ci.log:6114`; `gate-logs/C4-ci.log:6243`); local snapshot limitation described above. |
| C4-verify | PASS | Captured four-test red→green independently reproduced (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:57`; `review-restored-green.log:12`). |
| C4-diff-cov | PASS | Captured output reports 37/37 instrumentable changed lines executed; 84 other changed production lines were unscored, so this is not coverage of all 121 lines (`gate-logs/C4-diff-cov.log:1777`; `gate-logs/C4-diff-cov.log:1790`). |
| C5-mutants | N/A | Configured as pending until the settled round; no mutation result is asserted for this round (`check-gates.json:69`). |
| T4-batch-review | PASS | Captured three review passes report no findings and zero blocking results (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Artifacts absent by design; substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Captured output shows both requested feature builds finishing; it demonstrates compilation, not a live TiKV deployment (`gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`). |

The prior-art investigation queried all five affected file paths against merged history at the supplied base and closed PR text. It confirmed the relevant merged predecessors [#1291](https://github.com/getwyrd/wyrd/pull/1291) and [#1293](https://github.com/getwyrd/wyrd/pull/1293). The closed/unmerged result [#647](https://github.com/getwyrd/wyrd/pull/647) concerns segmented chunk maps, not this lease-sweep fix; the queries and results are preserved in `review-prior-art.log:1`.

The standing rubric's applicable checks found no new clock source, encoding change or mutable global. The C5 capability-probe smell-test does not fire: the predicate distinguishes persisted lease state. Existing architecture already specifies retention of revoked records. No additional Tier-1 disk-fault or Tier-2 kill/reconstruct campaign is warranted for this slice, which leaves production GC behavior unchanged and exercises the concurrent path in Tier 0. No `INTEGRATION.md` was supplied or found in the target (`review-context.log:29`), so no additional §4 human-only criteria are asserted as cleared.

<!-- pdca:leaf-complete -->
