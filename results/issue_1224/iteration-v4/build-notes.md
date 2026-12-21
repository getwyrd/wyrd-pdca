# Build notes — #1224 DeleteBucket behind a deletion fence (plan round 2)

## Base, test, RED/GREEN

- **Base:** `ee3a0114b11cca13b36c9a99eff0b6b85645e466` (`pdca-integrate: issue_1223`, the stack
  base `pdca-integration/main-r3814915cfd73`; brief target getwyrd/wyrd @ main). Every `path:line`
  below is on the patched tree unless it says "base".
- **Test:** `crates/server/tests/s3_bucket_delete.rs` (new, 23 `#[tokio::test]`s), served in-process
  through `wyrd_server::cli::serve_s3` over a real `Gateway` on in-memory redb, as
  `s3_bucket_create_head.rs` is. It uses base symbols only: the keys `bucket:photos`,
  `bucket-creation:photos`, `bucket-deleting:photos` and the fence encoding
  `{"token":…,"taken_millis":…}` are spelled raw in the test (`s3_bucket_delete.rs`, constants
  `RECORD`/`CREATION`/`FENCE` and `fence_bytes`).
- **RED on the base** (fix reverted with `git apply -R` of everything but the test, test kept):
  **0 passed, 23 failed, all by assertion** (the binary built and ran all 23). 18 fail on the
  DELETE's answer (`left: (400, Some("InvalidRequest"))`, e.g. `right: (204, None)`); 6 fail at a
  held-commit wait whose message names the base's answer (`DELETE /photos: answered before its
  commit was held: Ok(400 … InvalidRequest …)`), and the hang-up leg at its fence wait
  (`the delete's fence landed within the deadline: Elapsed`). An earlier RED run had 1 test green
  on the base (`c_a_delete_with_another_query_key_is_not_delete_bucket`, which pins refusals the
  base already gives); I added a positive control to it (the same DELETE with no other key → `204`),
  so it now proves the refusals are the query key's, and it is red on the base too.
- **GREEN on the fix:** 23 passed, 0 failed (`cargo test -p wyrd-server --test s3_bucket_delete`,
  under `timeout`, about 0.2 s).
- **Whole-tree gate:** `./engine/xtask.sh ci` (→ `cargo xtask ci` in the worktree). First run:
  everything green except two nits in the new test (`typos` flagged the word "DELETEs"; clippy
  `type_complexity` on a tuple-array type), both fixed (`type Failing`). Final run on the final
  tree: typos, docs lint and render, the three guards, fmt, clippy, build, cargo-machete, cargo
  deny (both configs), statics, deploy-guard, DST clippy and the DST tests all **green**; `cargo
  test --workspace` was **interrupted by a pre-existing hang** (next bullet), so I ran every test
  binary it had not reached by hand: the 29 `wyrd-server` test binaries after the hung one, the
  `wyrd-server` doc tests, and `cargo test --workspace --exclude wyrd-dst --exclude wyrd-server
  --no-fail-fast` — **all green**. Together with the first run's full `cargo test` (green apart
  from the new test's lints, which do not affect other binaries), every test binary passed on this
  patch.
- **Pre-existing flake, not this patch:** `crates/server/tests/request_capacity_planes.rs` hung
  (5 of its 7 tests idle in futex waits for 40 minutes; I stopped the process). It drives mostly
  fake backends in its own binary, and its module doc notes a process-wide `tracing` init. Bounded
  re-runs (60 s each): **1 hang in 20 runs on this patch, 3 hangs in 60 runs on the base
  `ee3a011` with the fix reverted.** So it is on the base already. If Check's C4-ci goes red there,
  it is this flake; a follow-up issue for it may be worth filing.
- `patch.diff` (18 files) matches the worktree byte for byte and applies cleanly to a fresh index
  of `ee3a011` (`git apply --cached --check`).
- I did **not** run `engine/scripts/run-verify.sh` myself: it creates its own `../wyrd-verify`
  worktree, which is outside the roots I may write. The C4-verify gate runs it at Check. My
  red/green run above is the same contract by hand (fix reverted, test kept; then fix applied).

## Self-refutation (forced)

- **(a) Genuine red?** Yes. With the whole fix reverted the test is 23/23 red by assertion (above).
  Each of the four negations below also turns specific legs red with the rest of the fix in place.
