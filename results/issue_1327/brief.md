# Brief — issue 1327 / list-fragments-beyond-one-message

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** list-fragments-beyond-one-message
- **Track:** alpha
- **Defect:** a D server that holds more than about 175,000 fragments cannot be listed over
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
- **Success criterion:** `GrpcChunkStore::list_fragments` against a D-server service holding
  **400,000** fragment ids returns every id exactly once. RED on `origin/main` (the call fails with
  tonic's "decoded message length too large"), GREEN with the fix, with no gRPC message-size limit
  raised on either end. Also, in the same test file (these need not be red on the base):
  1. a store whose listing fails part way makes the whole `list_fragments` call an error, never a
     shorter `Ok`;
  2. a request encoded as today's empty `FragmentListRequest` (an old client) is answered with the
     whole listing when it fits one message, as today. When it does not fit, the old client gets an
     error, never a partial listing it would take as complete.
- **Falsifiability:** RED on the plain cargo runner, no external service. The test hosts
  `ChunkStoreService` over an in-memory `ChunkStore` double on a loopback listener, as
  `crates/chunkstore-grpc/tests/list_delete.rs:47-74` does with `FsChunkStore`, and connects a real
  `GrpcChunkStore`. 400,000 ids encode to more than twice the 4 MiB limit. The double keeps the ids
  in memory, so no files are written. The red was derived from the code at Plan, not run.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5, active for *Storage lifecycle /
  reclamation* in §6): every state has an actor that exits it in bounded time. Here: the size of one
  gRPC message never decides whether the maintenance passes can list a D server, and a listing
  is either **complete** or an **error**. Complete means every fragment held from the start of the
  call to its end is in the answer. That half is a safety rule, not only a liveness one: GC deletes
  the marks of positions no listing reported (`Sweep::run`, `crates/custodian/src/gc.rs:826-841`,
  `sweep_fragment_less_marks`), so a silently short listing makes GC drop marks for bytes that are
  still there.
  **What this does not promise:** that a D server of any size can be listed. The filesystem store has
  one directory per chunk under one root (`crates/chunkstore-fs/src/lib.rs:91-94`), and this brief
  lets each piece read all the root's names again. That costs (chunks × pieces) name reads per
  listing, and one piece must still fit the 10 s client timeout. So a limit remains, set by the disk
  and not by the message size. Plan did not measure where it lies; #1364 owns that. If a piece does
  read the root's names again, put `// deferred: #1364` there.
  **Plan-exit gate (lifecycle category).** (1) Scope names no probe, guard or helper. (2) No
  single-module guard satisfies it: the wire contract, the server, the client and the filesystem
  store all have to stop depending on one message.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1276
- **Ordering note:** 1276 and this brief both add to `crates/dst/tests/network.rs`. No other brief in
  this batch touches the proto, `chunkstore-*` or `traits`. For the docs step, use `05-building-block-view.md` or
  `08-crosscutting-concepts.md`, not `06-runtime-view.md`, which 1191 and 1276 edit.
- **Surfaces:** data
- **Difficulty:** medium (wire contract, server, client, filesystem store, perhaps the trait; the
  three custodian callers should not need to change)
- **Do model:** opus
- **Scope:** make the fragment listing travel in bounded messages, end to end, so its size is not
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
- **Repro instruction:** on `origin/main`, write the 400,000-id leg and run
  `cargo test -p wyrd-chunkstore-grpc --test list_fragments_beyond_one_message`. The client call
  returns an error where `Ok` is expected.
