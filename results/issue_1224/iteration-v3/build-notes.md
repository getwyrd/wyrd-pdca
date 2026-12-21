# Build notes — issue #1224 (S3 DeleteBucket behind a deletion fence), iteration 3

## Base

- Target: the stacked integration tip `ee3a0114b11cca13b36c9a99eff0b6b85645e466`
  (`ee3a011 pdca-integrate: issue_1223`) in `$PDCA_WORKTREE`. #1223's own commit is `384a44a`
  (#1222 `07e20ca`, #1221 `263dbf0`). Every `path:line` below is on the patched tree unless it
  says "base".
- `patch.diff` is `git diff` of the worktree against `ee3a011` plus the two new files
  (`crates/server/src/container_delete.rs`, `crates/server/tests/s3_bucket_delete.rs`), 25 files.

## How this iteration started

I applied iteration 2's `patch.diff` (clean on `ee3a011`) and changed it to answer the round-2
carry-forward. The protocol, fence key, incarnation, body check, validator changes and the retired
smoke test are iteration 1's and 2's (`iteration-v1/build-notes.md`, `iteration-v2/build-notes.md`)
and are unchanged here except as listed. Nothing from iteration 2 was dropped.

## Carry-forward findings and what I did about each

| Finding (round-2 carry-forward) | What changed |
|---|---|
| **C5 / T4 / T5: buffered `Gateway::put_object` and CLI `wyrd put` skip the fence** (`lib.rs:310`, `write.rs:390`, `cli/store.rs:397` on iteration 2) | Both now read the bucket their key names and commit under its pin (section 1). Three new tests. |
| **C5 / T4 / T5: DeleteObject retries take a fresh pin** (`lib.rs:874`) | The pin is read once; every retry first checks the bucket is still that one (section 2). New (G) leg. |
| **Adversary: a client that hangs up mid-DELETE leaves the fence** | `delete_container` runs the protocol on a spawned task, as the multipart verbs do (section 3). New (E) leg. |
| **Adversary: the fail-closed path for torn `mpu:` records has no test** | New (E) leg covering both the bad key and the bad value. |
| **T4 Contribution: prior art not established** | Not build work. Local evidence only, below. |

### 1. Every writer of a bucket's names honours the fence

**The defect.** A key `photos/k` is a dirent under the root whatever wrote it. The S3 verbs pinned
the bucket; the buffered PUT passed `None` (iteration 2 `lib.rs:310`) and `wyrd put` went through
`write::write_new_object`, which passes `None` (iteration 2 `write.rs:390`). So either could
publish `photos/k` after DeleteBucket's emptiness check, and the delete then removed the record
with an object under it.

**The fix.** One reader, one pin type, used by both writers:

- `BucketPin` now carries `marker: Option<Bytes>` (`crates/core/src/metadata.rs:243-293`). The new
  `BucketPin::read_as_named` (`:268`) returns the record's bytes when the bucket exists, the
  record's absence when it does not, and `None` when a delete holds the bucket. `BucketPin::read`
  (`:254`), used by the S3 verbs, is that read filtered to buckets that exist, so its behaviour is
  unchanged. `BucketPin::require` (`:289`) applies `require_bucket` (`:216`) to a pin with bytes
  and the new `require_no_bucket` (`:233`) to one without.
- `require_no_bucket` is `require_absent(bucket:<name>)` only. A fence never stands without its
  record: step 1 puts it only in a commit that requires the record
  (`crates/server/src/container_delete.rs:104-111`), and step 3a removes the record only together
  with the fence (`:135-140`). So the record's absence at the commit also proves no delete holds
  the name. I first wrote it with `require_absent(fence)` as well; mutation m3b (below) showed that
  check could never change an outcome, so I removed it and wrote the reason into the doc comment.
  `read_as_named` reads the fence only when the record exists, for the same reason (`:270-273`).
- `named_bucket` and the `Named` enum (`crates/server/src/lib.rs:575-606`): split the key at its
  first `/` (ADR-0046 decision 3) and answer `Uncontained` (no `/`), `Pinned(pin)` or `Deleting`.
- Buffered PUT (`crates/server/src/lib.rs:292-326`, doc `:287-291`): reads `named_bucket` after the size check and
  before the data phase (`:297-301`), refuses `Deleting` with `NoSuchContainer`, and passes the pin
  to `commit_written` (`:325`). `commit_written`'s loss classification now calls
  `lost_container` (`:403`, `:438-451`): a pin with bytes lost to its bucket when the bucket now has
  no record or is fenced (the old rule); a pin without bytes lost to a delete only when a fence
  stands, and a bucket created under it is `Conflict`.
- CLI: `wyrd put`'s two compositions (local disk, `crates/server/src/cli/put_get.rs:99-107`, and
  cluster, `crates/server/src/cli/store.rs:387-397`) now share one function, `put_as_named`
  (`store.rs:414-461`). It reads `named_bucket` before allocating an inode, refuses `Deleting`, and
  writes through the new `write::write_new_object_in` (`crates/core/src/write.rs:413`), which is
  `write_new_object` with a bucket pin; `write_new_object` (`:377`) now delegates with `None`, so
  its ~40 test callers are untouched. A lost create under a pin whose bucket is no longer as read
  is an error naming the bucket (`store.rs:450-458`, `bucket_changed` `:464`), not "key already
  exists". `cluster_store_put` keeps its public signature.
