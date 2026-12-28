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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.1% — 148 of 159 instrumentable changed lines executed (floor 80%); 159 of 722 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.86s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review issue #1327: remove the single-message fragment-listing ceiling while preserving complete-or-error results, version compatibility, and bounded completion; no in-scope implementation defect was found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The 400,000-ID criterion is falsifiable, completeness protects GC evidence, and exclusions are explicit (`brief.md:23`, `brief.md:38`, `brief.md:87`). |
| C2 Reproduction (red pre-fix) | PASS | The unchanged test compiles on the stashed base and fails because 9,333,282 bytes exceed the 4,194,304-byte decoder limit (`review-red-green.log:27`). |
| C3 Change | PASS | Existing callers retain the complete-listing signature; additive wire fields preserve both directions of version skew, with living architecture updated (`crates/traits/src/lib.rs:1530`, `crates/proto/proto/wyrd/v0/chunk.proto:92`, `docs/design/architecture/08-crosscutting-concepts.md:89`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch changes the binding suite from two failures to four passes; frozen full CI passes, with the independent rerun's snapshot caveat explained below (`review-red-green.log:76`, `review-red-green.log:95`, `gate-logs/C4-ci.log:6647`). |
| C5 Causal adequacy | PASS | Bounded wire pieces remove the reproduced message-size cause across the client, service, and filesystem; compatibility negotiation is necessary for supported old peers, not a probe masking an eager side effect (`crates/chunkstore-grpc/src/server.rs:209`, `crates/chunkstore-fs/src/lib.rs:629`). |
| T1 Structure | PASS | The trait default preserves existing implementors, the filesystem supplies bounded directory work, and transport timing uses the simulator's runtime under madsim (`crates/traits/src/lib.rs:1556`, `crates/chunkstore-fs/src/lib.rs:478`, `crates/chunkstore-grpc/Cargo.toml:36`). |
| T2 Shape | PASS | Stateless ordered cursors support empty intermediate pages and enforce progress without server-side listing sessions; conformance checks both the default and filesystem implementations (`crates/chunkstore-grpc/src/client.rs:334`, `crates/chunkstore-fs/tests/conformance.rs:237`). |
| T3 Runtime | PASS | Native tests and the independent 50-seed simulation sweep exercise whole-call timeout, partial-error handling, and concurrent listing; the runtime timer owns the budget (`review-ci.log:587`, `review-ci.log:3735`, `review-ci.log:6034`, `review-ci.log:6039`, `crates/chunkstore-grpc/src/client.rs:422`). |
| T4 Contribution | NEEDS-HUMAN | Record one scope disposition and a follow-up issue for the duplicated caller-memory concern — the brief excludes it, but the frozen batch gate records no rejection; prior-art clearance is now independently complete (`brief.md:89`, `gate-logs/T4-batch-review.log:13`, `AGENTS.md:219`, `review-prior-art.log:3`). |
| T5 Judgment | PASS | The requested whole-listing deadline is wired through the deployed connector, and seeded tests require real inter-page churn and a later-page failure; the tracked #1364 performance deferral remains settled (`crates/server/src/cli/connector.rs:22`, `crates/dst/tests/network.rs:2486`, `crates/dst/tests/network.rs:2514`, `crates/chunkstore-fs/src/lib.rs:630`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Choose the release's listing budget and acceptable maintenance/shutdown delay — 400,000-ID correctness is demonstrated, but representative deployment-disk timing and the documented NVMe capacity extrapolation are not established by these gate logs (`docs/design/architecture/05-building-block-view.md:195`, `docs/design/architecture/05-building-block-view.md:197`). |

The functional fix is supported; the remaining scope decision should not automatically send the builder back to expand this patch. Both batch findings describe the same accumulation at `crates/chunkstore-grpc/src/client.rs:346`. A time budget does not establish a memory bound, but caller memory is explicitly excluded by `brief.md:89`; an additional ceiling or externally stored listing changes that decision. I decline it as an in-PR implementation demand. The supplied evidence does not provide a separate tracking issue, so T4 asks for the issue reference and recorded disposition required by `AGENTS.md:219`. The gate's actual `FAIL` and `check-gates.json` overall failure remain unchanged.

Source citations above are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this review directory. The supplied source matches the patch: reverse-application checking succeeds, the tracked diff is byte-identical after stash/pop, and no reviewer stash remains (`review-target-state.log:1`, `review-target-state.log:7`). No builder notes were consulted.

The gate evidence supports these specific conclusions:

- **C4-verify — PASS, independently reproduced.** The binding test was retained while tracked changes were stashed. The original size failure is an assertion failure, not a compilation failure; the second red checks that a later-page fault was actually reached. After restoration all four cases pass (`review-red-green.log:24`, `review-red-green.log:30`, `review-red-green.log:89`).
- **C4-ci — PASS in the frozen original-worktree evidence.** The original full run ends successfully (`gate-logs/C4-ci.log:6647`). The local rerun exercises the real toolchain, including formatting, clippy, builds, tests, documentation rendering and structural scanners. Its missing-advisory-gitlink limitation is a target-state caveat: the gitlink is absent from both this synthetic base and its index (`review-target-state.log:11`), causing `xtask/tests/advisory_db.rs:67` and advisory-pin preparation to fail (`review-ci.log:5341`, `review-ci.log:5359`). This does not establish a patch defect or an independently green full CI run. The frozen log records the successful pinned-database audit (`gate-logs/C4-ci.log:5869`, `gate-logs/C4-ci.log:5876`).
- **C4-diff-cov — PASS from the frozen log, not independently recomputed.** The instance-scoped wrapper is not supplied. Its log shows 148/159 instrumentable changed lines executed, 93.1%, over 940 tests; 563 changed lines are unscored, so this is not 93.1% coverage of the entire patch (`gate-logs/C4-diff-cov.log:1602`, `gate-logs/C4-diff-cov.log:1626`).
- **host-tikv — PASS, independently rerun.** Both requested feature-enabled clippy commands complete with the real compiler (`review-tikv.log:105`, `review-tikv.log:204`). These are compile checks, not a claim that a live TiKV service was exercised; the listing brief requires no external service (`brief.md:94`).
- **T4-batch-review — FAIL as recorded.** Three review passes ran; two reports duplicate the single memory concern adjudicated above (`gate-logs/T4-batch-review.log:10`, `gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A.** The publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is needed for this deferral.
- **C5-mutants — pending, not evidence of a pass.** This round schedules the non-gating mutation campaign for the settled round and provides no mutation result; C5 above is the independently assessed causal judgment, not a claim about surviving mutants (`check-gates.json:69`, `AGENTS.md:72`).

The previous prior-art uncertainty is discharged. The path-specific GitHub history queries covered the proto (4 commits), gRPC source (16), and filesystem source (9), including the original unary-listing commit `4cd77d2`. All 28 closed/unmerged search results had their complete changed-file lists inspected; none touches those listing paths. Exact queries, SHAs, and file lists are retained in `review-prior-art.json`, with the result summarized at `review-prior-art.log:3` and `review-prior-art.log:8`.

The independent simulator run passed all 17 network tests, including inter-page additions/deletions, failure after a successful page, and whole-listing expiry while pages continue advancing (`review-ci.log:6034`, `review-ci.log:6038`, `review-ci.log:6039`, `review-ci.log:6048`). The actual `cargo xtask ci` runner sets `MADSIM_TEST_NUM` to its 50-seed constant (`xtask/src/main.rs:1816`). Its final exit is 1 solely for the two advisory-gitlink consequences described above (`review-ci.log:6089`); no full local green is claimed.

Observe the next existing Tier-2 nightly run for deployed gRPC regressions (`cargo xtask integration`, `.github/workflows/integration-nightly.yml:53`), as requested by `AGENTS.md:75`. That Docker run was not performed here and would not by itself establish the real-disk capacity figures. The root-rescan performance work remains deferred to #1364 rather than reopened in this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1327 / list-fragments-beyond-one-message

**Verdict: could not refute the fix against its success criterion.** The red→green is real and I
reproduced both legs. What I did break is around it: the listing now takes many requests and up to
10 minutes, and three consequences of that need a human decision. No finding is a defect the
builder can fix without that decision, so none is tagged `[impl]`.

## Needs a decision

- NEEDS-HUMAN [human] — **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- NEEDS-HUMAN [human] — **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
  - *Healthy case:* the patch's own figure is 206 s for 2 million chunks (`docs/design/architecture/05-building-block-view.md:197`). Nine such servers make each GC pass about 31 minutes, against a 30 s default interval. On the base that listing failed within the 10 s request timeout, so repair kept running.
  - *Faulty case:* the retirement leg lists again for each held `Aborting` session and each ledger step (`crates/custodian/src/retirement/sessions.rs:797`; bounds at `crates/custodian/src/retirement.rs:213`). With one never-ending peer and the maximum 46 + 16 records that need retiring by chunk id, that is 62 × 600 s, about 10 hours in one pass. This needs many damaged records, so it is unlikely.
  - *Unwarranted claim:* `05-building-block-view.md:195` presents the budget as what stops a faulty server holding the loop, and does not say that the hold multiplies. The brief forbids changing the custodian callers, so the choice is to accept and document it, or to open a follow-up (a per-pass budget, or GC off the repair loop).
- NEEDS-HUMAN [human] — **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.

## Notes on the evidence (no action required)

- **Only one of the two reds reproduces the defect.** The gate's "2 red without the fix" includes `a_listing_that_fails_part_way…`, which fails on the base at `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:161` because a one-reply listing never reaches a third piece. The test file says so itself. The 400,000-id leg is the real proof: "decoded message length too large: found 9333282 bytes".
- **The simulated race never runs the filesystem store's walk.** `ListedDServer` (`crates/dst/tests/network.rs:2354`) uses the trait's default body, and the filesystem test (`crates/chunkstore-fs/tests/conformance.rs:263`) adds and deletes only between pieces. The brief allows a double here. I covered the gap once by hand, as listed below.
- **A known, deferred data-loss window gets longer.** The race deferred at `crates/custodian/src/gc.rs:986` (#1314) opens when the mark window is read (`gc.rs:618`) and closes at the delete, with the listings in between. Those listings can now take minutes per server instead of at most 10 s. It applies only with `--gc-expired-pending`. The deferral stands; #1314 should record the new length.
- **C5 mutation results are still pending**, so nothing here relies on them.

## Attempted and could not refute

- **Red→green:** re-ran both legs in a scratch copy. Four pass with the fix; with production reverted, the same two fail as in `gate-logs/C4-verify.log`.
- **Real store, end to end:** `FsChunkStore` with 9,000 chunk directories and 18,000 fragments, listed five times through the real service and client while another task added and deleted fragments. Every held fragment was present, and none was listed twice.
- **Production path:** no non-test store wraps `FsChunkStore` and falls back to the default body, so the D server does use the bounded walk (`crates/chunkstore-fs/src/lib.rs:478`).
- **Cursor handling:** index 65535, empty directories, a cursor whose fragment was deleted, a cursor that stalls or moves back, and overlapping pieces are all handled or rejected.
- **Version skew:** an old client gets the whole listing or an error; an old server's reply is taken as whole, including after a rollback mid-walk.
- **GC mark sweep:** its rule that every listing starts after the pass's clock reading (`gc.rs:1139` onward) still holds for a listing in pieces.
- **Runtime timer:** `tokio::time::timeout` needs a Tokio runtime with time enabled, and the custodian's has it (`crates/server/src/cli/store.rs:227`).
- **Not raised:** the cost of re-reading the root for each piece, which is deferred to #1364.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness defects or actionable reuse, simplification, or efficiency cleanups identified within this diff.

Reviewed cursor boundaries and bounded directory traversal (`crates/chunkstore-fs/src/lib.rs:629`), the default paging implementation (`crates/traits/src/lib.rs:1556`), compatibility and complete-or-error handling (`crates/chunkstore-grpc/src/server.rs:189`, `crates/chunkstore-grpc/src/client.rs:303`), and the whole-listing timeout and production wiring (`crates/chunkstore-grpc/src/client.rs:422`, `crates/server/src/cli/connector.rs:22`).

Validation evidence: the frozen logs record passing CI, the 400,000-id red/green regression, filesystem boundary tests, compatibility tests, and simulated concurrent-listing/failure/timeout tests. No builds or tests were rerun against the read-only target.

Scope disposition: the repeated root scan is explicitly deferred to #1364 (`crates/chunkstore-fs/src/lib.rs:630`). The batched gate's two findings concern the same aggregate-memory issue at `crates/chunkstore-grpc/src/client.rs:346`; whole-listing caller memory is explicitly outside this brief, so it is not raised again here. This advisory does not alter the recorded gate results.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment durability, GC metadata and custodian availability; boundaries: D-server–custodian RPC, operator configuration and build dependencies.

- Threat-model currency — `docs/design/architecture/05-building-block-view.md:193` describes the new complete-or-error listing, and `crates/chunkstore-grpc/src/client.rs:425` enforces its whole-call timeout, but `docs/design/architecture/14-threat-model.md:93` and `docs/design/architecture/14-threat-model.md:142` do not map these defences or their regressions. Update **§14.5 Premature GC**, **§14.4 Denial of service** and **§14.7 Threat → test map** to cover listing validation, bounded duration and the seeded tests at `crates/dst/tests/network.rs:2437`, `crates/dst/tests/network.rs:2503` and `crates/dst/tests/network.rs:2579`. Also describe the remaining aggregate-memory limitation under **§14.2 D-server-compromise blast radius / §14.9**: `crates/chunkstore-grpc/src/client.rs:346` accumulates all pages, so the timeout bounds duration, not total allocation. The brief excludes changing that memory model; this finding requests an accurate threat-model description, not an in-PR memory redesign.

No additional in-scope implementation security findings. The earlier unbounded-duration finding is addressed. Page errors and invalid ordering fail the complete call; legacy clients receive a whole listing or an error. The existing referenced-fragment protection remains asserted at `crates/custodian/tests/gc.rs:349` (§14.5 Premature GC, §14.6).

Verification was read-only. Frozen C4-ci and C4-verify evidence records passing listing regressions, simulation and dependency checks. T4's two aggregate-memory findings describe the same concern outside the brief's implementation scope; they are not duplicated as implementation requests here. The filesystem enumeration cost remains explicitly deferred to #1364 at `crates/chunkstore-fs/src/lib.rs:630`. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The client accumulates every listing page in \`listed\` with only the time budget as a bound, so a faulty or compromised D server can make the custodian allocate on the order of 160 GB within the default 600 s; the gating T4 batch review stays red until this is fixed or a rejection is recorded. | crates/chunkstore-grpc/src/client.rs:346 | T4-batch-review \(gating, 2 duplicate findings\); check-advisory-adversary; check-review T4 Contribution |
| HUMAN | P1 | The time budget applies to each listing rather than each pass, so GC can hold the serial custodian loop, and with it scrub and reconstruction, for far longer than 10 minutes. | crates/custodian/src/gc.rs:829 | check-advisory-adversary \(also deferred from an earlier round\) |
| IMPL | P2 | The threat model does not map the new complete-or-error listing validation, the bounded listing duration or their seeded tests, and does not describe the remaining aggregate-memory limitation. | docs/design/architecture/14-threat-model.md:93 | check-advisory-security-review |
| IMPL | P2 | The building-block view presents the listing budget as what stops a faulty server holding the custodian loop, without saying that the hold multiplies across servers and retirement relists. | docs/design/architecture/05-building-block-view.md:195 | check-advisory-adversary |
| DESIGN | P2 | One transient failure on any page, such as load shedding above 64 in-flight requests, aborts the whole listing, so GC becomes much less reliable on servers that list fine in one message today. | crates/chunkstore-grpc/src/client.rs:315 | check-advisory-adversary \(also deferred from an earlier round\) |
| HUMAN | P2 | The default 10-minute whole-listing budget becomes the first limit a large D server meets \(about 3.4M chunks on warm NVMe, extrapolated\), and the maintenance/shutdown delay it allows has not been validated on deployment disks. | docs/design/architecture/05-building-block-view.md:197 | build-notes \(Please decide\); check-review Validation row |
| IMPL | P3 | The deferred expired-pending GC data-loss race \(#1314\) now spans listings that can take minutes per server instead of at most 10 s. | crates/custodian/src/gc.rs:986 | check-advisory-adversary |

AI-decided (DESIGN P2/P3):

* One transient failure on any page, such as load shedding above 64 in-flight requests, aborts the whole listing, so GC becomes much less reliable on servers that list fine in one message today. → Add a bounded retry of the same page \(for example 3 attempts with short backoff\) for transient/unavailable errors only, inside the whole-listing budget, and fail the whole call on non-transient errors or when retries run out. This keeps complete-or-error intact, because the client holds the cursor and the server is stateless, and it leaves the binding tests' non-transient injected faults unchanged.

Proposed follow-up issues (IMPL P3):

* 1314: record the longer mark-to-delete window caused by paged fragment listings

Notes: The success criterion is met. The 400,000-id leg is genuinely red on the base \('decoded message length too large'\) and green with the fix, with no message limit raised, and CI, diff coverage and the 50-seed DST runs pass. The overall gate is red only because of T4-batch-review, whose single \(duplicated\) memory finding the brief explicitly scopes out. A rebuild without the human's disposition will hit the same gate again, so the memory decision should be made before another round is spent. Three older §6 items are already settled by the current brief and are left out: the 'fleet-wide impact overstated' item \(the defect text now distinguishes the passes\), the 'liveness promise exceeds filesystem work' item \(the 'What this does not promise' section and #1364 cover it\), and the 'missing simulation coverage' item \(the brief now specifies seeded DST legs, which the patch implements\). The deferred C5 causal-adequacy item depends on C5-mutants, which is pending for the settled round; the reviewer independently passed C5. The build notes also mention that a D server restarted over an empty root mid-walk still returns Ok, for which a follow-up was proposed in round 1. The patch applies only on a base that has 1276 folded in.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Record one scope disposition and a follow-up issue for the duplicated caller-memory concern — the brief excludes it, but the frozen batch gate records no rejection; prior-art clearance is now independently complete (`brief.md:89`, `gate-logs/T4-batch-review.log:13`, `AGENTS.md:219`, `review-prior-art.log:3`).
- [ ] Validation — fitness-to-purpose — Choose the release's listing budget and acceptable maintenance/shutdown delay — 400,000-ID correctness is demonstrated, but representative deployment-disk timing and the documented NVMe capacity extrapolation are not established by these gate logs (`docs/design/architecture/05-building-block-view.md:195`, `docs/design/architecture/05-building-block-view.md:197`).
- [ ] **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- [ ] **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
- [ ] **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- [ ] **The fleet-wide impact is overstated.** `brief.md:7-16` says GC “stops for the whole fleet” and “Nothing is reclaimed after that,” repeating the tracker’s impact claim. At the target, `crates/custodian/src/gc.rs:828-836` lists and judges each server before moving to the next; `:1009` deletes eligible expired-lease fragments immediately, and `:924-925` flushes reclaim batches during that walk. The error path explicitly preserves completed work (`:664-669`: “it costs the pass its remaining work”). A small server preceding an oversized server can therefore still reclaim bytes. Revise the defect to distinguish failure to complete a pass from zero fleet-wide reclamation; the unary-message root cause remains supported.
- [ ] **The liveness promise exceeds the permitted filesystem work.** `brief.md:33-34` promises that fragment count never decides whether maintenance can list a server, but `:56-61` permits rereading all root directory names for every piece. The target has one directory per chunk (`crates/chunkstore-fs/src/lib.rs:91-94`), so that allowance still permits O(C) root enumeration per page and O(C × P) over P pages. Requests remain subject to the 10-second client timeout (`crates/server/src/cli/custodian_role.rs:10`) and 30-second server timeout (`crates/server/src/dserver.rs:73,1200`). The in-memory criterion (`brief.md:26-30`) cannot establish filesystem progress under those limits. Narrow the invariant to removal of the fixed wire-message ceiling and acknowledge the remaining enumeration cost, or specify an actual filesystem work bound and its verification if the stronger guarantee is intended.
- [ ] **The validation plan omits required simulation coverage for the new concurrent walk.** `brief.md:67-68` requires only that the generated stubs build under `--cfg madsim`; `:82-85` places mutation-between-pieces tests in filesystem conformance/unit tests. Target `AGENTS.md:203-205` requires seeded DST coverage for a new concurrent path. The cited filesystem conformance suite uses ordinary `#[test]`/`pollster::block_on` (`crates/chunkstore-fs/tests/conformance.rs:7,48-50`), while the network DST suite explicitly requires a separate simulator run (`crates/dst/tests/network.rs:30-38`). Add a seeded scenario that actually crosses listing-page boundaries during mutation and a later-page failure, asserting stable-fragment completeness and whole-call failure; name its execution command in the brief. Stub compilation alone cannot verify those semantics.
- [ ] C5 Causal adequacy — Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`).
- [ ] **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
- [ ] **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Record one scope disposition and a follow-up issue for the duplicated caller-memory concern — the brief excludes it, but the frozen batch gate records no rejection; prior-art clearance is now independently complete (`brief.md:89`, `gate-logs/T4-batch-review.log:13`, `AGENTS.md:219`, `review-prior-art.log:3`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