- **(b) Production path?** Yes. Every S3 leg goes over the wire to `serve_s3` → the production
  router (`crates/gateway-s3/src/dispatch.rs:198`) → `delete_bucket`
  (`crates/gateway-s3/src/bucket.rs:433`) → `Gateway::delete_container`
  (`crates/server/src/lib.rs:998`) → `container_delete::delete`
  (`crates/server/src/container_delete.rs:82`). The direct writers call the production functions:
  `Gateway::put_object`, `wyrd_server::cli::cluster_store_put`, and `wyrd_core::write::write_new_object`
  with the composition `local_store_put` uses (`crates/server/src/cli/put_get.rs:107-120`:
  `alloc_inode`, the `(inode<<64)|seq` chunk-id minter, logical clock 0, lease TTL 60 000). The store
  wrapper `Gated` only forwards, holds or fails calls; it never answers in place of the store except
  for the injected faults (E). (F) runs the deployed custodian loop
  (`CustodianService::run_reconstruction_until`, as leg L of `multipart_reaper_tombstone.rs` does)
  over the gateway's own redb store. Two choices to know about: `cluster_store_put` is driven over
  an `FsChunkStore`, not the gRPC fan-out (it is generic over `C: PlacementChunkStore`; the pin is
  in the metadata path the chunk store does not touch), and the `wyrd put` legs use
  `EcScheme::None` and a 1 MiB chunk where the CLI passes its parsed `--durability` and
  `--chunk-size` (the pin does not read either).
- **(c) Fixture includes the fault?** Yes. The fence is really taken by the production delete and
  held in the store (D1, D2, E); the writers are held at their real publishing commits (D2, G);
  the re-created bucket is really deleted and created over S3, then its record overwritten with
  the deleted record's exact bytes (G); faults are injected into the real store calls the delete
  makes (E: a failing `dirent:` page, a failing `mpu:` scan, unknown commit outcomes applied and
  not applied). One gap, stated: in (D2) the Complete leg's single small part leaves
  `segments_written` at 0 when it is held (checked with a temporary print: `SEGMENTS_WRITTEN=0`),
  so the leg checks the cursor-0 release (`Open@2`) and the `retire:records:` branch ("when the
  Complete had written segments") is asserted only conditionally and is not reached by this
  fixture. Reaching it needs a chunk map too large for one value, which is far heavier than this
  file's other legs. That release path (`release_batch`,
  `crates/core/src/multipart/complete.rs`) is unchanged by this patch.

## The four negations (each applied alone to the fixed tree, then restored)

| # | What I changed | Result |
|---|---|---|
| 1 | Dropped `require_absent(bucket-deleting:…)` from the writers' commit, keeping every read of the fence (`crates/core/src/metadata.rs:175`: `require_creation(batch, pin)` only) | 22 pass, **1 fails: (D2)** `d2_a_writer_held_before_its_commit_publishes_nothing_once_the_fence_lands`, first on the PUT: `Put resumed under the fence: left (200, None) right (404, NoSuchBucket)`. **(D1) passes** (both D1 tests green). |
| 2 | Left the per-creation identity out of the writers' pin (`require_bucket` requires the record and no fence, not `bucket-creation:`) | 22 pass, **1 fails: (G)** `g_a_re_created_bucket_never_revives_an_old_writers_pin`: `Put, pinned to the deleted photos, resumed: left (200, None) right (409, OperationAborted)`. |
| 3 | Took over a fence younger than the window (`FENCE_TAKEOVER_MILLIS = 0`, `crates/server/src/container_delete.rs:79`) | 22 pass, **1 fails: (E) live-fence leg** `e_a_second_delete_finds_a_live_fence_busy`: `a second DELETE /photos under a live fence: left (204, None) right (409, OperationAborted)`. |
| 4 | Pinned `cluster_store_put` alone: `write_new_object` commits with no pin, and a pinned copy `write_new_object_pinned` is called only from `cluster_store_put` (`crates/server/src/cli/store.rs:397`) | 18 pass, **5 fail, every one on the `LocalPut` leg** (the `ClusterPut` leg before it passes in each): both (D2) tests (`LocalPut resumed under the fence: the write landed`; `LocalPut, read with no bucket, resumed under the fence: the write landed`), (G) (`LocalPut, pinned to the deleted photos, resumed: the write landed`), and also both (D1) tests (`LocalPut while a delete holds photos: the write landed`, since the unpinned path no longer reads the fence either). |