- `create_leased`'s doc (`crates/core/src/metadata/ops.rs:43-48`) says who passes an as-named pin.

**Why not make the buffered PUT and `wyrd put` strict** (refuse any `name/…` key whose bucket has
no record, like the S3 PUT)? It is the shorter rule, but it changes those writers' contract and
breaks existing tests that write `bucket/…` with no bucket record:
`crates/server/tests/s3_http_wire.rs` (3 tests: `:576`, `:639`, `:701`),
`crates/server/tests/gateway_recover_totality.rs` (3 tests: `:226`, `:320`, `:387`),
`crates/server/tests/cli_roundtrip.rs:25` (`--key obj/one`). It would also leave `wyrd put`
unable to write a key with a `/` on any store that has no S3-created bucket: the CLI has no
command to create one. ADR-0046 decision 4 is written for the S3 front door. The as-named rule
closes the finding (nothing lands under a name a delete holds, and a delete that found the bucket
empty never leaves an object under it) with no change for keys under names with no bucket.
**For the human:** this keeps "a key `x/y` written by the CLI with no bucket `x`" possible, as it
was before #1224. After a `204`, `wyrd put --key photos/k` still writes `photos/k` as a key in no
bucket; S3 then answers `NoSuchBucket` for it until `photos` is created again, when it shows up.
If you want the strict rule, it is a follow-up with the test edits above.

### 2. DeleteObject keeps the bucket it first read

