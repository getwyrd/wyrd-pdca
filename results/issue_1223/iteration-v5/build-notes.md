# Build notes — #1223 (511.3): S3 object verbs answer NoSuchBucket for an absent bucket — iteration 5

## Base

- Worktree base (the cycle's stacked target, `getwyrd/wyrd @ main` + #1221 + #1222):
  `ae686165053789014ea1bfb0c284ddfca238fd03` ("pdca-integrate: issue_1222"), the tip of
  `pdca-integration/main-r3814915cfd73`. Same base as iterations 1–4.
- #1221 (CreateBucket / HeadBucket) on that base: its commit `263dbf0` ("Add S3 CreateBucket and
  HeadBucket"), integrated at `43cf445`. #1222 is integrated at `07e20ca`.
- "patched:" cites are lines with this patch applied. The brief's cites are on `main` `6a34d54`
  and drift by a few lines on this base.
- **`patch.diff` is byte-identical to iteration 4's** (`iteration-v4/patch.diff`), sha256
  `bc4b39d97bddd402d1fb009cc3491ec8535cf34b95765a40a0c3d71ac66fb1bb`, 62 files. I applied
  iteration 4's patch to the base, ran the checks below, and regenerated the diff with `git diff`
  from the worktree; `cmp` against `iteration-v4/patch.diff` is clean. The test file
  `crates/server/tests/s3_bucket_existence.rs` is unchanged too.

## What iteration 5 addresses

Iteration 4 passed every gate (C4 ci, C4 verify, C4 diff coverage, T4 review with 0 blocking, the
TiKV compile). The one item that sent it back is the reviewer's **T3 Runtime NEEDS-HUMAN**:

> Accept the live-FDB fixture coverage gap or require its privileged run — the changed setup
> compiles, but its three-process topology was not exercised and the configured cluster file is
> absent; `crates/server/tests/consistency_run_fdb.rs:74`.

So the question was whether the patch's change to the live-FDB scenario works on a real cluster.
That change is one call and one helper (patched `crates/server/tests/consistency_run_fdb.rs:179`,
`create_bucket(addr).await;`, and the helper at `:682-744`): the scenario's three workload pools
all drive bucket `wyrd-consistency-run` (`:425`, `:530`, `:581`, `:652`), and with this patch an
object PUT into a bucket with no record answers `404 NoSuchBucket`, so the scenario must create it.

**I ran the privileged run on this host.** It has every tool the run needs: Docker,
`java`, `unzip`, `libfdb_c` (client 7.3.77, the same as the compose image
`foundationdb/foundationdb:7.3.77`), the FDB headers, and elle-cli 0.1.9 at
`$WYRD_ELLE_CLI_JAR`. The "configured cluster file is absent" note
(`reviewer-fdb-doctor.log:4`) comes from the `fdb cluster file` doctor row, which checks for a
standing cluster at `${WYRD_FDB_CLUSTER_FILE:-/etc/foundationdb/fdb.cluster}`. The consistency run
does not use one: it brings up its own three-process cluster from
`deploy/fdb-multi-replica/docker-compose.yml` and writes its own cluster file
(`xtask/src/consistency_run_runner.rs:198-205`, `:522-525`). So that row being red did not mean
the run was impossible here, and no external dependency is missing.

### The run — green, with the patch

Command, through the project's own runner (the documented reproduction,
`docs/design/reviews/m4-checked-consistency-run.md:137-140`), from the PDCA project root with
`PDCA_WORKTREE` pointing at this worktree:

```
WYRD_TIER1=1 WYRD_ELLE_CLI_JAR=/home/eddie/.local/share/elle-cli/elle-cli-0.1.9-standalone.jar \
  timeout 3600 ./engine/xtask.sh consistency-run
```

Result (2026-12-14, 17:24:07–17:25:10 UTC): **exit 0**, `xtask consistency-run: PASS`. From the
report the runner wrote (`target/consistency-run/report.md`, copied to scratch as
`green-report.md`):

