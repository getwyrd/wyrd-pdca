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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 83.6% — 194 of 232 instrumentable changed lines executed (floor 80%); 232 of 953 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.93s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1327 removes the single-message limit on D-server fragment listings; the large-listing fix passes independently, but two completeness defects and one error-classification defect remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Complete-or-error listing, bidirectional version skew, and bounded messages are explicit, testable requirements; caller-memory redesign is excluded (`brief.md:25`, `brief.md:41`, `brief.md:89`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production patch while retaining the binding test reproduced the 9,511,110-byte response exceeding the unchanged 4,194,304-byte decoder limit; compilation succeeded (`review-red.log:22`). |
| C3 Change | PASS | The patch addresses the wire, client, server and filesystem surfaces additively, preserves the whole-listing signature, and updates living architecture; correctness gaps are recorded under C5/T3 (`crates/proto/proto/wyrd/v0/chunk.proto:87`, `crates/traits/src/lib.rs:1536`, `docs/design/architecture/05-building-block-view.md:193`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all three binding tests, 27 client/service unit tests and 29 filesystem tests; the 50-seed DST rerun also passed (`review-dst.log:669`); frozen CI and feature-build logs also show success, without establishing the missing cases below (`review-green-restored.log:41`, `review-green-restored.log:50`, `review-fs.log:46`, `gate-logs/C4-ci.log:6653`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close both storage-continuity gaps before claiming complete-or-error: a root restored during a page can hide retained data, and the gRPC trait default can combine different stores (`crates/chunkstore-fs/src/lib.rs:674`, `crates/traits/src/lib.rs:1568`, `review-probes.log:142`, `review-probes.log:150`). |
| T1 Structure | PASS | The transport retains its trait/protobuf dependency boundary, filesystem identity state is per store, and the new piece timer uses the injected store clock (`crates/chunkstore-grpc/Cargo.toml:11`, `crates/chunkstore-fs/src/lib.rs:59`, `crates/chunkstore-fs/src/lib.rs:487`, `review-scanners.log:7`). |
| T2 Shape | PASS | Ordered cursor ranges and a 65,536-ID cap bound each wire response; independent tests cover ordering, cursor progress and worst-case encoded size (`crates/chunkstore-grpc/src/conv.rs:19`, `crates/chunkstore-grpc/src/server.rs:362`, `review-green-restored.log:34`). |
| T3 Runtime | FAIL | Losing the root during the walk returns terminal `NotFound` instead of the promised transient storage-change error, changing retry behavior according to timing (`crates/chunkstore-fs/src/lib.rs:674`, `crates/chunkstore-grpc/src/server.rs:34`, `review-probes.log:135`). |
| T4 Contribution | NEEDS-HUMAN | Identify/link the separate whole-listing-memory follow-up required by the carry-forward, or explicitly revise that requirement; current docs and repository searches provide no dedicated tracker, while path-based prior-art clearance is complete (`brief.md:151`, `docs/design/architecture/14-threat-model.md:178`, `AGENTS.md:219`, `review-prior-art.log:70`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add regressions for the three independently failing cases: the current root-swap tests and seeded suite omit swap-and-restore within a page, remote trait-page continuity, and mid-walk root-loss classification (`crates/chunkstore-fs/tests/conformance.rs:405`, `crates/dst/tests/network.rs:2437`, `review-probes.log:164`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the five-minute listing budget and keeping a listed root open until store shutdown fit Alpha operations; protocol tests do not establish fleet capacity or operational mount behavior, and disk-scale measurement remains settled under #1364 (`docs/design/architecture/05-building-block-view.md:198`, `docs/design/architecture/05-building-block-view.md:201`, `docs/design/architecture/05-building-block-view.md:209`). |

Source citations resolve in the supplied disposable `$PDCA_TARGET`; evidence-log citations resolve in this review directory. The target is usable: the binding test compiled on both sides, the stash was restored successfully, and reverse-apply checking confirmed the supplied patch remains intact. No implementation was edited.

**Three distinct defects remain.** These independently reproduce the six frozen batch-review entries, consolidated by cause rather than counted as six defects (`gate-logs/T4-batch-review.log:13`).

1. **A page can omit retained data after the original root is restored.** `list_piece` checks identity before and after `walk`, but `walk` opens each chunk through the mutable pathname (`crates/chunkstore-fs/src/lib.rs:663`, `crates/chunkstore-fs/src/lib.rs:744`). Using the existing injected-clock scheduling seam, the diagnostic substitutes an empty replacement before the first chunk and restores the original before the second. The call returns `Ok([chunk 2], next=None)` while `get_fragment(chunk 1)` still succeeds (`review-probes.log:142`, `review-probes/src/lib.rs:51`). Thus both identity checks pass around an incomplete page. Keep reads bound to the identity actually being listed, and test this interleaving. This matters to the deployed GC path: an omitted position can lose an otherwise eligible orphan mark (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`).

2. **The new page API loses storage identity on `GrpcChunkStore`.** Its trait implementation does not override `list_fragments_page`; the default starts a fresh complete remote listing on every call and emits incarnation zero (`crates/chunkstore-grpc/src/client.rs:393`, `crates/traits/src/lib.rs:1568`, `crates/traits/src/lib.rs:1577`). A real loopback service backed by `FsChunkStore` returns chunk 1 on the first trait-page call; after replacing its root, the continuation returns chunk 3 and successful completion, omitting chunk 2 still present in the original directory (`review-probes.log:150`). Preserve continuation identity through this public backend seam. This is a new API contract failure, not a claim that today's GC directly calls that page method; GC still calls the whole-listing method.

3. **A storage change during a failed walk loses its transient classification.** The `?` after `walk` returns before the final root check (`crates/chunkstore-fs/src/lib.rs:674`). Moving the root away just before opening a chunk produces raw `NotFound`, classified `Terminal` (`review-probes.log:135`); the service maps that class to `INTERNAL`, whereas detected storage changes produce `TransientFault`/`UNAVAILABLE` (`crates/chunkstore-fs/src/lib.rs:684`, `crates/chunkstore-grpc/src/server.rs:34`). Preserve the storage-change classification on the error path and assert it, not just `is_err()`.

The standalone diagnostic crate links the supplied production crates; it does not replace or patch them. From this review directory, reproduce the three failing assertions with:

```sh
CARGO_TARGET_DIR="$PWD/target/.review-build" TMPDIR="$PWD" \
  cargo test --offline --manifest-path review-probes/Cargo.toml -- --nocapture
```

**The original size-limit failure is verified.** The independent run stashed tracked production changes, retained the base-compatible new test, observed two assertion failures and one passing compatibility control, restored the stash, and observed all three passing (`review-red.log:14`, `review-red.log:22`, `review-red.log:64`, `review-green-restored.log:50`). The additional client/service and filesystem suites pass, as do formatting, documentation lint, spelling and the shared-state scanner (`review-scanners.log:1`). Independent `cargo xtask dst` also completed successfully, including simulated clippy and both new network properties over its configured 50 seeds (`xtask/src/main.rs:1780`, `xtask/src/main.rs:1816`, `review-dst.log:669`, `review-dst.log:667`). Pagination removes the single-message cause; the identity checks are mutable-storage validation, not a capability probe masking a load-time side effect.

Frozen gate adjudication:

- **C4-ci — PASS from captured execution:** the log includes workspace clippy/build/tests, dependency checks and simulated tests, ending with all checks passed (`gate-logs/C4-ci.log:32`, `gate-logs/C4-ci.log:5883`, `gate-logs/C4-ci.log:6653`). This is frozen evidence for the full gate, distinct from the independent focused reruns.
- **C4-verify — PASS, independently corroborated:** its captured red failure is the expected decoder limit, and its green run passes three tests (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:24`).
- **C4-diff-cov — PASS for its stated metric:** 194/232 instrumentable changed lines, 83.6%, across 236 tests; 721 changed lines are unscored. It does not prove the missing interleavings (`gate-logs/C4-diff-cov.log:480`). The instance-scoped coverage wrapper was not rerun here.
- **C5-mutants — pending, not a pass:** `check-gates.json` schedules this for the settled round and provides no mutation execution log; no survivor clearance is claimed.
- **T4-batch-review — FAIL:** its six unresolved entries are the three independently demonstrated defects above, not an environment fault (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A this round:** contribution artifacts are intentionally drafted later; substantive auditing is owed at publish, with no human clearance needed merely for their current absence (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS from captured compilation:** both requested feature builds finish successfully; this establishes compilation, not a live TiKV service test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

**Prior art is cleared; the scope disposition remains owed.** Independent GitHub queries inspected merged history by the affected proto, gRPC and filesystem paths and all 28 returned closed/unmerged PR file manifests. No earlier fragment-pagination implementation was found; `4cd77d2a` introduced unary listing (`review-prior-art.log:1`, `review-prior-art.log:27`, `review-prior-art.log:39`). Searches for listing/fragment memory found related metadata and payload issues, but no dedicated whole-fragment-list memory tracker (`review-prior-art.log:72`, `review-prior-art.log:74`). Keep that redesign outside this patch and settle its required tracking disposition. The root-rescan performance deferral to #1364 remains settled (`crates/chunkstore-fs/src/lib.rs:716`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1327, list-fragments-beyond-one-message

Result: the size fix holds. The promise that a listing is "complete, or an error" does not: I got a
short `Ok` out of the filesystem store. All runs were in a scratch copy of `$PDCA_TARGET`.

## Refuted

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:674-675`: **a root that is swapped away and
  back within one piece gives a short listing as a complete `Ok`.** `list_piece` checks the root's
  identity before and after the walk, but `walk` finds everything by path again
  (`fs::read_dir(root)` at `:720`, `fs::read_dir(chunk_path(root, chunk))` at `:744`). Both checks
  can pass while the reads between them went to another directory.
  - *Reproduced* with the injected-clock method the patch's own test uses. The store holds
    `(1,0) (2,0) (3,0)`. The root is swapped for one with an empty chunk-2 directory before chunk 2
    is opened, and swapped back before chunk 3. The answer was
    `Ok(FragmentPage { ids: [(1,0), (3,0)], next: None })`. A listing straight afterwards returned
    all three.
  - *Effect:* the client takes `next: None` as the end, and GC may then drop the mark of the omitted
    fragment. That is the unsafe half of the brief's invariant. It also contradicts
    `docs/design/architecture/05-building-block-view.md:198` ("All the pieces of a listing read the
    same root directory").
  - *How likely:* rare. It takes two swaps inside one piece, and the held-open root already blocks a
    plain `umount`. A lazy unmount and remount, or a pair of renames, can still do it.
  - *Fix:* make the walk read through the directory handle that was checked, not through the path.
    More path checks only narrow the window. The gate reported this three times
    (`gate-logs/T4-batch-review.log`); it is one defect.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:744`: **a swap during a piece is reported as
  a permanent fault when the new root lacks the next chunk's directory.** The `?` on `read_dir`
  returns before the identity check at `:675`.
  - *Reproduced:* swapping to an empty root between chunks 1 and 2 gives
    `No such file or directory (os error 2)`, classified `Terminal`. The store's own `root_changed()`
    is `Transient`, and `chunk.proto:101` promises `UNAVAILABLE` for replaced storage. The service
    sends this one as `INTERNAL`.
  - *Effect:* small. The listing still fails, as it should, but with the wrong class and a message
    that does not name the cause. When the walk fails, check the root's identity before returning
    the walk's error. Reading through the checked handle (above) may remove this case too.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/tests/conformance.rs:405`: **the test for a swap within
  a piece avoids both inputs above.** It swaps once and never back, and its replacement root is built
  with "every directory the walk still has to open". Add a swap-and-restore leg, and a leg whose
  replacement lacks the next chunk directory and must be `Transient`. Both fail on this patch.

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1563` with `crates/chunkstore-grpc/src/client.rs:393`:
  **`GrpcChunkStore` breaks rule 4 ("One store") of the new trait method.** It inherits the default
  body, which makes a full remote listing per page and always stamps incarnation 0. The trait's own
  doc says a store whose contents can be swapped must override it (`:1559-1562`).
  - *Reproduced:* page 1 through a real client, replace the D server's root, page 2 with the returned
    cursor. The answer was `Ok(FragmentPage { ids: [], next: None })`, so the walk ended "complete"
    with 1 of 3 fragments. The server's own incarnation check never saw the cursor.
  - *Reach:* no production code calls this method on the client today. The three custodian passes use
    `list_fragments`, which does carry the cursor. It is a trap for the next caller. Override it to
    forward the cursor and limit, or have it refuse. `FanoutChunkStore`
    (`crates/chunkstore-grpc/src/fanout.rs:78`) inherits the same default.

## Evidence notes (no action needed)

- `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:149`: C4-verify's "2 red without
  the fix" is really one proof of the defect. The partial-failure test is red on the base only
  because its call-count check fails (`calls >= 2`); the base never returned a short `Ok` there. The
  brief did not require that test to be red.
- The binding test uses an in-memory store and the trait's default body, so it never runs
  `FsChunkStore` past one message. I ran that case; see below.

## Attempted and could not refute

- **Red to green:** reproduced independently. On the base, the 400,000-id test fails with "decoded
  message length too large: found 9511110 bytes, the limit is: 4194304 bytes". With the fix, all 3
  tests pass. No message-size limit is raised.
- **Real store past the limit:** 200,000 real fragment files in `FsChunkStore`, listed by
  `GrpcChunkStore` with the custodian's 10 s request timeout. All ids came back once, in order, in
  1.8 s. That was a local SSD with a warm cache, so it says nothing about a slow disk.
- **Root swapped between two pieces** (the round 5 defect): moved, deleted, recreated at the cursor's
  chunk, older copy and full copy are all refused. I found no way past it.
- **Version skew:** an old client gets the whole listing or `OUT_OF_RANGE`; an old server's first
  answer is taken as whole; an old server that takes over mid-listing is refused. I found no short
  `Ok` in either direction.
- **Endless or shed listings** (`crates/chunkstore-grpc/src/client.rs:354`, `:454`): a cursor that does
  not advance, an endless listing, and constant `RESOURCE_EXHAUSTED` all end as errors.
- **Chunk directories vanishing under a normal delete:** they are removed only when the store is
  opened, so writes and deletes during a listing do not hit the `read_dir` error above.
- **Limits left on slow disks and in caller memory:** disclosed in the docs and outside the brief
  (#1364 owns the disk limit), so not raised as findings.
- **Not re-run:** the simulation suite. `gate-logs/C4-ci.log:6598` and `:6600` show both new
  properties passing. The C5 mutants row is still pending, and I ran no sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **The root identity checks do not bind the traversal to that root.** `crates/chunkstore-fs/src/lib.rs:674` passes a pathname to `walk`, which reopens chunk directories through that pathname (`crates/chunkstore-fs/src/lib.rs:744`). A temporary root replacement restored before the final identity check can therefore produce an incomplete page under the original incarnation. GC can then discard eligible marks for omitted fragments (`crates/custodian/src/gc.rs:1208`). Traverse through a retained directory handle, or otherwise prevent replacement from changing what the walk reads. Extend `crates/chunkstore-fs/tests/conformance.rs:405` to cover restoration during the page; its current replacement remains installed through the final check.

- NEEDS-HUMAN [impl] — **The new page API loses storage continuity on `GrpcChunkStore`.** The default at `crates/traits/src/lib.rs:1568`, inherited by `GrpcChunkStore`, starts a fresh whole listing for every page and emits incarnation zero (`crates/traits/src/lib.rs:1575`). Successive calls to `GrpcChunkStore::list_fragments_page` can therefore span a remote restart or storage replacement and successfully combine different stores, violating the new one-store contract at `crates/traits/src/lib.rs:1550`. Override the method to preserve the remote cursor and requested limit, reusing the wire paging logic at `crates/chunkstore-grpc/src/client.rs:354`, and cover replacement between calls. This also avoids fetching the entire remote listing for every requested page.

- NEEDS-HUMAN [impl] — **A walk failure bypasses root-change classification.** The `?` at `crates/chunkstore-fs/src/lib.rs:674` returns before checking whether the root changed. If replacement makes a pending chunk directory disappear, the raw `NotFound` becomes terminal `INTERNAL` through `crates/chunkstore-grpc/src/server.rs:224`, instead of the transient root-change error defined at `crates/chunkstore-fs/src/lib.rs:684`. Callers honoring the error class consequently cannot treat this as a restartable listing. Check continuity on the error path before propagating unrelated I/O errors, and cover replacement without recreating the pending chunk directories.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and GC/orphan metadata; boundaries: D-server filesystem → gRPC → custodian maintenance (§14.1–§14.2).

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:674`: the new continuity check validates root identity before and after a walk, but the walk opens chunk directories through the mutable pathname (`crates/chunkstore-fs/src/lib.rs:744`). A temporary replacement restored before the final check can therefore produce an incomplete successful page under the original incarnation. This defeats the new fail-closed continuity defence: GC can discard eligible orphan marks for omitted fragments (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`), weakening **§14.5 Premature GC**'s orphan-ledger discipline. Bind enumeration to the validated directory identity. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:405` to cover temporary replacement during a page; it currently leaves the replacement in place. Require failure without partial results when enumeration crosses stores. **§14.7 Endless or short fragment listing** currently overstates this coverage; align that claim with the corrected implementation and regression.

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1568`: `GrpcChunkStore` inherits the new default `list_fragments_page`, which starts an independent whole remote listing for every page and emits incarnation `0` (`crates/traits/src/lib.rs:1577`). Its incoming incarnation is never checked or forwarded. Consequently, callers of this new API can silently combine pages across remote storage replacement or restart, bypassing the continuity defence described in **§14.7 Endless or short fragment listing** and protecting **§14.5 Premature GC**'s orphan ledger. Implement the adapter's paged method with remote continuity preserved, or explicitly refuse unsupported pagination, and add an adapter regression requiring an error across replacement. Current custodian callers use `list_fragments` (`crates/custodian/src/gc.rs:829`); this finding concerns the newly exposed paged API, not that existing call path.

Read-only review; no builds or tests run. Frozen C4 evidence reports CI, the binding regression, and the existing abuse-case tests passing; the frozen T4 batch review independently reports both continuity defects. Whole-listing memory is explicitly accepted in §14.8 and root-rescan cost is deferred to #1364; neither is raised here. No additional leak, authentication, fencing, or supply-chain weakening found.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 5 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 5 HUMAN finding\(s\) held for the handover; but the rebuild cap \(max\_auto\_iters\) is spent.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric review gate is red with 6 blocking, unrejected entries, which consolidate to the three defects listed below. | gate-logs/T4-batch-review.log:13 | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P1 | A root swapped away and restored within one piece passes both identity checks, so the store returns a short listing as a complete Ok. | crates/chunkstore-fs/src/lib.rs:674 | reviewer \(C5, T4 adjudication\); advisory adversary; advisory code-review; advisory security-review; T4 batch review |
| IMPL | P1 | GrpcChunkStore and FanoutChunkStore inherit the default list\_fragments\_page, which starts a fresh remote listing on every page and stamps incarnation 0, so pages can silently combine different stores. | crates/traits/src/lib.rs:1568 | reviewer \(C5\); advisory adversary; advisory code-review; advisory security-review; T4 batch review |
| IMPL | P1 | Regressions are missing for three cases: swap-and-restore within a piece, a replacement root that lacks the next chunk directory \(must be Transient\), and remote trait-page continuity across replacement. | crates/chunkstore-fs/tests/conformance.rs:405 | reviewer \(T5\); advisory adversary; advisory code-review; advisory security-review |
| HUMAN | P1 | Client memory for one listing is now unbounded except by the five-minute budget, so a huge or compromised D server can exhaust custodian memory \(a measured \~265 MB/s over loopback\). | crates/chunkstore-grpc/src/client.rs:346 | deferred HUMAN findings \(earlier rounds\) |
| IMPL | P2 | A walk error \(\`?\` at lib.rs:674 and :744\) returns before the root identity check, so a mid-piece root swap surfaces as a Terminal NotFound \(INTERNAL\) instead of a Transient root-change error \(UNAVAILABLE\). | crates/chunkstore-fs/src/lib.rs:744 | reviewer \(T3 FAIL\); advisory adversary; advisory code-review; T4 batch review |
| HUMAN | P2 | No tracker issue exists for whole-listing caller memory, which sign-off has asked to be linked since iteration 2. | docs/design/architecture/14-threat-model.md:178 | reviewer \(T4 Contribution\); build-notes NEEDS-HUMAN; deferred items from earlier rounds |
| HUMAN | P2 | Any non-retried failure on one piece discards the whole listing, and the next pass restarts from piece 1, which can make GC less reliable on busy servers that list fine today. | crates/chunkstore-grpc/src/client.rs:330 | deferred HUMAN findings \(earlier rounds\) |
| HUMAN | P2 | The budget applies per listing, is fixed at five minutes with no flag, and GC runs serially with scrub and repair, so one slow D server can delay repair far beyond 10 minutes. | crates/chunkstore-grpc/src/client.rs:207 | deferred HUMAN findings \(earlier rounds\); Validation row |
| IMPL | P3 | The architecture docs \(05-building-block-view.md:198, threat-model §14.7\) claim more continuity coverage than the code provides. | docs/design/architecture/05-building-block-view.md:198 | advisory adversary; advisory security-review |
| HUMAN | P3 | Plan-review findings on the brief: the fleet-wide impact is overstated, the liveness promise exceeds the permitted filesystem work, and the validation plan omits seeded DST coverage. | brief.md:7 | brief review \(open \[human\] items in §6\) |

Proposed follow-up issues (IMPL P3):

* docs: align §14.7 and 05-building-block-view listing-continuity claims with the implementation

Notes: The literal success criterion holds: the 400,000-id test, the partial-failure test and the old-client test all pass, red→green was independently reproduced, and CI and DST pass. The complete-or-error invariant is still broken by the swap-and-restore case and by the gRPC page default. The builder says the clean fix needs openat, which std lacks on stable, so the rebuild may need a new dependency \(rustix or cap-std\) or an explicit accepted gap; watch for that becoming a design question. C5-mutants is still pending, so the deferred 'accept causal adequacy before the mutation audit' item is not listed. The Validation row's question about holding the listed root open \(the disk cannot be unmounted except lazily\) is for the human at sign-off. The builder also flags that a root missing at listing start still lists as empty, which GC would take as truth; it may deserve its own issue. This is round 6 with five auto-iterations and a 114 KB patch, so consider the size backstop.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Close both storage-continuity gaps before claiming complete-or-error: a root restored during a page can hide retained data, and the gRPC trait default can combine different stores (`crates/chunkstore-fs/src/lib.rs:674`, `crates/traits/src/lib.rs:1568`, `review-probes.log:142`, `review-probes.log:150`).
- [ ] T4 Contribution — Identify/link the separate whole-listing-memory follow-up required by the carry-forward, or explicitly revise that requirement; current docs and repository searches provide no dedicated tracker, while path-based prior-art clearance is complete (`brief.md:151`, `docs/design/architecture/14-threat-model.md:178`, `AGENTS.md:219`, `review-prior-art.log:70`).
- [ ] T5 Judgment — Add regressions for the three independently failing cases: the current root-swap tests and seeded suite omit swap-and-restore within a page, remote trait-page continuity, and mid-walk root-loss classification (`crates/chunkstore-fs/tests/conformance.rs:405`, `crates/dst/tests/network.rs:2437`, `review-probes.log:164`).
- [ ] Validation — fitness-to-purpose — Decide whether the five-minute listing budget and keeping a listed root open until store shutdown fit Alpha operations; protocol tests do not establish fleet capacity or operational mount behavior, and disk-scale measurement remains settled under #1364 (`docs/design/architecture/05-building-block-view.md:198`, `docs/design/architecture/05-building-block-view.md:201`, `docs/design/architecture/05-building-block-view.md:209`).
- [ ] `crates/chunkstore-fs/src/lib.rs:674-675`: **a root that is swapped away and back within one piece gives a short listing as a complete `Ok`.** `list_piece` checks the root's identity before and after the walk, but `walk` finds everything by path again (`fs::read_dir(root)` at `:720`, `fs::read_dir(chunk_path(root, chunk))` at `:744`). Both checks can pass while the reads between them went to another directory.
- [ ] `crates/chunkstore-fs/src/lib.rs:744`: **a swap during a piece is reported as a permanent fault when the new root lacks the next chunk's directory.** The `?` on `read_dir` returns before the identity check at `:675`.
- [ ] `crates/chunkstore-fs/tests/conformance.rs:405`: **the test for a swap within a piece avoids both inputs above.** It swaps once and never back, and its replacement root is built with "every directory the walk still has to open". Add a swap-and-restore leg, and a leg whose replacement lacks the next chunk directory and must be `Transient`. Both fail on this patch.
- [ ] `crates/traits/src/lib.rs:1563` with `crates/chunkstore-grpc/src/client.rs:393`: **`GrpcChunkStore` breaks rule 4 ("One store") of the new trait method.** It inherits the default body, which makes a full remote listing per page and always stamps incarnation 0. The trait's own doc says a store whose contents can be swapped must override it (`:1559-1562`).
- [ ] **The root identity checks do not bind the traversal to that root.** `crates/chunkstore-fs/src/lib.rs:674` passes a pathname to `walk`, which reopens chunk directories through that pathname (`crates/chunkstore-fs/src/lib.rs:744`). A temporary root replacement restored before the final identity check can therefore produce an incomplete page under the original incarnation. GC can then discard eligible marks for omitted fragments (`crates/custodian/src/gc.rs:1208`). Traverse through a retained directory handle, or otherwise prevent replacement from changing what the walk reads. Extend `crates/chunkstore-fs/tests/conformance.rs:405` to cover restoration during the page; its current replacement remains installed through the final check.
- [ ] **The new page API loses storage continuity on `GrpcChunkStore`.** The default at `crates/traits/src/lib.rs:1568`, inherited by `GrpcChunkStore`, starts a fresh whole listing for every page and emits incarnation zero (`crates/traits/src/lib.rs:1575`). Successive calls to `GrpcChunkStore::list_fragments_page` can therefore span a remote restart or storage replacement and successfully combine different stores, violating the new one-store contract at `crates/traits/src/lib.rs:1550`. Override the method to preserve the remote cursor and requested limit, reusing the wire paging logic at `crates/chunkstore-grpc/src/client.rs:354`, and cover replacement between calls. This also avoids fetching the entire remote listing for every requested page.
- [ ] **A walk failure bypasses root-change classification.** The `?` at `crates/chunkstore-fs/src/lib.rs:674` returns before checking whether the root changed. If replacement makes a pending chunk directory disappear, the raw `NotFound` becomes terminal `INTERNAL` through `crates/chunkstore-grpc/src/server.rs:224`, instead of the transient root-change error defined at `crates/chunkstore-fs/src/lib.rs:684`. Callers honoring the error class consequently cannot treat this as a restartable listing. Check continuity on the error path before propagating unrelated I/O errors, and cover replacement without recreating the pending chunk directories.
- [ ] `crates/chunkstore-fs/src/lib.rs:674`: the new continuity check validates root identity before and after a walk, but the walk opens chunk directories through the mutable pathname (`crates/chunkstore-fs/src/lib.rs:744`). A temporary replacement restored before the final check can therefore produce an incomplete successful page under the original incarnation. This defeats the new fail-closed continuity defence: GC can discard eligible orphan marks for omitted fragments (`crates/custodian/src/gc.rs:1208`, `crates/custodian/src/gc.rs:1243`), weakening **§14.5 Premature GC**'s orphan-ledger discipline. Bind enumeration to the validated directory identity. Extend the regression at `crates/chunkstore-fs/tests/conformance.rs:405` to cover temporary replacement during a page; it currently leaves the replacement in place. Require failure without partial results when enumeration crosses stores. **§14.7 Endless or short fragment listing** currently overstates this coverage; align that claim with the corrected implementation and regression.
- [ ] `crates/traits/src/lib.rs:1568`: `GrpcChunkStore` inherits the new default `list_fragments_page`, which starts an independent whole remote listing for every page and emits incarnation `0` (`crates/traits/src/lib.rs:1577`). Its incoming incarnation is never checked or forwarded. Consequently, callers of this new API can silently combine pages across remote storage replacement or restart, bypassing the continuity defence described in **§14.7 Endless or short fragment listing** and protecting **§14.5 Premature GC**'s orphan ledger. Implement the adapter's paged method with remote continuity preserved, or explicitly refuse unsupported pagination, and add an adapter regression requiring an error across replacement. Current custodian callers use `list_fragments` (`crates/custodian/src/gc.rs:829`); this finding concerns the newly exposed paged API, not that existing call path.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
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
- [ ] `docs/design/architecture/14-threat-model.md:178`: **the follow-up issue for listing memory is still not linked.** Iterations 2, 3 and 4 were each sent back partly for this. The text now says the bound "is not done yet" and names no tracker, and I found none cited elsewhere in the tree. The patch removes a cap of about 175,000 ids and leaves none, so someone has to open or name the issue, or accept the risk explicitly. The builder cannot settle this by iterating.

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
- Iteration delta (if iterating): Keep the design (parts, cursor with incarnation, retry when shed, listing budget). Fix the three defects that are left, each with a test that fails on the iteration 6 patch. All three were reproduced at sign-off. 1. A root swapped away and back within one piece gives a short `Ok`. `list_piece` checks the root before and after, but `walk` opens the root and each chunk directory by path (`crates/chunkstore-fs/src/lib.rs:674`, `:720`, `:744`). Reproduced: chunks 1, 2, 3 held, answer `Ok([1, 3], next: None)`. Make the walk read through the directory handle that was checked. More path checks only narrow the window. The build notes say std has no `openat`; at sign-off, `read_dir("/proc/self/fd/<fd>/<chunk>")` on a held `File` did read the original directory after its path was swapped, on Linux, with std only. `rustix` is already in Cargo.lock as a transitive dependency, if a portable way is preferred. Pick one and say why. Test: swap and restore within a piece; the answer must be complete or an error, never short. 2. A swap during a piece whose new root lacks the next chunk directory gives a raw `NotFound`, classified Terminal (INTERNAL on the wire), because `?` returns before the root check (`lib.rs:674`, `:744`). If the root changed, return the Transient `root_changed()` error, also when the walk fails. Test: a replacement root without the pending chunk directory; if the call fails, the error must be Transient. The current test (`crates/chunkstore-fs/tests/conformance.rs:405`) avoids both this input and the one in 1. 3. `GrpcChunkStore` inherits the default `list_fragments_page`, which lists everything afresh per page and stamps incarnation 0 (`crates/traits/src/lib.rs:1568`, `crates/chunkstore-grpc/src/client.rs:393`). Reproduced: page 1, swap the server's root, page 2 returned `Ok`, empty and complete. Override it to send the cursor and limit to the D server, reusing the client's piece logic. `FanoutChunkStore` (`crates/chunkstore-grpc/src/fanout.rs:78`) inherits the same default: it must not mix stores silently either; refusing is enough. Test: over a real connection, swap the root between two `list_fragments_page` calls; the second must be an error. Then make the docs match the code: `05-building-block-view.md` ("One store") and the "Endless or short fragment listing" row in `14-threat-model.md`. Not build work: the tracker issue for listing memory. Only a human can file it. Do not add an id cap; the brief puts caller memory out of scope.
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
