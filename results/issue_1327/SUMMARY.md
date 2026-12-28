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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 84.1% — 222 of 264 instrumentable changed lines executed (floor 80%); 264 of 1199 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.76s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1327 fix removes the single-message limit on D-server fragment listing, but two implementation concerns remain in its complete-or-error guarantees.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The approved scope defines a falsifiable 400,000-id result, compatibility in both directions, and complete-or-error semantics; the latest carry-forward authorizes directory-handle continuity and keeps caller memory outside the implementation scope (`brief.md:24`, `brief.md:159`, `brief.md:172`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the binding test reproduced the intended decode failure: 9,511,110 bytes against 4,194,304, rather than a compile or environment failure (`review-red.log:187`; `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:112`). |
| C3 Change | PASS | The change addresses transport capacity end to end without changing custodian callers or raising decode limits, and documents the additive wire contract and remaining operational limits (`crates/proto/proto/wyrd/v0/chunk.proto:87`, `crates/chunkstore-grpc/src/conv.rs:19`, `docs/design/architecture/05-building-block-view.md:193`). |
| C4 Verification (red→green) | PASS | The binding test independently went red→green, 159 focused tests and both listing properties over 50 seeds passed, and TiKV feature checks passed; the full-CI snapshot caveat and frozen coverage evidence are qualified below (`review-green.log:17`, `review-focused.log:263`, `review-dst-listing.log:8`, `review-execution.log:12`, `review-tikv.log:204`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Reject continuations belonging to another store in the trait default — ignoring the incarnation can certify an incomplete mixed-store listing, undermining GC's absence evidence; see finding 1 (`crates/traits/src/lib.rs:1569`, `crates/chunkstore-grpc/src/server.rs:232`, `crates/custodian/src/gc.rs:1208`). |
| T1 Structure | PASS | Transport remains behind the existing trait seam, filesystem continuity state belongs to each store instance, and the fan-out explicitly refuses unsupported pagination (`crates/chunkstore-fs/src/lib.rs:62`, `crates/chunkstore-grpc/src/server.rs:42`, `crates/chunkstore-grpc/src/fanout.rs:120`). |
| T2 Shape | PASS | Additive request/response fields preserve the old unary interpretation; shared cursor conversion and client page validation avoid divergent contracts, with living architecture updated alongside the API (`crates/proto/proto/wyrd/v0/chunk.proto:82`, `crates/chunkstore-grpc/src/conv.rs:58`, `crates/chunkstore-grpc/src/client.rs:234`, `docs/design/architecture/05-building-block-view.md:199`). |
| T3 Runtime | FAIL | Client budgets do not bound a blocking worker stuck opening an invalid root type; the new ordinary file open leaves a runtime-liveness regression despite bounded page count and retries; see finding 2 (`crates/chunkstore-fs/src/lib.rs:633`, `crates/chunkstore-fs/src/lib.rs:252`). |
| T4 Contribution | NEEDS-HUMAN | File and link the excluded caller-memory follow-up — the latest sign-off explicitly assigns this to the human, and the risk remains documented without a dedicated tracker; path-based prior-art clearance is independently complete (`brief.md:172`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:3`, `review-prior-art.log:6`, `review-scope.log:1`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Ensure an invalid root fails promptly before blocking I/O can outlive cancellation — the current directory-open choice leaves a worker and shutdown hazard; use directory-only open semantics and regression coverage for prompt rejection (`crates/chunkstore-fs/src/lib.rs:633`, `crates/chunkstore-fs/src/lib.rs:252`; finding 2). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the verified large-listing behavior is sufficient for the intended fleet — real-disk scale remains deferred to #1364, the deployed budget is five minutes, and caller-memory risk requires the human-owned follow-up (`docs/design/architecture/05-building-block-view.md:200`, `docs/design/architecture/05-building-block-view.md:203`, `docs/design/architecture/05-building-block-view.md:211`, `brief.md:172`). |

Two source-grounded implementation concerns remain. They match the two findings in the frozen batch review (`gate-logs/T4-batch-review.log:13`); they are not additional independently executed reproductions.

1. **The default page method accepts an incarnation it never issued.** Its documented cursors use incarnation zero, but filtering consults only the fragment position and never checks the supplied incarnation (`crates/traits/src/lib.rs:1562`, `crates/traits/src/lib.rs:1570`, `crates/traits/src/lib.rs:1578`). The service echoes the supplied cursor unchanged (`crates/chunkstore-grpc/src/server.rs:232`), so the client's echo check cannot establish that this backend accepted the cursor's store identity (`crates/chunkstore-grpc/src/client.rs:240`). A continuation reaching a replacement service that uses the default can therefore complete successfully against different contents. Reject foreign incarnations with the continuation error semantics promised by the wire contract, and cover that rejection in the default-method/service tests. The production filesystem override already validates its own incarnation; this finding concerns the generic default.

2. **Opening the listing root lacks directory-only semantics.** `ListedRoot::open` uses ordinary `File::open` before checking metadata (`crates/chunkstore-fs/src/lib.rs:633`). A non-directory root such as a named pipe can block that open indefinitely. On the deployed Tokio path this work runs in `spawn_blocking` (`crates/chunkstore-fs/src/lib.rs:252`), which a request or client timeout does not stop. Use an atomic directory-only open that promptly rejects invalid root types; a preceding path check alone would leave a race. This is a new liveness regression in opening the root, distinct from the explicitly deferred cost of enumerating a large directory.

The earlier three carry-forward defects have targeted passing coverage: directory-handle traversal survives an away-and-back root replacement, persistent replacement retains transient error classification, and direct gRPC page calls preserve store continuity (`crates/chunkstore-fs/tests/conformance.rs:456`, `crates/chunkstore-fs/tests/conformance.rs:490`, `crates/chunkstore-grpc/src/client.rs:928`; `review-focused.log:61`, `review-focused.log:63`, `review-focused.log:99`). No eager capability probe or load-time symptom guard was added. The #1364 deferral remains settled; no caller-memory cap is requested.

The evidence distinguishes executed checks from frozen results and checks still owed:

- **C4-verify — PASS, independently reproduced.** The same binding test compiled on both trees; the pre-fix run exited 101 with the expected oversized-message error, and the restored patch exited zero with three passing tests (`review-rerun-status.log:1`, `review-red.log:187`, `review-green.log:17`). The target remains the supplied patch, and reverse-application checking succeeds (`review-patch-check.log:1`).
- **C4-diff-cov — PASS from the frozen log, not independently remeasured.** The instance-scoped wrapper is outside this review sandbox. Its captured output reports 222/264 instrumentable changed lines executed (84.1%, floor 80%), with 935 other changed lines explicitly unscored; this is not 84.1% coverage of all changed code (`gate-logs/C4-diff-cov.log:431`, `gate-logs/C4-diff-cov.log:486`).
- **T4-batch-review — FAIL, source-grounded.** The frozen review reports two findings and no recorded rejection. They are the two findings above, routed through C5/T5 rather than multiplied into new concerns (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A at Check.** `pr-description.md` is absent by design; the substantive artifact audit must rerun at publish. This creates no missing-evidence human action (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A for this round; still pending.** The matrix schedules mutation analysis for the settled round and supplies no executed result. No mutant-survival claim is made (`check-gates.json:70`).

Prior-art clearance was independently checked by the proto, gRPC-source, and filesystem-source paths on merged `main` history, and by comparing every changed-file list from all 28 closed/unmerged search results against the patch's 15 paths. None supplies or rejects this pagination change (`review-prior-art.log:3`, `review-prior-art.log:6`). The memory-tracker search found no dedicated follow-up; #262 concerns metadata-directory buffering and #1364 concerns disk enumeration time, so neither closes the human-owned action (`review-scope.log:1`). No `INTEGRATION.md` was present in the supplied target, so no additional §4 checklist was available to apply.

**The independent CI limitation is snapshot metadata, not a patch regression.** `cargo xtask ci` ran the real formatting, documentation lint/render, workspace clippy/build, dependency-use, conformance, statics and deployment checks. The snapshot's index has no `.github/advisory-db` gitlink even though `.gitmodules` still declares it. Consequently the existing index-pin test failed and the advisory audit could not run (`review-ci.log:5354`, `review-ci.log:5372`, `xtask/tests/advisory_db.rs:65`). The patch does not touch that metadata. The frozen original-worktree log does show all three dependency-wall invocations succeeding (`gate-logs/C4-ci.log:5910`, `gate-logs/C4-ci.log:5929`, `gate-logs/C4-ci.log:5932`); its final CI verdict is green (`gate-logs/C4-ci.log:6661`). This is explicitly not an independently green full-CI claim or a C4 patch-defect finding.

**host-tikv — PASS, independently reproduced.** Both requested feature compilations completed using the actual toolchain, with `WYRD_TIKV_TOOLCHAIN=1`; the server's `tikv,etcd` selection arms passed too (`review-tikv-status.log:1`, `review-tikv.log:204`). All review builds and temporary files were confined to this leaf directory. The supplied source patch was not edited.

**Seeded runtime verification — PASS.** Both added listing properties passed independently with `--cfg madsim` and `MADSIM_TEST_NUM=50` (`review-execution.log:12`, `review-dst-listing.log:8`). They exercise the real client/service and filesystem adapter, require the concurrent add/delete window, and assert a later failure's classification and preceding successful pieces (`crates/dst/tests/network.rs:2343`, `crates/dst/tests/network.rs:2553`, `crates/dst/tests/network.rs:2601`). The full CI simulator run also completed, including all 16 network tests (`review-ci.log:6060`). Full CI exited 1 solely for the index-pin test and advisory-pin step described above (`review-ci.log:6101`); neither is attributed to this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1327 (advisory)

**Verdict: the main fix stands.** I could not refute the red→green proof or the "complete or an error" rule for a listing that has started. Two small implementation defects are real; both are the T4 gate's blocking findings, and I reproduced each. Two further points need a human decision.

## Findings

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1570`: **the default `list_fragments_page` accepts a cursor it can never have issued.** It hands out only incarnation 0 but never looks at `after.incarnation`. Reproduced over a real connection: a store using the default body and holding only chunk 9, asked with `after = (chunk 5, incarnation 0xDEAD)`, answered `Ok([chunk 9], next: None)`. The client takes that as the end of the listing. This breaks rule 4 of the method's own contract (`:1550`) and the refusal promised in `crates/proto/proto/wyrd/v0/chunk.proto:101`. No production D server hits it today: the only stores outside tests are `FsChunkStore`, `GrpcChunkStore` and `FanoutChunkStore`, and all three override the method. Fix: return an error when `after` carries a nonzero incarnation, with a test.
- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:633`: **`File::open(root)` hangs if the root path has become a FIFO.** Reproduced: `list_fragments` had not returned after 5 s. The base code called `read_dir` on the root, which fails at once with `NotADirectory`, so this is a regression. Each such listing leaves a blocking-pool thread stuck, and the request timeout does not free it. The trigger is contrived (someone must replace the root by hand), so severity is low. A std-only fix: open `root.join(".")`, which I checked returns `NotADirectory` immediately on a FIFO.
- NEEDS-HUMAN [human] — `crates/chunkstore-fs/src/lib.rs:694`: **a root that is missing when a listing starts is still a complete, empty `Ok`.** The comment calls this "a never-written store", but `open` always creates the root (`:80`), so here a missing root means it disappeared after the store was opened. GC then sees no fragments on that server and can sweep its marks. That is the harm this patch prevents once a listing is under way. While I swapped the root back and forth, 7,208 listings came back empty and complete although the store held 40 or 60 fragments before and after. The answer is **not new**: the base gives it too, and an existing test requires it (`:886`). The brief asks for a missing-root test without saying what the answer should be. Decide whether it should be an error, here or in a follow-up issue.
- NEEDS-HUMAN [human] — `crates/chunkstore-grpc/src/client.rs:210`: **the five-minute budget is per listing, and one custodian pass can take many listings.** `crates/custodian/src/retirement.rs:207-213` allows up to 78 fleet listings a pass. The 10 s client timeout used to limit each to 10 s per server, about 13 minutes in all. The new limit is 5 minutes per server, about 6.5 hours in all, and a stop request is only looked at between passes. This needs records that are retired by chunk id, plus a D server that is slow or hostile, so it is a rare worst case. It comes from reading the code; I did not run it. The comment at `client.rs:206-209` and the threat-model row (`docs/design/architecture/14-threat-model.md:115`) describe only one listing. Decide whether to accept and document this, or to open an issue for a per-pass limit; changing the custodian callers is out of scope here.

## What I tried and could not refute

- **Red→green.** Re-run in a separate clone. Without the fix, the 400,000-id test fails with `decoded message length too large: found 9511110 bytes`; with it, all 3 tests pass. The second red test, `a_listing_that_fails_part_way…`, is red on the base only because the base makes no second call. It is not evidence of a short `Ok` there, and the brief does not require it to be red.
- **The production path.** The binding test uses an in-memory store with the default body, so it does not exercise `FsChunkStore`. I listed a real `FsChunkStore` of 180,000 one-fragment chunks over gRPC with the custodian's 10 s timeout: every id came back, in 1.4 s, and no piece took more than 0.5 s. That was a warm cache on NVMe and says nothing about a cold or slow disk (#1364).
- **Mixing two roots.** With a thread swapping two roots every 300 µs for 15 s, no completed listing mixed them: 15,364 were whole, 7,208 were the empty case above, and 36,841 were errors.
- **Whether the new tests bind to the fix.** I undid five pieces one at a time: reading through the held directory, checking the root before returning the walk's error, checking the root after the walk, the random incarnation, and the client's `list_fragments_page` override. Each turned at least one new test red. This is not a substitute for the C5 mutation sweep, which is still pending.
- **Callers that might rely on a short listing.** GC's sweep only deletes marks already old enough when the pass began (`crates/custodian/src/gc.rs:1139`), so a listing that takes minutes does not make it unsafe.
- **Seeded simulation.** Both legs of property 10 ran and passed in `gate-logs/C4-ci.log:6606` and `:6608`. I did not re-run them.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1570`: The default pager ignores `after.incarnation` even though it issues only incarnation 0. If an endpoint changes from an incarnation-aware backend to one using this default, a continuation from the previous store can return an empty, terminal `Ok`. The service echoes the supplied cursor (`crates/chunkstore-grpc/src/server.rs:232`), so the client's echo check accepts it and reports a truncated listing as complete. Reject nonzero incarnations before listing, with a regression covering a foreign cursor whose remaining range is empty. This confirms the corresponding frozen batch-review finding.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:633`: The new root-handle acquisition uses ordinary `File::open`, which can block indefinitely when the root path names a FIFO without a writer. Previously, `read_dir` required a directory and rejected that path. This open runs inside `spawn_blocking` (`crates/chunkstore-fs/src/lib.rs:252`); timing out the RPC does not stop the worker, so it remains stuck and can prevent runtime shutdown. Acquire the handle with directory-only open semantics so an invalid root fails promptly. This confirms the corresponding frozen batch-review finding.

No additional reuse, simplification, or efficiency findings. Review used the target source and frozen gate evidence; tests were not rerun. Frozen CI and red/green verification passed; the batch review reports the two defects above.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: bulk fragments and GC orphan-ledger metadata (§14.1); filesystem storage → D server and D server → custodian (§14.2), including maintenance availability (§14.4).

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1569`: the default paging method ignores `after.incarnation`, although its own cursors carry only incarnation 0. A service using this default can accept a continuation from a different backend and return a short, successful listing. The service echoes the supplied cursor (`crates/chunkstore-grpc/src/server.rs:232`), satisfying the client's continuation check without establishing storage continuity. GC can then discard eligible orphan marks for omitted positions (`crates/custodian/src/gc.rs:1208`). Reject foreign incarnations before reading; add an abuse-case test requiring a nonzero incarnation to fail even when the default-backed store is empty. This affects services using the default; the filesystem override validates incarnation. **§14.5 Premature GC** (orphan-ledger discipline); **§14.7 Endless or short fragment listing**.
- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:633`: the new root-handle acquisition uses unrestricted `File::open` before establishing that the root is a directory. A root replaced by a FIFO without a writer can block indefinitely. The operation runs in `spawn_blocking` (`crates/chunkstore-fs/src/lib.rs:252`), so timing out the RPC does not stop that worker; repeated listings can accumulate stuck workers and obstruct shutdown. Require directory-only opening, and add a regression asserting that a non-directory root fails promptly without leaving blocking work behind. This requires local storage-path control or corruption, not merely a fragment-list request. **§14.4 Denial of service**, storage boundary; **§14.6 Abuse-case tests**.

Both cases also appear in the frozen T4 batch-review evidence. Review was read-only; no builds or tests were run. Frozen CI reports the existing listing abuse cases and seeded network properties passing. Whole-listing memory growth is already accepted in §14.8 and is not raised again. No additional authentication, confidentiality, unsafe-code, or supply-chain weakening found.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover; but the rebuild cap \(max\_auto\_iters\) is spent.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched multi-pass review is red: 2 blocking findings, 0 recorded-rejected. | — | T4 batched multi-pass rubric review \(T4-batch-review\) |
| IMPL | P1 | The default \`ChunkStore::list\_fragments\_page\` ignores \`after.incarnation\` and issues only incarnation 0, so it accepts a foreign continuation and can return a short, terminal \`Ok\`. | crates/traits/src/lib.rs:1570 | T4-batch-review; check-review \(C5\); advisory adversary, code-review and security reviews |
| IMPL | P2 | The root handle is acquired with plain \`File::open\(root\)\`, which blocks indefinitely if the root path has become a FIFO, stranding a \`spawn\_blocking\` worker that the request timeout cannot free. | crates/chunkstore-fs/src/lib.rs:633 | T4-batch-review; check-review \(T3 FAIL, T5\); advisory adversary, code-review and security reviews |
| HUMAN | P2 | The follow-up tracker issue for whole-listing caller memory is still not filed or linked; the threat model names no tracker for a cap the patch removes. | docs/design/architecture/14-threat-model.md:178 | check-review \(T4 Contribution\); deferred human findings from iterations 2–6 |
| HUMAN | P2 | A store root that is missing when a listing starts still returns a complete, empty \`Ok\`, which GC trusts and may then sweep that server's marks. | crates/chunkstore-fs/src/lib.rs:694 | advisory adversary |
| HUMAN | P2 | The five-minute budget applies per listing, not per pass, and it is fixed in the deployed custodian, so a slow or hostile D server can hold up GC and repair far longer than before. | crates/chunkstore-grpc/src/client.rs:210 | advisory adversary; deferred human findings \(budget per listing, listing holds up repair, fixed budget\) |
| HUMAN | P3 | Deferred findings say one failed piece discards the whole listing; retry-on-shed now covers \`RESOURCE\_EXHAUSTED\`, but other transient errors still abort the call. | crates/chunkstore-grpc/src/client.rs:315 | deferred human findings \(earlier rounds\) |

Notes: Success criterion met: - The 400,000-id binding test was independently reproduced red→green, with all 3 tests passing. - C4-ci is green, and both seeded DST legs pass at 50 seeds. - The three iteration-6 sign-off defects are fixed and covered by tests. Only two small IMPL defects remain, and they are the whole cause of the red T4 gate. Three deferred human findings about the brief \(overstated fleet-wide impact, the liveness promise, missing DST coverage\) look stale: the current brief already addresses each, so I left them out. The deferred C5 item about accepting before the mutation audit tracks the pending C5-mutants gate, so it is not listed either. The builder chose \`/proc/self/fd\` over \`rustix\` to avoid adding shipped dependencies, so listing now needs Linux with /proc mounted. Behaviour under a real mount or lazy unmount was not verified. This is round 6 with 5 auto-iterations and a 133 KB patch, so watch the size backstop.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Reject continuations belonging to another store in the trait default — ignoring the incarnation can certify an incomplete mixed-store listing, undermining GC's absence evidence; see finding 1 (`crates/traits/src/lib.rs:1569`, `crates/chunkstore-grpc/src/server.rs:232`, `crates/custodian/src/gc.rs:1208`).
- [x] T4 Contribution — File and link the excluded caller-memory follow-up — the latest sign-off explicitly assigns this to the human, and the risk remains documented without a dedicated tracker; path-based prior-art clearance is independently complete (`brief.md:172`, `docs/design/architecture/14-threat-model.md:178`, `review-prior-art.log:3`, `review-prior-art.log:6`, `review-scope.log:1`).
- [x] T5 Judgment — Ensure an invalid root fails promptly before blocking I/O can outlive cancellation — the current directory-open choice leaves a worker and shutdown hazard; use directory-only open semantics and regression coverage for prompt rejection (`crates/chunkstore-fs/src/lib.rs:633`, `crates/chunkstore-fs/src/lib.rs:252`; finding 2).
- [x] Validation — fitness-to-purpose — Decide whether the verified large-listing behavior is sufficient for the intended fleet — real-disk scale remains deferred to #1364, the deployed budget is five minutes, and caller-memory risk requires the human-owned follow-up (`docs/design/architecture/05-building-block-view.md:200`, `docs/design/architecture/05-building-block-view.md:203`, `docs/design/architecture/05-building-block-view.md:211`, `brief.md:172`).
- [x] `crates/traits/src/lib.rs:1570`: **the default `list_fragments_page` accepts a cursor it can never have issued.** It hands out only incarnation 0 but never looks at `after.incarnation`. Reproduced over a real connection: a store using the default body and holding only chunk 9, asked with `after = (chunk 5, incarnation 0xDEAD)`, answered `Ok([chunk 9], next: None)`. The client takes that as the end of the listing. This breaks rule 4 of the method's own contract (`:1550`) and the refusal promised in `crates/proto/proto/wyrd/v0/chunk.proto:101`. No production D server hits it today: the only stores outside tests are `FsChunkStore`, `GrpcChunkStore` and `FanoutChunkStore`, and all three override the method. Fix: return an error when `after` carries a nonzero incarnation, with a test.
- [x] `crates/chunkstore-fs/src/lib.rs:633`: **`File::open(root)` hangs if the root path has become a FIFO.** Reproduced: `list_fragments` had not returned after 5 s. The base code called `read_dir` on the root, which fails at once with `NotADirectory`, so this is a regression. Each such listing leaves a blocking-pool thread stuck, and the request timeout does not free it. The trigger is contrived (someone must replace the root by hand), so severity is low. A std-only fix: open `root.join(".")`, which I checked returns `NotADirectory` immediately on a FIFO.
- [x] `crates/chunkstore-fs/src/lib.rs:694`: **a root that is missing when a listing starts is still a complete, empty `Ok`.** The comment calls this "a never-written store", but `open` always creates the root (`:80`), so here a missing root means it disappeared after the store was opened. GC then sees no fragments on that server and can sweep its marks. That is the harm this patch prevents once a listing is under way. While I swapped the root back and forth, 7,208 listings came back empty and complete although the store held 40 or 60 fragments before and after. The answer is **not new**: the base gives it too, and an existing test requires it (`:886`). The brief asks for a missing-root test without saying what the answer should be. Decide whether it should be an error, here or in a follow-up issue.
- [x] `crates/chunkstore-grpc/src/client.rs:210`: **the five-minute budget is per listing, and one custodian pass can take many listings.** `crates/custodian/src/retirement.rs:207-213` allows up to 78 fleet listings a pass. The 10 s client timeout used to limit each to 10 s per server, about 13 minutes in all. The new limit is 5 minutes per server, about 6.5 hours in all, and a stop request is only looked at between passes. This needs records that are retired by chunk id, plus a D server that is slow or hostile, so it is a rare worst case. It comes from reading the code; I did not run it. The comment at `client.rs:206-209` and the threat-model row (`docs/design/architecture/14-threat-model.md:115`) describe only one listing. Decide whether to accept and document this, or to open an issue for a per-pass limit; changing the custodian callers is out of scope here.
- [x] `crates/traits/src/lib.rs:1570`: The default pager ignores `after.incarnation` even though it issues only incarnation 0. If an endpoint changes from an incarnation-aware backend to one using this default, a continuation from the previous store can return an empty, terminal `Ok`. The service echoes the supplied cursor (`crates/chunkstore-grpc/src/server.rs:232`), so the client's echo check accepts it and reports a truncated listing as complete. Reject nonzero incarnations before listing, with a regression covering a foreign cursor whose remaining range is empty. This confirms the corresponding frozen batch-review finding.
- [x] `crates/chunkstore-fs/src/lib.rs:633`: The new root-handle acquisition uses ordinary `File::open`, which can block indefinitely when the root path names a FIFO without a writer. Previously, `read_dir` required a directory and rejected that path. This open runs inside `spawn_blocking` (`crates/chunkstore-fs/src/lib.rs:252`); timing out the RPC does not stop the worker, so it remains stuck and can prevent runtime shutdown. Acquire the handle with directory-only open semantics so an invalid root fails promptly. This confirms the corresponding frozen batch-review finding.
- [x] `crates/traits/src/lib.rs:1569`: the default paging method ignores `after.incarnation`, although its own cursors carry only incarnation 0. A service using this default can accept a continuation from a different backend and return a short, successful listing. The service echoes the supplied cursor (`crates/chunkstore-grpc/src/server.rs:232`), satisfying the client's continuation check without establishing storage continuity. GC can then discard eligible orphan marks for omitted positions (`crates/custodian/src/gc.rs:1208`). Reject foreign incarnations before reading; add an abuse-case test requiring a nonzero incarnation to fail even when the default-backed store is empty. This affects services using the default; the filesystem override validates incarnation. **§14.5 Premature GC** (orphan-ledger discipline); **§14.7 Endless or short fragment listing**.
- [x] `crates/chunkstore-fs/src/lib.rs:633`: the new root-handle acquisition uses unrestricted `File::open` before establishing that the root is a directory. A root replaced by a FIFO without a writer can block indefinitely. The operation runs in `spawn_blocking` (`crates/chunkstore-fs/src/lib.rs:252`), so timing out the RPC does not stop that worker; repeated listings can accumulate stuck workers and obstruct shutdown. Require directory-only opening, and add a regression asserting that a non-directory root fails promptly without leaving blocking work behind. This requires local storage-path control or corruption, not merely a fragment-list request. **§14.4 Denial of service**, storage boundary; **§14.6 Abuse-case tests**.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1327/review-
- [x] **The fleet-wide impact is overstated.** `brief.md:7-16` says GC “stops for the whole fleet” and “Nothing is reclaimed after that,” repeating the tracker’s impact claim. At the target, `crates/custodian/src/gc.rs:828-836` lists and judges each server before moving to the next; `:1009` deletes eligible expired-lease fragments immediately, and `:924-925` flushes reclaim batches during that walk. The error path explicitly preserves completed work (`:664-669`: “it costs the pass its remaining work”). A small server preceding an oversized server can therefore still reclaim bytes. Revise the defect to distinguish failure to complete a pass from zero fleet-wide reclamation; the unary-message root cause remains supported.
- [x] **The liveness promise exceeds the permitted filesystem work.** `brief.md:33-34` promises that fragment count never decides whether maintenance can list a server, but `:56-61` permits rereading all root directory names for every piece. The target has one directory per chunk (`crates/chunkstore-fs/src/lib.rs:91-94`), so that allowance still permits O(C) root enumeration per page and O(C × P) over P pages. Requests remain subject to the 10-second client timeout (`crates/server/src/cli/custodian_role.rs:10`) and 30-second server timeout (`crates/server/src/dserver.rs:73,1200`). The in-memory criterion (`brief.md:26-30`) cannot establish filesystem progress under those limits. Narrow the invariant to removal of the fixed wire-message ceiling and acknowledge the remaining enumeration cost, or specify an actual filesystem work bound and its verification if the stronger guarantee is intended.
- [x] **The validation plan omits required simulation coverage for the new concurrent walk.** `brief.md:67-68` requires only that the generated stubs build under `--cfg madsim`; `:82-85` places mutation-between-pieces tests in filesystem conformance/unit tests. Target `AGENTS.md:203-205` requires seeded DST coverage for a new concurrent path. The cited filesystem conformance suite uses ordinary `#[test]`/`pollster::block_on` (`crates/chunkstore-fs/tests/conformance.rs:7,48-50`), while the network DST suite explicitly requires a separate simulator run (`crates/dst/tests/network.rs:30-38`). Add a seeded scenario that actually crosses listing-page boundaries during mutation and a later-page failure, asserting stable-fragment completeness and whole-call failure; name its execution command in the brief. Stub compilation alone cannot verify those semantics.
- [x] C5 Causal adequacy — Decide whether to accept causal adequacy before the settled-round mutation audit — direct red→green supports removal of the message-size cause, but `C5-mutants` is pending with no log and its instance-scoped wrapper is absent; mutant resistance is unassessed (`check-gates.json:69`, `crates/chunkstore-grpc/src/server.rs:209`).
- [x] **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
- [x] **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
- [x] **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- [x] **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
- [x] **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.
- [x] `docs/design/architecture/14-threat-model.md:217-222`: the memory held for one listing is deferred without a tracking issue. The text says only that "#1327 left it out of its scope". The iteration 2 carry-forward asked for a follow-up issue, and the rubric settles a deferral by "tracked in #N". Someone needs to open or name that issue. I am not disputing the deferral, which the brief makes.
- [x] `crates/chunkstore-grpc/src/client.rs:228-245`, `:365`: **a compromised D server can now exhaust the custodian's memory well inside the five-minute budget.**
- [x] `crates/chunkstore-grpc/src/client.rs:207`, `crates/server/src/cli/connector.rs:17`: **the five-minute budget is fixed in the deployed custodian, and it lets one D server hold up repair for longer.**
- [x] external dependency: a tracker issue for the memory a fragment listing takes — the sign-off finding from iterations 2 and 3 asks for a link to it, and none exists; filing one is not mine to do. Nothing in the build or the tests waits on it. Draft text and the doc line to change are under "Carry-forward".
- [x] `docs/design/architecture/14-threat-model.md:178`: **the follow-up issue for listing memory is still not linked.** Iterations 2, 3 and 4 were each sent back partly for this. The text now says the bound "is not done yet" and names no tracker, and I found none cited elsewhere in the tree. The patch removes a cap of about 175,000 ids and leaves none, so someone has to open or name the issue, or accept the risk explicitly. The builder cannot settle this by iterating.
- [x] external dependency: a tracker issue for the memory a fragment listing takes — sign-off has asked for a link to it since iteration 2, and a search of the public tracker on 2026-12-28 found none. Nothing in the build or the tests waits on it. Draft text is under "The missing issue".

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue to file: the default `list_fragments_page` accepts a cursor from another store (`crates/traits/src/lib.rs:1570`), and `File::open(root)` hangs if the store root is a FIFO (`crates/chunkstore-fs/src/lib.rs:633`).
- Follow-up issue to file: a custodian pass holds a D server's whole fragment listing in memory (draft: `iteration-v6/build-notes.md`, "The missing issue"; link it at `14-threat-model.md:178`).
- Follow-up issue to file: the five-minute listing budget is per listing, not per custodian pass (up to 78 fleet listings a pass).
- Follow-up issue to file: a store root that is missing when a listing starts is a complete, empty `Ok` (`crates/chunkstore-fs/src/lib.rs:694`).