- **Nemesis:** `partition` on fdb0 (`wyrd-consistency-run-fdb0-1 @ 172.30.58.11:4500`),
  materialized: true; peers saw the target before = true, during = false; target running during
  = true (a real partition, not a crash).
- **History size:** register (Elle-fed) 120 ops, **ok 120**, fail 0, info 0; directory (set)
  120 ops, **ok 120**, fail 0, info 0, plus one composed post-heal read; delete pool 480 ops,
  **ok 480**, fail 0, info 0.
- Composed post-heal full-set read: DETERMINATE, **120 of 120** created elements present.
- **Verdict:** register: Pass; directory: Pass; delete pool: all #406 checks held. elle-cli
  returned `true` for both histories; the fixtures self-check passed (both models, both
  polarities, plus the degraded composed read).
- The scenario test itself: `test consistency_run_fdb ... ok`, 27.63 s.

Every write in every pool was acknowledged. That is the evidence that the patched setup works on
the live FDB topology: the bucket was created over the wire on `FdbMetadataStore` and every PUT
then committed under its pin, during a real partition.

### The run — red probe, without the bucket setup

To check that the setup line is what makes those writes succeed, I replaced it with
`let _ = create_bucket;` (the helper stays referenced, so the build is unchanged) and ran the same
command again (17:25:50–17:26:23 UTC). Then I restored the file from a copy and checked it with
`cmp`; the regenerated `patch.diff` is again byte-identical.

- History size: register 120 ops, ok 60, **fail 60** (every one of the 60 writes; the 60 ok ops
  are reads of `nil`); directory 120 ops, **ok 0, fail 120**; delete pool 480 ops, ok 360,
  **fail 120** (the 120 PUTs).

So without the bucket every PUT is refused on FDB, as the patch intends (`NoSuchBucket` is a
definite `404`, recorded `:fail`), and with it every PUT lands. This also shows the bucket check
working on the FDB backend, not only on redb, which the (C) legs use.

**My first red probe was not a red.** I first commented the call out; the scenario then failed to
build (`error: function create_bucket is never used`, `-D warnings`). A build error proves
nothing about behaviour, so I discarded it and used `let _ = create_bucket;` instead.

### A gap the probe found — outside this patch's scope, for a follow-up issue

The red probe **also printed `PASS`, exit 0**, with Elle returning `true` for both histories. The
runner's non-vacuity check (`xtask/src/consistency_run.rs:341-352`, `evaluate_summary`) requires
only three things: ops that overlap in time, a fault that really happened, and a definite final
read. It never requires that any write was acknowledged. A run in which every write failed (here,
0 of 120 directory creates) passes it, and Elle has nothing to object to in a history with no
successful writes. The workload client also reads any `404` on GET as "key absent"
(`crates/server/src/consistency_workload.rs:725`, `:758`), so a missing bucket shows up as empty
reads, not as errors.

This is base behaviour of the #408 runner, not something this patch adds or changes, so per the
rubric's *Out of scope* rule I did not fix it here. It matters for this patch in one way: the
patch adds a new reason for writes to fail (a missing bucket record), and without the scenario's
`create_bucket` call the live run would pass with no acknowledged writes. Today the helper itself
asserts that CreateBucket answered `200` (or `409 BucketAlreadyOwnedByYou`), so the setup failing
is caught; only deleting the call would go unnoticed.

**Proposed follow-up issue (for the human to file):** "consistency-run: the non-vacuity gate
accepts a run with no acknowledged writes" — `evaluate_summary` should refuse a run where a pool
has zero `:ok` writes (or below a floor), so a run that never wrote anything is INCONCLUSIVE, not
PASS. Evidence: this probe's `red2-report.md` (scratch, below). I did not add that check to the
scenario in this patch: it changes what the #408 run accepts, outside the brief's scope, in a file
no Check gate runs.

### Why the patch did not change

The live run found nothing wrong with the patched setup, and the carry-forward lists no other
implementation finding. Changing code with no defect to fix would only add review surface.

## RED → GREEN, through the project's own gate

