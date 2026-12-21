# Build notes — #670 CompleteMultipartUpload (iteration 2)

Rationale for the human at sign-off. Withheld from the reviewer.

This iteration keeps iteration 1's design and production code, with one production change (the
`aws-chunked` Complete body is handed to the decoder in bounded pieces) and the test and doc
fixes the Check findings asked for. Iteration 1's rejected thing was not an approach; it was
five test gaps, one cost defect and one stale doc sentence. Each is addressed below, and each
test fix is shown to catch a mutant that the old test let through or could only catch by luck.

## Base and prerequisites

- **Base:** `531046abbfa8a0428d51146eb5d6e96c842a99f0` ("pdca-integrate: issue_1194"), the tip of
  `pdca-integration/main-rc66e359f574e` (the bundle's `stack-base` / `stack-base-tip`). The
  worktree's HEAD is that commit, and `patch.diff` is `git diff 531046a` over it (20 files).
- **Prerequisites on it:** #1194 (`531046a`), #1193 (`f7a42d4`), #1192 (`c7c8d50`), #668
  (`f3bca21`), #1030 (`b74afe3`) and #1027 (`49463ec`), #1007–#1011 (`c9e236e`, `5a28b33`,
  `6eaf793`, `0de399f`, `c27cdb0`), #1013 (`6181de4`), #1085 (merge `20d7937`, PR #1179), #1084
  (merge `49651fa`, PR #1104), #810 (`b9e423d`), and the retirement drain this patch reuses
  (PRs #1066 and #1073). #1083 does not appear by number in the base's history; everything this
  patch calls from that area (`visit`, `retire_session_range`, `checked_page`, `ByChunk::none`)
  exists on the base and compiles.
- **Why C4 diff coverage said "does not apply on origin/main":** this is a stacked bundle. The
  patch applies to the stack base above (checked: `git apply --check` on `531046a`, and the
  project runner applied it there), not to `main`, which lacks #1192–#1194. The gate is
  advisory; it needs the stack folded (or the prerequisites merged) before it can measure.

## Iteration 1's findings, and what this iteration did about each

1. **(D) The retirement oracle could pass without marking the unnamed part** (T4 batch review,
   three passes; C5; code and security reviews). The test now reads part 2's chunk list from its
   `part:` record after each upload (`crates/server/tests/s3_multipart_complete.rs:2048`,
   `:2050`, helper `Watched::part_chunks` `:473`), checks the fixture (one chunk, then two), and
   after the drain asserts the `orphan:` key of **every** fragment of the replaced object, of
   part 2 as first uploaded, and of part 2 as last uploaded (`:2129-2141`), by the existing
   `positions` helper. The count check `marks.len() > wanted.len()` is gone. The check that no
   published fragment is marked stays.
2. **(H2) A negative assertion that could never fail, and checks run before the task ended**
   (adversary). `ready` (`:2454`) now stages 5 MiB + 5 MiB + 1,000 B = 161 chunks and asserts
   that is over `MAX_MAP_CHUNKS` (158) (`:2462`), so a publication of it writes `seg:` records.
   (H1), which publishes that same shape, now asserts `seg:` records exist after its
   publication (`:2539`), so the fixture provably writes them. (H2) then waits for the adapter's
   error log naming the upload (`:2595`), which the detached task emits as its last act
   (`crates/server/src/multipart.rs:1038`), and asserts it carries `may_still_commit = false`
   (`:2603`, core's in-doubt answer about the released fence, not the stopped arm) before the
   negative checks run.
3. **The restore gate's fail-closed arm had no test** (adversary; security review). Leg (F)
   (`:2283`) now runs six cases: unfinished (503), generation 0 and non-JSON bytes (each checked
   to fail `decode_fence_generation` before planting), a read of `mpufence` that fails
   (`Watched::fail_reads_of`, `:361`, `:487`), complete, and absent. Each unreadable case must
   answer all six verbs `500 InternalError` after one read of `mpufence` and nothing else, leave
   both sessions' bytes as they were, publish nothing, and leave object PUT/GET/DELETE serving.
   The part in (F) is now 1,000 bytes (the Complete names one part, so no minimum applies), to
   keep six cases fast.
4. **`unrecorded_etag` had no test** (adversary). New leg
   `an_etag_no_part_can_carry_is_answered_by_state_then_order` (`:1971`): on an `Open` upload a
   staged part's ETag in uppercase → `400 InvalidPart`, and out of order → `400
   InvalidPartOrder`; on a `Completing` upload an MD5-shaped ETag → `409 OperationAborted`; on a
   `Completed` upload → `404 NoSuchUpload`. Each through `refused_without_an_inode` (`:1930`):
   no commit putting `meta:next_inode`, the counter's bytes unchanged, the session's bytes
   unchanged, nothing published. The check is on the inode commit, not "no commit at all", so the
   detached drain of the `Completed` case's own publication cannot make it flaky.
5. **Stale doc sentence** (adversary; rubric docs-currency).
   `docs/design/architecture/05-building-block-view.md:256` no longer says "No gateway reads it
   yet"; it says the S3 front door reads `mpufence` before every multipart verb, the two answers,
   and why the deployment order is still the guarantee.
6. **Quadratic copying in the `aws-chunked` Complete decode** (code review). See *The decode
   change* below.
7. **Threat model** (security review, a plain bullet, not a routed finding). Added the
   restored-image risk to `docs/design/architecture/14-threat-model.md` §14.5 (`:118`), its test
   to §14.7 (`:157`), and the residual (the deployment order is the operator's) to §14.8
   (`:172`). Eight lines; it is in `docs/design/architecture/`, not the excluded `adr/` or
   `specs/`.
8. **T4 Contribution (NEEDS-HUMAN, not build work):** the reviewer could not confirm #508's
   v2/v7 dispositions from path searches, and #625's tracker is open although reaper code is on
   the base. Nothing in the patch can settle either. The brief's sign-off obligation stands: not
   ready and not merged before #625 and #633 have merged (`0016:234-268`).
9. **Deferred for the human (in `deferred-findings.json`), not addressed here:** the T5
   compatibility choices; the `409` → `500` for a `Completing` upload stamped under another
   clock (the part-size pre-check's `list_parts` fails before Complete's state answer); and the
   three plan-level points about the minimum-size rule and #1193. These are rule choices, not
   implementation defects.

### The decode change

`crates/gateway-s3/src/multipart_complete.rs:214` now feeds `streaming::decode` from `pieces`
(`:257`): the buffered body as zero-copy `Bytes` slices of at most `DECODE_PIECE_BYTES` (1,024,
`:136`). Previously the whole body was one item. The decoder copies an item into its parse buffer
up to `MAX_BUF_SIZE` (16 MiB + 8 KiB, `crates/gateway-s3/src/streaming.rs:101`), so the whole
8 MiB body sat in the buffer, and every chunk's two `Vec::drain` calls
(`streaming.rs:390`, `:442`) shifted the rest of it.

Cost, worked out for the worst legal body (8 MiB, smallest signed chunks, about 87 bytes framed
each, so about 96,000 chunks):

- **One item:** each drain shifts on average half the body: 96,000 × 2 × 4 MiB ≈ 800 GB of
  memmove per request. A client could hold a core for minutes with one request under the cap.
- **1 KiB pieces:** each drain shifts at most what is left of one piece: about 12 chunks per
  piece, 24 drains × ~512 B, over 8,192 pieces ≈ 100 MB, around 10 ms. Per chunk that is less
  than the HMAC work of verifying its signature, so verification dominates again.
- 4 KiB pieces would be ≈ 385 MB; 64 KiB ≈ 3.6 GB. The cost grows with the piece size, so the
  piece is small. The price of small pieces is more `fill` calls (8,192 for 8 MiB), each a
  `stream.next()` on an in-memory iterator, and a large chunk is assembled by appending pieces,
  which stays linear.

No behaviour changes: piece edges are transport-frame edges, which the decoder already treats as
arbitrary. The cap is still enforced on the wire bytes before decoding (`read_capped`, `:234`).
Two unit tests: `a_buffered_body_is_handed_on_in_bounded_pieces` (`:496`: every piece non-empty
and at most 1 KiB, together the body, nothing for an empty body) and
`a_signed_chunked_body_decodes_across_its_pieces` (`:515`: a 5 KiB body in 700-byte signed
chunks, so chunks straddle piece edges, decodes through `signed_body` to the signed bytes).

**Not changed, on purpose:** the base's `intact_body` (`crates/gateway-s3/src/multipart.rs:563`,
#668's) uses the same one-item pattern, but its cap is 4,096 bytes (`:37`), where the cost is
negligible. Out of scope.

## Mutants run this iteration (each applied, run, then restored from a pristine copy)

| Mutant (production, temporary) | New test | Old (iteration 1) test |
|---|---|---|
| Custodian `visit` keeps only the first mark of each `retire:bytes:s:` step (`crates/custodian/src/retirement.rs`, before `let (deleted, marked)`) | **red**: "a fragment of part 2 as first uploaded is orphan-marked" | **green** (1 passed): the count check let it through |
| Core takes its in-doubt fence as owned (`crates/core/src/multipart/complete.rs`, the `found == placed.bytes` branch → `break (opened, placed)`; the #1010 G5 bug) | **red**: no in-doubt log within the 30 s deadline (the Complete published instead) | red this run, at the `Completing@1` check, but only because that check lost the race with the publication; nothing waited for the task |
| `unfinished_restore` reads an undecodable record as absent | **red**: "CreateMultipartUpload with generation 0" answered `200` | (no such case) |
| `unfinished_restore` reads a failed read as absent | **red**: "CreateMultipartUpload with a failing read" answered `200` | (no such case) |
| `unrecorded_etag` ignores the session's state | **red** (status mismatch) | (no such leg) |
| The rejected design: a placeholder digest handed to core | **red**: right status, but "no inode id is minted" fails (the trace shows the `meta:next_inode` commit) | (no such leg) |
| `pieces` yields the whole body as one item | **red**: `a_buffered_body_is_handed_on_in_bounded_pieces` | (no such test) |

After the last mutant, `git diff` was searched for every mutant's text (none found), and
`git status` shows no file under `crates/core`.

Iteration 1's mutants (M1–M7: no `EntityTooSmall`, no signed-digest check, no drain, Complete
aborted on drop, a restore gate that never refuses, in-doubt and stopped answered `409`) were not
re-run; the code they mutate is unchanged, and the legs that caught them are unchanged except
where described above, each change only adding assertions.

## Verification

- **Project runner, red→green, on the final `patch.diff`:**
  `PDCA_BUNDLE=…/issue_670 WYRD_VERIFY_BASE=531046a… engine/scripts/run-verify.sh` →
  `run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red).` GREEN: 16
  passed. RED (production reverted, test kept): 0 passed, 16 failed, all by assertion (13 at
  `Reply::expect` seeing `501 NotImplemented` or (F)'s `200`, 2 (H1/H2) at `drop_while_fenced`
  seeing the seam answer with no fence held, 1 ((A)) at the SDK seeing `501`). The file uses only
  API the base has.
- **Unit tests:** `cargo test -p wyrd-gateway-s3 --lib multipart_complete` → 6 passed.
- **Project gate:** see *Project gate* at the end.

### Refute-your-own-test answers

- **(a) Genuine red? Yes.** The project's runner reverted every production change and kept the
  test: 16 of 16 red by assertion. The seven mutants above show the new assertions each bind a
  specific behaviour, two of them (the retirement marks, the dropped-fence ownership) where the
  old test did not or did only by timing.
- **(b) Production path? Yes.** Every wire leg goes through `wyrd_server::cli::serve_s3` over a
  real `Gateway` on redb in memory and an `FsChunkStore`: the real router, SigV4 verifier,
  `aws-chunked` decoder, the composition root, core's `complete_upload` and the custodian's
  `drain_publication`. H1/H2 call the real adapter (`MultipartGateway::complete_multipart_upload`).
  The store wrapper `Watched` forwards every call to the real redb store; it only logs, holds one
  chosen commit, doubts commits, or (new) fails reads of one key. The new unit tests call the
  production `pieces` and `signed_body`.
- **(c) Fixture includes the fault? Yes.** (H2) holds the real fence commit and drops the caller,
  and its upload now has the shape (161 chunks) that would write the `seg:` records the leg
  asserts are absent, shown by (H1) writing them. (F)'s unreadable cases plant bytes checked to
  fail the production decoder, and its failed read is a real `Err` from the store the gateway
  reads. The ETag leg plants a real `Completing` session and a real `Completed` tombstone. (D)'s
  unnamed part is replaced for real, and both versions' chunks are read from the store.

**One deviation in a fixture, unchanged from iteration 1:** the over-the-wire doubt leg doubts
every commit except one that only advances `meta:next_inode` (`Watched::doubt_every_commit`).
Complete mints the inode before core's first commit; doubting it would answer `500` from the
allocator and never reach core's fence. The leg asserts a commit putting `mpu:<id>` happened.

### (G) and the environment variable

Every gateway start goes through `serve()`, which holds one file-local `tokio::sync::Mutex`
across `set_var`/`remove_var` and until the started `serve_s3` has answered a request. Lock, not a
second binary.

## What changed overall, and where (patched tree)

**Composition root (`crates/server`)**

- `src/lib.rs:928` — the Complete stub (base `crates/server/src/lib.rs:913-925`) now calls
  `multipart::complete`; `Gateway::unfinished_restore` for the restore gate.
- `src/multipart.rs:434` `complete`: part-number range, upload id, target
  (`session_on_target`), ETag spelling, then core's Complete on a task of its own
  (`tokio::spawn` + `joined`). Inside it the inode mint (`:484`, `crate::cli::alloc_inode`), the
  fence stamp from the wall clock, `complete_upload(…, now_millis)`.
- `src/multipart.rs:523` `unrecorded_etag`; `:554` `unfinished_restore` (one `get` of
  `mpufence`, strict decode; a failed read or torn record is an error, so the gate fails closed);
  `:1010` `complete_outcome` (`Published` starts the drain; `InDoubt` and `Stopped` logged with
  `upload_id` and answered `500`); `:1072` `drain_after`.
- `src/cli/s3_role.rs:409` `StoreRestoreGate`, installed at `:481`.

**Custodian:** `crates/custodian/src/retirement.rs:779` `drain_publication` (the upload's two
`retire:` session ranges plus the superseded generation's row, at most 16 steps, no fleet), with
`// deferred: #660` at `:776`.

**S3 front door (`crates/gateway-s3`)**

- `src/lib.rs:165` port `MultipartRestoreGate`, `:300` `with_multipart_restore_gate`. No change to
  `MultipartGateway` or `MultipartRefusal`.
- `src/multipart.rs:307` the restore gate right after #668's reaper gate (all six verbs), `:319`
  dispatch to `complete_response`, `:594` `restore_unfinished`.
- `src/multipart_complete.rs` (new): `:154` `complete_response`; `:197` `signed_body` (exhaustive
  match on the payload mode); `:234` `read_capped` (8 MiB, `// deferred: #1191`); `:257`
  `pieces`; `:283`/`:301` the grammar; `:356` `short_part` (`EntityTooSmall`); `:409`
  `complete_result`.
- `src/bulk_delete.rs`: `malformed_xml` and `char_data` made `pub(crate)`.

**Docs:** `06-runtime-view.md` §6.5 (deployment order, why the gate cannot replace it) and §6.7
(Complete, the minimum-part-size rule and its accepted race gap); `05-building-block-view.md`
(seam serves all six, the port, the gate point, the `mpufence` paragraph at `:256`);
`14-threat-model.md` (above); `m4-first-deployment-blueprint.md` (the `wyrd s3` comment).

## Migrated assertions (each suite passes; unchanged from iteration 1)

- `crates/server/tests/s3_multipart_routing.rs`: Complete row `501` → `503 ServiceUnavailable`
  naming `CompleteMultipartUpload`; leg renamed `…_answer_503_naming_the_operation`.
- `crates/server/tests/multipart_gateway_seam.rs`: leg 1's Complete of `u` →
  `Refused(NoSuchUpload)`; `every_multipart_form_answers_503_without_entering_the_seam`, both
  counters `0`.
- `crates/gateway-s3/src/tests/routing.rs`: Complete row → `503`; "a `501` names its selector"
  moved to `PUT /b/k?tagging`.
- `crates/validate/tests/s3_client_smoke_verbs.rs`: the Complete probe → `503`.
- `crates/validate/src/matrix.rs` and `crates/validate/tests/capability_matrix.rs`: the Complete
  row moved as #668 moved its rows; exact-row assertion updated.
- Not in the brief, caused by the matrix move: `crates/validate/tests/smoke_loopback.rs`'s
  `named >= 6` floor is now derived from the profile.

## Payload modes on Complete (measured in iteration 1)

- **aws-sdk-s3 1.161.0:** signed payload digest, no `content-encoding`, no trailer.
- **aws-cli 2.31.35** (`aws s3 cp` of 17 MiB, default settings, plain HTTP, `--debug`): signed
  payload digest. This is not the deferred acceptance; it only answers which mode the CLI sends.
- Over **HTTPS** not measured. By botocore's rule an HTTPS request skips payload signing only
  when a checksum header is present; the CLI's Complete carries none. If the sign-off stack is
  HTTPS and Complete arrives `UNSIGNED-PAYLOAD`, C2 refuses it `400 InvalidRequest`: raise it
  then, do not widen C2.

No mode the CLI or SDK sends on Complete is one C2 refuses, so no §6 item is raised for this.

## Rejected alternatives, with their cost

- **Restore gate as a `MultipartGateway` method or a new `MultipartRefusal` arm:** ruled out by
  the brief. Chosen: a port owned by the S3 crate (25 lines, mostly doc) and a 22-line adapter.
- **A placeholder digest for an ETag that is not hex** (instead of `unrecorded_etag`, 25 lines):
  every such request would spend an inode id and its allocator commit, plus core's reads, to be
  refused anyway. This iteration's mutant shows exactly that: same status, one
  `meta:next_inode` commit.
- **Minting the inode only when the key is free:** needs a core API change, which the brief
  forbids.
- **Foreign clock answered `503`:** the brief says a stopped Complete is `500`; also the
  part-size pre-check already fails `500` on such a session for lists of two or more parts.
- **Bigger decode pieces (e.g. 64 KiB, the SDK's chunk size):** ≈ 3.6 GB of memmove for the worst
  8 MiB body, against ≈ 100 MB at 1 KiB (arithmetic above).
- **A `Bytes`-aware decoder (index into the buffer instead of draining it):** removes the
  shifting entirely, but rewrites the shared decoder the streaming PUT and UploadPart use
  (`streaming.rs:300-460`, about 160 lines) for a cost the 1 KiB feed already brings under the
  signature work. Not worth the risk to the hot path in this slice.

## Things the reviewer or the human should know

- **Core doc lines left stale, on purpose** (the brief forbids core changes):
  `crates/core/src/multipart/complete.rs:314`, `:869` and `crates/core/src/multipart.rs:127`
  still say production does not call Complete yet. A one-line follow-up.
- **Conditional-write headers** (`If-None-Match`, `If-Match`) are not evaluated on Complete, as
  on PutObject today. Noted in the runtime view.
- **The drain task is detached, not aborted with the request:** post-commit cleanup, bounded (≤16
  steps), every step conditioned on its obligation's bytes.
- **The Complete task has no timeout**, as the brief requires.
- **Test size:** 103 KB (the brief's budget is "about 70–90 KB"; iteration 1 was 93.8 KB). The
  increase is the four legs and checks the Check findings asked for. Nothing was cut to make
  room.

## Sign-off items (from the brief)

1. **C2 is stricter than AWS S3:** real S3 accepts `UNSIGNED-PAYLOAD` and
   `STREAMING-UNSIGNED-PAYLOAD-TRAILER` on Complete; this gateway refuses both `400
   InvalidRequest`. Neither the SDK nor the CLI sends them on Complete over HTTP.
2. **0016's table vs `EntityTooSmall`:** a list matching the frozen part set of a `Completing`
   upload, with a short non-final part, answers `400 EntityTooSmall` before the state's `409`.
3. **Accepted `EntityTooSmall` race gap**, documented in `06-runtime-view.md` §6.7; no leg
   asserts it.
4. **Not ready, not merged** before #625 and #633 have merged (`0016:234-268`); the PR carries
   `Fixes #670`.

## External dependencies

- `aws cli (S3 gateway round-trip)`: aws-cli 2.31.35 is installed here (the brief names 2.36.1
  for sign-off); not run this iteration.
- `typos`: 1.48.0, clean on every touched file.
- `docs-renderer`: `lint_docs.py` OK; the render check runs in the gate.

NEEDS-HUMAN external dependency: aws cli (S3 gateway round-trip) — the brief's DEFERRED headline acceptance, `aws s3 cp <8+ GB file> s3://b/k` (auto-multipart, default settings) round-tripping `sha256`-identical against a deploy stack on this host with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, needs a running gateway, real disk and the named confirmer (Eduard Ralph at sign-off; aws-cli 2.36.1). It is not reachable from `cargo xtask ci` and was not faked with a smaller object; record the command and the `sha256` comparison in the sign-off notes.

The doctor row for it already exists (`aws cli (S3 gateway round-trip)`), so no new
`[[doctor.checks]]` row is proposed. The driver's check of that row ("`aws --version` exited
0") shows the tool is installed; what is missing is the deploy stack and the human run, not the
binary.

## Scratch

Under `$PDCA_SCRATCH`: `pdca-builder-670-v2-mutants/` (pristine copies used to restore after
each mutant, and the iteration 1 and 2 test files), `pdca-builder-670-v2-verify.log`,
`pdca-builder-670-v2-verify-final.log`, `pdca-builder-670-v2-ci.log`,
`pdca-builder-670-v2-docs-build/`. Left for the harness to reclaim.

## Project gate

`PDCA_WORKTREE=/home/eddie/wyrd/wyrd.pdca-wt engine/xtask.sh ci` (the project's `cargo xtask
ci`: typos, docs lint and render, repo guards, fmt, clippy, build, workspace tests, machete,
deny, statics, deploy guard, and the madsim DST tier) → **`xtask ci: all checks passed`**, exit
0 (log: `$PDCA_SCRATCH/pdca-builder-670-v2-ci.log`).

Three late edits landed after the gate's early steps had run, and were checked directly:

- two doc sentences (`05-building-block-view.md:256` and `06-runtime-view.md:69` now say a
  record the gate cannot *read* also answers `500`), made while the gate was at its build step,
  after its docs steps;
- two comment-only edits after the gate finished: the module doc of
  `crates/server/src/multipart.rs` (*The restore gate*: "cannot be read or does not decode"), and
  the doc of `DECODE_PIECE_BYTES`.

For that delta: `cargo fmt --all -- --check` (clean), `cargo clippy -p wyrd-server -p
wyrd-gateway-s3 --all-targets -- -D warnings` (clean), `typos` on every touched file (clean),
`lint_docs.py` (OK), `render_site.py --check` (100 pages, link audit OK), `git diff 531046a
--check` (clean), and the project runner on the final `patch.diff`:
`run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red)` (log:
`$PDCA_SCRATCH/pdca-builder-670-v2-verify-final.log`). The bundle's copy of the test was compared
byte for byte with the worktree after the last edit.

The gate's feature-gated TiKV and FDB type checks were skipped because their toolchain
variables are unset here, as on any local run; this patch touches no backend crate.
