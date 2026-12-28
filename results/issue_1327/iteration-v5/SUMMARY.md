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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 81.8% — 153 of 187 instrumentable changed lines executed (floor 80%); 187 of 785 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.86s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Make D-server fragment listing exceed one gRPC message without partial success: the core red→green is confirmed, but root replacement can still produce a truncated successful listing.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The 400,000-id criterion, compatibility rules and complete-or-error invariant are concrete and independently testable without external services (`brief.md:24`, `brief.md:38`, `brief.md:94`). |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and the binding test retained, the base rejects 9,511,110 bytes against the 4,194,304-byte decoder limit; this is a behavioral failure, not a compilation failure (`review-red-green.log:32`). |
| C3 Change | PASS | Additive wire fields and a default trait method preserve existing callers and implementations; the change stays within the planned surfaces and updates living architecture (`crates/proto/proto/wyrd/v0/chunk.proto:87`, `crates/traits/src/lib.rs:1549`, `docs/design/architecture/05-building-block-view.md:193`). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all three binding tests pass; independent filesystem/gRPC suites, scanners and the complete 50-seed DST command also pass, without establishing the missing root-continuity case (`review-red-green.log:88`, `review-validation.log:979`, `review-scanners.log:155`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix continuity across storage-root replacement — recreating the cursor's chunk makes an incomplete listing succeed and can let GC discard eligible marks for omitted fragments (`crates/chunkstore-fs/src/lib.rs:647`, `crates/custodian/src/gc.rs:1208`, `review-root-continuity.log:39`). |
| T1 Structure | PASS | Pagination remains behind the store trait; production transport dependencies stay independent of the filesystem implementation, and timer aliases preserve the simulator seam (`crates/traits/src/lib.rs:1526`, `crates/chunkstore-grpc/Cargo.toml:11`, `crates/chunkstore-grpc/Cargo.toml:36`). |
| T2 Shape | PASS | A shared filesystem walk serves both listing forms; parsing, transport validation and pagination responsibilities have clear boundaries, with no custodian-callsite changes (`crates/chunkstore-fs/src/lib.rs:459`, `crates/chunkstore-fs/src/lib.rs:612`, `crates/chunkstore-grpc/src/client.rs:229`). |
| T3 Runtime | PASS | Page size, retry count and whole-listing time have explicit bounds; concurrent writes/deletes and later-page errors pass 50 seeds, within the accepted root-rescan limitation tracked in #1364 (`crates/chunkstore-grpc/src/conv.rs:17`, `crates/chunkstore-grpc/src/client.rs:449`, `crates/chunkstore-fs/src/lib.rs:631`, `review-network.log:8`). |
| T4 Contribution | NEEDS-HUMAN | Identify and link the follow-up issue owed for excluded whole-listing memory usage — the carry-forward requires it, while current docs and independent searches provide no dedicated tracker; path-based prior-art clearance is complete (`brief.md:146`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:38`). |
| T5 Judgment | PASS | Version skew, partial failures, cursor progress and total waiting are explicitly tested; the reproduced continuity defect is consolidated under C5, and the accepted #1364 deferral is not reopened (`crates/chunkstore-grpc/src/client.rs:662`, `crates/chunkstore-grpc/src/client.rs:677`, `crates/chunkstore-grpc/src/client.rs:783`, `AGENTS.md:215`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated 400,000-id behavior and default five-minute per-server budget meet deployment needs after C5 is fixed — functional tests establish correctness cases, not the intended fleet's operating capacity (`brief.md:24`, `docs/design/architecture/05-building-block-view.md:200`, `review-network.log:8`). |

**One implementation finding remains: a replacement root can be mistaken for the original store.** At `crates/chunkstore-fs/src/lib.rs:647`, matching the cursor's chunk name is sufficient to set `resumed`; it establishes no continuity of the root or chunk directory. An ordinary write can recreate that name after the root is replaced. The resumed walk then returns `Ok(FragmentPage { ids: [], next: None })`, which the client treats as completion (`crates/chunkstore-grpc/src/client.rs:379`). GC subsequently treats unreported positions as absent and may sweep their eligible marks (`crates/custodian/src/gc.rs:829`, `crates/custodian/src/gc.rs:1243`).

The independent check linked against the actual patched filesystem crate, preserved the original root by renaming it, wrote into a replacement root through `put_fragment`, and resumed from the first cursor. Both cursor forms succeeded incorrectly: a cursor inside a chunk returned only 1 of 4 original IDs, and a cursor past that chunk returned only 2 of 4. Restoring the original root confirmed that all four fragments remained there (`review-root-continuity.log:37`). This demonstrates root replacement; it does not claim a live mount/unmount test. The scratch check is retained at `pdca-reviewer-1327-tmp/root_continuity.rs`.

The existing regression's replacement write always uses chunk 3 after a cursor naming chunk 1, so it cannot detect this case (`crates/chunkstore-fs/tests/conformance.rs:279`, `crates/chunkstore-fs/tests/conformance.rs:291`). Establish continuity across pages or fail when it cannot be established, add coverage for recreation of the cursor's chunk, and make the architectural guarantee match that behavior (`docs/design/architecture/05-building-block-view.md:197`). The frozen batch gate's three findings describe this same defect; they are one concern here (`gate-logs/T4-batch-review.log:13`). Pagination itself removes the unary-message cause; this finding concerns the additional complete-or-error guarantee.

**Verification supports the core fix, with the following evidence boundaries.** All source citations above were checked against the supplied disposable `$PDCA_TARGET`. The stash/pop restored the patch, and `git apply --reverse --check ../patch.diff` succeeded after testing. No implementation was edited.

- Independently passed: the binding red→green; all filesystem/gRPC tests; formatting, docs lint, typos, dependency-use scanning and affected-crate clippy; repository hygiene guards, shared-state scanner and format conformance; and `cargo xtask dst`, including its simulator clippy and 50-seed campaign (`review-red-green.log:70`, `review-validation.log:231`, `review-validation.log:249`, `review-validation.log:979`, `review-scanners.log:155`). The two new network properties also passed directly with `MADSIM_TEST_NUM=50` (`review-network.log:1`).
- Frozen full-workspace CI: **PASS in the supplied log**, including docs rendering, dependency checks and simulation (`gate-logs/C4-ci.log:6649`). The instance-scoped wrapper was not re-run; the independent checks above are the re-run evidence.
- Frozen diff coverage: **PASS, 153/187 instrumentable changed lines, 81.8%**; 598 other changed lines were unscored. This is coverage evidence, not proof of the omitted continuity case (`gate-logs/C4-diff-cov.log:473`).
- Frozen TiKV feature builds: **PASS for both clippy commands**; this establishes compilation, not a live TiKV exercise (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). This fix declares no external-service dependency (`brief.md:94`).
- Contribution-artifact gate: **N/A at Check** — the PR description is deliberately not drafted yet; its substantive audit is required at publish (`gate-logs/T4-contribution.log:10`).
- Mutation row: **pending, not verified** — scheduled for the settled round, with no execution log supplied. No mutation-resistance claim is made; this is non-gating under the standing rubric (`check-gates.json:69`, `AGENTS.md:72`).

**Prior art is cleared; the scope disposition still needs its reference.** GitHub history was queried by `chunk.proto`, `chunkstore-grpc/src` and `chunkstore-fs/src/lib.rs`, recovering 4, 16 and 9 commits respectively, including unary-listing introduction `4cd77d2a`. All 28 returned closed-unmerged PRs were also inspected by changed filename, alongside closed-PR path searches; none supplied an earlier pagination implementation (`review-prior-art.log:1`, `review-prior-art.log:4`, `review-prior-art.log:34`). Searches for fragment/listing memory issues found no dedicated follow-up: #262 concerns directory/metadata buffering and #1337 concerns inode-namespace scans (`review-prior-art.log:32`). This calls for the recorded issue reference, not expansion of this patch into caller-memory work excluded by `brief.md:89`.

Nightly integration observation of paginated listings and a Tier-1 storage-root discontinuity scenario are warranted after the continuity fix; neither was exercised as a live deployment here (`AGENTS.md:75`, `AGENTS.md:78`). The disk-capacity work already tracked in #1364 remains settled and outside this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1327, iteration 5

**Result: refuted on the "complete or an error" half of C-1.** The headline fix (400,000 ids listed) holds up.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:647`: **a listing whose store root is replaced between two pieces can still end as a short `Ok`.** The continuity check only asks whether a directory with the cursor chunk's *name* exists. It does not ask whether this is still the same root. I ran three cases against the patched tree, and all three return `Ok` where the brief requires an error:
  - *Root removed, then a write to the cursor's chunk.* Held (1,0) (1,1) (2,0) (3,0); after the first piece the root is recreated and (1,0) is written. The second piece is `Ok { ids: [], next: None }`, so three fragments are missing.
  - *Root replaced by an older copy of the same tree, with no write at all.* The live tree held chunks 1-4 and the older copy holds 1-2. The second piece is again `Ok { ids: [], next: None }`, so chunks 3 and 4 are missing.
  - *End to end* through the real `GrpcChunkStore`, `ChunkStoreService` and `FsChunkStore`, with a test wrapper that caps pieces at 4 ids and moves the root away before the second piece. 20 fragments held, and `list_fragments()` returns `Ok` with 4. One `put_fragment` of another index of the cursor's chunk is enough, because `create_dir_all` at `crates/chunkstore-fs/src/lib.rs:330` recreates the missing root as well.

  The caller is `crates/custodian/src/gc.rs:829`, and the sweep at `gc.rs:840` then deletes marks of positions the listing left out. If the original disk comes back, those fragments have no mark and GC keeps them for good. This is the same defect as the three blocking rows in `gate-logs/T4-batch-review.log`. Those rows are correct and should not be triaged away, and the older-copy case shows that no racing write is needed.
  Possible direction (not tested): have the store keep a handle to the root it opened, and fail a listing when the path no longer names that directory. Comparing inode numbers without holding the handle is not enough, since a recreated directory can reuse one.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/tests/conformance.rs:291`: **the regression test for this case avoids the input that breaks it.** Its "written to again" leg writes `fid(3, 0)`, while the cursor is on chunk 1 for both limits it tries. Writing `fid(1, 0)` there turns the test red on this patch. Add that leg and one where the root is swapped for an older copy that also holds the cursor's chunk.

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:197`: **the architecture doc promises what the code does not do.** It says a store whose root is "removed, unmounted or replaced between two pieces" fails the listing. The cases above are counterexamples. The comments at `crates/chunkstore-fs/src/lib.rs:608` and `crates/traits/src/lib.rs:1543` make the same promise. Fixing the first finding makes them true; otherwise they must state the gap.

- NEEDS-HUMAN [human] — `docs/design/architecture/14-threat-model.md:178`: **the follow-up issue for listing memory is still not linked.** Iterations 2, 3 and 4 were each sent back partly for this. The text now says the bound "is not done yet" and names no tracker, and I found none cited elsewhere in the tree. The patch removes a cap of about 175,000 ids and leaves none, so someone has to open or name the issue, or accept the risk explicitly. The builder cannot settle this by iterating.

## Attempted and not refuted

- **Red→green.** Re-run in separate checkouts and build directories. On the base, 2 of 3 tests fail, the main one with "decoded message length too large: found 9511110 bytes, the limit is: 4194304 bytes". With the patch, 3 of 3 pass. The test uses the real client and service with default message limits. Its store is an in-memory double that uses the trait's default paging, so it does not exercise `FsChunkStore`'s own paging.
- **The filesystem store at real scale.** 200,000 real chunk directories through the real client with its 10 s timeout: every id once, 4 pieces, 1.9 s in all, slowest piece 0.54 s. This was a local NVMe disk, so it says nothing about the slow-disk limit left to #1364.
- **The new "directory is gone" error firing in normal operation.** A refused or failed write leaves its chunk directory in place, and so does deleting a chunk's last fragment. Only reopening the store removes empty ones. No false failure found.
- **Cursor and bounds logic** (`crates/chunkstore-grpc/src/client.rs:229`, `crates/chunkstore-fs/src/lib.rs:612`). Read through for a cursor inside a chunk, a chunk that exactly fills a piece, the last id of the id space, repeated or backward cursors, and a downgrade to an old D server mid-listing. Each gives a correct piece or an error.
- **A longer listing making GC's mark sweep unsafe.** Every listing is still taken after the pass's clock reading, which is what `crates/custodian/src/gc.rs:1198` relies on.
- **Production falling back to the slow default paging.** The D server hosts `FsChunkStore` directly, so its own paging is used.

Not covered: I ran no mutation sweep (`C5-mutants` is still pending) and did not re-run the seeded simulation. `gate-logs/C4-ci.log` shows both new simulation tests passing.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:647`: **A recreated cursor directory can make a replacement root pass as the original store.** `resumed` checks only the chunk name. After an unmount or root replacement, a retried write recreating `after.chunk` satisfies that check; the remaining walk can return `next: None` from the replacement tree. The client then returns an incomplete listing successfully, allowing GC to sweep marks for omitted fragments still on the original volume (`crates/custodian/src/gc.rs:840`). Validate stable root/store identity across continuation requests and fail when it changes. Extend the root-loss regression to cover recreation of the cursor's chunk: its current write recreates chunk 3 while the cursor names chunk 1 (`crates/chunkstore-fs/tests/conformance.rs:291`). The frozen batch gate reports this same defect three times; this is one finding.

No additional correctness or actionable reuse, simplification, or efficiency findings. The repeated root-name scan is explicitly deferred to #1364.

Reviewed the target source and frozen gate evidence; no gates were rerun. CI and the binding red/green regression passed; the batch-review gate failed on the defect above.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and metadata/orphan ledger; boundaries: filesystem → D-server listing → custodian (L4), and dependency supply chain.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:647`: the new continuation check establishes continuity from the cursor's chunk **name**, not the identity of the store being listed. If a replacement root contains that name, `resumed` becomes true and the walk can report completion while omitting fragments on the original storage. The client accepts that completion at `crates/chunkstore-grpc/src/client.rs:379`; GC then treats omitted positions as absent and can delete otherwise eligible orphan marks (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`). This weakens the orphan-ledger discipline in **§14.5 Premature GC** across the **§14.2 D-server/custodian boundary**, losing reclamation evidence. Establish reliable store continuity across pages and fail closed when it changes. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:272` to cover replacement storage containing the cursor's chunk name: the expected result is an error without a partial listing, with orphan marks preserved. Its current replacement-write case uses a different chunk (`crates/chunkstore-fs/tests/conformance.rs:291`), leaving this **§14.6–§14.7** regression gap. The frozen T4 batch review reports the same defect; it is consolidated here once.

No additional security findings. Page validation, bounded retries, the whole-listing timeout, and legacy-client handling retain fail-closed behavior on their checked error paths. Whole-listing memory growth is explicitly accepted in §14.8; repeated root scans are deferred to #1364. Dependency additions reuse existing locked packages, with no build-script or CI-action changes.

Reading review only: no builds or tests run. Frozen C4 evidence reports passing CI, dependency checks, listing abuse-case tests, seeded network coverage, and red/green verification; those results do not cover the continuity case above. Advisory only; no acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The filesystem store checks continuity only by the cursor chunk's directory name. If the root is replaced or recreated, for example by a write to the cursor's chunk or by swapping in an older copy, the walk ends as a short Ok instead of an error. | crates/chunkstore-fs/src/lib.rs:647 | T4 batched multi-pass rubric review \(gating, 3 blocking rows, same defect\); reviewer C5; advisory adversary, code-review and security-review |
| IMPL | P1 | The root-loss regression test misses the failing input: its rewrite leg writes chunk 3 while the cursor names chunk 1, and it has no older-copy root swap. | crates/chunkstore-fs/tests/conformance.rs:291 | advisory adversary; reviewer C5; advisory code-review and security-review |
| HUMAN | P1 | Whole-listing memory in the custodian is now unbounded \(about 160 GB extrapolated from a compromised peer within the budget\), and no tracker issue is filed or linked for the out-of-scope deferral. | docs/design/architecture/14-threat-model.md:178 | reviewer T4 Contribution; advisory adversary; build-notes external dependency; deferred earlier-round findings |
| IMPL | P2 | The architecture doc and code comments promise that a root removed, unmounted or replaced between pieces fails the listing, which the code does not yet guarantee. | docs/design/architecture/05-building-block-view.md:197 | advisory adversary; reviewer C5 |
| HUMAN | P2 | GC lists servers serially inside the custodian loop with a fixed, non-configurable five-minute budget per listing, not per pass, so repair and scrub can wait much longer than before. | crates/custodian/src/gc.rs:829 | deferred earlier-round findings \(custodian.rs:793/861/885, client.rs:207, connector.rs:17\); build-notes known limits |
| IMPL | P3 | A root already missing or unmounted when a listing starts still lists as empty rather than as an error, so GC can take 'holds nothing' for truth. | crates/chunkstore-fs/src/lib.rs:783 | build-notes known limits |
| HUMAN | P3 | Any non-shed transient failure on one piece still discards the whole listing and restarts from piece 1 at the next pass. | crates/chunkstore-grpc/src/client.rs:315 | deferred earlier-round findings |

Proposed follow-up issues (IMPL P3):

* chunkstore-fs: fail listing when store root is missing or unmounted at listing start

Notes: The 400,000-id red→green, CI, DST \(50 seeds\), diff coverage and the TiKV gates all pass, so the core message-size cause is fixed. The complete-or-error half of the criterion and invariant fails on root replacement, and T4 batch review is red on that one consolidated defect. C5-mutants is pending and T4-contribution is deferred to publish; neither is listed. Three earlier brief-review HUMAN items in §6 \(fleet impact overstated, liveness overclaim, missing DST coverage\) appear already addressed by the current brief text and are left out; the human may tick them. This is the fifth round \(4 auto-iters\), and the memory tracker item has recurred every round, so only human action will clear it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix continuity across storage-root replacement — recreating the cursor's chunk makes an incomplete listing succeed and can let GC discard eligible marks for omitted fragments (`crates/chunkstore-fs/src/lib.rs:647`, `crates/custodian/src/gc.rs:1208`, `review-root-continuity.log:39`).
- [ ] T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — the carry-forward requires it, while current docs and independent searches provide no dedicated tracker; path-based prior-art clearance is complete (`brief.md:146`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:38`).
- [ ] Validation — fitness-to-purpose — Decide whether the demonstrated 400,000-id behavior and default five-minute per-server budget meet deployment needs after C5 is fixed — functional tests establish correctness cases, not the intended fleet's operating capacity (`brief.md:24`, `docs/design/architecture/05-building-block-view.md:200`, `review-network.log:8`).
- [ ] `crates/chunkstore-fs/src/lib.rs:647`: **a listing whose store root is replaced between two pieces can still end as a short `Ok`.** The continuity check only asks whether a directory with the cursor chunk's *name* exists. It does not ask whether this is still the same root. I ran three cases against the patched tree, and all three return `Ok` where the brief requires an error:
- [ ] `crates/chunkstore-fs/tests/conformance.rs:291`: **the regression test for this case avoids the input that breaks it.** Its "written to again" leg writes `fid(3, 0)`, while the cursor is on chunk 1 for both limits it tries. Writing `fid(1, 0)` there turns the test red on this patch. Add that leg and one where the root is swapped for an older copy that also holds the cursor's chunk.
- [ ] `docs/design/architecture/05-building-block-view.md:197`: **the architecture doc promises what the code does not do.** It says a store whose root is "removed, unmounted or replaced between two pieces" fails the listing. The cases above are counterexamples. The comments at `crates/chunkstore-fs/src/lib.rs:608` and `crates/traits/src/lib.rs:1543` make the same promise. Fixing the first finding makes them true; otherwise they must state the gap.
- [ ] `docs/design/architecture/14-threat-model.md:178`: **the follow-up issue for listing memory is still not linked.** Iterations 2, 3 and 4 were each sent back partly for this. The text now says the bound "is not done yet" and names no tracker, and I found none cited elsewhere in the tree. The patch removes a cap of about 175,000 ids and leaves none, so someone has to open or name the issue, or accept the risk explicitly. The builder cannot settle this by iterating.
- [ ] `crates/chunkstore-fs/src/lib.rs:647`: **A recreated cursor directory can make a replacement root pass as the original store.** `resumed` checks only the chunk name. After an unmount or root replacement, a retried write recreating `after.chunk` satisfies that check; the remaining walk can return `next: None` from the replacement tree. The client then returns an incomplete listing successfully, allowing GC to sweep marks for omitted fragments still on the original volume (`crates/custodian/src/gc.rs:840`). Validate stable root/store identity across continuation requests and fail when it changes. Extend the root-loss regression to cover recreation of the cursor's chunk: its current write recreates chunk 3 while the cursor names chunk 1 (`crates/chunkstore-fs/tests/conformance.rs:291`). The frozen batch gate reports this same defect three times; this is one finding.
- [ ] `crates/chunkstore-fs/src/lib.rs:647`: the new continuation check establishes continuity from the cursor's chunk **name**, not the identity of the store being listed. If a replacement root contains that name, `resumed` becomes true and the walk can report completion while omitting fragments on the original storage. The client accepts that completion at `crates/chunkstore-grpc/src/client.rs:379`; GC then treats omitted positions as absent and can delete otherwise eligible orphan marks (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`). This weakens the orphan-ledger discipline in **§14.5 Premature GC** across the **§14.2 D-server/custodian boundary**, losing reclamation evidence. Establish reliable store continuity across pages and fail closed when it changes. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:272` to cover replacement storage containing the cursor's chunk name: the expected result is an error without a partial listing, with orphan marks preserved. Its current replacement-write case uses a different chunk (`crates/chunkstore-fs/tests/conformance.rs:291`), leaving this **§14.6–§14.7** regression gap. The frozen T4 batch review reports the same defect; it is consolidated here once.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- [ ] external dependency: a tracker issue for the memory a fragment listing takes — sign-off has asked for a link to it since iteration 2, and a search of the public tracker on 2026-12-28 found none. Nothing in the build or the tests waits on it. Draft text is under "The missing issue".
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
- [ ] `crates/chunkstore-grpc/src/client.rs:228-245`, `:365`: **a compromised D server can now exhaust the custodian's memory well inside the five-minute budget.**
- [ ] `crates/chunkstore-grpc/src/client.rs:207`, `crates/server/src/cli/connector.rs:17`: **the five-minute budget is fixed in the deployed custodian, and it lets one D server hold up repair for longer.**
- [ ] external dependency: a tracker issue for the memory a fragment listing takes — the sign-off finding from iterations 2 and 3 asks for a link to it, and none exists; filing one is not mine to do. Nothing in the build or the tests waits on it. Draft text and the doc line to change are under "Carry-forward".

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix continuity across storage-root replacement — recreating the cursor's chunk makes an incomplete listing succeed and can let GC discard eligible marks for omitted fragments (`crates/chunkstore-fs/src/lib.rs:647`, `crates/custodian/src/gc.rs:1208`, `review-root-continuity.log:39`).; T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — the carry-forward requires it, while current docs and independent searches provide no dedicated tracker; path-based prior-art clearance is complete (`brief.md:146`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:38`).; `crates/chunkstore-fs/src/lib.rs:647`: **a listing whose store root is replaced between two pieces can still end as a short `Ok`.** The continuity check only asks whether a directory with the cursor chunk's *name* exists. It does not ask whether this is still the same root. I ran three cases against the patched tree, and all three return `Ok` where the brief requires an error:; `crates/chunkstore-fs/tests/conformance.rs:291`: **the regression test for this case avoids the input that breaks it.** Its "written to again" leg writes `fid(3, 0)`, while the cursor is on chunk 1 for both limits it tries. Writing `fid(1, 0)` there turns the test red on this patch. Add that leg and one where the root is swapped for an older copy that also holds the cursor's chunk.; `docs/design/architecture/05-building-block-view.md:197`: **the architecture doc promises what the code does not do.** It says a store whose root is "removed, unmounted or replaced between two pieces" fails the listing. The cases above are counterexamples. The comments at `crates/chunkstore-fs/src/lib.rs:608` and `crates/traits/src/lib.rs:1543` make the same promise. Fixing the first finding makes them true; otherwise they must state the gap.; `crates/chunkstore-fs/src/lib.rs:647`: **A recreated cursor directory can make a replacement root pass as the original store.** `resumed` checks only the chunk name. After an unmount or root replacement, a retried write recreating `after.chunk` satisfies that check; the remaining walk can return `next: None` from the replacement tree. The client then returns an incomplete listing successfully, allowing GC to sweep marks for omitted fragments still on the original volume (`crates/custodian/src/gc.rs:840`). Validate stable root/store identity across continuation requests and fail when it changes. Extend the root-loss regression to cover recreation of the cursor's chunk: its current write recreates chunk 3 while the cursor names chunk 1 (`crates/chunkstore-fs/tests/conformance.rs:291`). The frozen batch gate reports this same defect three times; this is one finding.; `crates/chunkstore-fs/src/lib.rs:647`: the new continuation check establishes continuity from the cursor's chunk **name**, not the identity of the store being listed. If a replacement root contains that name, `resumed` becomes true and the walk can report completion while omitting fragments on the original storage. The client accepts that completion at `crates/chunkstore-grpc/src/client.rs:379`; GC then treats omitted positions as absent and can delete otherwise eligible orphan marks (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`). This weakens the orphan-ledger discipline in **§14.5 Premature GC** across the **§14.2 D-server/custodian boundary**, losing reclamation evidence. Establish reliable store continuity across pages and fail closed when it changes. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:272` to cover replacement storage containing the cursor's chunk name: the expected result is an error without a partial listing, with orphan marks preserved. Its current replacement-write case uses a different chunk (`crates/chunkstore-fs/tests/conformance.rs:291`), leaving this **§14.6–§14.7** regression gap. The frozen T4 batch review reports the same defect; it is consolidated here once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
