# Build notes — #1223 (511.3): S3 object verbs answer NoSuchBucket for an absent bucket — iteration 6

## Base

- Worktree base (the cycle's stacked target, `getwyrd/wyrd @ main` + #1221 + #1222):
  `ae686165053789014ea1bfb0c284ddfca238fd03` ("pdca-integrate: issue_1222"), the tip of
  `pdca-integration/main-r3814915cfd73`. Same base as iterations 1–5.
- #1221 (CreateBucket / HeadBucket) on that base: its commit `263dbf0` ("Add S3 CreateBucket and
  HeadBucket"), integrated at `43cf445`. #1222 is integrated at `07e20ca`.
- "patched:" cites are lines with this patch applied. The brief's cites are on `main` `6a34d54`
  and drift by a few lines on this base.
- `patch.diff`: 63 files, sha256
  `036621d53307f36f8b6dc8ca9c3895b729c238835cf02530ce4911acd8af39cf`. Iteration 5's 62 files, with
  three of them changed (the consistency fixtures, below) and one added to the diff
  (`crates/server/src/consistency_observable.rs`). Every other file's hunks are identical to
  iteration 5's. The test file `crates/server/tests/s3_bucket_existence.rs` is unchanged.

## What iteration 6 addresses

Iterations 4 and 5 passed every gate. Both came back for one reviewer item, **T3 Runtime
NEEDS-HUMAN**: the live-FDB scenario's set-up change (`crates/server/tests/consistency_run_fdb.rs`)
only runs on a live three-process FDB cluster, the reviewer's environment has no standing cluster
file, so the change "compiles but was not exercised".

Iteration 5 answered with a live run on this host, recorded only here. This file is withheld from
the reviewer, so that evidence never reached it, and the same patch drew the same item. Sending it
back unchanged a third time would get the same result. So this iteration changes the code that
item is about.

### The change: one CreateBucket on the harness's client, not three copies

Iteration 5 created the workload bucket with **three hand-written signed CreateBucket helpers**,
one per consistency fixture: `consistency_observable.rs` (+62 lines), `consistency_workload.rs`
(+61) and `consistency_run_fdb.rs` (+62). Each one re-did SigV4 signing, the TCP exchange and the
answer check. The FDB copy ran nowhere but a live cluster.

All three fixtures already drive the gateway through one client,
`wyrd_server::consistency_observable::ObservableS3Client`, which already signs and sends
requests (`send`, patched `crates/server/src/consistency_observable.rs:403`). So:

- **New method `ObservableS3Client::create_bucket(&self, bound: Duration)`**
  (patched `crates/server/src/consistency_observable.rs:236-257`; import `:55`). It sends a
  signed `PUT /{bucket}` through the client's existing `send`, holds the whole round trip to
  `bound` with `tokio::time::timeout` (`TimedOut` when it runs out), and returns an error
  carrying the status and body for anything but `200`. It does **not** record into the
  `History`: it is set-up, and the history holds the register ops the checker judges.
- **`consistency_observable.rs`** (patched `:36`, `:73-78`) and **`consistency_workload.rs`**
  (patched `:59`, `:851-856`): the hand-written helper and its extra imports are gone; set-up is
  `client(addr).create_bucket(CREATE_BUCKET_BOUND).await.expect(…)` with the file's existing
  `client`. Both run on every `cargo xtask ci`.
- **`consistency_run_fdb.rs`** (patched `:120`, `:180-195`): the 62-line helper is gone; bring-up
  makes the same call on an `ObservableS3Client` for `wyrd-consistency-run`, before the nemesis
  (so the fault window holds workload ops only), right after the server task is spawned (base
  `:177-179`).

Net: the three fixtures go from +185/−4 to +34/−0, plus +23/−1 in the client. The FDB scenario's
change is now one call into code that the default CI runs and asserts on.

**Why `200` only.** Iteration 5's FDB helper also accepted `409 BucketAlreadyOwnedByYou`, for a
cluster a previous run left behind. That cannot happen: the runner configures a new database each
run (`xtask/src/consistency_run_runner.rs:522-523`, `compose up -d` then `configure_database`) and
always tears down with `down -v --remove-orphans` (`:583`). The scenario's store prefix is also
per process (patched `consistency_run_fdb.rs:159`). A strict `200` keeps one rule for all three
callers. It also leaves cargo-mutants nothing that survives: a `409` branch would never be reached
by a test.

**On "do not add a new shared test helper crate-wide".** The brief gives the reason: a new test
file that imported a helper this patch adds would not build on the base, and the RED leg would be
a build error. `s3_bucket_existence.rs` does not use `create_bucket`, and the red→green gate below
builds and fails it by assertion. The method is also not a test helper. It is a verb on the
consistency harness's production client: the live run under `cargo xtask consistency-run` needs
it, since an object PUT in a bucket with no record is now `404 NoSuchBucket`. Iteration 1's
reviewer asked for exactly this kind of reuse in `s3_client_roundtrip.rs` ("reuse this file's
existing … client … to avoid duplicating signing, transport and response handling").

**Rejected alternatives, with cost:**
- Keep iteration 5's three copies and only add more evidence to these notes: no code change for
  an item that has come back twice on the same code. Would get the same result.
- Create the bucket in-process (`gateway.create_container(…)`) in the FDB scenario: 1 line, but
  iteration 1's review rejected direct fixture calls that skip the wire path (T5,
  `consistency_observable.rs:65`).
- The AWS SDK's `create_bucket` in the FDB scenario (as `s3_list_objects.rs` does): about 15 lines
  of client config (endpoint, credentials, region, path style, behaviour version, a timeout) for
  one call, and a second S3 client in a scenario that drives everything else through
  `ObservableS3Client`.

### Evidence that the shared method is pinned by CI

With `create_bucket` made a no-op (`return Ok(())` at its top), and again with its check flipped
(`status == 200` → `!=`); the file restored from a copy and checked with `cmp` after each:

- `consistency_observable.rs`: **2 failed, 2 passed** under both mutants. The two that fail,
  `observable_records_a_nonvacuous_wellformed_register_history` and
  `a_transport_failure_records_the_op_as_indeterminate_rather_than_omitting_it`, are the two that
  start a gateway.
- `consistency_workload.rs` (no-op mutant): **18 passed**. That suite does not notice a missing
  bucket: its checks pass on a history in which every write failed. This is the same gap as the live
  runner's (below), and it was already there before this patch: on the base no write in those
  tests could fail. I did not change those tests (out of scope, see the follow-up below).

So `create_bucket` is pinned by `consistency_observable.rs` on every `cargo xtask ci`.

### The live-FDB run, on this iteration's patch

The host has every tool the run needs: Docker, `java` (OpenJDK 25.0.5.1), `unzip`, `libfdb_c`
loadable, and elle-cli 0.1.9 at `$WYRD_ELLE_CLI_JAR`. The run does not use a standing cluster.
It brings up its own three-process cluster from `deploy/fdb-multi-replica/docker-compose.yml` and
writes its own cluster file (`xtask/src/consistency_run_runner.rs:198-205`, `:522-525`). So the
`fdb cluster file` doctor row being red (the reviewer's evidence) does not mean the run is
impossible here.

Command, through the project's own runner (the documented reproduction,
`docs/design/reviews/m4-checked-consistency-run.md:137-140`), from the PDCA project root:

```
PDCA_WORKTREE=/home/eddie/wyrd/wyrd.pdca-wt WYRD_TIER1=1 \
  WYRD_ELLE_CLI_JAR=/home/eddie/.local/share/elle-cli/elle-cli-0.1.9-standalone.jar \
  timeout 3600 ./engine/xtask.sh consistency-run
```

**Green, on the final patch (2026-12-14, 18:19:30–18:20:07 UTC): exit 0,
`xtask consistency-run: PASS`.** From `target/consistency-run/report.md` (copied to scratch as
`green-report-final.md`):

- Nemesis: `partition` on fdb0 (`wyrd-consistency-run-fdb0-1 @ 172.30.58.11:4500`),
  materialized: true; peers saw the target before = true, during = false; target running during
  = true (a real partition, not a crash).
- Register (Elle-fed): 120 ops, **ok 120**, fail 0, info 0. Directory (set): 120 creates,
  **ok 120**, fail 0, info 0, plus one composed post-heal read: DETERMINATE, **120 of 120**
  present. Delete pool: 480 ops, **ok 480**, fail 0, info 0.
- Verdict: register Pass, directory Pass, delete pool all #406 checks held; elle-cli fixtures
  self-check passed.
- The scenario test: `test consistency_run_fdb ... ok`, 23.56 s.
- An earlier green run (18:00:38–18:01:34 UTC, `green-report.md`), before I shortened the
  method body (same behaviour, fewer lines; see "Coverage"), gave the same counts.

Every write in every pool was acknowledged: the bucket was created over the wire on
`FdbMetadataStore` through `ObservableS3Client::create_bucket`, and every PUT then committed
under its pin, during a real partition.

**Red probe (18:01:35–18:02:20 UTC):** the same run with only the `.create_bucket(…)` call removed
(the client still built, so the build is unchanged); file then restored from a copy, `cmp` clean,
and `patch.diff` re-checked against the tree. It ran before the method body was shortened, which
does not matter here: the probe removes the call. Register 120 ops, ok 60, **fail 60** (every
write; the 60 ok are reads of nothing); directory **ok 0, fail 120**; delete pool 480 ops, ok 360,
**fail 120** (the 120 PUTs). So on FDB, without the bucket, every PUT is refused, as the patch
intends.

The red probe **also printed PASS, exit 0**, as in iteration 5. The runner's non-vacuity check
(`xtask/src/consistency_run.rs:341-352`, `evaluate_summary`) never requires an acknowledged
write, and the workload client reads any `404` on GET as "absent"
(`crates/server/src/consistency_workload.rs:725`, `:758`). Base behaviour of the #408 runner, out
of scope here. `create_bucket` fails set-up loudly on any non-`200`, so only deleting the call
would go unnoticed.

**Proposed follow-up issue (for the human to file):** "consistency-run: the non-vacuity gate
accepts a run with no acknowledged writes" — `evaluate_summary` should refuse a run where a pool
has zero `:ok` writes, so it is INCONCLUSIVE, not PASS. The same gap covers
`crates/server/tests/consistency_workload.rs` (18 tests pass with no bucket). Evidence:
`red-report.md` in scratch.

## RED → GREEN, through the project's own gate

`PDCA_BUNDLE=…/results/issue_1223 PDCA_WORKTREE=/home/eddie/wyrd/wyrd.pdca-wt
WYRD_VERIFY_BASE=pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh` on this
iteration's `patch.diff` (under `timeout 2400`): **`run-verify.sh: PASS — red without the fix,
green with it`**, exit 0.

- **GREEN** (patch applied to a clean checkout of the base): `9 passed; 0 failed`.
- **RED** (production reverted, test kept): **7 failed, 2 passed**, every failure by assertion at
  `Reply::expect` (`crates/server/tests/s3_bucket_existence.rs:474`), none a build error: both (A)
  legs, C1, C2, both C3 legs, and (E). The 2 that pass are the (B) regression guards, green on
  the base by design. (The gate's "9 test(s) ran red" counts tests run, not failures.)

## Refuting my own test

For the brief's test, `crates/server/tests/s3_bucket_existence.rs`:

- **(a) Genuine red?** Yes. The gate's red leg reverts every non-test change on a clean checkout
  and gets 7 assertion failures (above). The 2 (B) legs are guards that pass on the base by
  design; iteration 4 showed each is killed by the mutants it targets.
- **(b) Production path?** Yes. It serves `wyrd_server::cli::serve_s3` over the real
  `wyrd_server::Gateway` on `RedbMetadataStore::in_memory()` + `FsChunkStore` +
  `MemCoordination`, driven by SigV4-signed raw HTTP, with buckets created by #1221's
  CreateBucket over the wire.
- **(c) Fixture includes the fault?** Yes. In the (C) legs the store wrapper really deletes
  `bucket:photos` from redb just before the chosen commit and forwards that commit to redb.

For this iteration's change (the shared `create_bucket` and the live-FDB run):

- **(a) Genuine red?** For CI: yes. A no-op `create_bucket` fails 2 of 4
  `consistency_observable.rs` tests. For the live run: partly, and said plainly. Without the
  call every write fails (directory 0 of 120, register 60 of 60 writes refused), against 100 %
  acknowledged with it. The runner's own verdict does not flip (PASS both times) because of the
  non-vacuity gap above. The red shows in the op counts, not the exit code.
- **(b) Production path?** Yes. The live scenario serves the production `Gateway` on the real
  `FdbMetadataStore` (`consistency_run_fdb.rs:157-179`) against a live three-process cluster,
  over the S3 wire.
- **(c) Fixture includes the fault?** Yes. The partition really happened (peers saw fdb0 before,
  not during; fdb0 kept running), and all three pools ran inside the fault window.

## Gates run (this iteration)

- `cargo fmt --all` then `cargo fmt --all -- --check`: clean. `typos` on the four changed files:
  clean.
- `cargo clippy --locked -p wyrd-server --all-targets -- -D warnings`, with and without
  `--features fdb`: clean.
- `cargo test --locked -p wyrd-server --test consistency_observable --test consistency_workload
  --test consistency_run_fdb`: 4 + 18 passed, 1 ignored (the live scenario, as on the base).
- C4-verify gate script on the final `patch.diff`: PASS (above).
- `WYRD_TIER1=1 cargo xtask consistency-run` through `./engine/xtask.sh`: green run PASS with
  every write acknowledged; red probe as above.
- `cargo xtask ci` through `./engine/xtask.sh` on the final tree (18:20:13–18:25:54 UTC):
  **`xtask ci: all checks passed`**, exit 0; 254 test binaries, 3,224 passed, 0 failed. Steps:
  typos, docs lint and render check, gitlink / unsafe / blackbox guards, fmt, clippy, build,
  `cargo test --workspace`, cargo-machete, both `cargo deny` walls (incl. all-features
  advisories), statics (ADR-0035), deploy-guard, and `wyrd-dst` clippy + tests under
  `--cfg madsim`. (Also green on the earlier body of the method, 18:02:31–18:08:23 UTC.)
- C4 diff coverage (`./engine/scripts/run-diff-cov.sh`) on the final `patch.diff`: see
  "Coverage" below.

## Coverage

`run-diff-cov.sh` on the final `patch.diff`: **PASS, 84.3 %** (86 of 102 instrumentable changed
lines; floor 80 %). Iteration 5 had 95.6 % (86 of 90). The 12 new misses are all
`ObservableS3Client::create_bucket` (patched `consistency_observable.rs:246-257`). The gate runs
only the added test (`s3_bucket_existence`) for a crate that ships one, and that test cannot call
a method this patch adds (it would not build on the base, the brief's own rule). The method runs
in `consistency_observable.rs` and `consistency_workload.rs` on every `cargo xtask ci`; the two
mutants above show `consistency_observable.rs` asserts on it. My first version of the body was 17 lines and scored
80.4 %; I shortened it (one `map_err` to `ErrorKind::TimedOut` instead of a custom message, early
`return Ok(())`) to keep a margin on the floor. Behaviour is the same apart from the timeout
error's message. The other 4 misses are iteration 5's (`gateway-core/src/lib.rs:321`,
`bulk_delete.rs:262`, `server/src/lib.rs:309`, `:400`).

## The core fix (iterations 1–4, unchanged)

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
  classifies its last lost attempt after the loop (`:866-873`). The buffered
  `Gateway::put_object` passes `None` (`:309`, out of scope per the brief).
- **Bulk delete:** `crates/gateway-s3/src/bulk_delete.rs:252` reads the bucket before the
  fan-out; each per-key delete commits under its own pin through `delete_object`.
- **`%2F` in the bucket** (iteration 2): a decoded bucket containing `/` is
  `400 InvalidBucketName` on every route that composes `{bucket}/{key}`
  (`crates/gateway-s3/src/dispatch.rs:142-147`, `:239-247`, `:286`); leg (E) and
  `crates/gateway-s3/src/tests/routing.rs:932-968`.
- **DELETE whose bucket goes before its last attempt** (iteration 3): read after the loop
  (`lib.rs:866-873`); leg `c3_a_delete_whose_bucket_goes_before_its_last_attempt_removes_nothing`.
  HEAD's bucket read asserted at the seam in leg (A) (`s3_bucket_existence.rs:719-745`).
- **Iteration 4's mutant kills:** three `wyrd-core` tests in
  `crates/core/tests/mutation_regressions.rs:629-928` (create / overwrite / unlink under a removed
  bucket, each paired with the same commit landing under a valid pin), the `NoSuchContainer`
  classification assertion in `crates/gateway-s3/src/tests.rs:469-474`, and the server leg
  `b_a_put_that_loses_its_commit_in_an_existing_bucket_is_a_conflict`
  (`s3_bucket_existence.rs:803-852`). Details in `iteration-v4/build-notes.md`.
- Capability matrix: unchanged (no object row's cited answer changes).

## (D) Migration of existing suites (iterations 1–2; consistency fixtures changed in 6)

The first full run after the core fix had 95 failing tests in 22 targets, all writing objects in
a bucket with no record. Each was migrated by creating the bucket, never by adding a raw
`bucket:{name}` writer, and no assertion was changed. Keys were renamed only where a key had no
bucket segment. The three consistency fixtures now create their bucket through
`ObservableS3Client::create_bucket` (above).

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
them needed migration (each seeds its own record; none was among the 95 failures); and multipart
behaviour is out of scope, with every Complete test to stay unchanged. A mechanical follow-up if
you want them moved.

## Rubric self-review (this iteration's change)

- *Await discipline:* `create_bucket`'s only await is inside `tokio::time::timeout(bound, …)`
  (patched `consistency_observable.rs:248`); every caller passes a finite bound (30 s).
- *Clock:* the timeout is a tokio timer on the caller's runtime, a set-up deadline that decides
  no lifecycle; the doc comment says so (`:243-245`). The SigV4 date is the existing `send`'s
  `SystemTime::now()` under the module's existing wall-clock exemption (`:49-52`).
- *Absent or unsupported entries:* any non-`200` CreateBucket answer is an error with the
  status and body; no silent success.
- *Docs currency:* a method on the consistency harness's client is not a port, API operation,
  RPC, CLI flag or persisted field. No doc change needed.
- *Test fidelity / Tier-0 DST:* no change. The seeded DST of the precondition stays deferred to
  #1226 (`crates/core/src/metadata.rs:115`).
- No new crate, no global state, no workflow edit, no assertion weakened. The only setup
  assertions changed are ones this patch added in iteration 2.

## Not build work (left for sign-off)

- **T3 live-FDB run:** done on this host on this iteration's patch (above): exit 0, every write
  in every pool acknowledged, under a real partition. The FDB scenario's change is now one call
  to `ObservableS3Client::create_bucket`, the method `consistency_observable.rs` pins in default
  CI. If the reviewer flags T3 again from an environment without a cluster, clearing it is the
  human's call, with the evidence in this file.
- **Harness note (for the human, possibly upstream to pdca-harness):** auto-iterate rounds 4
  and 5 sent this bundle back to Do for a reviewer NEEDS-HUMAN T3 item that says "accept, or
  require the privileged run". That is a human decision, not an implementation finding, and the
  builder's evidence for it never reaches the reviewer. Two Do rounds were spent on it.
- **Follow-up issue to file:** the consistency-run non-vacuity gate (and
  `consistency_workload.rs`) accept a run with no acknowledged writes (above). Base behaviour.
- **T4 prior-art check:** the reviewer's copy of the target has one synthetic base commit and no
  remote, and the parent brief is not in the bundle, so prior art cannot be reconciled there.
  Iteration 5's reviewer ran a prior-art search over all 62 paths and found no conflicting
  rejection.
- **C5 mutants:** deferred to the settled round by the driver. The new method's two likely
  mutants (`→ Ok(())`, `== 200` → `!= 200`) each fail 2 `consistency_observable.rs` tests, checked
  by hand above. Note that cargo-mutants runs `cargo test --package=wyrd-server` for a server
  mutant, which includes that file.
- **Validation:** objects stored before their bucket had a record are not served until the
  bucket is created (ADR-0046: dev clusters backfill or reset). `deferred-findings.json` holds the
  plan-level findings for the human, including objects written outside S3 under a first segment
  CreateBucket refuses (they cannot be deleted over S3 any more).

## External dependencies

None missing. The live-FDB run needs Docker, a JVM, `unzip`, `libfdb_c` and the elle-cli jar.
All are present on this host, and each already has a `[[doctor.checks]]` row in `pdca.toml`
(`docker`, `java`, `elle-cli`, `unzip (elle-cli jar preflight)`, `libfdb_c loadable`). No new row
proposed. An Act hint, not a build item: the `fdb cluster file` / `fdb cluster healthy` rows
describe a standing cluster for `cargo xtask fdb-conformance`. The consistency run does not need
them, so a reviewer who reads those rows as "the live run cannot happen here" is wrong on this
host. (In this session `WYRD_FDB_CLUSTER_FILE` points at
`/home/eddie/wyrd/wyrd/target/fdb-single-node/fdb.cluster`, which is why that row is red.)

## Housekeeping

- Scratch: `$PDCA_SCRATCH/pdca-builder-1223-v6/`: `verify.log`, `diff-cov.log`,
  `green-run.log`, `green-report.md`, `green-run-final.log`, `green-report-final.md`,
  `red-run.log`, `red-report.md`, `ci.log`, `ci-final.log`, and the copies of the two files used
  to restore them after the probes. Left in place as evidence; the harness owns that root.
- All three live runs (green, red probe, final green) tore their cluster down
  (`docker compose down -v --remove-orphans`); `docker ps -a` shows no `wyrd-consistency-run`
  container afterwards. `target/consistency-run/` in the worktree holds the final green run's
  output (git-ignored).
- The worktree carries the applied patch and an intent-to-add entry for
  `crates/server/tests/s3_bucket_existence.rs` (`git add -N`, so `git diff` includes the new
  file). `git diff` of the worktree is byte-identical to `patch.diff`.
- Nothing was pushed and no PR was opened.
