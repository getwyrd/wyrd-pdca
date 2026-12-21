# Build notes — #670 CompleteMultipartUpload

Rationale for the human at sign-off. Withheld from the reviewer.

## Base and prerequisites

- **Base:** `531046abbfa8a0428d51146eb5d6e96c842a99f0` ("pdca-integrate: issue_1194"), the tip of
  `pdca-integration/main-rc66e359f574e` (the bundle's `stack-base` / `stack-base-tip`). The
  worktree's HEAD is that commit, and `patch.diff` is `git diff 531046a` over it.
- **Prerequisites found on it:** #1194 (`531046a`), #1193 (`f7a42d4`), #1192 (`c7c8d50`), #668
  (`f3bca21`), #1030 (`b74afe3`) and #1027 (`49463ec`), #1007–#1011 (`c9e236e`, `5a28b33`,
  `6eaf793`, `0de399f`, `c27cdb0`), #1013 (`6181de4`), #1085 (merge `20d7937`, PR #1179), #1084
  (merge `49651fa`, PR #1104), #810 (`b9e423d`), and the retirement drain this patch reuses
  (PRs #1066 and #1073). #1083 does not appear by number in the base's history; everything this
  patch calls from that area (`visit`, `retire_session_range`, `checked_page`, `ByChunk::none`)
  exists on the base and compiles.

## What changed, and where (lines are on the patched tree unless marked "base")

**Composition root (`crates/server`)**

- `src/lib.rs:928` — the Complete stub (base `crates/server/src/lib.rs:913-925`, `// #670 replaces
  this body`) now calls `multipart::complete`. `src/lib.rs:235` adds `Gateway::unfinished_restore`
  for the restore gate. The impl doc says Complete is served.
- `src/multipart.rs:434` `complete`: the part-number range first (seam order), then the upload id,
  then the target (`session_on_target`), then the ETag spelling, then core's Complete on a task of
  its own (`tokio::spawn` + `joined`, the pattern Create/Abort/UploadPart already use). Inside the
  task: the inode mint (`:484`, `crate::cli::alloc_inode`, the allocator a PUT uses), the fence
  stamp from the access layer's wall clock (`:504`), `complete_upload(…, now_millis)`.
- `src/multipart.rs:523` `unrecorded_etag`: an ETag that is not 64 lowercase hex cannot be turned
  into core's `Digest`, so it is answered without core: the session's state, then the list's
  order, then `InvalidPart`, as core answers a list naming another digest, except that core's
  clock and spent-attempts checks (between order and digests) are skipped.
- `src/multipart.rs:554` `unfinished_restore`: one `get` of `mpufence`, decoded strictly
  (`decode_fence_generation`); a torn record is an error, so the gate fails closed (`500`).
- `src/multipart.rs:1010` `complete_outcome`: `Published` starts the drain; `AlreadyCompleted`
  does not; `InDoubt` and `Stopped` are logged at `wyrd.gateway.multipart` with `upload_id` and
  returned as `Err` (→ `500 InternalError`).
- `src/multipart.rs:1072` `drain_after`, `:1110` `AccessClock`: the post-Complete drain, detached,
  with marks stamped from the same wall clock GC and this gateway's deletes use.
- Module doc: new sections *Complete* (`:135`), *After a publication* (`:163`), *The restore gate*
  (`:175`), and additions to *A commit once sent is never abandoned*, *What each verb sends core*
  and *One clock*.
- `src/cli/s3_role.rs:409-422` `StoreRestoreGate`, installed at `:481`
  (`with_multipart_restore_gate`).

**Custodian (`crates/custodian/src/retirement.rs`)**

- `:779` `drain_publication`: the upload's two `retire:` session ranges (first `LEDGER_PAGE` each)
  plus the superseded generation's `retire:bytes:g:<inode>:<version-1>` row, each stepped with the
  walk's own `visit`, at most `STEPS_PER_PASS` (16) steps in all; no fleet (`ByChunk::none`), so
  nothing is retired by chunk id. Module doc section at `:88`. Marker `// deferred: #660` at
  `:776` (seeded DST of two drainers; the same deferral the base already carries at `:676`).

**S3 front door (`crates/gateway-s3`)**

- `src/lib.rs:165` new port `MultipartRestoreGate` (one async question, `unfinished_generation`),
  `:243`/`:263` the optional field, `:300` the builder `with_multipart_restore_gate`. No change to
  `MultipartGateway` or `MultipartRefusal` (brief: no seam vocabulary change).
- `src/multipart.rs:208` Complete is now `Served::Complete` (base `:225` answered it `501`);
  `:307` the restore gate, right after the reaper gate (#668's gate point), so it covers all six
  verbs; `:594` its `503 ServiceUnavailable` naming the operation, "restore" and the generation;
  `:319` dispatch to `complete_response`; `:644` `refusal_response` made `pub(crate)`.
- New `src/multipart_complete.rs`: `:149` `complete_response`; `:192` `signed_body` (exhaustive
  match on the payload mode, no default arm); `:230` `read_capped` (8 MiB, counted on the wire,
  `// deferred: #1191` for the missing body deadline, as the bodiless verbs carry); `:263`/`:281`
  the grammar (shared `parse_part_number`, shared `char_data`); `:336` `short_part` (the
  `EntityTooSmall` rule); `:389` `complete_result`. Unit tests for the grammar and the cap's
  arithmetic in the same file.
- `src/bulk_delete.rs:139`, `:422`: `malformed_xml` and `char_data` made `pub(crate)` for reuse.

**Docs:** `06-runtime-view.md` §6.5 (deployment order + why the gate cannot replace it) and §6.7
(Complete paragraph, the minimum-part-size paragraph with the accepted race gap, "all six verbs");
`05-building-block-view.md` (seam serves all six, the new port, the gate point, the two "no
production caller" sentences); `m4-first-deployment-blueprint.md` (the `wyrd s3` comment).

## Migrated assertions (each suite passes afterwards)

- `crates/server/tests/s3_multipart_routing.rs`: Complete row `501` → `503 ServiceUnavailable`
  naming `CompleteMultipartUpload`; leg renamed
  `well_formed_multipart_shapes_answer_503_naming_the_operation`.
- `crates/server/tests/multipart_gateway_seam.rs`: leg 1's Complete of `u` →
  `Refused(NoSuchUpload)`; all six forms gated `503`; the `Refused` enum is gone (its
  `NotImplemented` arm would be dead code); `every_multipart_form_still_answers_501_without_entering_the_seam`
  → `every_multipart_form_answers_503_without_entering_the_seam`, both counters still `0`.
  `judge_501` stays only as the entry point of the framing self-tests, which test the framing
  check `judge_503` shares (`parse_response`).
- `crates/gateway-s3/src/tests/routing.rs` (`the_router_answers_each_query_route_and_reaches_no_write`):
  Complete row → `503`; "a `501` names its selector" moved to `PUT /b/k?tagging`.
- `crates/validate/tests/s3_client_smoke_verbs.rs`: the Complete probe → `503 ServiceUnavailable`.
- `crates/validate/src/matrix.rs`: Complete row → `Row::not_checked(…, 750, …)`, as #668 moved its
  rows. `crates/validate/tests/capability_matrix.rs`: the exact-row assertion
  (`pre_0_1_declares_exactly_todays_rows`) and `any_2xx_to_an_unsupported_row_is_unexpected_support`
  (Complete was its multipart example; now `GetBucketLocation`).
- **Not listed in the brief, caused by the matrix move:** `crates/validate/tests/smoke_loopback.rs`
  asserted `named >= 6` key-naming probes. The smoke run probes only `unsupported` rows, once a
  sweep; with Complete served only CopyObject is left (5 sweeps → 5). The floor is now derived
  from the profile (key-naming rows still `unsupported`, at least one), not a smaller constant.

## Verification

- **Project runner, red→green, on the final `patch.diff`:** `PDCA_BUNDLE=…/issue_670
  WYRD_VERIFY_BASE=531046a… engine/scripts/run-verify.sh` → `PASS — red without the fix, green
  with it (15 test(s) ran red)`. GREEN: 15 passed. RED (production reverted, test kept): 0 passed,
  15 failed, every one by assertion, none by a build error (the file uses only API the base
  has). Each test's first RED failure: twelve see `501 NotImplemented` over the wire (the SDK
  round trip as an SDK error carrying it, and the fifteenth leg,
  `a_complete_core_stops_answers_500`); H1 and H2 see the seam answer `Refused(NotImplemented)`
  with no fence held; (F) sees `CreateMultipartUpload` answered `200` under an unfinished
  generation. An earlier run of the same script, before the fifteenth leg was added, gave the same
  verdict for 14.
- **Targeted mutants** (one behaviour broken at a time, then restored; each red in the leg meant to
  catch it, every other leg green):
  M1 no `EntityTooSmall` → `complete_refusals_on_an_open_upload_publish_nothing`,
  `a_completing_upload_answers_operation_aborted_or_entity_too_small`;
  M2 no signed-digest comparison → `a_complete_body_is_authenticated_before_anything_publishes`;
  M3 no post-Complete drain → `publication_drains_its_part_records_and_orphans_only_bytes_it_no_longer_names`;
  M4 Complete's task aborted when the caller drops → `a_dropped_complete_still_publishes`,
  `a_complete_whose_fence_stays_in_doubt_publishes_nothing`;
  M5 a restore gate that never refuses → `an_unfinished_restore_fence_generation_refuses_every_multipart_verb`;
  M6 in-doubt answered `409 OperationAborted` → `a_complete_left_in_doubt_answers_500`;
  M7 stopped answered `409 OperationAborted` → `a_complete_core_stops_answers_500`.
- **Gate:** see *Project gate* at the end.

### Refute-your-own-test answers

- **(a) Genuine red? Yes.** The project's runner reverted every production change and kept the
  test: 14 of 14 red by assertion (above). The six mutants show each key behaviour is bound by a
  specific leg, not only "Complete exists".
- **(b) Production path? Yes.** Every wire leg goes through `wyrd_server::cli::serve_s3` (the
  production entry point) over a real `Gateway<…>` on redb in memory and an `FsChunkStore`: the
  real router, SigV4 verifier, `aws-chunked` decoder, the composition root, core's
  `complete_upload` and the custodian's `drain_publication`. H1/H2 call the real adapter
  (`MultipartGateway::complete_multipart_upload` on that `Gateway`). The store wrapper
  (`Watched`) forwards every call to the real redb store and only logs, holds one chosen commit
  (H) or answers commits unknown (H, over the wire); it never stands in for a code path.
- **(c) Fixture includes the fault? Yes.** H1/H2 hold the actual fence commit (the commit putting
  `mpu:<id>`) and drop the caller's future while it is held; the over-the-wire doubt leg answers
  core's real fence commit `CommitUnknownResult { may_still_commit: true }` unapplied and asserts a
  commit putting `mpu:<id>` was attempted; (F) plants the canonical `mpufence` bytes the restore
  pass writes (round-tripped through `decode_fence_generation`) for all three cases; the
  minimum-size legs upload a real short non-final part (900 B, and `MIN_PART - 1`); the drain leg
  has a real prior object at the key (4 chunks) and a real unnamed part.

**One deviation in a fixture, stated:** the over-the-wire doubt leg doubts every commit *except*
one that only advances `meta:next_inode` (test file `:498`, the `counter` check in
`Watched::commit`; documented at `Watched::doubt_every_commit`, `:352`). Complete
mints the inode before core's first commit (core's API takes it up front), so doubting that
commit would answer `500` from the allocator and never reach core's fence, proving nothing about
Complete's in-doubt handling. The leg asserts a commit putting `mpu:<id>` happened, so the `500`
is core's fence in doubt. Cost of the exemption: 2 lines.

**Added beyond the brief's legs:** `a_complete_core_stops_answers_500` — the brief requires the
*stopped* error to answer `500` too, and no prescribed leg exercised it. A session record planted
with another `clock_source` makes core stop before its fence (`Stop::ForeignClock`); one part is
named so the S3 layer's part-size check (two or more parts) reads nothing first. Asserts `500
InternalError`, the error log naming the upload id, and the session bytes unchanged.

### (G) and the environment variable

Every gateway start in the file goes through `serve()`, which holds one file-local
`tokio::sync::Mutex` across `set_var`/`remove_var` and until the started `serve_s3` has answered a
request (`serve_s3` reads the variable before serving). Lock, not a second binary.

### Payload modes on Complete (measured, then the probe was removed)

A temporary test (not shipped; the file was restored from the bundle copy and the worktree diff
re-checked against `patch.diff`) recorded the request headers over plain HTTP against the
in-process gateway:

- **aws-sdk-s3 1.161.0** (the version `Cargo.lock` resolves): Complete is sent with a **signed
  payload digest** (`x-amz-content-sha256: <hex of the body>`), no `content-encoding`, no trailer.
  (Its UploadPart also signs the digest and adds `x-amz-checksum-crc32`.)
- **aws-cli 2.31.35** (`aws s3 cp` of a 17 MiB file, default settings, `--debug`): Complete is
  sent with a **signed payload digest** (`X-Amz-Content-SHA256` = SHA-256 of the 453-byte body,
  `SignedHeaders=host;x-amz-content-sha256;x-amz-date`), no checksum header. Its parts are signed
  digests with `x-amz-checksum-crc64nvme`. The whole `cp` exited 0 and the object read back
  byte-identical. **This is not the deferred acceptance** (17 MiB in-process, not 8+ GB on a deploy
  stack); it only answers which modes the CLI sends.
- Over **HTTPS** this was not measured. By botocore's rule (`S3SigV4Auth._should_sha256_sign_payload`),
  an HTTPS request skips payload signing only when its checksum header is present; the CLI's
  Complete carries none, so it should still sign the digest. If the sign-off stack is HTTPS and
  the CLI's Complete arrives `UNSIGNED-PAYLOAD`, C2 refuses it `400 InvalidRequest` — raise it
  then, do not widen C2.

No mode the CLI or SDK sends on Complete is one C2 refuses, so no §6 item is raised for this.

## Rejected alternatives, with their cost

- **Restore gate as a `MultipartGateway` method or a new `MultipartRefusal` arm.** Ruled out by
  the brief (no new trait methods, no seam vocabulary change), not by cost. Chosen instead: a port
  owned by the S3 crate (`gateway-s3/src/lib.rs:150-174`, 25 lines, most of them doc) and a
  22-line adapter in `s3_role.rs:402-423`.
- **Gate inside each of the six server verbs.** Six call sites, and each would need a way to say
  "503, restore unfinished" across the seam, which the seam has no vocabulary for. The brief puts
  it at #668's gate point; one check at `gateway-s3/src/multipart.rs:307` covers all six.
- **A placeholder digest for an ETag that is not hex** (instead of `unrecorded_etag`, 25 lines
  plus its doc).
  Every such request would spend an inode id and its allocator commit (one `get` + one CAS commit
  on `meta:next_inode`), plus core's session read, to be refused anyway, and it would hand core a
  made-up digest. Known difference in my version: core checks the session's clock and spent
  attempts between the order check and the digests; `unrecorded_etag` answers `InvalidPart`
  whatever those hold (both are refusals of a request that can never succeed).
- **Minting the inode only when the key turns out to be free.** Core's API takes
  `PublishRequest { fresh_inode }` before it fences, and core decides free versus bound inside the
  flip round; lazy minting needs a core API change, which the brief forbids. Cost of the chosen
  way: one CAS commit and one id per Complete that reaches core; an unused id is a gap, never
  reused.
- **Foreign clock answered `503` (as UploadPart does) instead of `500`.** The brief says a stopped
  Complete is `500`. Also, for any list of two or more parts the S3 layer's part-size pre-check
  calls `list_parts`, which already fails (`500`) on a foreign-clocked session, so a `503` would
  appear only for one-part lists: two answers for one condition. Doing it anyway costs ~10 lines
  in `complete_outcome` plus threading the metrics sink into `complete` for the alarm (~15
  lines). Left as a possible follow-up.
- **The `EntityTooSmall` check in core or the seam.** Forbidden by the brief; it lives in
  `multipart_complete.rs:336` and costs one part-set read per Complete with two or more parts.

## Things the reviewer or the human should know

- **Core doc lines left stale, on purpose** (the brief forbids core changes):
  `crates/core/src/multipart/complete.rs:314` ("Production calls nothing here yet: the S3 verb
  that will is #670"), `complete.rs:869` ("production path calls either yet (#670 will)") and
  `crates/core/src/multipart.rs:127` ("until the S3 verb is wired (#670)"). A one-line follow-up.
- **Conditional-write headers** (`If-None-Match`, `If-Match`) are not evaluated on Complete, as
  they are not on PutObject today. Shared gap, noted in the runtime view, not addressed here.
- **The drain task is detached, not aborted with the request.** The rubric's "spawned helper tasks
  are aborted on drop" is about helpers of a request; this one is post-commit cleanup the brief
  asks for. It is bounded (≤16 steps, each one store batch under the store's deadlines), and
  every step is conditioned on the obligation's exact bytes, so stopping anywhere (budget, hold,
  process exit) leaves the ledger as a custodian pass would, and the walk drains the rest.
- **The Complete task has no timeout**, as the brief requires; it is bounded by the store's own
  deadlines, as the existing multipart verbs are (server module doc).
- **The restore gate fails closed:** an undecodable `mpufence` answers every multipart verb `500
  InternalError` (ADR-0045: never taken for absent or complete).
- **Test size:** 93.8 KB (91.6 KiB) with the added stopped leg; the brief's budget is "about
  70–90 KB".

## Sign-off items (from the brief)

1. **C2 is stricter than AWS S3:** real S3 accepts `UNSIGNED-PAYLOAD` and
   `STREAMING-UNSIGNED-PAYLOAD-TRAILER` on Complete; this gateway refuses both `400
   InvalidRequest` before reading the body. Neither the SDK nor the CLI sends them on Complete
   over HTTP (measured above).
2. **0016's table vs `EntityTooSmall`:** 0016 answers every Complete on a `Completing` upload `409
   OperationAborted`; here a list that matches the frozen part set and names a short non-final
   part answers `400 EntityTooSmall` first (`a_completing_upload_answers_operation_aborted_or_entity_too_small`
   asserts both answers).
3. **Accepted `EntityTooSmall` race gap:** an UploadPart of the same upload committing between the
   S3 layer's listing and core's fence can turn an unmatched list into a matched one, and the
   Complete then publishes a short non-final part. Documented beside the rule in
   `06-runtime-view.md` §6.7; no leg asserts it.
4. **Not ready, not merged** before #625 and #633 have merged (`0016:234-268`); the PR carries
   `Fixes #670`.

## External dependencies

- `aws cli (S3 gateway round-trip)`: aws-cli 2.31.35 is installed here (the brief names 2.36.1 for
  sign-off); used only for the payload-mode probe above.
- `typos`: 1.48.0, clean.
- `docs-renderer`: `lint_docs.py` OK; the render check runs inside the gate.

NEEDS-HUMAN external dependency: aws cli (S3 gateway round-trip) — the brief's DEFERRED headline acceptance, `aws s3 cp <8+ GB file> s3://b/k` (auto-multipart, default settings) round-tripping `sha256`-identical against a deploy stack on this host with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, needs a running gateway, real disk and the named confirmer (Eduard Ralph at sign-off; aws-cli 2.36.1). It is not reachable from `cargo xtask ci` and was not faked with a smaller object; record the command and the `sha256` comparison in the sign-off notes.

The doctor row for it already exists (`aws cli (S3 gateway round-trip)`, named in the brief), so
no new `[[doctor.checks]]` row is proposed.

## Scratch

Left for the harness under `$PDCA_SCRATCH`: `pdca-builder-670-refusals.rs`,
`pdca-builder-670-c2.rs`, `pdca-builder-670-f.rs` (splice sources), `pdca-builder-670-docwarn.txt`,
`pdca-builder-670-mutants/` (pristine copies used to restore after each mutant),
`pdca-builder-670-verify.log`, `pdca-builder-670-ci.log`. The verify script reset and used the
serial `../wyrd-verify` worktree, as it does under the driver.

## Project gate

`PDCA_WORKTREE=… engine/xtask.sh ci` (the project's `cargo xtask ci`: typos, docs lint and
render, repo guards, fmt, clippy, build, workspace tests, machete, deny, conformance, statics,
deploy guard, and the madsim DST tier at 50 seeds) → **`xtask ci: all checks passed`**, exit 0.

It ran on the tree just before four late edits: the fifteenth test leg, doc-comment wording in
`crates/server/src/multipart.rs` and `crates/custodian/src/retirement.rs`, and one sentence in
`06-runtime-view.md` (the undecodable-record answer). That delta was then checked directly:
`cargo fmt --all -- --check`, `cargo clippy -p wyrd-server -p wyrd-custodian --all-targets`
(clean), `typos` (clean), `lint_docs.py` and `render_site.py --check` (OK, link audit OK), and the
fifteen-leg suite through `run-verify.sh` (above). `patch.diff` and the bundle's copy of the test
were compared byte for byte with the worktree after the last edit.

The gate's feature-gated TiKV and FDB type checks were skipped, because their toolchain variables
are unset here (as on any local run); this patch touches no backend crate. `cargo deny`'s
all-features advisories row passed, with two warnings about an ignore entry
(`RUSTSEC-2026-0543`) that is already in the base's `deny-all-features.toml`.
