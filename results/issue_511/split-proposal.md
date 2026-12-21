<!-- pdca:split-proposal v1 -->
# Split proposal — issue 511

> **Plan-cap override (wyrd-pdca-P1):** the human put #511 and these four children in over the
> alpha cap on 2026-12-13, in the Plan session, with the track at 6/6 (PLANNED 1098 670; BUILT 508
> 625 633; AWAITING_SIGNOFF selftest). Split along the S3 verbs at the human's direction.
> Line numbers are getwyrd/wyrd @ `origin/main` `6a34d54`; re-locate them on your base.

## Why this slice is oversized

#511 is five S3 verbs plus a cross-cutting precondition, and each part changes a different
amount of code:

- **CreateBucket + HeadBucket** only add code: two container methods on the `ContainerGateway`
  seam (`crates/gateway-core/src/lib.rs:444-486`), their implementation at the composition root
  (`crates/server/src/lib.rs:805-868`), and two arms in the bucket route
  (`crates/gateway-s3/src/dispatch.rs:150-159`).
- **ListBuckets + GetBucketLocation** are two read verbs on new routes (the root path `/`,
  `dispatch.rs:162-169`; `?location`, today on the denylist, `crates/gateway-s3/src/routing.rs:24`).
- **Bucket existence on the object verbs** threads a precondition through the object write and
  delete paths (`crates/server/src/lib.rs:341-366`, `:772-800`) and a `NoSuchBucket` answer
  through GET/HEAD. It breaks every HTTP-level test that writes an object without a bucket record
  (roughly 29 of the 61 files in `crates/server/tests` write objects and never seed one), which
  this child must migrate.
- **DeleteBucket** is ADR-0046's open item: the token-fenced, two-phase delete
  (`docs/design/adr/0046-bucket-model-real-namespace.md` decision 5), and the fence must be
  honoured by every write that pins the bucket: object PUT and DeleteObject, multipart Create
  (`crates/core/src/multipart/create.rs:700-706`, which carries a `// deferred: #511` marker) and
  multipart Complete's flip (`crates/core/src/multipart/complete.rs:1924-1926`, the #1008
  follow-up on #511).

Four outcomes, each one reviewable alone; together they are too much for one diff.

## Wave sketch

Strictly chained, because every child edits the same three files (the `ContainerGateway` trait,
its composition-root impl, the S3 dispatcher) and each builds on the one before:

- **child-1** (CreateBucket + HeadBucket) first: it defines the bucket record type and the
  container create/head methods.
- **child-2** (ListBuckets + GetBucketLocation) depends on child-1: it extends the same trait and
  impl, decodes child-1's record for `CreationDate`, and its test creates buckets with child-1's
  CreateBucket.
- **child-3** (existence on object verbs) depends on child-1: enforcing existence before a client
  can create a bucket over S3 would make the gateway unusable, and GET/HEAD's `NoSuchBucket`
  answer can reuse child-1's head. It conflicts with child-2 (both edit `dispatch.rs` and the
  server `Gateway`), so they land in different waves.
- **child-4** (DeleteBucket) depends on child-3: the deletion fence's `require_absent` sits beside
  the marker `require` child-3 adds to the object write paths.

Waves: child-1 → child-2 → child-3 → child-4 (child-2 and child-3 could share a wave if they did
not edit the same files; they do).

<!-- pdca:child child-1 -->
# s3: CreateBucket and HeadBucket (511.1)

> Do reads ONLY this file. First of four children of #511, split along the S3 verbs on
> 2026-12-13. **Read first:** ADR-0046 decisions 1, 2, 4 and 6
> (`docs/design/adr/0046-bucket-model-real-namespace.md`). Line numbers are getwyrd/wyrd @
> `origin/main` `6a34d54`; re-locate them on your base.

