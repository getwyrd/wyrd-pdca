# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1)

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` + `d84339d`).
All `path:line` below are on the patched tree of that base.

## What changed, and why

Built to ADR-0046 decisions 1, 2, 4, 6 (`docs/design/adr/0046-bucket-model-real-namespace.md`).

- **The record** — `BucketRecord { name, created_millis }`, `crates/core/src/metadata.rs:90`,
  `#[serde(deny_unknown_fields)]` (ADR-0045: a structural fault is a decode error). Field order
  gives `{"name":…,"created_millis":…}`, the shape every test seed already writes. Round-trip
  unit test (byte-identical decode→encode, unknown/missing field refused):
  `crates/core/src/metadata/tests.rs` (`bucket_record_round_trips_…`). `bucket_key` doc's stale
  `#511` updated (`metadata.rs:70-77`).
- **The seam** — `ContainerCreateAnswer {Created, AlreadyExists, Unsupported}` and
  `create_container` / `head_container` on `ContainerGateway`, container vocabulary only, with
  defaults (`crates/gateway-core/src/lib.rs:449`, `:479`, `:490`). Default create answers
  `Unsupported` (→ `501`), not a silent success (rubric: *Absent or unsupported entries*);
  default head answers `false`, mirroring `list_container`'s `Ok(None)` default.
- **Composition root** — `crates/server/src/lib.rs:825` `create_container`: read the record
  (present → `AlreadyExists`, no commit), else commit `require_absent(key) + put(key, record)`
  in one batch (`:838-840`), `Conflict` → `AlreadyExists`. Mirrors multipart Create's
  `require_absent`/`Conflict` pattern (`crates/core/src/multipart/create.rs:676-695`). A
  `CommitUnknownResult` propagates as an error (no claim either way). Marker
  `// deferred: #1226 — seeded Tier-0 DST of the bucket create race` at `:837`. Clock: the
  creation time reads `now_millis()` (`lib.rs:1132`), the access layer's single wall-clock
  source that ADR-0047 publication times use; it decides no lifecycle (stated at the read).
  `head_container` (`:850`) is the same plain read `list_container` makes. Stale `#511` comment
  in `list_container` updated.
- **Wire** — new `crates/gateway-s3/src/bucket.rs`: `s3_allows_bucket_name` (`:43`, the same
  rules as `crates/validate/tests/smoke_loopback.rs` `s3_allows_bucket_name`, char for char),
  `location_constraint` (`:82`, roxmltree + fail-closed `char_data`; empty `<LocationConstraint/>`
  = `us-east-1` per S3; directory-bucket `<Location>`/`<Bucket>` → `501`; anything else
  `MalformedXML`), `object_lock_requested` (`:126`), `create_bucket` (`:154`), `head_bucket`
  (`:252`). Every refusal is decided before the seam call, so no refused create writes. Naming
  rules apply only on create (like `MAX_KEY_BYTES`), so existing test seeds named `b` still
  HEAD/list. Dispatch: `crates/gateway-s3/src/dispatch.rs:157-168` (PUT/HEAD on the bucket
  route, after the query classifier, so `PUT /b?acl` stays `501`); stale `#511` comments at
  `:101-104` and the arm comment updated.
- **Body read reuse** — `multipart::intact_body` refactored into `read_intact_body(…, cap)`
  returning the de-framed bytes (`crates/gateway-s3/src/multipart.rs:544`); `intact_body`
  (`:516`) now delegates with `MAX_SESSION_BODY_BYTES`. Same checks (cap counted on the wire,
  torn → `IncompleteBody`, signed digest, aws-chunked verification) — the CreateBucket body gets
  them instead of a second hand-rolled reader. Cap `MAX_CREATE_BUCKET_BODY_BYTES = 4096`.
- **Validator, by the #508 precedent** — `crates/validate/src/matrix.rs:333`, `:340`:
  `CreateBucket`, `HeadBucket` → `Row::not_checked(…, 735, …)`. No smoke check added.
- **Docs** — `docs/design/architecture/06-runtime-view.md` (new CreateBucket/HeadBucket
  paragraph before the multipart one); `05-building-block-view.md` seam sentence (the port
  changed — docs-currency rule).

## Validate tests migrated or retired (all listed)

