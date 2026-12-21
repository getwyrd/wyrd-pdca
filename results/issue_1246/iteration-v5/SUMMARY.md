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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (37 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.2% — 324 of 330 instrumentable changed lines executed (floor 80%); 330 of 710 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.62s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1246: keep named GET/HEAD and flat PUT bound to the correct object across inode reuse, including segmented resolver restarts.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The isolation requirement, restart control, repeated-id case and exclusions give a falsifiable, bounded task (`brief.md:104`, `brief.md:122`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix yields 31 assertion failures and 6 passes; both same-name restart controls still pass, distinguishing the defect from broken fixtures (`reviewer-red-green.log:17`, `reviewer-red-green.log:281`). |
| C3 Change | PASS | The change stays within named lookup/overwrite behavior and its regression coverage, preserves persisted formats and write phases, and retains the settled listing deferral (`crates/core/src/write.rs:367`, `crates/server/src/lib.rs:1164`, `docs/design/architecture/06-runtime-view.md:31`). |
| C4 Verification (red→green) | PASS | Restoring the identical production patch makes all 37 tests pass independently; frozen full CI also completes successfully, rather than timing out (`reviewer-red-green.log:310`, `reviewer-red-green.log:357`, `gate-logs/C4-ci.log:5944`). |
| C5 Causal adequacy | PASS | Generation selection and overwrite commits establish the name/root relationship, including repeatable empty roots and error attribution; this addresses the lost binding rather than hiding a load-time capability failure (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:931`, `crates/core/src/metadata/ops.rs:563`). |
| T1 Structure | PASS | One core lookup owns named resolution and its restarts, while existing by-id maintenance and trait boundaries remain coherent (`crates/core/src/metadata/resolve.rs:899`, `crates/core/src/read.rs:614`, `crates/server/src/lib.rs:772`). |
| T2 Shape | PASS | Framing remains tied to the served generation and flat chunk allocations remain owned through the production lookup; the independent ownership checks pass (`crates/server/src/lib.rs:778`, `crates/core/src/metadata/named_resolution.rs:54`, `reviewer-ownership.log:100`, `reviewer-ownership.log:114`). |
| T3 Runtime | PASS | Churn exhausts a fixed four-attempt budget, valid same-name restarts still serve their replacement, and failed binding checks return their own failure; empty-object/error confirmation adds a metadata transaction (`crates/core/src/metadata/resolve.rs:809`, `crates/core/src/metadata/resolve.rs:949`, `crates/server/tests/name_binding_across_id_reuse.rs:1107`, `reviewer-red-green.log:357`). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the path-filtered investigation exposes only one synthetic commit and no remotes, so the supplied lineage cannot establish that audit (`reviewer-grounding.log:4`, `reviewer-grounding.log:14`, `brief.md:148`). |
| T5 Judgment | PASS | Seeded TiKV/FDB models and the 32-seed comparison exercise the race, while controls prevent success by refusing all reads or suppressing all errors; independent simulation and conformance tests pass (`crates/dst/tests/concurrency.rs:763`, `crates/server/tests/name_binding_across_id_reuse.rs:1772`, `reviewer-dst.log:258`, `reviewer-dst.log:267`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the scoped isolation guarantee and its operational tradeoff — automated tests establish the specified behavior, but sign-off must accept bounded contention failures and transaction cost for empty/error reads, with listing and DELETE/CompleteMultipartUpload error attribution explicitly outside this fix (`crates/core/src/metadata/resolve.rs:725`, `docs/design/architecture/06-runtime-view.md:31`). |

No new builder-fixable defect was found. The independent red→green, ownership and simulation results support the patch; prior-art confirmation and fitness-to-purpose remain human decisions.

Source citations beginning `crates/` or `docs/` refer to the supplied `$PDCA_TARGET`; evidence citations refer to this review directory. The disposable target identifies its base as `870e2b836359a1c91856667e9e8ac803cf4e3dc7`, and the entire patch passes a reverse-application check. There is no target-state mismatch to report (`reviewer-grounding.log:2`, `reviewer-grounding.log:11`).

- **The regression is independently reproduced and repaired.** I stashed only the seven changed production files, retained the supplied regression test, ran `cargo test -p wyrd-server --test name_binding_across_id_reuse`, restored the stash, checked the tracked diff byte-for-byte, and reran the same command. Results were 6 passed/31 failed before and 37 passed/0 failed after. The segmented same-name controls pass on both sides (`reviewer-red-green.log:17`, `reviewer-red-green.log:281`, `reviewer-red-green.log:310`, `reviewer-red-green.log:339`).
- **The additional checks exercise the relevant contracts.** The named-lookup allocation test and four existing ownership tests pass. With `RUSTFLAGS='--cfg madsim'`, all eight concurrency tests and three backend-model conformance tests pass; the comparison test itself sweeps seeds 0–31 and requires successful reads, successful/conflicting overwrites and observed empty-root confirmations (`reviewer-ownership.log:100`, `reviewer-ownership.log:114`, `reviewer-dst.log:258`, `reviewer-dst.log:267`, `crates/dst/tests/concurrency.rs:766`). Independently rerun `typos`, formatting, documentation lint and the DST shared-global-state scanner all pass (`reviewer-scanners.log:1`, `reviewer-statics.log:6`). The brief's named external dependency, `typos`, was present and exercised.
- **The remaining uncertainty concerns acceptance and historical context.** The affected-path history investigation is recorded for every file; it cannot reach merged or closed/rejected work from this synthetic checkout. The patch is 173,809 bytes, exceeding the brief's 60 KB aim; the added simulation, ownership and error-path regressions respond to the carried-forward requirements without expanding the production feature scope (`brief.md:120`, `brief.md:162`, `brief.md:168`, `brief.md:174`, `brief.md:179`). The listing deferral remains settled under #1244. The living architecture and threat-model text explicitly delimit the remaining name-addressed paths (`crates/server/src/lib.rs:1164`, `docs/design/architecture/14-threat-model.md:108`).

The frozen gate rows are adjudicated below. Full CI, coverage instrumentation, feature compilation and the batch-review wrappers were not independently rerun; these verdicts use their captured output, separately from the local checks above. No missing instance wrapper is treated as a patch defect.

| Gate row | Verdict | Evidence and limit |
|----------|---------|--------------------|
| C4-ci | PASS | The captured command exits 0 and reaches `xtask ci: all checks passed`, including the DST concurrency and conformance suites (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:5766`, `gate-logs/C4-ci.log:5775`, `gate-logs/C4-ci.log:5944`). |
| C4-verify | PASS | Its 37-green/31-failing-pre-fix result agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:286`, `reviewer-red-green.log:360`). |
| C4-diff-cov | PASS | Captured coverage is 324/330 instrumentable changed lines, 98.2%; 380 other changed lines are unscored, so this is not a claim that every changed line executed (`gate-logs/C4-diff-cov.log:1231`, `gate-logs/C4-diff-cov.log:1250`). |
| C5-mutants | N/A | Not scheduled in this round: the non-gating row is pending until the settled round; no mutation result is claimed (`check-gates.json:69`). |
| T4-batch-review | PASS | The log records three clean review passes and zero blocking findings; it supplies no affected-path historical audit (`gate-logs/T4-batch-review.log:10`, `gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit is deferred to publish, when the gate must rerun (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured real feature-build command exits 0 and finishes both checks; this establishes compilation, not a live TiKV service run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:7`, `gate-logs/host-tikv.log:213`). |

The supplied patch is restored, and the final reverse-application check still passes. No implementation or test source was edited by this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1246 (name resolution holds its binding), iteration 5

Bottom line: I could not break the binding guarantee itself. No input I tried makes a GET, HEAD or PUT of `bkt/a` serve, overwrite or report on another object. I did find one regression the patch introduces: a liveness and contention cost on the empty-object read path, shown on the project's own simulated TiKV model. It goes to a human because the fix is a decision about the store interface.

## Findings

- NEEDS-HUMAN [human] — **Reads of an empty object now issue a commit, and on the TiKV model concurrent readers make each other fail.** `crates/core/src/metadata/resolve.rs:932-933` confirms an empty root with `NamePin::binds` (`resolve.rs:728`), which is a `store.commit` carrying only preconditions. On TiKV that commit takes a pessimistic `get_for_update` lock on the dirent key and the inode key (`crates/metadata-tikv/src/lib.rs:1391`). The sim TiKV model locks the same set (`crates/dst/tests/support/mod.rs:203-206`), and any commit that meets a held lock answers `Conflict` (`:318-327`). `resolve_named` reads that `Conflict` as "the binding moved" and starts over, then gives up after 4 attempts (`resolve.rs:809`). **Concrete failing case, reproduced:** in a scratch copy I added a probe to `crates/dst/tests/concurrency.rs`. It creates one empty `a` on `SimTikvMetadataStore`, makes no writes, and runs 8 concurrent readers × 20 `resolve_named_record` calls through the file's own `Jittered` wrapper, at seeds 0..32. Result: `reads=5120 served=5102 unstable=18 binding_commits=6673`. That is 18 HEADs of an object nobody touched answering `NameBindingUnstable` (a 500), and about 1,550 extra commits caused only by readers colliding with each other. On the base these reads never committed, so they could not fail this way. By the same model, a reader's locks can also make a concurrent PUT or DELETE of that empty object lose with `Conflict`. I did not measure that. The in-repo race misses all of this for two reasons: it counts `NameBindingUnstable` as an acceptable outcome (`crates/dst/tests/concurrency.rs:615`), and its only empty object is the short-lived `x`, never a stable, popular `a`. Zero-byte keys are common in S3 use (directory markers, health-check objects), so this is a fitness-to-purpose question. The options all touch the store interface or its meaning: (a) accept the cost and document it; (b) define a precondition-only batch as a lock-free snapshot check on every backend, sim models included; (c) add a consistent multi-key read to the `MetadataStore` interface; or (d) at minimum, stop counting a confirm `Conflict` that a re-read shows to be unchanged against the attempt budget. One caveat: real TiKV may wait for the lock rather than fail at once. The real-cluster failure rate is therefore not established, but the DST model, which the project treats as the authority, says it fails. On redb the same confirm is a serialized write transaction (`crates/metadata-redb/src/lib.rs:298-323`). The patch's doc admits that cost. It does not mention the contention.

- NEEDS-HUMAN [human] — **Two known gaps are documented with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload "are not covered yet". Both still report an error about whatever record now sits at the name's id without checking that the name bound it: `unlink`'s `retirement::judge` at `crates/core/src/metadata/ops.rs:194`, and `read_target` at `crates/core/src/multipart/complete.rs:1961`. Concrete case: `bkt/a` is deleted and its id N is re-issued to a segmented `bkt/x`, with no orphan-identity marker. A DELETE of `bkt/a` that read the dirent before the change then fails with `SegmentedMapUnsupported` about `bkt/x`, instead of `Conflict` or a retry. Neither verb can write to the other object, because both commits pin the dirent. ListObjects carries `deferred: #1244`, but these two gaps have no issue number. Under the rubric's deferral rule they need one before they count as settled. Whether they belong in this PR's scope is a human call. The brief's scope list names neither.

## Attempts to refute that failed (no action needed)

- **Red→green evidence.** I rebuilt the suite at `$PDCA_TARGET` in a scratch copy: `name_binding_across_id_reuse` passes 37 of 37. The frozen red run (`gate-logs/C4-verify.log`) shows 31 of 37 red on the base. The 6 that pass on the base are exactly the intended controls: (D′) ×2, (G′), and the "name binds it, report it" legs for GET, PUT-missing and PUT-refusal. The legs drive production paths: the `ObjectGateway` trait, `Gateway::get_object` → `read::read_path`, `cluster_store_get`, and `put_object` → `write::commit_named_overwrite`. None of them goes through a re-implementation. Every leg asserts that its hook fired.
- **Mutants, all killed.** (1) Error arm `binds` → `holds` (`resolve.rs:949`): 6 tests fail. (2) `NamePin::prior` `binds` → `holds` (`resolve.rs:758`): 3 fail. (3) PUT refusal `binds` → `holds` (`ops.rs:581`): 2 fail. (4) Name pin dropped from the overwrite batch (`ops.rs:565`): leg (A) fails. (5) Empty roots confirmed by separate reads (`resolve.rs:933`): the 3 (G) legs fail. (6) Swapped order in the non-empty confirmation (`resolve.rs:935`, root re-read before the dirent re-read). That order is what makes the two-read argument sound. This mutant **survives all 37 server tests**, and I wrote a probe leg (id handed to `x` before read 1, back to a new `a` right after read 2) that leaks `etag-x` under it. But the seeded DST twin `the_by_id_twin_reaches_the_other_object_where_the_named_reach_never_does` kills it deterministically at fixed seed 19, and `cargo xtask ci` runs that test. The order is pinned at Tier 0, the project's correctness authority, so I am not raising it. Adding the probe leg to the server file would be cheap hardening.
- **"A non-empty root's bytes never come back."** Chunk ids come from a per-minter random 64-bit epoch plus a sequence number (`crates/server/src/lib.rs:501-548`, now on the CLI paths too after #1245). Segmented roots carry a fresh nonce. `rename` (`ops.rs:80`) moves a dirent but not the record. If the confirmation passes after a rename, the name really did bind that root at the dirent re-read, so the answer is consistent with a real moment in time, not a leak. A placement move that rewrites the root only forces a restart. Restore could rewrite a record byte-for-byte, but recovery is out of scope.
- **Not-found arms with no binding check** (`resolve.rs:914-916` for no root, `:920` for not committed, `:942` for `Gone`). These can only answer not-found, which never exposes another object. Base behaviour is the same, and the brief allows not-found.
- **`encode(prior)` instead of the raw bytes in the PUT refusal check** (`ops.rs:581`). This is equivalent under the rubric's serialization-identity rule, and the overwrite's own CAS already requires `encode(prior)`. Not raised.
- **Gates.** `C4-ci` finished this round (428 s, `xtask ci: all checks passed`), including the new DST tests (`gate-logs/C4-ci.log`, "Running tests/concurrency.rs", 8 passed). The 6 lines diff coverage missed (`ops.rs:578`, `resolve.rs:794-800`, `:942`) are a `Conflict` arm, a `Display` impl and the `Gone` arm. None of them can serve another object.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No actionable findings in this diff on either advisory lens: introduced correctness bugs (including ineffective tests), or reuse, simplification and efficiency.

Reviewed the shared named lookup and restart/error handling (`crates/core/src/metadata/resolve.rs:899`), pinned overwrite preparation and commit (`crates/core/src/metadata/ops.rs:551`), gateway integration, ownership assertions and seeded concurrency coverage. All 13 patched files match the supplied target source.

Validation used the frozen evidence: required CI passed; all 37 focused tests passed with the patch, while 31 failed and 6 passed with production changes reverted; instrumentable diff coverage was 98.2%. No tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object bytes, inode/dirent/chunk-map metadata, commit point, pending leases and orphan state. Boundaries: gateway/core ↔ zonal metadata, name/tenant isolation, fragment reads and custodian reclamation.

No security findings. This diff strengthens name binding; no weakened defence or missing abuse-case coverage was identified.

- `crates/core/src/metadata/resolve.rs:909`: bounded retries restart from the name; empty roots and object-specific errors receive atomic name/root confirmation before disclosure. Failed confirmation propagates its own error. This implements §14.5 “A name's id issued again under a read or write of that name”; the updated catalog describes the implementation and remaining scope at `docs/design/architecture/14-threat-model.md:108`.
- `crates/core/src/metadata/ops.rs:565`: the overwrite adds the name precondition while retaining bucket fencing, lease checks and retirement in the same commit (`crates/core/src/metadata/ops.rs:612`, `crates/core/src/metadata/ops.rs:634`). No weakening of §14.5 Torn write / half-commit, Premature GC, or bucket-deletion fencing was found.
- The abuse cases assert isolation through segmented restarts, repeating empty roots and failed checks (`crates/server/tests/name_binding_across_id_reuse.rs:1048`, `:1308`, `:1942`). Seeded simulations assert no foreign answers or overwrites, with controls demonstrating the hazard is reached (`crates/dst/tests/concurrency.rs:723`, `:763`), supporting §14.6–§14.7.

Reading review only; no builds or tests run. Frozen C4-ci evidence records all 37 name-binding tests and the added DST tests passing.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the path-filtered investigation exposes only one synthetic commit and no remotes, so the supplied lineage cannot establish that audit (`reviewer-grounding.log:4`, `reviewer-grounding.log:14`, `brief.md:148`).
- [ ] Validation — fitness-to-purpose — Accept the scoped isolation guarantee and its operational tradeoff — automated tests establish the specified behavior, but sign-off must accept bounded contention failures and transaction cost for empty/error reads, with listing and DELETE/CompleteMultipartUpload error attribution explicitly outside this fix (`crates/core/src/metadata/resolve.rs:725`, `docs/design/architecture/06-runtime-view.md:31`).
- [ ] **Reads of an empty object now issue a commit, and on the TiKV model concurrent readers make each other fail.** `crates/core/src/metadata/resolve.rs:932-933` confirms an empty root with `NamePin::binds` (`resolve.rs:728`), which is a `store.commit` carrying only preconditions. On TiKV that commit takes a pessimistic `get_for_update` lock on the dirent key and the inode key (`crates/metadata-tikv/src/lib.rs:1391`). The sim TiKV model locks the same set (`crates/dst/tests/support/mod.rs:203-206`), and any commit that meets a held lock answers `Conflict` (`:318-327`). `resolve_named` reads that `Conflict` as "the binding moved" and starts over, then gives up after 4 attempts (`resolve.rs:809`). **Concrete failing case, reproduced:** in a scratch copy I added a probe to `crates/dst/tests/concurrency.rs`. It creates one empty `a` on `SimTikvMetadataStore`, makes no writes, and runs 8 concurrent readers × 20 `resolve_named_record` calls through the file's own `Jittered` wrapper, at seeds 0..32. Result: `reads=5120 served=5102 unstable=18 binding_commits=6673`. That is 18 HEADs of an object nobody touched answering `NameBindingUnstable` (a 500), and about 1,550 extra commits caused only by readers colliding with each other. On the base these reads never committed, so they could not fail this way. By the same model, a reader's locks can also make a concurrent PUT or DELETE of that empty object lose with `Conflict`. I did not measure that. The in-repo race misses all of this for two reasons: it counts `NameBindingUnstable` as an acceptable outcome (`crates/dst/tests/concurrency.rs:615`), and its only empty object is the short-lived `x`, never a stable, popular `a`. Zero-byte keys are common in S3 use (directory markers, health-check objects), so this is a fitness-to-purpose question. The options all touch the store interface or its meaning: (a) accept the cost and document it; (b) define a precondition-only batch as a lock-free snapshot check on every backend, sim models included; (c) add a consistent multi-key read to the `MetadataStore` interface; or (d) at minimum, stop counting a confirm `Conflict` that a re-read shows to be unchanged against the attempt budget. One caveat: real TiKV may wait for the lock rather than fail at once. The real-cluster failure rate is therefore not established, but the DST model, which the project treats as the authority, says it fails. On redb the same confirm is a serialized write transaction (`crates/metadata-redb/src/lib.rs:298-323`). The patch's doc admits that cost. It does not mention the contention.
- [ ] **Two known gaps are documented with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload "are not covered yet". Both still report an error about whatever record now sits at the name's id without checking that the name bound it: `unlink`'s `retirement::judge` at `crates/core/src/metadata/ops.rs:194`, and `read_target` at `crates/core/src/multipart/complete.rs:1961`. Concrete case: `bkt/a` is deleted and its id N is re-issued to a segmented `bkt/x`, with no orphan-identity marker. A DELETE of `bkt/a` that read the dirent before the change then fails with `SegmentedMapUnsupported` about `bkt/x`, instead of `Conflict` or a retry. Neither verb can write to the other object, because both commits pin the dirent. ListObjects carries `deferred: #1244`, but these two gaps have no issue number. Under the rubric's deferral rule they need one before they count as settled. Whether they belong in this PR's scope is a human call. The brief's scope list names neither.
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
- [ ] **A flat object that is only being overwritten can now fail GET and HEAD.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root by reading it a second time, and `:955` gives up after `NAMED_ATTEMPTS` (`:809`, 4 tries). If an overwrite of the *same* name lands between the two root reads on every try (no delete, no id reuse), the read ends in `NameBindingUnstable`, which the S3 layer answers as a 500. I reproduced this with a scratch probe: a redb wrapper that commits a new version of the same object after each read of `inode_key(N)`. Both `resolve_named_record` and `resolve_named_chunk_map` returned "the name's binding kept changing under the read after 4 attempts". On the base, a flat map never restarted, so the record that was read got served. Decision 7(h) says an overwrite met during a read is served. This is fail-closed, not a leak. But it is a new failure mode on the most common object shape, and no test covers it: (D′) does one overwrite, and the DST counts `unstable` without bounding it (`crates/dst/tests/concurrency.rs:615`). Fixing it means either a snapshot read of several keys at once in the store interface or accepting the cost. That is a design decision.
- [ ] **Reads of empty objects now commit, which costs a durable write on redb and takes locks on TiKV.** For an empty root, `resolve.rs:933` confirms through `NamePin::binds` (`:728`), which is a commit.
- [ ] **Gaps disclosed out of scope with no tracking issue.** `docs/design/architecture/14-threat-model.md:108` (and the new text in section 6.2, step 2) lists DELETE and CompleteMultipartUpload as "not yet covered". Only the object listing cites an issue (#1244). The rubric's out-of-scope rule asks for an issue reference. File one and cite it there, so these two known gaps do not get lost.
- [ ] **Reads of a flat object now fail under overwrite churn, where base served them.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root only if it is byte-equal after the dirent re-read (the dirent is the name's directory entry). Any overwrite in that window fails the attempt, and after `NAMED_ATTEMPTS` (= 4, `resolve.rs:809`) the read errors.
- [ ] **The empty-object check makes every GET or HEAD of a zero-byte object a write transaction.** The call is `resolve.rs:933`, which goes to `NamePin::binds` at `resolve.rs:728-735`. I measured 300 HEADs per key on file-backed redb, same machine:
- [ ] **C4-ci "unverifiable" looks like an environment stall, not a patch defect.** The frozen run hangs in `custodian_day_one` (`gate-logs/C4-ci.log:3415-3432`). The same suite passes on the patch here: 15/15 in 0.18 s. I also re-ran the core and server suites, the whole DST tier and the DST clippy step, and all pass. I did not re-run the workspace test crates after `custodian_day_one`, `cargo-deny`, `cargo-machete`, or the conformance step. This gate blocks merges, so the call on it stays with the human.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the path-filtered investigation exposes only one synthetic commit and no remotes, so the supplied lineage cannot establish that audit (`reviewer-grounding.log:4`, `reviewer-grounding.log:14`, `brief.md:148`).. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
