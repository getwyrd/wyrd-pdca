# Build notes — issue #1224 (S3 DeleteBucket behind a deletion fence), iteration 2

## Base

- Target: the stacked integration tip `ee3a0114b11cca13b36c9a99eff0b6b85645e466`
  (`ee3a011 pdca-integrate: issue_1223`) in `$PDCA_WORKTREE`. #1223's own commit is `384a44a`
  (#1222 `07e20ca`, #1221 `263dbf0`). Every `path:line` below is on the patched tree unless it
  says "base".
- `patch.diff` is `git diff` of the worktree against `ee3a011`, the two new files included
  (`crates/server/src/container_delete.rs`, `crates/server/tests/s3_bucket_delete.rs`).

## How this iteration started

I applied iteration 1's `patch.diff` (it applied cleanly to `ee3a011`) and changed it to answer
the carry-forward. The protocol, the fence key, the writer preconditions, the validator changes
and the retired smoke test are iteration 1's and are described in `iteration-v1/build-notes.md`;
they are unchanged here except where listed below. Nothing from iteration 1 was dropped.

## Carry-forward findings and what I did about each

| Finding (carry-forward) | What changed |
|---|---|
| **C5 / T4: delete then re-create can restore a stale writer's pin** (marker = name + `created_millis` only) | Each bucket record now carries a random 128-bit **incarnation** (below). (G) proves it. |
| **T4 / security: DeleteBucket mutates before checking its body** | The body is read whole and held to its signature before the seam is called. (C) proves it. |
| **T5: (F) aborted upload had no staged bytes** | (F) now stages a real part, checks the owed records exist after the `204`, and that they drain before the session record goes. |
| **Nothing tests that `Completing` keeps the bucket** | New (B) leg. Mutation e proves it binds. |
| **Three surviving mutants** (release on error, `lost()` answer, dirent `/`) | Three new legs. Mutations a, b, c (and d for the session scan's `/`) now go red. |
| **Trait doc says a taken-over attempt answers `Superseded`/`NoSuchContainer` only** | Doc lists `NotEmpty` too (`crates/gateway-core/src/lib.rs:552-558`, `:502-505`); the body check is stated at `:560-561`. |
| **Threat-model currency** (security advisory) | §14.1, §14.5, §14.7 updated. |

### 1. Bucket incarnation (the C5 / T4 identity finding)

**The defect.** A writer pins the record's exact bytes plus the fence's absence
(`crates/core/src/metadata.rs:216-221`). DeleteBucket removes both. If the name is created again
and CreateBucket happens to write identical bytes (same millisecond, or the clock stepped back),
both preconditions hold again, and a PUT or multipart Create that read the old bucket and was
paused before its commit lands in the new bucket.

**The fix.** `BucketRecord` gets an optional `incarnation` field
(`crates/core/src/metadata.rs:107-116`), a new type `BucketIncarnation`
(`crates/core/src/metadata.rs:129-185`): 32 lowercase hex digits, decoded strictly (any other
spelling, including `null`, is a decode error, ADR-0045; `present_incarnation` at `:119-127`
stops serde from reading `null` as `None`). It is omitted when absent, so a record written before
this change re-encodes byte for byte (rubric: serialization identity). CreateBucket mints one per
record from 128 random bits (`crates/server/src/lib.rs:937-948`), from the new helper
`random_u128` (`crates/server/src/lib.rs:514-519`), which is two draws of the gateway's existing
randomness source `random_u64`. The delete's fence token now uses the same helper
(`crates/server/src/container_delete.rs:208-213`). No writer changed: they already pin the bytes
they read, and those bytes now differ between creations.

**What the writers answer.** A PUT whose commit meets the new record answers `409
OperationAborted` (its existing lost-commit classification, `crates/server/src/lib.rs:383-389`:
the container exists, so `Conflict`), and publishes nothing. A multipart Create answers `404
NoSuchBucket`: its loop already treats "the marker changed since my first read" as no such bucket
(`crates/core/src/multipart/create.rs:411-419`). This matches what #1223 already documented
(`06-runtime-view.md:100`: "a PUT whose bucket was created again under it, as a new record,
answers `409 OperationAborted`").

**Why random, not a counter.** A store-wide counter would be strictly non-repeating, but the one
that exists (`meta:next_inode`) is reseeded at recovery from the records that carry inode ids,
and a bucket record is not one of them, so a reseed could hand out an id a live bucket already
holds. A per-name counter would need a key that outlives the bucket, which (A) forbids in
spirit ("the store holds neither the record nor any fence key"). 128 random bits is what the
fence token already relies on.

**Alternatives ruled out, with cost.**
- *Keep the record as is; record-reject the finding* on the argument that the stale commit
  linearizes after the re-create. Iteration 1's adversary made that argument; three reviewers
  and the C5 sign-off still asked for a fix, so I fixed it.
- *A separate incarnation key* `bucket-id:{name}` written by CreateBucket and pinned by every
  writer. It keeps ADR-0046 decision 2's wording ("name and creation time, nothing else")
  literally true, but costs a third precondition and a third read on every write path:
  `require_bucket` (+1 `require`), `BucketPin::read` (+1 `get`), multipart Create's `View::read`
  (+1 `get`, `create.rs:357-366`), Complete's validate and lost-flip re-read (+1 `get` each),
  CreateBucket (+1 `put`), DeleteBucket's removal (+1 `delete`), and a legacy path for buckets
  that have no such key. I estimate 80–120 production lines across core and server against the
  ~60 of the record field, for the same guarantee.
- *Make `created_millis` strictly increasing per name.* That needs history that outlives the
  bucket, and it turns a display field into a correctness value fed by the wall clock (ADR-0009).

**Departure for the human to judge.** ADR-0046 decision 2 says the record holds "bucket name
and creation time, nothing else". The incarnation is a third field. The record stays immutable
(the decision's stated reason for the wording), and the field strengthens the "exact marker
bytes" precondition decision 2 exists to keep sound. I read this as within the decision's intent
but not its letter, so a superseding or amending ADR is the human's call. ADR-0046 is not edited.

**Tests touched outside the new file because the record's shape changed.**
- `crates/server/tests/s3_bucket_create_head.rs:773-808` (#1221's test): `decode_record` now
  requires exactly `created_millis`, `incarnation` and `name`, and checks the incarnation's
  spelling. This is stricter, not weaker.
- `crates/core/tests/mutation_regressions.rs:665-673`: the struct literal gains
  `incarnation: None` (it builds the legacy shape on purpose; its doc says so).
- `crates/core/src/metadata/tests.rs:88-97` gains `incarnation: None` and a comment; new test
  `bucket_incarnation_round_trips_byte_identical_and_is_decoded_strictly` (`:117-166`):
  round-trip with an incarnation, two creations at one millisecond differ, and seven malformed
  spellings refused.

### 2. DeleteBucket checks its body before it removes anything

`crates/gateway-s3/src/dispatch.rs:197-200` now passes the SigV4 payload mode and the body to
`delete_bucket`, which reads it with the existing `read_intact_body` under a new cap
`MAX_DELETE_BUCKET_BODY_BYTES = 4096` (`crates/gateway-s3/src/bucket.rs:33-39`, `:500-507`)
after the query and name refusals and before the seam. Same helper and cap as CreateBucket and
the multipart session verbs, so the answers are theirs: `400 IncompleteBody`,
`400 XAmzContentSHA256Mismatch`, `400 InvalidRequest` / `403 SignatureDoesNotMatch` for bad
`aws-chunked`, `400 MaxMessageLengthExceeded`. The body read has no deadline, as CreateBucket's
has none; it carries the same `// deferred: #1191` marker (`bucket.rs:503`).

Out of scope, for the human: object DELETE (`DELETE /b/k`) still ignores its body
(`crates/gateway-s3/src/dispatch.rs:420-424` on base, `:429-433` patched), as iteration 1's adversary noted. That is pre-existing and outside
this slice; per the rubric it gets an issue, not an in-PR fix. I did not open one.

### 3. Docs

- `docs/design/architecture/06-runtime-view.md:100` — the record now "holding its name, its
  creation time and its incarnation …"; the DeleteBucket paragraph (`:104`) gains the body check,
  the dropped-request residue (see *Deferred findings*), and the re-created-bucket rule with the
  answers PUT and Create give.
- `docs/design/architecture/05-building-block-view.md:137` — the incarnation, and that the S3
  crate calls `delete_container` only after the body checks out.
- `docs/design/architecture/14-threat-model.md` — §14.1 metadata row names bucket records and
  fences; §14.5 new attack row (write stranded in a deleted bucket, or landing in one created
  again) with its mitigations; §14.7 new row mapping it to `s3_bucket_delete`, seeded DST
  deferred to #1226.
- `crates/server/src/container_delete.rs:59-66` — module doc: a bucket created again is a new
  bucket; the wire layer checks the body first.

## The test — `crates/server/tests/s3_bucket_delete.rs` (new, 25 tests)

Iteration 1's 19 tests are kept as they were, except (F)'s aborted-upload leg, which now stages
a part. Six tests are new. All are served in-process through `wyrd_server::cli::serve_s3` over a
real `Gateway` on in-memory redb. `Hooked` (the store wrapper) gained three abilities, all on the
base's public `MetadataStore` trait: fail a chosen commit with `CommitUnknownResult` before or
after it lands (`Fault`, `:159`, `fail` `:279`); fail the next scan under a prefix (`fail_scan`
`:287`); give every bucket record a commit puts a fixed `created_millis` (`fix_creation_time`
`:292`, `with_creation_time` `:251`). No symbol this patch adds is used, so RED is never a build
error.

New legs:
- **(B)** `b_a_bucket_holding_a_completing_upload_is_not_deleted` (`:1384`): Complete held just
  before its flip (session `Completing`), `DELETE /photos` → `409 BucketNotEmpty`, record
  unchanged, no fence; the Complete then publishes.
- **(B)** `b_a_bucket_is_judged_by_its_own_objects_and_uploads_alone` (`:1442`): buckets `photo`
  and `photos`; `photo` deletes `204` while `photos` holds an object, then an `Open` upload.
- **(C)** `c_a_delete_whose_body_is_not_whole_and_as_signed_removes_nothing` (`:1545`): seven
  bad framings, each with its exact status and S3 code, store unchanged, HEAD still `200`; then
  a correct `aws-chunked` body and a signed body of exactly the cap each `204`. The torn
  transports answered exactly and stably in every run (unlike CreateBucket's test, which allows
  "no 2xx" for them).
- **(E)** `e_a_delete_that_loses_to_a_finished_delete_is_no_such_bucket` (`:2211`): a delete held
  before its fence, and one held before its removal, each lose to a later delete that finishes:
  `404 NoSuchBucket`.
- **(E)** `e_a_delete_that_fails_part_way_leaves_no_fence` (`:2293`): objects-scan fault,
  sessions-scan fault, fence commit landed but answered unknown, removal not landed and answered
  unknown, and (with an object) release not landed and answered unknown: each `500 InternalError`,
  no fence, record unchanged, writes work again. A removal that landed but answered unknown:
  `500`, bucket gone.
- **(F)** `f_an_aborted_upload_outlives_its_bucket_and_the_reaper_ends_it` (`:2402`, changed):
  part 1 uploaded before the abort; after the abort and after the `204` the session still owes
  its `part:` record and its `retire:bytes:s:<id>:` obligation (`owed`, `:2383`); the reaper
  passes run until the session is gone, and then nothing is owed, the orphan ledger grew (the
  part's bytes were handed to GC), the admission count dropped by exactly one, and no bucket
  record exists. A committed part leaves no `sidx:` entry (those exist only while a part is in
  flight), so the test counts `sidx:` but does not require it.
- **(G)** `g_a_write_pinned_to_a_deleted_bucket_never_lands_in_the_bucket_created_again`
  (`:2573`): with every record's `created_millis` fixed to one value, a PUT and a multipart
  Create are each held before their commit across `DELETE` (`204`) and a re-create; the new
  record must differ from the old byte for byte; the PUT answers `409 OperationAborted` and
  publishes nothing, the Create `404 NoSuchBucket` and writes no session; a fresh write then
  lands. The fixed creation time stands in for "same millisecond or clock stepped back": the
  gateway reads the wall clock directly in `create_container` and has no clock seam to drive.

The (F) reaper still runs as `reconcile_step` with only its `ReaperContext` (the record-only
pass the operator one-shot runs), not leg L's fleet loop. The record-only pass retires a part by
its own placement and needs the fleet only for records it cannot trust
(`crates/custodian/src/retirement.rs:701-722`); the staged part here has a trusted placement, and
the test shows the pass drains it.

### RED → GREEN

- **GREEN** (patched tree): `cargo test -p wyrd-server --test s3_bucket_delete` — 25 passed,
  0 failed; repeated six more times, 25/25 each time.
- **RED** (base `ee3a011` with only the new test file; the 19 modified files reverted with
  `git checkout HEAD --`, the unreferenced `container_delete.rs` left in place; restored with
  `git apply` and checked by `sha256sum` of the full diff, identical before and after):
  **25 failed, 0 passed**, every one by assertion. The base answers every `DELETE /{bucket}`
  `400 InvalidRequest`: legs that hold a delete fail with "answered 400 before it reached its
  hold", the others on the status assertion, `e_concurrent_…` on "one racing delete removed
  photos", and the stale-fence leg on `PUT /photos/k under a stale fence` answering `200`.

### Mutations (each applied alone to the patched tree, the named test run, the file restored and
checked byte for byte; script kept in `$PDCA_SCRATCH/pdca-builder-1224-mut/mutate.py`)

| | Mutation | Test that went red |
|---|---|---|
| a | `release_after` skips its release (`container_delete.rs:203`) | `e_a_delete_that_fails_part_way_leaves_no_fence` |
| b | `lost()` answers `Superseded` when the record is gone (`container_delete.rs:151`) | `e_a_delete_that_loses_to_a_finished_delete_is_no_such_bucket` |
| c | dirent prefix without its `/` (`container_delete.rs:164`) | `b_a_bucket_is_judged_by_its_own_objects_and_uploads_alone` |
| d | session bucket prefix without its `/` (`multipart.rs:805`) | same |
| e | a `Completing` session does not keep the bucket (`multipart.rs:817`) | `b_a_bucket_holding_a_completing_upload_is_not_deleted` |
| f | CreateBucket writes no incarnation (`lib.rs:947`) | `g_a_write_pinned_…` |
| g | DeleteBucket skips its body check (`bucket.rs:505`) | `c_a_delete_whose_body_is_not_whole_and_as_signed_removes_nothing` |
| h | **the brief's required negation**: the object PUT's create batch (`metadata/ops.rs:62`) keeps the record `require` but drops the fence's `require_absent`; `BucketPin::read` still reads the fence | `d2_a_put_whose_commit_meets_the_fence_lands_nothing` **red**; `d1_a_put_into_a_bucket_being_deleted_commits_nothing` **green** |

So (D2) catches a fence that is only read, which (D1) cannot, as the brief asks. Mutations a–c
are the three the adversary found surviving in iteration 1; e is the `Completing` one.

## Refute-your-own-test (a)/(b)/(c)

- **(a) Genuine red?** Yes. With every production change reverted the file builds and all 25
  tests fail by assertion. Each of the eight targeted mutations turns its test red, including the
  brief's (D2)-only negation.
- **(b) Production path?** Yes. Requests go over TCP to `serve_s3` → the S3 router →
  `delete_bucket` → `Gateway::delete_container` → `container_delete::delete` on a real redb store;
  writers go through the real PUT, DeleteObject and multipart paths and core's Create and
  Complete; the reaper is the custodian's real `reconcile_step`. `Hooked` forwards every call; it
  only delays, fails, or (in (G) only) rewrites `created_millis` in a bucket record a commit puts.
  It never answers in the store's place except with an injected error.
- **(c) Fixture includes the fault?** Yes. The races run the delete and the writer concurrently
  on one store with the interleaving forced at real commits; the stale fence is real bytes at the
  real key; the store faults are injected on the delete's own reads and commits; the aborted
  upload holds a real staged part with its obligation; the re-create in (G) goes through the real
  CreateBucket with the creation time pinned to the colliding value.

## Deferred findings (held for the human by the driver, not build work)

1. **A dropped DELETE request leaves its fence.** Still true: the protocol runs on the request's
   own future. I now document it (`06-runtime-view.md:104`: the bucket answers reads and HeadBucket
   but takes no write until the next DELETE takes the fence over). A cheap in-tree fix exists:
   run `container_delete::delete` on a task of its own, as every commit-bearing multipart call
   does (`crates/server/src/multipart.rs:358-391`, `tokio::spawn(…)` then `joined(task.await)`),
   about ten lines in `Gateway::delete_container` (`lib.rs:964`). I did not ship it because the
   driver marked the finding as the human's call and the rubric's "spawned helper tasks are
   aborted on drop" reads against it, though the multipart verbs already make that trade.
2. **Take-over departs from ADR-0046 decision 5's sketch.** Decision 5 says an overlapping
   attempt's acquisition conflicts and only a crash-orphaned fence is taken over. Without a clock
   no attempt can tell a stopped delete from a slow one, and the brief's (E) requires a stopped
   delete's fence to be taken over, so every fence is taken over. Exclusivity still holds (token
   CAS on steps 3a and 3b, tested). A superseding ADR is the human's call.
3. **The incarnation departs from decision 2's wording** (section 1 above).

## Runner

`pdca.toml`'s runner is `./engine/xtask.sh ci` (`cargo xtask ci`, the full gate), which has no
per-test entry point. While developing I ran single test files with
`timeout <N> cargo test -p … --test …`, always bounded by `timeout` and the tool timeout, as
iteration 1 did. The final tree was run through `./engine/xtask.sh ci` with
`PDCA_WORKTREE` set (result below).

**Gate result.** `./engine/xtask.sh ci` on the patched tree (before one three-line doc-comment
reword in `bucket.rs`, below): exit 0, `xtask ci: all checks passed`. Every stage ran: `typos`,
docs lint and render, `gitlink-guard`, `unsafe-guard`, `blackbox-guard`, `cargo fmt --check`,
clippy (`--workspace --exclude wyrd-dst --all-targets`), build, `cargo test --workspace
--exclude wyrd-dst` (255 `test result: ok` lines, no `FAILED`), `cargo-machete`, `cargo deny`
(all three runs), conformance vectors, `xtask statics`, `deploy-guard`, and `wyrd-dst` clippy
and tests under `--cfg madsim`. After the gate I reworded one doc sentence in
`crates/gateway-s3/src/bucket.rs:461-463` (it said every committing verb checks its body; object
DELETE does not), keeping the line count; `cargo fmt --check`, `typos`, clippy on
`wyrd-gateway-s3` and the new test file (25/25) are clean on the final tree. I did not re-run the
whole gate for that comment; Check's gates re-run it.

## Commit-readiness

`patch.diff` is 21 files (3535 insertions, 229 deletions) and applies cleanly to `ee3a011`
(`git apply --cached --check` on a scratch index read from that commit).
The target's commit hook (`.pre-commit-config.yaml`) is a secret guard: no machine-local file is
in the diff, and `gitleaks stdin --redact --ignore-gitleaks-allow` (v8.30.1, the version the hook
pins) finds nothing in any of the 21 changed files (the test uses the AWS documentation example
keys the existing S3 tests use).

`cargo fmt --all -- --check` clean; `cargo clippy -p wyrd-core -p wyrd-gateway-core
-p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate --all-targets -- -D warnings` clean (one
`type_complexity` in the new test fixed by the `Failure` enum, `:2261`).

## Rubric self-review (AGENTS.md "Review rubric & protocol")

- **One clock per lifecycle:** no new clock read. The incarnation is drawn, never read from a
  clock, and owns no lifecycle; `created_millis` stays display data.
- **Narrow seams:** no new trait or method in this iteration; docs only on `ContainerGateway`.
- **Validation at decode:** the incarnation is validated at decode (exact width, lowercase hex,
  no `null`).
- **Serialization identity:** absent incarnation is omitted, never defaulted; round-trip tests
  for both shapes.
- **Protocol input:** DeleteBucket's body is now held to its `Content-Length`, `chunked`
  terminator, cap (counted on the wire, framing included) and signature before anything is
  removed.
- **Transactions:** the best-effort release before each error return is now exercised by a test
  for every error path.
- **Await discipline:** the body read has no deadline, `// deferred: #1191` as CreateBucket's.
- **No DST-reachable global state; `forbid(unsafe_code)`:** `random_u128` is two calls to the
  existing source; no new crate.
- **Test fidelity:** seeded Tier-0 DST still deferred to #1226 (markers at
  `crates/core/src/metadata.rs:217` and `crates/server/src/container_delete.rs:86`).
- **Docs currency:** persisted field (`incarnation`) and changed operation behaviour documented in
  05, 06 and 14.

## Scratch

Throwaway files are under `$PDCA_SCRATCH/pdca-builder-1224-mut/` (the mutation script, the
saved diffs, the gate log). I did not delete them, per the harness rule that cleanup is its job;
`pdca-builder-1224-ci` and `pdca-builder-1224-red` there are iteration 1's.

No external dependency was missing; no NEEDS-HUMAN external-dependency item.