`delete_object` (`crates/server/src/lib.rs:950-1000`) reads the pin once, before the loop (`:962`).
Each retry first calls `same_container` (`:965`, defined `:453-465`): `NoSuchContainer` when the
bucket has no record or is fenced, `Conflict` (`409 OperationAborted`) when it is a different
record (deleted and created again), otherwise go on. The same check classifies the last lost
attempt after the loop (`:998`). So a retry never removes an object from a bucket created under
the request. `Conflict` matches what a PUT pinned across a re-create already answers
(`06-runtime-view.md`, #1223). Iteration 2's adversary called this finding a false positive; the
sign-off asked for the fix, and the new (G) leg shows the old code deleting the replacement.

### 3. A client that hangs up does not leave the fence

`Gateway::delete_container` (`crates/server/src/lib.rs:1050-1070`) spawns
`container_delete::delete` on its own task and only awaits the handle, through multipart's
`joined` (now `pub(crate)`, `crates/server/src/multipart.rs:980`), with the request's tracing
span. A dropped request detaches the task and never aborts it. This is the same pattern and the
same reason as the multipart verbs (`crates/server/src/multipart.rs:13-35`, "A commit once sent is
never abandoned"): the task is the request's own commit, so the rubric's "spawned helper tasks are
aborted on drop" does not apply, and each step is one store call bounded by the store's deadlines.
The module doc no longer lists "a dropped request" as a way to leave a fence
(`crates/server/src/container_delete.rs:36-47`, new paragraph `:65-69`).

### 4. Torn session records

No production change: `upload_in_progress` already fails on both a key that names no upload id
and a value that does not decode (`crates/server/src/multipart.rs:814-815`). The new leg covers
each `?` separately (mutations m6a, m6b).

### 5. Docs

- `docs/design/architecture/06-runtime-view.md:104` — the hang-up rule replaces "a fence ... whose
  request was dropped ... holds the bucket"; the buffered PUT and `wyrd put` honour the fence, with
  the no-record rule and its reason; DeleteObject keeps its first record across retries.
- `docs/design/architecture/05-building-block-view.md:137` — `delete_container` runs on its own
  task; DELETE reads the record once and checks it on each retry; the buffered PUT and `wyrd put`
  paragraph replaces "is made in no container and carries none".
- `docs/design/architecture/14-threat-model.md` — the §14.5 row names all writers, the DeleteObject
  retry pin and the spawned delete; the §14.7 row names the new legs.
- `crates/gateway-core/src/lib.rs:367-369` — the seam's *Containers* paragraph: a write or removal
  pinned to a container deleted and created again does not land in the new one (`Conflict`).
- `crates/server/src/lib.rs:287-291` — `put_object`'s doc states the container rule.

## The test — `crates/server/tests/s3_bucket_delete.rs` (new, 31 tests)

Iteration 2's 25 tests are unchanged except the (G) doc line about DeleteObject (now wrong, so
reworded). Six tests are new. The fixture keeps an `Arc` of the `Gateway` it serves
(`Served::gateway`) so the buffered PUT can be driven directly; the CLI leg calls the base's public
`wyrd_server::cli::cluster_store_put` over the same `Hooked` store with an `FsChunkStore` of its
own. No symbol this patch adds is used, so RED is never a build error.

- **(D1)** `d1_a_buffered_or_cli_put_into_a_bucket_being_deleted_commits_nothing` (`:2139`): for
  each writer, under a held delete of the empty bucket the write is refused for its bucket and the
  store is byte-identical; the delete resumes `204`. Then on a bucket holding an object the same,
  the delete resumes `409 BucketNotEmpty`, and the writer stores its object (HEAD `200`).
- **(D2)** `d2_a_buffered_or_cli_put_whose_commit_meets_the_fence_lands_nothing` (`:2211`): each
  writer held before its create commit, the delete lands its fence and is held, the writer resumed
  is refused for its bucket with the store unchanged, the delete resumes `204`, and no `photos/k`
  dirent is left.
- **(D2)** `d2_a_put_as_named_under_no_bucket_never_lands_under_a_bucket_being_deleted`
  (`:2257`): each writer reads `photos` with no record and is held before its commit; `photos` is
  created and a delete lands its fence; the writer is refused and changes nothing; the delete is
  `204`, nothing left. A write with no bucket and no fence is then stored as named (HEAD `/photos`
  still `404`). Last, a writer held while `photos` is only created under it publishes nothing
  (buffered `Conflict`, CLI error naming the bucket).
- **(E)** `e_a_session_record_the_delete_cannot_read_fails_the_delete` (`:2698`): a real `Open`
  session's bytes moved under `mpu:not-an-upload-id`, then a torn value under a well-formed key:
  each `DELETE /photos` is `500 InternalError`, no fence, record unchanged, the planted record
  unchanged; with both gone, `204`.
- **(E)** `e_a_delete_whose_client_hangs_up_still_ends` (`:2776`): with `photos/k` stored, the
  delete is held just after its fence landed, the client task is aborted (connection closed), and
  the test waits up to `HANG_UP_GRACE` (2 s) for the held commit's channel to close. It must not
  close: the held commit lives in the delete's task, not in the request. Then the hold is released
  and the fence must be gone within 30 s, the record unchanged, `PUT /photos/k2` `200`.
- **(G)** `g_a_delete_object_pinned_to_a_deleted_bucket_never_removes_from_the_bucket_created_again`
  (`:3089`): with creation times fixed to one millisecond, a DeleteObject of `photos/k` held before
  its commit; another DELETE removes `k`, `DELETE /photos` `204`, CreateBucket again (record bytes
  differ), `PUT /photos/k` publishes a replacement. The held DeleteObject resumed is
  `409 OperationAborted`, the replacement's dirent is unchanged and GET returns its bytes.

### RED → GREEN

- **GREEN** (patched tree): `cargo test -p wyrd-server --test s3_bucket_delete` — **31 passed,
  0 failed** (2.1 s), run four times during this iteration with the same result.
- **RED** (base `ee3a011` with only the new test file; the 23 modified tracked files reverted with
  `git checkout HEAD --`, the unreferenced `container_delete.rs` left in place; restored with
  `git apply` and checked with `cmp` against the saved diff, identical): **0 passed, 31 failed**,
  every one by assertion. The base answers every `DELETE /{bucket}` `400 InvalidRequest`; the six
  new legs fail with "answered 400 before it reached its hold" (D1/D2 buffered-or-CLI, D2 no
  bucket, hang-up) or `left: (400, Some("InvalidRequest")) right: (500, …)` / `(204, None)` (torn
  record, DeleteObject re-create).

### Mutations (each applied alone to the patched tree, the whole file run, the file restored;
script `$PDCA_SCRATCH/pdca-builder-1224-mut3/mutate.py`)