- **Slug:** s3-create-head-bucket
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** no S3 request can create a bucket or ask whether one exists. `PUT /b` and `HEAD /b`
  fall to the bucket route's catch-all and answer `400 InvalidRequest`
  (`crates/gateway-s3/src/dispatch.rs:150-159`). Nothing in the product writes the `bucket:{name}`
  record (`crates/core/src/metadata.rs:70-76`), yet listing (`crates/server/src/lib.rs:818-830`)
  and multipart Create (`crates/core/src/multipart/create.rs:700-706`) refuse a bucket without
  one — so on a live deployment `aws s3 mb` fails and those verbs can never succeed. Today only
  tests write the record, as raw bytes (`crates/server/tests/s3_list_objects.rs:78-88`).
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_create_head.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3`
  (`crates/server/src/cli/s3_role.rs:437`) over `RedbMetadataStore::in_memory`
  (`crates/metadata-redb/src/lib.rs:159`) with a retained store handle, and signed requests.
  Every answer is checked by **exact status and exact S3 code**:
  - **(A) Create.** `PUT /b` (empty body) on a fresh store → `200`, and the store then holds a
    `bucket:b` record that decodes to name `b` and a creation time. The test reads the record
    through the store handle, not through the gateway.
  - **(B) Create again.** A second `PUT /b` → `409 BucketAlreadyOwnedByYou`, and the record's
    bytes are unchanged (the record is immutable, ADR-0046 decision 2).
  - **(C) Concurrent create.** Two `PUT /b` racing on a fresh store: exactly one `200`, the other
    `409 BucketAlreadyOwnedByYou`, one record.
  - **(D) Names S3 forbids.** `PUT` of a name S3's naming rules refuse (too short, too long,
    uppercase, `_`, IP-address form, leading/trailing `-` or `.`, `..`) → `400 InvalidBucketName`,
    and no record is written.
  - **(E) Location constraint.** A `CreateBucketConfiguration` body whose `LocationConstraint` is
    the configured region → `200`; one naming another region →
    `400 IllegalLocationConstraintException`, no record written; a body that is not that XML →
    `400 MalformedXML`.
  - **(F) Unsupported options are refused, not ignored.** `PUT /b` with
    `x-amz-bucket-object-lock-enabled: true` → `501 NotImplemented`, no record written.
  - **(G) Head.** `HEAD /b` on an existing bucket → `200` with an empty body and an
    `x-amz-bucket-region` header naming the configured region; on an absent bucket → `404` (HEAD
    has no body).
  - **(H) The record is the one listing reads.** After `PUT /b` over S3 (no raw seeding),
    `GET /b?list-type=2` → `200` with an empty listing, not `404 NoSuchBucket`.
- **Falsifiability:** assertion-red, in-process: on the base every `PUT /b` and `HEAD /b` answers
  `400 InvalidRequest` and no record exists, so every leg fails by assertion. The test may import
  only symbols that exist on the base (the server, the store, the signing helpers the existing
  `crates/server/tests/s3_*.rs` files use), so the RED leg never fails by a build error. The C4
  verify gate classifies the new file as an added test in crate `crates/server` (dry-run of
  `engine/scripts/run-verify.sh --classify` on a synthetic patch, 2026-12-13). Record the base
  commit and the RED counts in `build-notes.md`.
- **Invariant to restore:** a bucket exists exactly when its `bucket:{name}` record exists, and
  that record is created once, by one writer, and never changes afterwards (ADR-0046 decisions 1,
  2 and 4: CreateBucket commits under `require_absent`). The answer a client gets for create and
  head is the one the record gives.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** first of the chain 1 → 2, 1 → 3 → 4. Plan-cap override recorded on the
  parent's split proposal (alpha at 6/6, human's call, 2026-12-13).
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** the bucket record type (JSON per the record pattern in `crates/core/src/metadata.rs`,
  holding the name and the creation time and nothing else; encode it as
  `{"name":…,"created_millis":…}`, the shape every existing test seed already writes, e.g.
  `crates/server/tests/s3_list_objects.rs:83-85`, so seeded records decode). Create and head
  methods on `ContainerGateway` in container vocabulary only (`crates/gateway-core/src/lib.rs:444-486`;
  its doc already says they "arrive with their issues, #511", `:444-447`), with defaults that keep
  the S3 crate's own test doubles compiling as `list_container`'s does (`:479-486`). Their
  implementation on the composition-root `Gateway` (`crates/server/src/lib.rs:805-868`). In the
  S3 bucket route (`crates/gateway-s3/src/dispatch.rs:150-159`): PUT → CreateBucket, HEAD →
  HeadBucket, with the S3 naming rules, the location-constraint body and the error mapping above.
  Update the stale `#511` comments this touches (`dispatch.rs:104`, `:152`; `metadata.rs:72`).
  Capability matrix: move the `CreateBucket` and `HeadBucket` rows
  (`crates/validate/src/matrix.rs:331`, `:334-340`) to supported, as #508's children moved theirs,
  and update the exact-row assertions (`crates/validate/tests/capability_matrix.rs:305-333` and
  any row count). Docs: the bucket verbs in `docs/design/architecture/06-runtime-view.md` where the
  S3 surface is listed. / out of scope: ListBuckets and GetBucketLocation (child-2), existence
  checks on object verbs (child-3), DeleteBucket and its fence (child-4), ACL / policy / ownership
  headers beyond refusing object lock, multi-owner `BucketAlreadyExists`.
