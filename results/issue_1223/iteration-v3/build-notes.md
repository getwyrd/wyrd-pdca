# Build notes — #1223 (511.3): S3 object verbs answer NoSuchBucket for an absent bucket — iteration 3

## Base

- Worktree base (the cycle's stacked target, `getwyrd/wyrd @ main` + #1221 + #1222):
  `ae686165053789014ea1bfb0c284ddfca238fd03` ("pdca-integrate: issue_1222"), the tip of
  `pdca-integration/main-r3814915cfd73`.
- #1221 (CreateBucket / HeadBucket) on that base: its commit `263dbf0` ("Add S3 CreateBucket and
  HeadBucket"), integrated at `43cf445`. #1222 is integrated at `07e20ca`.
- "base:" cites are lines on `ae68616`; "patched:" cites are lines with this patch applied. The
  brief's cites are on `main` `6a34d54` and drift by a few lines on this base.
- How this iteration was built: iteration 2's `patch.diff` (preserved in `iteration-v2/`) applied
  cleanly to the base, and the two findings below were fixed on top of it. Everything else in the
  patch is iteration 2's, unchanged; its notes are carried further down.

## What iteration 3 changes, finding by finding

### 1. DELETE answered `409 OperationAborted` when its bucket went before its last attempt (T4 blocker, C5)

The defect (confirmed, the reviewer's scratch reproduction and the T4 batch finding):
`Gateway::delete_object` retries a lost unlink up to `MAX_DELETE_RETRIES = 8` times (patched
`crates/server/src/lib.rs:833-834`). When a commit loses and the dirent is still there, the loop
relied on the *next* attempt's `container_pin` read to tell a removed bucket from a racing
overwrite. After the eighth loss there is no next attempt, so the loop fell through to
`Err(GatewayError::Conflict)`, which S3 answers `409 OperationAborted`. Nothing was removed (the
bucket `require` was in the commit), so only the answer was wrong. No production path removes a
bucket record until #1224, but this is the code #1224 builds on.

Fix — `crates/server/src/lib.rs:866-873` (patched): after the loop, read the record once more
with `self.container(key)`; if it is gone, answer `GatewayError::NoSuchContainer` (S3:
`404 NoSuchBucket`), otherwise `Conflict` as before. This is the same classification
`commit_written` makes for a lost PUT (patched `:384`). The in-loop comment (patched `:835-839`)
now says the last attempt's loss is classified by the read after the loop, not by a next attempt.

Alternative considered: classify inside the conflict arm on every loss (read the container right
after `read::resolve`). Same answers, and it would remove the dependency on a next attempt
entirely, but it adds one store read to *every* lost attempt of a racing-overwrite storm, and
the next attempt reads the same record again in `container_pin` anyway: up to 8 extra reads per
storm against 1 after the loop. The post-loop read is what the reviewer proposed and mirrors
`commit_written`, so I kept it to that.

No doc change: `docs/design/architecture/06-runtime-view.md:100` already says a DELETE whose
bucket record is gone by its commit removes nothing and answers `NoSuchBucket`. The code now does
that on the last attempt too.

Regression leg — `crates/server/tests/s3_bucket_existence.rs:949-1042`
(`c3_a_delete_whose_bucket_goes_before_its_last_attempt_removes_nothing`):

- The store wrapper `Hooked` was generalised (`:87-121`, `:133-166`, `commit` at `:219-253`):
  it is armed with a `Plan { pick, refuse, remove }`. It answers the first `refuse` commits the
  pick chooses `CommitOutcome::Conflict` without applying them (what a commit that lost its
  compare-and-set to a racing writer answers, and like a lost CAS nothing of it is written), then
  removes `bucket:photos` just before the next chosen commit and forwards that commit unchanged.
  The old one-shot `remove_bucket_before` (`:151-158`) is now `refuse: 0, remove: true`, so
  C1–C3 behave exactly as before.
- The leg does **not** hard-code the private retry count. Phase 1 refuses every DELETE commit:
  the DELETE must answer `409 OperationAborted` and remove nothing, and the store counts the
  attempts it made (`attempts`, asserted `>= 2`, `:989`). Phase 2 refuses `attempts - 1` commits
  and removes the bucket record just before the last (`:1005-1010`): the DELETE must answer
  `404 NoSuchBucket`; the hook must have chosen exactly `attempts` commits and fired once
  (`:1016-1021`, so the removal really came before the last attempt's commit); the dirent and the
  inode must be unchanged and no grace record or retirement obligation written. Then the bucket is
  created again and GET serves the object's original bytes.
- On the base (no precondition at all) phase 1 is green (`409`) and phase 2 is red: the last
  commit has no bucket `require`, so it removes the object and answers `204`.

### 2. No test failed if HEAD's bucket read was removed (reviewer finding, rubric "Absent or unsupported entries")

The defect (confirmed): over the wire a HEAD answer has no body (hyper drops it), so HEAD on a
missing bucket and HEAD on a missing key in an existing bucket both look like `404` with no body.
The legs only checked that, so deleting HEAD's `self.container_pin(key).await?` (patched
`crates/server/src/lib.rs:791`) left all 7 tests green.

Fix — an assertion at the `ObjectGateway` seam the S3 layer calls, using only base symbols
(`ObjectGateway`, `GatewayError`; the new `NoSuchContainer` variant is never named, so the RED leg
stays an assertion failure, not a build error):

- The fixture now keeps a handle on the served gateway: `type ServedGateway` (`:266`),
  `Served::gateway` (`:273`), and `start()` gives `serve_s3` a clone of the same `Arc` (`:296`).
- Leg (A) (`:717-743`): `ObjectGateway::head_object(&gateway, "no-bucket/k")` must fail (an
  absent key answers `Ok(None)`), and its error, downcast to `GatewayError`, must be `Some` and
  equal to the one `ObjectGateway::delete_object` on the same key fails with. That DELETE is
  checked on the wire just above as `404 NoSuchBucket`, and S3's mapping is a pure function of the
  `GatewayError` variant (`crates/gateway-s3/src/error.rs:292-304`), so HEAD's error is the one the
  wire answers `NoSuchBucket`. This is stronger than the reviewer's `is_err()` probe: a HEAD that
  failed with some other error (e.g. `DanglingDirent`) would not pass.
- Leg (B) (`:762-770`): the contrast. `head_object("photos/absent")` at the seam is `Ok(None)`,
  so the seam really tells the two cases apart.
- Module doc updated (`:8-15`, `:38-43`).

Alternative considered and dropped: compare the `content-length` hyper declares on the HEAD `404`
with the GET error body's length. It depends on hyper keeping that header on a HEAD and on the two
error messages having different lengths: fragile, and it would not name the error.

## RED → GREEN, through the project's own gate

Command (the C4-verify gate script, run by hand against this bundle):
`PDCA_BUNDLE=…/results/issue_1223 WYRD_VERIFY_BASE=pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`
→ `run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red)`.

- **GREEN** (patch applied to a clean checkout of the base): `8 passed; 0 failed`.
- **RED** (production reverted, test kept): **7 failed, 1 passed**, every failure by assertion at
  `Reply::expect` (`s3_bucket_existence.rs:472`), none a build error:
  - (A) PUT `(200, None)`; (A) reads: GET `(404, NoSuchKey)`; all ≠ `(404, NoSuchBucket)`;
  - (C1) `(200, None)`, (C2) `(200, None)`, (C3) `(204, None)`, (C3 last attempt) `(204, None)`,
    all ≠ `(404, NoSuchBucket)`;
  - (E) GET `/photos%2Fsub/k` `(200, None)` ≠ `(400, InvalidBucketName)`;
  - (B) passes, as the brief expects of the regression guard.

## Refuting my own test

- **(a) Genuine red?** Yes. The gate's red leg reverts every non-test change on a clean checkout
  and gets 7 assertion failures (above). Two targeted mutants on the patched worktree for this
  iteration's findings, each restored afterwards (`cmp` against a saved copy):
  - **M1**, the after-loop read removed (iteration 2's code): exactly
    `c3_…_last_attempt_…` fails, with `left: (409, Some("OperationAborted"))`,
    `right: (404, Some("NoSuchBucket"))`, the reviewer's defect. The other 7 pass.
  - **M2**, HEAD's `self.container_pin(key).await?` removed (`lib.rs:791`): exactly
    `a_reads_and_deletes_…` fails, at the seam assertion: "HEAD no-bucket/k at the seam succeeded
    (object found: false), so it named no missing bucket". The other 7 pass. Before this
    iteration the same mutant left all tests green.
  - **M3**, the commit precondition removed (`in_bucket`, `crates/core/src/metadata/ops.rs:557-562`,
    made to return the batch without the `require`, so every read before the commit stays):
    exactly **C1, C2, C3 and C3-last-attempt** fail (`200`, `200`, `204`, `204` vs
    `404 NoSuchBucket`); A, B and E pass. So the new leg, like C1–C3, checks the precondition in
    the commit itself, not a read before it.
- **(b) Production path?** Yes. The test serves `wyrd_server::cli::serve_s3` (what `wyrd s3`
  runs) over the real `wyrd_server::Gateway` on `RedbMetadataStore::in_memory()` + `FsChunkStore`
  + `MemCoordination`, and drives it with SigV4-signed raw HTTP; the new HEAD check calls that
  same `Gateway` through the `ObjectGateway` trait the S3 layer calls. Buckets are created by
  #1221's CreateBucket over the wire. The only wrapper is `Hooked`, a `MetadataStore` over redb
  (peer: `Watched`, `crates/server/tests/s3_multipart_sessions.rs:352`).
- **(c) Fixture includes the fault?** Yes. In every (C) leg `Hooked` really deletes
  `bucket:photos` from redb just before the chosen commit and forwards that commit to redb, which
  rejects it on the bucket `require`. The new leg's earlier refusals are the one part that is a
  stand-in: `Hooked` answers `Conflict` itself for them, standing in for racing overwrites. That
  is the seam's own answer for a lost compare-and-set, and a lost CAS writes nothing, so the
  production retry loop sees exactly what a real storm would give it. The *last* commit, the one
  under test, is the real redb commit losing on the real removed record. Phase 1 also proves the
  fixture reaches the boundary: the attempt count comes from the production loop, not from a
  constant in the test.

## Gates run (this iteration)

- `cargo fmt --all -- --check`: clean. `typos` on the two files this iteration touched: clean.
- `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean.
- C4-verify gate script on the final `patch.diff` (sha256 `7c06da76…`): PASS, GREEN 8/8, RED
  7 failed / 1 passed (above).
- `cargo xtask ci` through `./engine/xtask.sh ci` (`PDCA_WORKTREE` = this worktree), run once to
  completion: **`xtask ci: all checks passed`**, exit 0. Every step ran: typos, docs lint and
  render check, the gitlink/unsafe/blackbox guards, fmt, clippy, build, the workspace tests,
  cargo-machete, `cargo deny` (advisories, bans, licenses, sources; all-features advisories ok),
  conformance vectors, statics, deploy-guard, and clippy + tests of `wyrd-dst` under
  `--cfg madsim`. Totals over all test binaries in the log: **254 binaries, 3,220 passed,
  0 failed, 16 ignored**. `s3_bucket_existence` 8/8 inside it.
  - The gate ran on the tree before one doc-comment edit: the module doc's base-behaviour
    sentence was reworded (`s3_bucket_existence.rs:41-42`, list order only, same line count).
    After it: fmt, typos and the C4-verify gate script above were re-run on the final patch.
  - Host note: load average was about 59 on 32 cores for the whole run. `rust-lld` linkers from
    another build (about 5.7 h old when I started) were still running; not mine, left alone.
    The slowest binary was `s3_multipart_parts` (39 s, all 21 passed).

## What iteration 2 changed (carried, unchanged)

### `%2F` in the bucket: bulk delete and the object verbs named different buckets

A decoded bucket that contains `/` is `400 InvalidBucketName` on every route that composes
`{bucket}/{key}`. GET, HEAD and DELETE on an object path refuse it after the query classifier and
before the gateway is asked anything (`crates/gateway-s3/src/dispatch.rs:239-247`, patched); bulk
`POST /b%2Fa?delete` refuses it before the body is read (`:142-147`); PUT keeps its own check
after its CopyObject guard (`:286`). Docs: `docs/design/architecture/05-building-block-view.md:141`
and `docs/design/architecture/06-runtime-view.md:100`. Tests: leg (E),
`crates/server/tests/s3_bucket_existence.rs:1046-1094`, and the router unit test
`crates/gateway-s3/src/tests/routing.rs:932-968`. Rejected alternatives (iteration 2): answering
`404 NoSuchBucket` for a `/` bucket (two answers for one rule); moving PUT's check above the method
table (reorders CopyObject's `501` and turns `POST /b%2Fa/k`'s `405` into `400`).

### Bounded CreateBucket set-up waits

Every CreateBucket this patch adds to a test's set-up is under a finite timeout:
`crates/validate/tests/s3_client_roundtrip.rs:353-371` (the file's own deadline-configured client
with `Probe::CreateBucket`, under `timeout(STALL, …)`), `crates/server/tests/s3_list_objects.rs:98-108`
(`CREATE_BUCKET_BOUND`, 30 s), `crates/server/tests/s3_gateway_cluster.rs:177-186`, and the
30 s-bounded wire CreateBucket in `s3_http_wire.rs`, `s3_head_object.rs`,
`s3_range_conditional.rs`, `s3_streaming_trailer.rs`, `s3_object_metadata.rs`,
`s3_copy_object_guard.rs`, `s3_delete_objects.rs` and `s3_aws_chunked_body_end.rs`.

### Served consistency fixtures create the bucket over the wire

`crates/server/tests/consistency_observable.rs:74` (helper `:78-131`),
`consistency_workload.rs:852` (helper `:856-909`), `consistency_run_fdb.rs:179` (helper
`:682-744`, fdb-gated; accepts `200` or `409 BucketAlreadyOwnedByYou` on a persistent cluster).
Each bounds the whole exchange under one `tokio::time::timeout`. Three local helpers rather than
one shared one because the brief forbids a new crate-wide test helper. The remaining in-process
`create_container` callers call the gateway directly with no HTTP listener (`e2e.rs`,
`segmented_object_read.rs`, `last_modified_monotonic.rs` legs 1–6, four direct-gateway tests in
`s3_http_wire.rs`), except `request_capacity_planes.rs`, whose test asserts exactly one
`op="put"` sample, which a wire CreateBucket would break.

## The core fix (iteration 1, unchanged)

- **One bucket precondition.** `require_bucket` moved from base
  `crates/core/src/multipart/create.rs:700-706` to `crates/core/src/metadata.rs:110` (patched),
  body unchanged, keeping `// deferred: #511` (`:111`) and adding
  `// deferred: #1226 — seeded Tier-0 DST of the bucket precondition` (`:115`).
  `BucketPin { key, marker }` (`:123-139`) carries the bytes one read found into the commit.
- **Four callers:** multipart Create (`create.rs:687`), multipart Complete's flip
  (`complete.rs:1926`, same two preconditions in the same order on the same bytes as base
  `:1923-1926`, so no behaviour change), and the object commits: `create_leased`,
  `unlink` and `commit_chunk_map_superseding_leased` in `crates/core/src/metadata/ops.rs` take
  `bucket: Option<&BucketPin>` and start their batch with `in_bucket(..)` (patched `:62`, `:181`,
  `:533`; helper `:557-562`), before lease guards and before `retirement::retire` sizes the batch.
  `write::commit_create` / `commit_overwrite` pass it through; `write_new_object*` pass `None`.
- **The seam stays object-only (ADR-0046 decision 6):** new `GatewayError::NoSuchContainer`
  (`crates/gateway-core/src/lib.rs:279`, Display `:320`), trait doc on containers (`:358-366`).
  `crates/gateway-s3/src/error.rs:300` maps it to `404 NoSuchBucket`.
- **Composition root (`crates/server/src/lib.rs`, patched):** `container` / `container_pin`
  (`:397`, `:407`) read the record for the key's first segment. PUT pins after
  `admit_single_put` and before the body is polled (`:532`) and commits under it
  (`commit_written`, `:352`; on `Conflict` a re-read tells a removed bucket from a racing
  writer, `:382-386`). GET (`:583`), ranged GET (`:679`) and HEAD (`:791`) read first. DELETE pins
  on every retry and commits under it (`:840-841`), and now classifies its last lost attempt after
  the loop (`:866-873`, iteration 3). The buffered `Gateway::put_object` passes `None` (out of
  scope per the brief).
- **Bulk delete:** `crates/gateway-s3/src/bulk_delete.rs:252` reads the bucket before the fan-out
  (`404 NoSuchBucket` for the whole request); each per-key delete still commits under its own
  pin (through `delete_object`, so iteration 3's fix covers it). Test doubles that serve bulk
  delete answer `head_container → true` (`crates/gateway-s3/src/tests/routing.rs:60`,
  `crates/server/tests/request_capacity_planes.rs:197`).
- Capability matrix: unchanged. No object row's cited answer changes (rows cite happy-path
  answers in an existing bucket), and the `/` refusal is not a matrix row.

Iteration 1's cost comparison still stands: the explicit `Option<&BucketPin>` parameter costs 75
one-token `None,` insertions across 27 test files, against about 60 lines of `_in_bucket` wrapper
functions that would leave the unpinned spelling as the default.

## (D) Migration of existing suites (iterations 1–2, unchanged)

First full run after the core fix had 95 failing tests in 22 targets, all writing objects in a
bucket with no record. Each was migrated by creating the bucket, never by adding a raw
`bucket:{name}` writer, and no assertion was changed. Keys were renamed only where a key had no
bucket segment (`"doc"` → `"stamps/doc"`, `/b/traced` → `/wyrd-bucket/traced`, `"obj"` →
`"b/obj"`, the `segmented_object_read.rs` keys under `b/`).

Two tests passed only because of the missing bucket and were fixed in iteration 1:
`consistency_workload.rs::concurrent_workload_records_a_nonvacuous_genuinely_concurrent_history`
(passed with every PUT answering 404) and `segmented_object_read.rs`'s
`an_unresolvable_object_fails_closed…` (its first assertion would pass on `NoSuchContainer`).

### The raw seed helpers — which were replaced, which kept, and why

| Raw writer (base) | Decision | Why |
|---|---|---|
| `server/tests/s3_list_objects.rs:78-88` | **Replaced** — SDK `create_bucket` in `start_gateway`, bounded | Serves over HTTP; names are ones CreateBucket accepts. |
| `validate/tests/smoke_loopback.rs:184-190` | **Replaced** — the tool's own `Probe::CreateBucket` | Same. |
| `validate/tests/s3_client_smoke_verbs.rs:247-255` | **Replaced in `start_gateway`**; **helper kept** for one test | `a_bulk_delete_with_failed_keys_fits_the_budget_with_41_internal_errors_and_not_42` seeds 42 undecodable dirents before the gateway exists. |
| `server/tests/last_modified_monotonic.rs:611` | **Kept** | Wire legs (7)/(8) seed stamped objects before the gateway exists. |
| `server/tests/s3_last_modified_agreement.rs:94-102` | **Kept** | Seeds through `write::commit_create` before `Gateway::new`. |
| `server/tests/s3_multipart_routing.rs:104-114` | **Kept** | See below. |
| `server/tests/s3_multipart_sessions.rs:312` | **Kept** | See below (also seeds `b2` mid-test, `:1414`). |
| `server/tests/s3_multipart_parts.rs:521` | **Kept** | See below (also `b2` mid-test, `:2397`). |
| `server/tests/s3_multipart_complete.rs:414` | **Kept** | See below; the brief requires every Complete test unchanged. |
| `server/tests/s3_multipart_uploads_listing.rs:146` | **Kept** | See below. |
| `server/tests/s3_multipart_durability_gate.rs:265-280` | **Kept** | See below. |
| (inline) `server/tests/s3_key_length_limit.rs:146-152` | **Kept** | Bucket `b`, see below. |
| (inline) `server/tests/custodian_gc.rs:1477`, `:1627` | **Kept** | No S3 gateway in these tests. |

**Judgement call for sign-off — the `b` / `b2` files.** These seven files serve over HTTP, so the
brief's rule read literally says replace. I kept them: (1) their bucket is `b` (and `b2`), which
CreateBucket refuses (`s3_allows_bucket_name` needs 3–63 bytes,
`crates/gateway-s3/src/bucket.rs:83`), so replacing the seed means renaming the bucket through
every path and expected body — about 249 lines by a grep of bucket references (routing 33,
sessions 29, parts 29, complete 26, uploads_listing 106, durability_gate 12, key_length_limit
14); (2) none of these files needed migration (each seeds its own record; none was among the 95
failures), and the brief's replace rule is scoped to "a migrated file"; (3) multipart behaviour is
out of scope and Complete's tests must stay unchanged. If you want them moved, it is a mechanical
rename for a follow-up.

## Rubric self-review (re-read of this iteration's diff)

- One clock per lifecycle: no new clock read. The new after-loop read is a store read, no time.
- Narrow seams: `ObjectGateway` is unchanged by this iteration. The test reaches it only through
  the trait the S3 layer calls.
- Absent entries → explicit error: the last lost DELETE attempt in a removed bucket is now
  `NoSuchContainer`, not `Conflict`; HEAD's "missing bucket" answer is now asserted, closing the
  case where a count-like check (status + empty body) could pass while the property failed.
- Transactions: unchanged. The bucket `require` stays in the same batch as the unlink; the new
  read happens after every commit has already lost, so it never runs over a live transaction.
- Await discipline: the new await is one store read beside the ones already in the loop; the new
  test calls go through the same store and gateway the bounded wire requests use. No new
  external I/O in the test.
- Test fidelity: (C)'s new leg drives the production retry loop; the stand-in is limited to the
  earlier refusals, named in the test and above. Seeded Tier-0 DST stays deferred to #1226
  (`crates/core/src/metadata.rs:115`).
- Docs currency: no port, operation, RPC, flag or persisted field changes in this iteration; the
  runtime view already describes the behaviour the fix restores.
- No workflow edits, no new crate, no global state.

## Not build work (left for sign-off)

- **T4 prior-art check (NEEDS-HUMAN, from iteration 1):** the reviewer's target copy has one
  synthetic base commit and no remote, and the parent brief is not in the bundle, so merged or
  rejected prior art on the 61 touched paths could not be reconciled there. Nothing in the patch
  can supply it.
- **Validation:** existing development objects stored before their bucket had a record are not
  served until the bucket is created (ADR-0046: dev clusters backfill or reset). The live
  FDB/nemesis run was not exercised.
- `deferred-findings.json` holds four plan-level findings (HEAD's observable, the per-path race
  legs, Complete's single site, the CI timeout). The brief's revision answers the first three, and
  this iteration adds the HEAD seam check for the first.

## External dependencies

None beyond what the brief lists (none).

## Housekeeping

Scratch files are under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-9c587031/issue_1223/`), named
`pdca-builder-1223-*` (verify and CI logs, the mutant back-ups of `lib.rs` and `ops.rs`, and
the mutant logs). No
build directories of my own. The C4-verify script reset and reused its own `../wyrd-verify`
worktree, as the gate does. Nothing was pushed and no PR was opened.
