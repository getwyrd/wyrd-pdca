**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Dropping the last provider handle inside a madsim runtime panics in \`thread::Builder::spawn\` \(madsim's \`pthread\_attr\_init\` returns -1 and std asserts\) instead of reaching the documented \`Err\`/leak fallback. The \`Err\`-arm comment claiming madsim lands there is false, and no seeded DST test covers this path. | crates/telemetry/src/lib.rs:301 | T4-batch-review \(gating, 3 duplicate entries\); reviewer C5/T3; advisory adversary; advisory code-review |
| HUMAN | P1 | The release budget makes \`Dispatch::new\` hold the dispatcher write lock for up to 1 s \(Prometheus\) or 6 s \(OTLP/Both\), stalling every thread that registers a callsite. So the release thread still re-enters the locked registry, and the patch meets the invariant's intent \(no unbounded hang\) but not its wording. | crates/telemetry/src/lib.rs:225 | advisory adversary |
| HUMAN | P1 | Approve or decline the production-lifecycle departure from the tracker's test-only request. Every provider now gets a release thread, bounded 1 s/6 s waits, possible completion after Drop returns, and a leak \(with lost shutdown lines and final export\) when thread creation is refused. | crates/telemetry/src/lib.rs:299 | reviewer T5 Judgment; plan-review \(production scope vs tracker\) |
| IMPL | P2 | \`release\_budget\_follows\_the\_otlp\_reader\` compares \`release\_budget\(\)\` with the same constants it returns, so a 1 ms \`OTLP\_RELEASE\_BUDGET\` mutant survives every test. | crates/telemetry/src/lib.rs:410-430 | advisory adversary |
| IMPL | P3 | The C4-verify gate reports \`unverifiable\` although the red leg ran one test and exited non-zero through the watchdog. \`run-verify.sh\` reads the missing libtest summary line as 'no test ran'. | crates/telemetry/tests/meter\_drop\_under\_dispatch\_rebuild.rs:143 | C4-verify gate; advisory adversary; advisory code-review |
| IMPL | P3 | On the release thread, \`MeterProvider.Drop\*\` lines lose the dropping thread's current span fields, because \`with\_default\` carries the subscriber but not the per-thread span. Build-notes' departure section does not mention this. | crates/telemetry/src/lib.rs:294 | advisory adversary \(minor note\) |
| HUMAN | P3 | Exhaustive closed/rejected changed-file prior-art coverage for both affected paths cannot be established by the closed-PR text searches that were run. | brief.md:150 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: classify a watchdog process::exit red leg as red, not 'no test ran'
* build-notes: note lost span context on off-thread MeterProvider.Drop lines

Notes: The binding test is independently confirmed red \(watchdog exit\) → green \(1.00 s\), and C4-ci is green, so the success criterion as stated holds. However, the gating T4 batch review is red on the madsim spawn panic, and T3 fails on that same defect. The adversary also flags that with MADSIM\_ALLOW\_SYSTEM\_THREAD=1, madsim's \`tracing::warn\!\` inside spawn fires a first-time callsite on the possibly lock-holding thread; the madsim fix \(a \`#\[cfg\(madsim\)\]\` non-spawning arm\) should cover that too. The plan-review finding that the root-cause boundary is narrower than the fix was already absorbed into the revised brief \(causal claim, invariant and build-notes requirement\), and the OTLP/Both first-failure-after-drops case is supported by reviewer probes, so it is not listed. The plan-review production-scope finding is merged into the T5 departure row. The Validation row's shutdown-latency and retention trade-off is covered by the two HUMAN P1 rows.
