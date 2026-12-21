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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (39 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.2% — 324 of 330 instrumentable changed lines executed (floor 80%); 330 of 710 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.47s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1246: keep named GET/HEAD and flat overwrites bound to the correct object during inode reuse, including segmented resolver restarts; no builder-fixable defect found, with prior-art confirmation and fitness-to-purpose sign-off outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The isolation invariant, restart control and repeated-reuse cases give falsifiable outcomes within an explicit scope (`brief.md:104`, `brief.md:122`; `crates/server/tests/name_binding_across_id_reuse.rs:17`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the regression test produced 33 assertion failures and 6 passes on the supplied base, establishing the defect rather than a build/setup failure (`reviewer-red.log:7`, `reviewer-red.log:297`). |
| C3 Change | PASS | The change stays within named lookup/overwrite correctness and its regression coverage; no persisted namespace, record kind or write-phase reordering crosses the STOP rule (`brief.md:129`, `crates/core/src/write.rs:367`, `crates/core/src/metadata/ops.rs:597`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 39/39 passes with Rust 1.96.0; the frozen full-CI log also reaches its successful final result, unlike earlier rounds (`reviewer-restored-green.log:51`, `reviewer-red-green.log:30`, `gate-logs/C4-ci.log:5946`). |
| C5 Causal adequacy | PASS | The binding proof covers restart, repeated empty roots and error attribution under the existing chunk/group identity contract; this addresses stale identity rather than masking an optional-capability/load-time failure (`crates/core/src/metadata/resolve.rs:844`, `crates/core/src/metadata/resolve.rs:930`, `crates/core/src/metadata/ops.rs:580`). |
| T1 Structure | PASS | One core lookup owns name-to-generation correctness, so gateway and CLI reads share its restart rules while maintenance retains intentional by-id access (`crates/core/src/metadata/resolve.rs:899`, `crates/core/src/read.rs:619`, `crates/server/src/lib.rs:684`, `crates/server/src/lib.rs:873`). |
| T2 Shape | PASS | Formatting, spelling, source hygiene and docs checks pass; the production ownership path retains its no-copy guarantee and living docs state the bounded coverage (`reviewer-scanners.log:6`, `reviewer-scanners.log:13`, `reviewer-related.log:98`, `docs/design/architecture/14-threat-model.md:108`). |
| T3 Runtime | PASS | Churn ends after four attempts and failed binding checks propagate their own errors; stable empty objects and valid same-name restarts remain readable in the passing controls (`crates/core/src/metadata/resolve.rs:809`, `crates/core/src/metadata/resolve.rs:949`, `crates/server/tests/name_binding_across_id_reuse.rs:1109`, `crates/server/tests/name_binding_across_id_reuse.rs:1414`). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the actual path-filtered investigation exposes only one synthetic commit and no remotes, so neither the supplied lineage nor clean patch-review passes establishes that audit (`reviewer-grounding.log:8`, `reviewer-grounding.log:14`, `brief.md:148`). |
| T5 Judgment | PASS | Scripted regression cases are complemented by seeded TiKV/FDB models and a 32-seed comparison that must expose failures in the old by-id composition; all eight concurrency tests pass independently (`crates/dst/tests/concurrency.rs:738`, `crates/dst/tests/concurrency.rs:763`, `reviewer-dst.log:255`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated isolation and added metadata-read/empty-object transaction cost meet deployment needs — functional and seeded tests establish correctness outcomes, not workload latency or operational acceptance (`crates/core/src/metadata/resolve.rs:725`, `crates/core/src/metadata/resolve.rs:935`, `docs/design/architecture/06-runtime-view.md:31`). |

The independent evidence supports the scoped fix. Source citations above resolve against the supplied `$PDCA_TARGET`; bundle and reviewer-log citations resolve against this report's directory. The target is the self-contained synthetic base `daa5e7783b4815bb7f1e4a56df5490bc17506f69`, labelled upstream base `870e2b836359a1c91856667e9e8ac803cf4e3dc7`, with the patch applied. The reproduced red result is for that supplied base, not a claim that the older brief reference `41ef9cf` was checked out. Stash/pop restored the tracked diff byte-for-byte (`reviewer-grounding.log:6`, `reviewer-grounding.log:16`, `reviewer-red-green.log:30`).

- **Independent execution:** `cargo +1.96.0 test --offline --locked -p wyrd-server --test name_binding_across_id_reuse` compiled and ran on both sides: 6 pass/33 fail without the fix, 39 pass after restoration. The named-lookup ownership test, four existing owned-resolution tests and two existing segmented gateway tests also pass (`reviewer-related.log:98`, `reviewer-related.log:112`, `reviewer-related.log:124`). The concurrency suite ran with `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50`; its explicit comparison also sweeps 32 seeds and requires both foreign reads and foreign overwrites from the old composition (`reviewer-dst.log:250`, `crates/dst/tests/concurrency.rs:772`).
- **Independent validators:** `typos` 1.48.0, pinned-toolchain formatting, docs lint, the 100-page render/link audit, `git diff --check`, the statics scanner, the three `ci-dry-run` hygiene guards and the 5-valid/6-invalid conformance vectors pass. The dry run is counted only for the guards it actually executes, not as full CI (`reviewer-scanners.log:1`, `reviewer-render.log:2`, `reviewer-related.log:139`, `reviewer-related.log:159`). The brief's named external dependency, `typos`, was exercised (`brief.md:140`, `reviewer-scanners.log:13`).
- **Causal and regression checks:** Nonempty roots are confirmed across the intervening name read; repeatable empty roots and record-specific errors require one atomic name/root observation. PUT also confirms missing/undecodable observations before attributing them, and preserves commit errors rather than relabelling uncertain writes as conflicts (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:749`, `crates/core/src/metadata/ops.rs:576`). Tests distinguish generations by nonempty ETags, assert the hooks fired, prove a valid segmented restart reads the successor group, and cover a name returning before an error is attributed (`crates/server/tests/name_binding_across_id_reuse.rs:98`, `crates/server/tests/name_binding_across_id_reuse.rs:588`, `crates/server/tests/name_binding_across_id_reuse.rs:1026`, `crates/server/tests/name_binding_across_id_reuse.rs:1493`).

The remaining gate-wide conclusions come from their frozen output, separately from the independent runs above:

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | Captured fmt/clippy/build/tests, dependency checks, conformance and DST complete successfully; this reviewer did not repeat the entire CI command (`gate-logs/C4-ci.log:5222`, `gate-logs/C4-ci.log:5276`, `gate-logs/C4-ci.log:5946`). |
| C4-verify | PASS | Captured output records 39 passing tests with the fix and 6 pass/33 fail without it, matching the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:304`). |
| C4-diff-cov | PASS | Captured coverage is 324/330 instrumentable changed lines, 98.2%; 380 other changed lines are unscored, so this is not total changed-line coverage (`gate-logs/C4-diff-cov.log:1233`, `gate-logs/C4-diff-cov.log:1252`). |
| C5-mutants | N/A | Scheduled for the settled round; the current pending row supplies no mutation result and is not counted as green (`check-gates.json:70`). |
| T4-batch-review | PASS | Three captured passes report no findings; the log establishes patch review, not affected-path prior-art research (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both configured feature-enabled clippy commands complete; this is compilation evidence, not a live-service run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The two human decisions in the main table remain advisory. The prior-art investigation has already been performed to the extent the supplied target permits; a human must supply the missing merged and closed/rejected-work evidence. No `INTEGRATION.md` is present in that target, so no additional project-specific human-only checklist can be extracted from it (`reviewer-grounding.log:77`). ListObjects' tracked deferral is settled and is not reopened (`crates/server/src/lib.rs:1164`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1246 (name resolution holds its binding), round 6

The fix holds up against every correctness attack I tried. One test-fidelity gap and two design-cost questions remain.

## What I re-ran

- **Red→green.** I rebuilt the patched tree in scratch and got `name_binding_across_id_reuse` 39/39 green. The frozen `gate-logs/C4-verify.log:304` shows 33 red and 6 green on the base. The 6 green are the controls (D′ ×2, G′, and the three "its name binds" controls), which matches the brief. The legs go through production entry points (`ObjectGateway` methods, `Gateway::get_object`, `cluster_store_get`), not copies of them.
- **Integration-suite mutants (all caught).** Each mutant was applied to the scratch copy, then reverted:
  - empty roots confirmed by two reads (`crates/core/src/metadata/resolve.rs:923`): the (G) legs fail
  - root re-read moved before the dirent re-read (`:935`): the (E′) legs fail
  - GET error check by dirent only (`:949`): 6 legs fail
  - `NamePin::prior` by dirent only (`:758`): 3 legs fail
  - PUT refusal check by dirent only (`crates/core/src/metadata/ops.rs:581`): 2 legs fail
  - `NAMED_ATTEMPTS = 1` (`resolve.rs:809`): (D), (D′) and (H) fail
  - `serve(record.clone(), …)` (`resolve.rs:924`): the #686 ownership test fails
- **DST mutants.** The seeded DST (deterministic simulation) race catches the order swap, a dirent-only confirmation, and a PUT without the name pin (`ops.rs:565`).

## Findings

- NEEDS-HUMAN [impl] — **The seeded DST has no real coverage of the empty-object case. Its "non-vacuous" proof is a count of code-path runs, not a check that the hazard was reached.** `crates/dst/tests/concurrency.rs:438` says the empty `x` generations are told apart "only by an atomic check", and `:757-761` / `:791` treat `atomic_confirms > 0` as proof the empty case was met.
  - **Concrete failing case:** at `crates/core/src/metadata/resolve.rs:933`, keep sending `pin.binds(..)` but ignore its answer and confirm with the two plain reads (`pin.holds && root re-read`). All three DST tests then pass: `named_reads_…_sim_tikv` and `…_sim_fdb` at `MADSIM_TEST_NUM=50`, plus the 32-seed twin sweep, with `foreign_answers: 0`. Only the integration (G) legs catch it.
  - With the atomic check removed outright (`root_can_repeat(..) && false`), the DST's property checks also stay at zero. The run fails only because `atomic_confirms` drops to 0, so the count measures whether the code ran, not whether the property held. That is the rubric's "count-based assertion that can pass while the property fails", on a path the rubric says needs seeded Tier-0 coverage.
  - **Fix:** add a demonstrated-red twin that confirms empty roots by two reads and must reach `foreign_answers > 0` on the same seeds. To get there, tune the churn so the hazard is reachable: consecutive empty `x` rounds, and holds that can be near zero. Then replace the `atomic_confirms > 0` gate with that twin.

- NEEDS-HUMAN [human] — **A GET or HEAD of an empty object now does a durable write.** `resolve.rs:932-933` → `NamePin::binds` (`:728`) commits a batch that only has preconditions.
  - **redb:** that commit is `begin_write` + `txn.commit()` (`crates/metadata-redb/src/lib.rs:298-325`). redb 4.6 has no shortcut for an empty commit: it writes the header and fsyncs anyway (`redb-4.6.0/src/tree_store/page_store/page_manager.rs:1850-1915`). Measured on a file-backed store on local NVMe, `resolve_named_record` takes **242 µs for an empty object against 28 µs for a non-empty one (about 8.6×)**. It also now waits behind every PUT for redb's single write lock.
  - **TiKV:** the same check runs `get_for_update` on the dirent and inode keys (`crates/metadata-tikv/src/lib.rs:1386-1394`). So a HEAD takes pessimistic locks (locks held until the transaction ends) that writers of that key then wait on. I did not measure this on a live cluster.
  - **Why it matters:** zero-byte objects are common in S3 use. Folder markers such as `photos/` are an example, and clients HEAD them often. `resolve.rs:726` accepts the cost because it is "spent only there".
  - **Root cause:** the `MetadataStore` seam has no atomic multi-key read. The options are a snapshot multi-get on the trait (a seam change at ADR level), making empty roots non-repeatable (a persisted field, which hits the STOP rule), or accepting the cost. That is a fitness-to-purpose call for a human.

- NEEDS-HUMAN [human] — **A flat object that stays bound but is overwritten often now fails reads where the base served them.** The non-empty confirmation (`resolve.rs:935`) cannot tell an overwrite from an id re-issue, so every overwrite inside the window forces a restart.
  - **Probe** (scratch-only test using the suite's `Hooked` wrapper): before every record read, overwrite `bkt/a`'s record in place (version + 1, dirent untouched). HEAD of `bkt/a` then returns `Err("the name's binding kept changing under the read after 4 attempts")` after 8 hook firings. The S3 layer maps that to a 500. The base `committed_inode` served the record it read, which is a version the name really bound.
  - Segmented objects already behaved this way through `MapResolutionUnstable`. For flat objects it is new, and it softens decision 7(h) ("an overwrite met mid-resolve is served").
  - The error text (`resolve.rs:797`) is wrong for this case: the binding never changed, only the record did.
  - This has the same root cause as the bullet above (no atomic pair read), so it is the same decision.

- NEEDS-HUMAN [human] — **Two uncovered paths are named in the docs with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload still report errors about whatever record sits at the name's id, without checking the name bound it. For example, a DELETE of `bkt/a` racing an id re-issue can return `x`'s typed `UnretirableGeneration`. Unlike the listing (`// deferred: #1244`), these carry no issue number. Under the rubric, only "Deferred — tracked in #N" settles a deferral. Someone needs to file an issue and cite it here, unless this is already one of the held deferred findings.

## Attempted and could not refute

- **Two-read confirmation for non-empty roots** (`resolve.rs:935`). It relies on a non-empty root never coming back at the same id for another object. I checked:
  - chunk ids are a random per-minter epoch plus a sequence (`crates/server/src/lib.rs:516-534`)
  - CopyObject is refused (`crates/server/tests/s3_copy_object_guard.rs`)
  - the staged supersede flip keeps the id (`crates/core/src/staged_publication.rs:1062-1064`)
  - `rename` needs the target name absent (`crates/core/src/metadata/ops.rs:80-96`)

  None of these lets another object's non-empty root come back at the id.
- **The `Gone` arm** (`resolve.rs:942`, which diff-cov lists as never run) answers "no such object" without going back to the name. This would be wrong only if some commit moved a name to a new id and deleted the old record in one step. None does (same paths as above), so not-found always falls at a moment when the name was unbound.
- **PUT error → `Conflict`** (`ops.rs:576-586`). Nothing inside `superseding_leased_batch` commits (`crates/core/src/metadata/retirement.rs:255-337`), so a write with an unknown result can never be reported as a clean `Conflict`. Errors from `binds` itself pass through with `?`.
- **Reviewer verdict.** I found no gate row in `check-gates.json` that the evidence fails to back up. The one overclaim is the DST "not vacuous" text, covered by the first bullet.

Scratch work (the tree copy, build caches, and probe files) was under `$PDCA_SCRATCH/pdca-adversary-1246-work` and was removed afterwards. `$PDCA_TARGET` was not modified.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the supplied diff and brief against the read-only target source, including the shared lookup, overwrite preparation, gateway callers, and regression assertions. Validation relied on frozen gate evidence: full CI passed, all 39 focused tests passed, seeded DST tests passed, and instrumentable diff coverage was 98.2%. No builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object bytes and response metadata, namespace bindings/chunk maps, atomic publication and fragment-retirement safety. Boundaries: gateway (L1) → namespace/metadata (L2/L4), object isolation (§14.1–§14.2).

No security findings. This diff strengthens name-binding protection; no weakened defence or missing abuse-case test was identified within scope.

- Named reads validate the binding before returning a generation, restart from the name, and fail closed when validation fails. Empty roots and object-specific errors receive an atomic name/root check (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:909`). This implements §14.5 “A name's id issued again under a read or write of that name.”
- Named overwrites add the dirent precondition while preserving bucket fences, lease guards, root comparison and retirement in the publication batch (`crates/core/src/metadata/ops.rs:565`, `crates/core/src/metadata/ops.rs:610`). No weakening found against §14.5 Torn write / half-commit, Premature GC, or bucket-deletion races.
- The regression tests cover reuse, repeated empty roots, segmented restarts and error isolation; seeded concurrency tests assert that foreign reads and overwrites remain zero (`crates/server/tests/name_binding_across_id_reuse.rs:1050`, `crates/server/tests/name_binding_across_id_reuse.rs:1357`, `crates/server/tests/name_binding_across_id_reuse.rs:1991`, `crates/dst/tests/concurrency.rs:738`). The updated §14.7 test map matches this coverage.

Read-only review. Frozen evidence reports 39 passing focused regressions and passing CI/DST checks; no builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm prior art for all 13 affected paths against merged history and closed/rejected work — the actual path-filtered investigation exposes only one synthetic commit and no remotes, so neither the supplied lineage nor clean patch-review passes establishes that audit (`reviewer-grounding.log:8`, `reviewer-grounding.log:14`, `brief.md:148`).
- [x] Validation — fitness-to-purpose — Decide whether the demonstrated isolation and added metadata-read/empty-object transaction cost meet deployment needs — functional and seeded tests establish correctness outcomes, not workload latency or operational acceptance (`crates/core/src/metadata/resolve.rs:725`, `crates/core/src/metadata/resolve.rs:935`, `docs/design/architecture/06-runtime-view.md:31`).
- [x] **The seeded DST has no real coverage of the empty-object case. Its "non-vacuous" proof is a count of code-path runs, not a check that the hazard was reached.** `crates/dst/tests/concurrency.rs:438` says the empty `x` generations are told apart "only by an atomic check", and `:757-761` / `:791` treat `atomic_confirms > 0` as proof the empty case was met.
- [x] **A GET or HEAD of an empty object now does a durable write.** `resolve.rs:932-933` → `NamePin::binds` (`:728`) commits a batch that only has preconditions.
- [x] **A flat object that stays bound but is overwritten often now fails reads where the base served them.** The non-empty confirmation (`resolve.rs:935`) cannot tell an overwrite from an id re-issue, so every overwrite inside the window forces a restart.
- [x] **Two uncovered paths are named in the docs with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload still report errors about whatever record sits at the name's id, without checking the name bound it. For example, a DELETE of `bkt/a` racing an id re-issue can return `x`'s typed `UnretirableGeneration`. Unlike the listing (`// deferred: #1244`), these carry no issue number. Under the rubric, only "Deferred — tracked in #N" settles a deferral. Someone needs to file an issue and cite it here, unless this is already one of the held deferred findings.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] external dependency: target merged history in the reviewer's checkout — the reviewer's copy of the target is one synthetic commit with no remote, so it cannot confirm prior art across the 13 affected paths (T4 Contribution, rounds 1–5); confirm the audit above (real history, 1312 commits, plus the live tracker) at sign-off.
- [x] builder-declared external dependency `target merged history in the reviewer's checkout` was REFUTED deterministically — its detect cmd (`test "$(git -C ../wyrd rev-list --count HEAD)" -gt 1 && git -C ../wyrd remote get-url origin >/dev/null`) exited 0, so the dependency is present and full Check ran (#341); weigh the builder's claim against the review before accept
- [x] **The stated HEAD reproduction pauses too late to support its claimed result.** `brief.md:97-100` says to pause “after `committed_inode`” and predicts replacement metadata on resume. That function has already returned an owned record (`crates/core/src/read.rs:586-592`); HEAD constructs its response from that record without another store read (`crates/server/src/lib.rs:855-863`). Replacement after the function returns does not change this response. Withdraw or correct this reproduction claim; it is inconsistent with the brief's earlier hook description and cannot substantiate the promised baseline failure.
- [x] **The literal fixture names cannot reach the trait-method checks.** `brief.md:38-45` specifies `dirent_key(ROOT, "a")` and reuses that hook for streamed GET, ranged GET, and HEAD. Those methods first call `container_exists`, which rejects a key without `/` and requires an existing container record (`crates/server/src/lib.rs:430-436`, `:646`, `:742`, `:854`). As written, these operations return `NoSuchContainer` before the hook fires, contradicting the hook-fired and assertion-red requirements. Specify fixture addressing and container prerequisites consistent with the API, and distinguish setup failure from the intended behavioral assertion.
- [x] **Leg D's fixture conflicts with the public unlink contract.** `brief.md:49` removes the segmented rows before unlinking the still-segmented object. Public `unlink` judges retirement before committing (`crates/core/src/metadata/ops.rs:194-213`): without a routing marker it rejects segmented removal; with one it requires the generation's segments to be present (`crates/core/src/metadata/retirement.rs:265-269`, `:365-373`). Thus a public unlink cannot complete the stated setup after those rows are removed. Clarify whether “unlinks” denotes raw fixture mutation or the production operation, and require successful fixture establishment before accepting any read error as a valid outcome.
- [x] **Leg D's restart oracle does not prove a restart.** `brief.md:51-52` equates a post-segment `inode_key(N)` read with entering the restart. However, `root_dropped` itself reads that key to classify retirement (`crates/core/src/metadata/resolve.rs:136-147`), before the separate restart entry (`:605-610`); even a complete segment read invokes this check (`:378-379`). Since the brief also accepts errors, this observation can pass when resolution stops before restarting. Require evidence that distinguishes retirement classification from the restart whose binding preservation the criterion promises to verify.
- [x] **Flat GET/HEAD of a key being overwritten now fails where the base served it.** `crates/core/src/metadata/resolve.rs:823` answers only if the root's bytes are unchanged across the dirent re-read, and `:804` allows 3 attempts. An in-place overwrite of the *same* name changes the root bytes (version goes up), so it now costs an attempt. Probe `adv_hot_overwrite_head_still_served`: `bkt/a` stays bound to N throughout, and each root read is preceded by an overwrite of `bkt/a` (version+1, same chunks). **Base: HEAD answers size 12. Patch: `NameBindingUnstable` ("the name's binding kept changing under the read after 3 attempts").** The gateway does not classify that type (`crates/gateway-s3/src/error.rs:218`), so it becomes a 500. The minimum trigger is one overwrite inside each of the 3 confirm windows (about 2 metadata round trips each), which is reachable for a hot key on TiKV/FDB. Before this patch a flat read never restarted. For segmented objects the budget also drops from 1 resolve + 3 restarts (`resolve.rs:623` loop after the first pass) to 3 in total. Every flat GET and HEAD also pays 2 extra metadata reads (dirent + root re-read). Decision 7(h) says "an overwrite met mid-resolve is served"; here it is reported as an error. The fix needs a human call: accept this trade, split or raise the budget for "dirent held, root moved", or add a snapshot-read seam. The fixed scripted hooks in the new test cannot surface this. A seeded run with a concurrent overwriter would (see the DST bullet).
- [x] **Empty-object ABA reproduced: GET/HEAD of `bkt/a` answer an empty object `bkt/a` never bound.** `resolve.rs:823`, a gap the code doc admits at `:770-773`. Probe `adv_empty_aba_head` / `adv_empty_aba_get` is the (F) hook (`arm_on_record(every=true, reissue(a→x), reissue(x→a, A2))`) with `bkt/x` written **empty**. Both `x` records are byte-identical, `{"size":0,"chunk_map":[],"state":"Committed","version":1}`, because `write_new_object` stamps no etag or `modified`. So the root re-read matches, and **HEAD answers size 0 and GET answers 0 bytes for `bkt/a`**, while `bkt/a` binds the 16-byte A2 at the end. This also fails on the base, so it is not a regression. But the brief's invariant ("on every path") is not met, and the T4 batch finding at `resolve.rs:823` is real, not theoretical. The trigger needs 4 re-issues of N inside one lookup. The harm is a wrong answer (existence and emptiness), not another object's bytes. Empty objects are common (S3 "folder" markers), and CLI-written ones are always byte-identical. No read-only check can close this. Options: accept and document it; confirm with a require-only commit of `{dirent, root}`; or add a consistent multi-key read to `MetadataStore`, which is a seam change (ADR-0010/0016).
- [x] **Seeded DST coverage** (rubric "Test fidelity"; the blocking T4 batch finding at `name_binding_across_id_reuse.rs:579`). The new read loop (`resolve.rs:795-830`) and the name-pinned overwrite are covered only by fixed scripted interleavings. The hot-overwrite failure in the first bullet shows this matters. Whether the rubric's "new destructive or concurrent path" MUST covers a read-side retry loop is a scope call.
- [x] **C4-ci is unverifiable because of the gate environment, not the patch. Verdict provisional.** `gate-logs/C4-ci.log:3761-3770`: the run hung in `request_capacity_planes.rs`, and the hung tests include d-server-only ones (`the_capacity_plane_reports_a_forced_load_shed`) that never touch the changed code. Here, on the patched tree, that file passes 7/7 in 0.21 s. I also ran the 29 wyrd-server test files CI never reached (including `segmented_object_read`, `s3_head_object`, `s3_range_conditional` and `s3_object_metadata`): 290 passed. wyrd-core and wyrd-dst (non-madsim): 744 passed. fmt, clippy and build passed in the CI log before the hang. I did **not** run doc tests, the madsim DST step, `cargo deny` or the conformance step, so re-run the gate somewhere that works.
- [x] T5 Judgment — Obtain the scheduled settled-round mutation evidence—the non-gating C5-mutants row is pending and has no log, so surviving-mutant judgment remains open (`check-gates.json:69`).
- [x] C5-mutants — Supply the settled-round result—this row is pending, has no log key or captured output, and no mutation run was independently completed (`check-gates.json:69`).
- [x] **GET and HEAD now write to the metadata store for every zero-byte object.** `resolve.rs:861-862` calls `NamePin::binds` (`resolve.rs:727`), which is a real commit.
- [x] **Flat-object GET/HEAD can now fail when the same key is overwritten often.**
- [x] **A flat object that is only being overwritten can now fail GET and HEAD.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root by reading it a second time, and `:955` gives up after `NAMED_ATTEMPTS` (`:809`, 4 tries). If an overwrite of the *same* name lands between the two root reads on every try (no delete, no id reuse), the read ends in `NameBindingUnstable`, which the S3 layer answers as a 500. I reproduced this with a scratch probe: a redb wrapper that commits a new version of the same object after each read of `inode_key(N)`. Both `resolve_named_record` and `resolve_named_chunk_map` returned "the name's binding kept changing under the read after 4 attempts". On the base, a flat map never restarted, so the record that was read got served. Decision 7(h) says an overwrite met during a read is served. This is fail-closed, not a leak. But it is a new failure mode on the most common object shape, and no test covers it: (D′) does one overwrite, and the DST counts `unstable` without bounding it (`crates/dst/tests/concurrency.rs:615`). Fixing it means either a snapshot read of several keys at once in the store interface or accepting the cost. That is a design decision.
- [x] **Reads of empty objects now commit, which costs a durable write on redb and takes locks on TiKV.** For an empty root, `resolve.rs:933` confirms through `NamePin::binds` (`:728`), which is a commit.
- [x] **Gaps disclosed out of scope with no tracking issue.** `docs/design/architecture/14-threat-model.md:108` (and the new text in section 6.2, step 2) lists DELETE and CompleteMultipartUpload as "not yet covered". Only the object listing cites an issue (#1244). The rubric's out-of-scope rule asks for an issue reference. File one and cite it there, so these two known gaps do not get lost.
- [x] **Reads of a flat object now fail under overwrite churn, where base served them.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root only if it is byte-equal after the dirent re-read (the dirent is the name's directory entry). Any overwrite in that window fails the attempt, and after `NAMED_ATTEMPTS` (= 4, `resolve.rs:809`) the read errors.
- [x] **The empty-object check makes every GET or HEAD of a zero-byte object a write transaction.** The call is `resolve.rs:933`, which goes to `NamePin::binds` at `resolve.rs:728-735`. I measured 300 HEADs per key on file-backed redb, same machine:
- [x] **C4-ci "unverifiable" looks like an environment stall, not a patch defect.** The frozen run hangs in `custodian_day_one` (`gate-logs/C4-ci.log:3415-3432`). The same suite passes on the patch here: 15/15 in 0.18 s. I also re-ran the core and server suites, the whole DST tier and the DST clippy step, and all pass. I did not re-run the workspace test crates after `custodian_day_one`, `cargo-deny`, `cargo-machete`, or the conformance step. This gate blocks merges, so the call on it stays with the human.
- [x] **Reads of an empty object now issue a commit, and on the TiKV model concurrent readers make each other fail.** `crates/core/src/metadata/resolve.rs:932-933` confirms an empty root with `NamePin::binds` (`resolve.rs:728`), which is a `store.commit` carrying only preconditions. On TiKV that commit takes a pessimistic `get_for_update` lock on the dirent key and the inode key (`crates/metadata-tikv/src/lib.rs:1391`). The sim TiKV model locks the same set (`crates/dst/tests/support/mod.rs:203-206`), and any commit that meets a held lock answers `Conflict` (`:318-327`). `resolve_named` reads that `Conflict` as "the binding moved" and starts over, then gives up after 4 attempts (`resolve.rs:809`). **Concrete failing case, reproduced:** in a scratch copy I added a probe to `crates/dst/tests/concurrency.rs`. It creates one empty `a` on `SimTikvMetadataStore`, makes no writes, and runs 8 concurrent readers × 20 `resolve_named_record` calls through the file's own `Jittered` wrapper, at seeds 0..32. Result: `reads=5120 served=5102 unstable=18 binding_commits=6673`. That is 18 HEADs of an object nobody touched answering `NameBindingUnstable` (a 500), and about 1,550 extra commits caused only by readers colliding with each other. On the base these reads never committed, so they could not fail this way. By the same model, a reader's locks can also make a concurrent PUT or DELETE of that empty object lose with `Conflict`. I did not measure that. The in-repo race misses all of this for two reasons: it counts `NameBindingUnstable` as an acceptable outcome (`crates/dst/tests/concurrency.rs:615`), and its only empty object is the short-lived `x`, never a stable, popular `a`. Zero-byte keys are common in S3 use (directory markers, health-check objects), so this is a fitness-to-purpose question. The options all touch the store interface or its meaning: (a) accept the cost and document it; (b) define a precondition-only batch as a lock-free snapshot check on every backend, sim models included; (c) add a consistent multi-key read to the `MetadataStore` interface; or (d) at minimum, stop counting a confirm `Conflict` that a re-read shows to be unchanged against the attempt budget. One caveat: real TiKV may wait for the lock rather than fail at once. The real-cluster failure rate is therefore not established, but the DST model, which the project treats as the authority, says it fails. On redb the same confirm is a serialized write transaction (`crates/metadata-redb/src/lib.rs:298-323`). The patch's doc admits that cost. It does not mention the contention.
- [x] **Two known gaps are documented with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload "are not covered yet". Both still report an error about whatever record now sits at the name's id without checking that the name bound it: `unlink`'s `retirement::judge` at `crates/core/src/metadata/ops.rs:194`, and `read_target` at `crates/core/src/multipart/complete.rs:1961`. Concrete case: `bkt/a` is deleted and its id N is re-issued to a segmented `bkt/x`, with no orphan-identity marker. A DELETE of `bkt/a` that read the dirent before the change then fails with `SegmentedMapUnsupported` about `bkt/x`, instead of `Conflict` or a retry. Neither verb can write to the other object, because both commits pin the dirent. ListObjects carries `deferred: #1244`, but these two gaps have no issue number. Under the rubric's deferral rule they need one before they count as settled. Whether they belong in this PR's scope is a human call. The brief's scope list names neither.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up getwyrd/wyrd#1260: confirm a name's binding without a write or a churn failure (empty-object commit cost, overwrite churn 500s — the two-key-read design).
- Follow-up getwyrd/wyrd#1261: implementation leftovers — reader collisions use up retries, wrong churn error text, DST empty-object proof is count-based, mutation run outstanding.
- Follow-up getwyrd/wyrd#1262: DELETE and CompleteMultipartUpload report errors about a re-issued id's record; cite it in the docs/PR.
