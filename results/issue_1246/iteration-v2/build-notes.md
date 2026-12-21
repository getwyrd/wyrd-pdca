# Build notes — issue #1246 (687.2), round 2: a resolved id is used only while its name binds it

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base `870e2b8` ("pdca-integrate: issue_1245") = the brief's `41ef9cf` plus child-1
  (#1245), per `stack-base` (`pdca-integration/main-racccbbf1a3ff`, tip `870e2b836359…`).
  `patch.diff` is `git diff 870e2b8` of the final tree, new files included; every `path:line`
  below is on the patched tree.
- Started from round 1's patch (`iteration-v1/patch.diff`, applies cleanly) and changed it for
  the carry-forward. Round 1's structure stays: one core lookup (`resolve_named`), the named
  PUT commit, the gateway call sites. What changed is listed per finding below.

## The carry-forward, item by item

| Finding (round 1) | What this round does | Where |
|---|---|---|
| **Empty-object identity gap** (T4 ×3, C5, code review, security review, adversary) | An answer whose root names no chunk (an empty object) is confirmed by **one commit carrying only two preconditions**: the name's dirent bytes as read and the root bytes as read. The store checks them atomically (trait contract clause 2), so `Committed` proves the name bound that root at one instant; `Conflict` restarts from the name. Roots that name a chunk or a segment group keep round 1's two re-reads (their bytes never come back once replaced). | `crates/core/src/metadata/resolve.rs:727` (`NamePin::binds`), `:861` (the branch), `:891` (`root_can_repeat`) |
| **Errors about another object before the binding check** (adversary) | Read side: an error from decoding the root or from resolving its map is reported only if `binds` says the name still binds that root; on `Conflict` the read restarts from the name (and ends in `Ok(None)` once the name is gone). PUT side: the named overwrite's batch build (`judge`, `overwrite_modified`, lease guards, `retire`) is split from its commit; a refusal from the build is reported only if `binds(name, encode(prior))` holds, otherwise the PUT answers `Conflict`. An error from the commit itself is passed on untouched (it may be `CommitUnknownResult`, which must never become `Conflict`). Gateway: a missing or undecodable record at the id answers `Conflict` when the dirent no longer holds (was `DanglingDirent`/the decode error). | `resolve.rs:876`; `crates/core/src/metadata/ops.rs:546`, `:572-574`, `:621` (`superseding_leased_batch`); `crates/server/src/lib.rs:390` |
| **Typed error lost on the restart** (adversary) | The lookup decodes the root with `decode_root_record` (typed `RootRecordUndecodable`). | `resolve.rs:849` |
| **#686 ownership test guards code no production path calls** (adversary) | New in-crate unit test drives the lookup's own loop (`resolve_named`) with the step `resolve_named_chunk_map` serves each snapshot with (`resolve_snapshot_owned`), notes the decoded record's buffer pointers, and asserts the answer holds the same pointers. It must live inside `resolve` because the record is decoded inside the lookup. The integration test's header now says what it covers. | `crates/core/src/metadata/named_resolution.rs` (child module, `resolve.rs:901-903`); `crates/core/tests/streamed_read_chunk_map_ownership.rs:7-9` |
| **ETags not distinguished in flat fixtures** (code review) | Every flat generation is stamped with its own ETag (`etag-a`, `etag-x`, `etag-a2`) by a raw CAS right after `write_new_object` (`stamp_etag`, test file), and the flat HEAD, streamed and ranged legs assert size and ETag together. | test file, `stamp_etag`, legs (C) and (E) |
| **Seeded Tier-0 DST coverage** (T4 ×3, T5, code review, security review) | New seeded race in `crates/dst/tests/concurrency.rs:294-791` (details below). | `crates/dst/tests/concurrency.rs` |
| **Living doc overstates the guarantee** (adversary) | The gap is closed, so no caveat; the text now says how each kind of root is confirmed, that errors are re-checked, and that the PUT loses as a conflict. | `docs/design/architecture/06-runtime-view.md:31` |
| **Threat catalog / test map** (security review, not gating) | One row each in §14.5 and §14.7. | `docs/design/architecture/14-threat-model.md` |
| **C4-ci timed out in the gate environment** | Re-ran the full gate myself; result below. | — |

Also done, from the deferred list (held for the human, but cheap and a strict improvement):

- **Attempt budget restored to the base's.** Round 1 gave the named lookup 3 attempts in total;
  the base's by-id segmented resolve made a first pass plus 3 restarts. Now
  `NAMED_ATTEMPTS = MAX_RESOLVE_RESTARTS + 1 = 4` (`resolve.rs:762`), and
  `NameBindingUnstable { attempts: 4 }`. This does not settle the adversary's "hot overwrite"
  item (a flat read under constant overwrite of the same name now needs 4 losses in a row, not
  3, before it errors; the base never restarted a flat read). That stays a human call.

Not addressed (deferred, human judgment): `NameBindingUnstable` still maps to S3 500 through the
gateway's default arm (`crates/gateway-s3/src/error.rs:335-339`); the hot-overwrite trade above; the
brief-wording items (repro timing, fixture names, leg D oracle), which round 1's test already
follows.

## Why the atomic check only for empty roots (and what it costs)

**The invariant needs an atomic check somewhere.** The store offers `get`, `scan`, `scan_page`
and `commit` (`crates/traits/src/lib.rs:1347`, `:1350`, `:1356`, `:1438`, `:1452`). No sequence of separate `get`s can prove
two keys held given values at one instant when a value can leave and come back (ABA). Every
non-empty root is unique: it names chunk ids from the coordination-free minter (random 64-bit
epoch over a sequence, `crates/server/src/lib.rs:513-531`, `:549`) or a segment group's 128-bit nonce
(`crates/core/src/metadata/segmented.rs:46`), and overwrites raise the version. An empty
flat root names neither, so two empty objects written at the same id can be byte-identical
(`commit_create` starts every record at version 1, `crates/core/src/write.rs:288`). So reads suffice for non-empty roots, and only
empty roots need the commit.

**Alternatives, with cost:**

1. **Always confirm with the commit** (drop the re-read branch): 12 lines shorter
   (`root_can_repeat` and the `if repeatable` branch). Ruled out: every GET and HEAD becomes a
   commit. On redb (the default single-node store) that is a serialized write transaction per
   read, queued behind every writer and every other reader. I did not measure it; the empty-only
   rule keeps non-empty reads write-free at the cost of those 12 lines.
2. **A consistent multi-key read on `MetadataStore`** (e.g. a `get_many` that reads one
   snapshot): a trait change. 89 files in the tree implement `MetadataStore` (6 outside tests),
   each would need the method or a default, a default over separate `get`s would be unsound,
   and it is a seam change (ADR-0010, ADR-0016) with a new conformance clause. Out of this
   slice.
3. **A per-write unique field in the record** (so empty roots are unique too): a persisted
   format change. The STOP rule forbids a new record kind; a new field is not that, but it is a
   persisted-field change needing its own decision, migration story and docs. Ruled out here.

**Backend behaviour of the check-only commit** (a batch with preconditions and no writes):

- redb (`crates/metadata-redb/src/lib.rs:298`, `begin_write` at `:299`): a write transaction that reads the two keys
  and commits nothing.
- FDB (`crates/metadata-fdb/src/lib.rs:1482-1508`, routed there by `:1766`): preconditions are non-snapshot reads at one
  read version; a transaction with no writes commits trivially. Atomic.
- TiKV (`crates/metadata-tikv/src/lib.rs:1371`, `get_for_update` at `:1391`): `get_for_update` takes pessimistic locks
  on the two keys. I checked that they are released: tikv-client 0.4.0 turns every locked key
  into an `Op::Lock` mutation at commit (`transaction/buffer.rs:367`), so the commit has
  mutations and goes through prewrite/commit, which releases the locks. A failed precondition
  rolls back (`:1402-1403`). Side effect: while that commit is in flight, a writer to the same
  dirent or inode key can lose a lock race and get `Conflict` (retryable). The DST churner
  meets exactly this and retries.
- The trait's conformance suite has no clause for a precondition-only batch; every backend
  evaluates preconditions the same way for it. A clause could be added later.

Unknown-result on the check: on the read path it propagates as the read's error (fail closed,
never serves unconfirmed); on the refusal paths the original error is reported. It is never
turned into `Conflict`.

