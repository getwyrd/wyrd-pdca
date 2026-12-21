# Result — issue 1246 / name-resolution-holds-its-binding

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a name is resolved to an inode id in one read, and the id is then used in later
  reads with no check that the name still binds it. If the name is deleted and its id re-issued
  anywhere in that sequence, an overwrite commits over another object, and a GET or HEAD serves
  another object's bytes or metadata under the old name (a data leak).
  - **Flat overwrite:** `crates/server/src/lib.rs:368-374` resolves, reads the record, and
    commits requiring only that record's bytes (`write::commit_overwrite` →
    `crates/core/src/metadata/ops.rs:532-535`). The dirent is not in the batch.
  - **Reads:** `read::read_path` (`crates/core/src/read.rs:625-634`) sits behind the gateway's
    whole-object GET (`lib.rs:471`) and `cluster_store_get` (`cli/store.rs:428`).
    `read::committed_inode` (`read.rs:578-593`) sits behind the streamed GET, ranged GET and HEAD
    (`lib.rs:647`, `:743`, `:855`). The gateway then calls the chunk-map resolver with
    `inode_key(inode_id)` (`lib.rs:660`, `:753`).
  - **Resolver restart:** when a generation is retired mid-resolve, the resolver restarts by
    inode key alone (`crates/core/src/metadata/resolve.rs:466`; `resolve_current_chunk_map`
    `:605-640`). Round 1 pinned only the first read, and this restart escaped it (round-1 review
    finding 1).

  The staged supersede flip already pins the dirent with the record
  (`crates/core/src/staged_publication.rs:1062-1064`). That is the model.
