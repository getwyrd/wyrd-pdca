Review #1294: refusing unserved S3 write conditions before PUT, CompleteMultipartUpload or DeleteObject changes data passes independent red→green verification; one test-task cleanup defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The no-mutation contract is falsifiable across present/absent objects, condition outcomes, signed/unsigned headers, withheld bodies and unconditional controls; evaluating conditions is expressly deferred (`brief.md:17`, `brief.md:58`). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and the regression test retained, the base compiled: six tests failed on unconditional success or a 15-second wait, while the unconditional control passed (`pdca-reviewer-1294-rerun/red.log:264`, `pdca-reviewer-1294-rerun/red.log:323`). |
| C3 Change | PASS | The seven-file patch stays within the written gateway/test/documentation scope and preserves CopyObject's existing refusal; the living architecture explains the client-visible restriction (`crates/gateway-s3/src/copy.rs:107`, `docs/design/architecture/05-building-block-view.md:141`). |
| C4 Verification (red→green) | PASS | Restoring the exact patch produced seven passing regressions; independent gateway/CopyObject tests and focused scanners also passed, consistent with the frozen CI evidence (`pdca-reviewer-1294-rerun/green.log:17`, `gate-logs/C4-ci.log:6232`). |
| C5 Causal adequacy | PASS | Rejecting these requests before body consumption and mutation removes the silent-write behavior; this is an input boundary, not a probe masking a load-time cause, and commit-time evaluation remains settled under #1300 (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`, `crates/gateway-s3/src/multipart.rs:305`, `crates/gateway-s3/src/write_condition.rs:22`). |
| T1 Structure | PASS | The refusal policy remains inside the protocol adapter and introduces no concrete backend dependency or wider trait seam (`crates/gateway-s3/src/write_condition.rs:14`, `crates/gateway-s3/src/multipart.rs:265`). |
| T2 Shape | PASS | Presence-only rejection handles empty, malformed and repeated values without inventing parser semantics; the shared header set keeps the four operations consistent (`crates/gateway-s3/src/write_condition.rs:23`, `crates/server/tests/s3_write_conditions.rs:474`). |
| T3 Runtime | FAIL | Fixture teardown removes its chunk directory without cancelling the detached listener task; runtime shutdown eventually cleans it up, but fixture lifetime does not own task lifetime as required (`crates/server/tests/s3_write_conditions.rs:80`, `crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:196`). |
| T4 Contribution | FAIL | The batch gate's three entries identify one grounded, unresolved cleanup defect; definition of done requires its fix or recorded disposition. Contribution-artifact auditing is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:221`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the fixture's task ownership before accepting its lifecycle discipline — retain the server handle and abort it on drop so cleanup is tied to the fixture (`crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:197`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that temporary 501 refusals meet client needs, including Plan's interpretation of the two DELETE-only headers — legitimate conditional writes remain unavailable until #1300 implements evaluation (`brief.md:61`, `docs/design/architecture/05-building-block-view.md:141`). |

One implementation finding remains: the new test fixture discards its server `JoinHandle`. `Served` owns only the address and temporary directory, and has no teardown hook. Keep the handle in the fixture and abort it on drop, including assertion-failure unwinding. This is a test-lifecycle convention defect, not evidence of a production data-loss regression. The three batch-review entries are duplicates of this finding, not three separate defects. No recorded rejection or tracked-issue deferral for it appears in the supplied evidence.

The requested behavior is independently reproduced. In the disposable target, I stashed the tracked production changes while keeping the new test, ran `cargo test --offline --locked -p wyrd-server --test s3_write_conditions`, restored the stash, and reran the same command. The first run failed six tests; the second passed all seven, including Complete with its body withheld and the subsequent successful completion. The unconditional control passed both times. The restored tracked diff was byte-identical, and reverse-applicability of the complete supplied patch passed. There is no target-state or unmet external-dependency caveat.

Independent follow-up checks all passed:

- Gateway unit suite: 157 tests; CopyObject integration suite: 16 tests (`pdca-reviewer-1294-rerun/gateway-tests.log:185`, `pdca-reviewer-1294-rerun/copy-tests.log:24`).
- Formatting, typos, and clippy for gateway-s3/server with all targets (`pdca-reviewer-1294-rerun/format.log:3`, `pdca-reviewer-1294-rerun/typos.log:3`, `pdca-reviewer-1294-rerun/clippy.log:226`).
- Documentation lint and rendered-site link audit, conformance's 5 valid/6 invalid vectors, and the shared-mutable-state scanner (`pdca-reviewer-1294-rerun/docs-lint.log:2`, `pdca-reviewer-1294-rerun/docs-render.log:4`, `pdca-reviewer-1294-rerun/conformance.log:2`, `pdca-reviewer-1294-rerun/statics.log:4`).

Frozen gate evidence remains distinct from those reruns:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured full CI run ends successfully, including dependency checks and DST; I reran the focused checks above, not the entire CI command (`gate-logs/C4-ci.log:5500`, `gate-logs/C4-ci.log:6232`). |
| C4-verify | PASS | Its seven-green/six-red result agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:76`). |
| C4-diff-cov | PASS | Captured coverage executed 30/31 instrumentable changed lines, using the new tests plus the existing gateway suite; 65 non-instrumented lines are not scored (`gate-logs/C4-diff-cov.log:472`, `gate-logs/C4-diff-cov.log:487`). |
| C5-mutants | N/A | Scheduled for the settled round and pending in this round; no mutation result is asserted (`check-gates.json:69`). |
| T4-batch-review | FAIL | All three entries name the same source-grounded fixture cleanup defect above (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | PR artifacts are drafted after Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured commands compile the real TiKV crate and server feature selection; this establishes compilation, not a live-service run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

Prior-art checking ran by every affected file path against history at base `478d1256670d5aae50b80c2f5ad9a0db06f12892` and closed PR searches. The relevant predecessor is [merged CopyObject PR #1286](https://github.com/getwyrd/wyrd/pull/1286); conditional GET/HEAD is separate. I also compared the file lists of all 28 results returned by the closed/unmerged query against the seven affected paths: none overlapped. The two new paths had no prior history or closed-PR matches. Queries and comparisons are retained in `pdca-reviewer-1294-rerun/prior-art.json:1` and `pdca-reviewer-1294-rerun/prior-art.json:1086`.

<!-- pdca:leaf-complete -->