- **Repro instruction:** on `origin/main`, serve the gateway as the existing
  `crates/server/tests/s3_list_objects.rs` does and send a signed `PUT /b` and `HEAD /b`: both
  `400 InvalidRequest`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_create_head.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites to mirror: the record read in `list_container` (`crates/server/src/lib.rs:818-830`)
  for how the composition root reads the record; the `require_absent` + `CommitOutcome::Conflict`
  pattern of multipart Create's admission (`crates/core/src/multipart/create.rs:676-695`) for the
  create commit; the existing `InvalidBucketName` answer (`crates/gateway-s3/src/dispatch.rs:440-448`)
  for the error shape. S3's naming rules are already written down, test-side, in
  `crates/validate/tests/smoke_loopback.rs:1373` (`s3_allows_bucket_name`) — the gateway must not
  depend on the validate crate, but the two must agree; that file's
  `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (`:3768`) must stay green.
- **Prior-art check (triage cycles):** see the parent brief: no PR implements a bucket verb.
- **Disposition hint:** likely-fix
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# s3: ListBuckets and GetBucketLocation (511.2)

> Do reads ONLY this file. Second of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on child-1 (CreateBucket + HeadBucket). **Read first:** ADR-0046 decision
> 4 (`docs/design/adr/0046-bucket-model-real-namespace.md`). Line numbers are getwyrd/wyrd @
> `origin/main` `6a34d54`; re-locate them on your base.

- **Slug:** s3-list-buckets-location
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** `GET /` (ListBuckets) answers `400 InvalidRequest` (the root path fails the
  object-path guard, `crates/gateway-s3/src/dispatch.rs:162-169`), and `GET /b?location`
  (GetBucketLocation) answers `501 NotImplemented` because `location` is on the subresource
  denylist (`crates/gateway-s3/src/routing.rs:24`). `aws s3 ls` and `aws s3api list-buckets` fail;
  SDKs that look up a bucket's region before use fail.
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_list_location.rs` passes,
  served as child-1's test is (`wyrd_server::cli::serve_s3`, `crates/server/src/cli/s3_role.rs:437`,
  over `RedbMetadataStore::in_memory`), with buckets created by child-1's CreateBucket over S3.
  Exact status and exact S3 code on every answer:
  - **(A) ListBuckets.** With buckets `c`, `a`, `b` created in that order: `GET /` → `200` with a
    `ListAllMyBucketsResult` whose `Buckets` are exactly `a`, `b`, `c` in that order, each with a
    `CreationDate` taken from its record, and an `Owner` element that is the same on every call.
    With no buckets: `200` and an empty `Buckets`.
  - **(B) Only buckets.** Objects and multipart sessions in the store never appear as buckets, and
    a record seeded under a name that only shares a prefix (`a` and `ab`) lists both, once each.
  - **(C) Paging parameters are never silently ignored.** `GET /?max-buckets=1` over three
    buckets either answers one bucket plus a `ContinuationToken` that resumes without loss or
    repetition, or is refused `501 NotImplemented` naming the parameter. Answering all three is a
    failure. The same holds for `continuation-token`.
  - **(D) GetBucketLocation.** `GET /b?location` on an existing bucket → `200` with a
    `LocationConstraint` naming the configured region (rendered empty when the region is
    `us-east-1`, as S3 does); on an absent bucket → `404 NoSuchBucket`.
  - **(E) The other subresources stay refused.** `GET /b?acl`, `?policy`, `?versioning` still
    answer `501 NotImplemented`, never a location document or a listing.
