# Build notes — issue #1224 (S3 DeleteBucket behind a deletion fence)

## Base

- Target: the stacked integration tip `ee3a0114b11cca13b36c9a99eff0b6b85645e466`
  (`ee3a011 pdca-integrate: issue_1223`) in `$PDCA_WORKTREE`. #1223's own commit is `384a44a`
  (#1222 `07e20ca`, #1221 `263dbf0`). Every `path:line` below is on the patched tree unless it
  says "base".
- `patch.diff` is `git diff` of the worktree against `ee3a011`, the two new files included.

## What changed, and why

The brief asks for DeleteBucket that removes a bucket's record only when the bucket is empty,
and a fence that every write in the bucket honours, so no object or upload can land in a bucket
whose emptiness check already ran (ADR-0046 decision 5). I built the fence as a key of its own
and put its check into the one shared bucket precondition, so all four writers get it from one
line.

### Core: the fence in the one bucket precondition

- `crates/core/src/metadata.rs:115` — new `bucket_fence_key(name)` = `bucket-deleting:{name}`,
  the key decision 5 sketches. Its prefix differs from `bucket:` at the 7th byte, so the
  ListBuckets scan of `bucket:` never sees it.
- `crates/core/src/metadata.rs:132-135` — `require_bucket` now takes the bucket name and adds
  `require_absent(bucket_fence_key(bucket))` beside the marker `require`. Object PUT (create and
  overwrite), DeleteObject's unlink, multipart Create's admission and Complete's flip all call
  it (brief's peer callsite), so the fence lands once and covers all four. The `#1226` deferral
  marker sits here (`:133`): this is the fence's composition.
- `crates/core/src/metadata.rs:144-170` — `BucketPin` now carries the bucket name;
  `BucketPin::read` (`:154`) answers `None` when the record is absent **or** the fence stands.
  This makes the server's writers refuse a fenced bucket before committing and classify a lost
  commit as `NoSuchContainer`.
- `crates/core/src/multipart/create.rs:357`, `:366`, `:414`, `:670-677` — Create reads the
  fence with the marker (`View::fence`) and judges a fenced bucket `NoSuchBucket`. Without this
  read, a Create whose commit lost to the fence would retry until its contention budget ran
  out and answer `503 SlowDown`, not `404`.
- `crates/core/src/multipart/complete.rs:1161` — Complete's `validate` (run before its own
  session fence, and again behind it) refuses a fenced bucket `NoSuchBucket`, so a Complete in a
  bucket a delete holds commits nothing to the session (D1).
- `crates/core/src/multipart/complete.rs:1188-1196` — new helper `fenced`.
- `crates/core/src/multipart/complete.rs:1780-1790` — the lost-flip re-read now also reads the
  fence: a flip that lost while the fence stands is `NoSuchBucket` (D2). Without it the flip
  retries until `R_PUBLISH` and answers `409 OperationAborted` (shown below).
- `crates/core/src/multipart/complete.rs:1956` — the flip passes the bucket name to
  `require_bucket` (the precondition was already routed through the helper on this base, so no
  second copy was needed).
- Module-doc tables in `create.rs` and `complete.rs` updated to name the new precondition.

### Gateway seam

- `crates/gateway-core/src/lib.rs:498` — new `ContainerDeleteAnswer { Deleted, NotEmpty,
  NoSuchContainer, Superseded, Unsupported }`; `:562` — new default method
  `ContainerGateway::delete_container`, answering `Unsupported` for a gateway with no
  container concept (as create does), with its contract in the doc comment.

### S3 wire

- `crates/gateway-s3/src/bucket.rs:440` — `DELETE_BUCKET_QUERY_KEYS = ["x-id"]`.
- `crates/gateway-s3/src/bucket.rs:458-514` — `delete_bucket`: a query key outside the list is
  `501 NotImplemented` (so `DELETE /b?lifecycle`, `?tagging`, `?abac` never delete the bucket;
  the denylisted ones were already `501` at `routing.rs:15-53`), a name with `/` is
  `400 InvalidBucketName` (as the object verbs since #1223), then the answer mapping: `204`,
  `409 BucketNotEmpty`, `404 NoSuchBucket`, `409 OperationAborted`, `501`, or the usual error
  response (`500 InternalError` for a store fault). No other naming rule applies, as for
  HeadBucket. `x-amz-expected-bucket-owner` keeps the existing `#513` deferral marker (`:485`).
- `crates/gateway-s3/src/dispatch.rs:197` — the `Method::DELETE` arm on the bucket route; other
  methods keep the existing `400`.

### Composition root

- `crates/server/src/container_delete.rs` (new, 210 lines) — the protocol. `delete` (`:75`) holds
  the second `#1226` marker (`:79`), as the brief asks ("at DeleteBucket's implementation").
  Steps:
  1. **Acquire** (`:91-104`): read the record (`404` when absent), mint a 128-bit token
     (`:204`, from `crate::random_u64`, the gateway's one randomness source), commit
     `require(record)` + `require_absent(fence)` — or `require(fence == bytes found)` to take
     over a fence that stands — + `put(fence, token)`.
  2. **Check** (`:106-110`, `:152-163`): one `scan_page` of at most one dirent under
     `dirent:0/{name}/`, then `upload_in_progress`.
  3. **3a Remove** (`:122-133`): `require(record)` + `require(fence == token)` + delete both.
     **3b Release** (`:112-120`, `:174-182`): `require(fence == token)` + delete the fence,
     answering `NotEmpty`.
  A lost step 1 or 3a reads the record again (`:139-147`): gone → `NoSuchContainer`, else
  `Superseded`. A store error or unknown outcome after step 1 is sent runs one best-effort,
  token-checked release before the error returns (`:188-198`), the rubric's "roll back before
  an early return"; `CommitUnknownResult` is an `Err`, so it is handled before the `Conflict`
  arm can see anything.
- `crates/server/src/multipart.rs:801-822` — `upload_in_progress`: one scan of `mpu:`, a session
  on `{container}/…` under the root that core's list table lists (`Open`, `Completing`). A key or
  record that does not decode is an error, never skipped (rubric: absent or torn entries are
  explicit errors).
- `crates/server/src/lib.rs:19` (`mod container_delete`), `:951` (`delete_container`).
- `crates/server/src/lib.rs:421` — new `container_exists`, which reads the record only. GET
  (`:607`), ranged GET (`:703`) and HEAD (`:815`) now call it instead of `container_pin`. Reason:
  once `BucketPin::read` became fence-aware, the reads would have answered `404 NoSuchBucket`
  during any delete, including one that then finds the bucket not empty and releases. Reads
  cannot change emptiness, so they do not need the fence; the test pins this (a GET during a
  held delete answers the object, `d1_a_delete_object_…`).
- `crates/server/src/lib.rs:383-389` (PUT's lost-commit classification) and the DeleteObject
  loop's comments — they classify through the fence-aware `container()`, so a commit lost to the
  fence answers `NoSuchContainer`. Only comments changed there.

### Validator

- `crates/validate/src/matrix.rs:327-331` — `DeleteBucket` row is now
  `Row::not_checked(Op::DeleteBucket, 735, gw!("1809-1815 (bucket path, DELETE: DeleteBucket)"))`.
  The `invalid` helper (base `:268-277`) had no other caller, so it is removed (otherwise
  dead code fails clippy `-D warnings`). Profile doc updated (`:277-278`).
- `crates/validate/tests/capability_matrix.rs` — exact-row assertion now
  `(DeleteBucket, bucket_served)`. Three tests used `row(DeleteBucket)` as `pre-0.1`'s
  `400`-with-code refusal row. Following #1221's precedent (it moved the no-body `HeadBucket`
  row to a test-local profile), they now judge against a new test-local profile `REFUSED`
  (`CopyObject` 501, `DeleteBucket` 400 `InvalidRequest`, `PutObject` and `ListObjects`
  required) through `coded_400_row()`. The exercises and expected verdicts are unchanged:
  `any_2xx_to_an_unsupported_row_is_unexpected_support`,
  `unsupported_row_with_its_error_body_cut_off_is_unsettled`,
  `any_fatal_fails_the_run_naming_every_fatal_row`. One assertion is added: under `pre-0.1`,
  `DeleteBucket` answered `204` is not fatal.
- `crates/validate/tests/s3_client_smoke_verbs.rs` — the probe-answer table's DeleteBucket case
  is now `404 NoSuchBucket` (`no_such_bucket()` added; `invalid_request()` lost its last caller
  and is removed). In the bucket-name probe test, an S3-allowed name is now created (`200`) then
  deleted (`204`) on each endpoint form, so the `created` set (which existed only because the
  second form's create hit an existing bucket) is gone; a name never created is
  `404 NoSuchBucket`; `wyrd/validate` (sent `wyrd%2Fvalidate`) is `400 InvalidBucketName`. `.`
  and `..` reach the bucket route as given and answer `404 NoSuchBucket`.

### Retired tests (retired, not weakened)

- `crates/validate/tests/smoke_loopback.rs`:
  `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (base `:3775-3778`)
  and its only caller-less helper `bucket_probe_answered_2xx` (base `:3732-3773`), plus the
  module-doc clause that described them (base `:83-85`). Reason, per the brief: the smoke no
  longer sends a probe for a row that is not `Unsupported` (`crates/validate/src/smoke.rs:969-976`
  on base), and `unexpected-support` is a verdict only an unsupported row can get. Nothing else
  used the helper; `s3_allows_bucket_name` and `outside_the_run` keep other callers.
- No other test was removed. `crates/validate/src/smoke.rs` is unchanged (no new smoke check;
  #735's).

### Docs (rubric: docs currency)

- `docs/design/architecture/06-runtime-view.md` — new DeleteBucket paragraph after the
  ListBuckets/GetBucketLocation one, naming ADR-0046 decision 5 and #1224: fence key, steps,
  take-over, answers, the fence on every write, reads unaffected, terminal sessions outliving the
  bucket, query and `/` refusals, #1226.
- `docs/design/architecture/05-building-block-view.md:137` — `ContainerGateway` now "creates,
  heads, deletes and lists"; `delete_container`'s answers; the precondition's fence half.
- ADR-0046 not edited (Accepted and frozen).

## ADR-0046 decision 5 — fill-in or departure?

I read it as a fill-in of the sketch, not a departure. The ADR names a separate fence key
(`bucket-deleting:{name}` as its example), acquisition gated on the marker present and the fence
absent with a unique attempt token, every later step preconditioned on the exact token, and stale
fences taken over by compare-and-set on their exact bytes. Choices the sketch leaves open, made
here, for the human to check:

1. **Take-over is unconditional.** Any DELETE that finds a fence takes it over; there is no age
   or lease. No step reads a clock, so the protocol adds no time-based lifecycle (ADR-0009).
   Cost: two overlapping DELETEs of one bucket can take the fence from each other; the loser
   answers `409 OperationAborted` (retryable) and never removes a fence it does not hold. With
   the bucket empty, the last to take the fence completes.
2. **What a lost step answers:** step 1 or 3a lost → `NoSuchBucket` if the record is gone, else
   `OperationAborted`; 3b lost → `BucketNotEmpty` (what this attempt found).
3. **Reads ignore the fence** (above), writes honour it.
4. **"Empty"** counts any dirent under `{name}/` and any `Open`/`Completing` session; `Aborting`
   and `Completed` sessions do not hold the bucket (brief's live/terminal split; (F) proves their
   reaper teardown finishes without the record).

If the human reads (1) as a departure (decision 5 says "stale" fences, which could imply an age
test), a superseding ADR is theirs to call.

## The test — `crates/server/tests/s3_bucket_delete.rs` (new, 19 tests)

Served in-process through `wyrd_server::cli::serve_s3` over a real `Gateway` on in-memory redb,
signed raw HTTP, strict response parsing (copied from `s3_bucket_existence.rs`; a test crate has
no shared module). Races are driven by `Hooked`, a wrapper on the base's public `MetadataStore`
trait that holds one chosen commit `Before` it reaches the store or `After` it landed. The fence
key is spelled from the ADR (`bucket-deleting:`) in a test-local helper; no symbol this change
adds is used, so RED is never a build error. Every start holds one file-local
`tokio::sync::Mutex` across `set_var("WYRD_S3_MULTIPART_REAPER_DEPLOYED", "true")` and the first
answered request (the `s3_multipart_uploads_listing.rs` pattern).

Legs → tests: (A) `a_an_empty_bucket_is_deleted_and_can_be_created_again`; (B)
`b_a_bucket_holding_an_object_is_not_deleted`, `b_a_bucket_holding_an_open_upload_is_not_deleted`;
(C) `c_a_bucket_never_created_is_no_such_bucket` plus a guard leg
`c_a_delete_that_is_not_delete_bucket_never_deletes_the_bucket` (`?abac`, `?lifecycle`,
`/photos%2Fsub`); (D1) one test per writer — PUT, DeleteObject, Create, Complete — each covering
the `204` (empty) and `409` (not empty, then the write succeeds) resumptions where they apply;
(D2) one test per writer, held before its own commit (PUT: puts `dirent:0/photos/k`;
DeleteObject: deletes it; Create: puts `mpu:…`; Complete: its flip, which puts the dirent), then
the delete acquires and is held, then the writer resumes; (E)
`e_concurrent_deletes_remove_the_bucket_at_most_once` (8 racers, empty and non-empty),
`e_a_stopped_delete_is_taken_over_and_its_removal_fails`,
`e_a_stopped_delete_is_taken_over_and_its_release_fails`,
`e_a_stale_fence_is_taken_over_by_a_later_delete` (planted bytes); (F)
`f_an_aborted_upload_outlives_its_bucket_and_the_reaper_ends_it`,
`f_a_completed_upload_outlives_its_bucket_and_the_reaper_ends_it` (one pass inside the window
keeps the record; passes at `now + W_TOMBSTONE_MILLIS + 1 s` remove it).

The (F) reaper runs as `reconcile_step` with only its `ReaperContext` — the record-only pass the
no-fleet custodian and the operator one-shot run — as `s3_multipart_sessions.rs`'s
`abort_fences_and_the_reaper_tears_down` does, rather than leg L's fleet loop: no chunk servers
are needed, since no part bytes are owed (the aborted upload has no part; the completed upload's
part became the object, which was deleted through the normal path).

One reading to flag: (D1) Complete "commits nothing" is checked as "the whole store unchanged
except `meta:next_inode`". The server mints the inode a Complete's flip may need from the shared
allocator *before* core runs (`crates/server/src/multipart.rs:480-484`, pre-existing: "one id is
spent on every Complete that gets this far, whatever it answers"). That bump is not in the bucket
and not new. Every other test compares the whole store (`scan(b"")`) before and after.

### RED → GREEN (runs through cargo with a `timeout`, see *Runner*)

- **GREEN** (patched tree): `cargo test -p wyrd-server --test s3_bucket_delete` — 19 passed, 0
  failed; repeated 8 more times, 19/19 each time.
- **RED** (base `ee3a011` with only the new test file added; production changes set aside and
  restored byte-for-byte afterwards, checked with `cmp`): **19 failed, 0 passed**, all by
  assertion, none by build error or timeout. The base answers every `DELETE /{bucket}`
  `400 InvalidRequest` ("expected a bucket-scoped object path"): 7 legs fail on that status
  directly; the 10 legs that hold a delete fail with "answered 400 before it reached its hold";
  `e_concurrent_…` fails on "one racing delete removed photos" (0 ≠ 1); the stale-fence leg fails
  first on `PUT /photos/k under a stale fence` answering `200` (the base writes through a fence).

### Demonstrated negations (each applied to the patched tree, run, then reverted; `cmp` against
the saved copy confirmed the restore)

1. **The brief's required one** — drop the fence `require_absent` from the object PUT's commit but
   keep the fence read: in `crates/core/src/metadata/ops.rs:62` (`create_leased`, the PUT's
   create batch) replace `in_bucket(bucket, …)` with a batch that requires only
   `bucket:{name} == marker`; `BucketPin::read` still reads the fence. Result:
   `d2_a_put_whose_commit_meets_the_fence_lands_nothing` **FAILED** (`left: (200, None)`,
   `right: (404, Some("NoSuchBucket"))` — the PUT published into a bucket under deletion) and
   `d1_a_put_into_a_bucket_being_deleted_commits_nothing` **passed**. So (D2) catches a fence
   that is only read, which (D1) cannot.
2. `BucketPin::read` ignoring the fence (`if false && …` at `metadata.rs:158`): (D1) PUT, (D1)
   DeleteObject and (D2) PUT fail with `409 OperationAborted` instead of `404 NoSuchBucket` —
   the precondition still stops the commit, but the answer is wrong.
3. Complete's lost-flip re-read ignoring the fence (`|| (fenced && false)` at
   `complete.rs:1787`): (D2) Complete fails (`409 OperationAborted` instead of `404
   NoSuchBucket`); (D1) Complete still passes (its refusal is `validate`'s).

## Refute-your-own-test (a)/(b)/(c)

- **(a) Genuine red?** Yes. With every production change reverted the file builds and all 19
  tests fail by assertion (counts above). With only the PUT's `require_absent` removed, (D2) PUT
  goes red while (D1) PUT stays green, so the writer-side precondition is bound by the test, not
  just the read.
- **(b) Production path?** Yes. Requests go over TCP to `wyrd_server::cli::serve_s3` → the S3
  router → `delete_bucket` → `Gateway::delete_container` → `container_delete::delete` on a real
  redb store; writers go through the real PUT/DeleteObject/multipart paths and core's
  Create/Complete. `Hooked` only forwards calls and delays one chosen commit; it never answers in
  place of the store. The reaper is the custodian's real `reconcile_step`.
- **(c) Fixture includes the fault?** Yes. The racing writer and the delete run concurrently
  against the same store, with the commit interleavings forced by holds on real commits; the
  stale fence is real bytes planted at the real key, and a real stopped delete (held after its
  fence landed) is taken over. Terminal sessions in (F) are produced by real Abort and Complete
  requests, and the bucket record is truly absent when the reaper runs.

## Runner

`pdca.toml`'s runner is `./engine/xtask.sh ci` (`cargo xtask ci`, the full gate). It has no
per-test entry point, so while developing I ran the new test with
`timeout <N> cargo test -p wyrd-server --test s3_bucket_delete` (bounded by `timeout` and the tool
timeout) and the touched validate tests the same way. I did not run `engine/scripts/run-verify.sh`:
it mutates the `../wyrd-verify` and `../wyrd` worktree metadata and runs raw `cargo test` itself.
The final tree was run through `./engine/xtask.sh ci` once (result below).

**Gate result.** `./engine/xtask.sh ci` on the patched tree: every stage passed — fmt, clippy
(`--workspace --exclude wyrd-dst --all-targets`), build, `cargo test --workspace --exclude
wyrd-dst` (255 `test result: ok` lines, 0 `FAILED`), cargo-machete, cargo-deny (all three runs),
conformance vectors, `xtask statics`, `deploy-guard`, `unsafe-guard`, `blackbox-guard`,
`gitlink-guard`, docs lint and render, and `wyrd-dst` clippy and tests under `--cfg madsim` —
except **`typos`**, which flagged one word in a test comment (`/// How many DELETEs (E) sends at
once.` read as a misspelling of `DELETE`). I changed it to "DELETE requests"; `typos` over the
whole repo and `cargo fmt --check` are then clean and the new test still passes 19/19. I did not
re-run the whole gate for that one-word comment change; Check's gates re-run it.

## Commit-readiness

`cargo fmt --all -- --check` clean; `cargo clippy -p wyrd-core -p wyrd-gateway-core
-p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate --all-targets -- -D warnings` clean (one
`manual_contains` in the new test fixed); `typos` clean. The target's commit hook
(`.pre-commit-config.yaml`) is a secret guard: no machine-local file is in the diff, and
`gitleaks stdin --redact --ignore-gitleaks-allow` (v8.30.1, the version the hook pins) finds
nothing in any of the 16 changed files (the new test uses the AWS documentation example keys the
existing S3 tests use). `patch.diff` applies cleanly to `ee3a011` (`git apply --cached --check`
on a scratch index). New lines are within 100 columns except markdown table
rows in module docs, which the existing tables in those files already exceed.

## Rubric self-review (AGENTS.md "Review rubric & protocol")

- **One clock per lifecycle:** the delete reads no clock; the fence has no age. (F)'s reaper uses
  a `ManualClock` set from the wall clock the gateway stamps from (test only).
- **Narrow trait seams:** one default method on the existing `ContainerGateway`; no new trait.
- **Validation at decode / protocol strictness:** DELETE takes only `x-id`; `/` in the name is
  refused. Considered and left: a body on `DELETE /{bucket}` is ignored, as DeleteObject's is
  (documented in `bucket.rs`).
- **Absent entries are explicit errors:** a torn session record or key fails DeleteBucket
  (`multipart.rs:814-815`); a fence's value is opaque and never decoded, so a torn fence is taken
  over, not trusted.
- **Transactions:** best-effort token-checked release before every error return after step 1;
  `CommitUnknownResult` arrives as `Err` and is handled before `Conflict`.
- **Await discipline:** no lock or guard is held across an await in production code.
- **No DST-reachable global state; `#![forbid(unsafe_code)]`:** no new crate root; the new test
  file carries `#![forbid(unsafe_code)]`. `random_u64` is the existing source.
- **Test fidelity:** a new destructive, concurrent path → seeded Tier-0 DST deferred to #1226,
  marker at `metadata.rs:133` and `container_delete.rs:79`.
- **Docs currency:** new API op and seam method → `05-building-block-view.md` and
  `06-runtime-view.md` updated in this patch.
- **Workflow edits:** none.

## Ruled out

- **Fencing inside the bucket record** (rewriting `bucket:{name}` to a "deleting" state): breaks
  decision 2 (the record is immutable) and would change the bytes every writer pins, so a
  released delete would leave every in-flight writer's precondition stale. A separate key keeps
  the record's bytes stable.
- **Only reading the fence in writers** (no `require_absent` in the commit): races; negation 1
  shows the failure.
- **A clock-aged fence** (take over only after N seconds): adds a time-based lifecycle and a
  clock to a path that has none, and a crashed delete would block the bucket for N seconds; an
  unconditional, token-checked take-over is enough for exclusivity.
- **Fence-aware reads:** would make a bucket unreadable during a delete that then fails;
  emptiness only depends on writes.
- **Counting `Aborting`/`Completed` sessions as "not empty":** would let a client's abort block
  bucket deletion until the reaper runs; (F) shows their teardown completes without the record.

No external dependency was missing; no NEEDS-HUMAN item.
