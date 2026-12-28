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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.1% — 148 of 159 instrumentable changed lines executed (floor 80%); 159 of 728 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.94s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1327’s fix for fragment listings beyond one gRPC message passes functional review; contribution tracking and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is falsifiable: 400,000 distinct IDs, complete-or-error results, and compatibility with empty legacy requests; production disk capacity is explicitly separate (`brief.md:24`, `brief.md:44`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production patch reproduces the actual ceiling: 9,333,282 decoded bytes exceed 4,194,304, failing the 400,000-ID assertion (`review-red.log:22`; `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:139`). |
| C3 Change | PASS | The change preserves the public listing contract and additive wire compatibility; the configurable operation budget is authorized by the carry-forward (`crates/traits/src/lib.rs:1530`, `crates/proto/proto/wyrd/v0/chunk.proto:92`, `brief.md:130`). |
| C4 Verification (red→green) | PASS | Restoring the patch passes all four binding tests; the 50-seed network suite also passes independently. Full CI has frozen passing evidence, with the local snapshot caveat detailed below (`review-regreen.log:18`, `review-ci.log:6048`, `gate-logs/C4-ci.log:6647`). |
| C5 Causal adequacy | PASS | The reproduced message ceiling is removed at the wire boundary, while failed later pages cannot become successful partial listings; no load-time capability workaround is introduced (`crates/chunkstore-grpc/src/server.rs:26`, `crates/chunkstore-grpc/src/client.rs:315`, `crates/chunkstore-grpc/src/client.rs:428`). |
| T1 Structure | PASS | Pagination stays behind the existing store seam, with a working default for existing implementors and concrete transport configuration confined to the composition root (`crates/traits/src/lib.rs:1556`, `crates/server/src/cli/connector.rs:16`). |
| T2 Shape | PASS | Stateless ordered cursors cover empty pages and the ends of the ID space without adding server sessions or changing maintenance callers; filesystem and default-method conformance agree (`crates/chunkstore-fs/src/lib.rs:649`, `crates/chunkstore-fs/tests/conformance.rs:237`). |
| T3 Runtime | PASS | Per-message directory work and whole-listing time are bounded, including continuously advancing peers; the accepted root-directory rescan cost remains tracked in #1364 (`crates/chunkstore-fs/src/lib.rs:625`, `crates/chunkstore-grpc/src/client.rs:431`, `crates/dst/tests/network.rs:2606`). |
| T4 Contribution | NEEDS-HUMAN | Identify and link the follow-up issue owed for excluded listing-memory usage — iteration 2 requires that disposition, but the current documentation cites only #1327 and the repository search found no matching tracker (`brief.md:135`, `docs/design/architecture/14-threat-model.md:217`, `review-scope.log:1`). |
| T5 Judgment | PASS | Regression evidence checks retained IDs, actual inter-page mutations, later-page failures, and expiration despite continued progress; no new fixable implementation gap was found (`crates/dst/tests/network.rs:2473`, `crates/dst/tests/network.rs:2486`, `crates/dst/tests/network.rs:2579`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the 600-second per-server budget for the intended fleet and maintenance/shutdown expectations — functional correctness does not establish a production operating envelope (`docs/design/architecture/05-building-block-view.md:195`, `docs/design/architecture/05-building-block-view.md:197`, `docs/design/architecture/05-building-block-view.md:199`). |

No new implementation defect was found. The remaining contribution decision concerns ownership of explicitly excluded work, and the validation decision concerns operational suitability. Neither asks this patch to introduce a fragment-count cap or redesign the custodian passes.

All source citations above refer to the supplied `$PDCA_TARGET` (`target/`), whose patch applied cleanly. The independent red leg used `git stash` on tracked changes while retaining the new regression file; `git stash pop` restored those changes byte-for-byte. `git apply --reverse --check ../patch.diff` succeeded after restoration. No implementation edits were made.

The functional evidence is independently reproduced:

- `cargo test -p wyrd-chunkstore-grpc --test list_fragments_beyond_one_message --offline`: unfixed tree **2 passed / 2 failed**, restored patch **4 passed**. The second red is the expected inability of the unary implementation to reach the injected third-page failure; the first red establishes the original defect (`review-red.log:23`, `review-red.log:29`, `review-regreen.log:18`).
- The local `cargo xtask ci` run passes filesystem pagination conformance, malformed/progressing/silent-peer client cases, and CLI budget wiring (`review-ci.log:544`, `review-ci.log:584`, `review-ci.log:3735`). Its madsim leg runs the configured 50 seeds (`xtask/src/main.rs:1780`, `xtask/src/main.rs:1816`) and passes all 17 network properties, including all three new listing properties (`review-ci.log:6034`, `review-ci.log:6038`, `review-ci.log:6048`).
- Both feature checks pass independently: `cargo clippy -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy -p wyrd-server --features tikv,etcd --tests`, with `WYRD_TIKV_TOOLCHAIN=1` (`review-tikv.log:105`, `review-tikv.log:204`).

The full local CI run is **not green**: it exits 1 because the disposable snapshot has no `.github/advisory-db` gitlink in either HEAD or the index. This fails the index assertion and prevents the pinned dependency audit (`review-ci.log:5340`, `review-ci.log:6089`; assertion at `xtask/tests/advisory_db.rs:65`). Neither the gitlink nor `.gitmodules` is changed by this patch. This is a target-snapshot caveat, not a C4 patch defect. The frozen run explicitly passes the same index test, all three dependency-wall invocations, and full CI (`gate-logs/C4-ci.log:5431`, `gate-logs/C4-ci.log:5895`, `gate-logs/C4-ci.log:5914`, `gate-logs/C4-ci.log:5917`, `gate-logs/C4-ci.log:6647`). Local formatting, clippy, build, spelling, documentation lint/render, dependency-usage, conformance, statics and deployment guards also ran successfully.

The remaining gate evidence is adjudicated as follows:

- **C4-diff-cov — PASS from frozen evidence:** 148/159 instrumentable changed lines, **93.1%**; 569 changed lines were unscored. This is not a claim that every changed line ran (`gate-logs/C4-diff-cov.log:1602`, `gate-logs/C4-diff-cov.log:1626`). The instance-scoped wrapper is not supplied for a local rerun.
- **T4-batch-review — PASS from frozen evidence:** all three passes report no findings and the union reports zero blocking findings (`gate-logs/T4-batch-review.log:10`). This does not supply the missing follow-up tracker required by the brief.
- **T4-contribution — N/A at Check:** the PR description is absent by design; substantive contribution-artifact validation is owed at publish (`gate-logs/T4-contribution.log:10`). This deferred gate is not the reason for the T4 human row.
- **C5-mutants — N/A this round:** scheduled for the settled round, with no mutation result available; no claim about surviving mutants is made (`check-gates.json:69`).

Prior-art clearance is independently complete for the affected listing paths. Connected GitHub queries covered merged history for `chunk.proto`, `chunkstore-grpc/src`, `chunkstore-fs/src/lib.rs`, the new binding-test path and the connector/role paths, plus all 28 returned closed/unmerged PR file lists. No earlier pagination fix was found; `4cd77d2` introduced the unary listing (`review-prior-art.log:3`, `review-prior-art.log:73`). The memory-tracking investigation also inspected #262, #1337 and #1364: those cover metadata-directory buffering, inode scans and disk-listing latency respectively, rather than accumulated fragment-listing memory (`review-scope.log:8`). Supply an existing matching tracker or assign one; no issue was created by this advisory review. The documented disk-rescan deferral to #1364 remains settled.

The warm-NVMe scale figures in the architecture document were not independently reproduced and are not used to establish C4. Production-scale observation belongs to the existing #1364 follow-up and networked nightly coverage; it informs the fitness decision without changing the functional acceptance result.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1327, list-fragments-beyond-one-message

**Verdict:** the message-size fix holds, and I could not produce a silently short listing over a store that stays in place. One finding blocks my agreement: a D server that sheds load now breaks listings that worked before this patch, and all but stops the large ones the patch is for.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-grpc/src/client.rs:315-319`: one shed request throws away the whole listing. The D server admits 64 requests at once and rejects the rest immediately with `RESOURCE_EXHAUSTED` (`crates/server/src/dserver.rs:61`, `:1180-1182`), and its own comment calls that status retryable. A listing used to need one admission. It now needs one per piece, and `map_err(transport_error)?` ends the call on the first rejection. GC then ends its pass there (`crates/custodian/src/gc.rs:829`) and starts again from nothing at the next interval.
  - **Measured** with the real `DServer`, `FsChunkStore` and `GrpcChunkStore`, default admission control. The load was synthetic: two clients each sent 40 reads of 5 ms every 100 ms, and about 20% of those reads were shed.

    | Fragment ids | Pieces | Unfixed base | This patch | Patch plus a scratch retry |
    |---|---|---|---|---|
    | 4,000 | 1 | 48/50 listed | 45/50 | not run |
    | 100,000 | 25 | 49/50 | **13/50** | 50/50 |
    | 400,000 | 98 | cannot list (message too large) | **1/50** | 10/10 |

  - **Why it matters:** 100,000 ids fits one message, so that row is a regression. At the 1 million chunks the docs quote (245 pieces) the odds are worse still. That breaks the brief's C-1 invariant by another route: GC over a busy, large D server does not finish.
  - **A fix that worked in scratch:** ask for the same piece again, up to 5 times with a short backoff, only when `class_of(status.code()).is_transient()`. Repeating a piece is safe, because the server keeps nothing between pieces, and the listing budget still bounds the call. The `wyrd-chunkstore-grpc` tests passed with it. The simulation's failing store returns a plain error, which the server maps to a terminal status, so the "later piece fails" leg should still hold; I did not run the simulation with the retry.
  - **Missing test:** no listing test covers a shed or otherwise transient piece.

- NEEDS-HUMAN [human] — `docs/design/architecture/14-threat-model.md:217-222`: the memory held for one listing is deferred without a tracking issue. The text says only that "#1327 left it out of its scope". The iteration 2 carry-forward asked for a follow-up issue, and the rubric settles a deferral by "tracked in #N". Someone needs to open or name that issue. I am not disputing the deferral, which the brief makes.

- `crates/chunkstore-fs/src/lib.rs:634-646` (no action requested): the guard against a root lost part way through a walk catches a missing root but not an emptied one, such as a detached volume that leaves its mount point. In my test, 10 chunks were listed 4 at a time and the root was swapped for an empty directory after the first piece. The next piece returned `Ok` with no ids and no cursor, so the walk ended as a complete listing of 4. The wider hazard is older than this patch: a listing started over an empty mount point already returns `Ok([])`. The comment there claims more than the code covers.

## Attempted and not refuted

- **Red to green:** reproduced in scratch copies. On the base, 2 of 4 tests fail, and the 400,000-id leg fails with "decoded message length too large: found 9333282 bytes". With the patch all 4 pass. The second red is not evidence of the defect, as the test file itself says. The test drives the real client and service, but over the trait's default page body, not the filesystem store's.
- **No raised limit:** the diff changes no gRPC message-size setting.
- **GC's mark sweep:** its rule that every listing is taken after `now_millis` (`crates/custodian/src/gc.rs:1139-1148`) still holds when the listing comes in pieces, including one that takes minutes.
- **Cursor arithmetic:** I read `list_page` at both ends of the id space, with a full last piece, runs of empty directories and one chunk spanning pieces, and found no skip or repeat.
- **Version skew:** old client, old server, and a server rolled back in the middle of a walk all give the whole listing or an error.
- **Store wrappers:** no production wrapper around `FsChunkStore` falls back to the costly default body.
- **Cost claim:** 100,000 chunks took 0.83 s and 200,000 took 2.78 s on this machine, which fits the roughly quadratic growth in the docs. I did not repeat the 1 and 2 million runs or test a slow disk (#1364).

`C5-mutants` is still pending in `check-gates.json`. I ran no mutation sweep and did not re-run the simulation suite; its three new legs show as passed in `gate-logs/C4-ci.log:6592-6597`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness defects found. Cursor ordering, empty-page progress, mixed-version fallback, complete-or-error handling, filesystem boundaries, and whole-listing timeout wiring are consistent (`crates/chunkstore-grpc/src/client.rs:306`, `crates/chunkstore-grpc/src/client.rs:428`, `crates/chunkstore-grpc/src/server.rs:185`, `crates/chunkstore-fs/src/lib.rs:629`, `crates/server/src/cli/connector.rs:22`).
- No actionable reuse, simplification, or efficiency findings. The filesystem paths share enumeration helpers, and the default trait implementation selects only the required prefix before sorting. Repeated root enumeration is explicitly deferred to #1364 (`crates/chunkstore-fs/src/lib.rs:469`, `crates/chunkstore-fs/src/lib.rs:630`, `crates/traits/src/lib.rs:1562`).

Validation: inspected the supplied diff, target source, and frozen gate evidence. CI records passing boundary, compatibility, timeout, and simulated concurrent-listing tests; the binding regression is green with the fix and fails on the base with the documented message-size error. No builds or tests were rerun, and the target was not modified. This report is advisory only.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments and GC orphan metadata (§14.1); boundaries: D-server filesystem and gRPC input, least-trusted D servers → custodian (L4), and operator timeout configuration (§14.2).

- No actionable security findings. Pagination validates wire IDs and ordering, rejects non-advancing cursors, and returns no partial listing after an error or whole-call timeout (`crates/chunkstore-grpc/src/client.rs:320`, `crates/chunkstore-grpc/src/client.rs:428`). Legacy requests still receive a whole listing or an error (`crates/chunkstore-grpc/src/server.rs:189`); filesystem pagination propagates read failures and refuses a root lost mid-walk (`crates/chunkstore-fs/src/lib.rs:629`). These preserve §14.5 “A D server's fragment listing cut short, repeated or never ended” and the listing input to §14.5 Premature GC.
- The §14.6–§14.7 abuse cases remain substantive: malformed ordering, endless progress, and a silent peer must fail (`crates/chunkstore-grpc/src/client.rs:625`, `crates/chunkstore-grpc/src/client.rs:659`, `crates/chunkstore-grpc/src/client.rs:680`); the seeded case asserts failure at the whole-listing deadline (`crates/dst/tests/network.rs:2597`). Frozen `gate-logs/C4-ci.log` records these passing; `gate-logs/C4-verify.log` records the four binding tests passing and the large-listing reproduction failing before the fix. No tests or builds were run for this review.

Listing memory and aggregate maintenance delay are explicitly documented gaps (§14.9, `docs/design/architecture/14-threat-model.md:217`); repeated root scans are deferred to #1364 (`crates/chunkstore-fs/src/lib.rs:630`). They are not re-raised. The dependency changes reuse locked runtimes and introduce no new package versions or CI actions (§14.5 Supply-chain compromise; `crates/chunkstore-grpc/Cargo.toml:24`).
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P2 | One shed \(RESOURCE\_EXHAUSTED\) or otherwise transient page fails the whole paginated listing, so busy D servers that could be listed in one message before now usually fail. | crates/chunkstore-grpc/src/client.rs:315-319 | check-advisory-adversary \(also two deferred §6 HUMAN rows on the same mechanism\) |
| HUMAN | P2 | The deferral of per-listing client memory \(unbounded except by the 600 s budget\) has no tracking issue, and nobody has chosen between rejecting it as out of scope and adding an id cap. | docs/design/architecture/14-threat-model.md:217-222 | check-review T4 Contribution \(also check-advisory-adversary and deferred §6 memory finding\) |
| IMPL | P3 | The listing budget applies per server rather than per pass, so GC can hold the serial custodian loop, and with it scrub and reconstruction, far beyond 10 minutes. | crates/custodian/src/gc.rs:829 | deferred §6 HUMAN rows \(repair hold-up / per-listing budget\) |
| IMPL | P3 | The guard against a root lost mid-walk catches a missing root but not an emptied one \(e.g. a detached volume leaving its mount point\), so the walk ends early with Ok, and the code comment claims more than it covers. | crates/chunkstore-fs/src/lib.rs:634-646 | check-advisory-adversary |

AI-decided (DESIGN P2/P3):

* One shed \(RESOURCE\_EXHAUSTED\) or otherwise transient page fails the whole paginated listing, so busy D servers that could be listed in one message before now usually fail. → Retry the same page, up to 5 attempts with short backoff, only when class\_of\(status.code\(\)\).is\_transient\(\), inside the existing whole-listing budget; terminal errors still fail the whole call, and add a test with a shed or transient page. Pages are stateless and the cursor is client-held, so retrying cannot repeat or skip ids and keeps complete-or-error intact.

Proposed follow-up issues (IMPL P3):

* custodian: bound total GC listing time per pass so scrub/reconstruction are not starved
* chunkstore-fs: detect a root emptied/remounted mid-listing and correct the guard comment

Notes: The success criterion is met. The 400,000-id test is red on the base and green with the fix \(independently reproduced\), the complete-or-error and old-client legs pass, and all gating gates pass. Three §6 rows criticise the brief: the overstated fleet-wide impact, the liveness promise versus filesystem work, and missing DST coverage. The current brief already addresses all three \(work done before the failing server stands, a 'What this does not promise' section citing #1364, and a Simulation section\), so they look stale and can be ticked. The deferred C5 causal-adequacy row waits on C5-mutants, which is pending for the settled round, and the reviewer now passes C5. The Validation row asks the human to approve the 600 s per-server budget for the intended fleet; this ties in with the per-pass hold-time follow-up. The patch is based on 41503b9 \(main plus 1191 and 1276\) and does not apply to plain origin/main until 1276 lands. The reviewer's local CI failure comes from the snapshot's missing advisory-db gitlink, not from the patch. The builder skipped the transient-retry fix last round because deferred-findings held it for the human; to get it built this round, the AI decision has to be written into the brief.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Identify and link the follow-up issue owed for excluded listing-memory usage — iteration 2 requires that disposition, but the current documentation cites only #1327 and the repository search found no matching tracker (`brief.md:135`, `docs/design/architecture/14-threat-model.md:217`, `review-scope.log:1`).
- [ ] Validation — fitness-to-purpose — Approve the 600-second per-server budget for the intended fleet and maintenance/shutdown expectations — functional correctness does not establish a production operating envelope (`docs/design/architecture/05-building-block-view.md:195`, `docs/design/architecture/05-building-block-view.md:197`, `docs/design/architecture/05-building-block-view.md:199`).
- [ ] `crates/chunkstore-grpc/src/client.rs:315-319`: one shed request throws away the whole listing. The D server admits 64 requests at once and rejects the rest immediately with `RESOURCE_EXHAUSTED` (`crates/server/src/dserver.rs:61`, `:1180-1182`), and its own comment calls that status retryable. A listing used to need one admission. It now needs one per piece, and `map_err(transport_error)?` ends the call on the first rejection. GC then ends its pass there (`crates/custodian/src/gc.rs:829`) and starts again from nothing at the next interval.
- [ ] `docs/design/architecture/14-threat-model.md:217-222`: the memory held for one listing is deferred without a tracking issue. The text says only that "#1327 left it out of its scope". The iteration 2 carry-forward asked for a follow-up issue, and the rubric settles a deferral by "tracked in #N". Someone needs to open or name that issue. I am not disputing the deferral, which the brief makes.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The fleet-wide impact is overstated.** `brief.md:7-16` says GC “stops for the whole fleet” and “Nothing is reclaimed after that,” repeating the tracker’s impact claim. At the target, `crates/custodian/src/gc.rs:828-836` lists and judges each server before moving to the next; `:1009` deletes eligible expired-lease fragments immediately, and `:924-925` flushes reclaim batches during that walk. The error path explicitly preserves completed work (`:664-669`: “it costs the pass its remaining work”). A small server preceding an oversized server can therefore still reclaim bytes. Revise the defect to distinguish failure to complete a pass from zero fleet-wide reclamation; the unary-message root cause remains supported.
- [ ] **The liveness promise exceeds the permitted filesystem work.** `brief.md:33-34` promises that fragment count never decides whether maintenance can list a server, but `:56-61` permits rereading all root directory names for every piece. The target has one directory per chunk (`crates/chunkstore-fs/src/lib.rs:91-94`), so that allowance still permits O(C) root enumeration per page and O(C × P) over P pages. Requests remain subject to the 10-second client timeout (`crates/server/src/cli/custodian_role.rs:10`) and 30-second server timeout (`crates/server/src/dserver.rs:73,1200`). The in-memory criterion (`brief.md:26-30`) cannot establish filesystem progress under those limits. Narrow the invariant to removal of the fixed wire-message ceiling and acknowledge the remaining enumeration cost, or specify an actual filesystem work bound and its verification if the stronger guarantee is intended.
- [ ] **The validation plan omits required simulation coverage for the new concurrent walk.** `brief.md:67-68` requires only that the generated stubs build under `--cfg madsim`; `:82-85` places mutation-between-pieces tests in filesystem conformance/unit tests. Target `AGENTS.md:203-205` requires seeded DST coverage for a new concurrent path. The cited filesystem conformance suite uses ordinary `#[test]`/`pollster::block_on` (`crates/chunkstore-fs/tests/conformance.rs:7,48-50`), while the network DST suite explicitly requires a separate simulator run (`crates/dst/tests/network.rs:30-38`). Add a seeded scenario that actually crosses listing-page boundaries during mutation and a later-page failure, asserting stable-fragment completeness and whole-call failure; name its execution command in the brief. Stub compilation alone cannot verify those semantics.
- [ ] C5 Causal adequacy — Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`).
- [ ] **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
- [ ] **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
- [ ] **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- [ ] **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
- [ ] **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Identify and link the follow-up issue owed for excluded listing-memory usage — iteration 2 requires that disposition, but the current documentation cites only #1327 and the repository search found no matching tracker (`brief.md:135`, `docs/design/architecture/14-threat-model.md:217`, `review-scope.log:1`).; `crates/chunkstore-grpc/src/client.rs:315-319`: one shed request throws away the whole listing. The D server admits 64 requests at once and rejects the rest immediately with `RESOURCE_EXHAUSTED` (`crates/server/src/dserver.rs:61`, `:1180-1182`), and its own comment calls that status retryable. A listing used to need one admission. It now needs one per piece, and `map_err(transport_error)?` ends the call on the first rejection. GC then ends its pass there (`crates/custodian/src/gc.rs:829`) and starts again from nothing at the next interval.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