## The tests

### `crates/server/tests/name_binding_across_id_reuse.rs` (the brief's test; copy in this bundle)

In-process: redb in memory, `FsChunkStore` in a tempdir, `MemCoordination`, Tokio tests. The
`Hooked` wrapper runs fixture steps against the inner store before an armed read answers. This
round it can fire a **sequence** of steps on successive matching reads (`Hook.fires`). Re-issue
is `write::write_new_object` at `N` directly, then `stamp_etag`. Every leg checks its fixture
first (`fixture:` panics) and asserts its hook fired. 23 tests:

| Leg | Tests | Answer on the fix |
|---|---|---|
| A flat PUT | 1 | `Err(Conflict)`; `bkt/x` untouched |
| B whole GET | `get_object`, `cluster_store_get` | `Ok(None)` |
| C | streamed, ranged, HEAD | `Ok(None)` (served answers would have to be `bkt/a`'s size **and** ETag) |
| D segmented restart | streamed, ranged | `Ok(None)` only |
| D′ control | streamed, ranged | serves `A2`, `etag-a2` |
| E twice re-issued | HEAD, streamed, whole GET | new `bkt/a` (size and ETag together) or not-found |
| F never settles | HEAD, streamed | ends in bounded time with not-found or an error, never `bkt/x`'s answer (the test can't name `NameBindingUnstable`, see below) |
| **G** empty `bkt/x` written back byte for byte | HEAD, streamed, whole GET | `Ok(None)` (never size 0 / `etag-x`) |
| **G′** control: empty `bkt/a` untouched | 1 (HEAD + streamed + whole GET) | served, size 0, `etag-a` |
| **H** error about the other object | streamed GET, whole GET, PUT | GETs `Ok(None)`; PUT `Err(GatewayError::Conflict)` and `bkt/x`'s root unchanged |
| **H′** PUT whose name is deleted under it | 1 | `Err(GatewayError::Conflict)` (base: `DanglingDirent`) |