The base RED only shows the route is new. These show each new mechanism binds. m1a, m2a, m4 and
m5 put back exactly iteration 2's code for that path.

| | Mutation | Tests that went red |
|---|---|---|
| m1a | buffered PUT: no bucket read, no pin (iteration 2) | D1 buffered/CLI, D2 buffered/CLI, D2 no bucket |
| m1b | buffered PUT: bucket read kept, commit with no pin | D2 buffered/CLI, D2 no bucket (D1 stays green: a read alone refuses there) |
| m2a | CLI: no bucket read, no pin (iteration 2) | D1 buffered/CLI, D2 buffered/CLI, D2 no bucket |
| m2b | CLI: read kept, commit with no pin | D2 buffered/CLI, D2 no bucket |
| m3 | `require_no_bucket` drops `require_absent(record)` | D2 no bucket |
| m3b | (earlier version) no-bucket pin drops the fence's `require_absent` | **none** — so I removed that check (section 1) |
| m4 | DeleteObject takes a fresh pin per retry (iteration 2) | G DeleteObject |
| m5 | `delete_container` awaits the protocol in the request future (iteration 2) | E hang-up (fails at the "held commit was dropped with the request" assertion, 0.13 s) |
| m6a | torn `mpu:` key skipped (`continue`) | E torn record |
| m6b | torn `mpu:` value skipped (`continue`) | E torn record |
| m7 | **the brief's required negation**: the object create batch (`crates/core/src/metadata/ops.rs:64`) requires the record but not the fence's absence; every read of the fence kept | `d2_a_put_whose_commit_meets_the_fence_lands_nothing` and D2 buffered/CLI **red**; `d1_a_put_into_a_bucket_being_deleted_commits_nothing` **green** |
| m8 | `commit_written` never classifies a loss as a missing container | D2 PUT, D2 buffered/CLI, D2 no bucket |

So (D2) catches a fence that is only read, which (D1) cannot, as the brief asks; m1b and m2b show
the same for the two new writers.

## Refute-your-own-test (a)/(b)/(c)

- **(a) Genuine red?** Yes. With every production change reverted the file builds and all 31
  tests fail by assertion. Each targeted mutation above turns its test red, including the four
  that put back iteration 2's code for the paths the reviewers flagged.
- **(b) Production path?** Yes. S3 requests go over TCP to `serve_s3` → the router → the real
  `Gateway` on a real redb store. The buffered leg calls the production `Gateway::put_object` on
  that same gateway; the CLI leg calls the production `cli::cluster_store_put`, the function
  `wyrd put --endpoints` runs, which now shares `put_as_named` with the local-disk `wyrd put`.
  `Hooked` forwards every call; it only delays or fails a chosen commit or scan, or (in G) fixes
  `created_millis` in bucket records.
- **(c) Fixture includes the fault?** Yes. The races run the writer and the delete concurrently on
  one store, held at their real commits; the hang-up closes the real TCP connection mid-request;
  the torn records are real bytes at real `mpu:` keys, one of them a real session's bytes; the
  re-create goes through the real CreateBucket at a colliding creation time.

What is not proven: the local-disk `wyrd put` (`local_store_put`) is not driven by a test of its
own here. It is a three-line wrapper over the same `put_as_named` the cluster leg drives
(`put_get.rs:99-107`), and `cli_roundtrip.rs` (in the gate) still runs it end to end with
`--key obj/one`.

## Runner and gate

`pdca.toml`'s runner is `./engine/xtask.sh ci` (`cargo xtask ci`, the whole gate), which has no
per-test entry. While developing I ran the one test file with
`timeout 900 cargo test -p wyrd-server --test s3_bucket_delete`, always under `timeout`, as the
earlier iterations did. The final tree was run through `./engine/xtask.sh ci` with
`PDCA_WORKTREE` set; result in *Gate result* below.