- **External dependencies:** none
- **Test file:** `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs` (NEW file,
  `#![forbid(unsafe_code)]`). It must call only API that exists on `origin/main`, or C4-verify's red
  leg does not compile. Build request messages with `Default::default()`, not `FragmentListRequest {}`,
  so added fields do not break it. Tests of the filesystem store's own piecewise listing (each
  fragment held throughout appears once while others are added and deleted between pieces, `.tmp`
  files skipped, empty and missing root) go in `crates/chunkstore-fs/tests/conformance.rs` or the
  crate's unit tests. They may use new API.
  **Simulation:** a new property in the existing `crates/dst/tests/network.rs`, with the real
  `GrpcChunkStore` and `ChunkStoreService` over the simulated network and a D-server double that holds
  just enough ids for several pieces. Two legs:
  1. fragments are added and deleted at seed-chosen moments while one listing runs: every fragment
     held from start to end is in the answer exactly once;
  2. a seed-chosen piece **after the first** fails: the whole call is an error.
  Each leg fails if it did not reach its case: the listing took at least three pieces, and an add and a
  delete landed between two of them (leg 1), or at least one piece had been served before the failure
  (leg 2). Run it with `cargo xtask dst` (50 seeds, also part of `cargo xtask ci`); a plain
  `cargo test` compiles it to nothing. **Do not put it in a new file under `crates/dst/tests/`:**
  C4-verify would then run the binding test with `--cfg madsim` too, where its loopback server does
  not work.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer for
  "bounded page, resume strictly after a cursor": `MetadataStore::scan_page`,
  `crates/traits/src/lib.rs:1786` onward. Peer for a skew-safe added field: `deadline_millis` on
  `FragmentPutRequest` (`crates/chunkstore-grpc/src/client.rs:276-296`).
