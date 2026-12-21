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
  Every bucket the positive legs create has a name S3's rules allow (3–63 bytes; the test uses
  `photos` below, and other valid names where a leg needs more than one). Every answer is checked
  by **exact status and exact S3 code** (HEAD: status and an empty body, since HEAD has none):
  - **(A) Create.** `PUT /photos` (empty body) on a fresh store → `200`, and the store then holds
    a `bucket:photos` record that decodes to name `photos` and a creation time. The test reads the
    record through the store handle, not through the gateway.
  - **(B) Create again.** A second `PUT /photos` → `409 BucketAlreadyOwnedByYou`, and the
    record's bytes are unchanged (the record is immutable, ADR-0046 decision 2).
  - **(C) Concurrent create, with the overlap forced.** Two `PUT /photos` on a fresh store, served
    over a store wrapper (on the base's public `MetadataStore` trait) that holds each create's
    commit until **both** creates have read the absent record, then releases them together. Exactly
    one `200`, the other `409 BucketAlreadyOwnedByYou`, one record, and the winner's bytes are the
    record. A create that reads the record and then writes it without `require_absent` in the same
    commit answers `200` twice under this wrapper and fails the leg. Do demonstrates that red once
    (drop the `require_absent` from the create's batch, see (C) fail, restore it) and records it in
    `build-notes.md`; the patch ships without the negation.
  - **(D) Names S3 forbids.** `PUT` of a name S3's naming rules refuse (too short, e.g. `ab`; too
    long; uppercase; `_`; IP-address form; leading/trailing `-` or `.`; `..`) →
    `400 InvalidBucketName`, and no record is written.
  - **(E) Location constraint.** A `CreateBucketConfiguration` body whose `LocationConstraint` is
    the configured region → `200`; one naming another region →
    `400 IllegalLocationConstraintException`, no record written; a body that is not that XML →
    `400 MalformedXML`.
  - **(F) Unsupported options are refused, not ignored.** `PUT /photos` with
    `x-amz-bucket-object-lock-enabled: true` → `501 NotImplemented`, no record written.
  - **(G) Head.** `HEAD /photos` on an existing bucket → `200` with an empty body and an
    `x-amz-bucket-region` header naming the configured region; on an absent bucket → `404` with an
    empty body.
  - **(H) The record is the one listing reads.** After `PUT /photos` over S3 (no raw seeding),
    `GET /photos?list-type=2` → `200` with an empty listing, not `404 NoSuchBucket`.
  - **(I) The validator follows the gateway, by the #508 precedent.** `cargo xtask ci` is green
    with the `CreateBucket` and `HeadBucket` rows at `supported, not checked (#735)` and every
    validate test that pinned today's refusal migrated to the gateway's new answer (Scope lists
    them). No assertion is weakened; the refused-name coverage the retired smoke probe gave moves
    to (D).
- **Falsifiability:** assertion-red, in-process: on the base every `PUT /{bucket}` and
  `HEAD /{bucket}` answers `400 InvalidRequest` and no record exists, so legs (A)–(H) fail by
  assertion ((D)'s cases fail too: the base answers `InvalidRequest`, not `InvalidBucketName`). The
  red that matters most beyond the base, the missing `require_absent`, is (C)'s forced overlap and
  its demonstrated negation above: without the forced overlap redb serialises the two creates and
  a check-then-put passes, which is why the wrapper is part of the criterion. The test may import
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
  parent's split proposal (alpha at 6/6, human's call, 2026-12-13). DST follow-up of #511 (owner
  of the deferred seeded Tier-0 DST in Scope): #1226.
