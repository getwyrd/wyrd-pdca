# Build notes — #1193, s3: ListMultipartUploads (508.4b)

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the `stack-base-tip`), which carries
  #668's commit `f69e011` ("s3: serve CreateMultipartUpload and AbortMultipartUpload", PR #1187)
  on `origin/main` `20d7937`. `git diff f69e011 f3bca21` is empty, so the brief's line numbers
  (cited at `f69e011`) held on this base without re-location.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (21 files, +1736 / −114).
  It applies to `main` only once #668 is on it (brief's `Depends on: 668`).

## Red → green (the named test)

Test: `crates/server/tests/s3_multipart_uploads_listing.rs` (NEW; copy in the bundle).

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `6 passed; 0 failed`.
- **RED, fix reverted, test kept:** every non-test change reversed with `git apply -R` of the
  fix half of the patch (the same split C4-verify makes), the new test file left in place →
  the file **compiled** and ran `0 passed; 6 failed`, every failure an assertion:
  - five legs: `left: (501, Some("NotImplemented"))`, `right: (200, None)` (A, B×2, C), or
    `right: (503, Some("ServiceUnavailable"))` (E, undeclared half);
  - (D): the base's `501 NotImplemented` matches the delimiter leg's status and code, so that
    leg goes red on the message (`the message names `delimiter``; the base names `uploads`).
    The absent-bucket half (`404 NoSuchBucket`) would also go red on the base.
- The fix was re-applied and `git diff HEAD | cmp - patch.diff` matched byte for byte.
- `run-verify.sh --classify patch.diff` → `ADDED_TEST crates/server/tests/s3_multipart_uploads_listing.rs`,
  crates `gateway-s3`, `server`, `validate`.

Why not `run-verify.sh` itself for the red leg: it creates a `pdca-verify-l1` branch and a
`../wyrd-verify-l1` worktree in the shared repo, the same ones Check's C4-verify will use on
this lane, so a builder run could leave that branch checked out and break Check's own run. The
reverse-apply in my own worktree is the same split and the same test command, bounded with
`timeout`. Check re-runs it through the gate.

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted (above) all six tests fail by assertion, and
  the file builds there: it names only API the base has (`serve_s3`, `Gateway::new`,
  `RedbMetadataStore::in_memory`, `decode_session_record`, `mpu_key`, `UploadId`,
  `SessionRecord`, SigV4 `sign`).
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real
  router, SigV4 verifier, reaper gate (`crates/gateway-s3/src/multipart.rs:217`), the new
  paging (`crates/gateway-s3/src/multipart_listing.rs:287`) and the composition root's adapter
  (`crates/server/src/multipart.rs:188`, reached via `crates/server/src/lib.rs:917`). The only
  double is the metadata backend, `RedbMetadataStore::in_memory`, wrapped by a forwarding
  `Shared` that counts commits (the brief's "retained store handle"). Sessions are created by
  #668's real Create and moved to `Aborting` by #668's real Abort.
- **(c) Fixture includes the fault?** Yes. (A) holds a `Completed` and an `Aborting` session in
  the bucket (the states that must not be listed), plus sessions in a second bucket `b2`, one on
  the same key `open`, so a listing that ignored the bucket filter or the state table would
  show them. (B) puts page boundaries inside one key's uploads (8 uploads, pages of 3:
  `[a1,a2,b1] [b2,b3,c1] [d1,d2]`), so a resume that dropped the upload-id marker would lose or
  repeat; the prefix case has `data/c` before and `metrics/d` after the `logs/` keys, so
  filtering after paging (empty pages) or counting non-prefix entries toward `IsTruncated` (a
  truncated last `logs/` page) both fail. (C) plants the U+0001 key between two plain keys. (E)
  starts one gateway with the variable removed.

## What changed, and where (post-patch lines)

Wire side (`crates/gateway-s3`):
- `src/multipart_listing.rs` (NEW): the listing's parameters, paging and XML, placed so #1194
  can add ListParts beside it. `single` (`:90`, one value per parameter, a repeat is `400`),
  `page_size` (`:108`, strict digits via the shared `parse_part_number`, 1..=i32::MAX, clamped
  to 1000, returns `NonZeroUsize`), `page` (`:135`, generic, `IsTruncated` = a wanted entry is
  left), `UploadsQuery::parse` (`:168`), `wants` (`:241`, prefix + resume point), `key_text`
  (`:261`), `list_uploads_response` (`:287`). 7 unit tests (`:349`).
- `src/multipart.rs`: `Served::ListUploads` (`:106`), `Unserved` (`:125`), `served` now reads
  the listing parameters (`:132`), `multipart_response` takes the `RoutedRequest` (`:184`,
  `:194`), the ListUploads arm (`:265`) behind the gate (`:217`); `xml10_text` made
  `pub(crate)` (`:406`).
- `src/dispatch.rs`: `RoutedRequest` carries `query: &DecodedQuery` and is `pub(crate)`
  (`:433`); both construction sites (`:144`, `:192`); the call (`:425`).