Negation 2 does not turn `g_a_delete_object_pinned_to_the_deleted_bucket_never_removes_from_the_new_one`
red: that leg is bound by the read after a lost commit (`crates/server/src/lib.rs:930`, the pin
compared whole, creation included), which negation 2 leaves in place. The commit-level creation
clause is defence in depth for DeleteObject: its held commit also requires the dirent and inode it
read, which a re-created bucket can only hold under a fresh inode id.

## What changed (path:line on the patched tree)

**Core, the one home of the bucket precondition** (`crates/core/src/metadata.rs`):
- `bucket_creation_key` `:99` → `bucket-creation:{name}`; `bucket_fence_key` `:108` →
  `bucket-deleting:{name}`. Neither shares `bucket:`; both added to
  `no_key_prefix_is_a_prefix_of_another` (`crates/core/tests/multipart_keys.rs:606-607`).
- `BucketFence { token, taken_millis }` `:122`, `deny_unknown_fields`.
- `require_bucket(batch, &BucketPin)` `:173` (signature was `(batch, bucket_key, marker)`): record
  as read, creation as read, fence absent; for a name with no bucket, record and creation absent.
  The `// deferred: #511` marker is gone; the existing `// deferred: #1226 — … bucket precondition`
  stays (`:174`).
- `BucketPin { name, marker: Option<Bytes>, creation: Option<Bytes> }` `:200` with `read` `:210`
  (None when no record or a fence stands), `read_name` `:220` (a "no bucket" pin for the buffered
  PUT and `wyrd put`; None when fenced), `read_held` `:236` (the delete's own read).
- `bucket_fence::{take, remove_bucket, release}` `:267-309`, each requiring the exact fence bytes
  (take: absent, or the exact stale bytes for a take-over). `// deferred: #1226 — seeded Tier-0 DST
  of the bucket deletion fence` at `take` `:276` (the fence's composition).
- `BucketDeleting` error `:313`; `BUCKET_ROOT` `:332`; `bucket_of` `:337`.

**Writers** (each pins in its own commit):
- Object PUT: unchanged call (`commit_written(key, &plan, Some(&bucket))`), the pin now carries
  creation and fence; the streaming PUT reads it with `container_pin` (`crates/server/src/lib.rs:595`).
  On a lost commit, `container_lost` (`:459`) answers `NoSuchContainer` when the bucket is gone or
  fenced, else `Conflict` (409 OperationAborted) — the re-created case (`:396`).
- DeleteObject: the pin is read once, before the retry loop (`crates/server/src/lib.rs:909`); after
  a lost commit the bucket is read again and compared whole (`:930`) → `NoSuchContainer` if gone,
  fenced or another creation. The post-loop record read is removed: every loss is classified by the
  check after it, the last included.
- Buffered PUT: `name_pin` (`crates/server/src/lib.rs:297`, `:444`), passed to `commit_written`.
- `wyrd put`, both compositions: `write::write_new_object` (`crates/core/src/write.rs:398`, `:404`)
  and `write_new_object_placed` (`:466`, `:473`) read `pin_name` (`:422`) and commit under it;
  `BucketDeleting` up front when fenced.
- Multipart Create admission: `crates/core/src/multipart/create.rs:356`, `:410`, `:671`, `:689`.
- Multipart Complete: validation reads `BucketPin::read` (`complete.rs:1155`), the fence holds the
  pin (`:438`), the flip requires it (`:1931`), the lost-flip re-read compares it whole
  (`:1756-1763`). `HeldFence::bucket_marker()` now returns `Option<&Bytes>` (`:486`); one assertion
  in `crates/core/tests/multipart_complete.rs:1390` follows that type.
- CreateBucket writes the creation identity in its own commit
  (`crates/server/src/lib.rs:987`, a `random_token()`, `:533`, moved from `multipart.rs`).

**The delete:**
- Seam: `ContainerDeleteAnswer` (`crates/gateway-core/src/lib.rs:494`) and
  `ContainerGateway::delete_container` (`:574`, default `Unsupported`), whose doc states the
  expiring-ownership answer (a live delete that crosses the window answers `Busy`, never `Deleted`).
- Composition root: `crates/server/src/container_delete.rs` (new). Window `FENCE_TAKEOVER_MILLIS`
  `:79` (5 min). Detached task `:82-93`. Protocol `delete_held` `:96` (`// deferred: #1226 …
  deletion fence` `:97`). The one-clock comment and `// deferred: #1235 …` at the take-over read
  `:101-111`. `expired` `:159` (a stamp ahead of the clock is never expired). `is_empty` `:168`
  (one-entry page of `dirent:0/{name}/`, then every `mpu:` session; undecodable → error).
  `release_then` `:204`. A unit test of `expired` `:228`.
- `Gateway::delete_container` `crates/server/src/lib.rs:998` (`// deferred: #1226` `:999`).
- S3: `delete_bucket` `crates/gateway-s3/src/bucket.rs:433` (body via `read_intact_body`, cap
  `MAX_DELETE_BUCKET_BODY_BYTES` `:45` = CreateBucket's 4096; `#513` and `#1191` deferrals `:445-447`);
  route `crates/gateway-s3/src/dispatch.rs:198` (`DELETE_BUCKET_QUERY_KEYS` = `["x-id"]`,
  `bucket.rs:52`).

**Multipart replays:** Abort and Complete answer `NoSuchBucket` when the bucket has no record
(`crates/server/src/multipart.rs:420-421`, `:477-478`, each with `// deferred: #1234 — an upload
replayed into a re-created bucket`), via `bucket_exists` `:816`, which `list_uploads` now shares
(`:753`). The check sits after the upload-id parse, so a malformed id still answers `NoSuchUpload`
(the existing `multipart_gateway_seam.rs` expectations).

**Validator:** `crates/validate/src/matrix.rs:327-331` → `Row::not_checked(Op::DeleteBucket, 735, …)`;
the `invalid` helper (base `:268-277`) is removed (nothing else used it).
`crates/validate/tests/capability_matrix.rs`: the exact-row list and the refusal list updated, and
the four tests that used `DeleteBucket` as their unsupported example now use `CopyObject`.
`crates/validate/tests/s3_client_smoke_verbs.rs`: the DeleteBucket probe expects `404 NoSuchBucket`
(`:1215`), the bucket-probes comment and expectations updated (`:1433`).

**Retired tests** (`crates/validate/tests/smoke_loopback.rs`, base lines):
- `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (base `:3776-3778`);
- its helper `bucket_probe_answered_2xx` (base `:3734`), which nothing else used; and the module
  doc's clause naming them (base `:83-85`). Smoke sends that probe only for an `Unsupported` row
  (`crates/validate/src/smoke.rs:974`), and DeleteBucket no longer is one. Retired, not weakened.

**Docs:** `docs/design/architecture/06-runtime-view.md`: a DeleteBucket paragraph after the
CreateBucket/HeadBucket one (names ADR-0046 decisions 2, 4 and 5, #1224, #1226, #1234, #1235, the
fence, the creation key, the window and every answer); the CreateBucket sentence now says its
commit writes the creation identity and the record stays "name and creation time"; the object
verbs' precondition sentence; and Abort's and Complete's `NoSuchBucket`. ADR-0046 untouched.

## Design choices, and what I ruled out

- **"Orphaned" read as "expired" (expiring ownership).** As the brief directs: a fence older than
  5 minutes on the clock that stamped it is taken over by a CAS on its exact bytes; younger, or
  stamped ahead of the clock, → `409 OperationAborted`. **A holder that outlives the window gets
  `409 OperationAborted`** and removes or releases nothing (test
  `e_a_live_delete_that_crosses_the_window_loses_its_fence`, which also re-creates `photos` before
  resuming the first delete, so "removes nothing" is observable). The store cannot tell a crashed
  holder from a stalled one; safety rests only on the exact-bytes preconditions.
- **Window = 5 minutes.** A live delete is ~4 store calls (each bounded by the store's 5 s
  transaction envelope) plus one `mpu:` scan bounded by the admission cap; 5 minutes is many times
  that, and short enough that a bucket a crashed delete left fenced takes writes again within
  minutes of its next DELETE.
- **Creation identity = 128-bit random token** (`random_token`, two OS-entropy `u64`s), opaque,
  never decoded, compared byte for byte. A clock-derived value was ruled out: the defect is
  precisely a creation in the same millisecond or across a backward clock step.
- **CreateBucket puts the creation key unconditionally** (no `require_absent` on it). The key can
  only exist with the record (removed in the same commit as the record), and the create already
  requires the record absent; a `require_absent` would only wedge CreateBucket on a hand-edited
  store.
- **Reads ignore the fence.** GET, ranged GET and HEAD use a plain record read
  (`container_exists`, `crates/server/src/lib.rs:430`, used at `:646`, `:742`, `:854`): a delete may
  find the bucket not empty and release, and hiding its objects with `NoSuchBucket` for that window
  would be a false answer. ADR-0046 decision 4 asks GET/HEAD for a plain read.
- **The delete lives in the server crate**, not core: it reads `now_millis` and spawns a task, and
  core is runtime-free (ADR-0009).
- **A body on DeleteBucket** is read whole, bounded and signature-checked, then ignored (S3's
  DeleteBucket has no body). I did not refuse a non-empty body; flag it if you want it refused.
- **Cost of two extra preconditions per pinned batch.** Unlinks and Complete flips carry two more
  preconditions than before (creation and fence). Every existing batch-budget test passed; noted
  in case a budget near the edge moves later.
- **Known edge, not reachable without a hand edit or restore:** a fence standing with no record
  answers DELETE `404` and is left; CreateBucket would then create a bucket every write refuses
  until a DELETE takes the old fence over. The protocol never produces that state (the fence is
  taken only under the record, and removed with it).

## Departures from ADR-0046 decision 5 (for the human)

None that change its write-fence interaction; these fill in its sketch:
1. "A fence orphaned by a crash is taken over" is implemented as **expiring ownership** (above).
   That is a reading: a live delete past the window loses its answer (`409`), never the bucket's
   contents. Real orphan detection would need a new ADR.
2. The fence value is `{token, taken_millis}`, not a bare token: the stamp is what lets a later
   delete judge expiry. The token keeps two attempts' bytes distinct, as the ADR asks.
3. The fence's acquisition also requires the **per-creation identity** as read, and so does every
   later step and every writer. Decision 2 asks for per-bucket state under separate keys; the
   creation key is one, added because a deletable bucket's record bytes can repeat.
4. Terminal uploads (`Aborting`, `Completed`) do not block the delete and outlive the record; their
   Abort/Complete replays answer `404 NoSuchBucket` (#1234 covers a replay into a re-created
   bucket).

## Self-review against the repo's review rubric

- **One clock per lifecycle:** the fence is stamped and its age judged on `now_millis` only
  (`crates/server/src/container_delete.rs:109`, `:115`), said at the read (`:106-107`). The test's
  wall-clock reads are test-crate exempt, each with its reason.
- **Narrow seams:** one new seam method, `ContainerGateway::delete_container`, in container
  vocabulary, with a default (`Unsupported` → `501`) so other implementors are untouched.
- **Metadata validation boundaries / ADR-0045:** the fence decodes with `deny_unknown_fields`; an
  undecodable fence is `500` and kept; an undecodable session key or record fails the delete
  (never skipped) and releases the fence. Tested in (E).
- **Serialization identity:** every precondition names bytes as read (record, creation, a stale
  fence) or as written (the holder's fence), never a re-encode.
- **Transactions / probes:** the emptiness read happens only after the fence lands, and every
  writer requires the fence absent in its own commit, so no write can land between the read and
  the removal; (D2) and negation 1 prove the read alone is not enough.
- **Await discipline:** the delete runs on a spawned task the request only awaits
  (`container_delete.rs:82-93`); a hang-up does not cancel it (E).
- **Absent entries:** no record → `404`; a record with no creation key (legacy or bare) keeps
  working, its writers requiring the key absent; terminal sessions outlive the record (F).
- **No DST-reachable globals / unsafe:** no new statics in production code (`xtask statics`
  green); no new crate root.
- **Docs currency:** `06-runtime-view.md` updated (above); ADR-0046 untouched. The validator's
  probe description in `05-building-block-view.md:307` still reads true (it lists operations the
  matrix *may* declare unsupported), and the draft proposal 0017's table is a design record I left
  as it is, as #1221 and #1222 did.
- **Size:** the patch is 18 files; the new test file is about 2,500 lines after `cargo fmt`
  (23 tests over legs A–G).

No NEEDS-HUMAN external dependency: nothing outside the brief's (empty) list was needed.