**Gate result.** `./engine/xtask.sh ci` on the final tree: exit 0, `xtask ci: all checks passed`.
Every stage ran: `typos`, docs lint and render, `gitlink-guard`, `unsafe-guard`, `blackbox-guard`,
`cargo fmt --check`, clippy (`--workspace --exclude wyrd-dst --all-targets`), build,
`cargo test --workspace --exclude wyrd-dst` (255 `test result: ok` lines, no `FAILED`;
`s3_bucket_delete` 31/31, `cli_roundtrip` and `gateway_cluster` green), `cargo-machete`,
`cargo deny` (all three runs), conformance vectors, `xtask statics`, `deploy-guard`, and
`wyrd-dst` clippy and tests under `--cfg madsim`. `patch.diff` was built after the gate and is
byte-identical to the one the RED run used; it applies cleanly to a fresh index of `ee3a011`
(`git apply --cached --check`).

## Commit-readiness

- `cargo fmt --all -- --check` clean. `cargo clippy -p wyrd-core -p wyrd-gateway-core
  -p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate --all-targets -- -D warnings` clean (one
  `enum_variant_names` in the new test fixed by naming the enum `PutEnd`). `typos` clean on every
  changed file.
- The target's commit hook (`.pre-commit-config.yaml`) is a secret guard. No machine-local file is
  in the diff; the test uses the AWS documentation example keys the existing S3 tests use.
  `gitleaks stdin --redact --ignore-gitleaks-allow` (v8.30.1, the version the hook pins) finds
  nothing in any of the 25 changed or new files, nor in `patch.diff`.

## Rubric self-review (AGENTS.md "Review rubric & protocol")

- **One clock per lifecycle:** no new clock read. `put_as_named` keeps the CLI's existing
  `NOW_MILLIS` closure, moved, not changed.
- **Narrow seams:** no new trait or trait method. `Named`/`named_bucket` are `pub(crate)` in the
  composition root; `BucketPin::read_as_named`, `in_bucket`, `require_no_bucket` and
  `write::write_new_object_in` are core additions used by the server only.
- **Validation at decode:** unchanged.
- **Serialization identity:** no new persisted field this iteration.
- **Absent or unsupported entries:** a torn session record fails the delete, now tested on both
  paths; a lost create is classified by a re-read, never assumed.
- **Transactions:** no new early return over a live transaction; the delete's own best-effort
  release is iteration 2's and still covered.
- **Await discipline:** the new spawn is the request's own commit, as for multipart (section 3);
  no timeout wraps it, the store's deadlines bound each step.
- **No DST-reachable global state; `forbid(unsafe_code)`:** no new state, no new crate.
- **Test fidelity:** seeded Tier-0 DST still deferred to #1226 (markers at
  `crates/core/src/metadata.rs:217` and `crates/server/src/container_delete.rs:92`).
- **Docs currency:** behaviour changes documented in 05, 06 and 14 and on the seam.

## For the human at sign-off

1. **As-named writers keep writing under names with no bucket** (section 1). A deliberate choice
   to avoid changing the CLI's contract; the strict alternative and its cost are listed there.
2. **Departures from ADR-0046 carried over from iteration 2**, still open for you: the take-over of
   any fence (decision 5's sketch takes over only a crash-orphaned one; no attempt can tell the two
   apart without a clock, and brief (E) requires the take-over), and the incarnation as a third
   record field (decision 2 says "name and creation time, nothing else"). ADR-0046 is not edited.
3. **A fenced write answers `404 NoSuchBucket`**, as the brief requires, even when the delete then
   answers `409` and the bucket stays. The iteration-2 adversary asked whether a retryable answer
   would be better; that is a brief-level question, not changed here.
4. **Object `DELETE /b/k` still ignores its request body** (pre-existing, out of scope; noted in
   iteration 2; no issue opened).
5. **Prior art (T4).** In this worktree's history (`git log --all`) no commit or branch other than
   this chain implements DeleteBucket or a deletion fence; the matches are ADR-0046 itself
   (`ea0ecf2`) and the validator's unsupported-op probe (`a47826c`, `d15a594`) that iteration 1
   retired. I did not query GitHub for closed or rejected PRs.

## Scratch

Throwaway files are under `$PDCA_SCRATCH/pdca-builder-1224-mut3/` (mutation script, saved diffs,
RED and gate logs) and the cargo target dir `$PDCA_SCRATCH/pdca-builder-1224-target`. Left for
the harness to reclaim.

No external dependency was missing; no NEEDS-HUMAN external-dependency item.
