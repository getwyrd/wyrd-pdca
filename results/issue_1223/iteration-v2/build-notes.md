# Build notes — #1223 (511.3): S3 object verbs answer NoSuchBucket for an absent bucket — iteration 2

## Base

- Worktree base (the cycle's stacked target, `getwyrd/wyrd @ main` + #1221 + #1222):
  `ae686165053789014ea1bfb0c284ddfca238fd03` ("pdca-integrate: issue_1222"), the tip of
  `pdca-integration/main-r3814915cfd73`.
- #1221 (CreateBucket / HeadBucket) on that base: its commit `263dbf0` ("Add S3 CreateBucket and
  HeadBucket"), integrated at `43cf445`. #1222 is integrated at `07e20ca`.
- "base:" cites below are lines on `ae68616`; "patched:" cites are lines with this patch applied.
  The brief's cites are on `main` `6a34d54` and drift by a few lines on this base (e.g.
  `list_container` is base `crates/server/src/lib.rs:897`, the brief's `:836`; the bulk-delete
  fan-out is base `crates/gateway-s3/src/bulk_delete.rs:248`, the brief's `:254`).

## What iteration 2 changes, finding by finding

Iteration 1's core fix was accepted by the reviewer (C1, C2, C5, T1–T3 PASS) and the adversary
could not refute it. It is carried over unchanged (summarised further down). This iteration
fixes the findings that sent it back.

### 1. `%2F` in the bucket: bulk delete and the object verbs named different buckets (adversary, [impl])

The defect: `GET`/`DELETE /photos%2Fsub/k` read and deleted `photos/sub/k` in bucket `photos`
(the object verbs find the bucket at the key's first `/`, patched `crates/server/src/lib.rs:397-399`),
while `POST /photos%2Fsub?delete` checked a bucket called `photos/sub` and answered `404`. Before
this patch both paths deleted the object, so the split was new here.

Fix — one rule: a decoded bucket that contains `/` is `400 InvalidBucketName` on every route that
composes `{bucket}/{key}`. The PUT arm (base `crates/gateway-s3/src/dispatch.rs:269`) and every
multipart route (base `:452`) already refused it that way; now the rest do too.

- `crates/gateway-s3/src/dispatch.rs:239-247` (patched): GET, HEAD and DELETE on an object path
  refuse it after the query classifier (so `?partNumber` / `?tagging` keep their `501`, as the
  routing table at `crates/gateway-s3/src/tests/routing.rs:855-856` pins) and before the gateway is
  asked anything. PUT keeps its own check after its CopyObject guard (patched `:286`), so a
  CopyObject answer is unchanged.
- `crates/gateway-s3/src/dispatch.rs:142-147` (patched): bulk `POST /b%2Fa?delete` refuses it after
  the foreign-subresource `501` and before the body is read — same placement as the PUT and
  multipart refusals ("before any body byte").
- Comments updated: the PUT arm's note (patched `:283-285`) and `invalid_bucket_name`'s doc
  (patched `:517-518`).
- Nothing is stranded: the object stays reachable as `/b/a/k`. The #620 key-length rule (only the
  creating path checks length) is untouched.
- Docs currency: `docs/design/architecture/05-building-block-view.md:141` (the #620 paragraph that
  described the refusal as PUT-only) and `docs/design/architecture/06-runtime-view.md:100` (the
  bucket paragraph) now say every object verb and bulk delete refuse it.

Alternatives considered:
- *Answer `404 NoSuchBucket` for a `/` bucket on GET/HEAD/DELETE instead.* It would match
  ListObjects on `/b%2Fa`, but the alias is a routing question, not a store question, and the
  PUT and multipart precedent is `400 InvalidBucketName`. Two answers for one rule would be worse.
- *Move the PUT check above the method table for all methods.* About 3 lines shorter, but it
  would reorder PUT's CopyObject `501` behind the bucket check and turn `POST /b%2Fa/k`'s
  `405 MethodNotAllowed` into `400`: behaviour changes nobody asked for.
- *Decline with an issue reference.* Rejected because this patch created the split.

Tests:
- New leg (E) in the brief's test, `crates/server/tests/s3_bucket_existence.rs:848-898`
  (`e_a_slash_in_the_decoded_bucket_is_refused_by_every_object_verb`): with `photos` created and
  `photos/sub/k` stored, GET, HEAD (status + empty body), DELETE, bulk delete and PUT on
  `photos%2Fsub` are each `400 InvalidBucketName`, and `GET /photos/sub/k` then serves the
  original bytes. The module doc lists (E) (`:25-29`) and its base behaviour (`:37-38`).
- Router unit test `crates/gateway-s3/src/tests/routing.rs:932-968`
  (`the_router_refuses_a_slash_in_the_decoded_bucket_on_every_object_verb`): the same refusal
  through the real router on the recording double, with no write reaching it.

### 2. CreateBucket set-up waits were unbounded (T4 batch review, 2 blocking; T5)

- `crates/validate/tests/s3_client_roundtrip.rs:353-371` (patched): the hand-rolled signed
  `PUT /validate` (iteration 1 bounded only `read_to_end`; `connect` and `write_all` sat outside
  the deadline) is replaced, as the reviewer suggested, by this file's own deadline-configured
  `client(addr)` (`:415`, `Deadlines` at `:405-412`) sending `Probe::CreateBucket`, with the whole
  call under `timeout(STALL, …)`. The extra signing import is gone (`:95` is back to base).
- `crates/server/tests/s3_list_objects.rs:98-108` (patched): each SDK `create_bucket().send()` is
  held to `CREATE_BUCKET_BOUND` (30 s, `:75`). Written as `let Ok(..) = timeout(..) else { panic!
  }` because `unwrap_or_else(|_| panic!)` on the outer `Result` trips clippy's
  `result_large_err` (the SDK error is 360+ bytes).
- `crates/server/tests/s3_gateway_cluster.rs:177-186` (patched): the SDK CreateBucket under a 30 s
  `tokio::time::timeout`.
- **The same rule, applied to every other new set-up CreateBucket.** Iteration 1 added a wire
  CreateBucket to eight more files through each file's existing `send`/`exchange` helper, and
  those helpers have no timeout (they connect, write and `read_to_end` unbounded; e.g. base
  `crates/server/tests/s3_http_wire.rs:139-148`). The reviewers flagged only the three above, but
  the rubric's await rule covers the rest equally, so each new call is now wrapped in a 30 s
  `tokio::time::timeout`: `s3_http_wire.rs:91-103`, `s3_head_object.rs:66-78`,
  `s3_range_conditional.rs:179-191`, `s3_streaming_trailer.rs:119-131`,
  `s3_object_metadata.rs:77-89`, `s3_copy_object_guard.rs:75-87`, `s3_delete_objects.rs:123-130`
  and `s3_aws_chunked_body_end.rs:110-117` (whose `exchange` bounds only its read). The files'
  pre-existing requests are not touched (out of scope; the adversary noted the same about the SDK
  files). `s3_put_object_ceiling.rs` (its `exchange` is already under `HEADER_REFUSAL_BOUND`),
  `s3_chunk_size_flag.rs` and `s3_server_version_header.rs` (std sockets with connect/read/write
  timeouts) and the validate files (`S3Client::with_deadlines`, or `bounded(..)`) were already
  bounded.

### 3. Served consistency fixtures created the bucket in-process (reviewer C3 FAIL, T5)

The three fixtures that serve over HTTP now create their bucket over the wire, after the listener
is up, with a bounded signed `PUT /{bucket}`. The in-process `create_container` call and the
`wyrd_gateway_core` import they needed are gone.

- `crates/server/tests/consistency_observable.rs:74`, helper `:78-131`, bound `:36-37`.
- `crates/server/tests/consistency_workload.rs:852`, helper `:856-909`, bound `:59-60`.
- `crates/server/tests/consistency_run_fdb.rs:179`, helper `:682-744` (fdb-gated, like the rest of
  the file). On this live, persistent cluster it accepts `200` or
  `409 BucketAlreadyOwnedByYou`, as iteration 1 accepted `Created | AlreadyExists`.
- Each helper bounds the whole exchange (connect, write, read to close) under one
  `tokio::time::timeout`. The `SystemTime::now()` for the SigV4 date carries a per-site
  `#[allow(clippy::disallowed_methods)]` and a clock note in the two files that lack the
  file-level allow (`consistency_run_fdb.rs:62` has one).
- Why three local helpers rather than one shared one: the brief forbids a new crate-wide test
  helper, and these are separate test binaries with no shared module. `ObservableS3Client` has no
  CreateBucket, and adding one to production code only for test set-up was not justified.

The remaining in-process `create_container` callers all call the gateway directly, with no HTTP
listener to send on: `e2e.rs`, `segmented_object_read.rs`, `last_modified_monotonic.rs`
(`gateway_over`, legs 1–6), and the four direct-gateway tests in `s3_http_wire.rs`. The one
exception that does serve is `request_capacity_planes.rs`: a wire CreateBucket is a `PUT` on the
request plane, and that test asserts exactly one `op="put"` sample. The reviewer accepted that
reason.

### 4. Formatting slip

`crates/server/tests/s3_http_wire.rs:420-423` (patched): rustfmt had hung iteration 1's comment
off the end-of-line comment on `build_gateway(..)`. It is now a normal comment block.

## RED → GREEN, through the project's own gate

Command (the C4-verify gate script, run by hand against this bundle):
`PDCA_BUNDLE=…/results/issue_1223 WYRD_VERIFY_BASE=pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`
→ `run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red)`.

- **GREEN** (patch applied to a clean checkout of the base): `7 passed; 0 failed`.
- **RED** (production reverted, test kept): **6 failed, 1 passed**, every failure by assertion at
  `s3_bucket_existence.rs:408` (`Reply::expect`), none a build error:
  - (A) PUT `(200, None)`, (A) GET `(404, NoSuchKey)`, all ≠ `(404, NoSuchBucket)`;
  - (C1) `(200, None)`, (C2) `(200, None)`, (C3) `(204, None)`, all ≠ `(404, NoSuchBucket)`;
  - (E) GET `/photos%2Fsub/k` `(200, None)` ≠ `(400, InvalidBucketName)`;
  - (B) passes, as the brief expects of the regression guard.
- The test uses only symbols the base has (CreateBucket over the wire, core's key helpers, the
  public `MetadataStore` trait).

## Refuting my own test

- **(a) Genuine red?** Yes. The gate's red leg reverts every non-test change on a clean checkout
  and gets 6 assertion failures (above). Two targeted mutants on the patched tree, each reverted
  afterwards (the regenerated diff matched `patch.diff` byte for byte):
  - `in_bucket` (`crates/core/src/metadata/ops.rs:557-561`) made to return the batch without the
    `require`, so the existence read before the commit stays: exactly **C1, C2, C3** fail
    (`200`/`200`/`204` vs `404 NoSuchBucket`); A, B, E pass. So (C) checks the precondition in
    the commit itself, not just the read before it, as the brief requires.
  - the GET/HEAD/DELETE `/` refusal (`dispatch.rs:245`) disabled: exactly **E** fails
    (`GET /photos%2Fsub/k` → `200`), and the router unit test fails too.
- **(b) Production path?** Yes. The test serves `wyrd_server::cli::serve_s3` (what `wyrd s3`
  runs) over the real `wyrd_server::Gateway` on `RedbMetadataStore::in_memory()` + `FsChunkStore`
  + `MemCoordination`, and drives it with SigV4-signed raw HTTP. Buckets are created by #1221's
  CreateBucket over the wire (`PUT /photos`). The only wrapper is `Hooked`, a `MetadataStore`
  that forwards every call to redb unchanged (peer: `Watched`,
  `crates/server/tests/s3_multipart_sessions.rs:352`).
- **(c) Fixture includes the fault?** Yes. `Hooked` really deletes `bucket:photos` from redb just
  before the one commit its pick matches (C1: the batch putting `dirent:0/photos/new`; C2: the
  batch putting the object's inode key; C3: the batch deleting its dirent), then forwards that
  commit unchanged. Each (C) leg asserts the hook fired exactly once, then checks the store: no
  dirent or inode (C1); dirent and inode unchanged and GET still serving the old bytes (C2);
  dirent and inode unchanged (C3); no `orphan:` grace record or `retire:` obligation (C2, C3).
  (E) stores a real `photos/sub/k` first and checks it is still served after the refused
  requests, so a refusal that also deleted would fail.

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
  `:533`), before lease guards and before `retirement::retire` sizes the batch.
  `write::commit_create` / `commit_overwrite` pass it through; `write_new_object*` pass `None`.
- **The seam stays object-only (ADR-0046 decision 6):** new `GatewayError::NoSuchContainer`
  (`crates/gateway-core/src/lib.rs:279`, Display `:320`), trait doc on containers (`:358-366`).
  `crates/gateway-s3/src/error.rs:300` maps it to `404 NoSuchBucket`.
- **Composition root (`crates/server/src/lib.rs`, patched):** `container` / `container_pin`
  (`:397`, `:407`) read the record for the key's first segment. PUT pins after
  `admit_single_put` and before the body is polled (`:532`) and commits under it
  (`commit_written`, `:352`; on `Conflict` a re-read tells a removed bucket from a racing
  writer, `:382-386`). GET (`:583`), ranged GET (`:679`) and HEAD (`:791`) read first. DELETE pins
  on every retry and commits under it (`:839-840`). The buffered `Gateway::put_object` passes
  `None` (out of scope per the brief).
- **Bulk delete:** `crates/gateway-s3/src/bulk_delete.rs:252` reads the bucket before the fan-out
  (`404 NoSuchBucket` for the whole request); each per-key delete still commits under its own
  pin. Test doubles that serve bulk delete answer `head_container → true`
  (`crates/gateway-s3/src/tests/routing.rs:60`, `crates/server/tests/request_capacity_planes.rs:197`).
- Capability matrix: unchanged. No object row's cited answer changes (rows cite happy-path
  answers in an existing bucket), and the `/` refusal is not a matrix row.