- `src/routing.rs`: `DecodedQuery::values` (`:98`).
- `src/listing.rs`: `project_value` made `pub(crate)` (`:418`).
- `src/lib.rs`: `mod multipart_listing;`.

Composition root (`crates/server`):
- `src/multipart.rs`: `list_uploads` (`:188`) and its module-doc section (`:54`).
- `src/lib.rs`: the placeholder body replaced (`:917`), impl doc updated.

Migrated suites (only this verb's expected answer changes):
- `crates/server/tests/s3_multipart_routing.rs:716` → `503 ServiceUnavailable` naming
  ListMultipartUploads. The `uploads&%61cl` row (`:811`, `501` naming `acl`) and the alias row
  (`:845`, `400 InvalidBucketName`) are unchanged and still pass.
- `crates/server/tests/multipart_gateway_seam.rs`: `list_multipart_uploads` on absent `b` →
  `Refused(NoSuchContainer)` (`:225`); `MULTIPART_FORMS` row → `Refused::Gated(...)` (`:126`);
  both sentinel counters still asserted `0` (the gate refuses before the seam). Module doc and
  test doc updated.
- `crates/gateway-s3/src/tests/routing.rs`: the two `uploads` rows → gated `503` (`:731`, plus
  an encoded `upload%73` row); the "a `501` names its selector" check moved to
  CompleteMultipartUpload (`:722-723`), which still answers `501` and is #670's, so #1194 will
  not need to touch it.
- `crates/validate/tests/s3_client_smoke_verbs.rs`: the probe case → `503 service_unavailable()`
  (`:1156`), its helper doc names the verb. The operation-name list (`:1214`) is unchanged: it
  lists each probe's S3 operation name, which is still `ListMultipartUploads`, and #668 kept
  Create/Abort in it the same way.
- `crates/server/tests/s3_multipart_durability_gate.rs`: E0 — the undeclared legs now expect
  the gate's `503` for the listing (`:597`, inside `refused_unless_declared`); the declared leg
  lists the upload Create opened (`list_uploads_served`, `:623`, called at `:758`). Module doc
  `:21-25` updated.
- Capability matrix: `crates/validate/src/matrix.rs:320` → `Row::not_checked(..., 750, ...)`;
  `crates/validate/tests/capability_matrix.rs:304` → `served`, and the `:331` refusal-citation
  row removed (as #668 removed Create/Abort's); comments in
  `capability_matrix_required.rs:392-394` and `src/smoke/sim.rs:1118`. No hard-coded row count
  exists there (`must_prove` is derived), so nothing else moved.

Docs: `06-runtime-view.md:100` (new ListMultipartUploads paragraph; the gate paragraph says
"all three verbs"), `05-building-block-view.md:137,:139`, and the operator note in
`m4-first-deployment-blueprint.md:1155-1156`, which said the listings answer 501.

## Decisions and what I ruled out

1. **Parameters read before the gate.** Mirrors Create's key-length check, which #668 runs
   before the gate (`crates/gateway-s3/src/multipart.rs:205-216`; the gate is `:217`). So `?uploads&delimiter=/` is `501` and a bad
   `max-uploads` is `400` whatever the deployment declares; a plain `?uploads` is the gate's
   `503` when undeclared (E). Either order meets the brief; this one keeps one rule for every
   served verb.
2. **Parameters read from the decoded query, not `query_param`.** ListObjects matches raw keys,
   so `list%2Dtype=3` is ignored. Doing that here would let `d%65limiter=/` through silently,
   which contradicts (D) "never silently ignored". Cost of the chosen route: one 7-line
   `DecodedQuery::values` and threading `&DecodedQuery` through `RoutedRequest`.
3. **`multipart_response` takes `RoutedRequest` instead of an 8th argument.** Adding `query` as
   a parameter makes 8, past clippy's `too_many_arguments` threshold of 7 (the workspace denies
   `clippy::all`), so it would need an `#[allow]`. Passing the struct is net −5 lines in
   `dispatch.rs` and changes only #668's internal signature.
4. **Not parsing the listing parameters in `classify_query`.** Its only error channel is
   `QueryRoute::IllFormed` → `400`; the delimiter refusal is `501`, so it would need a new
   `QueryRoute` arm plus the listing vocabulary in the router (about +30 lines in
   `routing.rs`), mixing route choice with one verb's arguments.
5. **`max-uploads=0` is refused `400`, not answered empty.** ListObjects answers `max-keys=0`
   with an empty, non-truncated page. For this listing that page would tell a client "no
   uploads" while uploads exist, which breaks the invariant (no page names less than it
   claims). S3 documents `max-uploads` as 1..1000, so refusing 0 is in contract. `NonZeroUsize`
   makes "a truncated page has a last entry to name" a type fact.
6. **A parameter sent twice is `400`.** The classifier already refuses a repeated multipart
   key; first-wins on `key-marker` could resume somewhere the client did not mean.