- Success criterion: the NEW file `crates/server/tests/name_binding_across_id_reuse.rs`
  passes, in-process (redb, `FsChunkStore`, `MemCoordination`, Tokio test). Reuse is set up by
  writing the second object at the deleted id **directly** with
  `wyrd_core::write::write_new_object` (it takes `inode_id`, `crates/core/src/write.rs:385-397`),
  not through the allocator. That way the test means the same before and after child-3.
  **Addressing.** Every gateway verb takes a `<container>/<name>` key and first reads the
  container record (`container_exists`, `crates/server/src/lib.rs:430-438`, called at `:646`,
  `:742`, `:854`; a key with no `/`, or with no container record, answers `NoSuchContainer`
  before any dirent read). So each leg first creates container `bkt` through the gateway
  (`ObjectGateway::create_container`, `lib.rs:1032`), and the objects are `bkt/a` and `bkt/x`,
  bound at `dirent_key(ROOT, "bkt/a")` and `dirent_key(ROOT, "bkt/x")`. Below, "`a`" and "`x`"
  are short for those keys. `cluster_store_get` takes the same key (it has no container check).
  **Fixture vs behaviour.** Each leg first establishes its fixture and checks it before arming
  the hook: the container exists, `a` reads back its own bytes, and every raw fixture commit
  answers `Committed`. A fixture step that fails panics with a message starting `fixture:`, so a
  setup failure can never be read as the behaviour under test. Each leg runs the operation
  through a `MetadataStore` wrapper (around redb) with a one-shot hook that acts on the inner
  store **before answering** the read it is armed on. Every leg asserts its hook fired, so a hook
  that is never reached fails the leg instead of passing it. In every leg, the operation either
  acts on an object that name `a` bound when it read it, whole, or answers not-found / conflict /
  an error. It never acts on another name's object:
  - **(A) Flat overwrite.** Armed on the first `get` of `inode_key(N)` that follows a `get` of
    `dirent_key(ROOT, "bkt/a")`: unlink `a`, write `x` (bytes `X`) at N. Then
    `put_object("bkt/a", C)` runs. Afterwards `x` reads back `X` with its record unchanged; `a`'s
    PUT either fails or commits, and if it commits, `a` reads back `C`.
  - **(B) Whole-object GET** (`Gateway::get_object` → `read::read_path`, `lib.rs:471`; and
    `cluster_store_get`): same hook. Never returns `X` under `a`.
  - **(C) Streamed GET, ranged GET, HEAD** (through the `ObjectGateway` trait): same hook, re-armed
    per verb. Never answer with `x`'s bytes, size or ETag for `a`.
  - **(D) Segmented resolver restart.** `a` (id N) is segmented, built the way
    `segmented_object_read.rs:63-136` builds one: `write_flat`, then `reshape_into_segments`
    (a raw batch). The hook is armed on the resolver's read of `a`'s `seg:` range (group G_a),
    i.e. **after** the name was resolved and the root read, so a check placed only before
    resolution does not pass this leg. Before answering, it changes the inner store with **raw
    `WriteBatch` commits, not the public `unlink`**: public `unlink` judges retirement before it
    commits and cannot remove a segmented object this way
    (`crates/core/src/metadata/ops.rs:194-213`, `retirement.rs:265-269`, `:365-373`). One raw
    batch deletes `dirent_key(ROOT, "bkt/a")`, puts a segmented root for `x` at `inode_key(N)`
    under a different group G_x with its `seg:` rows and fragments, and puts
    `dirent_key(ROOT, "bkt/x")` → N. (`a`'s own `seg:` rows may stay: the resolver re-reads the
    root after a complete segment read too, `resolve.rs:378-379`.) Each raw commit must answer
    `Committed` (`fixture:`).
    **What proves the restart path ran.** Reading `inode_key(N)` again after the `seg:` read is
    **not** enough: `root_dropped` reads that key to classify the anomaly
    (`resolve.rs:136-147`) before, and apart from, the restart (`:605-610`). The evidence is:
    (1) the wrapper sees a read of `inode_key(N)` after G_a's `seg:` read that answers `x`'s root
    (group G_x), so the resolver reached the "superseded" decision, where the base restarts; and
    (2) on the base, the leg's RED is `x`'s bytes served under `a`, which only the restart can
    produce (the first pass reads G_a only). Name both in `build-notes.md`.
    **Outcome with the fix.** The GET of `a` (streamed and ranged) never serves `x`'s bytes or
    framing. It passes only with not-found (`Ok(None)`, the gateway's `NoSuchKey`) or with the
    fix's own typed error for a binding that moved, named in `build-notes.md`. Any other error
    (a decode error, a `fixture:` panic, `MapResolutionUnstable`) fails the leg.
  - **(D′) Control: a restart for a name that still binds its id.** Same `a` and same hook, but
    the raw batch replaces `a`'s root at N with a **new segmented generation of `a` itself**
    (new group G_a2, new bytes `A2`) and leaves `dirent_key(ROOT, "bkt/a")` untouched: an
    overwrite, not a delete. The streamed and ranged GET of `a` must serve `A2` with its framing,
    and the wrapper must see a `seg:` range read of G_a2: that read happens only inside the
    restart, so it proves the restart ran directly. This leg is green on the base too; it is
    there so a fix that refuses every restart (and so breaks decision 7(h): an overwrite met
    mid-resolve is served, not reported missing) fails.
  - **(E) Id re-issued twice inside one lookup.** Armed on the first `get` of `inode_key(N)`
    after the dirent read, and acting on both sides of it: before the inner read, unlink `a` and
    write `x` at N; perform the inner read (it returns `x`'s record); then unlink `x` and write a
    new `a` (bytes `A2`) at N; then return `x`'s record. Any later dirent re-read now sees
    `a → N`, byte-equal to the first. HEAD and GET of `a` never answer with `x`'s bytes, size or
    ETag; an answer of new-`a` (`A2`, with new-`a`'s size and ETag together) is correct. This is
    the leg that makes a dirent byte compare alone fail (round-1 finding: that path was never
    executed by any test).
  - **(F) A binding that never settles.** A hook that re-issues N on every record read. The
    lookup ends in bounded time with not-found or an error, never with `x`'s data.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the flat overwrite pins the dirent in its commit batch (the way
  `staged_publication.rs:1062-1064` does). `read_path`/`read_object`, `committed_inode`, HEAD and
  the streamed and ranged GET get their generation from the one core lookup. The resolver's
  restart after a mid-resolve retirement keeps the name binding. A dirent byte compare alone is
  not enough, per (E). The ListObjects site (`lib.rs:1145`) gets `// deferred: #1244`.
  / out of scope: the allocator (child-3), the CLI minter (child-1), ListObjects itself (#1244),
  the custodian's inode-keyed resolves, chunk reading and streaming, recovery.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If holding the binding across the restart cannot be done
  without either, stop, say so in `build-notes.md`, and return to Plan.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (30 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.6% — 322 of 330 instrumentable changed lines executed (floor 80%); 330 of 702 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1246: keep name-addressed GET/HEAD and flat PUT bound to the correct object across inode-id reuse, including segmented resolver restarts.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The isolation outcome is falsifiable, legitimate-overwrite controls prevent blanket refusal, and the schema/write-phase STOP boundary is explicit (`brief.md:28`, `brief.md:81`, `brief.md:129`). |
| C2 Reproduction (red pre-fix) | PASS | Independent Rust 1.96.0 execution with production changes stashed yields 25 assertion failures and 5 passing controls, establishing behavioral failure rather than a fixture or compilation failure (`reviewer-red.log:489`). |
| C3 Change | PASS | The patch respects the persistence and publication boundaries; added simulation and ownership coverage answer the carry-forward requirements, and living docs state the remaining scope limits (`crates/core/src/write.rs:367`, `brief.md:162`, `docs/design/architecture/06-runtime-view.md:31`). |
| C4 Verification (red→green) | PASS | Restoring the production patch makes all 30 focused tests pass independently; ownership, seeded concurrency, and local scanners pass, while the frozen full CI log reaches its successful conclusion (`reviewer-green-pinned.log:39`, `reviewer-checks.log:2`, `gate-logs/C4-ci.log:5937`). |
| C5 Causal adequacy | PASS | The read/commit binding boundary addresses reuse, repeated empty roots, and foreign-error attribution while preserving valid empty objects and overwrite restarts; no capability probe masks a load-time cause (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:931`, `crates/core/src/metadata/ops.rs:576`, `reviewer-green-pinned.log:39`). |
| T1 Structure | PASS | GET and HEAD share one core binding decision, preventing divergent restart semantics across gateway verbs while preserving the deliberately inode-addressed maintenance interface (`crates/core/src/metadata/resolve.rs:899`, `crates/core/src/read.rs:619`, `crates/server/src/lib.rs:684`, `crates/server/src/lib.rs:873`). |
| T2 Shape | PASS | The shared owned-resolution step preserves chunk-list ownership, and the regression observes the actual decoded buffers before production resolution uses them; all five ownership checks pass (`crates/core/src/metadata/named_resolution.rs:54`, `crates/core/src/metadata/resolve.rs:922`, `reviewer-ownership.log:98`, `reviewer-owned-step.log:12`). |
| T3 Runtime | PASS | Lookup churn has four attempts, failed confirmation propagates its own error, and real commit errors remain distinct from conflicts; bounded-churn and failure-path tests pass (`crates/core/src/metadata/resolve.rs:809`, `crates/core/src/metadata/resolve.rs:949`, `crates/core/src/metadata/ops.rs:577`, `reviewer-green-pinned.log:39`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-file merged-history and closed/rejected-work review — the supplied target has one synthetic commit and no remotes, and lineage plus clean patch-review passes cannot establish that prior-art check (`reviewer-grounding.log:14`, `brief.md:148`, `gate-logs/T4-batch-review.log:10`). |
| T5 Judgment | PASS | Seeded TiKV/FDB models exercise the new named operations, and the same-seed by-id control must demonstrate both foreign answers and overwrites; this discharges the concurrency-test fidelity concern (`crates/dst/tests/concurrency.rs:737`, `crates/dst/tests/concurrency.rs:763`, `reviewer-dst.log:250`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this GET/HEAD and flat-PUT isolation scope and its added metadata-read/confirmation cost are fit for the release — workload fitness remains a human judgment, with listing and DELETE/multipart error attribution explicitly outside the completed guarantee (`crates/core/src/metadata/resolve.rs:725`, `crates/core/src/metadata/resolve.rs:935`, `docs/design/architecture/06-runtime-view.md:31`). |

No new builder-fixable defect was established. The independent red→green, ownership, and seeded concurrency runs support the implementation; affected-path prior-art confirmation and release fitness remain human decisions. This is an advisory review, not an acceptance gate.

The executable evidence separates local reruns from frozen gate results:

| Gate / evidence | Verdict | Basis |
|-----------------|---------|-------|
| C4-verify | PASS | Independently reproduced 25 failing tests plus 5 passing controls before the fix, then 30 passing tests after it; the frozen run reports the same counts (`reviewer-red.log:489`, `reviewer-green-pinned.log:39`, `gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:240`). |
| C4-ci | PASS | Frozen output records typos, docs lint/render, Rust checks, dependency checks, conformance, statics, and DST through “all checks passed”; this round has no prior timeout caveat (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5267`, `gate-logs/C4-ci.log:5937`). Local spelling, formatting, docs lint, statics and conformance reruns also pass (`reviewer-checks.log:2`). |
| C4-diff-cov | PASS | Frozen output records 322/330 instrumentable changed lines executed (97.6%, above 80%); 372 changed lines are unscored, so this is not 97.6% coverage of the entire diff (`gate-logs/C4-diff-cov.log:1245`). |
| T4-batch-review | PASS | The frozen three-pass patch review reports three clean passes and zero blocking findings; it does not document an affected-path prior-art audit (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The frozen log records successful compilation/lint of both requested feature selections; it is compile evidence, not a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |
| C5-mutants | N/A | The row is pending for the settled round and provides no mutation result; none is claimed here (`check-gates.json:69`). |

The independent commands and results are recorded in `reviewer-checks.log`. Rust reruns used the pinned 1.96.0 toolchain. The DST concurrency suite ran with `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50`: eight tests passed, including both backend models and the additional 32-seed comparison against the old by-id composition (`reviewer-dst.log:255`, `crates/dst/tests/concurrency.rs:766`). The named-buffer test and four shared-step ownership tests also passed. Full CI, diff coverage, the batched review, and feature-specific TiKV compilation were adjudicated from their frozen logs; they were not independently rerun in full.

Source citations resolve against the supplied `$PDCA_TARGET`, whose synthetic base identifies `870e2b836359a1c91856667e9e8ac803cf4e3dc7`. The complete patch passes a reverse-apply check, and the stashed production changes were restored exactly; no stale-target caveat applies (`reviewer-grounding.log:4`, `reviewer-grounding.log:18`, `reviewer-red.log:516`). No other checkout or builder notes were consulted. The root review rubric was applied, and no `INTEGRATION.md` was supplied (`reviewer-grounding.log:23`). The brief's named external dependency, `typos`, ran successfully (`brief.md:140`, `reviewer-checks.log:2`). The tracked ListObjects deferral remains settled (`crates/server/src/lib.rs:1164`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1246 (name-resolution-holds-its-binding), iteration 3

I could not break the isolation property itself: no input I found makes a GET, HEAD or PUT of
`bkt/a` serve, overwrite or report on another object. The findings below are about what the fix
costs and about two gaps in the tests. Scratch probes ran on a copy of `$PDCA_TARGET` under
`$PDCA_SCRATCH`, which has since been deleted.

## Findings

- NEEDS-HUMAN [human] — **A flat object that is only being overwritten can now fail GET and HEAD.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root by reading it a second time, and `:955` gives up after `NAMED_ATTEMPTS` (`:809`, 4 tries). If an overwrite of the *same* name lands between the two root reads on every try (no delete, no id reuse), the read ends in `NameBindingUnstable`, which the S3 layer answers as a 500. I reproduced this with a scratch probe: a redb wrapper that commits a new version of the same object after each read of `inode_key(N)`. Both `resolve_named_record` and `resolve_named_chunk_map` returned "the name's binding kept changing under the read after 4 attempts". On the base, a flat map never restarted, so the record that was read got served. Decision 7(h) says an overwrite met during a read is served. This is fail-closed, not a leak. But it is a new failure mode on the most common object shape, and no test covers it: (D′) does one overwrite, and the DST counts `unstable` without bounding it (`crates/dst/tests/concurrency.rs:615`). Fixing it means either a snapshot read of several keys at once in the store interface or accepting the cost. That is a design decision.
- NEEDS-HUMAN [human] — **Reads of empty objects now commit, which costs a durable write on redb and takes locks on TiKV.** For an empty root, `resolve.rs:933` confirms through `NamePin::binds` (`:728`), which is a commit.
  - **redb:** the commit opens a write transaction (`crates/metadata-redb/src/lib.rs:299`) and commits it (`:323`). redb 5's `commit_inner_helper` has no early exit for an empty transaction, so it does a full durable commit. That holds redb's single-writer lock and blocks inside an async read. Measured in scratch on file-backed redb (NVMe): **244 µs per HEAD of an empty object vs 26 µs for a one-chunk object**, about 9×. On slower disks this is one fsync per read.
  - **TiKV:** the same batch runs `get_for_update` on the dirent and the root (`crates/metadata-tikv/src/lib.rs:1142`, `:1391`). Those are pessimistic (write) locks taken by a GET or HEAD. A concurrent PUT of that key can wait on them or lose to them. A lost PUT goes straight back to the client as 409 `OperationAborted`, with no retry inside the gateway (`crates/server/src/lib.rs:413-420`). The patch's own simulation shows the effect: the simulated TiKV locks the keys a batch checks (`crates/dst/tests/support/mod.rs:204-206`, `:322-325`), and the churner had to retry "a commit that lost a race (to a reader's confirmation …)" (`crates/dst/tests/concurrency.rs:318`).

  Zero-byte objects are common in S3 use (folder markers like `photos/`, lock and flag files). So the code comments "spent only there, never on every read" (`resolve.rs:726`) and "spent on empty objects only" (`:853`) undersell the cost. A human should choose: accept it, add a snapshot read of several keys to the store interface (ADR-0010/0016), or have the backends run a batch with no writes as a lock-free snapshot check.
- NEEDS-HUMAN [impl] — **Two "name comes back" error cases are covered only by accident.** Mutant 1: I changed the GET error check at `resolve.rs:949` from `pin.binds(store, Some(&root))` to `pin.holds(store)`, a check of the dirent bytes alone, which brief (E) rejects. 29 of 30 tests still pass. The only one that fails is `streamed_get_whose_binding_check_fails_never_reports_the_other_objects_error` (`crates/server/tests/name_binding_across_id_reuse.rs:1682`), and only because the weakened code never sends the commit that the wrapper is set up to fail. Mutant 2: the same change to the PUT refusal check at `crates/core/src/metadata/ops.rs:581` is likewise caught only by the check-failure leg. The (H) GET legs (`:1383`, `:1399`) and the PUT refusal leg delete `bkt/a` and never bind it again, so a dirent-only check passes them. A concrete case nothing tests directly: N is re-issued to a damaged segmented `bkt/x` before the record read, then `bkt/x` is removed and a new `bkt/a` is bound at N after it (the (E) shape). A dirent-only check would then report `x`'s `SegmentAbsent` under `bkt/a`. Add a GET leg and a PUT leg of that shape, so each property has its own test instead of relying on the check-failure wrapper.
- NEEDS-HUMAN [human] — **Gaps disclosed out of scope with no tracking issue.** `docs/design/architecture/14-threat-model.md:108` (and the new text in section 6.2, step 2) lists DELETE and CompleteMultipartUpload as "not yet covered". Only the object listing cites an issue (#1244). The rubric's out-of-scope rule asks for an issue reference. File one and cite it there, so these two known gaps do not get lost.
- **An inaccurate claim in `check-gates.json`** (harness reporting, not a patch defect; no tag). The C4-verify row says "30 test(s) ran red". `gate-logs/C4-verify.log` shows **25 failed and 5 passed** on the base. The 5 that passed are the controls (D′ ×2, G′, and the H and H′ controls), which are supposed to pass on the base. The red→green evidence still holds; only the count is wrong.

## What I tried to break and could not

- **Red→green evidence.** I rebuilt the patched tree in scratch: 30 of 30 pass. On the base, the 25 hostile legs fail on real assertions, not on `fixture:` panics. They go through the production entry points (`Gateway::put_object`, `get_object`, `get_object_streaming`, `get_object_range`, `head_object`, `cli::cluster_store_get`) over real redb and `FsChunkStore`. They do not go through a copy of the production code.
- **Mutation testing.** All 8 single-line mutants were caught:
  - empty roots confirmed by separate reads: the 3 (G) legs fail;
  - confirmation by dirent bytes only: the (E) and (F) legs fail;
  - confirmation by the root only: the (B) and (C) legs fail;
  - `NamePin::prior` checking the dirent only: the 3 (H′) and (I) legs fail;
  - the PUT without the name pin: (A) fails;
  - `binds` without the root precondition: 5 legs fail;
  - the two in the [impl] finding above.
- **"A non-empty root's bytes never come back."** Chunk ids are a random 64-bit epoch plus a sequence number (`crates/server/src/lib.rs:521-554`). Segment groups use fresh nonces, and placement moves only rewrite a live object's own root. I found no writer that puts an old root back at an id after another object held it. Metadata restore runs offline. I could not break this.
- **Is `binds` atomic on every backend?** Yes, on all three. redb checks inside one write transaction. FDB reads the preconditions inside the transaction at one read version. TiKV checks under `get_for_update`.
- **The #686 "move, not copy" test.** It now calls the production function `resolve_named_chunk_map_noting` and observes the record at the decode point, so the round-2 complaint is addressed. The DST overwriter re-builds the gateway's PUT steps by hand (`crates/dst/tests/concurrency.rs:652`), so a regression in `crates/server/src/lib.rs:372-396` would be caught by leg (A), not by the DST. Coverage is adequate, so this is not a finding.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified. Reviewed the named lookup (`crates/core/src/metadata/resolve.rs:899`), overwrite preparation (`crates/core/src/metadata/ops.rs:551`), gateway integration (`crates/server/src/lib.rs:375`), and regression tests against the target source.

Validation evidence: frozen CI passed, including the ownership test and seeded concurrency tests; all 30 focused tests passed with the fix, while 25 failed without it. Checks were not rerun; target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object bytes, namespace/response metadata, commit integrity and GC safety. Boundaries: gateway (L1) → namespace/metadata (L2/L4), object/tenant isolation (§14.1–§14.2).

- **No security findings.** The diff strengthens name-binding isolation: reads restart from the name, empty-object results and record-specific errors require atomic name/root confirmation, and confirmation failures propagate without releasing the unverified error (`crates/core/src/metadata/resolve.rs:729`, `crates/core/src/metadata/resolve.rs:909`). Named overwrites add the dirent precondition while preserving bucket fencing, lease checks and atomic retirement (`crates/core/src/metadata/ops.rs:563`, `crates/core/src/metadata/ops.rs:610`). This supports §14.5 “A name's id issued again under a read or write of that name,” “Torn write / half-commit observable,” and “Premature GC.”
- The abuse-case assertions cover repeated empty roots, segmented restarts, foreign-error suppression and failed confirmation, with seeded read/overwrite races over both simulated backends (`crates/server/tests/name_binding_across_id_reuse.rs:1025`, `crates/server/tests/name_binding_across_id_reuse.rs:1285`, `crates/server/tests/name_binding_across_id_reuse.rs:1659`, `crates/dst/tests/concurrency.rs:737`). No missing abuse-case test identified for the changed defence (§14.6–§14.7).

Reading-only review. Frozen evidence records all 30 focused tests passing, 25 failing with production changes reverted, and the full CI gate—including the seeded concurrency tests—passing. No build or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-file merged-history and closed/rejected-work review — the supplied target has one synthetic commit and no remotes, and lineage plus clean patch-review passes cannot establish that prior-art check (`reviewer-grounding.log:14`, `brief.md:148`, `gate-logs/T4-batch-review.log:10`).
- [ ] Validation — fitness-to-purpose — Decide whether this GET/HEAD and flat-PUT isolation scope and its added metadata-read/confirmation cost are fit for the release — workload fitness remains a human judgment, with listing and DELETE/multipart error attribution explicitly outside the completed guarantee (`crates/core/src/metadata/resolve.rs:725`, `crates/core/src/metadata/resolve.rs:935`, `docs/design/architecture/06-runtime-view.md:31`).
- [ ] **A flat object that is only being overwritten can now fail GET and HEAD.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root by reading it a second time, and `:955` gives up after `NAMED_ATTEMPTS` (`:809`, 4 tries). If an overwrite of the *same* name lands between the two root reads on every try (no delete, no id reuse), the read ends in `NameBindingUnstable`, which the S3 layer answers as a 500. I reproduced this with a scratch probe: a redb wrapper that commits a new version of the same object after each read of `inode_key(N)`. Both `resolve_named_record` and `resolve_named_chunk_map` returned "the name's binding kept changing under the read after 4 attempts". On the base, a flat map never restarted, so the record that was read got served. Decision 7(h) says an overwrite met during a read is served. This is fail-closed, not a leak. But it is a new failure mode on the most common object shape, and no test covers it: (D′) does one overwrite, and the DST counts `unstable` without bounding it (`crates/dst/tests/concurrency.rs:615`). Fixing it means either a snapshot read of several keys at once in the store interface or accepting the cost. That is a design decision.
- [ ] **Reads of empty objects now commit, which costs a durable write on redb and takes locks on TiKV.** For an empty root, `resolve.rs:933` confirms through `NamePin::binds` (`:728`), which is a commit.
- [ ] **Two "name comes back" error cases are covered only by accident.** Mutant 1: I changed the GET error check at `resolve.rs:949` from `pin.binds(store, Some(&root))` to `pin.holds(store)`, a check of the dirent bytes alone, which brief (E) rejects. 29 of 30 tests still pass. The only one that fails is `streamed_get_whose_binding_check_fails_never_reports_the_other_objects_error` (`crates/server/tests/name_binding_across_id_reuse.rs:1682`), and only because the weakened code never sends the commit that the wrapper is set up to fail. Mutant 2: the same change to the PUT refusal check at `crates/core/src/metadata/ops.rs:581` is likewise caught only by the check-failure leg. The (H) GET legs (`:1383`, `:1399`) and the PUT refusal leg delete `bkt/a` and never bind it again, so a dirent-only check passes them. A concrete case nothing tests directly: N is re-issued to a damaged segmented `bkt/x` before the record read, then `bkt/x` is removed and a new `bkt/a` is bound at N after it (the (E) shape). A dirent-only check would then report `x`'s `SegmentAbsent` under `bkt/a`. Add a GET leg and a PUT leg of that shape, so each property has its own test instead of relying on the check-failure wrapper.
- [ ] **Gaps disclosed out of scope with no tracking issue.** `docs/design/architecture/14-threat-model.md:108` (and the new text in section 6.2, step 2) lists DELETE and CompleteMultipartUpload as "not yet covered". Only the object listing cites an issue (#1244). The rubric's out-of-scope rule asks for an issue reference. File one and cite it there, so these two known gaps do not get lost.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The stated HEAD reproduction pauses too late to support its claimed result.** `brief.md:97-100` says to pause “after `committed_inode`” and predicts replacement metadata on resume. That function has already returned an owned record (`crates/core/src/read.rs:586-592`); HEAD constructs its response from that record without another store read (`crates/server/src/lib.rs:855-863`). Replacement after the function returns does not change this response. Withdraw or correct this reproduction claim; it is inconsistent with the brief's earlier hook description and cannot substantiate the promised baseline failure.
- [ ] **The literal fixture names cannot reach the trait-method checks.** `brief.md:38-45` specifies `dirent_key(ROOT, "a")` and reuses that hook for streamed GET, ranged GET, and HEAD. Those methods first call `container_exists`, which rejects a key without `/` and requires an existing container record (`crates/server/src/lib.rs:430-436`, `:646`, `:742`, `:854`). As written, these operations return `NoSuchContainer` before the hook fires, contradicting the hook-fired and assertion-red requirements. Specify fixture addressing and container prerequisites consistent with the API, and distinguish setup failure from the intended behavioral assertion.
- [ ] **Leg D's fixture conflicts with the public unlink contract.** `brief.md:49` removes the segmented rows before unlinking the still-segmented object. Public `unlink` judges retirement before committing (`crates/core/src/metadata/ops.rs:194-213`): without a routing marker it rejects segmented removal; with one it requires the generation's segments to be present (`crates/core/src/metadata/retirement.rs:265-269`, `:365-373`). Thus a public unlink cannot complete the stated setup after those rows are removed. Clarify whether “unlinks” denotes raw fixture mutation or the production operation, and require successful fixture establishment before accepting any read error as a valid outcome.
- [ ] **Leg D's restart oracle does not prove a restart.** `brief.md:51-52` equates a post-segment `inode_key(N)` read with entering the restart. However, `root_dropped` itself reads that key to classify retirement (`crates/core/src/metadata/resolve.rs:136-147`), before the separate restart entry (`:605-610`); even a complete segment read invokes this check (`:378-379`). Since the brief also accepts errors, this observation can pass when resolution stops before restarting. Require evidence that distinguishes retirement classification from the restart whose binding preservation the criterion promises to verify.
- [ ] **Flat GET/HEAD of a key being overwritten now fails where the base served it.** `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`: `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a` (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's binding kept changing under the read after 3 attempts").** The gateway does not classify that type (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam. The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent overwriter would (see the DST bullet).
- [ ] **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a` never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` / `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`) with `bkt/x` written **empty**. Both `x` records are byte-identical, `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).
- [ ] **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side retry loop is a scope call.
- [ ] **C4-ci is unverifiable because of the gate environment, not the patch. Verdict provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29 wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`, `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim): 744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests, the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.
- [ ] T5 Judgment — Obtain the scheduled settled-round mutation evidence—the non-gating C5-mutants row is pending and has no log, so surviving-mutant judgment remains open (`check-gates.json:69`).
- [ ] C5-mutants — Supply the settled-round result—this row is pending, has no log key or captured output, and no mutation run was independently completed (`check-gates.json:69`).
- [ ] **GET and HEAD now write to the metadata store for every zero-byte object.** `resolve.rs:861-862` calls `NamePin::binds` (`resolve.rs:727`), which is a real commit.
- [ ] **Flat-object GET/HEAD can now fail when the same key is overwritten often.**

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-file merged-history and closed/rejected-work review — the supplied target has one synthetic commit and no remotes, and lineage plus clean patch-review passes cannot establish that prior-art check (`reviewer-grounding.log:14`, `brief.md:148`, `gate-logs/T4-batch-review.log:10`).; **Two "name comes back" error cases are covered only by accident.** Mutant 1: I changed the GET error check at `resolve.rs:949` from `pin.binds(store, Some(&root))` to `pin.holds(store)`, a check of the dirent bytes alone, which brief (E) rejects. 29 of 30 tests still pass. The only one that fails is `streamed_get_whose_binding_check_fails_never_reports_the_other_objects_error` (`crates/server/tests/name_binding_across_id_reuse.rs:1682`), and only because the weakened code never sends the commit that the wrapper is set up to fail. Mutant 2: the same change to the PUT refusal check at `crates/core/src/metadata/ops.rs:581` is likewise caught only by the check-failure leg. The (H) GET legs (`:1383`, `:1399`) and the PUT refusal leg delete `bkt/a` and never bind it again, so a dirent-only check passes them. A concrete case nothing tests directly: N is re-issued to a damaged segmented `bkt/x` before the record read, then `bkt/x` is removed and a new `bkt/a` is bound at N after it (the (E) shape). A dirent-only check would then report `x`'s `SegmentAbsent` under `bkt/a`. Add a GET leg and a PUT leg of that shape, so each property has its own test instead of relying on the check-failure wrapper.. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
