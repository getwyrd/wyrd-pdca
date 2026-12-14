# Build notes — #1223 (511.3): S3 object verbs answer NoSuchBucket for an absent bucket

## Base

- Worktree base (the cycle's stacked target, `getwyrd/wyrd @ main` + #1221 + #1222):
  `ae686165053789014ea1bfb0c284ddfca238fd03` ("pdca-integrate: issue_1222").
- #1221 (CreateBucket / HeadBucket) on that base: its commit `263dbf0` ("Add S3 CreateBucket and
  HeadBucket"), integrated at `43cf445`; #1222 integrated at `07e20ca`.
- Line numbers below are on that base ("base:") or on the patched tree ("patched:"). The brief's
  cites are on `main` and drift by a few lines on this base (e.g. `list_container` is base
  `crates/server/src/lib.rs:897`, the brief's `:836`; the bulk-delete fan-out is base
  `crates/gateway-s3/src/bulk_delete.rs:248`, the brief's `:254`).

## RED → GREEN (the brief's test, `crates/server/tests/s3_bucket_existence.rs`)

Command: `cargo test -p wyrd-server --test s3_bucket_existence` (6 tests).

- **RED** (base production code, only the new test file added): **5 failed, 1 passed** — all five by
  assertion, none a build error:
  - `a_put_into_a_bucket_never_created_is_no_such_bucket_and_writes_nothing`: `(200, None)` ≠ `(404, NoSuchBucket)`
  - `a_reads_and_deletes_in_a_bucket_never_created_are_no_such_bucket`: GET `(404, NoSuchKey)` ≠ `(404, NoSuchBucket)`
  - `c1_…creating_put…`: `(200, None)`; `c2_…overwrite…`: `(200, None)`; `c3_…delete…`: `(204, None)`
  - `b_an_existing_bucket_serves_its_objects_as_before`: passes (regression guard, green on base as the brief expects).
  Run twice: once before the fix, and again at the end on the final test file with every
  non-test change reverse-applied in place (`git apply -R`, test files kept) — same 5/1 split.
- **GREEN** (patched): **6 passed, 0 failed**.

## What changed, and why

### 1. One bucket precondition (core)

- `crates/core/src/metadata.rs:110` (patched) — `require_bucket(batch, bucket_key, marker)` moved
  here from `crates/core/src/multipart/create.rs:700-706` (base), body and doc unchanged, keeping
  `// deferred: #511` (`metadata.rs:111`) and adding
  `// deferred: #1226 — seeded Tier-0 DST of the bucket precondition` (`metadata.rs:115`).
  `metadata` is where the bucket key (`bucket_key`, `metadata.rs:76`) and `BucketRecord` already
  live, and every caller (core's multipart modules, `metadata::ops`, the server) already imports
  it, so the helper is reachable from all of them without a new module.
- `crates/core/src/metadata.rs:123-139` (patched) — `BucketPin { key, marker }`: the record as one
  read found it. `BucketPin::read(store, name)` does the plain read (`store.get(bucket_key(name))`,
  the same read `head_container` / `list_container` make); `BucketPin::require(batch)` is
  `require_bucket` on those exact bytes. It exists so the server can carry "the bytes it read"
  from the read to the commit without a second read, and so the commit functions take a typed
  value rather than a loose `(key, bytes)` pair.
- Caller 1, multipart Create: `crates/core/src/multipart/create.rs:687` now calls
  `metadata::require_bucket` (base `:687` called the local copy) — same arguments.
- Caller 2, multipart Complete's flip: `crates/core/src/multipart/complete.rs:1923-1926` (patched).
  Base `:1923-1926` built `.require(session_key, ready).require(bucket_key.to_vec(),
  fence.bucket_marker.clone())`; patched builds `.require(session_key, ready)` then
  `metadata::require_bucket(contribution, bucket_key, &fence.bucket_marker)`. Same two
  preconditions, same order, same bytes → no behaviour change; `crates/core/tests/multipart_complete.rs`
  and every `s3_multipart_complete.rs` test pass unchanged in their assertions.
- Callers 3 and 4, object create/overwrite and delete: `crates/core/src/metadata/ops.rs`
  - `create_leased` (patched `:48`, base `:42`), `unlink` (patched `:162`, base `:150`),
    `commit_chunk_map_superseding_leased` (patched `:502`, base `:483`) each take
    `bucket: Option<&BucketPin>` right after the store, and start their batch with
    `in_bucket(bucket, WriteBatch::new())` (patched `:62`, `:181`, `:533`). `in_bucket`
    (patched `:557`) applies `BucketPin::require` when `Some`.
  - The precondition is added **before** lease guards and before `retirement::retire` runs on the
    batch, so it is counted in the batch budget the retirement split measures (the unlink and
    overwrite paths choose inline marks vs. an obligation from the whole batch's size).
  - `crates/core/src/write.rs:275` `commit_create` and `:333` `commit_overwrite` pass the
    parameter through; `write_new_object` / `write_new_object_placed` (`:390`, `:428`) pass `None`
    (the CLI / in-process writers make no object in a bucket).

### 2. The gateway seam stays object-only (ADR-0046 decision 6)

- `crates/gateway-core/src/lib.rs:279` — new `GatewayError::NoSuchContainer` (Display at `:320`):
  "the container the object key names does not exist". No method of `ObjectGateway` takes a
  container; the trait doc (`:361`) says the key is `{container}/{name}`, the container is the
  segment before the first `/`, and an implementer with containers answers `NoSuchContainer` and
  commits under a precondition in the same commit. No S3 word enters the seam.
- `crates/gateway-s3/src/error.rs:300` — `classify` maps `NoSuchContainer` →
  `404 NoSuchBucket "the specified bucket does not exist"` (the same answer
  `list_container`'s `None` already produces on the bucket route). HEAD goes through the same
  mapping and hyper drops the body, so HEAD answers `404` with no body.

### 3. The composition root enforces it (`crates/server/src/lib.rs`, patched lines)

- `container(key)` `:397` / `container_pin(key)` `:407`: split the key at the first `/`, read the
  record via `BucketPin::read`. A key with no `/` is in no container → `NoSuchContainer`
  (fails closed; every S3 object key has the bucket prefix, `split_bucket_key`).
- `put_object_streaming`: `container_pin` at `:532`, **after** `admit_single_put` (so an oversize
  PUT still answers `EntityTooLarge` first, unchanged) and **before** the body is polled — a PUT
  into an absent bucket writes no chunk and takes no write lease. The pin is carried to
  `commit_written(key, &plan, Some(&bucket))` (`:569`).
- `commit_written` (`:352`) passes the pin to `commit_overwrite` / `commit_create`. On
  `Conflict` it re-reads the record (`:382-386`): gone → `NoSuchContainer` (the bucket was removed
  under the write); present → the existing `Conflict` (409 OperationAborted; covers a racing
  writer and a bucket re-created as a new record under the write). The buffered
  `Gateway::put_object` (`:309`) passes `None` — out of scope per the brief (CLI demo / tests, not
  the S3 front door).
- `get_object_streaming` `:583`, `get_object_range` `:679`, `head_object` `:791`: `container_pin`
  first — a plain read (ADR-0046 §4: GET/HEAD carry no precondition), so an absent bucket is
  `NoSuchBucket`, never `NoSuchKey`.
- `delete_object` `:839-840`: every retry attempt pins, and `unlink` commits with
  `Some(&bucket)`. If the bucket record goes before the commit, the CAS loses, the existing
  conflict branch sees the dirent still there and retries, and the next attempt's pin answers
  `NoSuchContainer` — nothing removed, no grace record, no obligation.

### 4. Bulk `POST ?delete`

- `crates/gateway-s3/src/bulk_delete.rs:252` (patched): after the body is parsed and its integrity
  checked, before the fan-out, `head_container(bucket)` → `false` answers
  `404 NoSuchBucket` for the whole request (S3's answer for DeleteObjects on a missing bucket);
  an error maps through `gateway_error_response`. Each per-key delete still goes through
  `delete_object`, which carries the precondition in its own commit — so a bucket removed
  mid-fan-out still removes nothing for the remaining keys (they answer per-key `NoSuchBucket`).
  Placed after body validation so every existing 400/501 bulk-delete answer is unchanged.
- Test doubles that serve bulk delete now override `head_container → Ok(true)`
  (`crates/gateway-s3/src/tests/routing.rs:60`, `crates/server/tests/request_capacity_planes.rs:197`);
  the trait default is `false` ("no container concept"), which would now 404 them.

### 5. Docs currency (rubric)

- `docs/design/architecture/05-building-block-view.md:137` — the seam paragraph: container is the
  key's first segment; `NoSuchContainer` / `404 NoSuchBucket`; reads first; PUT/DELETE commit under
  `require` via `wyrd_core::metadata::require_bucket`, shared with multipart Create/Complete;
  buffered put carries none.
- `docs/design/architecture/06-runtime-view.md:100` — the bucket paragraph: object verbs and bulk
  delete answer `404 NoSuchBucket`, PUT refused before the body, exact-bytes precondition,
  re-created bucket → `409 OperationAborted`, pre-record objects not served until the bucket is
  created (ADR-0046: dev clusters backfill or reset).
- Capability matrix: unchanged — no object row's cited answer changes (rows cite 200/204 in an
  existing bucket; `capability_matrix*.rs` pass unchanged).

## Alternatives considered (with cost)

- **Sibling `_in_bucket` wrappers instead of a new parameter** (`create_leased_in`,
  `unlink_in`, `commit_chunk_map_superseding_leased_in`, `commit_create_in`,
  `commit_overwrite_in`): ~5 wrapper fns, ≈60 lines, and zero test churn. Rejected: the
  un-pinned functions would stay the default spelling, so a future object path could commit in a
  bucket without the precondition and nothing would make it state that. The explicit
  `Option<&BucketPin>` costs 75 one-token `None,` insertions across 27 test files (core, custodian,
  dst, server tests; done mechanically by a script that skips `.unlink(` method calls and `fn`
  definitions) plus the two `write_new_object*` call sites. Every caller now states its bucket.
- **A container argument on `ObjectGateway`**: rejected outright by the brief (ADR-0046 decision 6).
- **Answer every commit `Conflict` as `NoSuchBucket`**: wrong for a racing writer; the re-read on
  `Conflict` costs one `get` only on the losing path.
- **Bulk delete: let each key answer its own `NoSuchBucket` row**: S3 answers the whole request
  `404 NoSuchBucket`; one `head_container` read before the fan-out matches it, and the per-key
  precondition still guards the commits.

## Test fidelity — the three refutation questions

- **(a) Genuine red?** Yes. With every non-test change reverse-applied in place (final test file
  kept), the test fails 5/6 by assertion (listed above). Additionally, a targeted mutant: making
  `in_bucket` (`ops.rs:557`) return the batch unchanged — the read-before checks still in place,
  only the commit-time `require` gone — fails exactly **C1, C2, C3** (`(200, None)`, `(200, None)`,
  `(204, None)` vs `(404, NoSuchBucket)`) while A and B pass. So (C) binds the "precondition in the
  same commit" property, not just the read.
- **(b) Production path?** Yes. The test serves `wyrd_server::cli::serve_s3` (the entry point
  `wyrd s3` runs) over the real `wyrd_server::Gateway` on `RedbMetadataStore::in_memory()` +
  `FsChunkStore` + `MemCoordination`, and drives it with SigV4-signed raw HTTP; the bucket is
  created by #1221's CreateBucket over the wire (`PUT /photos`). The only wrapper is `Hooked`, a
  `MetadataStore` that forwards every call to redb unchanged (peer pattern: `Watched`,
  `crates/server/tests/s3_multipart_sessions.rs:352`).
- **(c) Fixture includes the fault?** Yes. `Hooked` really deletes `bucket:photos` from redb just
  before the one commit its pick matches (C1: the batch putting `dirent:0/photos/new`; C2: the
  batch putting the object's inode key; C3: the batch deleting its dirent), then forwards that
  commit unchanged. Each (C) leg asserts the hook fired exactly once (`fired == 1`), and checks the
  store afterwards: no dirent/inode (C1); dirent and inode bytes unchanged and a GET after
  re-creating the bucket serves the old bytes (C2); dirent and inode unchanged (C3); and no
  `orphan:` grace record or `retire:` obligation (C2, C3). (A)'s PUT checks no dirent, no `inode:`
  key and no `pending:` lease at all.

## (D) Migration of existing suites

First full run after the fix: 95 failing tests in 22 test targets, all because they wrote objects
in a bucket with no record. Each was migrated by creating the bucket, never by adding a raw
`bucket:{name}` writer. No assertion was changed; keys were renamed only where a key had no
bucket segment (`"doc"` → `"stamps/doc"`, `/b/traced` → `/wyrd-bucket/traced`, `"obj"` →
`"b/obj"`, the `segmented_object_read.rs` keys under `b/`).

**Over HTTP (#1221's CreateBucket on the wire):** `s3_range_conditional.rs`,
`s3_http_wire.rs` (wire legs), `s3_streaming_trailer.rs`, `s3_object_metadata.rs`,
`s3_head_object.rs`, `s3_copy_object_guard.rs`, `s3_put_object_ceiling.rs`,
`s3_aws_chunked_body_end.rs`, `s3_delete_objects.rs`, `s3_chunk_size_flag.rs` (in `serve()`, the
spawned `wyrd s3` role), `s3_server_version_header.rs`, `s3_gateway_cluster.rs` (AWS SDK
`create_bucket`), `validate/tests/s3_client_roundtrip.rs` (signed raw `PUT /validate`; validate
has no `wyrd-gateway-core` dev-dependency and I did not add one).

**In-process through `ContainerGateway::create_container`** — the method the CreateBucket handler
calls, so the same record and the same `require_absent` commit, not a raw writer — where the test
has no wire to send it on or the wire would disturb what it measures:
`s3_http_wire.rs` (tests that call the gateway directly), `e2e.rs`, `segmented_object_read.rs`,
`last_modified_monotonic.rs` (`gateway_over`), `consistency_observable.rs`,
`consistency_workload.rs`, `consistency_run_fdb.rs` (fdb feature; accepts `AlreadyExists` since
the cluster is live and persistent; `cargo check -p wyrd-server --features fdb --tests` clean),
and `request_capacity_planes.rs` (a wire CreateBucket is a `PUT` on the request plane and that
test asserts exactly one `op="put"` sample).

**Tests that passed only because of the missing bucket** — found and fixed:
`consistency_workload.rs::concurrent_workload_records_a_nonvacuous_genuinely_concurrent_history`
passed with every PUT answering 404, and `segmented_object_read.rs`'s
`an_unresolvable_object_fails_closed…` first assertion would have passed on `NoSuchContainer`.
To hunt the rest I ran the whole `wyrd-server`, `wyrd-validate` and `wyrd-gateway-s3` suites with
temporary tracing that logged every `NoSuchContainer` answer by test binary (removed before the
patch; `grep -rn nsc_trace crates/` is empty). Outside the new test, the only hits were the
start-up probes in `s3_bucket_create_head.rs:310` and `s3_bucket_list_location.rs:266`
(`GET /probe/no-such-key`, asserting only `404` to know the server is up) — still true and still
what they check. No other test reaches `NoSuchBucket` on an object verb.

### The raw seed helpers — which were replaced, which kept, and why

The brief: replace with CreateBucket where the file serves over HTTP; keep where the store is
seeded before the gateway exists.

| Raw writer (base) | Decision | Why |
|---|---|---|
| `server/tests/s3_list_objects.rs:78-88` | **Replaced** — SDK `create_bucket` in `start_gateway` | Serves over HTTP; only the bucket record was seeded; names (`bucket`, `real`, `empty`) are ones CreateBucket accepts. Module doc updated. |
| `validate/tests/smoke_loopback.rs:184-190` | **Replaced** — the tool's own `Probe::CreateBucket` per bucket | Same; `validate`, `validate-other` are valid names. Module doc updated. |
| `validate/tests/s3_client_smoke_verbs.rs:247-255` | **Replaced in `start_gateway`** (`Probe::CreateBucket`); **helper kept** for one test | `a_bulk_delete_with_failed_keys_fits_the_budget_with_41_internal_errors_and_not_42` writes 42 undecodable dirents into the store before the gateway exists, and seeds the record beside them. `start_gateway_seeding(&[])` became `start_gateway_without_bucket()`. |
| `server/tests/last_modified_monotonic.rs:611` | **Kept** | Wire legs (7)/(8) seed stamped objects into the store before the gateway exists. |
| `server/tests/s3_last_modified_agreement.rs:94-102` | **Kept** | Seeds two stamped objects through `write::commit_create` before `Gateway::new`. |
| `server/tests/s3_multipart_routing.rs:104-114` | **Kept** | See below. |
| `server/tests/s3_multipart_sessions.rs:312` | **Kept** | See below (also seeds `b2` mid-test through the store handle, `:1414`). |
| `server/tests/s3_multipart_parts.rs:521` | **Kept** | See below (also `b2` mid-test, `:2397`). |
| `server/tests/s3_multipart_complete.rs:414` | **Kept** | See below; the brief also requires every existing Complete test to stay unchanged. |
| `server/tests/s3_multipart_uploads_listing.rs:146` | **Kept** | See below. |
| `server/tests/s3_multipart_durability_gate.rs:265-280` | **Kept** | See below. |
| (inline) `server/tests/s3_key_length_limit.rs:146-152` | **Kept** | Bucket `b`, see below. |
| (inline) `server/tests/custodian_gc.rs:1477`, `:1627` | **Kept** | No S3 gateway in these tests (custodian loop over an in-memory store). |

**Judgement call for sign-off — the `b` / `b2` files.** The six multipart files and
`s3_key_length_limit.rs` serve over HTTP, so the brief's rule read literally says replace. I kept
them, for three reasons: (1) their bucket is `b` (and `b2`), which CreateBucket refuses —
`s3_allows_bucket_name` requires 3–63 bytes (`crates/gateway-s3/src/bucket.rs:83`) — so replacing
the seed means renaming the bucket through every path and expected body in each file
(`<Bucket>b</Bucket>`, `/b/k`, table rows): by a grep of bucket references that is ≈249 lines
(routing 33, sessions 29, parts 29, complete 26, uploads_listing 106, durability_gate 12,
key_length_limit 14); (2) none of these files needed migration — each seeds its own record, and
none was among the 95 failures; (3) the brief puts multipart behaviour out of scope and requires
existing Complete tests to stay unchanged. No raw writer was added anywhere. If you want these
moved anyway, it is a mechanical rename for a follow-up.

## Gates run

- New test: RED 5/1 on base → GREEN 6/0.
- `cargo test -p wyrd-core -p wyrd-custodian -p wyrd-gateway-core` — green after the signature change.
- `cargo test -p wyrd-server -p wyrd-validate -p wyrd-gateway-s3 --no-fail-fast` — green
  (the traced run above, exit 0), then the files re-edited after it
  (`smoke_loopback`, `s3_client_smoke_verbs`, `s3_client_roundtrip`, `s3_list_objects`,
  `s3_bucket_existence`) re-run green.
- `cargo fmt --all` applied.
- `cargo xtask ci` via `PDCA_WORKTREE=… ./engine/xtask.sh ci`: every step ran — typos, docs lint
  and render check, gitlink/unsafe/blackbox guards, `cargo fmt --check`, workspace clippy, build,
  `cargo test --workspace --exclude wyrd-dst` (254 test binaries, 0 failures), cargo-machete,
  `cargo deny` (advisories/bans/licenses/sources ok, all-features advisories ok), statics,
  deploy-guard, and `cargo clippy` + `cargo test -p wyrd-dst` under `--cfg madsim` (green). The run
  exited 1 on **one** clippy finding in the new test (`manual_contains`:
  `batch.deletes.iter().any(|key| *key == chosen)`); fixed to `batch.deletes.contains(&chosen)`
  (`s3_bucket_existence.rs:819`), then re-ran the exact step
  `cargo clippy --workspace --exclude wyrd-dst --all-targets` → exit 0, no warnings;
  `cargo fmt --all -- --check` → clean; the new test → 6/6 green.
- `patch.diff` checked with `git apply --cached --check` against the base index → applies cleanly.

## Rubric self-review

- One clock per lifecycle: no new clock; `delete_object` / `commit_written` keep `now_millis()`.
- Narrow seams: `ObjectGateway` unchanged in shape; one new error variant; S3 words only in
  `gateway-s3`.
- No DST-reachable global; no new crate (no `forbid(unsafe_code)` root to add; the new test file
  carries it).
- Absent entries → explicit error: an absent bucket is `NoSuchContainer`, never a silent skip or
  `NoSuchKey`; a key with no `/` fails closed.
- Transactions: the bucket precondition is in the same `WriteBatch` as the write/delete, and is
  counted before `retire` sizes the batch.
- Await discipline: no lock held across an await in production code; the test wrapper's
  `Mutex` is released before the inner commit.
- Test fidelity: the new destructive path's seeded Tier-0 DST is deferred with the required
  marker (`// deferred: #1226 — seeded Tier-0 DST of the bucket precondition`,
  `crates/core/src/metadata.rs:115`); the server composition root is not a `crates/dst`
  dependency, so (C)'s Tokio legs cover it in this slice, as the brief says.
- Docs currency: §05 and §06 updated in the same patch (above).
- No workflow edits.

## External dependencies

None needed beyond what the brief lists (none).

## Housekeeping

Scratch: `$PDCA_SCRATCH/pdca-builder-1223-scripts` (≈1 MB of logs and the one-off `None`-insertion
script; no build directories — every build used the worktree's own `target/`). Left for the
harness to reclaim. Nothing was pushed and no PR was opened.
