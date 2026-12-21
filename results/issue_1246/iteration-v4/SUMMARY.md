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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (33 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.6% — 322 of 330 instrumentable changed lines executed (floor 80%); 330 of 702 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1246/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.56s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1246: keep GET/HEAD and flat PUT bound to the requested object's generation across inode-id reuse, including segmented resolver restarts.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The isolation invariant, adversarial interleavings, permitted outcomes and persistence/phase-order limits are explicit and falsifiable (`brief.md:30`, `brief.md:104`, `brief.md:129`). |
| C2 Reproduction (red pre-fix) | PASS | Independent production-only stash reproduced assertion-red: 28 failed and 5 control cases passed on the supplied pre-fix base, with the regression tests retained (`reviewer-red.log:510`, `reviewer-grounding.log:15`). |
| C3 Change | PASS | The repair stays within named reads and flat overwrites without a new persisted namespace or reordered write phases; living architecture and the agreed listing deferral are present (`crates/core/src/metadata/ops.rs:563`, `crates/core/src/write.rs:367`, `docs/design/architecture/06-runtime-view.md:31`, `crates/server/src/lib.rs:1164`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a completed required CI run — independent red→green passes all 33 tests, but frozen full CI timed out after 7200 seconds; the isolated custodian-suite pass cannot establish completion of the remaining checks (`reviewer-green-pinned.log:43`, `gate-logs/C4-ci.log:7`, `reviewer-custodian.log:23`). |
| C5 Causal adequacy | PASS | The observed races are addressed at ownership validation, including repeated empty roots, restart identity and stale-error attribution; confirmation failure cannot authorize an object-specific answer (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:931`, `crates/core/src/metadata/ops.rs:580`, `reviewer-green-pinned.log:43`). |
| T1 Structure | PASS | Named reads share one core resolution loop and owned snapshot step, while maintenance retains its intentional by-id entry; backend dependency direction stays unchanged (`crates/core/src/metadata/resolve.rs:571`, `crates/core/src/metadata/resolve.rs:878`, `crates/core/src/metadata/resolve.rs:899`). |
| T2 Shape | PASS | The shared preparation and resolution helpers avoid divergent correctness logic, and independent formatting, spelling, whitespace and docs checks pass (`crates/core/src/metadata/ops.rs:597`, `crates/core/src/metadata/resolve.rs:899`, `reviewer-scanners.log:1`). |
| T3 Runtime | PASS | Lookup churn is limited to four attempts, framing follows the resolved generation, and the named path preserves chunk-buffer ownership; relevant runtime and pointer-identity checks pass (`crates/core/src/metadata/resolve.rs:809`, `crates/server/src/lib.rs:778`, `reviewer-ownership.log:97`, `reviewer-ownership.log:110`). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by all 12 affected file paths against merged history and closed/rejected work — the actual path-filtered investigation finds only one synthetic commit and no remote; the supplied lineage cannot establish that audit (`reviewer-grounding.log:9`, `reviewer-grounding.log:14`, `brief.md:148`). |
| T5 Judgment | PASS | The new tests distinguish foreign bytes and ETags, exercise restored-name error attribution, preserve successful restarts, and add non-vacuous seeded coverage on both simulated backends; independent concurrency tests pass (`crates/server/tests/name_binding_across_id_reuse.rs:1432`, `crates/dst/tests/concurrency.rs:734`, `crates/dst/tests/concurrency.rs:763`, `reviewer-dst.log:256`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the scoped isolation guarantee and added metadata I/O meet deployment needs — functional tests establish behavior, not operational fitness; the documented boundary excludes listing and DELETE/CompleteMultipartUpload error attribution (`brief.md:122`, `docs/design/architecture/14-threat-model.md:108`, `crates/core/src/metadata/resolve.rs:843`). |

No new builder-fixable defect was established. Human clearance remains necessary for complete CI evidence, the affected-file prior-art audit, and fitness-to-purpose. The CI timeout is an evidence/host caveat, not a confirmed patch defect.

The independent checks support the implementation verdicts:

- **Red→green is reproduced on Rust 1.96.0.** In the disposable target, I stashed the six changed production files, kept the tests, ran `cargo test --locked --offline -p wyrd-server --test name_binding_across_id_reuse`, restored the stash, and reran the same command. Results were 28 failures/5 passes, then 33 passes. The restoration completed, and the supplied patch still passes its reverse-application check (`reviewer-red.log:1`, `reviewer-red.log:510`, `reviewer-green-pinned.log:1`, `reviewer-green-pinned.log:43`, `reviewer-stash.log:23`, `reviewer-grounding.log:19`). The supplied synthetic base identifies `870e2b836359a1c91856667e9e8ac803cf4e3dc7`; this is the base actually tested, rather than the older SHA in the brief.
- **The concurrency and allocation regressions run.** `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --locked --offline -p wyrd-dst --test concurrency` passes all eight tests, including both named-backend races and the embedded 32-seed comparison against the by-id behavior. The named allocation test passes, as do all four existing owned-map tests (`reviewer-dst.log:1`, `reviewer-dst.log:256`, `reviewer-ownership.log:97`, `reviewer-ownership.log:110`). This discharges the touched Tier-0 test-fidelity requirement (`AGENTS.md:203`).
- **The declared external tool was exercised.** `typos`, `cargo fmt --all -- --check`, `git diff --check`, and the repository docs linter all pass independently (`reviewer-scanners.log:1`). No tool alias or replacement was used. The runtime binding checks are ownership validation, not capability probes concealing an eager/load-time side effect.

The frozen gate evidence has these limits and outcomes:

- **C4-ci remains incomplete.** Its log shows spelling, docs render/link audit, formatting, clippy and build progressing into workspace tests, then a timeout during `custodian_day_one`; it contains no completed full-gate verdict (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:573`, `gate-logs/C4-ci.log:3415`). Independently, all 15 tests in that suite pass with CPU affinity restricted to four available cores (`reviewer-custodian.log:1`, `reviewer-custodian.log:23`). That supports a plausible host/resource caveat but does not prove the timeout's cause or replace full CI. The synthetic target also lacks the advisory-db gitlink required to reconstruct the complete dependency audit (`reviewer-grounding.log:17`, `xtask/src/main.rs:2012`). A complete run in the full gate environment is still owed.
- **C4-verify and C4-diff-cov have substantive passing evidence.** The former matches the independent 28-failure/33-pass result (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:264`). The latter reports 322/330 instrumentable changed lines executed, 97.6%, across 903 tests; another 372 changed lines were unscored. This is the frozen measurement, not an independently recomputed coverage percentage (`gate-logs/C4-diff-cov.log:1230`, `gate-logs/C4-diff-cov.log:1248`).
- **T4-batch-review and host-tikv have passing frozen evidence.** Three review passes report no findings. Both requested TiKV-feature clippy compilations finish successfully; those are compile results, not evidence of live TiKV execution (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution: N/A at Check.** The log explicitly defers the undrafted contribution artifacts to the mandatory publish-time audit. This creates no human-clearance finding (`gate-logs/T4-contribution.log:10`). **C5-mutants: N/A this round** because its non-gating run is scheduled for the settled round; no mutation result is claimed (`check-gates.json:70`).

Source citations above are grounded in the supplied `$PDCA_TARGET`; bundle and reviewer-log citations are relative to this report's directory. The patch reverses cleanly against that target. The path-filtered history investigation is recorded directly, and no `INTEGRATION.md` was supplied in the target (`reviewer-grounding.log:14`, `reviewer-grounding.log:19`, `reviewer-grounding.log:21`). ListObjects remains settled under its explicit `deferred: #1244` marker; no DCO finding or out-of-scope repair is raised.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1246 (a resolved id is used only while its name binds it)

**Verdict: I could not break the core safety property.** I did find three uncovered arms
whose mutants survive (one of them is a rubric defect class), one availability regression
under overwrite churn, and a large per-read cost on empty objects.

## What I re-ran

I worked in a scratch copy of `$PDCA_TARGET` with the patch applied, and in a second copy
with the production files reverted to base. The scratch copies are now removed.

- `name_binding_across_id_reuse`: 33/33 pass on the patch. The red side is in the frozen
  `gate-logs/C4-verify.log`: 28 fail on base, and the 5 that pass are the by-design controls.
- `cargo test -p wyrd-server -p wyrd-core`: everything passes on the patch.
- The whole DST tier (`--cfg madsim`, `MADSIM_TEST_NUM=50`, all 12 `wyrd-dst` test binaries)
  plus `cargo clippy -p wyrd-dst --all-targets`: pass. That includes the new seeded race
  `named_reads_and_overwrites_never_reach_the_other_object_{sim_tikv,sim_fdb}` and its by-id
  red twin. The frozen C4-ci run never reached this tier.

## Refutation attempts that failed (the fix held)

- **Can a non-empty root's bytes come back?** If they could, the two-read check at
  `crates/core/src/metadata/resolve.rs:935` would be unsound. Both CLI put paths now mint
  random-epoch chunk ids (`crates/server/src/cli/put_get.rs:108`,
  `crates/server/src/cli/store.rs:375`). CopyObject is refused. A placement move by the
  custodian (the background maintenance service) can repeat a root's bytes, but only while
  the same object stays at the id, so the name still binds it. I found no path that writes
  another object's non-empty root bytes at the same id.
- **Does the overwrite leak writes outside its pinned batch?** `retirement::judge`/`retire`
  (`crates/core/src/metadata/retirement.rs:255-337`) only read and build the batch. Nothing
  is committed before the batch that carries the name pin.
- **Is the atomic check atomic on each backend?** Yes. redb checks the preconditions inside
  one serialized write transaction (`crates/metadata-redb/src/lib.rs:298-324`), and TiKV uses
  locking reads inside one transaction (`crates/metadata-tikv/src/lib.rs:1386-1404`).
- **Do the tests drive production code?** Yes. The tests call the real `Gateway` over real
  redb. The DST readers call `resolve_named_record`, `resolve_named_chunk_map` and `read_path`
  directly. The DST overwriter rebuilds the gateway's PUT composition by hand, but server
  leg (A) covers the real `put_object`.

## Findings

- NEEDS-HUMAN [impl] — **Three new arms are untested. A mutant of each survives the full
  `wyrd-core` + `wyrd-server` suites** (frozen diff-cov also lists these lines as MISS):
  - `crates/core/src/metadata/resolve.rs:928`: change `Err(err) => Err(err.into())` to
    `Err(_) => return Ok(None)` and every test stays green. That includes all 33 new tests,
    `segmented_object_read` and `gateway_recover_totality`. Under that mutant, a GET or HEAD of
    a bound name whose root record will not decode answers `NoSuchKey`. That is the silent
    skip that the rubric's *Absent or unsupported entries* class and the *Metadata validation
    boundaries* rule both forbid.
  - `crates/core/src/metadata/resolve.rs:919`: change `decode_root_record(&root)` to a raw
    `decode::<InodeRecord>(&root)` and it survives. So the round-1 "typed, not raw" fix has
    nothing guarding it.
  - `crates/core/src/metadata/ops.rs:582`: change the confirmed `Err(refusal)` to
    `Ok(CommitOutcome::Conflict)` and it survives. Under that mutant, a PUT of `bkt/a` over its
    own unretirable segmented generation answers a retryable `Conflict` forever instead of the
    typed refusal, so a client retries without end.

  Fix: add a GET leg and a HEAD leg over a bound `bkt/a` whose root is undecodable bytes,
  asserting the typed `RootRecordUndecodable`. Add a PUT leg over a bound, unretirable
  segmented `bkt/a` with no hook, asserting the typed refusal and not `Conflict`.
- NEEDS-HUMAN [human] — **Reads of a flat object now fail under overwrite churn, where base
  served them.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root only if it
  is byte-equal after the dirent re-read (the dirent is the name's directory entry). Any
  overwrite in that window fails the attempt, and after `NAMED_ATTEMPTS` (= 4,
  `resolve.rs:809`) the read errors.

  Probe: a flat `bkt/a`, plus a hook that overwrites `bkt/a` in place before each read of N's
  record (same id, the name never moves, done with `write::commit_overwrite`):
  - **Patch:** `head_object` (`crates/server/src/lib.rs:868`) and `get_object` (`:491`) both
    return `Err("the name's binding kept changing under the read after 4 attempts")`.
  - **Base:** both return `Ok`, with the 16-byte new generation.

  Base never failed a flat read under overwrites, because a flat root is one atomic value.
  The schedule is adversarial: it needs an overwrite in four windows in a row, each two
  store round-trips long. Still, on a networked store, a key that is PUT more often than
  that window now gets 500s on GET and HEAD. The runtime doc (`06-runtime-view.md:31`,
  "a name overwritten under it serves the new generation") holds only for a single
  overwrite. Removing this needs either a snapshot read of dirent and root together, which is
  a store-trait change, or accepting the trade-off. That is a design call.
- NEEDS-HUMAN [human] — **The empty-object check makes every GET or HEAD of a zero-byte
  object a write transaction.** The call is `resolve.rs:933`, which goes to `NamePin::binds`
  at `resolve.rs:728-735`. I measured 300 HEADs per key on file-backed redb, same machine:

  | Build | Empty object | Non-empty object |
  |---|---|---|
  | Patch | 194–216 µs | 28 µs |
  | Base | 14 µs | 22 µs |

  That is about 14× slower for empty objects. Each check is also a serialized write
  transaction, so it queues with real writers. On TiKV the check takes `get_for_update`
  locks on the dirent and the root (`crates/metadata-tikv/src/lib.rs:1391`). So HEAD traffic
  on an empty key can make a concurrent PUT or DELETE of that key lose with `Conflict`. I got
  this from reading the code; I did not measure it. Common S3 tools HEAD zero-byte "directory
  marker" objects all the time. The doc comment at `resolve.rs` (`NamePin::binds`) mentions
  the redb cost but not the TiKV lock contention. Whether this cost is acceptable is a human
  call.
- NEEDS-HUMAN [human] — **C4-ci "unverifiable" looks like an environment stall, not a patch
  defect.** The frozen run hangs in `custodian_day_one` (`gate-logs/C4-ci.log:3415-3432`).
  The same suite passes on the patch here: 15/15 in 0.18 s. I also re-ran the core and server
  suites, the whole DST tier and the DST clippy step, and all pass. I did not re-run the
  workspace test crates after `custodian_day_one`, `cargo-deny`, `cargo-machete`, or the
  conformance step. This gate blocks merges, so the call on it stays with the human.
- Informational: in `check-gates.json`, the C4-verify `path_line` says "33 test(s) ran red".
  The log (`gate-logs/C4-verify.log`) shows 28 failed and 5 passed on base, and the 5 are the
  intended controls (D′ ×2, G′, and the H and H′ controls). The red→green proof is real; only
  the count is loose.

Not raised:
- ListObjects: it carries the in-code `// deferred: #1244` marker at
  `crates/server/src/lib.rs:1164`.
- DELETE and CompleteMultipartUpload error attribution: both are stated as not covered in
  `06-runtime-view.md:31` and `14-threat-model.md`, and both are outside the brief's scope.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the affected source at `$PDCA_TARGET` and the frozen gate evidence. All 33 focused regressions passed; the ownership guard and named-concurrency DST tests also passed. Full CI remains unverifiable after its 7,200-second timeout. No tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object data, metadata/namespace and commit integrity; boundaries: gateway (L1) → zonal metadata (L4), and cross-cutting namespace isolation (§14.1–§14.2).

No security findings in this diff. The patch strengthens name/object isolation without an identified weakening of existing defences.

- `crates/core/src/metadata/resolve.rs:909` validates bindings across bounded restarts, atomically confirms repeatable empty roots and record-specific errors, and propagates confirmation failures. `crates/core/src/metadata/ops.rs:563` adds the name precondition while preserving bucket fencing, lease checks and atomic retirement. These changes support §14.5 “A name's id issued again under a read or write of that name” and preserve §14.5 Torn write / half-commit and Premature GC mitigations.
- Abuse-case assertions cover foreign content/framing, segmented restarts, repeated empty roots, error attribution and failed confirmation (`crates/server/tests/name_binding_across_id_reuse.rs:760`). Seeded concurrency coverage also asserts that reads and overwrites never reach the other object, with a failing-by-id control (`crates/dst/tests/concurrency.rs:723`). This supports §14.6–§14.7; the updated catalog describes the protection and explicitly identifies uncovered paths (`docs/design/architecture/14-threat-model.md:108`).

Reading review only; no builds or tests executed. Frozen evidence records all 33 focused tests passing and the new DST checks passing. The full CI gate timed out, so its completion is unverified.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Obtain a completed required CI run — independent red→green passes all 33 tests, but frozen full CI timed out after 7200 seconds; the isolated custodian-suite pass cannot establish completion of the remaining checks (`reviewer-green-pinned.log:43`, `gate-logs/C4-ci.log:7`, `reviewer-custodian.log:23`).
- [ ] T4 Contribution — Confirm prior art by all 12 affected file paths against merged history and closed/rejected work — the actual path-filtered investigation finds only one synthetic commit and no remote; the supplied lineage cannot establish that audit (`reviewer-grounding.log:9`, `reviewer-grounding.log:14`, `brief.md:148`).
- [ ] Validation — fitness-to-purpose — Decide whether the scoped isolation guarantee and added metadata I/O meet deployment needs — functional tests establish behavior, not operational fitness; the documented boundary excludes listing and DELETE/CompleteMultipartUpload error attribution (`brief.md:122`, `docs/design/architecture/14-threat-model.md:108`, `crates/core/src/metadata/resolve.rs:843`).
- [ ] **Three new arms are untested. A mutant of each survives the full `wyrd-core` + `wyrd-server` suites** (frozen diff-cov also lists these lines as MISS):
- [ ] **Reads of a flat object now fail under overwrite churn, where base served them.** `crates/core/src/metadata/resolve.rs:935` confirms a non-empty root only if it is byte-equal after the dirent re-read (the dirent is the name's directory entry). Any overwrite in that window fails the attempt, and after `NAMED_ATTEMPTS` (= 4, `resolve.rs:809`) the read errors.
- [ ] **The empty-object check makes every GET or HEAD of a zero-byte object a write transaction.** The call is `resolve.rs:933`, which goes to `NamePin::binds` at `resolve.rs:728-735`. I measured 300 HEADs per key on file-backed redb, same machine:
- [ ] **C4-ci "unverifiable" looks like an environment stall, not a patch defect.** The frozen run hangs in `custodian_day_one` (`gate-logs/C4-ci.log:3415-3432`). The same suite passes on the patch here: 15/15 in 0.18 s. I also re-ran the core and server suites, the whole DST tier and the DST clippy step, and all pass. I did not re-run the workspace test crates after `custodian_day_one`, `cargo-deny`, `cargo-machete`, or the conformance step. This gate blocks merges, so the call on it stays with the human.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a completed required CI run — independent red→green passes all 33 tests, but frozen full CI timed out after 7200 seconds; the isolated custodian-suite pass cannot establish completion of the remaining checks (`reviewer-green-pinned.log:43`, `gate-logs/C4-ci.log:7`, `reviewer-custodian.log:23`).; T4 Contribution — Confirm prior art by all 12 affected file paths against merged history and closed/rejected work — the actual path-filtered investigation finds only one synthetic commit and no remote; the supplied lineage cannot establish that audit (`reviewer-grounding.log:9`, `reviewer-grounding.log:14`, `brief.md:148`).; **Three new arms are untested. A mutant of each survives the full `wyrd-core` + `wyrd-server` suites** (frozen diff-cov also lists these lines as MISS):. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
