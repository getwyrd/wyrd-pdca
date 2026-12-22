# Result — issue 560 / buffered-put-lease-keepalive

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a buffered PUT whose data phase takes longer than the lease TTL always fails, and
  a retry fails the same way. The buffered write paths stamp every chunk's pending lease once,
  at `now + ttl`, write all fragments, then commit with a lease-conditional create (#490) that
  is evaluated at the commit instant. Nothing extends the leases in between, so any data phase
  past the TTL commits over a lapsed lease and answers `Conflict`, even while the writer is
  making steady progress. The three buffered paths on `origin/main @ 6f1e868`:
  - `wyrd_core::write::write_new_object` (`crates/core/src/write.rs:418-447`): `intent` at
    `:433` stamps `now_fn() + lease_ttl_millis` once; `write_fragments` at `:434`; commit at
    `now_fn()` at `:435-443`. It backs the `wyrd put` CLI (`crates/server/src/cli/store.rs:182`,
    `cli/put_get.rs:109`; CLI TTL 60 s, `crates/server/src/cli.rs:110`).
  - `wyrd_core::write::write_new_object_placed` (`write.rs:485-515`): the same sequence.
  - `Gateway::put_object` (`crates/server/src/lib.rs:295-318`): stamps
    `now_millis() + self.lease_ttl_millis` once at `:301-302`, writes at `:303`, commits through
    `commit_written` (TTL 30 s, `lib.rs:123`).

  The streaming path does not have this defect, within a bounded cadence. `lease_write_chunk`
  (`write.rs:570-633`) renews the in-flight leases to `now + TTL` at the first chunk that
  arrives at or after `renew_at` (`:595`), then sets `renew_at` half a TTL out (`:617`). It
  refuses to revive a lapsed lease (`metadata/pending.rs:240-242`). So chunks that arrive
  **less than TTL/2 apart** always keep their leases, and a stall of **TTL or more** always
  lapses them. Between those two bounds a lapse is possible: with TTL = 100, chunks at 0, 49
  and 100 renew nothing at 49 and find the first lease expired at 100. (The function's doc
  comment, "a stall longer than the TTL between two chunks still lapses", states only the
  second bound.)
  **What counts as progress.** A progress point is **a chunk becoming fully written** (all of
  its fragments acknowledged), the unit the streaming path renews at. The buffered paths write
  every fragment of every chunk at once (`write_fragments`, `write.rs:238-260`,
  `try_join_all`), so a chunk is done when its last fragment is.
- Success criterion: a buffered create through `write::write_new_object` **and**
  `write::write_new_object_placed`, with a data phase that runs past the TTL while making
  progress (logical time advances by **≤ TTL/4 per progress point**, total **≥ 2 × TTL**),
  returns `CommitOutcome::Committed`. The key resolves, the object reads back byte-identical,
  and its pending entries are released. RED on `origin/main` (both answer `Conflict`), GREEN
  with the fix. The three existing tests in `crates/core/tests/buffered_lease_lapse.rs` pass
  **unmodified**: a stall past the TTL with no progress still answers `Ok(Conflict)`, publishes
  nothing, and leaves the pending entries for the sweep.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make every buffered PUT path keep its pending leases live across its data phase
  under the invariant above: `write::write_new_object`, `write::write_new_object_placed`, and
  `Gateway::put_object`. Keep the public signatures of `write_new_object` /
  `write_new_object_placed` as they are on `origin/main`: the CLI, about 20 test files and the
  binding test call them. If they must change, the new test will not compile on C4-verify's red
  leg (scored UNVERIFIABLE), so say so in `build-notes.md`. A stall past the TTL keeps its
  current answer, `Ok(CommitOutcome::Conflict)` from the core helpers, and nothing is
  published. /
  out of scope: the streaming path's behaviour (`stream_write_data`, `lease_write_chunk`): it
  may be reused but must not change; multipart (its own renewal protocol in
  `crates/core/src/multipart/`); the TTL values; making `Gateway`'s clock or TTL injectable for
  tests; the custodian sweep; **a single chunk whose own fragment writes take TTL/2 or longer**
  (e.g. one RS(6,3) chunk, the gateway default at `crates/server/src/lib.rs:57-58`, whose nine
  fragment acknowledgments trickle in slowly). Progress inside one chunk is not a progress
  point on any path, streaming included. Making it one would change the streaming rule, which
  this brief keeps fixed. If the reviewer or Do thinks that case matters, it is a follow-up
  issue raised at sign-off, not part of this fix.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — gate exceeded its 7200s timeout
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.75s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #560: buffered PUT lease keepalive passes the core red→green reproduction, but lacks the required seeded concurrency regression.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The progressing-versus-stalled boundary is falsifiable and preserves the existing API and expiry contract; `brief.md:35`, `brief.md:86`, `crates/core/tests/buffered_lease_renewal.rs:149`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes made both progress cases return Conflict instead of Committed; the stall case stayed green, isolating the missing keepalive; `reviewer-red.log:179`, `crates/core/tests/buffered_lease_renewal.rs:149`. |
| C3 Change | PASS | All three buffered entry points reach the shared renewal rule without changing the existing helper signatures or streaming cadence; `crates/core/src/write.rs:501`, `crates/core/src/write.rs:574`, `crates/server/src/lib.rs:311`, `crates/core/src/write.rs:676`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept the unexercised slow-gateway timing/topology boundary — 25 targeted tests and feature compilation passed independently, but a Gateway PUT exceeding its real 30-second TTL remains inferred from shared code, and diff coverage produced no measurement; `brief.md:115`, `crates/server/src/lib.rs:311`, `gate-logs/C4-diff-cov.log:103`. |
| C5 Causal adequacy | PASS | The missing renewal is addressed at completed-chunk progress points across all buffered callers; no optional-capability probe masks a load-time cause, and expiry refusal remains conditional; `crates/core/src/write.rs:315`, `crates/core/src/write.rs:727`, `crates/core/src/metadata/pending.rs:240`. |
| T1 Structure | PASS | Runtime-independent core traits own the rule and the gateway delegates to them, preserving dependency direction and one clock per lease lifecycle; `crates/core/src/write.rs:297`, `crates/server/src/lib.rs:315`, `crates/server/src/lib.rs:424`. |
| T2 Shape | PASS | The public operation's living architecture documentation is updated, the new test forbids unsafe code, and formatting/docs/global-state scans pass; `docs/design/architecture/05-building-block-view.md:270`, `crates/core/tests/buffered_lease_renewal.rs:25`, `reviewer-scanners.log:1`. |
| T3 Runtime | PASS | Exercised cases preserve byte-identical publication, pending-entry release, stall refusal, and bucket-conflict outcomes; renewal reads the caller's clock and introduces no background keepalive task; `crates/core/tests/buffered_lease_renewal.rs:155`, `crates/core/src/write.rs:318`, `reviewer-green.log:5`, `reviewer-gateway.log:160`. |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-file merged and closed/rejected prior-art disposition — the brief records the search, but this one-commit snapshot has no remote or PR evidence to settle competing or previously rejected work; `brief.md:125`, `reviewer-target.log:1`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Add the required seeded Tier-0 renewal/write/sweep regression — synchronous single-fragment tests leave the newly concurrent lifecycle unproved under reclamation interleavings; `AGENTS.md:203`, `crates/core/tests/buffered_lease_renewal.rs:68`, `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that completed-chunk progress less than TTL/2 apart meets deployment needs — progress solely within one slow chunk remains expressly outside this fix, and passing the bounded reproduction cannot decide operational fitness; `brief.md:53`, `brief.md:97`. |

The review finds one builder-addressable test gap, not an observed production-logic failure. Independent execution confirms the core fix and existing refusal behavior. Gateway timing reach and prior-art disposition remain explicit sign-off decisions. Source citations above are relative to `$PDCA_TARGET`; brief, gate-log, and reviewer-log citations are relative to this review directory.

- **Seeded concurrency coverage is missing.** The new store wrapper advances time after an inline filesystem write (`crates/core/tests/buffered_lease_renewal.rs:68`), and the tests run through `pollster::block_on` (`crates/core/tests/buffered_lease_renewal.rs:177`). They exercise elapsed time, but no concurrent custodian or suspended fragment completion. I searched the existing DST callers: the buffered helpers use constant `|| 0` clocks in `crates/dst/tests/network.rs:354`, `crates/dst/tests/network.rs:412`, and `crates/dst/tests/custodian.rs:601`, so those tests never reach a due renewal. The network sweep test operates after an aborted standalone `write_fragments` call (`crates/dst/tests/network.rs:454`, `crates/dst/tests/network.rs:482`). Add seeded coverage that actually reaches due renewal while other writes remain pending, interleaves reclamation with renewal, checks readable committed bytes, and verifies refused/stalled writes never publish or resurrect reclaimed leases. This is one concern: all three entries in `gate-logs/T4-batch-review.log:13` describe the same gap. No tracked-issue deferral for it is present in the supplied evidence.

- **The independent red→green result is real.** In the disposable target I stashed the three tracked production/documentation changes, retained the untracked binding test, ran the red leg, restored the stash, and ran the green leg. Exactly two tests failed red with Conflict versus Committed; one stall test passed (`reviewer-red.log:179`). All 15 core lease tests then passed (`reviewer-green.log:3`). The existing gateway lease-expiry test and nine bucket-existence tests also passed (`reviewer-gateway.log:151`). These checks exercise the actual patched code with the pinned Rust 1.96.0 toolchain. They do not exercise a slow gateway request across its fixed TTL or a distributed metadata service.

- **The remaining evidence has clear limits.** The brief declares no external dependencies (`brief.md:107`); the core reproduction required none, and the feature checks compiled real crates without a tool shim. The production gateway renewal timing still rests on core-fixture execution plus shared-helper source/compile evidence. The target contains only one synthetic base commit and no remotes (`reviewer-target.log:1`), so the brief's path-based prior-art claims cannot be independently corroborated from this artifact bundle. No `INTEGRATION.md` is present in the target; the supplied standing rubric was applied. All four final file hashes match the patch's new blobs and reverse-apply checking succeeds; the patch is restored and no stash remains (`reviewer-target.log:9`).

Independent commands run from the disposable target, with `CARGO_TARGET_DIR` and `TMPDIR` pointing inside this review directory:

```sh
# Production changes stashed, new binding test retained:
cargo test --offline --locked -p wyrd-core --test buffered_lease_renewal
# After restoring the patch:
cargo test --offline --locked -p wyrd-core --test buffered_lease_renewal --test buffered_lease_lapse --test stream_lease_renewal --test stream_lease_lapse
cargo test --offline --locked -p wyrd-server --test gateway_lease_expiry --test s3_bucket_existence
cargo fmt --all -- --check
python3 docs/publishing/tools/lint_docs.py
cargo xtask statics
cargo clippy --locked -p wyrd-metadata-tikv --features tikv --tests
cargo clippy --locked -p wyrd-server --features tikv,etcd --tests
git diff --check
```

Frozen gate adjudication, distinguished from the independent runs:

- **C4-ci — PASS, log evidence:** the log records actual fmt/clippy/build/tests, dependency checks and DST, ending with all checks passed (`gate-logs/C4-ci.log:5996`). Full CI was not independently repeated; the relevant tests, feature checks and scanners above were. The instance-root wrapper is not a target-checkout tool.
- **C4-verify — PASS:** the log shows three green tests, followed by two failed progress cases and one passing stall case without the production fix (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:43`); independently reproduced.
- **C4-diff-cov — no completed measurement:** the runner timed out after 7,200 seconds (`gate-logs/C4-diff-cov.log:7`). Its core instrumented tests passed, then output stopped as server measurement began (`gate-logs/C4-diff-cov.log:102`). No changed-line coverage figure or patch defect follows from that output.
- **C5-mutants — N/A this round:** explicitly pending until the settled round (`check-gates.json:69`); no mutation result is claimed.
- **T4-batch-review — FAIL:** the captured output reports the unresolved Tier-0 test gap three times (`gate-logs/T4-batch-review.log:13`). Independently grounded and consolidated into the single T5 implementation item above.
- **T4-contribution — N/A:** the contribution artifacts are intentionally drafted later; substantive auditing is owed at publish, not to human clearance now (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** both feature compilations complete in the frozen log (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`) and in the independent replay (`reviewer-clippy.log:211`, `reviewer-clippy.log:386`). This proves compilation, not a live TiKV deployment.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 560 (buffered-put-lease-keepalive)

**Bottom line.** I could not break the fix itself. It keeps leases alive for every completion pattern I tried. What I could refute is the brief's story about how far the fix reaches in production, and one test: the guard test doesn't check the new behaviour it is supposed to guard.

## Evidence re-run

I copied the patched tree to `$TMPDIR` (removed afterwards) and re-ran the proof myself.

- **Red→green holds.** I restored `crates/core/src/write.rs` and `crates/server/src/lib.rs` to the pre-fix base `e61ab9c`. Both binding tests then fail with `left: Conflict`; with the patch they pass. The tests call the real production path: `write::write_new_object[_placed]` → `intent_and_write` (`crates/core/src/write.rs:297`) → `renew_due_leases` (`:727`) → `metadata::renew_pending`. The answer `Committed` is reachable only if the real lease check at commit passes, so the test cannot pass for the wrong reason.
- **One gate message is wrong, harmlessly.** The C4-verify log says "3 test(s) ran red". Only 2 did. The guard test `stalled_buffered_create_still_fails_closed` is green on both legs by design (`gate-logs/C4-verify.log`).

## Refutation attempts that failed (the fix held)

I wrote these as an extra scratch test file. Each one is red before the fix and green after:

- **Out-of-order completion:** chunks yield different numbers of times, so they finish in reverse plan order, TTL/4 apart, 2×TTL in total. Result: `Committed`, reads back byte-identical, pending entries released.
- **Uneven gaps below TTL/2:** gaps of 0.49T, 0.49T, ~0, repeated over 10 chunks (3.4×TTL). Result: `Committed`.
- **RS(6,3):** 9 fragments per chunk at TTL/40 each (one chunk takes 0.225×TTL), 10 chunks. Result: `Committed`, reads back intact, ledger released.
- **The streaming path still behaves the same.** The `lease_write_chunk` refactor (`crates/core/src/write.rs:662-684`) keeps the old order: check whether renewal is due, return `Err(LeaseLapsed)` if it is refused, and re-arm `renew_at` only on success. `stream_lease_renewal` and `stream_lease_lapse` pass.
- **Boundary mutant does no harm.** Changing `now_millis < *renew_at` to `<=` (`crates/core/src/write.rs:734`) passes every lease test, but it doesn't weaken the promise. Renewal still happens at the first progress point after the half-TTL mark. The previous point came at or before that mark and gaps are under TTL/2, so renewal still lands before the lease expires. Not a defect.
- **One clock, as required.** The gateway passes `now_millis` (`crates/server/src/lib.rs:315`), the same clock its commit reads (`:407`, `:424`). The core helpers pass the caller's `now_fn` through (`&mut now_fn`). There is no second clock and no tokio timer.

## Findings

- NEEDS-HUMAN [impl] — The new "stop on refused renewal" early return at `crates/core/src/write.rs:318-322` is untested. I replaced it with `let _ = renew_due_leases(..).await?;` (keep writing), and every test in `buffered_lease_renewal` and `buffered_lease_lapse` still passed. The reason: the lease check at commit (#490) answers `Conflict` anyway. So the guard test `stalled_buffered_create_still_fails_closed` (`crates/core/tests/buffered_lease_renewal.rs:237`) passes before the fix, after it, and under the mutant. It never checks the promise that "the write stops there" (`write.rs:293`). I measured it with a put counter on the stall case: 8 of 8 fragments are written before the fix and under the mutant, 1 of 8 with the fix. Suggested fix: count puts in `SlowChunks` and assert the stalled create stops after its first chunk. That also turns the guard test red→green.
- NEEDS-HUMAN [human] — The brief's production-reach claim doesn't hold. Under Defect and Production reach, the brief says the core helpers "back the `wyrd put` CLI". But both CLI callers pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`; constant at `crates/server/src/cli.rs:109`). With stamp 0, expiry 60 000 and commit at 0, the lease check at commit can never fail, so `wyrd put` never had this defect. After the patch, renewal is never due on those paths (0 < 30 000), so they behave exactly as before. The only caller with a real clock is `Gateway::put_object`, whose own doc says it "serves the CLI demo and in-process callers, not the S3 front door" (`crates/server/src/lib.rs:287`). Its only non-test caller is `cmd_demo`, which writes 11 bytes (`crates/server/src/cli/demo.rs:17`). The DST callers also pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). In short, the patch hardens a library property that no shipped path runs with a moving clock. That is worth having, but sign-off should not record it as fixing a user-visible `wyrd put` failure.
- NEEDS-HUMAN [human] — With a real concurrent fan-out, the progress points the fix relies on may never arrive. `intent_and_write` starts every chunk's fragment writes at once (`crates/core/src/write.rs:310-314`), and the production gRPC fan-out places no client-side limit on in-flight puts (`crates/chunkstore-grpc/src/fanout.rs:159-169`). On a bandwidth-bound link the chunks share bandwidth and finish together near the end. Concrete case: a 158-chunk (158 MiB) `Gateway::put_object` at RS(6,3) is 1 422 concurrent puts. At about 4 MB/s its data phase takes about 40 s, and no chunk completes before the 30 s TTL. The first renewal then finds the original lease lapsed, and the PUT still answers `Conflict`. My scratch "lockstep" probe (every chunk in flight, first completion at 2×TTL) gets `Conflict` after 1 fragment. The brief's out-of-scope clause ("a single chunk whose own fragment writes take TTL/2 or longer") technically covers this, because with full fan-out every chunk's writes span the whole data phase. But the brief also says the test fixture "models a slow backend, which is how a real buffered PUT outruns its lease", and that is not accurate. `SlowChunks` (`crates/core/tests/buffered_lease_renewal.rs:62`) finishes each put on its first poll under `pollster`, so chunks complete one at a time, as on a backend that serializes writes. Capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee reachable in production. That is a design and scope decision: raise it as a follow-up issue, not an in-PR fix.
- NEEDS-HUMAN [impl] — The gating T4 review is red: all 3 passes ask for seeded Tier-0 DST coverage (`gate-logs/T4-batch-review.log`). The rubric backs this: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage". The patch does add a new interleaving: metadata renewals (`crates/core/src/write.rs:727`) awaited between the completions of a concurrent fragment fan-out. No seeded DST test runs a moving clock through any buffered path, because both DST callers pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). The harness to add one already exists: `crates/dst/tests/network.rs:335-360` runs `write_new_object` over a real gRPC `FanoutChunkStore` under madsim. A new test there with a madsim clock closure, slow D servers and a concurrent `sweep_expired_leases` would cover renewal racing the sweep, and the concurrent-completion case above. I could not produce a failing interleaving (out-of-order completion held), so this is a coverage gap, not a known bug.
- Not a refutation, noted for context: while `renew_due_leases` is running, the other chunk writes in `writing` aren't polled (`crates/core/src/write.rs:315-322`). `renew_pending` also issues one `get` per chunk, one after another (`crates/core/src/metadata/pending.rs:232-245`), so a gateway PUT pays up to 158 metadata round trips per renewal. That costs throughput, not correctness: renewal happens at most once per TTL/2, and replies to requests already sent wait in the connection task until the write futures are polled again.
- Not a refutation: C4-diff-cov is `unverifiable` because it hit its 7200 s timeout while measuring `wyrd-server` (`gate-logs/C4-diff-cov.log`). That is an environment problem; the `wyrd-core` measurement it finished shows all 3 new tests green.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/tests/buffered_lease_renewal.rs:176`: Add seeded Tier-0 coverage for the concurrent renewal loop at `crates/core/src/write.rs:315`. These regression tests run `FsChunkStore` under `pollster`, where filesystem operations execute inline (`crates/chunkstore-fs/src/lib.rs:242`), with synchronous redb metadata. They therefore never exercise renewal while other writes are suspended, renewal racing a custodian sweep, or cancellation of outstanding writes after renewal refusal. Existing DST callers use fixed clocks and do not reach renewal (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`). Keep the useful red→green tests and add a seeded scenario with asynchronous chunk completions, one advancing clock, and a concurrent sweep; assert byte-identical publication while leases remain live and no publication or lease resurrection when reclamation wins. This is the rubric's required coverage for a new concurrent path, also identified in the frozen T4 batch-review evidence.

No additional production correctness bugs or reuse, simplification, or efficiency findings were identified in this diff. Validation used the frozen gate evidence; no builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk fragments, metadata/namespace, commit authority and pending leases (§14.1); boundaries: gateway/core to D servers and zonal metadata, and writer to custodian reclamation (§14.2).

- NEEDS-HUMAN [impl] — `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`: Missing seeded abuse-case coverage for buffered renewal racing reclamation. The new loop renews leases while other fragment writes can remain in flight, but the added tests use single-fragment chunks and synchronous FsChunkStore/redb operations under `pollster`, with no concurrent sweep. Existing DST helper calls use a fixed clock (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`), so they never reach renewal. Add seeded Tier-0 coverage using one advancing clock and interleaving chunk completion, renewal and reclamation; assert that referenced fragments survive, expired/swept leases cannot publish, and failed writes remain reclaimable. This is the missing evidence for §14.5 “Premature GC” and “Torn write / half-commit observable,” and §§14.6–14.7 (ADR-0009, ADR-0011, ADR-0015).

No additional defence weakening identified by inspection. Frozen C4-ci evidence reports the buffered and streaming lapse tests passing, and C4-verify confirms the renewal regression is red before the fix and green after it. The frozen T4 review independently reports the same coverage gap. No build or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch review is red: the new concurrent buffered renewal path has no seeded Tier-0 DST test that interleaves due renewal, in-flight fragment writes and a concurrent custodian sweep. | crates/core/tests/buffered\_lease\_renewal.rs:176 | T4-batch-review gate \(3 passes\); also reviewer T5 Judgment, advisory code-review, advisory security-review, advisory adversary |
| HUMAN | P1 | With full concurrent fan-out on a bandwidth-bound link, chunks can all complete near the end of the data phase, so no progress point arrives before the TTL and a large gateway PUT still answers Conflict. | crates/core/src/write.rs:310 | advisory adversary |
| IMPL | P2 | The patch's early return on a refused renewal is untested: a mutant that keeps writing after refusal passes every test, because the commit-instant check still answers Conflict. | crates/core/src/write.rs:318 | advisory adversary |
| HUMAN | P2 | The brief's production-reach claim is wrong: both \`wyrd put\` CLI callers pass a frozen \`// 0\` clock and never had this defect, and the only real-clock caller, \`Gateway::put\_object\`, serves just the 11-byte demo. | crates/server/src/cli/put\_get.rs:124 | advisory adversary |
| HUMAN | P2 | Decide whether to accept that a Gateway PUT running past its real 30-second TTL is unexercised and rests only on shared-code reading and compile evidence. | crates/server/src/lib.rs:311 | reviewer C4 Verification \(red→green\) |
| IMPL | P3 | The C4 diff-coverage gate is unverifiable: it hit its 7200 s timeout while measuring wyrd-server, so no changed-line coverage figure exists. | gate-logs/C4-diff-cov.log:103 | C4-diff-cov gate |
| IMPL | P3 | The C4-verify gate message reports '3 test\(s\) ran red', but only 2 did; the stall guard is green on both legs by design. | gate-logs/C4-verify.log | advisory adversary |
| HUMAN | P3 | Confirm the prior-art disposition \(merged and closed/rejected work on the affected files\), which the one-commit review snapshot cannot corroborate. | brief.md:125 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Fix C4 diff-cov timeout on wyrd-server measurement
* C4-verify: count only tests that actually failed on the red leg

Notes: The binding criterion is met: both helpers go red→green \(independently reproduced\), the reads are byte-identical, and the existing buffered\_lease\_lapse tests pass unmodified. The round still fails on the gating T4 coverage gap. Five sources report that same Tier-0 DST gap; it is listed once above. The two brief-level \[human\] items in §6 \(streaming liveness band and fragment-vs-chunk progress\) are plan-review findings that the revised brief already absorbed: it now states the TTL/2–TTL band and defines a progress point as a completed chunk. They are therefore not listed again, but the human may want to tick them off. The build notes also observe that the commit-instant lease check is no longer independently exercised through the helpers, a possible follow-up. C5 mutants are still pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Decide whether to accept the unexercised slow-gateway timing/topology boundary — 25 targeted tests and feature compilation passed independently, but a Gateway PUT exceeding its real 30-second TTL remains inferred from shared code, and diff coverage produced no measurement; `brief.md:115`, `crates/server/src/lib.rs:311`, `gate-logs/C4-diff-cov.log:103`.
- [ ] T4 Contribution — Confirm the affected-file merged and closed/rejected prior-art disposition — the brief records the search, but this one-commit snapshot has no remote or PR evidence to settle competing or previously rejected work; `brief.md:125`, `reviewer-target.log:1`.
- [ ] T5 Judgment — Add the required seeded Tier-0 renewal/write/sweep regression — synchronous single-fragment tests leave the newly concurrent lifecycle unproved under reclamation interleavings; `AGENTS.md:203`, `crates/core/tests/buffered_lease_renewal.rs:68`, `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`.
- [ ] Validation — fitness-to-purpose — Confirm that completed-chunk progress less than TTL/2 apart meets deployment needs — progress solely within one slow chunk remains expressly outside this fix, and passing the bounded reproduction cannot decide operational fitness; `brief.md:53`, `brief.md:97`.
- [ ] The new "stop on refused renewal" early return at `crates/core/src/write.rs:318-322` is untested. I replaced it with `let _ = renew_due_leases(..).await?;` (keep writing), and every test in `buffered_lease_renewal` and `buffered_lease_lapse` still passed. The reason: the lease check at commit (#490) answers `Conflict` anyway. So the guard test `stalled_buffered_create_still_fails_closed` (`crates/core/tests/buffered_lease_renewal.rs:237`) passes before the fix, after it, and under the mutant. It never checks the promise that "the write stops there" (`write.rs:293`). I measured it with a put counter on the stall case: 8 of 8 fragments are written before the fix and under the mutant, 1 of 8 with the fix. Suggested fix: count puts in `SlowChunks` and assert the stalled create stops after its first chunk. That also turns the guard test red→green.
- [ ] The brief's production-reach claim doesn't hold. Under Defect and Production reach, the brief says the core helpers "back the `wyrd put` CLI". But both CLI callers pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`; constant at `crates/server/src/cli.rs:109`). With stamp 0, expiry 60 000 and commit at 0, the lease check at commit can never fail, so `wyrd put` never had this defect. After the patch, renewal is never due on those paths (0 < 30 000), so they behave exactly as before. The only caller with a real clock is `Gateway::put_object`, whose own doc says it "serves the CLI demo and in-process callers, not the S3 front door" (`crates/server/src/lib.rs:287`). Its only non-test caller is `cmd_demo`, which writes 11 bytes (`crates/server/src/cli/demo.rs:17`). The DST callers also pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). In short, the patch hardens a library property that no shipped path runs with a moving clock. That is worth having, but sign-off should not record it as fixing a user-visible `wyrd put` failure.
- [ ] With a real concurrent fan-out, the progress points the fix relies on may never arrive. `intent_and_write` starts every chunk's fragment writes at once (`crates/core/src/write.rs:310-314`), and the production gRPC fan-out places no client-side limit on in-flight puts (`crates/chunkstore-grpc/src/fanout.rs:159-169`). On a bandwidth-bound link the chunks share bandwidth and finish together near the end. Concrete case: a 158-chunk (158 MiB) `Gateway::put_object` at RS(6,3) is 1 422 concurrent puts. At about 4 MB/s its data phase takes about 40 s, and no chunk completes before the 30 s TTL. The first renewal then finds the original lease lapsed, and the PUT still answers `Conflict`. My scratch "lockstep" probe (every chunk in flight, first completion at 2×TTL) gets `Conflict` after 1 fragment. The brief's out-of-scope clause ("a single chunk whose own fragment writes take TTL/2 or longer") technically covers this, because with full fan-out every chunk's writes span the whole data phase. But the brief also says the test fixture "models a slow backend, which is how a real buffered PUT outruns its lease", and that is not accurate. `SlowChunks` (`crates/core/tests/buffered_lease_renewal.rs:62`) finishes each put on its first poll under `pollster`, so chunks complete one at a time, as on a backend that serializes writes. Capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee reachable in production. That is a design and scope decision: raise it as a follow-up issue, not an in-PR fix.
- [ ] The gating T4 review is red: all 3 passes ask for seeded Tier-0 DST coverage (`gate-logs/T4-batch-review.log`). The rubric backs this: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage". The patch does add a new interleaving: metadata renewals (`crates/core/src/write.rs:727`) awaited between the completions of a concurrent fragment fan-out. No seeded DST test runs a moving clock through any buffered path, because both DST callers pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). The harness to add one already exists: `crates/dst/tests/network.rs:335-360` runs `write_new_object` over a real gRPC `FanoutChunkStore` under madsim. A new test there with a madsim clock closure, slow D servers and a concurrent `sweep_expired_leases` would cover renewal racing the sweep, and the concurrent-completion case above. I could not produce a failing interleaving (out-of-order completion held), so this is a coverage gap, not a known bug.
- [ ] `crates/core/tests/buffered_lease_renewal.rs:176`: Add seeded Tier-0 coverage for the concurrent renewal loop at `crates/core/src/write.rs:315`. These regression tests run `FsChunkStore` under `pollster`, where filesystem operations execute inline (`crates/chunkstore-fs/src/lib.rs:242`), with synchronous redb metadata. They therefore never exercise renewal while other writes are suspended, renewal racing a custodian sweep, or cancellation of outstanding writes after renewal refusal. Existing DST callers use fixed clocks and do not reach renewal (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`). Keep the useful red→green tests and add a seeded scenario with asynchronous chunk completions, one advancing clock, and a concurrent sweep; assert byte-identical publication while leases remain live and no publication or lease resurrection when reclamation wins. This is the rubric's required coverage for a new concurrent path, also identified in the frozen T4 batch-review evidence.
- [ ] `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`: Missing seeded abuse-case coverage for buffered renewal racing reclamation. The new loop renews leases while other fragment writes can remain in flight, but the added tests use single-fragment chunks and synchronous FsChunkStore/redb operations under `pollster`, with no concurrent sweep. Existing DST helper calls use a fixed clock (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`), so they never reach renewal. Add seeded Tier-0 coverage using one advancing clock and interleaving chunk completion, renewal and reclamation; assert that referenced fragments survive, expired/swept leases cannot publish, and failed writes remain reclaimable. This is the missing evidence for §14.5 “Premature GC” and “Torn write / half-commit observable,” and §§14.6–14.7 (ADR-0009, ADR-0011, ADR-0015).
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- [ ] The streaming peer does not satisfy the liveness guarantee attributed to it. `brief.md:22–24` says only a stall longer than the TTL between chunks lapses; `brief.md:44–56` then requires the same progress/liveness property on streaming and buffered paths while `brief.md:80–81` forbids changing streaming behavior. On the target, `crates/core/src/write.rs:595` renews only after the half-TTL threshold, and `:617` resets that threshold only after renewal. With TTL=100 and chunk writes at times 0, 49, and 100, the second write does not renew the first chunk; the third encounters its expired lease although neither inter-chunk gap reaches the TTL (`crates/core/src/metadata/pending.rs:240–242`). Revise the invariant to state the bounded progress cadence actually guaranteed, consistently with the success criterion's TTL/4 bound, rather than treating unchanged streaming as proof of unrestricted progress-based liveness.
- [ ] The proposed success test collapses fragment progress into chunk progress and can approve a fix that still fails the gateway's default durability scheme. `brief.md:35–38` advances time per fragment but tests only `EcScheme::None`; `brief.md:103–105` names the streaming helper as the peer. That helper renews before a chunk, then awaits all of that chunk's fragments without another renewal (`crates/core/src/write.rs:548–559`, `:595–627`). The gateway defaults to RS(6,3), i.e. nine fragments per chunk (`crates/server/src/lib.rs:57–58`; `crates/core/tests/write_fanout.rs:100`). A single chunk whose nine fragment acknowledgments arrive at TTL/4 intervals takes 2.25 TTL with the required steady fragment progress, yet the peer's renewal placement lets its lease expire. Reusing that placement can pass both proposed multi-chunk, single-fragment tests while leaving this case broken. Define whether a progress point means a fragment acknowledgment or a completed chunk. If fragment acknowledgments count, require a deterministic single-chunk RS(6,3) regression and clarify how that obligation coexists with leaving streaming unchanged; otherwise explicitly narrow the promised outcome to chunk-level progress.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Decide whether to accept the unexercised slow-gateway timing/topology boundary — 25 targeted tests and feature compilation passed independently, but a Gateway PUT exceeding its real 30-second TTL remains inferred from shared code, and diff coverage produced no measurement; `brief.md:115`, `crates/server/src/lib.rs:311`, `gate-logs/C4-diff-cov.log:103`.; T4 Contribution — Confirm the affected-file merged and closed/rejected prior-art disposition — the brief records the search, but this one-commit snapshot has no remote or PR evidence to settle competing or previously rejected work; `brief.md:125`, `reviewer-target.log:1`.; T5 Judgment — Add the required seeded Tier-0 renewal/write/sweep regression — synchronous single-fragment tests leave the newly concurrent lifecycle unproved under reclamation interleavings; `AGENTS.md:203`, `crates/core/tests/buffered_lease_renewal.rs:68`, `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`.; The new "stop on refused renewal" early return at `crates/core/src/write.rs:318-322` is untested. I replaced it with `let _ = renew_due_leases(..).await?;` (keep writing), and every test in `buffered_lease_renewal` and `buffered_lease_lapse` still passed. The reason: the lease check at commit (#490) answers `Conflict` anyway. So the guard test `stalled_buffered_create_still_fails_closed` (`crates/core/tests/buffered_lease_renewal.rs:237`) passes before the fix, after it, and under the mutant. It never checks the promise that "the write stops there" (`write.rs:293`). I measured it with a put counter on the stall case: 8 of 8 fragments are written before the fix and under the mutant, 1 of 8 with the fix. Suggested fix: count puts in `SlowChunks` and assert the stalled create stops after its first chunk. That also turns the guard test red→green.; The gating T4 review is red: all 3 passes ask for seeded Tier-0 DST coverage (`gate-logs/T4-batch-review.log`). The rubric backs this: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage". The patch does add a new interleaving: metadata renewals (`crates/core/src/write.rs:727`) awaited between the completions of a concurrent fragment fan-out. No seeded DST test runs a moving clock through any buffered path, because both DST callers pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). The harness to add one already exists: `crates/dst/tests/network.rs:335-360` runs `write_new_object` over a real gRPC `FanoutChunkStore` under madsim. A new test there with a madsim clock closure, slow D servers and a concurrent `sweep_expired_leases` would cover renewal racing the sweep, and the concurrent-completion case above. I could not produce a failing interleaving (out-of-order completion held), so this is a coverage gap, not a known bug.; `crates/core/tests/buffered_lease_renewal.rs:176`: Add seeded Tier-0 coverage for the concurrent renewal loop at `crates/core/src/write.rs:315`. These regression tests run `FsChunkStore` under `pollster`, where filesystem operations execute inline (`crates/chunkstore-fs/src/lib.rs:242`), with synchronous redb metadata. They therefore never exercise renewal while other writes are suspended, renewal racing a custodian sweep, or cancellation of outstanding writes after renewal refusal. Existing DST callers use fixed clocks and do not reach renewal (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`). Keep the useful red→green tests and add a seeded scenario with asynchronous chunk completions, one advancing clock, and a concurrent sweep; assert byte-identical publication while leases remain live and no publication or lease resurrection when reclamation wins. This is the rubric's required coverage for a new concurrent path, also identified in the frozen T4 batch-review evidence.; `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`: Missing seeded abuse-case coverage for buffered renewal racing reclamation. The new loop renews leases while other fragment writes can remain in flight, but the added tests use single-fragment chunks and synchronous FsChunkStore/redb operations under `pollster`, with no concurrent sweep. Existing DST helper calls use a fixed clock (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`), so they never reach renewal. Add seeded Tier-0 coverage using one advancing clock and interleaving chunk completion, renewal and reclamation; assert that referenced fragments survive, expired/swept leases cannot publish, and failed writes remain reclaimable. This is the missing evidence for §14.5 “Premature GC” and “Torn write / half-commit observable,” and §§14.6–14.7 (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
