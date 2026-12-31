# Result — issue 1274 / failed-put-leaves-no-write-running

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a metadata call fails in the middle of a buffered PUT, the PUT answers with an error
  while some of its fragment writes are still on their way. `lease_and_write`
  (`crates/core/src/write.rs:472-511`) waits out the chunks in flight when a lease renewal is *refused*
  (`:504-508`). When `leases.lease(..)` (`:492`) or `leases.renew_if_due(..)` (`:504`) returns an `Err`,
  the `?` returns at once and drops up to eight chunks' writes. A dropped network write can still land on
  the D server after the client was told the PUT failed. The function's doc says the opposite: "when this
  returns, no fragment write it started is still running" (`:466-471`).
- Success criterion: when `lease_and_write` returns because a metadata call failed, it has waited for
  every chunk it had started: each call it made to the chunk store has answered. The one exception is the
  existing one, inside a single chunk: when one of a chunk's fragment writes fails, that chunk ends at once
  and the calls for its other fragments are dropped (`write.rs:260-284`). A new test, `crates/core/tests/buffered_metadata_fault_drains.rs`,
  uses a chunk store whose writes yield several times before they finish and that counts writes started
  and finished, and a metadata store that fails on cue:
  (a) a renewal whose read fails, and one whose commit fails: started equals finished on return;
  (b) a lease of a new chunk that fails while others are in flight: the same;
  (c) in both, the error returned is the metadata error, also when one of the writes waited for fails too.
  That failure does not end the wait: every fragment write of every **other** chunk in flight has still
  finished on return. This case uses chunks of several fragments (RS), with the failing write in one chunk
  and slower writes in the others. (a) and (b) run with several fragments per chunk as well as with one;
  (d) no chunk is leased or dispatched after the fault;
  (e) unchanged: a refused renewal still answers `Conflict` after waiting, and a failing fragment write is
  still returned at once.
  The function's doc, and `docs/design/architecture/06-runtime-view.md` section 6.1 where it describes the
  end of a buffered write, say exactly this. They keep the exception in (e), name the one inside a chunk,
  and promise only what the client can know: the calls have answered. They do not say that nothing can
  still reach a D server. The writes carry no deadline (`write.rs:282`, `crates/traits/src/lib.rs:1510`), so
  one that ended in a timeout or a transport error may still land there
  (`crates/chunkstore-grpc/src/client.rs:422-429`), and a metadata error that is returned hides such a
  failure. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how the buffered data phase ends when a metadata call fails. The wait stays bounded the way
  every fragment write's await is, by the chunk store. / out of scope: a failing **fragment write** with no
  metadata fault, which still returns at once (the documented exception); how one chunk ends when one of its
  own fragments fails, with or without a metadata fault; a deadline on these writes, or any promise about a
  D server that goes on after the client's call has failed; the streaming path, which has nothing in flight between
  two chunks; the leases left for the sweep; a caller that drops the whole PUT.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 33 of 33 instrumentable changed lines executed (floor 80%); 33 of 92 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1274 fix restores buffered-PUT draining after metadata errors; the completion-bound decision and one simulation coverage assertion remain unresolved.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The lease/read/commit failure cases, metadata-error precedence and per-chunk exception give a falsifiable contract; the conflicting completion-bound assumption is addressed under T3 (`brief.md:11`, `brief.md:47`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining its new test reproduced two failures, including return with 8 calls begun and only 1 answered (`review-evidence/red.log:17`; `target/crates/core/tests/buffered_metadata_fault_drains.rs:397`). |
| C3 Change | PASS | The four affected files stay within the buffered error path, its tests and living documentation; the public signature is unchanged and exactly one test file is added (`patch.diff:1010`; `target/crates/core/src/write.rs:521`). |
| C4 Verification (red→green) | PASS | After stash restoration, all 20 targeted core tests and 18 network simulation tests passed independently; format, lint, statics, conformance and core Clippy passed (`review-evidence/green-restored.log:39`, `review-evidence/dst-network.log:275`, `review-evidence/scanners.log:163`). |
| C5 Causal adequacy | PASS | Both metadata-error exits now retain the error and finish remaining chunks, including partially started 31-fragment fan-outs; this directly addresses premature future dropping, within the documented per-chunk exception (`target/crates/core/src/write.rs:300`, `target/crates/core/src/write.rs:543`, `target/crates/core/src/write.rs:559`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:439`). |
| T1 Structure | PASS | The change retains trait boundaries, the caller-owned clock and task-local state; the independent shared-mutable-statics scan passed (`target/crates/core/src/write.rs:530`, `review-evidence/scanners.log:11`). |
| T2 Shape | PASS | The eight-chunk window and existing refusal/fragment-error behavior remain covered; both contracts distinguish client completion, larger fan-outs and possible later server landings (`target/crates/core/src/write.rs:491`, `target/docs/design/architecture/06-runtime-view.md:26`, `review-evidence/green-restored.log:27`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether to accept timeout-free CLI draining with a tracked follow-up or reopen scope for a bound — one unanswered fragment can indefinitely withhold the metadata error, contrary to bounded-await policy (`target/crates/core/src/write.rs:581`, `target/crates/server/src/cli/store.rs:151`, `target/AGENTS.md:198`; `review-evidence/runtime-probe.log:4`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts clearance, but the supplied history is one synthetic commit with no remote or PR records, so duplicate/rejected work cannot be independently excluded (`brief.md:62`, `review-evidence/prior-art.log:9`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Make the GC coverage assertion measure reclamation before PUT return — sampling after the deferred commit's await can credit later deletion, weakening the claimed concurrent-GC evidence (`target/crates/dst/tests/network.rs:2153`, `target/crates/dst/tests/network.rs:2155`, `target/crates/dst/tests/network.rs:2688`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether waiting for client calls, while retaining per-chunk cancellation and possible later server publication, satisfies the intended failed-PUT guarantee — these exceptions limit what callers can infer from the returned metadata error (`target/docs/design/architecture/06-runtime-view.md:30`, `target/docs/design/architecture/06-runtime-view.md:32`). |

The outstanding implementation concern is a test-observation boundary, not a demonstrated production GC failure. `paced_put` records the PUT's finish and unanswered calls at `target/crates/dst/tests/network.rs:2147`, then awaits `meta.apply` at `:2153`, and only afterwards samples `reclaimed` at `:2155`. That apply awaits the metadata store (`target/crates/dst/tests/network.rs:1643`), allowing GC to advance. The seed sweep accepts any positive sampled count as coverage (`target/crates/dst/tests/network.rs:2688`), although its stated requirement is reclamation before the PUT answers (`:2671`). Capture the count at the return boundary before any await, or use an equally precise event-order check. The current passing sweep does not eliminate this false-positive possibility.

The completion bound needs a scope decision. The new drain at `target/crates/core/src/write.rs:581` has no timeout, and the CLI uses `GrpcChunkStore::connect`, whose default channel has no request deadline (`target/crates/chunkstore-grpc/src/client.rs:296`, `:308`). An independently compiled local probe injected a renewal error and left one fragment future permanently pending: after 1,000 polls, the PUT was still pending with only that call open (`review-evidence/runtime-probe.log:4`). This establishes the local wait dependency; it is not a real-network timeout test. The updated documentation accurately states the limitation (`target/docs/design/architecture/06-runtime-view.md:34`), but documentation alone does not satisfy `target/AGENTS.md:198`. Because the brief excludes write deadlines (`brief.md:50`), resolve this through the human scope decision rather than silently expanding the patch. No tracked timeout deferral is supplied.

The supplied prior-art evidence remains incomplete. The affected-path history command and remote inspection are recorded in `review-evidence/prior-art.log:7`; they expose only the synthetic base. No `INTEGRATION.md` was found in the supplied target, so no additional project-specific human-only list could be applied. Source citations above were checked against this target, and `git apply --reverse --check ../patch.diff` succeeded after the reruns; no target-staleness caveat applies. The original patched state was restored, with no stash left behind.

Independent verification used these commands from the disposable target:

- Before and after stashing/restoring the tracked patch: `cargo test --locked --offline -p wyrd-core --test buffered_metadata_fault_drains`; the restored run also included `--test buffered_lease_renewal --test buffered_lease_lapse`.
- `RUSTFLAGS='--cfg madsim' cargo test --locked --offline -p wyrd-dst --test network`; its 18 passing tests include the fixed-seed metadata-fault sweep (`review-evidence/dst-network.log:273`).
- Formatting, diff whitespace, documentation lint, `cargo --offline xtask statics`, `cargo --offline xtask conformance`, and `cargo clippy --locked --offline -p wyrd-core --tests -- -D warnings`; commands and outcomes are in `review-evidence/scanners.log:1`.

The frozen gates were adjudicated separately from those reruns:

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS, frozen evidence | Captured workspace checks, documentation rendering, conformance and simulation complete successfully; the full instance-scoped gate was not independently repeated (`gate-logs/C4-ci.log:6776`). |
| C4-verify | PASS, independently reproduced | Frozen failures and six-test green match the independent stash/restore run (`gate-logs/C4-verify.log:17`, `review-evidence/red.log:33`). |
| C4-diff-cov | PASS, frozen evidence | 33/33 instrumentable changed lines executed; 59 other changed lines are unscored, not evidence of coverage (`gate-logs/C4-diff-cov.log:307`, `:320`). |
| T4-batch-review | FAIL, frozen result preserved | Its four entries comprise three reports of the unbounded drain and one GC-sampling gap, independently grounded above under T3/T5; this is not a C4 compilation/test failure (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS, frozen evidence | Both requested feature Clippy builds completed; this establishes compilation, not a live TiKV service test (`gate-logs/host-tikv.log:114`, `:213`). |
| C5-mutants | N/A this round | The configured row is pending until the settled round; no mutation result is claimed (`check-gates.json:73`). |

The brief declares no external dependencies. The intended simulation and Rust toolchain were exercised; finite-delay tests provide no production completion bound, as recorded under T3. The C5 capability-probe smell-test does not trigger: the stop flag records an actual metadata failure, rather than probing an optional capability or masking a load-time side effect.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1274, round 3

**Result: I could not refute the fix.** The brief's success criterion holds in every case I ran. One decision is left for the human (a wait with no limit) and one small test defect for the builder. Everything below was run on scratch copies of the target, with 4 build jobs.

## Findings

- NEEDS-HUMAN [human] — **After a metadata fault, one silent D server now keeps the PUT from ever answering. Before this patch the PUT answered at once.** The drain at `crates/core/src/write.rs:581` has no limit, and `connect_fanout` dials without a timeout (`crates/server/src/cli/store.rs:151`).
  - Failing case, reproduced: the store never answers fragment 0 of chunk 1, and a renewal read, a renewal commit or a lease fails. The base returned the metadata error at once. The patched code had not returned after 3 s, in all three cases.
  - This is three of the four blocking T4 findings. More iteration cannot settle it. The brief rules a deadline out of scope and assumes the chunk store bounds the wait, which is not true for this client. The patch documents the hang (`write.rs:518-520`, `06-runtime-view.md:34`) but names no follow-up issue, so the rubric's "deferrals are settled" rule does not cover it yet.
  - The exposure is narrow. The S3 front door uses the streaming PUT (`crates/gateway-s3/src/dispatch.rs:388`). `wyrd put` runs on a fixed clock, so no renewal ever comes due there (`crates/server/src/cli/store.rs:196-203`) and only a failed **lease** commit reaches the drain. The same silent D server already hangs a `wyrd put` that has no metadata fault, before and after this patch.
  - The choice: accept it with a tracking issue named in the code, or widen the scope so that `connect_fanout` uses `connect_with_timeout`. The second also changes `wyrd get` and the S3 role, which share that function (`put_get.rs:275`, `s3_role.rs:180`).

- NEEDS-HUMAN [impl] — **The seeded test counts GC deletions slightly later than it says it does** (`crates/dst/tests/network.rs:2155`). `reclaimed` is read after the lost commit has been awaited (`:2150-2154`), so a deletion made after the PUT answered is counted. The reach test calls this count "reclaiming fragments of the PUT before it answers" (`:2671`, `:2688`).
  - The T4 finding is correct, but the assertion does not pass for the wrong reason today. I sampled at both points over the 64 fixed seeds: 38 seeds had reclaimed something at the return, and the same 38 at the later point. Only seed 40 differed, 39 against 40.
  - Fix: move the `let reclaimed` line above the `in_flight` block.

- Note, not worth a round on its own: **one doc sentence is wrong for chunks of more than 30 fragments** (`crates/core/src/write.rs:500-502`, `06-runtime-view.md:28`). Both say that when a fragment write fails and no metadata call has, the PUT answers the fragment's error.
  - Counterexample, reproduced with RS(20,11): fragment 1 of chunk 1 fails on its first poll, fragment 0 is still open, and then a metadata call fails. The PUT answers the metadata error, although the fragment failed first. RS(2,1) answers the fragment error, as written.
  - "When a **chunk has ended** on a failed write and no metadata call has failed" would be exact. The behaviour itself is fine, and the default RS(6,3) is not affected.

## Attempts that did not refute it

- **Red→green, core test.** Reproduced. With only `write.rs` reverted, 2 of 6 tests fail, the first with 8 writes begun and 1 answered (`crates/core/tests/buffered_metadata_fault_drains.rs:397`). With the fix, all 6 pass. The test calls the public `lease_and_write`, not a copy. The other four tests are green on the base too. They guard the change, as the brief intends for (c) to (e).
- **Red→green, seeded leg.** The gate does not check this, so I did. With `write.rs` reverted, both new tests fail (`crates/dst/tests/network.rs:2652`). With the fix, `a_put_whose_metadata_call_fails_waits_out_its_writes_beside_gc` passes over 1,500 seeds, against the 50 that CI runs. I was looking for a seed where the chosen call is never reached and the `expect` panics, and found none.
- **Hand mutants of the fix.** `C5-mutants` is still pending, so I tried six against the core test. All six were caught: never setting the stop flag, checking it per chunk instead of per fragment, ending the drain at the first failed write, draining only for a lease fault, draining only for a renewal fault, and setting the flag on a refused renewal. The seeded leg also caught the first three.
- **Earlier rounds' defects.** The stop flag is now read as each fragment write begins (`write.rs:302`), and the 31-fragment case is covered at both levels. The object published beside the PUT is now checked fragment by fragment, not only by a read that could rebuild it.
- **The doc's claim about who dials without a timeout.** I suspected it left out the S3 gateway, which also uses `connect_fanout`. It does not: the gateway's buffered `put_object` serves only the demo and in-process callers (`crates/server/src/lib.rs:309`).

## On the gate evidence

- `C4-verify` and `C4-ci` agree with what I ran. I did not re-run the full `cargo xtask ci`.
- The `T4-batch-review` red is not evidence against the brief's criterion. Its four findings are the two NEEDS-HUMAN items above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:581`: **The new metadata-error drain can wait forever.** An outstanding fragment RPC that never answers now prevents an already-known metadata error from returning. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`) and awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). Previously these metadata errors returned immediately. Documenting the wait does not satisfy the bounded-await rule. Reuse `connect_with_timeout` at the affected composition boundary and verify that a stalled fragment call expires while the PUT preserves the original metadata error; this needs no server-side publication deadline.

- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:2153`: **The GC coverage assertion can count reclamation after the PUT returned.** For `Fate::LandsLater`, the deferred commit is awaited before sampling `reclaimed` at line 2155, while the GC task still runs. Deletions during that await therefore satisfy `run.reclaimed > 0` (`crates/dst/tests/network.rs:2688`) without establishing the promised reclamation before return. Snapshot the counter alongside `finished` and `unanswered`, before the deferred commit await, so the seeded coverage assertion measures the intended overlap.

No additional reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; tests were not rerun. The recorded CI, red/green verification, and diff coverage passed; the two findings above agree with the distinct concerns in the frozen batch-review log.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/commit point and pending leases; boundaries: client–D server, client–zonal metadata and writer–custodian GC (§14.1–§14.2).

- NEEDS-HUMAN [human] — **The new failure drain can retain a failed PUT indefinitely.** `crates/core/src/write.rs:581` now waits for outstanding chunks before returning a metadata error. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`), so a connected but nonresponding D server can retain the PUT and its buffers after a metadata failure that previously returned immediately. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and conflicts with bounded-await discipline. The new documentation acknowledges it (`docs/design/architecture/06-runtime-view.md:34`), but does not establish a bound. The brief carries the timeout scope decision forward for human judgment: authorize a finite client request timeout, preserving the metadata error, or explicitly accept and track the risk in §14.8/§14.9. The corresponding missing abuse-case test is a metadata failure with an outstanding fragment call that never answers, asserting bounded failure and no publication (§14.6–§14.7).

- NEEDS-HUMAN [impl] — **The seeded GC coverage assertion can count reclamation after the PUT returns.** `crates/dst/tests/network.rs:2153` awaits a deferred metadata commit while GC remains active, before sampling `reclaimed` at `crates/dst/tests/network.rs:2155`. The new seed sweep uses that count at `crates/dst/tests/network.rs:2688` to claim reclamation before the PUT answers. A deletion during that intervening await can satisfy the assertion without exercising reclamation during the PUT. Snapshot the count at PUT return, before any further await, and require a seed that actually reaches the intended overlap. This closes a weakness in the new abuse-case evidence for §14.5 Premature GC and Torn write / half-commit observable, under §14.6–§14.7 and ADR-0009.

Reading-only review. Frozen evidence reports passing CI, six regression tests, seeded fault tests and diff coverage; no builds or tests were run for this review. No additional defence weakening found.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | After a metadata fault, the new drain waits without limit, so one connected but silent D server keeps the PUT from ever returning the metadata error it used to return at once. | crates/core/src/write.rs:581 | T3 Runtime \(reviewer\); T4 batched multi-pass review \(3 of 4 blocking entries\); advisory adversary; advisory code review; advisory security review; deferred earlier-round HUMAN rows |
| IMPL | P2 | The seeded GC coverage check reads \`reclaimed\` after awaiting the deferred commit, so a deletion made after the PUT returned can count as reclamation before return. | crates/dst/tests/network.rs:2155 | T5 Judgment \(reviewer\); T4 batched multi-pass review \(TEST-GAP entry\); advisory adversary; advisory code review; advisory security review |
| IMPL | P2 | The doc says that a failed fragment write with no failed metadata call returns the fragment's error, but with more than 30 fragments a metadata fault arriving while lower-numbered fragments are still open returns the metadata error instead. | crates/core/src/write.rs:500-502 | advisory adversary |
| IMPL | P3 | The gateway's \`put\_object\` doc says a lost lease 'waits out the writes already in flight', but leased chunks not yet begun are written too. | crates/server/src/lib.rs:304-306 | build-notes \(builder\) |
| HUMAN | P3 | The prior-art and rejected-work clearance cannot be verified independently, because the supplied history is one synthetic commit with no remote or PR records. | brief.md:62 | T4 Contribution \(reviewer\) |

Proposed follow-up issues (IMPL P3):

* Tighten gateway put\_object doc on what a lost lease waits for

Notes: The T4 batch-review gate is red, but all four of its entries are the unbounded-drain HUMAN item and the GC-sampling IMPL item above, not a test or compile failure. It will stay red until the drain finding is either fixed or recorded-rejected in review-rejected.md with a tracked issue, and the builder cannot write that file. The reviewer and the adversary both confirm the success criterion: red→green reproduced, six hand mutants caught, \`cargo xtask ci\` green. Two §6 \[human\] rows, 'mixed-failure criterion overlooks cancellation inside each chunk' and 'store-quiescence invariant exceeds what the test can establish', were resolved by the 2026-12-28 plan-review revision of the brief, so I left them out as stale. The Validation row repeats that same already-decided trade-off, so I treated it as the standing reminder. C5 mutants are pending and the contribution check is deferred; neither is a finding. Leftover pending leases are already tracked as #1301.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Decide whether to accept timeout-free CLI draining with a tracked follow-up or reopen scope for a bound — one unanswered fragment can indefinitely withhold the metadata error, contrary to bounded-await policy (`target/crates/core/src/write.rs:581`, `target/crates/server/src/cli/store.rs:151`, `target/AGENTS.md:198`; `review-evidence/runtime-probe.log:4`).
- [ ] T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts clearance, but the supplied history is one synthetic commit with no remote or PR records, so duplicate/rejected work cannot be independently excluded (`brief.md:62`, `review-evidence/prior-art.log:9`).
- [ ] T5 Judgment — Make the GC coverage assertion measure reclamation before PUT return — sampling after the deferred commit's await can credit later deletion, weakening the claimed concurrent-GC evidence (`target/crates/dst/tests/network.rs:2153`, `target/crates/dst/tests/network.rs:2155`, `target/crates/dst/tests/network.rs:2688`).
- [ ] Validation — fitness-to-purpose — Decide whether waiting for client calls, while retaining per-chunk cancellation and possible later server publication, satisfies the intended failed-PUT guarantee — these exceptions limit what callers can infer from the returned metadata error (`target/docs/design/architecture/06-runtime-view.md:30`, `target/docs/design/architecture/06-runtime-view.md:32`).
- [ ] **After a metadata fault, one silent D server now keeps the PUT from ever answering. Before this patch the PUT answered at once.** The drain at `crates/core/src/write.rs:581` has no limit, and `connect_fanout` dials without a timeout (`crates/server/src/cli/store.rs:151`).
- [ ] **The seeded test counts GC deletions slightly later than it says it does** (`crates/dst/tests/network.rs:2155`). `reclaimed` is read after the lost commit has been awaited (`:2150-2154`), so a deletion made after the PUT answered is counted. The reach test calls this count "reclaiming fragments of the PUT before it answers" (`:2671`, `:2688`).
- [ ] `crates/core/src/write.rs:581`: **The new metadata-error drain can wait forever.** An outstanding fragment RPC that never answers now prevents an already-known metadata error from returning. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`) and awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). Previously these metadata errors returned immediately. Documenting the wait does not satisfy the bounded-await rule. Reuse `connect_with_timeout` at the affected composition boundary and verify that a stalled fragment call expires while the PUT preserves the original metadata error; this needs no server-side publication deadline.
- [ ] `crates/dst/tests/network.rs:2153`: **The GC coverage assertion can count reclamation after the PUT returned.** For `Fate::LandsLater`, the deferred commit is awaited before sampling `reclaimed` at line 2155, while the GC task still runs. Deletions during that await therefore satisfy `run.reclaimed > 0` (`crates/dst/tests/network.rs:2688`) without establishing the promised reclamation before return. Snapshot the counter alongside `finished` and `unanswered`, before the deferred commit await, so the seeded coverage assertion measures the intended overlap.
- [ ] **The new failure drain can retain a failed PUT indefinitely.** `crates/core/src/write.rs:581` now waits for outstanding chunks before returning a metadata error. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`), so a connected but nonresponding D server can retain the PUT and its buffers after a metadata failure that previously returned immediately. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and conflicts with bounded-await discipline. The new documentation acknowledges it (`docs/design/architecture/06-runtime-view.md:34`), but does not establish a bound. The brief carries the timeout scope decision forward for human judgment: authorize a finite client request timeout, preserving the metadata error, or explicitly accept and track the risk in §14.8/§14.9. The corresponding missing abuse-case test is a metadata failure with an outstanding fragment call that never answers, asserting bounded failure and no publication (§14.6–§14.7).
- [ ] **The seeded GC coverage assertion can count reclamation after the PUT returns.** `crates/dst/tests/network.rs:2153` awaits a deferred metadata commit while GC remains active, before sampling `reclaimed` at `crates/dst/tests/network.rs:2155`. The new seed sweep uses that count at `crates/dst/tests/network.rs:2688` to claim reclamation before the PUT answers. A deletion during that intervening await can satisfy the assertion without exercising reclamation during the PUT. Snapshot the count at PUT return, before any further await, and require a seed that actually reaches the intended overlap. This closes a weakness in the new abuse-case evidence for §14.5 Premature GC and Torn write / half-commit observable, under §14.6–§14.7 and ADR-0009.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- [ ] **The mixed-failure criterion overlooks cancellation inside each chunk.** `brief.md:12-18` promises completion of every started fragment after a metadata error, including when a drained write fails, while `brief.md:38-40` excludes changes to fragment-failure behavior. On the target, `crates/core/src/write.rs:493` queues chunk futures, and each chunk uses fail-fast `try_join_all` (`crates/core/src/write.rs:260-284`): one fragment error drops that chunk's pending sibling futures. Merely draining every queued chunk therefore cannot satisfy the promised fragment guarantee. The `EcScheme::None` reproduction (`brief.md:41`) cannot expose this. Resolve the mixed-failure exception explicitly, or include fragment draining during metadata-error handling in scope; require a multi-fragment case where a fragment fails after the metadata fault while a sibling remains pending. Preserve the ordinary fragment-error behavior promised in `brief.md:20-21`.
- [ ] **The store-quiescence invariant exceeds what the proposed test and drain can establish.** `brief.md:27-28` promises that nothing remains “acting on the store,” and `brief.md:18` retains the metadata error even when a drained fragment fails. But the buffered writer passes no authorization deadline (`crates/core/src/write.rs:282`); the trait explicitly calls that write unbounded (`crates/traits/src/lib.rs:1510-1513`). The production adapter also states that a client timeout cannot distinguish a definite refusal from a write that “may still land” (`crates/chunkstore-grpc/src/client.rs:422-429`). Thus even awaiting every fragment future through a transport error cannot guarantee that the D server has stopped writing. Revise the criterion and both planned documentation changes to distinguish completion of client futures from remote completion, explicitly covering transport errors masked by the metadata error. Otherwise this promises a separate remote-write guarantee that the yielding-store counters cannot verify.
- [ ] **The new wait has no bound on the cluster write path, so a PUT that used to report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's await is, by the chunk store" (`crates/core/src/write.rs:481`, `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel has no request deadline, and that a call to a silent peer "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-312`). Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result. In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one partition cuts off both the metadata store and a D server. Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out of scope, so the builder should not choose alone.
- [ ] **A metadata fault beside a silent D server now hangs the PUT, where it used to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The brief accepts that because the wait "stays bounded … by the chunk store", but that premise is false for the cluster CLI: `cluster_put` dials with `connect_fanout` (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`). Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s. The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no admission layer. A live Wyrd D server cuts a stuck handler after 30 s (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no metadata fault already hangs there, and so does the wait after a refused renewal. Only the metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout` dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should not choose.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Decide whether to accept timeout-free CLI draining with a tracked follow-up or reopen scope for a bound — one unanswered fragment can indefinitely withhold the metadata error, contrary to bounded-await policy (`target/crates/core/src/write.rs:581`, `target/crates/server/src/cli/store.rs:151`, `target/AGENTS.md:198`; `review-evidence/runtime-probe.log:4`).; T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts clearance, but the supplied history is one synthetic commit with no remote or PR records, so duplicate/rejected work cannot be independently excluded (`brief.md:62`, `review-evidence/prior-art.log:9`).; T5 Judgment — Make the GC coverage assertion measure reclamation before PUT return — sampling after the deferred commit's await can credit later deletion, weakening the claimed concurrent-GC evidence (`target/crates/dst/tests/network.rs:2153`, `target/crates/dst/tests/network.rs:2155`, `target/crates/dst/tests/network.rs:2688`).; **The seeded test counts GC deletions slightly later than it says it does** (`crates/dst/tests/network.rs:2155`). `reclaimed` is read after the lost commit has been awaited (`:2150-2154`), so a deletion made after the PUT answered is counted. The reach test calls this count "reclaiming fragments of the PUT before it answers" (`:2671`, `:2688`).; `crates/core/src/write.rs:581`: **The new metadata-error drain can wait forever.** An outstanding fragment RPC that never answers now prevents an already-known metadata error from returning. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`) and awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). Previously these metadata errors returned immediately. Documenting the wait does not satisfy the bounded-await rule. Reuse `connect_with_timeout` at the affected composition boundary and verify that a stalled fragment call expires while the PUT preserves the original metadata error; this needs no server-side publication deadline.; `crates/dst/tests/network.rs:2153`: **The GC coverage assertion can count reclamation after the PUT returned.** For `Fate::LandsLater`, the deferred commit is awaited before sampling `reclaimed` at line 2155, while the GC task still runs. Deletions during that await therefore satisfy `run.reclaimed > 0` (`crates/dst/tests/network.rs:2688`) without establishing the promised reclamation before return. Snapshot the counter alongside `finished` and `unanswered`, before the deferred commit await, so the seeded coverage assertion measures the intended overlap.; **The seeded GC coverage assertion can count reclamation after the PUT returns.** `crates/dst/tests/network.rs:2153` awaits a deferred metadata commit while GC remains active, before sampling `reclaimed` at `crates/dst/tests/network.rs:2155`. The new seed sweep uses that count at `crates/dst/tests/network.rs:2688` to claim reclamation before the PUT answers. A deletion during that intervening await can satisfy the assertion without exercising reclamation during the PUT. Snapshot the count at PUT return, before any further await, and require a seed that actually reaches the intended overlap. This closes a weakness in the new abuse-case evidence for §14.5 Premature GC and Torn write / half-commit observable, under §14.6–§14.7 and ADR-0009.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