`PDCA_BUNDLE=…/results/issue_1223 WYRD_VERIFY_BASE=pdca-integration/main-r3814915cfd73
./engine/scripts/run-verify.sh` on this iteration's `patch.diff` (under `timeout 2400`):
**`run-verify.sh: PASS — red without the fix, green with it`**, exit 0.

- **GREEN** (patch applied to a clean checkout of the base): `9 passed; 0 failed`.
- **RED** (production reverted, test kept): **7 failed, 2 passed**, every failure by assertion at
  `Reply::expect` (`crates/server/tests/s3_bucket_existence.rs:474`), none a build error: the two
  (A) legs, C1, C2, both C3 legs, and (E). The two passing tests are the (B) regression guards,
  green on the base by design. (The gate's "9 test(s) ran red" counts tests run, not failures.)
- Same result as iteration 4, as expected for an identical patch on the same base.

## Refuting my own test

For the brief's test, `crates/server/tests/s3_bucket_existence.rs`:

- **(a) Genuine red?** Yes. The gate's red leg reverts every non-test change on a clean checkout
  and gets 7 assertion failures (above). The (B) legs are regression guards, green on the base by
  design; iteration 4 showed each is killed by the mutants it targets (carried below).
- **(b) Production path?** Yes. It serves `wyrd_server::cli::serve_s3` over the real
  `wyrd_server::Gateway` on `RedbMetadataStore::in_memory()` + `FsChunkStore` +
  `MemCoordination`, driven by SigV4-signed raw HTTP, with buckets created by #1221's
  CreateBucket over the wire.
- **(c) Fixture includes the fault?** Yes. In the (C) legs the store wrapper really deletes
  `bucket:photos` from redb just before the chosen commit and forwards that commit to redb.

For this iteration's live-FDB evidence:

- **(a) Genuine red?** Partly, and stated as such. Without the setup line, every write fails
  (0 of 120 directory creates, 60 of 60 register writes refused), against 100 % acknowledged with
  it. But the runner's own verdict does not flip (PASS both times), because of the non-vacuity gap
  above. The red is in the op counts, not in the runner's exit code.
- **(b) Production path?** Yes. The scenario serves the production `Gateway` on the real
  `FdbMetadataStore` (patched `consistency_run_fdb.rs:157-179`) against a live three-process FDB
  cluster, over the S3 wire.
- **(c) Fixture includes the fault?** Yes. The partition nemesis materialized (peers saw fdb0
  before, not during; fdb0 kept running), and all three pools ran inside the fault window.

## Gates run (this iteration)

- `cargo fmt --all -- --check` on the patched worktree: clean.
- `WYRD_TIER1=1 cargo xtask consistency-run` (through `./engine/xtask.sh`): green run PASS with
  every write acknowledged; red probe as described above.
- C4-verify gate script on the final `patch.diff`: PASS (above).
- Not re-run, because the patch is byte-identical to iteration 4's on the same base:
  `cargo xtask ci` (iteration 4: all checks passed, 254 binaries, 3,224 passed, 0 failed), clippy,
  `typos`. Check re-runs the full gate on this bundle anyway.

## What iteration 4 changed (carried, unchanged)

The carry-forward has two items.

1. **C5 surviving mutants (advisory): 4 MISSED, and 15 of 43 never reported** (the run hit its
   1800 s budget). Addressed below: every one of the 4 now fails a test, and I went through the
   15 unreported ones.
2. **T4 prior-art check:** not build work. The reviewer's copy of the target has one synthetic
   commit, no remote and no parent brief, so merged or rejected prior art on the touched paths
   cannot be reconciled there. Nothing in a patch can supply it. Left for sign-off (see the end).

### Why the 4 mutants survived

`cargo mutants` (27.1.0, as the gate runs it) tests only the package that holds the mutated file:
the gate log shows `cargo test --package=wyrd-server` for a server mutant, and the 4 missed ones
took 6 s / 1 s of tests, the whole `wyrd-core` and `wyrd-gateway-s3` suites. Every test of the
bucket precondition was in `wyrd-server` (`s3_bucket_existence.rs`). No `wyrd-core` test passed a
`BucketPin` (they all pass `None`), and no `wyrd-gateway-s3` test classified `NoSuchContainer`.
So these were real gaps in the crates' own suites, even though the server legs would have caught
all four.

### The fix, mutant by mutant

| Mutant (patched line) | Killed by | Evidence (hand-applied, then restored) |
|---|---|---|
| `crates/core/src/metadata.rs:131` `BucketPin::read` → `Ok(None)` | the 3 new core tests (`pin_bucket`'s `expect`, `mutation_regressions.rs:678`) | 3 failed / 9 passed |
| `crates/core/src/metadata.rs:137` `BucketPin::require` → `Default::default()` | the 3 new core tests, at the "must lose its precondition" assertions (`:750`, `:827`, `:886`) | 3 failed / 9 passed |
| `crates/core/src/metadata/ops.rs:558` `in_bucket` → `Default::default()` | same 3 tests, same assertions | 3 failed / 9 passed |
| `crates/gateway-s3/src/error.rs:300` delete arm `Some(GatewayError::NoSuchContainer)` | `the_recognised_error_classes_keep_their_s3_codes` (`crates/gateway-s3/src/tests.rs:469-474`) | `left: (500, "InternalError")`, `right: (404, "NoSuchBucket")`; 1 failed / 142 passed |

How I applied them: each mutant was written into the worktree by hand in the form cargo-mutants
uses (`Ok(None)`, `Default::default()`, the arm deleted), with a `let _ = (…);` so the unused
arguments do not fail the build (the gate passes `--cap-lints=true` for the same reason). Then I
ran the crate's tests with `cargo test -p <crate>` under `timeout`, and restored the file from a
copy in `$PDCA_SCRATCH`, checked with `cmp`. The core runs were done twice: on the first version
of the tests (full `cargo test -p wyrd-core`, as cargo-mutants runs it: the failing binary was
`mutation_regressions`, exactly its 3 new tests), and again on the final version
(`--test mutation_regressions`, the numbers above).

#### The new core tests — `crates/core/tests/mutation_regressions.rs:629-928`

This file exists to hold "the test that kills mutant X" (its header, `:1-4`), so the tests go
there under a section header naming the three mutants (`:629-636`). Over the file's own in-memory
`MemMeta`, whose `commit` answers `Conflict` when a precondition's bytes differ
(`mutation_regressions.rs:68-74`):

- `a_create_in_a_bucket_lands_only_while_the_record_it_pinned_holds` (`:725`), through
  `metadata::create_leased`: a bucket with no record pins nothing; a record stored in a spelling
  other than `encode`'s is pinned as stored and a create under it lands (the property
  `BucketRecord`'s own doc states, `crates/core/src/metadata.rs:88-92`); with the record removed
  the create is `Conflict`; with the bucket created again (other bytes) the old pin is still
  `Conflict` and no dirent or inode was written; the new pin differs and lands.
- `an_overwrite_whose_bucket_record_is_gone_keeps_the_prior_object` (`:790`), through
  `metadata::commit_chunk_map_superseding_leased`: `Conflict`, the inode unchanged, no grace
  record. Then the same overwrite under the re-created bucket's pin lands and writes exactly one
  grace record, so the "no grace record" check above it is not vacuous.
- `an_unlink_whose_bucket_record_is_gone_removes_nothing` (`:865`), through `metadata::unlink`:
  `Conflict`, dirent and inode unchanged, no grace record. Then the same unlink under the new pin
  removes both and writes one grace record (same reason).

The test objects carry one chunk placed on D-server 0 (`object_in_bucket`, `:681-699`), so a
landed overwrite or unlink writes an inline grace record (no orphan-identity marker in the store,
`crates/core/src/metadata/ops.rs:139-140`).

**Bucket records seeded raw here, on purpose.** These tests write `bucket:photos` with a
`WriteBatch` (`seed_bucket`, `:642`). The brief's "never add another raw `bucket:{name}` writer"
rule is about migrating HTTP-level tests to CreateBucket; `wyrd-core` has no HTTP surface and no
CreateBucket, and this is how every core multipart test seeds its bucket
(`crates/core/tests/multipart_create.rs:226`, `multipart_abort.rs:128`,
`multipart_complete.rs:759`, …). It is a file-local helper, not a crate-wide one.

**Why not a new test file.** The C4-verify gate builds every *added* `*/tests/*.rs` on its RED
leg (`engine/scripts/run-verify.sh`, `ADDED_TESTS`), with the production change reverted. A new
core test file naming `BucketPin` would not build there, so that leg would be "no test ran":
UNVERIFIABLE. An existing file is not built on that leg (only the added test's target is), which
is also why `mutation_regressions.rs` could already take the new `None,` argument in iteration 1.

#### The gateway-s3 assertion — `crates/gateway-s3/src/tests.rs:469-474`

Added to the existing test that pins each recognised `GatewayError`'s S3 code: `NoSuchContainer`
classifies as `(404, "NoSuchBucket")`.

### The 15 mutants the run never reported

The gate's own `mutants.out` (left in the worktree, git-ignored) shows why: its `debug.log` ends
at 327.8 s, right after the build of mutant 29 of 43 started
(`crates/server/src/lib.rs:384:40`, guard → `false`), and nothing more was logged before the
1800 s budget stopped the run. So one mutant build hung for about 25 minutes. That is a host
event, not a test result: the build before it took 12 s. cargo-mutants has no build timeout by
default, and the gate passes only `--timeout` (the test timeout). I did not change the harness
script; it is not this patch's to change. It may recur if the host is that loaded again.

Of the 15, by reading each against the suites:

- **Caught by existing legs** (no test needed): `container` → `Ok(None)` (leg B's PUT answers
  `404`); `put_object_streaming` → `Ok(…)` (leg B's GET finds nothing); `get_object_streaming`
  / `get_object_range` → `Ok(None)` (round trips, `s3_range_conditional.rs`); `head_object` →
  `Ok(None)` (leg B's `HEAD /photos/k` is `200`) and `Ok(Some(Default))` (leg A's HEAD is
  `404`); `delete_object` → `Ok(true)` / `Ok(false)` (leg A's DELETE is `404 NoSuchBucket`); the
  guard → `false` (C1/C2 answer `409`, not `404`).
- **Unviable** (no `Default` for `BucketPin`, `ObjectRead`, `RangeRead`):
  `container` → `Ok(Some(Default))`, `container_pin` → `Ok(Default)`, and the two GET
  `Ok(Some(Default))`.
- **`crates/server/src/lib.rs:384:57` `&&` → `||`.** I expected this to survive, since no
  server test asserted the answer of a streaming PUT that loses its commit in an existing bucket.
  It does not: with the mutant and the new leg skipped, the full `wyrd-server` suite fails
  exactly `gateway_lease_expiry::losing_put_leaves_a_future_dated_lease`
  (`crates/server/tests/gateway_lease_expiry.rs:142`: "the container the object key names does
  not exist"). That test goes through the buffered `put_object("obj", …)`, where the bucket is
  `None`, so `||` falls through to `container("obj")` (no `/`, so no container) and answers
  `NoSuchContainer`.

  That left a real gap next to it: on the S3 path the bucket is always `Some`, and no test
  checked that a lost commit there is a conflict while the bucket still exists. The related
  mutant **guard → `bucket.is_some()`** (drop the re-read of the record, `lib.rs:384`) passes the
  whole `wyrd-server` suite without the new leg: **67 binaries, 551 passed, 0 failed**.
  New leg: **`b_a_put_that_loses_its_commit_in_an_existing_bucket_is_a_conflict`**
  (`crates/server/tests/s3_bucket_existence.rs:803-852`). The store answers the commit that would
  bind `photos/new` `Conflict` (`Plan { refuse: 1, remove: false }`), standing in for a racing
  writer, as the (C3, last attempt) leg does. The PUT must answer `409 OperationAborted`; the
  pick must have chosen exactly one commit and removed nothing; the bucket record must still be
  there; no dirent and no inode. It fails under both mutants with `left: (404,
  Some("NoSuchBucket"))`, `right: (409, Some("OperationAborted"))`. On the base it is green (the
  base answers `409` there), a regression guard like (B). The module doc's (B) bullet says so
  (`:13-17`).


## What iteration 3 changed (carried, unchanged)

- **DELETE whose bucket goes before its last attempt** answered `409 OperationAborted`. Fix:
  after the retry loop, read the record once more and answer `NoSuchContainer` if it is gone
  (`crates/server/src/lib.rs:866-873`, the same classification `commit_written` makes at
  `:384`). Regression leg `c3_a_delete_whose_bucket_goes_before_its_last_attempt_removes_nothing`
  (`crates/server/tests/s3_bucket_existence.rs:1003-1096`). `Hooked` takes a
  `Plan { pick, refuse, remove }` (`:92-104`, `commit` at `:221-255`).
- **HEAD's bucket read was asserted by no test.** Leg (A) now asks `head_object("no-bucket/k")`
  at the `ObjectGateway` seam and requires the same `GatewayError` a DELETE there fails with
  (`:719-745`); leg (B) is the contrast, `Ok(None)` for an absent key in `photos` (`:765-772`).
  The fixture keeps the served gateway (`type ServedGateway`, `:268`; `Served::gateway`, `:275`).
- Iteration 3's targeted mutants (after-loop read removed; HEAD's `container_pin` removed;
  `in_bucket` without its `require`) each failed exactly the leg aimed at it. Details in
  `iteration-v3/build-notes.md`.

## What iteration 2 changed (carried, unchanged)

- **`%2F` in the bucket.** A decoded bucket containing `/` is `400 InvalidBucketName` on every
  route that composes `{bucket}/{key}`: GET, HEAD, DELETE (`crates/gateway-s3/src/dispatch.rs:239-247`),
  bulk delete (`:142-147`), PUT (`:286`). Docs: `docs/design/architecture/05-building-block-view.md:141`,
  `06-runtime-view.md:100`. Tests: leg (E) (`s3_bucket_existence.rs:1099-1148`) and
  `crates/gateway-s3/src/tests/routing.rs:932-968`.
- **Bounded CreateBucket set-up waits** in every test the patch migrated
  (`crates/validate/tests/s3_client_roundtrip.rs:353-371`, `crates/server/tests/s3_list_objects.rs:98-108`,
  `s3_gateway_cluster.rs:177-186`, and the 30 s-bounded wire CreateBucket in `s3_http_wire.rs`,
  `s3_head_object.rs`, `s3_range_conditional.rs`, `s3_streaming_trailer.rs`,
  `s3_object_metadata.rs`, `s3_copy_object_guard.rs`, `s3_delete_objects.rs`,
  `s3_aws_chunked_body_end.rs`).
- **Served consistency fixtures create the bucket over the wire**
  (`consistency_observable.rs:74`, `consistency_workload.rs:852`, `consistency_run_fdb.rs:179`),
  each under one `tokio::time::timeout`; three local helpers because the brief forbids a new
  crate-wide one.

## The core fix (iteration 1, unchanged)

- **One bucket precondition.** `require_bucket` moved from base
  `crates/core/src/multipart/create.rs:700-706` to `crates/core/src/metadata.rs:110` (patched),
  body unchanged, keeping `// deferred: #511` (`:111`) and adding
  `// deferred: #1226 — seeded Tier-0 DST of the bucket precondition` (`:115`).
  `BucketPin { key, marker }` (`:123-139`) carries the bytes one read found into the commit.
- **Four callers:** multipart Create (`create.rs:687`), multipart Complete's flip
  (`complete.rs:1926`, the same two preconditions in the same order on the same bytes as base
  `:1923-1926`), and the object commits `create_leased`, `unlink` and
  `commit_chunk_map_superseding_leased` (`crates/core/src/metadata/ops.rs:62`, `:181`, `:533`;
  helper `in_bucket` `:557-562`), each taking `bucket: Option<&BucketPin>` and starting its batch
  with the precondition. `write::commit_create` / `commit_overwrite` pass it through;
  `write_new_object*` pass `None`.
- **The seam stays object-only (ADR-0046 decision 6):** `GatewayError::NoSuchContainer`
  (`crates/gateway-core/src/lib.rs:279`, Display `:320`), trait doc on containers (`:358-366`).
  `crates/gateway-s3/src/error.rs:300` maps it to `404 NoSuchBucket`.
- **Composition root (`crates/server/src/lib.rs`):** `container` / `container_pin` (`:397`,
  `:407`) read the record of the key's first segment. PUT pins before the body is polled
  (`:532`) and commits under it (`commit_written`, `:352`; on `Conflict` a re-read tells a
  removed bucket from a racing writer, `:384`). GET (`:583`), ranged GET (`:679`) and HEAD
  (`:791`) read first. DELETE pins on every attempt and commits under it (`:840-841`) and
  classifies its last lost attempt after the loop (`:870`). The buffered `Gateway::put_object`
  passes `None` (`:309`, out of scope per the brief).
- **Bulk delete:** `crates/gateway-s3/src/bulk_delete.rs:252` reads the bucket before the fan-out;
  each per-key delete commits under its own pin through `delete_object`.
- Capability matrix: unchanged (no object row's cited answer changes).
- Cost note (iteration 1): the explicit `Option<&BucketPin>` parameter costs 75 one-token `None,`
  insertions across 27 test files, against about 60 lines of `_in_bucket` wrapper functions that
  would leave the unpinned spelling as the default.

## (D) Migration of existing suites (iterations 1–2, unchanged)

The first full run after the core fix had 95 failing tests in 22 targets, all writing objects in
a bucket with no record. Each was migrated by creating the bucket, never by adding a raw
`bucket:{name}` writer, and no assertion was changed. Keys were renamed only where a key had no
bucket segment. Two tests passed only because of the missing bucket and were fixed in
iteration 1 (`consistency_workload.rs::concurrent_workload_records_a_nonvacuous_genuinely_concurrent_history`,
`segmented_object_read.rs`'s `an_unresolvable_object_fails_closed…`).

### The raw seed helpers — replaced or kept

| Raw writer (base) | Decision | Why |
|---|---|---|
| `server/tests/s3_list_objects.rs:78-88` | **Replaced** — SDK `create_bucket`, bounded | Serves over HTTP. |
| `validate/tests/smoke_loopback.rs:184-190` | **Replaced** — `Probe::CreateBucket` | Same. |
| `validate/tests/s3_client_smoke_verbs.rs:247-255` | **Replaced in `start_gateway`**; helper kept for one test | That test seeds 42 undecodable dirents before the gateway exists. |
| `server/tests/last_modified_monotonic.rs:611` | **Kept** | Seeds stamped objects before the gateway exists. |
| `server/tests/s3_last_modified_agreement.rs:94-102` | **Kept** | Seeds through `write::commit_create` before `Gateway::new`. |
| `server/tests/s3_multipart_{routing,sessions,parts,complete,uploads_listing,durability_gate}.rs`, `s3_key_length_limit.rs` (inline) | **Kept** | Judgement call, below. |
| `server/tests/custodian_gc.rs:1477`, `:1627` (inline) | **Kept** | No S3 gateway in these tests. |

**Judgement call for sign-off — the `b` / `b2` files.** These seven files serve over HTTP, so the
brief's rule read literally says replace. I kept them: their bucket is `b` (and `b2`), which
CreateBucket refuses (3–63 bytes, `crates/gateway-s3/src/bucket.rs:83`), so replacing the seed
means renaming the bucket through every path and expected body, about 249 lines by a grep; none of
them needed migration (each seeds its own record; none was among the 95 failures), and the
replace rule is scoped to "a migrated file"; and multipart behaviour is out of scope, with every
Complete test to stay unchanged. A mechanical follow-up if you want them moved.

## Rubric self-review (iteration 4's three test files, carried)

- *Test fidelity:* the new core tests run on the crate's existing `MemMeta` double, whose
  precondition check is byte equality, the same rule as redb's. Each "nothing written" check is
  paired with the same commit landing under a valid pin and writing the record, so none can pass
  while the property fails (the *Absent or unsupported entries* class). Seeded Tier-0 DST stays
  deferred to #1226 (`crates/core/src/metadata.rs:115`).
- *Await discipline:* the new server leg uses the file's bounded `exchange` (30 s,
  `s3_bucket_existence.rs:530-542`); the core tests await only the in-memory store.
- No new clock read, no new shared helper, no new crate, no global state, no workflow edit, no
  port/API/flag/persisted-field change (so no docs change), no assertion weakened.

## Not build work (left for sign-off)

- **T3 live-FDB run:** done on this host (above). If the reviewer flags it again from an
  environment without the tools, the evidence is this file's "The run — green" section: exit 0,
  every write in every pool acknowledged, under a materialized partition. Clearing the §6 item is
  the human's call.
- **Follow-up issue to file:** the consistency-run non-vacuity gate accepts a run with no
  acknowledged writes (above). Base behaviour, out of scope here.
- **T4 prior-art check:** the reviewer's copy of the target has one synthetic base commit and no
  remote, and the parent brief is not in the bundle, so merged or rejected prior art on the
  touched paths cannot be reconciled there. Nothing in a patch can supply it. (Iteration 4's
  reviewer did run a prior-art search over all 62 paths and found no conflicting rejection.)
- **C5 mutants:** deferred to the settled round by the driver. If it stalls on a build again, its
  verdict covers only the mutants it reached; iteration 4 killed the 4 it missed by hand and
  checked the 15 it never reported by reading (carried above).
- **Validation:** objects stored before their bucket had a record are not served until the bucket
  is created (ADR-0046: dev clusters backfill or reset). `deferred-findings.json` holds the
  plan-level findings for the human, including objects written outside S3 under a first segment
  CreateBucket refuses (they cannot be deleted over S3 any more).

## External dependencies

None missing. The live-FDB run needs Docker, a JVM, `unzip`, `libfdb_c` and the elle-cli jar;
all are present on this host and each already has a `[[doctor.checks]]` row in `pdca.toml`
(`docker`, `java`, `elle-cli`, `unzip (elle-cli jar preflight)`, `libfdb_c loadable`). No new row
proposed. An Act hint, not a build item: the `fdb cluster file` / `fdb cluster healthy` rows
describe a standing cluster for `cargo xtask fdb-conformance`; the consistency run does not need
them, so a reviewer reading those rows as "the live run cannot happen here" will be wrong on this
host.

## Housekeeping

- Scratch: `$PDCA_SCRATCH/pdca-builder-1223-fdbrun/` (about 0.8 MB): `green-run.log`,
  `green-report.md`, `green-run-summary.json`, `red-run.log` (the discarded build-error probe),
  `red2-run.log`, `red2-report.md`, `red2-run-summary.json`, `verify.log`, the backup of the
  patched `consistency_run_fdb.rs` used to restore it, and the regenerated diffs. Left in place as
  evidence; the harness owns that root.
- Iteration 4's scratch (`$PDCA_SCRATCH/pdca-builder-1223-mutants-v4/`) is still there; I did not
  touch it.
- Both live runs tore their cluster down (`docker compose down -v --remove-orphans`); no
  `wyrd-consistency-run` container or network is left. `target/consistency-run/` in the worktree
  holds the red probe's output (git-ignored); the green run's copies are in scratch.
- The C4-verify run used the gate's own `../wyrd-verify` worktree, as the gate does.
- The worktree carries the applied patch and an intent-to-add entry for
  `crates/server/tests/s3_bucket_existence.rs` (`git add -N`, so `git diff` includes the new file).
- A reviewer process from the cycle (`cargo xtask ci` under
  `$PDCA_SCRATCH/pdca-review-cpl70hw1`) was running during this beat. Not mine; I left it alone.
- Nothing was pushed and no PR was opened.