- **Prior-art check (triage cycles):** searched by path (`chunk.proto`, `chunkstore-grpc/src`,
  `chunkstore-fs/src/lib.rs`) over merged history and closed PRs. `4cd77d2` added the unary listing.
  No merged or closed-unmerged PR pages it. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the recorded path-based prior-art clearance covers merged and closed/rejected work — the brief records the search, but this snapshot has one synthetic commit, no remote, and no archived search results to independently settle it (`brief.md:118`, `review-history.log:1`, `review-history.log:8`).; `crates/chunkstore-grpc/src/client.rs:330`: pagination removes the listing's effective operation deadline. Previously the deployed client's request timeout bounded the single listing RPC; now it bounds each page separately (`client.rs:320`), with no overall time/work budget. Cursor advancement (`client.rs:366`) checks ordering but does not bound completion time. A faulty or compromised D server can therefore keep a listing pending while continuing to report progress. GC awaits this call before continuing (`crates/custodian/src/gc.rs:829`), and the deployed custodian polls shutdown only between completed intervals (`crates/server/src/custodian.rs:700`), so the effect includes stalled subsequent repair/GC intervals and graceful shutdown. This weakens containment across **§14.2 D-server-compromise blast radius** and **§14.4 Denial of service**. Add an independent, configurable whole-listing budget that returns an error without partial results. The **§14.6 abuse-case** regression should assert bounded failure when a peer continues reporting progress without completing; the new test at `crates/chunkstore-grpc/src/client.rs:543` covers stalled/regressing cursors and ordering violations, not this case.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Record one scope disposition and a follow-up issue for the duplicated caller-memory concern — the brief excludes it, but the frozen batch gate records no rejection; prior-art clearance is now independently complete (`brief.md:89`, `gate-logs/T4-batch-review.log:13`, `AGENTS.md:219`, `review-prior-art.log:3`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Identify and link the follow-up issue owed for excluded listing-memory usage — iteration 2 requires that disposition, but the current documentation cites only #1327 and the repository search found no matching tracker (`brief.md:135`, `docs/design/architecture/14-threat-model.md:217`, `review-scope.log:1`).; `crates/chunkstore-grpc/src/client.rs:315-319`: one shed request throws away the whole listing. The D server admits 64 requests at once and rejects the rest immediately with `RESOURCE_EXHAUSTED` (`crates/server/src/dserver.rs:61`, `:1180-1182`), and its own comment calls that status retryable. A listing used to need one admission. It now needs one per piece, and `map_err(transport_error)?` ends the call on the first rejection. GC then ends its pass there (`crates/custodian/src/gc.rs:829`) and starts again from nothing at the next interval.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — iteration 3 requires that disposition, but the documentation still says no issue tracks it and independent searches found no dedicated tracker (`brief.md:141`, `docs/design/architecture/14-threat-model.md:181`, `review-scope.log:1`).; `crates/chunkstore-fs/src/lib.rs:633`: **a store root that disappears between two pieces ends the listing as a short `Ok`.** `walk` answers `NotFound` on the root with an empty page and `next: None`, even when `after` is set. The client reads that as "complete".; **two statements in the architecture docs are wrong.**. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix continuity across storage-root replacement — recreating the cursor's chunk makes an incomplete listing succeed and can let GC discard eligible marks for omitted fragments (`crates/chunkstore-fs/src/lib.rs:647`, `crates/custodian/src/gc.rs:1208`, `review-root-continuity.log:39`).; T4 Contribution — Identify and link the follow-up issue owed for excluded whole-listing memory usage — the carry-forward requires it, while current docs and independent searches provide no dedicated tracker; path-based prior-art clearance is complete (`brief.md:146`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:38`).; `crates/chunkstore-fs/src/lib.rs:647`: **a listing whose store root is replaced between two pieces can still end as a short `Ok`.** The continuity check only asks whether a directory with the cursor chunk's *name* exists. It does not ask whether this is still the same root. I ran three cases against the patched tree, and all three return `Ok` where the brief requires an error:; `crates/chunkstore-fs/tests/conformance.rs:291`: **the regression test for this case avoids the input that breaks it.** Its "written to again" leg writes `fid(3, 0)`, while the cursor is on chunk 1 for both limits it tries. Writing `fid(1, 0)` there turns the test red on this patch. Add that leg and one where the root is swapped for an older copy that also holds the cursor's chunk.; `docs/design/architecture/05-building-block-view.md:197`: **the architecture doc promises what the code does not do.** It says a store whose root is "removed, unmounted or replaced between two pieces" fails the listing. The cases above are counterexamples. The comments at `crates/chunkstore-fs/src/lib.rs:608` and `crates/traits/src/lib.rs:1543` make the same promise. Fixing the first finding makes them true; otherwise they must state the gap.; `crates/chunkstore-fs/src/lib.rs:647`: **A recreated cursor directory can make a replacement root pass as the original store.** `resumed` checks only the chunk name. After an unmount or root replacement, a retried write recreating `after.chunk` satisfies that check; the remaining walk can return `next: None` from the replacement tree. The client then returns an incomplete listing successfully, allowing GC to sweep marks for omitted fragments still on the original volume (`crates/custodian/src/gc.rs:840`). Validate stable root/store identity across continuation requests and fail when it changes. Extend the root-loss regression to cover recreation of the cursor's chunk: its current write recreates chunk 3 while the cursor names chunk 1 (`crates/chunkstore-fs/tests/conformance.rs:291`). The frozen batch gate reports this same defect three times; this is one finding.; `crates/chunkstore-fs/src/lib.rs:647`: the new continuation check establishes continuity from the cursor's chunk **name**, not the identity of the store being listed. If a replacement root contains that name, `resumed` becomes true and the walk can report completion while omitting fragments on the original storage. The client accepts that completion at `crates/chunkstore-grpc/src/client.rs:379`; GC then treats omitted positions as absent and can delete otherwise eligible orphan marks (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`). This weakens the orphan-ledger discipline in **§14.5 Premature GC** across the **§14.2 D-server/custodian boundary**, losing reclamation evidence. Establish reliable store continuity across pages and fail closed when it changes. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:272` to cover replacement storage containing the cursor's chunk name: the expected result is an error without a partial listing, with orphan marks preserved. Its current replacement-write case uses a different chunk (`crates/chunkstore-fs/tests/conformance.rs:291`), leaving this **§14.6–§14.7** regression gap. The frozen T4 batch review reports the same defect; it is consolidated here once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 6 — carry-forward (from the previous attempt)
- Sign-off rationale: Keep the design (parts, cursor with incarnation, retry when shed, listing budget). Fix the three defects that are left, each with a test that fails on the iteration 6 patch. All three were reproduced at sign-off. 1. A root swapped away and back within one piece gives a short `Ok`. `list_piece` checks the root before and after, but `walk` opens the root and each chunk directory by path (`crates/chunkstore-fs/src/lib.rs:674`, `:720`, `:744`). Reproduced: chunks 1, 2, 3 held, answer `Ok([1, 3], next: None)`. Make the walk read through the directory handle that was checked. More path checks only narrow the window. The build notes say std has no `openat`; at sign-off, `read_dir("/proc/self/fd/<fd>/<chunk>")` on a held `File` did read the original directory after its path was swapped, on Linux, with std only. `rustix` is already in Cargo.lock as a transitive dependency, if a portable way is preferred. Pick one and say why. Test: swap and restore within a piece; the answer must be complete or an error, never short. 2. A swap during a piece whose new root lacks the next chunk directory gives a raw `NotFound`, classified Terminal (INTERNAL on the wire), because `?` returns before the root check (`lib.rs:674`, `:744`). If the root changed, return the Transient `root_changed()` error, also when the walk fails. Test: a replacement root without the pending chunk directory; if the call fails, the error must be Transient. The current test (`crates/chunkstore-fs/tests/conformance.rs:405`) avoids both this input and the one in 1. 3. `GrpcChunkStore` inherits the default `list_fragments_page`, which lists everything afresh per page and stamps incarnation 0 (`crates/traits/src/lib.rs:1568`, `crates/chunkstore-grpc/src/client.rs:393`). Reproduced: page 1, swap the server's root, page 2 returned `Ok`, empty and complete. Override it to send the cursor and limit to the D server, reusing the client's piece logic. `FanoutChunkStore` (`crates/chunkstore-grpc/src/fanout.rs:78`) inherits the same default: it must not mix stores silently either; refusing is enough. Test: over a real connection, swap the root between two `list_fragments_page` calls; the second must be an error. Then make the docs match the code: `05-building-block-view.md` ("One store") and the "Endless or short fragment listing" row in `14-threat-model.md`. Not build work: the tracker issue for listing memory. Only a human can file it. Do not add an id cap; the brief puts caller memory out of scope.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Keep the design (parts, cursor with incarnation, retry when shed, listing budget). Fix the three defects that are left, each with a test that fails on the iteration 6 patch. All three were reproduced at sign-off.

  1. A root swapped away and back within one piece gives a short `Ok`. `list_piece` checks the root before and after, but `walk` opens the root and each chunk directory by path (`crates/chunkstore-fs/src/lib.rs:674`, `:720`, `:744`). Reproduced: chunks 1, 2, 3 held, answer `Ok([1, 3], next: None)`. Make the walk read through the directory handle that was checked. More path checks only narrow the window. The build notes say std has no `openat`; at sign-off, `read_dir("/proc/self/fd/<fd>/<chunk>")` on a held `File` did read the original directory after its path was swapped, on Linux, with std only. `rustix` is already in Cargo.lock as a transitive dependency, if a portable way is preferred. Pick one and say why.
     Test: swap and restore within a piece; the answer must be complete or an error, never short.

  2. A swap during a piece whose new root lacks the next chunk directory gives a raw `NotFound`, classified Terminal (INTERNAL on the wire), because `?` returns before the root check (`lib.rs:674`, `:744`). If the root changed, return the Transient `root_changed()` error, also when the walk fails.
     Test: a replacement root without the pending chunk directory; if the call fails, the error must be Transient. The current test (`crates/chunkstore-fs/tests/conformance.rs:405`) avoids both this input and the one in 1.

  3. `GrpcChunkStore` inherits the default `list_fragments_page`, which lists everything afresh per page and stamps incarnation 0 (`crates/traits/src/lib.rs:1568`, `crates/chunkstore-grpc/src/client.rs:393`). Reproduced: page 1, swap the server's root, page 2 returned `Ok`, empty and complete. Override it to send the cursor and limit to the D server, reusing the client's piece logic. `FanoutChunkStore` (`crates/chunkstore-grpc/src/fanout.rs:78`) inherits the same default: it must not mix stores silently either; refusing is enough.
     Test: over a real connection, swap the root between two `list_fragments_page` calls; the second must be an error.

  Then make the docs match the code: `05-building-block-view.md` ("One store") and the "Endless or short fragment listing" row in `14-threat-model.md`.

  Not build work: the tracker issue for listing memory. Only a human can file it. Do not add an id cap; the brief puts caller memory out of scope.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- Full previous attempt preserved in `iteration-v6/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