Retired (`crates/validate/tests/smoke_loopback.rs`) — the probe is no longer sent, and "2xx is
unexpected support" no longer describes a fault:
- `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name`
- `d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
- module-doc sentences describing them; `bucket_probe_answered_2xx` doc. `s3_allows_bucket_name`
  kept (still used at `:1874` and by the DeleteBucket test). `d_delete_bucket_answered_2xx_…`
  unchanged and green.

Migrated:
- `crates/validate/tests/capability_matrix.rs` `pre_0_1_declares_exactly_todays_rows`: rows now
  `SupportedNotChecked{735}`; the two bucket verbs dropped from the *refusals* cite table.
- Same file — **not anticipated by the brief**: nine tests used the shipped HeadBucket row as
  their only example of an `unsupported` row refused *with no body*. No shipped row has that
  shape any more, so they now judge against the test-local `CHECKED` profile's identical row
  (`Row::unsupported(HeadBucket, 511, 400, NoBody)`), via new `fails_in` / `unproved_in` /
  `proves_in` helpers and `no_body_row()`. Every assertion is kept, against the same row shape:
  `an_exercise_of_another_row_…`, `no_response_head_…`, `the_first_failing_check_…`,
  `nothing_that_leaves_an_exercise_unproved_…`, `a_5xx_is_protocol_…`,
  `head_bucket_passes_on_a_400_with_no_body_only` (renamed
  `a_no_body_row_passes_on_its_status_with_no_body_only`), `an_unsupported_row_reads_no_header`.
  `any_2xx_to_an_unsupported_row_…` loops over the rows themselves and adds `DeleteBucket` plus
  the no-body row; `unsupported_row_with_its_error_body_cut_off_…` uses `DeleteBucket` (still
  400 InvalidRequest) where it used `CreateBucket`; `any_fatal_fails_the_run_…` uses a wrong-code
  `DeleteBucket` refusal as its second fatal row. Unused `hb400_answer` removed.
- `crates/validate/tests/s3_client_smoke_verbs.rs`: probe table — CreateBucket on the forbidden
  name → `400 InvalidBucketName`; HeadBucket on the seeded bucket → `200`, no body (`ProbeCase.code`
  became `Option<ErrorCode>`, `None` = bodiless success, checked exactly).
  `bucket_probes_send_every_name_as_one_path_segment_…`: CreateBucket now expects
  `InvalidBucketName`; two names in `MORE_FORBIDDEN_BUCKETS` (`wyrd-validate--xa-s3`, the
  Outposts alias, 63 bytes) are names **S3's rules allow** — they are there for the SDK's endpoint
  rules — so the gateway creates them: expected exactly `200` once, then `409
  BucketAlreadyOwnedByYou` on the second endpoint form (`S3_ALLOWED_BUCKETS`). DeleteBucket
  unchanged.
- `crates/validate/src/smoke/sim.rs` — **not anticipated by the brief**:
  `every_seeded_fault_…` asserted 10 faulted request kinds; `ProbeBucket` (the listing after a
  refused CreateBucket) is unreachable on the shipped profile now. Replaced the count with an
  assert that the faulted set equals exactly the nine kinds the run sends (stricter than a count).
  Row-state comment at `the_profile_refuses_every_probe_…` updated as the brief asked.

## Test — `crates/server/tests/s3_bucket_create_head.rs` (8 legs, A–H)

Served through `wyrd_server::cli::serve_s3` over a `Held` wrapper of
`RedbMetadataStore::in_memory`, signed raw HTTP, records read through the store handle and
decoded as JSON in the test (no new symbol imported, so base red is by assertion). (C)'s
`Held` holds any commit that puts a `bucket:` key until N reads of a `bucket:` key found nothing,
records each commit's value + outcome, and fails the leg if the hold timed out (overlap not
forced). Mirrors `Barrier` / `Watched`.

**RED on base** (`engine/scripts/run-verify.sh`, PDCA_BUNDLE=results/issue_1221): 8 ran, 8 failed,
every one by assertion (`(400, Some("InvalidRequest"))` vs the expected answer). GREEN with the
fix: 8/8. Verdict: `run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).`

**(C) negation, demonstrated once**: removed `.require_absent(key.clone())` from the batch at
`crates/server/src/lib.rs:839`; (C) failed with `left: [(200, None), (200, None)]` vs
`[(200, None), (409, Some("BucketAlreadyOwnedByYou"))]`; other 7 legs stayed green. Restored;
the patch ships with `require_absent`.

## Refute-your-own-test

- **(a) Genuine red?** Yes. run-verify reverted the production change and all 8 legs failed by
  assertion; separately, dropping only `require_absent` turns (C) red.
- **(b) Production path?** Yes. Requests go over TCP into the real `serve_s3` → `S3Gateway`
  dispatch → `bucket.rs` → real `Gateway::create_container`/`head_container` → redb. The wrapper
  only forwards and delays; it answers nothing itself.
- **(c) Fixture includes the fault?** Yes. (C)'s wrapper forces both creates to read the record
  absent before either commits — the exact interleaving a check-then-put loses — and the leg
  asserts the overlap was forced, so a test that silently serialised the creates would fail.

## Gates run

- `./engine/xtask.sh ci` (`cargo xtask ci`: fmt, clippy -D warnings, build, tests incl. DST,
  deny, conformance): **all checks passed**. `cargo fmt --all -- --check` clean after the last edit
  (a doc-comment wording change in `gateway-core` made while ci ran).

## Ruled out

- **Create without the pre-read** (commit `require_absent` blind): one fewer round-trip, but a
  re-create of an existing bucket would always attempt a commit, and (C)'s brief-specified
  wrapper (hold until both creates *read* the record) needs the read. The read decides nothing on
  its own; `require_absent` does.
- **A `GatewayError` variant for the default create**: breaks every exhaustive match in
  `gateway-s3/src/error.rs` for a case only a test double can reach; a value arm is how the
  multipart seam reports refusals.
- **Validating the name on HEAD**: would turn `HEAD /b` on existing seeded records (tests name
  buckets `b`) into 400s. Rules apply where a bucket is created, as with `MAX_KEY_BYTES`.

## Open / for the human

- Real AWS answers an explicit `LocationConstraint=us-east-1` with an error; the brief asks for
  `200` when the constraint names the configured region, so that is what ships.
- The bucket route's `DELETE`/`POST` still answer `400 InvalidRequest` (DeleteBucket is #1224).