7. **`upload-id-marker` without `key-marker` is ignored** (S3's documented behaviour), and the
   echoed `<UploadIdMarker>` is then empty, so the answer does not claim a resume point it did
   not use.
8. **Torn records fail the listing (`500`), never skipped** (ADR-0045 + rubric "Absent or
   unsupported entries"). Cost: one torn record in any bucket fails every bucket's listing.
   Skipping would let a page name less than the bucket holds. Same stance as the iteration-v2
   reference.
9. **`scan(MPU_PREFIX)`, not `scan_page`.** The population is bounded by admission:
   `MAX_SESSIONS = min(W_ref/U_ref, SCAN_CAP/2)` (`crates/core/src/multipart/knobs.rs:320-325`,
   46 shipped), and `scan` fails loud past the cap rather than truncating. Paging the read would
   add a cursor loop for no reachable case.
10. **Wire layer trusts the seam's sort**, as ListObjects does (`listing.rs:95-103`). A
    defensive re-sort in the arm would be 5 lines; I left it out to keep one sort and one
    contract (`gateway-core/src/lib.rs` "sorted by key, then upload id"). Worth a reviewer
    opinion if they want belt-and-braces.
11. **Clock.** `<Initiated>` is the session's `created_at_millis`, capped at the response's one
    `epoch_secs_now()` reading, which also renders `Date` (the #768 pattern from
    `listing.rs:331-336`). Both are wall-clock readings: the one production writer of sessions,
    the gateway's Create, stamps them under `WALL_CLOCK_SOURCE`
    (`crates/server/src/multipart.rs:129`; the deployed reaper judges by the same name,
    `crates/server/src/custodian.rs:523`), so no clock mixing. A session under a foreign clock
    (only core/custodian test fixtures write those, e.g. `rebalance.rs` under `mod tests`) would show
    its logical millis as a 1970-ish date; making `ListedUpload::initiated` optional is a seam
    type change the brief puts out of scope.
12. **Upload ids are XML-escaped, not checked for XML 1.0 legality**, as #668's
    `initiate_response` treats them. The composition root only hands out ids that passed
    `parse_mpu_key` → `UploadId::new` (32 lowercase hex), so no reachable id holds a control
    character; a different seam implementer could, and its page would then be malformed. Refusing
    such a page would need a `500`-style refusal the `ParameterRefusal` type does not model; not
    worth it for an unreachable input, but noted.
13. **Read path needs no spawned task.** Create/Abort spawn because a dropped request could
    abandon a sent commit; the listing sends no commit. Each store read is bounded by the
    store's own deadline (traits "Operational envelope"), the same rule the module already
    cites. The request body is still read and checked by `intact_body` like every served verb;
    a body-read deadline for the listing verbs is out of scope (#1191).

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single`, `page_size`
(takes the parameter name, so `max-parts` reuses it), and the generic `page`. The conflict
surface with #1194: the same suite rows (`MULTIPART_FORMS`, the router table, the smoke probe,
the matrix) and `Served`/`served` in `multipart.rs`.

## Environment

- `typos` 1.48.0 present; `typos` over every changed file: clean.
- `docs-renderer` deps (`markdown_it`, `yaml`) present.
- `cargo fmt --all` applied; `cargo clippy -p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate
  --all-targets` clean.
- Suites run green after the change: `wyrd-gateway-s3` (all), `wyrd-validate` (all, incl.
  `capability_matrix*`, `s3_client_smoke_verbs`, `smoke_loopback`), and `wyrd-server`'s
  `multipart_gateway_seam`, `s3_multipart_routing`, `s3_multipart_durability_gate`,
  `s3_multipart_sessions`, `s3_list_objects`, `s3_multipart_uploads_listing`.
- Full gate (`./engine/xtask.sh ci` = `cargo xtask ci` on the worktree): `xtask ci: all checks
  passed`, exit 0 — fmt, clippy, build, the whole test suite (incl. DST), deny, `typos`,
  `lint_docs: OK`, `render_site: link audit OK`.
- One edit came after that run, a doc comment only: the `# ListMultipartUploads` section of
  `crates/server/src/multipart.rs:71-73` first said every session "a gateway or a custodian
  creates" is stamped under `WALL_CLOCK_SOURCE`. The custodian writer I had in mind
  (`crates/custodian/src/rebalance.rs:1698`) sits under `mod tests` (`:964`), so the line now
  says `create` (`crates/server/src/multipart.rs:129`) stamps every session and is the only
  production writer of one. After it: `cargo fmt --all -- --check` clean, `cargo clippy -p
  wyrd-server --all-targets -- -D warnings` clean. `cargo doc --document-private-items` with
  `-D warnings` reports no warning on a line this patch adds (the ones it reports are on base
  text, e.g. `crates/server/src/lib.rs:9`, and rustdoc is not a gate step). The patch was
  regenerated after the edit; `git apply --check -R` passes and `run-verify.sh --classify`
  still names `ADDED_TEST crates/server/tests/s3_multipart_uploads_listing.rs`. The test file
  is unchanged by the edit; the bundle copy matches the worktree byte for byte.