(D) accepts only `Ok(None)`: the brief also allows the fix's own typed error, which is
`NameBindingUnstable` (`resolve.rs:741`), but the test names only API public on the base, so it
cannot name that type. The fix answers `Ok(None)` there.

**What proves the restart path ran in (D)** (unchanged from round 1, both still asserted):
(1) `assert_superseded_decision_seen`: after the `scan_page` of `bkt/a`'s group (`NONCE_A`), the
wrapper logged a `get` of `inode_key(N)` answering `bkt/x`'s root (group `NONCE_X`), the read
that yields `Superseded`, where the base restarts; (2) on the base both (D) tests fail with
`etag-x` served for `bkt/a` (`segmented_restart_*`, the `assert_ne!(… ETAG_X)` line), which only
the restart can produce. (D′) proves the restart directly with a `scan_page` of `NONCE_A2`.

**(G) design.** Hook on the first two record reads after the dirent read: firing 1 = before:
unlink `bkt/a`, write empty `bkt/x` (`etag-x`); after: unlink `bkt/x`, write `bkt/a` = `A2`.
Firing 2 = before: unlink `bkt/a`, write empty `bkt/x` again. With round 1's re-read check,
firing 2 lands on the root re-read and returns byte-identical bytes, so it serves `bkt/x`. With
this fix, the commit check conflicts (N holds `A2`), attempt 2 reads the second empty `bkt/x`,
its commit check conflicts (`bkt/a` unbound), attempt 3 finds `bkt/a` unbound: `Ok(None)`.
`assert_empty_x_records_repeat` checks the premise (the empty records are byte-identical).

### Seeded DST: `crates/dst/tests/concurrency.rs:294-791`

Added to the existing `concurrency.rs`, not a new file, on purpose: `C4-verify`
(`engine/scripts/run-verify.sh`) runs **every added** `*/tests/*.rs` in one `cargo test` and
sets `--cfg madsim` for all of them if any added file is `#![cfg(madsim)]`. A new DST file would
force madsim onto the server test and, on the red leg, fail to compile (it names new API), so
the gate would report UNVERIFIABLE instead of red→green.

The race (`binding_race`, `:670`): `a` written at id 1; then concurrently
- a **churner** (`nb_churn`): 8 rounds of unlink `a` → create `x` at id 1 (every even round an
  **empty** `x` with one shared ETag, so those records are byte-identical) → hold 0-60 ms →
  unlink `x` (checks the removed record is the `x` it wrote: else an overwrite of `a` landed on
  `x`) → create a new `a` → hold. Real `metadata::unlink` and `write::commit_create`, retried on
  `Conflict`.
- 3 **readers**: `resolve_named_record`, `resolve_named_chunk_map`, `read::read_path` in turn;
  each answer judged against every generation `a` ever had (ETag and size, or body).
- 1 **overwriter** shaped like the gateway's PUT: data phase first, then `NamePin::read`,
  `read_inode`, `commit_named_overwrite`.
