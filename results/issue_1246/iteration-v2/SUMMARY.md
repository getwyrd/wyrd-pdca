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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (23 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.6% — 312 of 323 instrumentable changed lines executed (floor 80%); 323 of 650 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.53s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1246: preserve name bindings across inode reuse in GET, HEAD, PUT, and segmented restarts; two error-attribution defects remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The named-generation invariant, restart control, repeated-reuse cases, and explicit exclusions give falsifiable acceptance criteria (`brief.md:24`, `brief.md:104`, `brief.md:122`). |
| C2 Reproduction (red pre-fix) | PASS | Frozen execution records 20 assertion failures and three passing controls with production reverted; this is log-backed reproduction, not an independent pre-fix rerun (`gate-logs/C4-verify.log:15`, `gate-logs/C4-verify.log:199`). |
| C3 Change | PASS | The patch respects the persisted-format and write-phase constraints; added simulation and ownership coverage addresses the carry-forward requirements, and listing remains explicitly deferred to #1244 (`crates/core/src/metadata/ops.rs:558`, `crates/core/src/write.rs:375`, `crates/server/src/lib.rs:1161`). |
| C4 Verification (red→green) | PASS | Independent patched runs pass 23 regressions, the ownership test, and both named DST tests with 32 seeds configured; the frozen full CI also completes successfully (`reviewer-green.log:290`, `reviewer-ownership.log:99`, `reviewer-dst.log:251`, `gate-logs/C4-ci.log:5930`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Complete error attribution before treating the isolation fix as adequate—PUT still validates early errors by dirent alone, and failed atomic validation can still return an unvalidated record-specific error (`crates/server/src/lib.rs:390`, `crates/core/src/metadata/resolve.rs:878`, `crates/core/src/metadata/ops.rs:576`). |
| T1 Structure | PASS | Name-addressed reads share one core resolution loop and restart from the name; inode-addressed maintenance retains its separate entry point (`crates/core/src/metadata/resolve.rs:830`, `crates/core/src/read.rs:619`, `crates/server/src/lib.rs:681`). |
| T2 Shape | PASS | Shared snapshot resolution preserves ownership of flat chunk buffers, including placement vectors; the direct named-path ownership test and formatting checks pass (`crates/core/src/metadata/named_resolution.rs:65`, `reviewer-ownership.log:99`, `reviewer-fmt.log:4`). |
| T3 Runtime | PASS | Resolution has a finite four-attempt budget and atomic confirmation for repeatable empty roots; the independent bounded-churn cases pass (`crates/core/src/metadata/resolve.rs:762`, `crates/core/src/metadata/resolve.rs:862`, `reviewer-green.log:290`). |
| T4 Contribution | NEEDS-HUMAN | Supply the affected-path merged-history and closed/rejected-work review—the supplied target has one synthetic commit and no remote, so the brief's lineage cannot establish that prior-art check (`reviewer-grounding.log:6`, `reviewer-grounding.log:24`, `brief.md:148`). |
| T5 Judgment | NEEDS-HUMAN | Obtain the scheduled settled-round mutation evidence—the non-gating C5-mutants row is pending and has no log, so surviving-mutant judgment remains open (`check-gates.json:69`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept workload fitness after the error fixes and confirm applicable INTEGRATION §4 conditions—additional metadata reads and empty-object transactions have operational cost, and that human-only checklist is absent from the supplied target (`crates/core/src/metadata/resolve.rs:793`, `reviewer-grounding.log:25`). |

The advisory recommendation is to correct the two error paths before sign-off. Existing regression and simulation results support the main binding fix, but neither establishes correct attribution on all failure paths. The frozen batch review's three reports describe one shared defect, counted once below.

All source citations above and below were checked against `$PDCA_TARGET`, the supplied `target/` directory. Every patch hunk's post-image matches that target across all 12 affected files (`reviewer-grounding.log:2`). Its synthetic base commit identifies underlying base `870e2b836359a1c91856667e9e8ac803cf4e3dc7`; no stale-target defect is asserted. Production and test sources were not edited.

1. **[P2] Validate the observed root state together with the name before reporting an early PUT error.** The fallback at `crates/server/src/lib.rs:390` checks only `NamePin::holds`, whose contract explicitly says it establishes nothing about another key (`crates/core/src/metadata/resolve.rs:710`). Equal directory-entry bytes do not establish that the previously observed missing or undecodable root belongs to that name. Consequently a concurrent replacement can produce `DanglingDirent` or a stale decode failure instead of the promised retryable conflict. Preserve the observed root bytes or absence and validate them atomically with the name before attributing the error. Add coverage for error attribution across replacement; the current deletion case leaves the name absent (`crates/server/tests/name_binding_across_id_reuse.rs:1398`), while the DST overwrite path skips a missing root (`crates/dst/tests/concurrency.rs:642`). This independently corroborates the three overlapping frozen findings (`gate-logs/T4-batch-review.log:13`).

2. **[P2] Preserve binding-validation failures instead of treating them as successful validation.** Both the named read and named overwrite merge `Ok(true)` with `Err(_)` from `NamePin::binds` and return the original record-specific error (`crates/core/src/metadata/resolve.rs:876`, `crates/core/src/metadata/ops.rs:574`). A store failure leaves the binding unconfirmed; it does not authorize attributing that record's fault to the requested name. Propagate the validation failure, or a neutral unconfirmed-binding error, without replacing an ambiguous backend result with `Conflict`. Add failure-path coverage at this boundary. The new server wrapper forwards commits directly to redb and does not inject confirmation errors (`crates/server/tests/name_binding_across_id_reuse.rs:239`); frozen coverage also lists both fallback lines as missed (`gate-logs/C4-diff-cov.log:1231`, `gate-logs/C4-diff-cov.log:1238`). This conclusion comes from the explicit error branches; no additional vulnerability reproduction was constructed.

The earlier empty-root, typed-decode, ETag-distinction, ownership, and missing-DST concerns have substantive corrections: atomic confirmation covers empty roots, decoding uses the typed helper, fixtures distinguish ETags, the named-path allocation test passes, and seeded named-read/overwrite tests exercise both simulated backends. These are not repeated as unresolved findings. The diff is 142,175 bytes, above the brief's 60 KB aim; much of the expansion is regression coverage required by the carry-forward review, with no new persisted namespace or write-phase change. The #1244 listing deferral remains settled.

The gate dispositions are:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Frozen output completes fmt, clippy, build, workspace tests, dependency checks and DST, ending with all checks passed; the previous timeout is resolved (`gate-logs/C4-ci.log:5930`). |
| C4-verify | PASS | Frozen output shows 20 pre-fix failures out of 23 tests and 23 post-fix passes; the independent patched run also passes all 23 (`gate-logs/C4-verify.log:199`, `reviewer-green.log:290`). |
| C4-diff-cov | PASS | Frozen measured coverage is 312/323 instrumentable changed lines (96.6%); 327 other changed lines are unscored, so this is not complete-path coverage (`gate-logs/C4-diff-cov.log:1217`, `gate-logs/C4-diff-cov.log:1241`). |
| C5-mutants | NEEDS-HUMAN | Supply the settled-round result—this row is pending, has no log key or captured output, and no mutation run was independently completed (`check-gates.json:69`). |
| T4-batch-review | FAIL | The captured gate reports three blocking findings; source review corroborates their common early-PUT attribution defect as finding 1, without treating it as a compilation failure (`gate-logs/T4-batch-review.log:13`, `crates/server/src/lib.rs:390`). |
| T4-contribution | N/A | Contribution artifacts are deliberately drafted after Check; the substantive audit is required again at publish, so their absence needs no human clearance (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Frozen output completes both real feature-enabled clippy compilations; it establishes compilation, not a live-service test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

Independent checks also passed `typos`, docs lint, `cargo fmt --all -- --check`, and `git diff --check` (`reviewer-typos.log:4`, `reviewer-docs-lint.log:3`, `reviewer-fmt.log:4`, `reviewer-diff-check.log:4`). The brief's named external dependency, `typos`, was present and exercised. The core ownership test passed independently, as did both named concurrency tests with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=32` (`reviewer-ownership.log:99`, `reviewer-dst.log:1`, `reviewer-dst.log:251`). Full CI, feature compilation, coverage, and pre-fix behavior were adjudicated from their frozen logs rather than independently rerun. No claim is made that pending mutation analysis or affected-path prior-art review has completed.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1246 (name resolution holds its binding), round 2

I re-ran the proof myself in a scratch copy of `$PDCA_TARGET`: `cargo test -p wyrd-server --test name_binding_across_id_reuse` passes 23/23. Then I swapped in two weaker binding checks to see whether the tests catch them:

- **Mutation M1:** empty-object roots confirmed by two separate reads instead of the one commit. Result: the 3 (G) tests fail.
- **Mutation M2:** the lookup checks only that the dirent bytes are unchanged, for every root. Result: 8 tests fail ((E), (F), (G)).

So the main read-side tests do discriminate, and the core lookup held up against every interleaving I tried (list at the end). The findings below are about the edges around it.

- NEEDS-HUMAN [impl] — **The #686 "move, not copy" guard on the named path tests a copy of production code, not production code.** `crates/core/src/metadata/named_resolution.rs:52-56` calls `resolve_named` with its own closure. That closure mirrors the one at `crates/core/src/metadata/resolve.rs:821`. The test records buffer pointers *inside* that closure, so it only sees the record after `resolve_named` hands it over. I verified this: changing `serve(record, root_key.clone())` to `serve(record.clone(), root_key.clone())` at `resolve.rs:853` adds a full deep copy of the chunk list to every streamed GET, and `the_named_lookup_moves_a_flat_chunk_list_out_of_the_record_it_decoded` still passes. A `.clone()` added inside `resolve_named_chunk_map`'s own closure (`resolve.rs:821`) is also invisible, because the test never calls `resolve_named_chunk_map`. Fix: give the test an observation point at the decode inside `resolve_named` (a `cfg(test)` hook on the decoded record), and route the test through `resolve_named_chunk_map`, or through a named fn that both production and the test call.

- NEEDS-HUMAN [impl] — **The PUT still decides two of its outcomes by comparing dirent bytes alone, the check brief (E) rejects** (this backs up the gating T4 finding). At `crates/server/src/lib.rs:390-392`, the "no record" and "record will not decode" arms ask `name.holds`, which re-reads only the dirent.
  - Concrete case: the PUT reads `bkt/a → N`. `bkt/a` is unlinked, so `read_inode` at `:373` returns `Ok(None)`. Then a new `bkt/a` is written at N (`write_new_object`, exactly as the test fixture does). `holds` is now true, so the PUT answers `DanglingDirent` (500), although no entry ever dangled.
  - Same shape with an undecodable `bkt/x` record in between: the PUT answers with `bkt/x`'s decode error.
  - The (H′) test (`crates/server/tests/name_binding_across_id_reuse.rs:1372`, `:1398`) only unlinks, so it cannot see either case.
  - Fix: settle both arms with one commit that carries only preconditions, the way `NamePin::binds` does. For `Ok(None)`, require the dirent bytes as read plus `require_absent(inode_key(N))`. For the decode arm, read the raw bytes and use `binds(raw)`.

- NEEDS-HUMAN [impl] — **The threat-model row claims more than the code does.** `docs/design/architecture/14-threat-model.md:108` says an error or refusal about the record read is reported only while the name still binds it, and names only the object listing (#1244) as not covered. CompleteMultipartUpload is also a write by name, and it does not do this. Its `read_target` (`crates/core/src/multipart/complete.rs:1966-1990`) reads dirent → id → record and stops with `Stop::Target("the dirent names inode N, which has no record")`, or `Stop::Unretirable` about whatever N now holds, without re-checking the name. That stop then reaches the client (`complete.rs:1589-1591`, `:1771-1776`).
  - Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x` that cannot be retired, between those two reads. CompleteMultipartUpload of `bkt/a` then fails with `bkt/x`'s refusal.
  - The overwrite itself is safe, because the flip pins the dirent (`staged_publication.rs:1063-1064`). Only the error attribution is wrong.
  - Fix: name multipart complete as not yet covered in the row, with a tracking issue, or apply the same re-check in `read_target`.

- NEEDS-HUMAN [human] — **GET and HEAD now write to the metadata store for every zero-byte object.** `resolve.rs:861-862` calls `NamePin::binds` (`resolve.rs:727`), which is a real commit.
  - On redb that is a serialized write transaction plus commit (`crates/metadata-redb/src/lib.rs:299`, `:323`).
  - On TiKV it is a pessimistic transaction that takes `get_for_update` locks on the object's dirent and root (`crates/metadata-tikv/src/lib.rs:1391`). A HEAD can therefore make a concurrent PUT or DELETE of that object lose with `Conflict` (409), and the reader can lose to the writer and use up its attempts. The commit can also end in `CommitUnknownResult`, which turns the GET into a 500.
  - S3 clients HEAD zero-byte `dir/` marker objects constantly, so this is likely a busy path, not a rare one.
  - The patch documents the cost. Whether a read that writes is acceptable is a design call, not a builder fix.

- NEEDS-HUMAN [human] — **Flat-object GET/HEAD can now fail when the same key is overwritten often.**
  - On the base, a flat GET served whatever committed generation its one root read found, so a concurrent overwrite could never fail it.
  - Now each attempt fails if the root changes between its read and the re-read (`resolve.rs:864`). After four failed attempts the lookup returns `NameBindingUnstable` (`resolve.rs:882`), which the S3 layer answers as 500 InternalError (default arm, `crates/gateway-s3/src/error.rs:333-337`).
  - Concrete case: a hot key whose concurrent writers land an overwrite in each of four back-to-back windows of about two metadata round trips. The GET or HEAD returns 500 where the base returned 200.
  - Decision 7(h) says an overwrite met mid-resolve is *served*. The DST run counts `unstable` (`crates/dst/tests/concurrency.rs:344`, `:615`) but never bounds it.
  - Avoiding this probably needs a persisted per-object id, which the STOP rule forbids. So this is a human call: accept it, or change the budget or the status code (503 SlowDown).

- **A gate summary is wrong (harness counting, not a patch defect).** The C4-verify row in `check-gates.json` says "23 test(s) ran red", but `gate-logs/C4-verify.log` shows 20 failed and 3 passed on the base. The 3 that pass are the controls (D′ streamed, D′ ranged, G′), which are meant to pass on the base. The proof is still valid; the count is just inflated.

**Attacks I tried that did not break the fix:**

- Id re-issued twice so the dirent reads back byte-equal (mutation M2 is caught).
- An empty object written back byte for byte (mutation M1 is caught).
- A segmented restart after a delete, and after an overwrite (D/D′): the restart goes through the name, and a deleted root answers not-found.
- An error about another object on the read path: re-checked atomically before it is reported.
- Whether a non-empty root's bytes can come back at the same id: every production writer uses the coordination-free minter (`crates/server/src/lib.rs:298`, `cli/store.rs:375`, `cli/put_get.rs:108`), and segment groups get a random nonce. I found no online writer that restores a deleted non-empty root's exact bytes.
- Whether a commit with only preconditions is checked atomically on every backend: redb checks them in one write transaction, FDB with non-snapshot reads at one read version, TiKV with locking reads.
- The ListObjects deferral marker is present (`crates/server/src/lib.rs:1161`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/lib.rs:390`: The new PUT error fallback validates only the dirent, so a delete/recreate that restores identical dirent bytes can incorrectly attribute an earlier missing or undecodable inode to the current binding. It then returns `DanglingDirent` or the stale decode error instead of retryable `Conflict`. Preserve the raw inode observation and atomically validate it (including absence) together with the name before attributing the error. The new test at `crates/server/tests/name_binding_across_id_reuse.rs:1400` covers deletion only, leaving this case untested. This corroborates the single underlying issue reported three times in the frozen T4 review.

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/ops.rs:585`: Optional simplification: `superseding_leased` has only one caller, despite its comment describing it as shared by both overwrite paths. Inline its preparation/commit match into `commit_chunk_map_superseding_leased`; `superseding_leased_batch` already provides the actual shared implementation. This removes an extra forwarding layer and duplicated argument plumbing without changing behavior.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object data, namespace/chunk-map metadata and the commit point; boundaries: gateway (L1) ↔ namespace/metadata (L2/L4), tenant isolation, and the custodian retirement handoff (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Binding-validation failures release unverified object-specific errors.** `crates/core/src/metadata/resolve.rs:878` and `crates/core/src/metadata/ops.rs:576` treat `NamePin::binds` returning an error like a confirmed binding, returning the original decode/segment/retirement error. If inode reuse exposed another object's record and the confirmation transaction fails, its details escape without establishing ownership. Segment errors include the group's identity (`crates/core/src/metadata/chunk_map.rs:467`); the S3 layer logs the error with the requested key (`crates/gateway-s3/src/error.rs:137`), although its wire response is generic. Return the validation failure or a neutral binding error without attaching the unverified record error. Add read and overwrite regressions covering confirmation failure; the current wrapper simply delegates commits (`crates/server/tests/name_binding_across_id_reuse.rs:239`). Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.

- NEEDS-HUMAN [impl] — **PUT's decode-error attribution still relies on the directory entry alone.** `crates/server/src/lib.rs:390` checks only `name.holds()` after `read_inode` fails. Delete/recreate can restore identical directory-entry bytes while that inode read encountered another object's malformed record, so line 392 returns its decode details under the requested name. The analogous absent-record case reports a spurious `DanglingDirent`. Retain the observed raw root bytes or absence and validate them atomically with the name before attributing the fault; a moved binding should produce `Conflict`. Extend the PUT error regression at `crates/server/tests/name_binding_across_id_reuse.rs:1398` to cover recreation and an intervening malformed record. This corroborates the frozen T4 finding. Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.

Reading review only; no builds or tests run. Frozen evidence reports passing CI, focused regressions and seeded concurrency tests. The findings concern incomplete error isolation in this diff; the deferred listing work (#1244) is excluded.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Complete error attribution before treating the isolation fix as adequate—PUT still validates early errors by dirent alone, and failed atomic validation can still return an unvalidated record-specific error (`crates/server/src/lib.rs:390`, `crates/core/src/metadata/resolve.rs:878`, `crates/core/src/metadata/ops.rs:576`).
- [ ] T4 Contribution — Supply the affected-path merged-history and closed/rejected-work review—the supplied target has one synthetic commit and no remote, so the brief's lineage cannot establish that prior-art check (`reviewer-grounding.log:6`, `reviewer-grounding.log:24`, `brief.md:148`).
- [ ] T5 Judgment — Obtain the scheduled settled-round mutation evidence—the non-gating C5-mutants row is pending and has no log, so surviving-mutant judgment remains open (`check-gates.json:69`).
- [ ] Validation — fitness-to-purpose — Accept workload fitness after the error fixes and confirm applicable INTEGRATION §4 conditions—additional metadata reads and empty-object transactions have operational cost, and that human-only checklist is absent from the supplied target (`crates/core/src/metadata/resolve.rs:793`, `reviewer-grounding.log:25`).
- [ ] C5-mutants — Supply the settled-round result—this row is pending, has no log key or captured output, and no mutation run was independently completed (`check-gates.json:69`).
- [ ] **The #686 "move, not copy" guard on the named path tests a copy of production code, not production code.** `crates/core/src/metadata/named_resolution.rs:52-56` calls `resolve_named` with its own closure. That closure mirrors the one at `crates/core/src/metadata/resolve.rs:821`. The test records buffer pointers *inside* that closure, so it only sees the record after `resolve_named` hands it over. I verified this: changing `serve(record, root_key.clone())` to `serve(record.clone(), root_key.clone())` at `resolve.rs:853` adds a full deep copy of the chunk list to every streamed GET, and `the_named_lookup_moves_a_flat_chunk_list_out_of_the_record_it_decoded` still passes. A `.clone()` added inside `resolve_named_chunk_map`'s own closure (`resolve.rs:821`) is also invisible, because the test never calls `resolve_named_chunk_map`. Fix: give the test an observation point at the decode inside `resolve_named` (a `cfg(test)` hook on the decoded record), and route the test through `resolve_named_chunk_map`, or through a named fn that both production and the test call.
- [ ] **The PUT still decides two of its outcomes by comparing dirent bytes alone, the check brief (E) rejects** (this backs up the gating T4 finding). At `crates/server/src/lib.rs:390-392`, the "no record" and "record will not decode" arms ask `name.holds`, which re-reads only the dirent.
- [ ] **The threat-model row claims more than the code does.** `docs/design/architecture/14-threat-model.md:108` says an error or refusal about the record read is reported only while the name still binds it, and names only the object listing (#1244) as not covered. CompleteMultipartUpload is also a write by name, and it does not do this. Its `read_target` (`crates/core/src/multipart/complete.rs:1966-1990`) reads dirent → id → record and stops with `Stop::Target("the dirent names inode N, which has no record")`, or `Stop::Unretirable` about whatever N now holds, without re-checking the name. That stop then reaches the client (`complete.rs:1589-1591`, `:1771-1776`).
- [ ] **GET and HEAD now write to the metadata store for every zero-byte object.** `resolve.rs:861-862` calls `NamePin::binds` (`resolve.rs:727`), which is a real commit.
- [ ] **Flat-object GET/HEAD can now fail when the same key is overwritten often.**
- [ ] `crates/server/src/lib.rs:390`: The new PUT error fallback validates only the dirent, so a delete/recreate that restores identical dirent bytes can incorrectly attribute an earlier missing or undecodable inode to the current binding. It then returns `DanglingDirent` or the stale decode error instead of retryable `Conflict`. Preserve the raw inode observation and atomically validate it (including absence) together with the name before attributing the error. The new test at `crates/server/tests/name_binding_across_id_reuse.rs:1400` covers deletion only, leaving this case untested. This corroborates the single underlying issue reported three times in the frozen T4 review.
- [ ] `crates/core/src/metadata/ops.rs:585`: Optional simplification: `superseding_leased` has only one caller, despite its comment describing it as shared by both overwrite paths. Inline its preparation/commit match into `commit_chunk_map_superseding_leased`; `superseding_leased_batch` already provides the actual shared implementation. This removes an extra forwarding layer and duplicated argument plumbing without changing behavior.
- [ ] **Binding-validation failures release unverified object-specific errors.** `crates/core/src/metadata/resolve.rs:878` and `crates/core/src/metadata/ops.rs:576` treat `NamePin::binds` returning an error like a confirmed binding, returning the original decode/segment/retirement error. If inode reuse exposed another object's record and the confirmation transaction fails, its details escape without establishing ownership. Segment errors include the group's identity (`crates/core/src/metadata/chunk_map.rs:467`); the S3 layer logs the error with the requested key (`crates/gateway-s3/src/error.rs:137`), although its wire response is generic. Return the validation failure or a neutral binding error without attaching the unverified record error. Add read and overwrite regressions covering confirmation failure; the current wrapper simply delegates commits (`crates/server/tests/name_binding_across_id_reuse.rs:239`). Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.
- [ ] **PUT's decode-error attribution still relies on the directory entry alone.** `crates/server/src/lib.rs:390` checks only `name.holds()` after `read_inode` fails. Delete/recreate can restore identical directory-entry bytes while that inode read encountered another object's malformed record, so line 392 returns its decode details under the requested name. The analogous absent-record case reports a spurious `DanglingDirent`. Retain the observed raw root bytes or absence and validate them atomically with the name before attributing the fault; a moved binding should produce `Conflict`. Extend the PUT error regression at `crates/server/tests/name_binding_across_id_reuse.rs:1398` to cover recreation and an intervening malformed record. This corroborates the frozen T4 finding. Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- [ ] **The stated HEAD reproduction pauses too late to support its claimed result.** `brief.md:97-100` says to pause “after `committed_inode`” and predicts replacement metadata on resume. That function has already returned an owned record (`crates/core/src/read.rs:586-592`); HEAD constructs its response from that record without another store read (`crates/server/src/lib.rs:855-863`). Replacement after the function returns does not change this response. Withdraw or correct this reproduction claim; it is inconsistent with the brief's earlier hook description and cannot substantiate the promised baseline failure.
- [ ] **The literal fixture names cannot reach the trait-method checks.** `brief.md:38-45` specifies `dirent_key(ROOT, "a")` and reuses that hook for streamed GET, ranged GET, and HEAD. Those methods first call `container_exists`, which rejects a key without `/` and requires an existing container record (`crates/server/src/lib.rs:430-436`, `:646`, `:742`, `:854`). As written, these operations return `NoSuchContainer` before the hook fires, contradicting the hook-fired and assertion-red requirements. Specify fixture addressing and container prerequisites consistent with the API, and distinguish setup failure from the intended behavioral assertion.
- [ ] **Leg D's fixture conflicts with the public unlink contract.** `brief.md:49` removes the segmented rows before unlinking the still-segmented object. Public `unlink` judges retirement before committing (`crates/core/src/metadata/ops.rs:194-213`): without a routing marker it rejects segmented removal; with one it requires the generation's segments to be present (`crates/core/src/metadata/retirement.rs:265-269`, `:365-373`). Thus a public unlink cannot complete the stated setup after those rows are removed. Clarify whether “unlinks” denotes raw fixture mutation or the production operation, and require successful fixture establishment before accepting any read error as a valid outcome.
- [ ] **Leg D's restart oracle does not prove a restart.** `brief.md:51-52` equates a post-segment `inode_key(N)` read with entering the restart. However, `root_dropped` itself reads that key to classify retirement (`crates/core/src/metadata/resolve.rs:136-147`), before the separate restart entry (`:605-610`); even a complete segment read invokes this check (`:378-379`). Since the brief also accepts errors, this observation can pass when resolution stops before restarting. Require evidence that distinguishes retirement classification from the restart whose binding preservation the criterion promises to verify.
- [ ] **Flat GET/HEAD of a key being overwritten now fails where the base served it.** `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`: `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a` (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's binding kept changing under the read after 3 attempts").** The gateway does not classify that type (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam. The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent overwriter would (see the DST bullet).
- [ ] **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a` never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` / `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`) with `bkt/x` written **empty**. Both `x` records are byte-identical, `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).
- [ ] **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side retry loop is a scope call.
- [ ] **C4-ci is unverifiable because of the gate environment, not the patch. Verdict provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29 wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`, `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim): 744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests, the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Complete error attribution before treating the isolation fix as adequate—PUT still validates early errors by dirent alone, and failed atomic validation can still return an unvalidated record-specific error (`crates/server/src/lib.rs:390`, `crates/core/src/metadata/resolve.rs:878`, `crates/core/src/metadata/ops.rs:576`).; T4 Contribution — Supply the affected-path merged-history and closed/rejected-work review—the supplied target has one synthetic commit and no remote, so the brief's lineage cannot establish that prior-art check (`reviewer-grounding.log:6`, `reviewer-grounding.log:24`, `brief.md:148`).; **The #686 "move, not copy" guard on the named path tests a copy of production code, not production code.** `crates/core/src/metadata/named_resolution.rs:52-56` calls `resolve_named` with its own closure. That closure mirrors the one at `crates/core/src/metadata/resolve.rs:821`. The test records buffer pointers *inside* that closure, so it only sees the record after `resolve_named` hands it over. I verified this: changing `serve(record, root_key.clone())` to `serve(record.clone(), root_key.clone())` at `resolve.rs:853` adds a full deep copy of the chunk list to every streamed GET, and `the_named_lookup_moves_a_flat_chunk_list_out_of_the_record_it_decoded` still passes. A `.clone()` added inside `resolve_named_chunk_map`'s own closure (`resolve.rs:821`) is also invisible, because the test never calls `resolve_named_chunk_map`. Fix: give the test an observation point at the decode inside `resolve_named` (a `cfg(test)` hook on the decoded record), and route the test through `resolve_named_chunk_map`, or through a named fn that both production and the test call.; **The PUT still decides two of its outcomes by comparing dirent bytes alone, the check brief (E) rejects** (this backs up the gating T4 finding). At `crates/server/src/lib.rs:390-392`, the "no record" and "record will not decode" arms ask `name.holds`, which re-reads only the dirent.; **The threat-model row claims more than the code does.** `docs/design/architecture/14-threat-model.md:108` says an error or refusal about the record read is reported only while the name still binds it, and names only the object listing (#1244) as not covered. CompleteMultipartUpload is also a write by name, and it does not do this. Its `read_target` (`crates/core/src/multipart/complete.rs:1966-1990`) reads dirent → id → record and stops with `Stop::Target("the dirent names inode N, which has no record")`, or `Stop::Unretirable` about whatever N now holds, without re-checking the name. That stop then reaches the client (`complete.rs:1589-1591`, `:1771-1776`).; `crates/server/src/lib.rs:390`: The new PUT error fallback validates only the dirent, so a delete/recreate that restores identical dirent bytes can incorrectly attribute an earlier missing or undecodable inode to the current binding. It then returns `DanglingDirent` or the stale decode error instead of retryable `Conflict`. Preserve the raw inode observation and atomically validate it (including absence) together with the name before attributing the error. The new test at `crates/server/tests/name_binding_across_id_reuse.rs:1400` covers deletion only, leaving this case untested. This corroborates the single underlying issue reported three times in the frozen T4 review.; `crates/core/src/metadata/ops.rs:585`: Optional simplification: `superseding_leased` has only one caller, despite its comment describing it as shared by both overwrite paths. Inline its preparation/commit match into `commit_chunk_map_superseding_leased`; `superseding_leased_batch` already provides the actual shared implementation. This removes an extra forwarding layer and duplicated argument plumbing without changing behavior.; **Binding-validation failures release unverified object-specific errors.** `crates/core/src/metadata/resolve.rs:878` and `crates/core/src/metadata/ops.rs:576` treat `NamePin::binds` returning an error like a confirmed binding, returning the original decode/segment/retirement error. If inode reuse exposed another object's record and the confirmation transaction fails, its details escape without establishing ownership. Segment errors include the group's identity (`crates/core/src/metadata/chunk_map.rs:467`); the S3 layer logs the error with the requested key (`crates/gateway-s3/src/error.rs:137`), although its wire response is generic. Return the validation failure or a neutral binding error without attaching the unverified record error. Add read and overwrite regressions covering confirmation failure; the current wrapper simply delegates commits (`crates/server/tests/name_binding_across_id_reuse.rs:239`). Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.; **PUT's decode-error attribution still relies on the directory entry alone.** `crates/server/src/lib.rs:390` checks only `name.holds()` after `read_inode` fails. Delete/recreate can restore identical directory-entry bytes while that inode read encountered another object's malformed record, so line 392 returns its decode details under the requested name. The analogous absent-record case reports a spurious `DanglingDirent`. Retain the observed raw root bytes or absence and validate them atomically with the name before attributing the fault; a moved binding should produce `Conflict`. Extend the PUT error regression at `crates/server/tests/name_binding_across_id_reuse.rs:1398` to cover recreation and an intervening malformed record. This corroborates the frozen T4 finding. Threat model: §14.5 “A name's id issued again under a read or write of that name,” §14.4 Information disclosure, and §14.6–§14.7 abuse-case coverage.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-. Deferred, not addressed here: 8 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