Iteration 1's cost comparison still stands: the explicit `Option<&BucketPin>` parameter costs 75
one-token `None,` insertions across 27 test files, against about 60 lines of `_in_bucket` wrapper
functions that would leave the unpinned spelling as the default.

## (D) Migration of existing suites

Unchanged from iteration 1 except for the consistency fixtures (item 3 above) and the bounds
(item 2). First full run after the core fix had 95 failing tests in 22 targets, all writing
objects in a bucket with no record. Each was migrated by creating the bucket, never by adding a
raw `bucket:{name}` writer, and no assertion was changed. Keys were renamed only where a key had
no bucket segment (`"doc"` → `"stamps/doc"`, `/b/traced` → `/wyrd-bucket/traced`, `"obj"` →
`"b/obj"`, the `segmented_object_read.rs` keys under `b/`).

Two tests passed only because of the missing bucket and were fixed in iteration 1:
`consistency_workload.rs::concurrent_workload_records_a_nonvacuous_genuinely_concurrent_history`
(passed with every PUT answering 404) and `segmented_object_read.rs`'s
`an_unresolvable_object_fails_closed…` (its first assertion would pass on `NoSuchContainer`).

### The raw seed helpers — which were replaced, which kept, and why

| Raw writer (base) | Decision | Why |
|---|---|---|
| `server/tests/s3_list_objects.rs:78-88` | **Replaced** — SDK `create_bucket` in `start_gateway`, now bounded | Serves over HTTP; names are ones CreateBucket accepts. |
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
out of scope and Complete's tests must stay unchanged. The adversary raised this as a reading
question, not a defect. If you want them moved, it is a mechanical rename for a follow-up.