- **Falsifiability:** assertion-red, in-process, on a base carrying child-1: `GET /` answers `400`
  and `GET /b?location` answers `501`, so every leg fails by assertion. The test uses only child-1's
  CreateBucket (on the base) and existing test helpers, never a symbol this child adds, so the RED
  leg is never a build error. The C4 verify gate classifies the new file as an added test in crate
  `crates/server`. Record the base commit, child-1's commit on it and the RED counts in
  `build-notes.md`.
- **Invariant to restore:** the set of buckets a client is told about is exactly the set of
  `bucket:` records (ADR-0046 decision 4: one `scan("bucket:")` plus a deterministic sort, bounded
  by `SCAN_CAP`), and every page a client receives either lets it resume without loss or
  repetition or is refused.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** child-1
- **Conflicts with:** child-3
- **Ordering note:** builds on child-1's trait methods, record type and CreateBucket; shares
  `crates/gateway-s3/src/dispatch.rs` and the server `Gateway` impl with child-3, so the two never
  share a wave. Plan-cap override recorded on the parent's split proposal.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** a list method on `ContainerGateway` in container vocabulary (beside child-1's create
  and head, `crates/gateway-core/src/lib.rs:444-486`) and its composition-root implementation
  (`crates/server/src/lib.rs:805-868`): one scan of the `bucket:` prefix, decoded with child-1's
  record type, sorted by name, complete-or-`Err` under `SCAN_CAP` as `list_container` is
  (`:818-868`). In the S3 crate: route `GET /` to ListBuckets, and `GET /b?location` to
  GetBucketLocation (take `location` off the denylist for GET on the bucket route only — it must
  still refuse on object paths and on other methods); the two XML documents. Capability matrix:
  move the `ListBuckets` and `GetBucketLocation` rows (`crates/validate/src/matrix.rs:326-330`,
  `:333`) to supported and update the exact-row assertions
  (`crates/validate/tests/capability_matrix.rs:305-333`). / out of scope: CreateBucket / HeadBucket
  (child-1), existence on object verbs (child-3), DeleteBucket (child-4), a paging contract on the
  seam (ADR-0046's second [OPEN] item, #507/#262), the `bucket-region` and `prefix` ListBuckets
  filters unless they fall out at no cost.
- **Repro instruction:** on a base with child-1, `GET /` → `400 InvalidRequest`;
  `GET /b?location` → `501 NotImplemented`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_list_location.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsite: `list_container` (`crates/server/src/lib.rs:818-868`) for the scan, decode and sort at
  the composition root; the listing handler's `NoSuchBucket` answer
  (`crates/gateway-s3/src/listing.rs:310-319`) for the absent-bucket shape.
- **Prior-art check (triage cycles):** see the parent brief: no PR implements a bucket verb.
- **Disposition hint:** likely-fix
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
# s3: object verbs answer NoSuchBucket for an absent bucket (511.3)

> Do reads ONLY this file. Third of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on child-1 (CreateBucket + HeadBucket). **Read first:** ADR-0046 decisions
> 2, 4 and 6 (`docs/design/adr/0046-bucket-model-real-namespace.md`). Line numbers are
> getwyrd/wyrd @ `origin/main` `6a34d54`; re-locate them on your base.

- **Slug:** s3-object-verbs-bucket-existence
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** the object verbs ignore the bucket record. `PUT /nobucket/k` succeeds and creates
  an object in a bucket that does not exist (the commit, `crates/server/src/lib.rs:341-366`,
  carries no bucket precondition); `GET`/`HEAD /nobucket/k` answer `404 NoSuchKey`
  (`crates/gateway-s3/src/object.rs:86`, `:390-396`) instead of `NoSuchBucket`; `DELETE
  /nobucket/k` answers `204`. ADR-0046 decision 4 makes all of these `NoSuchBucket`.
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_existence.rs` passes, served
  in-process as child-1's test is, with buckets created by child-1's CreateBucket. Exact status
  and exact S3 code on every answer:
  - **(A) Absent bucket.** For a bucket that was never created: `PUT /nb/k` → `404 NoSuchBucket`
    and nothing is written (no dirent, no inode, no committed object under `nb/k`, read through
    the store handle); `GET /nb/k`, a ranged GET and `HEAD /nb/k` → `404 NoSuchBucket` (HEAD with
    no body); `DELETE /nb/k` → `404 NoSuchBucket`; `POST /nb?delete` naming keys → `404
    NoSuchBucket`.
  - **(B) Existing bucket, unchanged behaviour.** In a created bucket: PUT → `200`, GET/HEAD of an
    absent key → `404 NoSuchKey`, DELETE of an absent key → `204`, PUT/GET/DELETE round-trip.
  - **(C) The precondition is on the commit, not only a read before it.** The record vanishing
    between the gateway's check and its commit (the test removes `bucket:b` through the store
    handle at that point — a store wrapper that runs a hook before the write commit, as the
    existing fault-wrapper tests do) makes the PUT answer `NoSuchBucket` and commit nothing. A
    check-then-write with no precondition on the commit fails this leg.
  - **(D) Every existing suite still passes,** migrated: HTTP-level tests that write objects
    without a bucket record create one (through CreateBucket or a raw seed), and no assertion is
    weakened.
- **Falsifiability:** assertion-red, in-process, on a base carrying child-1: on the base PUT into an
  absent bucket answers `200`, GET/HEAD answer `NoSuchKey`, DELETE `204`, so (A) and (C) fail by
  assertion. The test uses only child-1's CreateBucket and existing helpers, never a symbol this
  child adds. The C4 verify gate classifies the new file as an added test in crate `crates/server`.
  Record the base commit, child-1's commit on it, and the RED counts in `build-notes.md`.
- **Invariant to restore:** no object exists, or is ever written or deleted, under a bucket whose
  record is absent: every committing object write and delete carries `require` on the exact
  marker bytes in its own commit, and every read names a missing bucket as missing (ADR-0046
  decision 4, with decision 2's immutability making the exact-bytes precondition sound).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** child-1
- **Conflicts with:** child-2
- **Ordering note:** after child-1, because enforcing existence before a client can create a bucket
  over S3 would make the gateway unusable; shares `crates/gateway-s3/src/dispatch.rs` and the server
  `Gateway` with child-2. child-4 builds on this child's precondition site. Plan-cap override
  recorded on the parent's split proposal.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** the S3 object verbs reached through the `ObjectGateway` seam — streaming PUT, GET
  (whole and ranged), HEAD, DeleteObject, and the per-key deletes of bulk `POST ?delete`
  (`crates/gateway-s3/src/bulk_delete.rs:254`) — honour the bucket record as the invariant says.
  How the bucket reaches the commit is Do's call, under one constraint: `ObjectGateway` stays free
  of S3 vocabulary (ADR-0046 decision 6). The flat `{bucket}/{key}` encoding is already a
  composition-root detail (`list_container` builds its scan prefix from it,
  `crates/server/src/lib.rs:836`). **One bucket precondition, not a second copy:** the object
  write and delete commits take their bucket precondition from the same composition multipart
  Create uses — move `require_bucket` out of `crates/core/src/multipart/create.rs:700-706` to
  where both callers reach it, keeping its `// deferred: #511` marker on the moved helper — so
  child-4 adds the deletion fence in exactly one place. **Test migration without more copies:**
  migrate the existing HTTP-level tests that write objects without a record (in
  `crates/server/tests`, `crates/gateway-s3/src/tests*`, `crates/validate/tests`; `crates/dst`
  does not reach the S3 surface) by creating the bucket through child-1's CreateBucket over HTTP,
  never by adding another raw `bucket:{name}` writer. Where a migrated file already carries one of
  the eleven existing raw seed helpers (e.g. `crates/server/tests/s3_list_objects.rs:78-88`, the
  `s3_multipart_*.rs` files, `crates/validate/tests/smoke_loopback.rs:186-190`), replace it with
  CreateBucket where the file serves the gateway over HTTP; keep it only where the store is seeded
  before the gateway exists, and say which in `build-notes.md`. Never weaken an assertion. Do not
  add a new shared test helper crate-wide: a new test file importing a helper this patch adds would
  fail to build on the base and turn the RED leg into a build error. Capability matrix rows only if
  an object row's cited answer changes. / out of scope:
  the deletion fence and DeleteBucket (child-4); multipart verb behaviour (they already pin the
  record; only the helper moves); the inherent buffered `Gateway::put_object`
  (`crates/server/src/lib.rs:284`, used by the CLI demo and tests, not by the S3 front door) and
  the CLI's non-S3 cluster put; backfilling markers on existing deployments (ADR-0046: dev clusters
  backfill or reset).
