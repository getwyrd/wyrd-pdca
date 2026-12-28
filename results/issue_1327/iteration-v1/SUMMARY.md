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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 92.2% — 83 of 90 instrumentable changed lines executed (floor 80%); 90 of 472 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.73s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1327: remove the single-message limit from D-server fragment listing while preserving complete-or-error results; independent functional checks pass and no implementation defect was found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The 400,000-ID criterion, failure semantics, version-skew rules, and explicit disk-scaling exclusion define a falsifiable, bounded task (`brief.md:24`, `brief.md:46`; `crates/traits/src/lib.rs:1526`). |
| C2 Reproduction (red pre-fix) | PASS | With the fix stashed and the binding test retained, the real gRPC call failed because 9,333,282 bytes exceeded 4,194,304; two tests failed and two passed (`review-red.log:196`, `review-red.log:203`; `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:129`). |
| C3 Change | PASS | The patch meets the scoped contract: unchanged whole-list API, additive wire fields, bounded filesystem pieces, unchanged custodian callers, and current architecture documentation (`crates/traits/src/lib.rs:1530`, `crates/proto/proto/wyrd/v0/chunk.proto:92`, `docs/design/architecture/05-building-block-view.md:193`). |
| C4 Verification (red→green) | PASS | Restoring the patch made all four binding tests pass; the filesystem/gRPC suites passed 105 tests, and `cargo xtask dst` passed its 50-seed campaign including both new properties (`review-green.log:18`, `review-focused.log:60`, `review-dst.log:671`, `xtask/src/main.rs:1780`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`). |
| T1 Structure | PASS | Pagination stays behind the existing storage seam, with a default for other implementations and a filesystem override; no concrete-backend dependency or new global-state/clock dependency is introduced (`crates/traits/src/lib.rs:1556`, `crates/chunkstore-fs/src/lib.rs:478`, `review-scanners.log:40`). |
| T2 Shape | PASS | Existing field identities and empty-request behavior remain compatible; old-client success/error and old-server fallback tests pass, and formatting/docs checks pass (`crates/proto/proto/wyrd/v0/chunk.proto:108`, `review-focused.log:82`, `review-green.log:14`, `review-scanners.log:4`). |
| T3 Runtime | PASS | Pieces bound returned IDs and opened chunk directories, empty pieces advance, and invalid ordering/cursors fail; production retains its per-request timeout and the accepted root-scan deferral (`crates/chunkstore-grpc/src/server.rs:26`, `crates/chunkstore-fs/src/lib.rs:650`, `crates/chunkstore-grpc/src/client.rs:366`, `crates/server/src/cli/custodian_role.rs:10`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the recorded path-based prior-art clearance covers merged and closed/rejected work — the brief records the search, but this snapshot has one synthetic commit, no remote, and no archived search results to independently settle it (`brief.md:118`, `review-history.log:1`, `review-history.log:8`). |
| T5 Judgment | PASS | No builder-fixable concern or scope expansion was found; the optional wire field handles genuinely older peers, rather than masking an eager capability dependency, and the #1364 deferral remains settled (`crates/chunkstore-grpc/src/client.rs:346`, `crates/chunkstore-grpc/src/server.rs:189`, `crates/chunkstore-fs/src/lib.rs:630`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated listing behavior for the intended maintenance deployment — exact-set, partial-failure, and concurrent-change checks pass, while relief for oversized listings requires both peers to be upgraded (`crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:116`, `crates/dst/tests/network.rs:2485`, `docs/design/architecture/08-crosscutting-concepts.md:89`). |

Source citations resolve under `$PDCA_TARGET`; brief, gate, and reviewer-log citations resolve in this review directory. These judgments are advisory, not acceptance gates.

The functional evidence is independently reproduced. I used `git stash push` to restore the pre-fix production tree while retaining the new regression file, ran `cargo test --offline -p wyrd-chunkstore-grpc --test list_fragments_beyond_one_message`, restored the patch with `git stash pop`, and reran the same command. The first run failed on the actual decode ceiling; the second passed all four cases. The restored tree passes `git apply --reverse --check ../patch.diff`, so there is no stale-target caveat (`review-history.log:12`).

The additional checks support both safety and integration. `cargo test -p wyrd-chunkstore-grpc -p wyrd-chunkstore-fs` passed 105 tests, with four existing container-only tests explicitly ignored. `cargo xtask dst` completed successfully, including simulated churn and a later-piece failure; the new tests assert that the required interleavings actually occurred (`review-dst.log:671`, `crates/dst/tests/network.rs:2485`, `crates/dst/tests/network.rs:2510`). Independent `git diff --check`, formatting, typos, docs lint, repository guards, conformance vectors, and statics scans all passed (`review-scanners.log:1`). `ci-dry-run` executed its repository guards only; it is not represented as a full CI rerun.

The remaining gate evidence is attributed to the frozen logs, not to independent execution:

- **C4-ci — PASS on captured evidence:** the log contains workspace clippy/build/tests, dependency scans, conformance, and DST, ending with all checks passed (`gate-logs/C4-ci.log:6642`). The instance wrapper was not rerun here.
- **C4-diff-cov — PASS on captured evidence:** 83 of 90 instrumentable changed lines executed, or 92.2%; 382 additional changed lines were unscored. This does not establish 92.2% coverage of the entire patch (`gate-logs/C4-diff-cov.log:475`, `gate-logs/C4-diff-cov.log:495`).
- **T4-batch-review — PASS on captured evidence:** three completed review passes reported no findings (`gate-logs/T4-batch-review.log:10`). **host-tikv — PASS on captured evidence:** both specified feature-enabled clippy commands completed (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** the contribution artifacts are intentionally drafted after Check; the substantive audit must rerun at publish. Their absence is not a finding or a human-clearance item (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — NEEDS-HUMAN, evidence only:** the pending settled-round row has no `log` or captured survivor results, and `scripts/mutants-in-diff` is absent from the target. No mutation result or implementation defect is inferred (`check-gates.json:69`).

The brief declares no external dependencies, and the binding test exercised real tonic/prost/HTTP/2 with unchanged message limits; the fixture demonstrably exhibits the forbidden failure on the base (`brief.md:94`, `review-red.log:196`). No shim or code-read substituted for compilation. Container integration was not run; the standing rubric's non-gating nightly follow-up is appropriate for this networked-D-server change. The remaining filesystem capacity measurement is already tracked in #1364 and is not reopened here. No `INTEGRATION.md` was supplied or found in the target.

The prior-art limitation is historical, not a patch defect. The brief explicitly names searches over `chunk.proto`, `chunkstore-grpc/src`, and `chunkstore-fs/src/lib.rs` in merged history and closed PRs. Repeating the available path-filtered Git inspection returned only the synthetic base commit; it cannot confirm rejected-work coverage (`review-history.log:8`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1327

**I could not refute the fix against its brief.** The red→green proof reproduces, and I found no input that makes a listing drop a held fragment. Two side effects of listing in pieces need a human decision. Neither appears in the brief or the docs.

## For a human

- NEEDS-HUMAN [human] — **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
  - The D server refuses requests above 64 in flight with a "back off and retry" status (`crates/server/src/dserver.rs:61`, `:151`).
  - I ran 100 listings against an in-memory store that refuses 1 request in 50 as busy. That rate is my choice, not a measured production rate.

    | Ids held | Before the fix | With the fix |
    |---|---|---|
    | 150,000 (fits one message) | 99 of 100 succeed | 55 of 100 succeed |
    | 400,000 | cannot be listed | 20 of 100 succeed |

  - By the same arithmetic, 1,000,000 ids (245 pieces) would succeed about 0.7% of the time.
  - The decision: should the client retry a *transient* piece a bounded number of times? The brief says a failed piece fails the call, so adding this is a scope choice. The tests would still allow it, because their injected faults are terminal, not transient.

- NEEDS-HUMAN [human] — **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
  - Before the fix, the client's 10 s timeout capped that wait for each server. Now only each piece is capped.
  - I measured the real filesystem store over gRPC (release build, NVMe, warm cache, one fragment per chunk):

    | Chunks | Time to list one server |
    |---|---|
    | 150,000 | 1.9 s |
    | 400,000 | 9.9 s |
    | 1,000,000 | 52 s |

  - At 1,000,000 chunks on each of nine servers, that is about 8 minutes per GC pass with no scrub or reconstruction, in a loop whose default interval is 30 s.
  - The (chunks × pieces) cost itself is deferred to #1364, and I am not reopening it. I could not read #1364, so please check that it covers this effect on repair. If not, decide whether it blocks this change or gets its own issue.

## Minor, not worth a round alone

- **The "root went missing" guard misses a restart.** `crates/chunkstore-fs/src/lib.rs:636-640` makes a missing root an error part way through a walk. A restarted D server first recreates its root (`crates/chunkstore-fs/src/lib.rs:73`). I removed the root after piece 1, reopened the store and resumed: it returned `Ok` with no ids and no cursor, so the client would report the earlier pieces as the whole listing. The practical harm is small, because the next listing of that empty root is `Ok` and empty both before and after this patch.
- **C4-verify's "2 red without the fix" is really one proof.** On the base, `a_listing_that_fails_part_way_is_an_error_and_never_a_shorter_listing` does get its error. It goes red only on the count of store calls, 1 instead of 3 (`crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:159`). The brief does not require that leg to be red.

## Tried and could not refute

- **Red→green:** I re-ran both legs. With production reverted, the 400,000-id call fails with "decoded message length too large: found 9333282 bytes". With the fix, all 4 tests pass. The test uses the real client, service and HTTP/2 path.
- **Lost or repeated fragments on a real disk:** 30 listings over gRPC of 20,000 held fragments, beside about 501,000 rounds of re-writing a held fragment and adding and deleting a sibling. None was missing and none was repeated.
- **A default-body store hiding in production:** the only non-test `ChunkStore` wrapper is `FanoutChunkStore` (`crates/chunkstore-grpc/src/fanout.rs:78`). It does not override the paged method, but nothing in the tree calls that method on it.
- **A listing that never ends because writers keep adding ids after the cursor:** I forced this with an in-memory store delayed by 100 ms per piece. It needs more than 4,096 new, higher ids during each piece. The real store took 0.22 s per piece at 1,000,000 chunks, so that means roughly 18,000 new chunks a second. I do not consider it reachable at the sizes measured.
- **Mixed versions:** by reading, the old-client, old-server and rolled-back-server paths are all whole or an error.

**Not checked:** I did not re-run the simulation legs; `gate-logs/C4-ci.log:6591-6592` shows both passing. The C5 mutants row is still pending, so it is not evidence either way. I did not measure a cold cache or a spinning disk.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed pagination boundaries, cursor progress, error propagation, version compatibility, filesystem behavior, and test fidelity against the read-only target source. Validation relied on the supplied frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment availability/durability and GC orphan/lease metadata (§14.1); boundaries: D-server filesystem and gRPC listing into the custodian maintenance plane (§14.2).

- NEEDS-HUMAN [impl] — `crates/chunkstore-grpc/src/client.rs:330`: pagination removes the listing's effective operation deadline. Previously the deployed client's request timeout bounded the single listing RPC; now it bounds each page separately (`client.rs:320`), with no overall time/work budget. Cursor advancement (`client.rs:366`) checks ordering but does not bound completion time. A faulty or compromised D server can therefore keep a listing pending while continuing to report progress. GC awaits this call before continuing (`crates/custodian/src/gc.rs:829`), and the deployed custodian polls shutdown only between completed intervals (`crates/server/src/custodian.rs:700`), so the effect includes stalled subsequent repair/GC intervals and graceful shutdown. This weakens containment across **§14.2 D-server-compromise blast radius** and **§14.4 Denial of service**. Add an independent, configurable whole-listing budget that returns an error without partial results. The **§14.6 abuse-case** regression should assert bounded failure when a peer continues reporting progress without completing; the new test at `crates/chunkstore-grpc/src/client.rs:543` covers stalled/regressing cursors and ordering violations, not this case.

No other security findings. Frozen `C4-ci` and `C4-verify` evidence reports passing completeness, partial-failure, compatibility, cursor-validation and concurrent-listing tests. Review was read-only; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | A paginated listing has no overall time or work budget, so a faulty or compromised D server that keeps advancing its cursor can hold GC, repair and graceful shutdown pending without limit. | crates/chunkstore-grpc/src/client.rs:330 | check-advisory-security-review |
| DESIGN | P2 | Any error on any piece, including a transient 'back off and retry' refusal, fails the whole listing, so a busy server GC could list before \(150k ids: 99% → 55% at a 1-in-50 refusal rate\) now fails most passes. | crates/chunkstore-grpc/src/client.rs:330-339 | check-advisory-adversary |
| HUMAN | P2 | A long paginated listing now blocks scrub and reconstruction in the serial custodian loop, because GC waits for each server's whole listing \(about 8 minutes per pass at 1M chunks on nine servers\). | crates/custodian/src/gc.rs:829 | check-advisory-adversary |
| IMPL | P3 | If the root vanishes mid-walk and a restarted D server recreates it empty, resuming returns Ok with no ids, so the client reports the earlier pieces as the whole listing. | crates/chunkstore-fs/src/lib.rs:636-640 | check-advisory-adversary |
| IMPL | P3 | C4-verify's '2 red without the fix' is effectively one proof: the part-way-failure leg goes red on the base only through its store-call count, not its error semantics. | crates/chunkstore-grpc/tests/list\_fragments\_beyond\_one\_message.rs:159 | check-advisory-adversary |
| HUMAN | P3 | The brief's path-based prior-art clearance \(merged and closed/rejected PRs\) cannot be independently confirmed from this one-commit, remote-less snapshot. | brief.md:118 | check-review \(T4 Contribution\) |

AI-decided (DESIGN P2/P3):

* Any error on any piece, including a transient 'back off and retry' refusal, fails the whole listing, so a busy server GC could list before \(150k ids: 99% → 55% at a 1-in-50 refusal rate\) now fails most passes. → Retry a piece refused with the D server's transient busy status a small bounded number of times \(e.g. 3, with short backoff\) from the same cursor, and keep terminal errors and exhausted retries failing the whole call. This restores pre-fix robustness without ever returning a partial Ok.

Proposed follow-up issues (IMPL P3):

* chunkstore-fs: treat a resumed cursor against a recreated empty root as an error
* Clarify red/green intent of the part-way-failure binding test in #1327

Notes: All gating gates pass. The reviewer independently reproduced red→green on the 400,000-id criterion, and cargo xtask dst passed both new simulation legs. The C5 mutants row is pending for the settled round, so it is not a finding; the reviewer's C5 NEEDS-HUMAN only restates that. The three §6 brief-level rows \(fleet-wide impact overstated, liveness promise vs filesystem work, missing seeded simulation coverage\) look like Plan-stage items the current brief already addresses: it keeps prior-server GC progress, has a 'What this does not promise' section citing #1364, and has a Simulation leg the patch implements. They are left out and can be ticked. The patch is based on main plus 1191 and 1276 and does not apply to plain origin/main, so 1276 must land first. The security budget finding \(DESIGN P1\) and the transient-retry choice interact: any whole-listing budget must leave room for retries and for legitimately large servers.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`).
- [ ] T4 Contribution — Confirm the recorded path-based prior-art clearance covers merged and closed/rejected work — the brief records the search, but this snapshot has one synthetic commit, no remote, and no archived search results to independently settle it (`brief.md:118`, `review-history.log:1`, `review-history.log:8`).
- [ ] Validation — fitness-to-purpose — Accept the demonstrated listing behavior for the intended maintenance deployment — exact-set, partial-failure, and concurrent-change checks pass, while relief for oversized listings requires both peers to be upgraded (`crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:116`, `crates/dst/tests/network.rs:2485`, `docs/design/architecture/08-crosscutting-concepts.md:89`).
- [ ] **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
- [ ] **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
- [ ] `crates/chunkstore-grpc/src/client.rs:330`: pagination removes the listing's effective operation deadline. Previously the deployed client's request timeout bounded the single listing RPC; now it bounds each page separately (`client.rs:320`), with no overall time/work budget. Cursor advancement (`client.rs:366`) checks ordering but does not bound completion time. A faulty or compromised D server can therefore keep a listing pending while continuing to report progress. GC awaits this call before continuing (`crates/custodian/src/gc.rs:829`), and the deployed custodian polls shutdown only between completed intervals (`crates/server/src/custodian.rs:700`), so the effect includes stalled subsequent repair/GC intervals and graceful shutdown. This weakens containment across **§14.2 D-server-compromise blast radius** and **§14.4 Denial of service**. Add an independent, configurable whole-listing budget that returns an error without partial results. The **§14.6 abuse-case** regression should assert bounded failure when a peer continues reporting progress without completing; the new test at `crates/chunkstore-grpc/src/client.rs:543` covers stalled/regressing cursors and ordering violations, not this case.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The fleet-wide impact is overstated.** `brief.md:7-16` says GC “stops for the whole fleet” and “Nothing is reclaimed after that,” repeating the tracker’s impact claim. At the target, `crates/custodian/src/gc.rs:828-836` lists and judges each server before moving to the next; `:1009` deletes eligible expired-lease fragments immediately, and `:924-925` flushes reclaim batches during that walk. The error path explicitly preserves completed work (`:664-669`: “it costs the pass its remaining work”). A small server preceding an oversized server can therefore still reclaim bytes. Revise the defect to distinguish failure to complete a pass from zero fleet-wide reclamation; the unary-message root cause remains supported.
- [ ] **The liveness promise exceeds the permitted filesystem work.** `brief.md:33-34` promises that fragment count never decides whether maintenance can list a server, but `:56-61` permits rereading all root directory names for every piece. The target has one directory per chunk (`crates/chunkstore-fs/src/lib.rs:91-94`), so that allowance still permits O(C) root enumeration per page and O(C × P) over P pages. Requests remain subject to the 10-second client timeout (`crates/server/src/cli/custodian_role.rs:10`) and 30-second server timeout (`crates/server/src/dserver.rs:73,1200`). The in-memory criterion (`brief.md:26-30`) cannot establish filesystem progress under those limits. Narrow the invariant to removal of the fixed wire-message ceiling and acknowledge the remaining enumeration cost, or specify an actual filesystem work bound and its verification if the stronger guarantee is intended.
- [ ] **The validation plan omits required simulation coverage for the new concurrent walk.** `brief.md:67-68` requires only that the generated stubs build under `--cfg madsim`; `:82-85` places mutation-between-pieces tests in filesystem conformance/unit tests. Target `AGENTS.md:203-205` requires seeded DST coverage for a new concurrent path. The cited filesystem conformance suite uses ordinary `#[test]`/`pollster::block_on` (`crates/chunkstore-fs/tests/conformance.rs:7,48-50`), while the network DST suite explicitly requires a separate simulator run (`crates/dst/tests/network.rs:30-38`). Add a seeded scenario that actually crosses listing-page boundaries during mutation and a later-page failure, asserting stable-fragment completeness and whole-call failure; name its execution command in the brief. Stub compilation alone cannot verify those semantics.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the recorded path-based prior-art clearance covers merged and closed/rejected work — the brief records the search, but this snapshot has one synthetic commit, no remote, and no archived search results to independently settle it (`brief.md:118`, `review-history.log:1`, `review-history.log:8`).; `crates/chunkstore-grpc/src/client.rs:330`: pagination removes the listing's effective operation deadline. Previously the deployed client's request timeout bounded the single listing RPC; now it bounds each page separately (`client.rs:320`), with no overall time/work budget. Cursor advancement (`client.rs:366`) checks ordering but does not bound completion time. A faulty or compromised D server can therefore keep a listing pending while continuing to report progress. GC awaits this call before continuing (`crates/custodian/src/gc.rs:829`), and the deployed custodian polls shutdown only between completed intervals (`crates/server/src/custodian.rs:700`), so the effect includes stalled subsequent repair/GC intervals and graceful shutdown. This weakens containment across **§14.2 D-server-compromise blast radius** and **§14.4 Denial of service**. Add an independent, configurable whole-listing budget that returns an error without partial results. The **§14.6 abuse-case** regression should assert bounded failure when a peer continues reporting progress without completing; the new test at `crates/chunkstore-grpc/src/client.rs:543` covers stalled/regressing cursors and ordering violations, not this case.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