## Gates run (this iteration)

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-server -p wyrd-gateway-s3 -p wyrd-validate --all-targets`: clean (after
  the `result_large_err` rewrite above). `cargo clippy -p wyrd-server --features fdb --tests`:
  clean, so the fdb-gated `consistency_run_fdb.rs` change compiles and lints.
- `cargo test -p wyrd-server -p wyrd-gateway-s3 -p wyrd-validate --no-fail-fast`: **1,003 passed,
  0 failed, 1 ignored** (the ignored test needs a live three-process FDB cluster and a nemesis
  leg; not run, as in iteration 1).
- C4-verify gate script: PASS (above).
- `cargo xtask ci` through `./engine/xtask.sh ci` (`PDCA_WORKTREE` set to this worktree), run
  once to completion: **`xtask ci: all checks passed`**, exit 0. Every step ran: typos, docs lint
  and render check, the gitlink/unsafe/blackbox guards, `cargo fmt --check`, workspace clippy and
  build, `cargo test --workspace --exclude wyrd-dst` (241 test binaries, **3,088 passed, 0
  failed**, 14 ignored; `request_capacity_planes` 7/7 in 0.25 s), cargo-machete, `cargo deny`
  (advisories, bans, licenses, sources; all-features advisories ok), statics, deploy-guard, and
  clippy + `cargo test -p wyrd-dst` under `--cfg madsim` (13 binaries, 131 passed, 0 failed).
  This answers iteration 1's C4 NEEDS-HUMAN (the gate timed out before tests, deny and
  conformance finished).

### Last round's C4-ci timeout

Iteration 1's C4-ci stopped in `request_capacity_planes.rs` with five tests "running for over 60
seconds" until the 7,200 s limit (`iteration-v1/gate-logs/C4-ci.log:3725-3734`). Three of them
(`the_capacity_plane_reports_*`) start a gRPC D-server and use `GrpcChunkStore`
(`crates/server/tests/request_capacity_planes.rs:879-1030`); they never touch the S3 gateway or
any code this patch changes. A hang that takes untouched tests with it points at the host, not
the patch. The reviewer (7/7 in 0.25 s) and the adversary both failed to reproduce it.

What I found on the host today: a **stuck C5-mutants build from issue_1222** (`cargo test
--no-run --package=wyrd-server`, pid 2168125, running about 5 h, its working directory
`/var/tmp/pdca/wyrd-pdca-9c587031/issue_1222/cargo-mutants-wyrd.pdca-wt-6QYaFE.tmp` deleted). Its
scope is capped at `memory.high` = 8 GiB, its usage is 8.1 GiB, and its `rust-lld` linkers sit in
`D` state in `__mem_cgroup_handle_over_high`. That is consistent with a load average around 59 on
32 cores. It was already running during iteration 1's C4-ci. Not my process, so I left it alone;
you may want to stop it.

## Rubric self-review (re-read of the whole diff)

- One clock per lifecycle: no new production clock read. The new test helpers read
  `SystemTime::now()` only for a SigV4 date, each with an allow and a note naming the clock.
- Narrow seams: `ObjectGateway` keeps its shape (one new error variant); S3 words stay in
  `gateway-s3`. The `/` refusal is in the S3 router, where the alias arises.
- No DST-reachable global; no new crate.
- Absent entries → explicit error: an absent bucket is `NoSuchContainer`; a key with no `/`
  fails closed; a `/` bucket is refused, never resolved to another bucket.
- Transactions: the bucket `require` is in the same `WriteBatch` as the write or delete, and is
  counted before `retire` sizes the batch.
- Await discipline: every new set-up await in a test is bounded (item 2 and item 3). No
  production await was added beyond the store reads that sit beside existing ones.
- Protocol input: the `/` refusal comes before any body byte is read, on every route.
- Test fidelity: seeded Tier-0 DST of the new precondition is deferred with the required marker
  (`crates/core/src/metadata.rs:115`, owner #1226); the server composition root is not a
  `crates/dst` dependency, so (C)'s Tokio legs cover it here, as the brief says.
- Docs currency: §05 and §06 updated in the same patch.
- No workflow edits.

## Not build work (left for sign-off)

- **T4 prior-art check (NEEDS-HUMAN):** the reviewer's target copy has one synthetic base commit
  and no remote, and the parent brief is not in the bundle, so merged/rejected prior art on the
  60 touched paths could not be reconciled there. Nothing in the patch can supply it.
- **Validation:** existing development objects stored before their bucket had a record are not
  served until the bucket is created (ADR-0046: dev clusters backfill or reset). The live
  FDB/nemesis run was not exercised.
- The four plan-level findings in `deferred-findings.json` (HEAD's observable, the per-path race
  legs, Complete's single site, the CI timeout) are already answered by the brief's revision and
  by the notes above.

## External dependencies

None beyond what the brief lists (none).

## Housekeeping

Scratch files are under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-9c587031/issue_1223/`), named
`pdca-builder-1223-*` (suite, verify and CI logs, the mutant back-ups, a diff check). No build
directories. The C4-verify script reset and reused its own `../wyrd-verify` worktree (as the gate
does). Nothing was pushed and no PR was opened.
