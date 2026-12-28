# Result — issue 1327 / list-fragments-beyond-one-message

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a D server that holds more than about 175,000 fragments cannot be listed over
  gRPC, so no garbage collection pass over the fleet can finish. `ListFragments` is one unary RPC
  (`crates/proto/proto/wyrd/v0/chunk.proto:120`). The server puts every id in one
  `FragmentListResponse` (`crates/chunkstore-grpc/src/server.rs:175-188`) and the client reads it
  as one message (`crates/chunkstore-grpc/src/client.rs:311-324`). No code under `crates/` raises
  tonic's 4 MiB decode limit. One id costs about 24 bytes on the wire, so the call fails near
  174,700 ids: about 170 GiB of stored data at RS(6,3) with 1 MiB chunks.
  Three passes list the fleet and fail on it every time:
  - **GC** (`crates/custodian/src/gc.rs:828-841`) lists and judges one server at a time and ends at the
    first listing that fails. Work done on servers listed **before** the big one stands (an
    expired-lease fragment is deleted at once, `gc.rs:1009`; the queued cleanup is still committed,
    `gc.rs:664-669`). The big server and every server listed after it are never reclaimed, the last
    unfilled batch of orphan reclaims is dropped, and the sweep of leftover marks never runs.
  - **The post-restore reconcile** (`crates/custodian/src/restore.rs:757-768`) lists the whole fleet
    before it marks anything, so it marks nothing.
  - **The retirement listing** (`crates/custodian/src/retirement.rs:595-615`) needs the whole fleet, so
    it holds the retirement.