- **Surfaces:** data
- **Difficulty:** high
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
  **Capability matrix and validator tests, by the #508 precedent** (commit `f69e011`, #668, which
  moved its rows to `Row::not_checked(…, 750, …)`): move the `CreateBucket` and `HeadBucket` rows
  (`crates/validate/src/matrix.rs:331`, `:334-340`) to `Row::not_checked(Op::…, 735, …)` —
  `supported, not checked (#735)`, #735 being the open wyrd-validate umbrella that owns checking
  them; **not** `Row::required`, which smoke would then have to prove and cannot, since it only
  probes `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`). Then migrate what pinned the
  old refusal: the exact-row assertions (`crates/validate/tests/capability_matrix.rs:282-333`, the
  `served` pattern #668 added there); the row-state comment in
  `crates/validate/src/smoke/sim.rs:1113-1130` (its assertion already admits `SupportedNotChecked`);
  the `CreateBucket` and `HeadBucket` cases of the probe-answer table in
  `crates/validate/tests/s3_client_smoke_verbs.rs` (`:1168-1176`, `:1189-1196`, and any listing of
  rows near `:1216-1220`, `:5222-5243`) to the gateway's new answer; and the
  `crates/validate/tests/smoke_loopback.rs` tests that need smoke to *send* the `CreateBucket`
  probe, which it no longer will: `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name`
  (`:3767-3770`) and
  `d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
  (`:3944` onward), plus any other test whose run now skips that probe. Retire each such test (the
  operation is no longer unsupported, so "2xx is unexpected support" no longer describes a fault);
  do not rewrite it to pass vacuously, and keep `s3_allows_bucket_name` (`:1373`) if anything still
  uses it. `d_delete_bucket_answered_2xx_…` (`:3772-3775`) keeps its probe until #1224 and stays
  green. List every retired or migrated test in `build-notes.md`. Do **not** add a new
  smoke check for the bucket verbs (that is #735's). Docs: the bucket verbs in
  `docs/design/architecture/06-runtime-view.md` where the S3 surface is listed.
  **Deferred (marker required):** seeded Tier-0 DST of the create's `require_absent` race
  (`AGENTS.md:203-205`, *Test fidelity*). The composition root that commits it (`crates/server`)
  is not a `crates/dst` dependency, so this slice covers the race with (C)'s Tokio forced overlap
  only. Owner: #1226. Put
  `// deferred: #1226 — seeded Tier-0 DST of the bucket create race` at the create
  commit.
  / out of scope: ListBuckets and GetBucketLocation (#1222), existence
  checks on object verbs (#1223), DeleteBucket and its fence (#1224), ACL / policy / ownership
  headers beyond refusing object lock, multi-owner `BucketAlreadyExists`.
- **Repro instruction:** on `origin/main`, serve the gateway as the existing
  `crates/server/tests/s3_list_objects.rs` does and send a signed `PUT /photos` and
  `HEAD /photos`: both `400 InvalidRequest`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_create_head.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites to mirror: the record read in `list_container` (`crates/server/src/lib.rs:818-830`)
  for how the composition root reads the record; the `require_absent` + `CommitOutcome::Conflict`
  pattern of multipart Create's admission (`crates/core/src/multipart/create.rs:676-695`) for the
  create commit; the existing `InvalidBucketName` answer (`crates/gateway-s3/src/dispatch.rs:440-448`)
  for the error shape. S3's naming rules are already written down, test-side, in
  `crates/validate/tests/smoke_loopback.rs:1373` (`s3_allows_bucket_name`) — the gateway must not
  depend on the validate crate, but the two must agree. For (C)'s forced overlap, mirror the
  commit-holding wrapper `Barrier` (`crates/core/tests/multipart_create.rs:488-520`) and the
  server-side store wrapper `Watched` (`crates/server/tests/s3_multipart_sessions.rs:352`);
  `serve_s3` is generic over the store (`crates/server/src/cli/s3_role.rs:437-447`), so the wrapper
  goes in where the in-memory store does.
- **Prior-art check (triage cycles):** see the parent brief: no PR implements a bucket verb.
- **Disposition hint:** likely-fix

Plan-review response: all three findings accepted and the brief revised (2026-12-13). (1) The
positive legs now use `photos`, a name S3 allows; `ab` is the too-short case in (D). (2) (C) now
forces the overlap with a commit-holding store wrapper and requires a demonstrated red with
`require_absent` dropped; the seeded Tier-0 DST the rubric asks for is deferred with a marker to #1226. (3) The rows go to `supported, not checked (#735)` by the #508 precedent,
and Scope now names every validate test that pinned the refusal, with the `CreateBucket`-probe
smoke tests retired rather than kept green — they test "an unsupported verb answered 2xx", which
stops being a fault once the verb is supported. Difficulty raised to high for the added reach into
the validate crate.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Normalize the valid EU location alias before comparing regions—an eu-west-1 deployment rejects a request naming its own region through that alias, despite the record-creation mechanism fixing the original cause (crates/gateway-s3/src/bucket.rs:201; review-region.log:10).; T5 Judgment — Repair the regression oracle: unordered counter publication can falsely fail the forced-overlap test, while incomplete HTTP framing checks can falsely pass truncated responses (crates/server/tests/s3_bucket_create_head.rs:136; crates/server/tests/s3_bucket_create_head.rs:425).; `crates/gateway-s3/src/dispatch.rs:153-168`: an S3 bucket-config PUT the denylist doesn't name creates the bucket and answers 200. The comment at `:155-156` says "a query this route serves no operation for was refused by the classifier above". That's wrong. `classify_query` only refuses the read-side denylist at `crates/gateway-s3/src/routing.rs:15-55`, and every other query key falls through to `create_bucket`. **Concrete failing case (reproduced):** on a fresh store, `PUT /photos?metadataJournalTable` (S3's UpdateBucketMetadataJournalTableConfiguration) → `200`, and `bucket:photos` is written. `?metadataInventoryTable` and `?abac` behave the same. Denylisted keys (`?acl`, `?versioning`) correctly get `501` and no record. So the client thinks its configuration call succeeded, but what actually happened is a bucket was created that it never asked for. That is the rubric's *Absent or unsupported entries* class: silent success. Fix: the PUT arm is a write, so check the query against an allowlist, not the denylist. Refuse any key except the benign ones SDKs add (`x-id`) with `501 NotImplemented`. Correct the comment, and add a leg (`PUT /photos?metadataJournalTable` → 501, no record).; `crates/gateway-s3/src/multipart.rs:578` and `:582-589`: no test runs the shared body reader's changed arms. The diff-cov log marks both MISS. CreateBucket is the first caller of `read_intact_body` that actually parses the bytes it returns. Before this patch the `aws-chunked` arm threw the decoded content away; now it collects and returns it, and that new collection code has never run. No test covers a CreateBucket sent with `x-amz-content-sha256: UNSIGNED-PAYLOAD` (what SDKs send when they skip payload signing over HTTPS) or as `aws-chunked`, carrying a `CreateBucketConfiguration`. A bug that returned the still-framed bytes would answer `MalformedXML` and nothing would notice. Add one leg per payload mode, with an other-region constraint expecting `400 IllegalLocationConstraintException`. That proves the de-framed bytes were the ones parsed.; `crates/server/tests/s3_bucket_create_head.rs:652`, `:659`, `:663`: the three "HEAD has no body" assertions can never fail. The HTTP layer never sends a body on a HEAD response, so the test's parser always sees an empty one. Probe result: `HEAD /photos?acl` → `501` with `content-length: 205` (an XML error document), yet `body_len=0`. So leg (G) can't tell the brief's empty 404 apart from a 404 that carries an S3 error document, which is exactly what the base answered. Assert on the `content-length` header instead. The fixed 200 and 404 send `content-length: 0`, so that assertion would be real.; `crates/core/src/metadata.rs:85-87`: the doc comment overclaims round-trip identity. It says "a record that decodes re-encodes to the same bytes", and `:80-82` ties that to `WriteBatch::require` preconditions. `deny_unknown_fields` does not deliver it. serde accepts any field order and any whitespace, so `{"created_millis":1,"name":"photos"}` and `{ "name": "photos", "created_millis": 1 }` both decode and re-encode to different bytes. The test at `crates/core/src/metadata/tests.rs:81` only covers the canonical form. If a later object write (#1223) trusts this comment and requires `encode(&decoded)` rather than the bytes it read, then a hand-seeded or restored record would make every write to that bucket conflict, permanently. This is the rubric's *Serialization identity* class. Reword the comment: a precondition must name the bytes as read, and re-encoding gives the same bytes only for this encoder's own output.; `crates/gateway-s3/src/bucket.rs:75`: a well-formed body with an option the gateway doesn't support gets the wrong error code. `UNSUPPORTED_CONFIG_FIELDS` lists only `Location` and `Bucket`, but S3's `CreateBucketConfiguration` also has `<Tags>`. A well-formed `<CreateBucketConfiguration><LocationConstraint>us-east-1</LocationConstraint><Tags>…</Tags></CreateBucketConfiguration>` gets `400 MalformedXML` (reproduced). The request is still refused, so nothing is silently accepted. But `ConfigError::Unsupported`'s own doc (`:67-69`) says a well-formed option this gateway doesn't implement should get `501`, naming the option. Low; it's a one-word fix.; `crates/server/tests/s3_bucket_create_head.rs:136`: The overlap barrier can publish its read count out of order. One worker can increment to 1 and release the mutex, another increment to 2 and publish 2, then the first publish 1. Its subsequent commit waits for a count that will never increase again, times out, and marks `overlap_forced` false despite both reads having observed absence. Publish while holding the counter's mutex, or make the watch update monotonic, so the concurrency regression test cannot fail because of its own race.; `crates/server/tests/s3_bucket_create_head.rs:425` and `crates/server/tests/s3_bucket_create_head.rs:433`: The new response parser accepts incomplete HTTP responses: it stops at the zero chunk without checking the terminal CRLF, skips data-chunk delimiters without validating them, and never checks `Content-Length`. A truncated response containing the expected S3 code, or a prematurely closed successful response, can therefore satisfy the assertions. Share/adapt the stricter parser already in `crates/server/tests/s3_multipart_sessions.rs:700`, preserving its HEAD handling and complete-framing checks.; Missing CreateBucket body-admission abuse coverage (`crates/gateway-s3/src/bucket.rs:194`, `crates/server/tests/s3_bucket_create_head.rs:593`; threat model §14.4 Gateway/Tampering and §14.6 Abuse-case tests). The new tests send correctly signed, completely framed bodies; their malformed-XML cases do not assert that failed payload verification, transport truncation or the 4,096-byte cap prevents bucket creation. Existing shared-helper coverage exercises multipart Create/Abort only (`crates/server/tests/s3_multipart_sessions.rs:1599`). Add CreateBucket regression cases asserting refusal and an absent bucket record for each of those body failures. The implementation currently checks before committing, but these tests would catch that ordering or the new route’s verification being bypassed.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Reject the reserved `-an` suffix and add a no-record regression—`photos-an` currently creates successfully, violating the promised S3 naming contract (`crates/gateway-s3/src/bucket.rs:71`, `review-probes.log:4`).; `crates/gateway-s3/src/bucket.rs:290` and `crates/server/src/lib.rs:822-824`. No test covers the create commit's error path (`gate-logs/C4-diff-cov.log`, MISS on `bucket.rs:290`). The doc comment claims that an unknown commit outcome (`CommitUnknownResult`) "propagates as the error it is" and is never reported as `Created` or `AlreadyExists` (the rubric's *Transactions* class). Today that is a plain `?`. But a refactor that maps `Err` to `AlreadyExists` (a `409`, which tells the client "nothing happened") would pass every leg.; `crates/gateway-s3/src/bucket.rs:71`: The new bucket-name validator omits the reserved `-an` suffix identified in the frozen T4 evidence (`gate-logs/T4-batch-review.log`). Consequently, a name such as `photos-an` passes validation and can be created with `200`, despite belonging to the reserved account-regional namespace. Add the suffix rejection, keep the test-side naming rules aligned, and cover `400 InvalidBucketName` with no bucket record written.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Enforce the default region when location is omitted — an eu-west-1 endpoint currently creates a record for both an empty body and a configuration with no constraint, silently accepting a different region from S3's default; `crates/gateway-s3/src/bucket.rs:264`, `reviewer-region.log:5`.; T5 Judgment — Reject nonempty malformed XML before admission — Unicode trim currently treats XML-forbidden whitespace as an absent body, so the malformed-body promise is not upheld; add a regression asserting refusal and no record; `crates/gateway-s3/src/bucket.rs:118`, `gate-logs/T4-batch-review.log:13`.; `crates/gateway-s3/src/bucket.rs:118` **and** `:129`: a body that is not XML creates a bucket. Rust's `str::trim()` strips every Unicode whitespace character, but XML whitespace is only space, tab, CR and LF. **Reproduced end to end:** `PUT /photos` whose body is one U+00A0 (no-break space) answers `200` and writes `bucket:…`, while the body `hello` answers `400 MalformedXML`. A unit probe of `location_constraint` gives `Ok(None)` for bodies of U+000B, U+0085, U+00A0 and U+2028. T4 named only `:118`, but the same `trim()` guards text children at `:129`: `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>` also gives `Ok(None)`, and the comment there says non-whitespace text is malformed. Fixing only `:118` leaves this second case open. Fix: test for XML whitespace (`' ' | '\t' | '\r' | '\n'`) at both sites. Add a leg: an NBSP-only body → `400 MalformedXML`, no record.; `crates/gateway-s3/src/bucket.rs:118`: The empty-body shortcut uses Unicode-wide `trim()`, so some nonempty bodies containing characters forbidden by XML bypass XML parsing and reach bucket creation. This contradicts the promised `400 MalformedXML` refusal and no-write behavior. Restrict the shortcut to the intended empty-body policy and validate all other input. Add a regression asserting `MalformedXML` and no bucket record. The frozen T4 finding is confirmed by this control flow.; `crates/gateway-s3/src/bucket.rs:264`: `Ok(None)` skips the region comparison entirely, so an empty body or configuration omitting `LocationConstraint` creates successfully on a non-default regional endpoint. The S3 omission rule documented in the frozen T4 evidence defaults to `us-east-1`; this currently behaves differently from an empty `LocationConstraint`, which the parser normalizes to that region. Normalize omission before comparing with the configured region, and cover both omitted forms on a non-default endpoint with `400 IllegalLocationConstraintException` and no record written.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Record the disposition of the frozen ownership-header findings or explicitly reopen scope — the batch review remains red, while the brief excludes those headers and the rubric requires out-of-scope findings to leave this PR (`gate-logs/T4-batch-review.log:13`, `brief.md:120`, `AGENTS.md:219`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T5 Judgment — Refuse the unsupported account-regional namespace before admission and add a no-record regression — silently ignoring the selector currently creates an ordinary bucket while claiming success (`crates/gateway-s3/src/bucket.rs:248`, `crates/gateway-s3/src/bucket.rs:311`, `reviewer-probes.log:9`).; `crates/gateway-s3/src/bucket.rs:248-274`: CreateBucket refuses Object Lock (`x-amz-bucket-object-lock-enabled`) but never reads `x-amz-bucket-namespace`, so asking for an account-regional bucket silently creates an ordinary one. **Reproduced in-process** (scratch copy of the new test, same `serve_s3` + redb harness): `PUT /nsprobe` with `x-amz-bucket-namespace: account-regional` → `200`, and `bucket:nsprobe` is written. This is the T4 gate's finding (`gate-logs/T4-batch-review.log`, `bucket.rs:248`), and it is real. The `#513` deferral at `:267-274` covers only ACL, grant and object-ownership headers, so it does not settle this one. The rubric's *Absent or unsupported entries* class and brief leg (F) ("unsupported options are refused, not ignored") both apply. The `-an` name refusal (`:89-96`) already blocks the well-formed account-regional request, so the only way through is the header plus an ordinary name, which AWS itself refuses. Fix: next to the Object Lock check, answer `501 NotImplemented` (no record) whenever the header asks for anything but the default global namespace. Add a leg to `f_unsupported_options_are_refused_not_ignored` that asserts `501` and `assert_no_record`.; `crates/gateway-s3/src/bucket.rs:248`: CreateBucket checks Object Lock but never checks `x-amz-bucket-namespace`. An otherwise valid create requesting `account-regional` reaches `create_container` and creates an ordinary bucket, silently ignoring the requested namespace. This confirms the duplicated namespace finding in the frozen `gate-logs/T4-batch-review.log`; the ACL/ownership deferral does not cover it. Refuse unsupported namespace selections before committing and add a regression asserting the refusal and absence of a bucket record.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