- **Repro instruction:** on a base with child-1, serve the gateway with no bucket created and send
  `PUT /nb/k` (answers `200`), then `GET /nb/k` (`200`, the object exists in a bucket that does
  not), `GET /nb2/k` (`404 NoSuchKey`, expected `NoSuchBucket`).
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_existence.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsite for the precondition: multipart Create's `require_bucket`
  (`crates/core/src/multipart/create.rs:700-706`) — `require` on the exact marker bytes read,
  added to the same batch as the write. Peer for the existence read: `list_container`
  (`crates/server/src/lib.rs:818-830`).
- **Prior-art check (triage cycles):** see the parent brief.
- **Disposition hint:** likely-fix
<!-- pdca:end child-3 -->

<!-- pdca:child child-4 -->
# s3: DeleteBucket, behind a deletion fence every bucket write honours (511.4)

> Do reads ONLY this file. Last of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on child-3 (object verbs require the bucket record). **Read first:**
> ADR-0046 decisions 2, 4 and 5 and its first [OPEN] item
> (`docs/design/adr/0046-bucket-model-real-namespace.md`), and the #1008 follow-up on #511
> (multipart Complete's flip pins the bucket by hand). Line numbers are getwyrd/wyrd @ `origin/main`
> `6a34d54`; re-locate them on your base.

- **Slug:** s3-delete-bucket-fence
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** `DELETE /b` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:150-159`),
  so `aws s3 rb` fails, and no deletion fence exists: multipart Create records the gap with a
  `// deferred: #511` marker (`crates/core/src/multipart/create.rs:700-706`), and Complete's flip
  pins the bucket record by hand (`crates/core/src/multipart/complete.rs:1924-1926`) with nothing
  that would stop it in a bucket being deleted. A delete built as scan-then-commit would strand an
  object written between the emptiness scan and the marker delete (ADR-0046 decision 5).
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_delete.rs` passes, served
  in-process as child-1's test is. Exact status and exact S3 code on every answer:
  - **(A) Empty bucket.** `DELETE /b` on an empty bucket → `204`; afterwards `HEAD /b` → `404`,
    `PUT /b/k` → `404 NoSuchBucket`, and the store holds neither the record nor any fence key.
    The bucket can then be created again.
  - **(B) Not empty.** With one object in `b`: `DELETE /b` → `409 BucketNotEmpty`; the record is
    unchanged, no fence remains, and `PUT /b/k2` then succeeds. The same with an `Open` multipart
    session in `b` and no object: `409 BucketNotEmpty`.
  - **(C) Absent.** `DELETE /nb` → `404 NoSuchBucket`.
  - **(D) No write slips into a bucket being deleted.** With the delete paused after it holds the
    fence and before it removes the record (a store wrapper hook, as in child-3's test): an object
    PUT, a DeleteObject, a multipart Create and a multipart Complete of a session opened before the
    delete, all in `b`, each answer `404 NoSuchBucket` and commit nothing. Resumed, the delete
    answers what (A) or (B) says for what `b` held when it checked emptiness — `204` when empty,
    `409 BucketNotEmpty` (fence released) when it held the session or an object — and after a
    `409` the same writes succeed. The multipart legs serve the gateway with
    `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` (`crates/gateway-s3/src/lib.rs:148`), every start in
    the file under one file-local lock held across `set_var` and the start, as the existing
    `crates/server/tests/s3_multipart_*.rs` files do.
  - **(E) Exclusive and recoverable.** Two concurrent `DELETE /b`: at most one removes the bucket,
    the other gets a defined S3 answer (`409 OperationAborted` or `404 NoSuchBucket`) and never
    removes a fence it does not hold. A fence left by a delete that stopped part-way (the test
    plants the fence bytes, or stops a delete after acquiring) is taken over by a later `DELETE /b`,
    which completes; the stale attempt's later steps then fail their precondition.
- **Falsifiability:** assertion-red, in-process, on a base carrying child-3: `DELETE /b` answers
  `400`, so (A)–(C) fail by assertion; (D)'s multipart legs fail because no fence exists for the
  writes to honour. The test drives the race with a wrapper over the store on the base's public
  `MetadataStore` trait, never a symbol this child adds, so RED is never a build error. The C4
  verify gate classifies the new file as an added test in crate `crates/server`. Record the base
  commit, child-3's commit on it, and the RED counts in `build-notes.md`.
- **Invariant to restore:** once a delete holds a bucket, no object or upload can be published or
  removed in it until that delete releases it; only the holder of the fence can remove the bucket
  or release the fence; the bucket record itself never changes (ADR-0046 decisions 2 and 5). Every
  write that pins the bucket record carries the fence's absence in its own commit, so the
  property holds over every writer, not over one module.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** child-3
- **Ordering note:** last of the chain: the fence precondition sits beside the marker `require`
  child-3 adds to the object write paths. Plan-cap override recorded on the parent's split proposal.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** DeleteBucket over the container seam (a delete method beside child-1's, in container
  vocabulary) and its composition-root implementation, settling ADR-0046's first [OPEN] item:
  decision 5's token-fenced two-phase delete under a separate fence key, or an equivalent that
  keeps the marker immutable and the write-fence interaction. Every write that pins the bucket
  record — object PUT and DeleteObject (child-3's precondition site), multipart Create
  (`require_bucket`, which child-3 moved out of `crates/core/src/multipart/create.rs:700-706`; remove its `// deferred: #511` marker) and
  multipart Complete's flip (`crates/core/src/multipart/complete.rs:1924-1926`; the lost-flip
  re-read near `:1752-1760` must read a fenced bucket as lost) — also requires the fence absent.
  A bucket is empty only with no object and no live (`Open` or `Completing`) multipart session
  naming it. The S3 route: `DELETE /b` → DeleteBucket. Record the chosen mechanism in ADR-0046's
  [OPEN] item (mark it resolved, naming this issue). Capability matrix: move the `DeleteBucket`
  row (`crates/validate/src/matrix.rs:332`) to supported and update the exact-row assertions; keep
  `crates/validate/tests/smoke_loopback.rs`'s `d_delete_bucket_answered_2xx_…` green. / out of
  scope: CreateBucket/HeadBucket/ListBuckets/GetBucketLocation (children 1–2); deleting a non-empty
  bucket's contents (S3 does not); the custodian's handling of sessions left in a deleted bucket
  (none can exist under the emptiness rule above).
- **Repro instruction:** on a base with child-3, `PUT /b` then `DELETE /b` → `400 InvalidRequest`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_delete.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites: `require_bucket` (`crates/core/src/multipart/create.rs:700-706`) is the one place
  multipart Create composes the bucket precondition — add the fence there, and route Complete's
  hand-written pin (`complete.rs:1924-1926`) through the same composition rather than a second
  copy. After child-3 the helper has moved out of `multipart/create.rs` and the object paths call
  it too, so the fence lands once and covers all three callers. Multipart's fenced, token-checked session protocol (the `require(mpu:<id> == the fence's
  bytes)` steps in `crates/core/src/multipart/complete.rs`, table at `:15-30`) is the in-tree
  pattern for "every later step preconditions on the exact fence bytes".
- **Prior-art check (triage cycles):** see the parent brief.
- **Disposition hint:** likely-fix
<!-- pdca:end child-4 -->