- Success criterion: `GrpcChunkStore::list_fragments` against a D-server service holding
  **400,000** fragment ids returns every id exactly once. RED on `origin/main` (the call fails with
  tonic's "decoded message length too large"), GREEN with the fix, with no gRPC message-size limit
  raised on either end. Also, in the same test file (these need not be red on the base):
  1. a store whose listing fails part way makes the whole `list_fragments` call an error, never a
     shorter `Ok`;
  2. a request encoded as today's empty `FragmentListRequest` (an old client) is answered with the
     whole listing when it fits one message, as today. When it does not fit, the old client gets an
     error, never a partial listing it would take as complete.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make the fragment listing travel in bounded messages, end to end, so its size is not
  capped by one gRPC message. Rules the change must keep:
  - **Wire change by addition only** (ADR-0002; `08-crosscutting-concepts.md` §8.7): no field or RPC
    is repurposed, and versions one apart interoperate in both directions. A new client against an
    old D server gets what it gets today: the whole listing, or an error when it is too big. An old
    client against a new D server is criterion 2.
  - **Bounded work per message.** The D server cuts a request at 30 s
    (`crates/server/src/dserver.rs`, `DEFAULT_REQUEST_TIMEOUT`) and the custodian's client at 10 s
    (`crates/server/src/cli/custodian_role.rs:10`). So serving one bounded piece from the filesystem
    store must not read every chunk directory again
    (today `crates/chunkstore-fs/src/lib.rs:457-500` walks the whole tree into one `Vec`). Reading
    the root's directory names per piece is acceptable; not having to is better, if it stays simple.
  - **It ends.** A server that answers "more" without advancing is an error at the client, not an
    endless loop.
  - `ChunkStore::list_fragments` keeps its signature and meaning. If the trait
    (`crates/traits/src/lib.rs:1510`) gains a method, it has a correct default body: about 75 files
    implement `ChunkStore`, and the binding test's double must compile on the unfixed base.
  - The generated stubs also build under `--cfg madsim` (`crates/proto/build.rs`), where the DST
    network suite runs the real client.
  - **Seeded simulation coverage** (AGENTS.md § *Test fidelity*: a new concurrent path lands with it),
    because a listing in pieces now runs beside writes and deletes. Described under *Test file*.
  - Living architecture updated in the same PR (an RPC changes): how a D server is listed, the
    skew rule above, and the limit that remains (*What this does not promise*). /
  **out of scope:** raising `max_decoding_message_size` (it only moves the ceiling); fragment
  **payload** size (#880); the custodian passes that load all inode records at once (#1337); the
  memory a caller uses to hold a whole listing (`list_fragments` still returns a `Vec`); changing
  any custodian caller.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 82.8% — 140 of 169 instrumentable changed lines executed (floor 80%); 169 of 736 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.77s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1327’s fix for fragment listings exceeding gRPC’s 4 MiB limit passes independent red→green verification; the excluded-memory follow-up and operational fitness remain for sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is falsifiable: 400,000 exact-once ids, complete-or-error failure semantics, and bidirectional version compatibility, with disk-scale limits explicitly excluded (`brief.md:24`, `brief.md:42`, `brief.md:64`). |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution compiled and rejected a 9,511,110-byte listing against the 4,194,304-byte limit; two tests failed by assertion (`review-rerun.log:182`, `review-rerun.log:197`, `review-rerun.log:204`). |
| C3 Change | PASS | Existing callers retain the complete-listing contract and adjacent versions interoperate; the additive wire fields and default trait method preserve that boundary (`crates/proto/proto/wyrd/v0/chunk.proto:82`, `crates/traits/src/lib.rs:1524`, `crates/chunkstore-grpc/src/server.rs:190`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently passed all three binding tests; frozen full CI passed, while the local full-CI rerun fails only on the snapshot’s missing advisory gitlink (`review-rerun.log:251`, `gate-logs/C4-ci.log:6648`, `review-ci.log:5344`). |
| C5 Causal adequacy | PASS | Bounded messages remove the demonstrated transport ceiling, and the filesystem walk preserves advancing, nonoverlapping ranges; the complete-or-error assertions exercise the cause (`crates/chunkstore-grpc/src/server.rs:220`, `crates/chunkstore-fs/src/lib.rs:618`, `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:111`). |
| T1 Structure | PASS | Pagination remains on the existing storage seam, with a default for other implementations and a filesystem override; maintenance callers require no migration (`crates/traits/src/lib.rs:1526`, `crates/traits/src/lib.rs:1546`, `crates/chunkstore-fs/src/lib.rs:470`). |
| T2 Shape | PASS | Stateless cursors and one filesystem walker keep the extension localized; architecture documentation covers compatibility and the remaining limits (`crates/chunkstore-fs/src/lib.rs:607`, `docs/design/architecture/05-building-block-view.md:193`, `docs/design/architecture/08-crosscutting-concepts.md:91`). |
| T3 Runtime | PASS | Listing waits have finite retry and whole-call budgets; independently passing tests cover cursor-preserving retries, terminal failures, and timeout without partial results (`crates/chunkstore-grpc/src/client.rs:340`, `crates/chunkstore-grpc/src/client.rs:440`, `review-ci.log:590`, `review-ci.log:594`). |
| T4 Contribution | NEEDS-HUMAN | Identify and link the follow-up issue owed for excluded whole-listing memory usage — iteration 3 requires that disposition, but the documentation still says no issue tracks it and independent searches found no dedicated tracker (`brief.md:141`, `docs/design/architecture/14-threat-model.md:181`, `review-scope.log:1`). |
| T5 Judgment | PASS | The prior deadline and admission concerns have executable regressions; the root-directory scanning limitation remains the expressly settled #1364 deferral (`crates/chunkstore-grpc/src/client.rs:709`, `crates/chunkstore-grpc/src/client.rs:754`, `crates/chunkstore-fs/src/lib.rs:626`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the five-minute per-server budget and documented scale envelope meet Alpha’s maintenance and shutdown needs — protocol correctness does not establish production disk capacity or acceptable fleet-wide latency (`docs/design/architecture/05-building-block-view.md:200`, `docs/design/architecture/05-building-block-view.md:202`). |

The outstanding contribution item is the disposition already required by the brief. Whole-listing caller memory remains outside implementation scope. The independent searches distinguish it from #262’s metadata-directory buffering, #1337’s inode scans, and #1364’s filesystem listing cost (`review-scope.log:77`). The tracked #1364 deferral is settled and is not raised again as a patch defect.

Prior-art clearance is independently complete for the brief’s affected paths: the proto, gRPC implementation directory, and filesystem implementation. Main history contains 4, 16, and 9 commits respectively; pagination was absent. All 573 closed PRs were enumerated, and the changed files of all 27 closed-unmerged PRs were checked: none touches those three surfaces (`review-prior-art.log:3`, `review-prior-art.log:9`, `review-prior-art.log:27`, `review-prior-art.log:38`).

The independent red leg used `git stash` on the disposable target while retaining the new test; `git stash pop` restored the patch before the green leg. The test compares both length and the complete id set. Filesystem tests also exercised churn between pages, empty pages, cursor extremes, scratch entries, and the page-time cutoff (`review-ci.log:550`, `review-ci.log:562`). No message-size limit is raised. The cause is transformed at the wire and filesystem boundaries; the C5 capability-probe/load-time-guard smell does not apply.

The independent seeded simulation run passed, including all 16 network tests and both new listing properties (`review-ci.log:6037`, `review-ci.log:6039`, `review-ci.log:6051`). The checked runner sets `--cfg madsim` and 50 seeds (`xtask/src/main.rs:1780`, `xtask/src/main.rs:1816`); the listing tests use the real filesystem adapter and gRPC client/service and assert that churn or a later-page failure actually occurred (`crates/dst/tests/network.rs:2378`, `crates/dst/tests/network.rs:2531`, `crates/dst/tests/network.rs:2582`). Tier-2 nightly observation is appropriate for this networked D-server change; no live-fleet run or disk-capacity measurement is claimed.

The local full-CI caveat is a property of the supplied snapshot. Both its base tree and index lack `.github/advisory-db`, while `.gitmodules` still declares it; the patch does not change that path (`review-grounding.log:24`). Consequently the index assertion fails and the dependency audit cannot obtain its pin (`review-ci.log:5344`, `review-ci.log:5362`). The frozen original-worktree run actually fetched pin `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239`, ran the dependency walls, and finished green (`gate-logs/C4-ci.log:5873`, `gate-logs/C4-ci.log:5916`, `gate-logs/C4-ci.log:6648`). This is an environment caveat for the human, not a C4 patch failure or an unmet dependency in the original evidence.

Frozen gate adjudication and its limits:

- **C4-verify — PASS:** independently reproduced; pre-fix 1 passed/2 failed, patched 3 passed (`review-rerun.log:204`, `review-rerun.log:251`).
- **C4-ci — PASS on frozen evidence:** original full CI passed; the independent attempt has the snapshot caveat above. Its relevant filesystem/client tests, 50-seed DST, formatting, clippy, build, documentation checks, and structural scanners passed (`review-ci.log:3`, `review-ci.log:550`, `review-ci.log:594`, `review-ci.log:5363`).
- **C4-diff-cov — PASS on frozen evidence:** 140/169 instrumentable changed lines executed, 82.8%; 567 other changed lines were unscored. This does not establish 82.8% coverage of the entire diff (`gate-logs/C4-diff-cov.log:425`, `gate-logs/C4-diff-cov.log:467`). The instance-scoped wrapper was not recreated.
- **T4-batch-review — PASS on frozen evidence:** three completed review passes reported no findings; the wrapper is instance-scoped (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row is not a missing-evidence finding.
- **host-tikv — PASS:** both feature-clippy commands independently completed successfully (`review-tikv.log:1`, `review-tikv.log:210`).
- **C5-mutants — N/A this round:** scheduled for the settled round and still pending; no mutation result is asserted (`check-gates.json:70`).

All source citations above refer to the supplied `$PDCA_TARGET`, whose patch matches `patch.diff` after restoration (`review-grounding.log:6`). The advisory review leaves the patch unchanged.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1327

The success criterion holds; I could not refute it. I did refute one half of the invariant, "a listing is either complete or an error", in one narrow case (first bullet). I ran everything below in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:633`: **a store root that disappears between two pieces ends the listing as a short `Ok`.** `walk` answers `NotFound` on the root with an empty page and `next: None`, even when `after` is set. The client reads that as "complete".
  - **Failing case, run over real gRPC:** an `FsChunkStore` holding 100 fragments, answering 4 per piece, with its root renamed away after the first piece. `GrpcChunkStore::list_fragments` returned `Ok` with 4 ids. `health()` on the same store said `Unhealthy`.
  - **This is new.** The old single walk returned `Err("No such file or directory")` when I renamed the root during it, because opening the next chunk directory failed (`:486` before the patch).
  - **Why it matters:** GC deletes old marks whose position no listing reported (`crates/custodian/src/gc.rs:826-841`), which is the harm the brief names.
  - **How narrow it is:** the root must vanish after one piece has opened its last directory and before the next piece opens the root. A shed piece stretches that gap by up to 9.1 s. A listing that starts after the root is gone returns an empty `Ok`, as it did before the patch.
  - **Fix:** return the empty page only when `after` is `None`; with a cursor, a missing root is an error. The new test covers only the `None` case (`crates/chunkstore-fs/tests/conformance.rs:263`).
  - This fix does not catch a root that is itself a mount point and is left behind as an empty directory.

- NEEDS-HUMAN [impl] — **two statements in the architecture docs are wrong.**
  - `docs/design/architecture/14-threat-model.md:180-181` says #1327 "bounded the time and left the size". It did not leave the size alone. Before the patch, tonic's 4 MiB decode limit capped a listing at about 174,700 ids, roughly 5.6 MB in the caller. The patch removes that cap.
  - `docs/design/architecture/05-building-block-view.md:202` says "Two limits remain" and names the root's directory names and the caller's memory. The five-minute budget described at `:200` is a third. On a slow disk each piece stops after 2 s of opening directories, so the budget caps how many chunks can be listed.

- NEEDS-HUMAN [human] — `crates/chunkstore-grpc/src/client.rs:228-245`, `:365`: **a compromised D server can now exhaust the custodian's memory well inside the five-minute budget.**
  - **Measured:** a peer that always advances and sends 170,000 ids per answer made the real client accept 41.8 million ids in 4 s on loopback (release build). That is about 1.3 GB at 32 bytes an id, and the budget allows 75 times as long. A real network would be slower.
  - `accept_piece` also does not enforce the `page_limit` the client sent. It asked for at most 65,536 ids and took 170,000 per answer.
  - The brief puts caller memory out of scope, and the threat model admits the gap. But the exposure is new with this patch, and the follow-up issue that iteration 3 asked for still does not exist ("no issue tracks that yet", `14-threat-model.md:181-182`).
  - **Decide:** file that issue and accept the gap for now, or require a cap on ids per listing in this PR.

- NEEDS-HUMAN [human] — `crates/chunkstore-grpc/src/client.rs:207`, `crates/server/src/cli/connector.rs:17`: **the five-minute budget is fixed in the deployed custodian, and it lets one D server hold up repair for longer.**
  - Iteration 1 asked for a *configurable* budget. `with_listing_budget` exists, but no code in `crates/server` calls it and there is no CLI flag. An operator whose disk needs longer has no remedy.
  - Scrub, reconstruction and GC run one after another in one interval, and a stop request is honoured only between intervals (`crates/server/src/custodian.rs:695-702`). One listing used to end within the 10 s request timeout. It can now take 300 s per D server, delaying the next repair pass and a clean shutdown by that much.
  - **Decide:** whether five minutes with no operator setting is acceptable.

## Attempted, could not refute

- **Red to green.** Reproduced. Without the production change, the 400,000-id test fails with "decoded message length too large: found 9511110 bytes"; with it, all 3 tests pass. The test uses the real client, the real service and a real socket.
- **What the second red shows.** `a_listing_that_fails_part_way…` is red on the old code only because its own "at least 2 calls" check fails, not because the old code returned a short listing. The brief did not require it to be red.
- **The real filesystem store at size.** The binding test uses an in-memory double, so I listed 400,000 real chunk directories over gRPC with a 10 s request timeout. It returned all 400,000 in 4.4 s, in 7 pieces of at most 0.7 s each. The disk cache was warm; I did not measure a cold or slow disk.
- **The simulation legs.** Both passed over 3,000 seeds, so their "reached the race" checks do not look flaky. They also catch real bugs: skipping the rest of a chunk cut between pieces failed both legs, and returning the partial list on a failure failed the second.
- **Version skew, cursor edges and message size.** I read the paths for an old client, an old server, `page_limit` 0, a cursor at the last index or last id, and the widest possible ids. I found no failing case.
- **GC with a longer listing.** Each position is still observed after the pass's clock reading, which is what the mark sweep relies on.

## Not checked

- `C5-mutants` is still pending in `check-gates.json`. I ran only the two hand-made mutations above.
- I did not re-run the full `cargo xtask ci`; I relied on its log.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No introduced correctness bugs or actionable reuse, simplification, or efficiency issues were identified in this diff.

Reviewed the target source against the brief and standing rubric, with the frozen CI, red-to-green, and coverage evidence. Checks were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and GC orphan metadata; boundaries: least-trusted D server ↔ custodian over gRPC, filesystem names → fragment identifiers, and dependency supply chain (§14.1–§14.2).

No security findings: no weakening of a defence or missing abuse-case regression identified in this diff against the target's threat model.

- Cursor validation, bounded admission retries, and the whole-listing timeout preserve complete-or-error behavior (`crates/chunkstore-grpc/src/client.rs:228`, `crates/chunkstore-grpc/src/client.rs:340`, `crates/chunkstore-grpc/src/client.rs:440`). The advancing-but-endless and continuously shedding peer regression asserts a budget error, not partial success (`crates/chunkstore-grpc/src/client.rs:754`; §14.5 endless fragment listing, §14.6–§14.7).
- The service validates cursors, rejects zero limits, caps page sizes, and answers legacy requests wholly or with an error (`crates/chunkstore-grpc/src/server.rs:181`). Seeded tests assert that continuously held fragments survive concurrent listing exactly once and that a later-page failure returns an error (`crates/dst/tests/network.rs:2478`, `crates/dst/tests/network.rs:2546`; §14.5 Premature GC, §14.6–§14.7).
- Dependency additions reuse existing locked packages; the diff introduces no new package versions, build scripts, or CI actions (`crates/chunkstore-grpc/Cargo.toml:21`; §14.5 Supply-chain compromise, ADR-0008/ADR-0030).

Whole-listing memory growth is explicitly accepted in §14.8 (`docs/design/architecture/14-threat-model.md:178`). Repeated root scans are deferred to #1364 (`crates/chunkstore-fs/src/lib.rs:626`); neither is re-raised here.

Read-only review. Frozen `gate-logs/C4-ci.log` records passing relevant unit/DST tests and dependency checks; `gate-logs/C4-verify.log` records the binding tests green and the large-listing regression red without the fix. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | A store root that disappears between two listing pieces makes \`walk\` return an empty final page, so the client ends the listing as a short \`Ok\`. | crates/chunkstore-fs/src/lib.rs:633 | check-advisory-adversary |
| HUMAN | P1 | A compromised D server can now make the custodian accept tens of millions of ids \(about 1.3 GB in 4 s measured; \~160 GB extrapolated over the budget\) because the old 4 MiB ceiling on caller memory is gone. | crates/chunkstore-grpc/src/client.rs:228-245 | check-advisory-adversary \(also deferred §6 memory finding\) |
| IMPL | P2 | Two architecture-doc statements are wrong: the threat model says #1327 'left the size', and the building-block view says 'two limits remain' and omits the five-minute budget. | docs/design/architecture/14-threat-model.md:180-181 | check-advisory-adversary |
| IMPL | P2 | \`accept\_piece\` does not enforce the \`page\_limit\` the client sent: it asked for at most 65,536 ids and accepted 170,000 per answer. | crates/chunkstore-grpc/src/client.rs:365 | check-advisory-adversary |
| HUMAN | P2 | No tracker issue exists for the out-of-scope whole-listing memory deferral, and the threat model still says 'no issue tracks that yet'. | docs/design/architecture/14-threat-model.md:181 | check-review T4 Contribution \(also build-notes NEEDS-HUMAN, deferred §6 row\) |
| HUMAN | P2 | The five-minute whole-listing budget is fixed in the deployed custodian \(no CLI or config wiring\), and being per listing it can delay repair and clean shutdown by up to 300 s per D server. | crates/chunkstore-grpc/src/client.rs:207 | check-advisory-adversary \(also deferred §6 repair-delay findings, reviewer validation row\) |

Notes: Every gating gate passes; C5-mutants is pending for the settled round, so mutation resistance is still unassessed, and the deferred §6 C5 item reduces to that. The three §6 brief-level findings \(fleet-wide impact overstated, liveness promise vs filesystem work, missing seeded simulation\) appear resolved by the current brief text and the new DST property 10, so they are not listed. The deferred 'one failed piece discards the listing' findings were addressed in part: shed \(RESOURCE\_EXHAUSTED\) pieces are now retried within the budget, but other transient errors still end the call, and the human should confirm that is enough. The reviewer's local full-CI rerun failed only on a snapshot missing the advisory-db gitlink; the frozen CI run is green.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — iteration 3 requires that disposition, but the documentation still says no issue tracks it and independent searches found no dedicated tracker (`brief.md:141`, `docs/design/architecture/14-threat-model.md:181`, `review-scope.log:1`).
- [ ] Validation — fitness-to-purpose — Decide whether the five-minute per-server budget and documented scale envelope meet Alpha’s maintenance and shutdown needs — protocol correctness does not establish production disk capacity or acceptable fleet-wide latency (`docs/design/architecture/05-building-block-view.md:200`, `docs/design/architecture/05-building-block-view.md:202`).
- [ ] `crates/chunkstore-fs/src/lib.rs:633`: **a store root that disappears between two pieces ends the listing as a short `Ok`.** `walk` answers `NotFound` on the root with an empty page and `next: None`, even when `after` is set. The client reads that as "complete".
- [ ] **two statements in the architecture docs are wrong.**
- [ ] `crates/chunkstore-grpc/src/client.rs:228-245`, `:365`: **a compromised D server can now exhaust the custodian's memory well inside the five-minute budget.**
- [ ] `crates/chunkstore-grpc/src/client.rs:207`, `crates/server/src/cli/connector.rs:17`: **the five-minute budget is fixed in the deployed custodian, and it lets one D server hold up repair for longer.**
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] external dependency: a tracker issue for the memory a fragment listing takes — the sign-off finding from iterations 2 and 3 asks for a link to it, and none exists; filing one is not mine to do. Nothing in the build or the tests waits on it. Draft text and the doc line to change are under "Carry-forward".
- [ ] **The fleet-wide impact is overstated.** `brief.md:7-16` says GC “stops for the whole fleet” and “Nothing is reclaimed after that,” repeating the tracker’s impact claim. At the target, `crates/custodian/src/gc.rs:828-836` lists and judges each server before moving to the next; `:1009` deletes eligible expired-lease fragments immediately, and `:924-925` flushes reclaim batches during that walk. The error path explicitly preserves completed work (`:664-669`: “it costs the pass its remaining work”). A small server preceding an oversized server can therefore still reclaim bytes. Revise the defect to distinguish failure to complete a pass from zero fleet-wide reclamation; the unary-message root cause remains supported.
- [ ] **The liveness promise exceeds the permitted filesystem work.** `brief.md:33-34` promises that fragment count never decides whether maintenance can list a server, but `:56-61` permits rereading all root directory names for every piece. The target has one directory per chunk (`crates/chunkstore-fs/src/lib.rs:91-94`), so that allowance still permits O(C) root enumeration per page and O(C × P) over P pages. Requests remain subject to the 10-second client timeout (`crates/server/src/cli/custodian_role.rs:10`) and 30-second server timeout (`crates/server/src/dserver.rs:73,1200`). The in-memory criterion (`brief.md:26-30`) cannot establish filesystem progress under those limits. Narrow the invariant to removal of the fixed wire-message ceiling and acknowledge the remaining enumeration cost, or specify an actual filesystem work bound and its verification if the stronger guarantee is intended.
- [ ] **The validation plan omits required simulation coverage for the new concurrent walk.** `brief.md:67-68` requires only that the generated stubs build under `--cfg madsim`; `:82-85` places mutation-between-pieces tests in filesystem conformance/unit tests. Target `AGENTS.md:203-205` requires seeded DST coverage for a new concurrent path. The cited filesystem conformance suite uses ordinary `#[test]`/`pollster::block_on` (`crates/chunkstore-fs/tests/conformance.rs:7,48-50`), while the network DST suite explicitly requires a separate simulator run (`crates/dst/tests/network.rs:30-38`). Add a seeded scenario that actually crosses listing-page boundaries during mutation and a later-page failure, asserting stable-fragment completeness and whole-call failure; name its execution command in the brief. Stub compilation alone cannot verify those semantics.
- [ ] C5 Causal adequacy — Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`).
- [ ] **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
- [ ] **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
- [ ] **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- [ ] **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
- [ ] **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.
- [ ] `docs/design/architecture/14-threat-model.md:217-222`: the memory held for one listing is deferred without a tracking issue. The text says only that "#1327 left it out of its scope". The iteration 2 carry-forward asked for a follow-up issue, and the rubric settles a deferral by "tracked in #N". Someone needs to open or name that issue. I am not disputing the deferral, which the brief makes.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — iteration 3 requires that disposition, but the documentation still says no issue tracks it and independent searches found no dedicated tracker (`brief.md:141`, `docs/design/architecture/14-threat-model.md:181`, `review-scope.log:1`).; `crates/chunkstore-fs/src/lib.rs:633`: **a store root that disappears between two pieces ends the listing as a short `Ok`.** `walk` answers `NotFound` on the root with an empty page and `next: None`, even when `after` is set. The client reads that as "complete".; **two statements in the architecture docs are wrong.**. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
