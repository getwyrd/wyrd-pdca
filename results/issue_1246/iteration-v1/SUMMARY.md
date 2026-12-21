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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (15 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.7% — 208 of 215 instrumentable changed lines executed (floor 80%); 215 of 433 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.55s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1246 fix still needs implementation work to keep GET, HEAD and overwrites bound to the named object across inode-id reuse.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract is falsifiable: named operations must preserve object identity through reuse and segmented restarts while legitimate overwrite restarts remain readable; scope and the schema-change STOP rule are explicit (`brief.md:104`, `brief.md:122`). |
| C2 Reproduction (red pre-fix) | PASS | Independent Rust 1.96.0 execution with production changes stashed produced 13 assertion failures and two passing restart controls, matching the frozen evidence (`reviewer-red.log:388`, `gate-logs/C4-verify.log:140`). |
| C3 Change | PASS | The reviewed scope stays within name binding, publication preconditions and supporting tests/docs; no new persisted namespace or publication-phase ordering requires Plan re-entry (`crates/core/src/metadata/ops.rs:550`, `crates/core/src/write.rs:367`, `docs/design/architecture/06-runtime-view.md:31`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a complete required-CI result — the independent focused run passes all 15 tests, but the frozen full gate timed out before completing its remaining checks; the timeout is not established as a patch defect (`reviewer-green-pinned.log:27`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the empty-object identity gap — repeatable root bytes make the separate name/root rereads insufficient to establish that the name bound the returned generation (`crates/core/src/metadata/resolve.rs:823`, `crates/core/src/write.rs:179`, `crates/core/src/write.rs:288`). |
| T1 Structure | PASS | Name-addressed reads share one core binding/restart loop through the metadata trait; maintenance retains its intentional inode-addressed entry points (`crates/core/src/metadata/resolve.rs:795`, `crates/server/src/lib.rs:675`, `crates/server/src/lib.rs:763`, `crates/server/src/lib.rs:864`). |
| T2 Shape | PASS | The refactoring preserves owned chunk-map transfer and keeps the architectural description current; all four ownership tests pass independently (`crates/core/src/metadata/resolve.rs:572`, `docs/design/architecture/06-runtime-view.md:31`, `reviewer-ownership.log:100`). |
| T3 Runtime | PASS | Retry work is capped at three attempts, and the focused run preserves legitimate segmented restarts and terminates under continuous binding changes (`crates/core/src/metadata/resolve.rs:66`, `crates/core/src/metadata/resolve.rs:804`, `reviewer-green-pinned.log:12`, `reviewer-green-pinned.log:23`). |
| T4 Contribution | FAIL | Review completion remains owed: the recorded six findings reduce to two distinct concerns, independently confirmed below, with no recorded rejection or tracked deferral for either (`gate-logs/T4-batch-review.log:13`, `AGENTS.md:222`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add seeded Tier-0 regressions for the new reuse and named-overwrite behavior — the added Tokio/redb scenarios do not discharge the repository's mandatory concurrency-test fidelity rule (`crates/server/tests/name_binding_across_id_reuse.rs:579`, `AGENTS.md:203`, `crates/dst/tests/network.rs:532`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | The maintainer must judge isolation and acceptable conflict behavior across supported concurrent workloads after the implementation concerns and full-CI evidence are resolved; the passing scripted scenarios alone do not establish release fitness (`brief.md:104`, `AGENTS.md:126`). |

Source citations refer to the supplied `$PDCA_TARGET`; evidence citations refer to this review directory. All nine patch paths passed reverse-application checks against that target. Its synthetic base commit identifies source base `870e2b836359a1c91856667e9e8ac803cf4e3dc7`, rather than the brief's older `41ef9cf`; the supplied patch matches the target, so there is no stale-target finding.

Two implementation concerns remain:

1. **Empty-object records lack the uniqueness the read check assumes.** The acceptance condition at `crates/core/src/metadata/resolve.rs:823` compares values obtained in separate reads. `plan_write` creates no chunk identity for an empty payload and defaults its optional metadata (`crates/core/src/write.rs:179`, `crates/core/src/write.rs:197`); `commit_create` starts the record at version 1 (`crates/core/src/write.rs:288`). Distinct empty-object creations can therefore have identical serialized roots. Equality cannot establish continuous generation identity, and GET/HEAD can accept an empty result or metadata the requested name never bound. The new documentation itself identifies this exception (`crates/core/src/metadata/resolve.rs:770`), but it has no tracked deferral and violates the stated invariant. Establish binding and generation together, including empty objects, and add regression coverage. Any solution crossing the brief's persisted-schema restriction must return to Plan. This finding is grounded in the acceptance condition and record construction; no additional runtime reproduction is claimed.

2. **The new concurrency behavior has no seeded regression.** All 15 added tests use `#[tokio::test]`, real redb and scripted hooks; the patch changes no Tier-0 scenario. Inspection of `crates/dst/tests` found no name-binding/id-reuse regression or call to `commit_named_overwrite`; an existing concurrent overwrite scenario still exercises the inode-addressed `commit_overwrite` (`crates/dst/tests/network.rs:532`). Add seeded coverage of the named lookup and commit behavior, including the empty-object case, to satisfy `AGENTS.md:203`. Existing simulations that happen to call `read_path` do not establish coverage of these reuse interleavings.

Independent verification confirms the advertised regressions, with a limited full-CI conclusion. I ran `cargo +1.96.0 test --offline --locked -p wyrd-server --test name_binding_across_id_reuse` with tracked production changes stashed and the new test retained, then restored the changes and reran it: **13 failures / two passes → 15 passes**. The tracked diff and complete Git status matched their original values after restoration (`reviewer-rerun.json:1`). The four chunk-map ownership tests and all seven request-capacity tests also passed (`reviewer-ownership.log:100`, `reviewer-capacity.log:14`). The latter did not reproduce the frozen CI stall. `git diff --check`, pinned-toolchain formatting, the installed `typos` executable and documentation lint passed; the brief's `typos` dependency was exercised.

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | NEEDS-HUMAN | The captured run reached workspace tests but was killed after 7200 seconds; later dependency, conformance and DST completion is not evidenced. The independently passing stalled suite does not replace the full gate (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`, `reviewer-capacity.log:14`). |
| C4-verify | PASS | Both the frozen log and the independent stash/restore run show assertion-red before the fix and all 15 tests green afterward (`gate-logs/C4-verify.log:140`, `reviewer-red.log:388`, `reviewer-green-pinned.log:27`). |
| C4-diff-cov | PASS | The frozen run reports 208/215 instrumentable changed lines covered, 96.7%, across 750 tests; another 218 changed lines are unscored. This is captured coverage evidence, not an independently recomputed percentage (`gate-logs/C4-diff-cov.log:1002`). |
| C5-mutants | N/A | This row is pending for the settled round; this round supplies no mutation verdict (`check-gates.json`, row `C5-mutants`). |
| T4-batch-review | FAIL | The captured review reports six unresolved entries, representing three reports each of the empty-object gap and missing seeded coverage; source inspection confirms both classes (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured commands complete clippy for the TiKV crate and the server's `tikv,etcd` feature selection; this establishes compilation/linting, not live TiKV behavior (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The prior-art check ran by every affected file path. I queried recent commit history at the supplied source base, searched closed PRs by those paths, and compared the changed-file lists of **all 26 closed, unmerged PRs** against the patch. Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlapped; its [closing comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requires a smaller change, not abandonment of name-binding correctness. Relevant merged history includes the [shared resolver](https://github.com/getwyrd/wyrd/commit/99c7fcf11a95f4d3aa5718ebc6865ce70621bd4b), [owned chunk-map transfer](https://github.com/getwyrd/wyrd/commit/a802225c4afeeeaf3e4d04d5d57df4608ae529ad) and [segmented retirement](https://github.com/getwyrd/wyrd/commit/938b4b3bac9ebb62a90d8dd62f020bfda4db6a78). No duplicate fix or conflicting rejection was found in that inspected history; query results and path intersections are saved in `reviewer-prior-art.json`. The 89,563-byte diff exceeds the brief's 60 KB aim, but its additional surfaces are supporting documentation and tests, not unrelated functionality.

The capability-probe/load-time symptom-guard trigger does not apply. ListObjects remains the explicitly settled `#1244` deferral (`crates/server/src/lib.rs:1155`); it is not a finding here. No production fix was edited, and this report is advisory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1246 (a resolved id is used only while its name binds it)

Line numbers are the patched tree at `$PDCA_TARGET`. I ran two probe tests: appended to a scratch copy of
`crates/server/tests/name_binding_across_id_reuse.rs`, reusing its `World`/`Hooked` fixture,
then run on the patched tree and on the base (production files reverted, test kept).

## Refutations

- NEEDS-HUMAN [human] — **Flat GET/HEAD of a key being overwritten now fails where the base served it.**
  `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the
  dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root
  bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`:
  `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a`
  (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's
  binding kept changing under the read after 3 attempts").** The gateway does not classify that type
  (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside
  each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on
  TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops
  from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET
  and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met
  mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this
  trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam.
  The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent
  overwriter would (see the DST bullet).

- NEEDS-HUMAN [human] — **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a`
  never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` /
  `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`)
  with `bkt/x` written **empty**. Both `x` records are byte-identical,
  `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no
  etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for
  `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a
  regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at
  `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The
  harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common
  (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close
  this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add
  a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).

- NEEDS-HUMAN [impl] — **The living doc overstates the guarantee.** `docs/design/architecture/06-runtime-view.md:31`
  (the new step-2 text) says a name deleted and its id handed to another object "answers 'no such
  object', never that object". It leaves out the empty-object exception that `resolve.rs:770-773` states
  and the probe above shows. Add the caveat, or drop it if the previous bullet gets closed.

- NEEDS-HUMAN [impl] — **Errors about another object can come out before the binding check.** In
  `resolve.rs:812` (`decode(&root)?`) and `:816` (`serve(...).await?`), an error propagates before
  `pin.holds` at `:823` runs. Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x`
  whose `seg:` range is damaged while its root still names G_x. A GET of `bkt/a` then returns `x`'s typed
  `SegmentAbsent{nonce: <x's nonce>}` as a 500 instead of `NoSuchKey`. That names another object's group
  under `a`'s key, the outcome leg (D) calls a failure. The PUT has the same shape at
  `crates/core/src/metadata/ops.rs:580`: `retirement::judge` runs on the re-issued id's record before
  the dirent pin can turn the commit into `Conflict`, so an unretirable `x` makes the PUT of `bkt/a` fail
  with a terminal typed refusal about `x`, where a retryable `Conflict` belongs. Fix: on an error, re-check
  the name pin and treat a moved binding as a restart or `Conflict`.

- NEEDS-HUMAN [impl] — **A typed error is lost on the restart.** `resolve.rs:812` decodes the root with
  raw `decode`. The base's restart decoded with `decode_root_record` (`resolve.rs:629`, typed
  `RootRecordUndecodable`). A segmented read that is superseded onto an undecodable root now raises an
  untyped error, against the doc's "every fault a resolve raises about an object's own bytes is typed".
  Low impact (the gateway answers 500 either way). Use `decode_root_record` at `:812`.

- NEEDS-HUMAN [impl] — **The #686 ownership regression test now guards code no production path calls.**
  `crates/core/tests/streamed_read_chunk_map_ownership.rs:135,171,195,217` drive `resolve_chunk_map_owned`
  (`resolve.rs:540`), which no production code calls after this patch (grep finds only tests). The
  production streamed GET (`crates/server/src/lib.rs:675`) now goes through `resolve_named_chunk_map`, so
  nothing checks that the primary read path still *moves* a flat chunk list instead of copying it. Point
  a pointer-identity test at the shared owned step (`resolve_snapshot_owned`) or the named path.

- NEEDS-HUMAN [human] — **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at
  `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned
  overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet
  shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side
  retry loop is a scope call.

- NEEDS-HUMAN [human] — **C4-ci is unverifiable because of the gate environment, not the patch. Verdict
  provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the
  hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch
  the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29
  wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`,
  `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim):
  744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests,
  the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.

## Checked, and could not refute

- **The red→green evidence holds and uses the production path.** I rebuilt and re-ran it: 15/15 pass on
  the patched tree. With production reverted to the base (test kept), 13 fail with the same messages as
  `gate-logs/C4-verify.log`, and the two (D′) controls pass, as the brief designs. The tests drive the
  real `Gateway` (PUT, GET, streamed, ranged, HEAD), `cli::cluster_store_get` and `read::read_path` over
  redb through a store wrapper, not a copy of the logic. The gate's "15 test(s) ran red" overstates
  slightly: 13 went red and 2 are controls that stay green.
- **The PUT path is sound.** `lib.rs:371-387` → `ops.rs` `superseding_leased`: one batch requires the
  dirent bytes **and** the prior bytes, so even an ABA on `prior` overwrites exactly what `bkt/a` binds at
  commit time. Unlike reads, an empty-record ABA here is harmless.
- **The tests are not tautological.** A dirent-only re-check fails (E). A root-only re-check fails (B/C,
  where the single re-issue leaves x's root stable). Mapping `Superseded` to not-found fails (D′). The
  `Gone → Ok(None)` arm at `resolve.rs:819` is linearizable: the name was unbound at some instant inside
  the read.
- **No unconverted name-addressed read in the gateway.** Remaining by-id reads are ListObjects
  (`lib.rs:1156`, `// deferred: #1244`, settled), the DELETE retry probe (`lib.rs:1003`, only checks the
  name) and the custodian, which is out of scope. Multipart Complete already pins the dirent
  (`staged_publication.rs:1062-1064`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/resolve.rs:823`: The new validation treats repeated root bytes as proof of continuous generation identity, but empty objects have no unique chunk/group identity and can reproduce the same root after inode reuse (explicitly acknowledged at `crates/core/src/metadata/resolve.rs:770`). Separate name/root comparisons can therefore accept an unrelated empty generation and return its framing. Use a coherent, atomic validation of the name/root pair or an equivalent identity guarantee that covers empty objects. This corroborates the frozen T4 finding.

- NEEDS-HUMAN [impl] — `crates/server/tests/name_binding_across_id_reuse.rs:939`: The size/ETag assertion does not distinguish ETags across the flat reuse fixtures. Their writes use `write_new_object` (`crates/server/tests/name_binding_across_id_reuse.rs:386`), whose plan leaves object metadata at its default, so both the intervening object and the replacement have `etag: None`. Returning the replacement's size with the intervening object's ETag would pass. Give the fixture generations distinct nonempty ETags and assert them in the flat HEAD, streamed, and ranged cases.

- NEEDS-HUMAN [impl] — `crates/server/tests/name_binding_across_id_reuse.rs:579`: The new concurrent lookup and named-overwrite regressions run only as scripted Tokio/redb tests; the diff adds no seeded Tier-0 DST coverage. The standing test-fidelity rule explicitly requires that coverage for concurrent/destructive paths. Add seeded simulation coverage alongside these integration tests. This corroborates the frozen T4 finding.

No additional reuse, simplification, or efficiency findings. Source review only; tests were not rerun. Frozen evidence reports 15/15 focused tests passing and 96.7% diff coverage; full CI timed out in `request_capacity_planes`, so it is not a verified pass.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object bytes and response metadata, namespace bindings, commit point, lease/orphan state; boundaries: L1 gateway → L4 metadata and namespace-scoped object isolation (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **The new binding check does not cover repeating empty-object roots.** `crates/core/src/metadata/resolve.rs:823` validates the dirent and root through separate reads. Empty generations have no unique chunk identifier, and creation resets the version to 1 (`crates/core/src/write.rs:288`), so root bytes can repeat during inode reuse, as acknowledged at `crates/core/src/metadata/resolve.rs:770`. Both comparisons can pass without the requested name ever having bound the returned generation. HEAD and GET can consequently return another object's empty content and response metadata. Make the name/root validation atomic or otherwise safe against repeating values, and add an empty-generation regression asserting that foreign framing is never returned. This leaves the new isolation mitigation incomplete; it is not an accepted §14.8 disclosure. Threat model: §14.4 Information disclosure and §14.5 Cross-tenant read / traversal (namespace defence).
- NEEDS-HUMAN [impl] — **The new concurrency defence lacks seeded abuse-case coverage.** `crates/server/tests/name_binding_across_id_reuse.rs:579` and the other new cases use scripted Tokio/redb hooks. The existing DST writer race still calls the inode-addressed overwrite and reads only after the writers finish (`crates/dst/tests/concurrency.rs:106`), so it does not establish binding preservation during reuse or resolver restart. Add seeded Tier-0 coverage of named reads and named overwrite commits racing binding changes, asserting that responses belong to the requested name and unrelated objects remain unchanged. Threat model: §14.6 Abuse-case tests and §14.7 Threat → test map; standing rubric: Test fidelity.
- **Update the threat catalog and test map for this mitigation.** `docs/design/architecture/06-runtime-view.md:31` now describes name-bound reads, restarts and overwrite commits, but `docs/design/architecture/14-threat-model.md:107` and `docs/design/architecture/14-threat-model.md:153` still describe namespace isolation without this defence or its regression suite. Record the name/id-reuse threat, its owning decision, mitigation and tests in §14.5/§14.7, keeping any unresolved limitation explicit.

No additional defence weakening found in the retained bucket fences, lease guards, retirement/grace handling, fragment verification, or dependency surface. ListObjects remains the explicit #1244 deferral.

Read-only review; no builds or tests run. Frozen evidence reports 15 focused tests passing, with 13 failures and two passing controls before the fix. Full CI is unverifiable because it timed out. This report is advisory and does not gate acceptance.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Obtain a complete required-CI result — the independent focused run passes all 15 tests, but the frozen full gate timed out before completing its remaining checks; the timeout is not established as a patch defect (`reviewer-green-pinned.log:27`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`).
- [ ] C5 Causal adequacy — Close the empty-object identity gap — repeatable root bytes make the separate name/root rereads insufficient to establish that the name bound the returned generation (`crates/core/src/metadata/resolve.rs:823`, `crates/core/src/write.rs:179`, `crates/core/src/write.rs:288`).
- [ ] T5 Judgment — Add seeded Tier-0 regressions for the new reuse and named-overwrite behavior — the added Tokio/redb scenarios do not discharge the repository's mandatory concurrency-test fidelity rule (`crates/server/tests/name_binding_across_id_reuse.rs:579`, `AGENTS.md:203`, `crates/dst/tests/network.rs:532`).
- [ ] Validation — fitness-to-purpose — The maintainer must judge isolation and acceptable conflict behavior across supported concurrent workloads after the implementation concerns and full-CI evidence are resolved; the passing scripted scenarios alone do not establish release fitness (`brief.md:104`, `AGENTS.md:126`).
- [ ] C4-ci — The captured run reached workspace tests but was killed after 7200 seconds; later dependency, conformance and DST completion is not evidenced. The independently passing stalled suite does not replace the full gate (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`, `reviewer-capacity.log:14`).
- [ ] **Flat GET/HEAD of a key being overwritten now fails where the base served it.** `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`: `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a` (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's binding kept changing under the read after 3 attempts").** The gateway does not classify that type (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam. The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent overwriter would (see the DST bullet).
- [ ] **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a` never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` / `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`) with `bkt/x` written **empty**. Both `x` records are byte-identical, `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).
- [ ] **The living doc overstates the guarantee.** `docs/design/architecture/06-runtime-view.md:31` (the new step-2 text) says a name deleted and its id handed to another object "answers 'no such object', never that object". It leaves out the empty-object exception that `resolve.rs:770-773` states and the probe above shows. Add the caveat, or drop it if the previous bullet gets closed.
- [ ] **Errors about another object can come out before the binding check.** In `resolve.rs:812` (`decode(&root)?`) and `:816` (`serve(...).await?`), an error propagates before `pin.holds` at `:823` runs. Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x` whose `seg:` range is damaged while its root still names G_x. A GET of `bkt/a` then returns `x`'s typed `SegmentAbsent{nonce: <x's nonce>}` as a 500 instead of `NoSuchKey`. That names another object's group under `a`'s key, the outcome leg (D) calls a failure. The PUT has the same shape at `crates/core/src/metadata/ops.rs:580`: `retirement::judge` runs on the re-issued id's record before the dirent pin can turn the commit into `Conflict`, so an unretirable `x` makes the PUT of `bkt/a` fail with a terminal typed refusal about `x`, where a retryable `Conflict` belongs. Fix: on an error, re-check the name pin and treat a moved binding as a restart or `Conflict`.
- [ ] **A typed error is lost on the restart.** `resolve.rs:812` decodes the root with raw `decode`. The base's restart decoded with `decode_root_record` (`resolve.rs:629`, typed `RootRecordUndecodable`). A segmented read that is superseded onto an undecodable root now raises an untyped error, against the doc's "every fault a resolve raises about an object's own bytes is typed". Low impact (the gateway answers 500 either way). Use `decode_root_record` at `:812`.
- [ ] **The #686 ownership regression test now guards code no production path calls.** `crates/core/tests/streamed_read_chunk_map_ownership.rs:135,171,195,217` drive `resolve_chunk_map_owned` (`resolve.rs:540`), which no production code calls after this patch (grep finds only tests). The production streamed GET (`crates/server/src/lib.rs:675`) now goes through `resolve_named_chunk_map`, so nothing checks that the primary read path still *moves* a flat chunk list instead of copying it. Point a pointer-identity test at the shared owned step (`resolve_snapshot_owned`) or the named path.
- [ ] **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side retry loop is a scope call.
- [ ] **C4-ci is unverifiable because of the gate environment, not the patch. Verdict provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29 wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`, `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim): 744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests, the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.
- [ ] `crates/core/src/metadata/resolve.rs:823`: The new validation treats repeated root bytes as proof of continuous generation identity, but empty objects have no unique chunk/group identity and can reproduce the same root after inode reuse (explicitly acknowledged at `crates/core/src/metadata/resolve.rs:770`). Separate name/root comparisons can therefore accept an unrelated empty generation and return its framing. Use a coherent, atomic validation of the name/root pair or an equivalent identity guarantee that covers empty objects. This corroborates the frozen T4 finding.
- [ ] `crates/server/tests/name_binding_across_id_reuse.rs:939`: The size/ETag assertion does not distinguish ETags across the flat reuse fixtures. Their writes use `write_new_object` (`crates/server/tests/name_binding_across_id_reuse.rs:386`), whose plan leaves object metadata at its default, so both the intervening object and the replacement have `etag: None`. Returning the replacement's size with the intervening object's ETag would pass. Give the fixture generations distinct nonempty ETags and assert them in the flat HEAD, streamed, and ranged cases.
- [ ] `crates/server/tests/name_binding_across_id_reuse.rs:579`: The new concurrent lookup and named-overwrite regressions run only as scripted Tokio/redb tests; the diff adds no seeded Tier-0 DST coverage. The standing test-fidelity rule explicitly requires that coverage for concurrent/destructive paths. Add seeded simulation coverage alongside these integration tests. This corroborates the frozen T4 finding.
- [ ] **The new binding check does not cover repeating empty-object roots.** `crates/core/src/metadata/resolve.rs:823` validates the dirent and root through separate reads. Empty generations have no unique chunk identifier, and creation resets the version to 1 (`crates/core/src/write.rs:288`), so root bytes can repeat during inode reuse, as acknowledged at `crates/core/src/metadata/resolve.rs:770`. Both comparisons can pass without the requested name ever having bound the returned generation. HEAD and GET can consequently return another object's empty content and response metadata. Make the name/root validation atomic or otherwise safe against repeating values, and add an empty-generation regression asserting that foreign framing is never returned. This leaves the new isolation mitigation incomplete; it is not an accepted §14.8 disclosure. Threat model: §14.4 Information disclosure and §14.5 Cross-tenant read / traversal (namespace defence).
- [ ] **The new concurrency defence lacks seeded abuse-case coverage.** `crates/server/tests/name_binding_across_id_reuse.rs:579` and the other new cases use scripted Tokio/redb hooks. The existing DST writer race still calls the inode-addressed overwrite and reads only after the writers finish (`crates/dst/tests/concurrency.rs:106`), so it does not establish binding preservation during reuse or resolver restart. Add seeded Tier-0 coverage of named reads and named overwrite commits racing binding changes, asserting that responses belong to the requested name and unrelated objects remain unchanged. Threat model: §14.6 Abuse-case tests and §14.7 Threat → test map; standing rubric: Test fidelity.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- [ ] **The stated HEAD reproduction pauses too late to support its claimed result.** `brief.md:97-100` says to pause “after `committed_inode`” and predicts replacement metadata on resume. That function has already returned an owned record (`crates/core/src/read.rs:586-592`); HEAD constructs its response from that record without another store read (`crates/server/src/lib.rs:855-863`). Replacement after the function returns does not change this response. Withdraw or correct this reproduction claim; it is inconsistent with the brief's earlier hook description and cannot substantiate the promised baseline failure.
- [ ] **The literal fixture names cannot reach the trait-method checks.** `brief.md:38-45` specifies `dirent_key(ROOT, "a")` and reuses that hook for streamed GET, ranged GET, and HEAD. Those methods first call `container_exists`, which rejects a key without `/` and requires an existing container record (`crates/server/src/lib.rs:430-436`, `:646`, `:742`, `:854`). As written, these operations return `NoSuchContainer` before the hook fires, contradicting the hook-fired and assertion-red requirements. Specify fixture addressing and container prerequisites consistent with the API, and distinguish setup failure from the intended behavioral assertion.
- [ ] **Leg D's fixture conflicts with the public unlink contract.** `brief.md:49` removes the segmented rows before unlinking the still-segmented object. Public `unlink` judges retirement before committing (`crates/core/src/metadata/ops.rs:194-213`): without a routing marker it rejects segmented removal; with one it requires the generation's segments to be present (`crates/core/src/metadata/retirement.rs:265-269`, `:365-373`). Thus a public unlink cannot complete the stated setup after those rows are removed. Clarify whether “unlinks” denotes raw fixture mutation or the production operation, and require successful fixture establishment before accepting any read error as a valid outcome.
- [ ] **Leg D's restart oracle does not prove a restart.** `brief.md:51-52` equates a post-segment `inode_key(N)` read with entering the restart. However, `root_dropped` itself reads that key to classify retirement (`crates/core/src/metadata/resolve.rs:136-147`), before the separate restart entry (`:605-610`); even a complete segment read invokes this check (`:378-379`). Since the brief also accepts errors, this observation can pass when resolution stops before restarting. Require evidence that distinguishes retirement classification from the restart whose binding preservation the criterion promises to verify.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a complete required-CI result — the independent focused run passes all 15 tests, but the frozen full gate timed out before completing its remaining checks; the timeout is not established as a patch defect (`reviewer-green-pinned.log:27`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`).; C5 Causal adequacy — Close the empty-object identity gap — repeatable root bytes make the separate name/root rereads insufficient to establish that the name bound the returned generation (`crates/core/src/metadata/resolve.rs:823`, `crates/core/src/write.rs:179`, `crates/core/src/write.rs:288`).; T5 Judgment — Add seeded Tier-0 regressions for the new reuse and named-overwrite behavior — the added Tokio/redb scenarios do not discharge the repository's mandatory concurrency-test fidelity rule (`crates/server/tests/name_binding_across_id_reuse.rs:579`, `AGENTS.md:203`, `crates/dst/tests/network.rs:532`).; C4-ci — The captured run reached workspace tests but was killed after 7200 seconds; later dependency, conformance and DST completion is not evidenced. The independently passing stalled suite does not replace the full gate (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3761`, `reviewer-capacity.log:14`).; **The living doc overstates the guarantee.** `docs/design/architecture/06-runtime-view.md:31` (the new step-2 text) says a name deleted and its id handed to another object "answers 'no such object', never that object". It leaves out the empty-object exception that `resolve.rs:770-773` states and the probe above shows. Add the caveat, or drop it if the previous bullet gets closed.; **Errors about another object can come out before the binding check.** In `resolve.rs:812` (`decode(&root)?`) and `:816` (`serve(...).await?`), an error propagates before `pin.holds` at `:823` runs. Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x` whose `seg:` range is damaged while its root still names G_x. A GET of `bkt/a` then returns `x`'s typed `SegmentAbsent{nonce: <x's nonce>}` as a 500 instead of `NoSuchKey`. That names another object's group under `a`'s key, the outcome leg (D) calls a failure. The PUT has the same shape at `crates/core/src/metadata/ops.rs:580`: `retirement::judge` runs on the re-issued id's record before the dirent pin can turn the commit into `Conflict`, so an unretirable `x` makes the PUT of `bkt/a` fail with a terminal typed refusal about `x`, where a retryable `Conflict` belongs. Fix: on an error, re-check the name pin and treat a moved binding as a restart or `Conflict`.; **A typed error is lost on the restart.** `resolve.rs:812` decodes the root with raw `decode`. The base's restart decoded with `decode_root_record` (`resolve.rs:629`, typed `RootRecordUndecodable`). A segmented read that is superseded onto an undecodable root now raises an untyped error, against the doc's "every fault a resolve raises about an object's own bytes is typed". Low impact (the gateway answers 500 either way). Use `decode_root_record` at `:812`.; **The #686 ownership regression test now guards code no production path calls.** `crates/core/tests/streamed_read_chunk_map_ownership.rs:135,171,195,217` drive `resolve_chunk_map_owned` (`resolve.rs:540`), which no production code calls after this patch (grep finds only tests). The production streamed GET (`crates/server/src/lib.rs:675`) now goes through `resolve_named_chunk_map`, so nothing checks that the primary read path still *moves* a flat chunk list instead of copying it. Point a pointer-identity test at the shared owned step (`resolve_snapshot_owned`) or the named path.; `crates/core/src/metadata/resolve.rs:823`: The new validation treats repeated root bytes as proof of continuous generation identity, but empty objects have no unique chunk/group identity and can reproduce the same root after inode reuse (explicitly acknowledged at `crates/core/src/metadata/resolve.rs:770`). Separate name/root comparisons can therefore accept an unrelated empty generation and return its framing. Use a coherent, atomic validation of the name/root pair or an equivalent identity guarantee that covers empty objects. This corroborates the frozen T4 finding.; `crates/server/tests/name_binding_across_id_reuse.rs:939`: The size/ETag assertion does not distinguish ETags across the flat reuse fixtures. Their writes use `write_new_object` (`crates/server/tests/name_binding_across_id_reuse.rs:386`), whose plan leaves object metadata at its default, so both the intervening object and the replacement have `etag: None`. Returning the replacement's size with the intervening object's ETag would pass. Give the fixture generations distinct nonempty ETags and assert them in the flat HEAD, streamed, and ranged cases.; `crates/server/tests/name_binding_across_id_reuse.rs:579`: The new concurrent lookup and named-overwrite regressions run only as scripted Tokio/redb tests; the diff adds no seeded Tier-0 DST coverage. The standing test-fidelity rule explicitly requires that coverage for concurrent/destructive paths. Add seeded simulation coverage alongside these integration tests. This corroborates the frozen T4 finding.; **The new binding check does not cover repeating empty-object roots.** `crates/core/src/metadata/resolve.rs:823` validates the dirent and root through separate reads. Empty generations have no unique chunk identifier, and creation resets the version to 1 (`crates/core/src/write.rs:288`), so root bytes can repeat during inode reuse, as acknowledged at `crates/core/src/metadata/resolve.rs:770`. Both comparisons can pass without the requested name ever having bound the returned generation. HEAD and GET can consequently return another object's empty content and response metadata. Make the name/root validation atomic or otherwise safe against repeating values, and add an empty-generation regression asserting that foreign framing is never returned. This leaves the new isolation mitigation incomplete; it is not an accepted §14.8 disclosure. Threat model: §14.4 Information disclosure and §14.5 Cross-tenant read / traversal (namespace defence).; **The new concurrency defence lacks seeded abuse-case coverage.** `crates/server/tests/name_binding_across_id_reuse.rs:579` and the other new cases use scripted Tokio/redb hooks. The existing DST writer race still calls the inode-addressed overwrite and reads only after the writers finish (`crates/dst/tests/concurrency.rs:106`), so it does not establish binding preservation during reuse or resolver restart. Add seeded Tier-0 coverage of named reads and named overwrite commits racing binding changes, asserting that responses belong to the requested name and unrelated objects remain unchanged. Threat model: §14.6 Abuse-case tests and §14.7 Threat → test map; standing rubric: Test fidelity.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-. Deferred, not addressed here: 8 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