- Readers and overwriter see the store through `Jittered` (`:377`): each call waits a
  seed-chosen 0-12 simulated ms first, so one lookup's reads can straddle the churner's
  delete-and-reissue. Everything replays from the madsim seed.

Tests:
- `named_reads_and_overwrites_never_reach_the_other_object_sim_tikv` / `_sim_fdb` (`:729`,
  `:737`): `#[madsim::test]`, so `cargo xtask dst` sweeps them over its 50 seeds; over the
  simulated-TiKV model (locks at prewrite) and simulated-FDB model (resolver at commit). Assert
  0 foreign answers and 0 foreign overwrites.
- `the_by_id_twin_reaches_the_other_object_where_the_named_reach_never_does` (`:754`): seeds
  0..32 on simulated TiKV, each run twice: once named (must be 0/0 on every seed), once with
  the **pre-#1246 composition** (`read::resolve` + `read_inode` reads; `commit_overwrite` by
  id). Measured totals over the 32 seeds:
  - named: 0 foreign answers, 0 foreign overwrites, 573 served, 4304 not-found, 0 unstable,
    168 overwrites committed, 108 lost, 64 atomic confirmations;
  - by id: **188 foreign answers, 14 overwrites landed on `x`**.
  The test asserts the twin's counts are > 0 (the race reaches the hazard), that the named side
  served, found not-found, committed and lost, and that it made atomic confirmations (it met an
  empty `x` under `a`).

Tuning I did to make the twin reach the hazard (recorded so the numbers are not a surprise):
first runs had 46 foreign answers and 0 foreign overwrites by id. Two changes: readers and the
overwriter run until the churner is done (they used to finish in its first quarter), and this
race uses a 64-byte chunk (one chunk per object), so a jittered PUT's commit reads one lease
guard instead of ten and can land while `x` is live. Objects are held 0-60 ms.

What the DST does **not** catch: the empty-object ABA inside one confirmation window. With the
atomic check replaced by re-reads (mutation M1 below), the DST property stays green; only the
coverage assertion fails (`atomic_confirms` drops to 0, because the mutated path no longer
commits). The ABA needs the id re-issued twice inside a 2-read window, which random schedules
don't reach. The server test's (G) legs pin it deterministically.

### Ownership unit test: `crates/core/src/metadata/named_resolution.rs`

Drives `resolve_named` with `resolve_snapshot_owned` (the same step `resolve_named_chunk_map`
uses, `resolve.rs:820-822`), notes the decoded record's outer `Vec` and first placement
pointers as the record enters the step, and asserts the answer carries the same pointers.

## Red → green

All runs: `timeout … cargo test -p <crate> --test <file>` in the worktree (`cargo xtask` has no
single-test subcommand); DST runs with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`, the env
the gate's DST leg sets (`xtask/src/main.rs:1780`, `:1816`).

- **Base `870e2b8`, production reverted, final 23-leg test kept: 20 failed, 3 passed.** The 3 that pass are
  the two (D′) controls and the (G′) control, green on the base by design. Every failure is an
  assertion showing `bkt/x`'s data or error under `bkt/a` (bytes `XXXX the x object XX`, size 20,
  `etag-x`, an empty body, `seg:bbbb…:1:000000 is absent`, `commit_chunk_map_superseding_leased
  met a segmented chunk map`, `DanglingDirent` where the PUT should lose as `Conflict`). No `fixture:` panic (0 in the log),
  no compile error.
- **Round 1's production code (`iteration-v1/patch.diff`, its test excluded), this round's test
  (22 legs, before H′): 6 failed, 16 passed.** The 6 are exactly (G) ×3 and (H) ×3: the new legs
  bind what round 1 missed.
- **Fix: 23 passed.** Core unit test 1/1, ownership integration test 4/4, DST `concurrency` 8/8.

## Refuting my own test (forced)

- **(a) Genuine red?** Yes. Reverting all production files to `870e2b8` (test kept) gives the
  base count above (20 red). The tree was restored by `git apply` of a diff saved just before
  the revert, and `git diff 870e2b8` hashed the same before and after (md5 `0a2fb0c9…`); the
  test then ran 23/23 again. Targeted mutations on the final tree, each
  restored from a saved copy and checked with `cmp`:

  | Mutation | Server test | DST |
  |---|---|---|
  | M1 empty roots confirmed by re-reads (`root_can_repeat` → false) | 3 red: (G) ×3 | property green; coverage assertion red (`atomic_confirms: 0`) |
  | M2 an error is reported without the binding check | 2 red: (H) GETs | — |
  | M3 no confirmation after serving | 13 red: B, C, E, F, G | red on both models and the sweep (foreign answers 5-6 per run) |
  | M4 confirmation re-reads the dirent only | 5 red: E ×3, F ×2 | — |
  | M5 a named refusal is reported without the check | 1 red: (H) PUT | — |
  | M6 the named overwrite drops its dirent pin | 1 red: (A) | red on both models and the sweep (overwrites landed on `x`) |
  | M7 gateway reports a missing record without the check | 1 red: (H′) | — |
  | flat list copied instead of moved (`resolve_snapshot_owned`) | — | core unit test red |

- **(b) Production path?** Yes. The server test drives `Gateway::put_object`,
  `Gateway::get_object`, `ObjectGateway::{get_object_streaming, get_object_range, head_object}`
  and `cli::cluster_store_get` over real redb and the real filesystem chunk store; the wrapper
  only delays a read to run fixture writes on the inner store, and answers from it. The DST
  drives `resolve_named_record`, `resolve_named_chunk_map`, `read::read_path`, `NamePin::read`,
  `commit_named_overwrite`, `metadata::unlink` and `write::commit_create` over the DST tier's
  two simulated backends. The unit test drives `resolve_named` and `resolve_snapshot_owned`
  themselves, not copies.
- **(c) Fixture includes the fault?** Yes. Each server leg actually deletes `bkt/a` and writes a
  real object at the same id before the armed read answers, asserts the hook fired, and (E)/(G)
  assert the premise that defeats a weaker check (dirent byte-equal; empty records
  byte-identical). The DST churner really frees and re-issues the id, and the by-id twin shows
  on the same seeds that the hazard is reached (188 / 14).

## Commit-readiness

- `cargo fmt --all` (it reformatted three of my files), then `cargo fmt --all -- --check` via
  the gate.
- `cargo clippy --workspace --exclude wyrd-dst --all-targets`: clean.
  `RUSTFLAGS="--cfg madsim" cargo clippy -p wyrd-dst --all-targets`: clean after one fix
  (`round.is_multiple_of(2)`).
- `typos` over every changed file: clean.
- `cargo doc -p wyrd-core -p wyrd-server --no-deps`: 23 warnings, none on a line this patch
  changed (all on base text, some shifted, e.g. `ops.rs:767`, `:786` are `high_water_marks`
  docs).
- Full gate `cargo xtask ci` (via `engine/xtask.sh ci`, `PDCA_WORKTREE` = this worktree) on the
  final tree: **passed, exit 0** ("xtask ci: all checks passed"). It ran typos, `lint_docs`,
  `render_site --check` (link audit OK), the gitlink/unsafe/blackbox guards,
  `cargo fmt --all -- --check`, workspace clippy, the workspace tests (this test 23/23), the
  `cargo deny` checks, and the DST leg (madsim clippy, then `cargo test -p wyrd-dst` with
  `MADSIM_TEST_NUM=50`: `concurrency` 8/8). Round 1's C4-ci timed out in the harness's
  environment; it ran to completion here, so I can't tell whether it would time out there again.

## Size

`patch.diff` is about 142 KB against the brief's 60 KB aim. Production code is about 48 KB
(`resolve.rs` 18.7, `lib.rs` 13.8, `read.rs` 6.0, `ops.rs` 6.0, `write.rs` 2.5, `inode.rs`
1.2). Tests are about 81 KB (server test 54.3, DST 22.3, unit test 3.4, ownership header 1.1).
Docs about 13 KB, of which 9.4 KB is the runtime-view paragraph: it is one long line, so any
edit to it repeats the whole line twice in the diff. The growth over round 1 (89 KB) is the
carry-forward's tests: 7 new server legs plus ETag stamping, and the DST race.

## Points a reviewer may raise

- Empty-object reads now cost one check-only commit each (above). Only empty objects.
- On TiKV that commit takes locks briefly; a concurrent write to the same key can get a
  retryable `Conflict`.
- `committed_inode` stays removed (round 1): it handed out the id that invited the by-id
  resolve.
- `resolve_chunk_map_owned` has no production caller now; it is kept (public, tested, and the
  custodian may want it). Its four ownership tests still pass and now share the step the named
  path uses.
- The flat `write::commit_overwrite` (id-addressed) also has no production caller; the DST twin
  uses it on purpose as the pre-#1246 composition.
