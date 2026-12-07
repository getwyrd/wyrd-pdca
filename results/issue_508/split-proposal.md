<!-- pdca:split-proposal v1 -->
# Split proposal — issue 508

> **Intake-cap override (wyrd-pdca-P1).** Granted by the human (Eduard Ralph) in this session on
> 2026-10-30 for #508, #625, #633, #658 and #659. It covers **this split of #508 only** among
> those ids' proposals; it is no licence for any other alpha brief. The script, run by the
> splitter on 2026-10-30 before drafting:
>
> ```
> $ scripts/plan-cap --track alpha --need 4
> planned 7/6 (cap, track alpha) — room for 0, need 4: Plan intake closed
>   PLANNED            6  508 625 633 658 659 927
>   BUILT              1  654
>   other tracks (their own room): blackbox 4
>   rule wyrd-pdca-P1 (docs/INTEGRATION.md §11): no new brief in track alpha, no `pdca split --accept`, no split or reslicing proposal until its sign-offs make room.
> ```
>
> Accepting takes #508 out of the count (it closes as `split`) and adds four children, so alpha
> lands at **10/6** while they are open (more if the parallel splits of #625, #633, #658 and #659
> are accepted too). Every child but child-1 is blocked by #659 anyway, so three of the four
> add count without adding work in flight.
>
> **Four children, not three, and no new tracker issues.** The tracker already holds this split:
> getwyrd/wyrd #667–#670 are open sub-issues of #508 (the 2026-07-31 re-slicing), and the code
> on `main` names them as the owners of the six verb bodies (`crates/server/src/lib.rs:816`,
> `:835`, `:849`, `:862`, `:875`, `:883` at `376b106`: "#668 / #669 / #670 replaces this body").
> This proposal is the brief's HOLD answered the way Plan recommended: **#508 becomes the
> coordinating parent, and its legs move into #667–#670.** Accept it with the existing ids, in
> child order:
>
> ```
> pdca split 508 --accept --ids 667,668,669,670
> ```
>
> **Never a bare `pdca split 508 --accept`:** without `--ids` it files four NEW sub-issues of
> #508, which would duplicate #667–#670 on a tracker that cannot withdraw them.

## Why this slice is oversized

The re-planned brief is the S3 wire surface only, and it is still about twice the 100 KB
backstop. The seventh attempt's patch (`iteration-v7/patch.diff`, 714 KB) put these files on the
wire side: `crates/gateway-s3/src/lib.rs` 66 KB, `crates/server/src/lib.rs` 29 KB,
`crates/server/src/multipart.rs` 52 KB (part of that is orchestration now in #894, #895, #927,
#658, #659), the wire test 81 KB, architecture docs 11 KB. The first attempt, the thinnest
version of all six verbs, was already 75 KB of wire code and tests, and it had none of the
routing guards, gates or in-doubt handling the brief now requires. With those, and with the
brief's exhaustive answer-table and routing legs, the slice comes to roughly **200–230 KB**.
The salvaged harness alone (`results/issue_508/s3_multipart_upload.rs:1-389`, about 15 KB) is
copied into every test file that drives the gateway.

It is four outcomes, and the seven sign-offs show where each one's findings landed:

1. **Routing: no multipart spelling reaches the wrong handler.** This is a live defect on
   `main` today, with no verb involved: the object route matches the denylist on **raw** keys
   (`crates/gateway-s3/src/lib.rs:1842`, `unsupported_subresource` `:466`), so
   `PUT /b/k?part%4Eumber=1` answers 200 and overwrites the object. The routing findings are the
   biggest group in the history: v1's four destructive fall-throughs and the malformed DELETE;
   v5's double percent-decoding; v7's `GET ?partNumber` regression (a valid part-ranged GET
   turned into a 400); the v7 batch's `+1` part number (three passes), `GET /bucket?uploadId`
   falling through to ListObjects (two passes) and first-wins duplicate parameters; and the plan
   review's bulk-delete selector and `/b%2Fa/k` bucket alias. None of these needs a protocol
   function, so this child can be built now, on `main`.
2. **Sessions: Create, Abort, and the durability-plane gate.** v6 and v7's Abort idempotence
   (the `409 OperationAborted` loser and the racing second-Abort test); v7's false `503 SlowDown`
   under ordinary Create concurrency; v7's dead reaper signal (`with_reaper` had no caller); the
   plan review's Create key-length bypass and transient-`Aborting` oracle; and leg H, whose test
   the brief writes for Create and Abort. Leg E goes here and not with Complete (where #670's issue text puts it): Create is the
   first verb that takes an admission slot, and a reaper-less deployment fills them with
   abandoned sessions as surely as with tombstones. Shipped without the gate, this child would
   expose the exact misconfiguration 0016 says the implementing slices must make visible
   (`0016:264-268`).
3. **Parts and listings: UploadPart, ListParts, ListMultipartUploads.** v1's dropped
   `x-amz-content-sha256` check and missing part-number range; v6's UploadPartCopy served as a
   0-byte part; the plan review's copy-source bypass; v1's stubbed pagination, v2's `200` on an
   absent bucket and the v7 batch's key-marker-only pagination (two passes). **Both listings move
   here from #668.** ListParts reports what UploadPart staged: its per-part ETag and pagination
   can only be tested on real parts, and child-2 would have to plant raw `part:` records in
   #927's format to test it alone. ListMultipartUploads is a read-only verb that ships alone, and
   it is the part of #668 that moves most cleanly: with it, child-2 comes to about 100–110 KB;
   without it, child-2 and child-3 come to about 75–90 KB each.
4. **Publication: Complete, end to end, and the restored-image gate.** #670's text records the
   headline failure: aws-cli v2's `Checksum*` children answered `400 MalformedXML`, so the 8 GB
   case failed at Complete. Also the v7 batch's unenforced `x-amz-decoded-content-length` on the
   Complete body, v2's multipart ETag, leg C's publication bookkeeping, and leg F. It is the only
   child after which `aws s3 cp` works, so the deferred 8 GB round trip belongs to it.

Everything else in the seven attempts' findings (GC, rebalance, reconstruction, restore, the
core drain, `scan_page`, segmentation) is in the protocol and maintenance slices (#634–#659 and
their splits). No child here touches it.

**Cross-cutting legs, assigned so each child ships whole.** Leg G (`cargo xtask ci` green)
applies to every child. Leg H (a dropped request never drops a sent commit; in-doubt answers
`500 InternalError`) goes to every child that calls a core function that can commit: Create and
Abort (child-2), the part commit (child-3), Complete (child-4). Leg B's target check and
bucket-alias refusal: the alias refusal is part of child-1's classifier and covers every
multipart route at once; each verb child then checks its own verb's target. Leg E's 503 gate is
built in child-2 at the one dispatch point every routed multipart verb passes through; child-3
and child-4 each prove their verb is behind it. Docs currency: each child documents the
operations it adds. The capability-matrix rows (if `crates/validate/src/matrix.rs` is on the
base): each child moves the rows of the verbs it routes.

**Why not fewer.** The suggested three-way cut (verbs and routing / gates / in-doubt) leaves its
first child at about 160–180 KB, since all six verbs, their routing and the answer table make
up most of the bytes. It also builds the verbs once without leg H and then fixes them in a
second child, so the first ships with a known commit-dropping defect. Merging child-3 into
child-4 gives about 150–180 KB. Merging child-1 into child-2 makes the routing fix wait for #659,
which is four bundles away, although it has no protocol dependency and is a data-loss defect on
`main`.

## Wave sketch

**Four waves, strictly stacked: child-1 → child-2 → child-3 → child-4.** No sibling
`Conflicts with` is needed, because no two children ever share a wave.

- **child-1 (wave 1) depends on nothing outside `main`.** It can be built now, while the
  protocol stack (#932 → #933 → #927 → #658 → #659) is still in progress. It replaces the
  three-key denylist with a classifier that sends every well-formed multipart shape to `501
  NotImplemented`, so the wire behaviour of every verb stays as it is today.
- **child-2 depends on child-1:** it changes the classifier's well-formed arm for Create and
  Abort from `501` to a dispatch. It also needs #659 (Abort's drain and
  terminal delete: without them an aborted session holds its slot for good, and leg C's
  round-trip assertion cannot hold) and #894 and #895 (on `main`).
- **child-3 depends on child-2:** its tests need a session to upload into (Create) and to end
  (Abort), and it routes UploadPart and both listings through child-2's gate. It also needs #927 (the
  part commit, which needs #932 and #933).
- **child-4 depends on child-3:** Complete needs staged parts. It also needs #658 (Complete,
  ETag, tombstone answers) and reads #810's fence-generation record (on `main`).

**External edges: add them by hand right after acceptance.** `pdca split --accept` accepts only
sibling labels in the ordering fields (`src/pdca_harness/split.py:_validate_ordering`), so
the tracker ids are in each child's `Ordering note`. Until they are added, `pdca flow` sees no
external edge: **children 2–4 would be scheduled onto a base without the protocol.** The edits:

| child | add to `Depends on` | add to `Conflicts with` |
|---|---|---|
| child-1 (#667) | — | — |
| child-2 (#668) | 813, 814, 808, 810, 693, 894, 895, 932, 933, 927, 658, 659 | 625, 633 |
| child-3 (#669) | the same twelve | — |
| child-4 (#670) | the same twelve | — |

The twelve are the parent's own `Depends on`, unchanged. Children 3 and 4 need them only through
child-2 in principle, but listing them keeps each brief honest on its own if it is ever
scheduled without its siblings. Ids already on `main` are met at once. **`Conflicts with: 625,
633`** goes on child-2 only: it is the one child that edits `crates/server/src/cli.rs` (leg E's
variable), which #625 and #633 also edit. The parent's `671` is dropped (closed). If #939's split
is ever in a batch with child-2, child-3 or child-4 while `crates/validate/src/matrix.rs` is not
yet on the base, declare a `Conflicts with` between them first (the matrix note in each child).

**Nothing on disk depends on `508`** (checked across `results/*/brief.md` on 2026-10-30), so no
re-pointing is needed when the parent closes as `split`.

## For the human before accepting

1. **The HOLD.** Accepting with `--ids 667,668,669,670` makes #508 the coordinating parent and
   #667–#670 the slices. The alternative (keep #508 whole and close #667–#670) is the one the
   seven attempts already ruled out. Your call; this proposal assumes the first.
2. **Three moves away from the tracker text.** Leg E's gate and alarm move from #670 to #668
   (child-2), and ListParts and ListMultipartUploads move from #668 to #669 (child-3). Each
   child brief records this; the issue bodies on GitHub still say otherwise. Edit #668, #669
   and #670 to match, or tell Plan to undo the moves (undoing the ListMultipartUploads move puts
   child-2 back at about 100 KB+).
3. **#670's issue text is out of date on the signal.** It asks for a once-at-startup reaper-absent
   signal. Your 2026-07-26 decision (parent brief, `Open questions` 1) replaced that with a
   fail-closed refusal plus a repeating alarm, and child-2 builds that.
4. **The merge obligation stays.** Do not mark any of child-2, child-3 or child-4 ready, or merge
   them, before #625 and #633 have merged (`0016:234-268`). child-1 has no such gate: it exposes
   no verb.
5. **child-2 is the one to watch.** The harness's convergence estimate (run read-only on
   2026-10-30) gives `converged — 3 of 4 child(ren) band lower than issue_508`, but bands child-2
   `oversized` (score 9): brief 15.4 KB against a 12 KB cutoff, difficulty high, "structurally
   predicts a large patch (~100 KB+)". The length is legs E and H's oracle text, which the plan
   reviews made precise on purpose. My byte estimate for child-2 is 75–90 KB. If you want more
   room, the next cut is leg E (gate and alarm) as a fifth child between child-1 and child-2,
   under the same merge gate as the verbs. It is not proposed: a gate merged before any verb
   would raise a repeating alarm on every deployment for a feature that does not exist yet.
6. **The leg F residual is unchanged.** Making the restore gate authoritative needs a
   restore-scoped signal that no issue tracks (`crates/core/src/multipart.rs:2016-2060` at
   `376b106`, the `FenceGeneration` doc). File one if the deployment order is not good enough
   long term.

<!-- pdca:child child-1 -->
# s3: multipart routing — every spelling of uploads / uploadId / partNumber is classified, never mishandled (508.2)

> Do reads ONLY this file. First of four children of #508 (tracker #667). Nothing in this child
> serves a multipart verb: every well-formed multipart request still answers `501
> NotImplemented`. What changes is that no spelling of the three keys can reach a plain object
> PUT, GET, DELETE or a listing. Line numbers are at getwyrd/wyrd `origin/main` @ `376b106`
> (2026-10-30); re-locate them on your base.

- **Slug:** multipart-routing-classifier
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** bug (data loss) + groundwork for #668–#670
- **Defect:** the object route refuses the multipart keys by matching **raw** query keys
  (`unsupported_subresource`, `crates/gateway-s3/src/lib.rs:466`, called at `:1842`), while
  SigV4 canonicalisation decodes and re-encodes them. So on `main`, `PUT /b/k?part%4Eumber=1`
  passes the guard, reaches the plain PUT arm, answers **200 and overwrites `k`**, and
  `DELETE /b/k?upload%49d=U` reaches the plain DELETE by the same raw match and deletes `k`. The residual is
  documented at `:455-465` as acceptable only because the raw key was denylisted (issue #491).
  The slices that route the verbs (#668–#670) need one classifier that sees every spelling, and
  they must not each reinvent it.
- **Success criterion:** the NEW file `crates/server/tests/s3_multipart_routing.rs` passes. It
  drives an in-process gateway over the wire (hand-signed raw requests, because an SDK will not
  spell these forms), on a bucket `b` holding an object `k` with known bytes. Every assertion is
  **exact status + exact S3 error code**, and after **every** request `k` answers HEAD `200`
  with its bytes unchanged:
  - **(1) Percent-encoded spellings classify as their decoded key.** `PUT /b/k?part%4Eumber=1`
    → `400 InvalidArgument` (it lacks `uploadId`; see (2)); `DELETE /b/k?upload%49d=0123…`
    (32 lowercase hex) → `501 NotImplemented`; `POST /b/k?upload%73` → `501 NotImplemented`.
  - **(2) Ill-formed multipart shapes answer `400 InvalidArgument`**, never a 2xx and never the
    plain verb: `PUT /b/k?partNumber=1` (no `uploadId`); `PUT /b/k?uploadId=U` (no
    `partNumber`); `PUT /b/k?uploads`; `partNumber` that is not canonical decimal digits —
    `abc`, `+1`, `01`, empty, `1.0`; a multipart key **repeated** (`?uploadId=U&uploadId=V`,
    `?partNumber=1&partNumber=2&uploadId=U`), refused rather than first-wins; `GET
    /b?uploadId=U` and `GET /b?partNumber=1` on the bucket route (v7 let these fall through to a
    `<ListBucketResult>`).
  - **(3) Well-formed shapes of the six verbs answer `501 NotImplemented` naming the operation**
    (unchanged wire behaviour until #668–#670): `POST /b/k?uploads` (Create), `PUT
    /b/k?partNumber=1&uploadId=U` (UploadPart), `POST /b/k?uploadId=U` (Complete), `DELETE
    /b/k?uploadId=U` (Abort) with a well-formed, an unknown and a malformed (`zz`) id,
    `GET /b/k?uploadId=U` (ListParts), `GET /b?uploads` (ListMultipartUploads). The DELETE forms
    are the point: a DELETE carrying `uploadId` in any spelling never reaches the object DELETE.
  - **(4) A valid S3 form that is not multipart stays as it is.** `GET /b/k?partNumber=1` and
    `HEAD /b/k?partNumber=1` (part-ranged GetObject, which this gateway does not implement)
    answer `501 NotImplemented`, not `400` (the v7 regression). An ordinary GET, a PUT with
    `x-id=PutObject`, and a ListObjectsV2 are unaffected.
  - **(5) A still-denylisted subresource wins, in any spelling.** `PUT
    /b/k?partNumber=1&uploadId=U&t%61gging=1` and `GET /b?uploads&%61cl` answer `501
    NotImplemented` naming `tagging` / `acl`.
  - **(6) A decoded bucket containing `/` is refused on every multipart shape.** The path is
    split on its first literal `/` before decoding (`:1832-1834` region), so `/b%2Fa/k` and
    `/b/a/k` produce the same flat name. `POST /b%2Fa/k?uploads`, `PUT
    /b%2Fa/k?partNumber=1&uploadId=U`, `POST /b%2Fa/k?uploadId=U`, `DELETE
    /b%2Fa/k?uploadId=U` and `GET /b%2Fa/k?uploadId=U` each answer **`400 InvalidBucketName`**,
    the answer the PUT arm gives today (`:1885-1893`). The rule is that the alias is refused
    before any session read, target match or core call, on every multipart route.
  - **(7) Bulk delete keeps refusing a multipart selector.** `POST /b?delete` is intercepted
    before the bucket guard (`:1766-1788`) and refuses denylisted keys through
    `foreign_subresource_on_delete` (`:578`), which reads `UNSUPPORTED_SUBRESOURCES` (`:410`).
    With a well-formed `<Delete>` body naming `k` and a second object `k2`: `POST
    /b?delete&uploads`, `POST /b?delete&uploadId=U` and `POST /b?delete&part%4Eumber=1` each
    answer `501 NotImplemented` naming the key, and both objects still answer HEAD `200`. This
    already holds on `main`, so it is a regression guard: green on both trees.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on `main`, a signed `PUT /b/k?part%4Eumber=1` with a body answers `200`, and
  a GET of `k` returns the new body (the parent brief verified this form). By the same raw
  match, a signed `DELETE /b/k?upload%49d=0123456789abcdef0123456789abcdef` should answer `204`
  and delete `k`; confirm it on the RED leg and record what it answered in `build-notes.md`.
- **Falsifiability:** assertion-red, in-process, on `main` as it is. (1) reds on the 200/204 and
  on the object's survival; (2), (3)'s malformed id, and (6) red on their exact status (`main`
  answers `501` or a 2xx, never the required `400`); (4)'s `GET ?partNumber` and (5) and (7) are
  regression guards, green on both trees. The test file references **nothing this child adds**
  (no new symbol, no new dev-dependency): `run-verify.sh` reverts production and keeps the added
  test, and a test that does not compile there is UNVERIFIABLE (exit 77). Record in
  `build-notes.md` how many tests ran and failed on the RED leg, and that the failures were
  assertions.
- **Invariant to restore:** a request form this gateway does not implement is refused, never
  silently mishandled, and a form it does implement is reachable by exactly one route, whatever
  spelling the client uses (`crates/gateway-s3/src/lib.rs:403-409` and `:455-465`, issue #507's adversary,
  issue #491; 0016's "the denylist loses its multipart entries in that slice", `0016:2718-2721`,
  that is, loses them to routing and not to a fall-through). This is a property of the
  dispatch table as a whole, which is why the test enumerates forms rather than testing one.
- **Scope:** `crates/gateway-s3/src/lib.rs` only, and the new test. Decode the query once into a
  typed classification that every route reads (object PUT/GET/HEAD/DELETE/POST, bucket
  GET/POST, bulk delete): a multipart shape, ill-formed or well-formed, carries the operation
  and its parsed `uploadId` / `partNumber`. Remove `uploads`, `uploadId` and `partNumber` from
  `UNSUPPORTED_SUBRESOURCES` **only together with** an explicit bulk-delete refusal of all three
  (7), since that function reads the same list. Every well-formed arm answers `501
  NotImplemented` naming the operation, in one place each, so that #668–#670 each replace their
  arm and nothing else. Parse `partNumber` as canonical digits (no sign, no leading zero, no
  whitespace) per the grammar-strictness rule (`../wyrd/AGENTS.md`, *Protocol input*). The
  numeric **range** (`1..=10000`) is not checked here; the seam's `upload_part` contract runs it
  first (`crates/gateway-core/src/lib.rs:710-834`), and #669 asserts it. / out of scope:
  serving any verb; the composition-root impl (`crates/server/src/lib.rs:799-890`); the target
  check (each verb child checks its own); `crates/gateway-core`; the remaining denylist entries
  and both guards' behaviour for them; docs (no API operation is added).
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/s3_multipart_routing.rs` (NEW)
- **Difficulty:** medium
- **Do model:** opus-max
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** wave 1 of #508's split; #668 (child-2) builds on it. No external edge: it
  needs only `main`. Do not add any after acceptance.
- **Verification posture:** DEFAULT, in-process, red before the fix and green after, at Check.
- **Production reach:** every request the S3 role serves passes through the classifier. That
  is the point: the test drives the real router, SigV4 verifier and gateway.
- **Citations expected:** cite `path:line` on your base for every change. Mirror:
  `crates/gateway-s3/src/lib.rs:403-470` (the denylist, why it exists, the raw-match residual),
  `:556` (`unsupported_subresource_decoded`, the decoded match the bucket route already uses),
  `:578` (`foreign_subresource_on_delete`), `:1766-1800` (bulk delete and the bucket guard),
  `:1842-1905` (the object guard, the copy-source refusal, the alias and key-length checks).
  Harness: salvage the in-process gateway, `seed_bucket` and the hand-signed raw-request helpers
  from `results/issue_508/s3_multipart_upload.rs:1-389` (this bundle's seventh attempt) and
  `crates/server/tests/s3_list_objects.rs:82`. Serve through `wyrd_server::cli::serve_s3`
  (`crates/server/src/cli.rs:2658`, `pub`). Size budget: about 45–60 KB; stay under the 100 KB
  backstop.
- **Prior-art check (triage cycles):** the routing findings of #508's seven attempts (v1 §9:
  four destructive fall-throughs and the malformed DELETE; v5 §9: double percent-decoding; v7
  §9: `GET ?partNumber` → 400; `iteration-v7/../review-batch.md`: `+1` accepted by
  `u32::from_str`, `GET /bucket?uploadId` falling through, first-wins duplicates) are each one
  of the assertions above. Interacting open issue: #491. No open PR touches the classifier.
- **Disposition hint:** likely-fix
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# s3: CreateMultipartUpload and AbortMultipartUpload, behind the durability-plane gate (508.3)

> Do reads ONLY this file. Second of four children of #508 (tracker #668). It serves the two
> session verbs over the protocol #894 / #895 / #659 landed, and adds the gate that refuses
> multipart unless the deployment declares a reaper. **Read first:** 0016's verb × state table
> and decision 3 (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:894-1037`,
> table `:969-978`) and `:234-268` (the reaper requirement). Line numbers are at getwyrd/wyrd
> `origin/main` @ `376b106`; re-locate them on your base. **Moves away from #668's issue text,
> agreed at the split:** ListParts and ListMultipartUploads went to #669, and leg E's gate and
> alarm came here from #670.

- **Slug:** multipart-session-verbs
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement
- **Defect:** after #667 Create and Abort are classified but answer `501 NotImplemented`, and
  their composition-root bodies are placeholders (`crates/server/src/lib.rs:816`, `:862`). Nothing refuses multipart on a deployment
  without a reaper, although such a deployment is misconfigured by 0016's rule (`0016:264-268`).
  `mpuctl.count` counts every `mpu:` record in any state and is decremented only in the
  terminal delete (`0016:348`, `:966-968`, `:2029-2031`), and `MAX_SESSIONS` is small (about
  19–79, `0016:2836-2860`), so without the reaper, sessions fill admission for good.
- **Success criterion:** two NEW test files pass, each serving the gateway in-process through
  `wyrd_server::cli::serve_s3` over a `Gateway` the test builds over
  `RedbMetadataStore::in_memory`, keeping its own store handle. Nothing else is stubbed.
  **`crates/server/tests/s3_multipart_sessions.rs`** sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`
  once per process (`std::env::set_var`, precedent `crates/server/tests/log_env_directive.rs:27`)
  and never changes it. Every answer is **exact status + exact S3 code**:
  - **(A) Create.** `create_multipart_upload` (aws-sdk-s3) returns an upload id of 32 lowercase
    hex characters, and an `Open` `mpu:` record exists. Admission refused → `503 SlowDown`.
    A Create whose record cannot reach its later states inside the value ceiling (core's
    `Refusal::SessionTooLarge`, `crates/core/src/multipart/create.rs:342-350`), reached with a
    short key and a 100,000-byte ASCII `Content-Type` (`MAX_VALUE_BYTES`,
    `crates/core/src/metadata.rs:577`) → **`400 MetadataTooLarge`**, `<Message>` naming
    the measured bytes and the limit, with no new `mpu:` record and `mpuctl.count` unchanged.
    **Key length:** a key of 512 × `é` (1,024 bytes) creates a session; 512 × `é` + `a` (1,025
    bytes) → **`400 KeyTooLongError`** before admission, with no new record and the count
    unchanged (`MAX_KEY_BYTES`, `crates/gateway-s3/src/lib.rs:501`; enforced today only in the PUT
    arm, `:1898`). Ten concurrent Creates on an empty store all succeed (v7 answered a false
    `503 SlowDown` at aws-cli's default concurrency); if they do not and the cause is in #894's
    admission, report it in `build-notes.md` rather than changing core.
  - **(B) Abort.** On a live session → `204`. On a session **planted `Aborting`** as canonical
    bytes through the store handle → `204` (idempotent; planted, so no earlier drain can delete
    it under the assertion). After the session's drain and terminal delete have finished (poll
    to a deadline) → **`404 NoSuchUpload`** (`abort_answer`, `crates/core/src/multipart.rs:4868`;
    `0016:977`). An unknown well-formed id and a malformed id (`zz`) → `404 NoSuchUpload`. After
    each, object `k` (written before) still answers HEAD `200`.
  - **(C) Abort's bookkeeping, by deadline, never by sleep.** For a Create + Abort round trip:
    the Abort **response** returns from the fence commit alone (teardown is off the request
    path), and `mpuctl.count` returns to its prior value **only after** the drain and the
    terminal delete. Read through `MetadataStore::scan`, polling to a deadline. Asserting
    `count == 0` at response time would reject the conforming implementation.
  - **(E) An upload id acts only on its own target.** With a live upload `U` on `/b/k` and a
    second existing bucket `b2`: Abort naming `U` on `/b/other` and on `/b2/k` → `404
    NoSuchUpload`, and afterwards `U` is still `Open`. With a live upload on `/b/a/k`, `DELETE
    /b%2Fa/k?uploadId=U` → `400 InvalidBucketName` (#667's classifier), and `U` is still `Open`
    with no second `mpu:` record. The check is the adapter's: core's Abort takes only the store
    and the id (`crates/core/src/multipart/abort.rs:282`), so compare the request's bucket and
    key with `SessionRecord::parent()` / `object()` (`crates/core/src/multipart.rs:2490`,
    `:2495`), spelled as Create spells them (`crates/core/src/multipart/create.rs:50-60`).
  - **(H) A dropped request never drops a commit that may have been sent.** Core's Create and
    Abort are not cancel-safe once a commit is sent (`create.rs:328-335`, which names #668 as
    the owner of the caller's deadline wiring; `abort.rs:277-281`). Required: each adapter call
    into `create` / `abort_session` runs to its end after the request is gone (for example,
    spawned on the role's runtime and awaited through its handle); no timeout wraps a core
    multipart call between the router and core; `CreateError::InDoubt` and `AbortError::InDoubt`
    answer **`500 InternalError`**, never a protocol answer, logged with the upload id when they
    carry one. **Test at the adapter boundary:** build the `Gateway` over a test-local store
    wrapper that logs every store call and can hold a chosen commit. Call
    `MultipartGateway::create_multipart_upload` (`crates/gateway-core/src/lib.rs:742`); once the
    wrapper reports the admission commit held, drop the future; release the commit by
    **applying its batch to the inner store and returning `CommitUnknownResult {
    may_still_commit: false }`** (a plain `Committed` makes core return with no further read,
    `create.rs:462`, so it proves nothing). The batch is applied only at release, inside the
    held commit's own future. Assert within a deadline: (a) a read of `mpu:<id>` after the
    release (core's settling read, `create.rs:448-455`); (b) a drop guard on the held commit
    future shows it ran to its return; (c) an `Open` `mpu:` record exists and `mpuctl.count` is
    one higher. The same for `abort_multipart_upload`, holding its fence commit. The wrapper
    **records the bytes its settling read of `mpu:<id>` returned** and the test asserts they
    decode to `Aborting` (`abort.rs:345-346`). It must not read the state from the store
    afterwards, because `Aborting` is transient once the drain runs (`0016:550`); the store only
    has to show the session not `Open`. Over the wire, with the wrapper answering every commit
    `CommitUnknownResult { may_still_commit: true }` unapplied, Create and Abort each answer
    `500 InternalError`.
  **`crates/server/tests/s3_multipart_durability_gate.rs`** holds leg E and nothing else, in **one
  `#[tokio::test]` function, in sequence**, under **one capturing subscriber installed
  process-wide** before any gateway starts, and passed as `serve_s3`'s `metrics` argument. It is
  a separate binary because `tracing` caches callsite interest process-wide, and a gateway in
  the same process with no capturing subscriber can cache this leg's callsites disabled (the
  #214 race, `crates/custodian/tests/gc_telemetry.rs:6-13`). It sets and clears the variable
  itself:
  - **(E0) Refused unless declared.** Variable absent, and `false`: Create and Abort each
    answer **`503 ServiceUnavailable`** with code
    `ServiceUnavailable`, no `Retry-After`, and a `<Message>` naming
    `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Ordinary `PutObject`, GET and DELETE are unaffected.
    `true`: the verbs serve. Any other value (`yes`, `1`, empty) is refused at load: `serve_s3`
    returns an error before serving, and no request is answered.
  - **(E1) Alarmable.** While undeclared, a metric counted by the `DurabilityTelemetry`
    `tracing`→OTel bridge **and** an append-only audit event are emitted, in the shape of the
    workspace's other operator signals (`emit_reclaim` / `emit_malformed`,
    `crates/custodian/src/gc.rs:2195`, `:2264`; the seam, `crates/telemetry/src/lib.rs`). Read
    them back in-process as `crates/custodian/tests/gc_telemetry.rs` does.
  - **(E2) Repeating.** A second emission follows the first without a restart (an interval, not
    once at role entry).
  - **(E3) The negative case, without which the oracle is vacuous.** A declared gateway, run for
    more than two intervals, emits **no** such signal: read the counter before and after.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a for the verbs (new functionality). On a base with #667, every form above
  answers `501 NotImplemented`.
- **Falsifiability:** assertion-red, in-process, **on a base that carries #667 and every
  external prerequisite** (see `Ordering note`). Every leg asserts an exact status the base does
  not give (`501`), or a store effect the base never produces. (E0)'s declared arm reds because
  the base ignores the variable. (H) reds because the base sends no commit for the wrapper to
  hold, so the wait for it times out. **Neither test file may reference anything this child
  adds:** not the new `MultipartRefusal` arm, not a new setter, not a new dev-dependency. Use
  base-visible symbols (`cli::serve_s3`, the `MultipartGateway` trait, `Gateway::new` /
  `with_chunk_size`, `RedbMetadataStore::in_memory`, `MetadataStore::scan`, `WriteBatch`, `mpu_key`,
  `decode_session_record`), and seed or read raw record bytes through the store handle where
  nothing else reaches. Record in `build-notes.md` the base commit, that it contains each
  prerequisite's code, and how many tests ran and failed on the RED leg.
- **Invariant to restore:** a session verb answers exactly the cell of 0016's decision-3 table
  for the session's state, a commit once sent is never abandoned by a dropped request, and
  multipart is never served on a deployment that has not declared the reaper that is the only
  exit for several of its states.
- **Scope:** replace the Create and Abort bodies of the composition-root impl
  (`crates/server/src/lib.rs:799-890`) with calls into `create` (#894) and `abort_session`
  (#895), spawning the drain after Abort with #659's functions; the
  target check (E); the cancellation ownership and in-doubt answer (H). In
  `crates/gateway-s3/src/lib.rs`: replace #667's Create and Abort `501` arms with dispatch, the
  `InitiateMultipartUploadResult` body, the status/code mapping, and the Create key-length refusal.
  **The gate (E0)** is evaluated at the one point every routed multipart verb passes through
  after classification and before the seam call, so #669 and #670 put their verbs behind it by
  routing through that point. Ill-formed forms keep #667's `400`s whether or not the gate is
  declared. In `crates/server/src/cli.rs`: parse `WYRD_S3_MULTIPART_REAPER_DEPLOYED` (`true` /
  `false`, absent = `false`, anything else refused) in `cmd_s3` before it binds, beside
  `parse_s3_chunk_size` (`:2612`), and again in `serve_s3` (`:2658`) before it serves, as
  `serve_s3_role` re-checks the chunk size. The composition root owns it (ADR-0010). `serve_s3`,
  `serve_s3_role`, `S3Gateway::new` and `Gateway::new` keep their signatures. It is an
  environment variable, not a flag, so the tests compile on the reverted base. The repeating
  alarm (E1–E3). In `crates/gateway-core`: **only** a `MultipartRefusal::SessionTooLarge { bytes:
  u64, limit: u64 }` arm mirroring core's refusal (`crates/core/src/multipart.rs:4584`), keeping
  the enum doc's arm-for-arm claim (`crates/gateway-core/src/lib.rs:514`) true; optionally
  one arm for the 503 gate if the S3 layer does not refuse before the seam (say which). Docs:
  the two operations, the variable and the refusal in
  `docs/design/architecture/06-runtime-view.md` (and `03-context-and-scope.md` if it lists
  verbs). **Capability matrix:** if `crates/validate/src/matrix.rs` exists on your base, move the
  two rows from `unsupported(#508)` to `supported, not checked (#750)` in the `pre-0.1`
  profile, in place, and update the exact-row assertion in
  `crates/validate/tests/capability_matrix.rs`. Nothing else under `crates/validate/`; if the
  file is absent, do nothing there. / out of scope: UploadPart, ListParts and
  ListMultipartUploads (#669); Complete
  and the restored-image gate (#670); the protocol, records, admission and drain themselves
  (#894, #895, #659); the reaper (#625) and the operator exit (#633); the trait's methods and
  bounds; single-PUT behaviour (#671, closed: `crates/server/tests/s3_http_wire.rs`'s lengthless
  test stays green and unmodified); any file under `docs/design/adr/` or `docs/design/specs/`;
  any edit to 0016.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_sessions.rs` (NEW), `crates/server/tests/s3_multipart_durability_gate.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** child-1
- **Conflicts with:**
- **Ordering note:** wave 2 of #508's split, on #667 (child-1). **Add after acceptance:**
  `Depends on: 813, 814, 808, 810, 693, 894, 895, 932, 933, 927, 658, 659` (the parent's list;
  #659's drain and terminal delete are what Abort needs, and the rest come with it) and
  `Conflicts with: 625, 633` (all three edit `crates/server/src/cli.rs`). A prerequisite reaches
  the base only through the same `pdca flow` batch or by merging to `main` first; COMPLETE alone
  does not fold it. **Sign-off obligation:** do not mark ready or merge before #625 and #633 have
  merged (`0016:234-268`). If #939's split is ever in a batch with this child while
  `crates/validate/src/matrix.rs` is not on `main`, declare a `Conflicts with` between them
  first.
- **Verification posture:** DEFAULT for (A), (B), (E), (E0)–(E3), (H). (C) is DEFAULT with
  a deadline: poll the store to a deadline, never sleep past a lease TTL.
- **Production reach:** real HTTP through the real router, SigV4 verifier, gateway and commit
  protocol, with only the metadata backend an in-memory double. The deployed system lacks the
  reaper until #625 lands, and that is why the gate defaults to refusing.
- **Citations expected:** cite `path:line` on your base for every change. Mirror:
  `crates/gateway-core/src/lib.rs:710-834` (the landed trait and its contract); the impl at
  `crates/server/src/lib.rs:799-890`; `crates/server/src/cli.rs:2320` (`cmd_s3`), `:2612`,
  `:2658-2700` (`serve_s3` and its metrics dispatch); `crates/server/tests/s3_gateway_cluster.rs:41`
  (an in-process caller of the same public module). Salvage the harness from
  `results/issue_508/s3_multipart_upload.rs:1-389` and the Create/Abort cells of
  `verb_by_state_answers_are_exact` (`:881`); do **not** carry over its lifecycle legs. Size
  budget: about 75–90 KB.
- **Prior-art check (triage cycles):** #508's attempts: v6 §9 (racing second-Abort test),
  v7 §9 (`with_reaper` had no caller; Create's false `503 SlowDown` under ordinary concurrency),
  `review-batch.md` (a `409 OperationAborted` loser). The plan review
  (`plan-advisory-plan-reviewer.md`, 2026-10-22) found the Create key-length bypass and the
  transient-`Aborting` oracle. The reaper-absent posture was settled by Eduard Ralph on
  2026-07-26: refusal on an explicit declaration, plus the repeating alarm. It supersedes v7's
  warn-only reading (`review-rejected.md:8`) and #670's issue text.
- **Disposition hint:** likely-fix
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
# s3: UploadPart, ListParts and ListMultipartUploads (508.4)

> Do reads ONLY this file. Third of four children of #508 (tracker #669). It serves UploadPart
> over #927's part commit, ListParts over the parts it stages, and ListMultipartUploads over the
> sessions #668 opens. **Read first:** 0016's verb ×
> state table (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:969-978`). Line
> numbers are at getwyrd/wyrd `origin/main` @ `376b106`; re-locate them on your base. **A move
> away from the tracker text, agreed at the split:** both listings came here from #668.

- **Slug:** multipart-upload-part
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement
- **Defect:** after #668, a client can open and abort an upload but cannot put a byte in it or
  list anything: UploadPart, ListParts and ListMultipartUploads answer #667's `501
  NotImplemented`, and their composition-root bodies are placeholders
  (`crates/server/src/lib.rs:835`, `:875`, `:883`).
- **Success criterion:** the NEW file `crates/server/tests/s3_multipart_parts.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3` over
  `RedbMetadataStore::in_memory`, a retained store handle and a lowered `with_chunk_size` so
  multi-chunk parts appear at test sizes. Every answer is **exact status + exact S3 code**:
  - **(A) UploadPart.** Parts uploaded **out of order** with aws-sdk-s3, at least one that is not
    a whole multiple of the chunk size (e.g. 5 MiB + 7 B), each answer `200` with an ETag that
    is **that part's lowercase-hex SHA-256**, quoted, never the composed multipart form and never
    MD5. Re-uploading a part number replaces it (last writer wins). A part number outside
    `1..=10000` → `400 InvalidArgument`. A part whose chunk count exceeds `MAX_PART_CHUNKS` →
    `400 EntityTooLarge`, and the session stays usable (a following valid part succeeds).
    UploadPart after Abort → `404 NoSuchUpload`.
  - **(B) Payload integrity.** A signed request whose body does not match its
    `x-amz-content-sha256` is refused as plain `PutObject` refuses it, and nothing is staged
    (ListParts unchanged). v1 dropped this check on this path.
  - **(C) UploadPartCopy is refused before anything is staged.** With part 1 staged, `PUT
    /b/k?partNumber=1&uploadId=U` carrying `x-amz-copy-source` → `501 NotImplemented` naming the
    operation. ListParts still shows part 1 with its original ETag and size. Today the header is
    refused only inside the PUT arm (`crates/gateway-s3/src/lib.rs:1853-1871`); v6 served it as a
    0-byte part.
  - **(D) ListParts.** Reflects the staged parts (number, size, per-part ETag). Pagination is
    computed: with more parts than `max-parts`, `IsTruncated` is true and
    `NextPartNumberMarker` resumes without loss or repetition. A constant `IsTruncated=false`
    fails. ListParts after Abort → `404 NoSuchUpload`.
  - **(D2) ListMultipartUploads.** Lists `Open` sessions and not `Completed` or `Aborting` ones
    (plant those as canonical bytes). Pagination is computed: with more sessions than
    `max-uploads`, `IsTruncated` is true and the `NextKeyMarker` / `NextUploadIdMarker` pair
    resumes without loss or repetition. A `key-marker` **without** `upload-id-marker` resumes
    after **every** upload of that key (the v7 batch found `(key, "")` repeating them). An
    absent bucket → **`404 NoSuchBucket`**, not an empty list. The seam returns the whole set
    and the wire layer paginates (`crates/gateway-core/src/lib.rs:737`), over one sorted view as
    ListObjects does (`:425-445`); say in `build-notes.md` that you did, or why not.
  - **(E) Target and alias.** With a live upload `U` on `/b/k` and a second bucket `b2`:
    UploadPart and ListParts naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and
    afterwards ListParts on `/b/k` lists the parts unchanged. With a live upload on `/b/a/k`,
    both verbs on `/b%2Fa/k` → `400 InvalidBucketName` (hand-signed raw requests), parts
    unchanged. Compare with `SessionRecord::parent()` / `object()`
    (`crates/core/src/multipart.rs:2490`, `:2495`) before calling core.
  - **(F) Behind the gate.** UploadPart, ListParts and ListMultipartUploads answer `503
    ServiceUnavailable` (code `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway
    served with the variable unset, and serve with it `true`. Every gateway start in this file
    goes through one helper that holds a file-local lock across `set_var` and the `serve_s3`
    start, so no test toggles the variable under another. Alternatively, put this leg in a second
    NEW binary and list it in `Test file`; say which.
  - **(H) The part commit is never dropped once sent.** The adapter call into #927's part commit
    runs to its end after the request is gone; no timeout wraps it; its in-doubt error answers
    `500 InternalError`, logged with the upload id. Test it at the adapter boundary through
    `MultipartGateway::upload_part`, with the held-commit store wrapper #668's test uses (copy
    it): drop the future once the part commit is held, release the commit by applying its batch
    and returning `CommitUnknownResult { may_still_commit: false }`, and assert the drop guard
    shows the commit future ran to its return and the batch took effect (ListParts shows the
    part). If #927's function settles with a read after that answer, also assert that read is
    logged after the release; confirm it on your base, and say in `build-notes.md` which it
    does. Over the wire, with every commit answered `may_still_commit: true` unapplied,
    UploadPart answers `500 InternalError`.
  The file sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` for every gateway except (F)'s
  undeclared one.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #668, UploadPart, ListParts and
  ListMultipartUploads answer
  `501 NotImplemented`.
- **Falsifiability:** assertion-red, in-process, on a base carrying #668 and the external
  prerequisites (`Ordering note`): every leg asserts a status the base does not give (`501`) or
  a stored part the base never stages; (C) reds on ListParts (the base cannot list); (H) reds on
  the wait for a held commit. The test file references nothing this child adds. Record the base
  commit, its prerequisites, and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** a part is staged exactly once per accepted request, byte-for-byte
  what the client signed, under the upload it names on the target it names, and nothing that is
  not an UploadPart (a copy, a mismatched payload, a request for another target) stages
  anything.
- **Scope:** replace the UploadPart, ListParts and ListMultipartUploads bodies of the
  composition-root impl (`crates/server/src/lib.rs:799-890`) with calls into #927's composed
  UploadPart, the part listing and the session listing; stream the part (the seam's `upload_part` is streaming,
  `crates/gateway-core/src/lib.rs:312`; never buffer a whole part); the target check, the
  in-doubt answer and the cancellation ownership. In `crates/gateway-s3/src/lib.rs`: replace
  #667's UploadPart, ListParts and ListMultipartUploads `501` arms with dispatch through #668's
  gate point; the `x-amz-content-sha256` check on this path; the copy-source refusal before the
  body is read; the `ListPartsResult` and `ListMultipartUploadsResult` XML and their pagination.
  Docs: the three operations in
  `docs/design/architecture/06-runtime-view.md`. Capability matrix: if
  `crates/validate/src/matrix.rs` is on your base, move these three rows as #668 moved its two,
  and update the exact-row assertion. / out of scope: Complete, EntityTooSmall (Complete's
  answer), the restored-image gate (#670); staging, slots, renewal and the part commit
  themselves (#932, #933, #927); the trait and `MultipartRefusal` (no new arm here); leg E's
  telemetry (#668); single-PUT behaviour.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_parts.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** child-2
- **Conflicts with:**
- **Ordering note:** wave 3 of #508's split, on #668 (child-2): its tests open and abort sessions
  with #668's verbs, and its routes pass #668's gate. **Add after acceptance:** `Depends on: 813,
  814, 808, 810, 693, 894, 895, 932, 933, 927, 658, 659` (#927's part commit is the one this
  child calls). Sign-off obligation: not ready, not merged, before #625 and #633 have merged.
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, gateway and staging into
  the real chunk store; only the metadata backend is an in-memory double.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the PUT arm's
  payload-hash and copy-source handling (`crates/gateway-s3/src/lib.rs:1842-1905`), the trait's
  `upload_part` contract (`crates/gateway-core/src/lib.rs:710-834`: the part-number range is
  checked first). Salvage from `results/issue_508/s3_multipart_upload.rs`: the harness
  (`:1-389`), `list_parts_pagination_is_genuinely_computed` (`:1360`),
  `concurrent_part_uploads_do_not_conflict_with_each_other` (`:1986`) and
  `a_same_part_number_retry_racing_the_original_is_not_a_lost_upload` (`:2050`). Do not carry
  over `staged_chunks_live_under_the_disjoint_owned_class_while_in_flight` (`:1450`); that is
  #637's. Also `open_upload_listing_is_paged_and_its_truncation_is_computed` (`:687`). Size
  budget: about 75–90 KB.
- **Prior-art check (triage cycles):** #508's v1 §9 (dropped `x-amz-content-sha256` check;
  unvalidated part range; pagination stubbed), v2 §9 item 7 (`GET /bucket?uploads` on an unknown
  bucket answered 200), `review-batch.md` (key-marker-only pagination), v6 §9 (UploadPartCopy served as a 0-byte part; same-part retry
  answered `404`), plan review 2026-10-22 (copy-source bypass). #669's issue text asks for all
  three refusals.
- **Disposition hint:** likely-fix
<!-- pdca:end child-3 -->

<!-- pdca:child child-4 -->
# s3: CompleteMultipartUpload, end to end, and the restored-image gate (508.5)

> Do reads ONLY this file. Last of four children of #508 (tracker #670). It serves Complete over
> #658, so `aws s3 cp` of a large file works with default settings. **Read first:** 0016's verb
> × state table and decision 3
> (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:894-1037`, table `:969-978`)
> and the restore requirement (`:836-841`, `:3017-3021`). Line numbers are at getwyrd/wyrd
> `origin/main` @ `376b106`; re-locate them on your base. **A move away from #670's issue text,
> agreed at the split:** the reaper-absent gate and its alarm are #668's; this child only puts
> Complete behind that gate.

- **Slug:** multipart-complete
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement
- **Defect:** after #669 a client can stage parts but cannot publish them: Complete answers
  #667's `501 NotImplemented` (`crates/server/src/lib.rs:849`). Objects over 5 GB are
  impossible, and `aws s3 cp` / boto3, which switch to multipart above about 8 MB, fail on
  ordinary large uploads (issue #508's headline). Nothing stops a gateway on a restored metadata
  image from publishing over reclaimed bytes while the post-restore pass is incomplete.
- **Success criterion:** the NEW file `crates/server/tests/s3_multipart_complete.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3` over
  `RedbMetadataStore::in_memory`, a retained store handle, a lowered `with_chunk_size`, and
  `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` except where (G) says. Every answer is **exact status
  + exact S3 code**:
  - **(A) The round trip.** `create_multipart_upload` → `upload_part` × N out of order, at least
    one non-final part not a whole multiple of the chunk size → `complete_multipart_upload`
    succeeds, and a GET returns the object **byte-identical** to the parts concatenated in
    part-number order. The returned ETag is `lowercase_hex( SHA-256( d₁ ‖ … ‖ d_N ) ) + "-" + N`
    over the **raw 32-byte** digests, in ascending part-number order, over exactly the parts
    named, quoted, **never MD5** (ADR-0047). The test computes it from the part bodies.
  - **(B) aws-cli v2's body is accepted.** A Complete body whose `<Part>` elements carry
    `ChecksumCRC32` / `ChecksumCRC32C` / `ChecksumSHA1` / `ChecksumSHA256` children (what
    aws-cli v2's default integrity protections send) completes as (A). The rejected monolith
    answered `400 MalformedXML` here and failed its own 8 GB case.
  - **(C) The answer table for Complete.** An identical Complete retry inside the tombstone
    window → `200` with the recorded ETag. A Complete reusing the upload id with a **different**
    part list → `404 NoSuchUpload` (the `complete_fingerprint` rule). A part list naming an
    unstaged part → `400 InvalidPart`; out of order → `400 InvalidPartOrder`; both **without
    publishing** (GET of the key answers what it answered before). A non-final part under 5 MiB
    → `400 EntityTooSmall`. A body that is not well-formed XML → `400 MalformedXML`; a body over
    the size cap → `400 MalformedXML` without being read unbounded (*Protocol input*,
    `../wyrd/AGENTS.md`). An `aws-chunked` Complete body whose decoded length differs from its
    `x-amz-decoded-content-length` is refused (the v7 batch found it unchecked). Complete after
    Abort → `404 NoSuchUpload`.
  - **(D) Publication and accounting, by deadline.** After Complete and its bounded drain (poll
    the store through `MetadataStore::scan` to a deadline, never sleep), the session record is
    `Completed` (a tombstone; deleting it is #625's `W_tombstone`), the `part:` / `psum:` records
    of the published parts are gone, and no `orphan:` record exists for any published chunk. A
    Complete over an existing object orphan-marks the **prior** generation's chunks. **Do NOT
    assert that Complete releases admission capacity:** `mpuctl.count` counts tombstones and is
    decremented only in the terminal delete after `W_tombstone` (`0016:348`, `:966-968`,
    `:2029-2031`). A test expecting it would contradict the identical-retry rule in (C).
  - **(E) Target and alias.** With a live upload `U` with staged parts on `/b/k` and a second
    bucket `b2`: Complete naming `U` on `/b/other` and `/b2/k` → `404 NoSuchUpload`, nothing
    published there, and a Complete on `/b/k` then publishes. On a live upload at `/b/a/k`,
    Complete on `/b%2Fa/k` → `400 InvalidBucketName` and nothing published.
  - **(F) The restored image: the guarantee is the deployment order, and the gate is defence in
    depth.** #810's record (`FenceGeneration` under `MPUFENCE_KEY`,
    `crates/core/src/multipart.rs:1178`, `:2016-2060`) cannot tell this restore's completion from
    one the image carried, because a restore rewinds it too, so it cannot be the guarantee. The
    gate: while the record is **present and not complete**, every one of the six multipart verbs
    answers `503 ServiceUnavailable` (code `ServiceUnavailable`, `<Message>` naming the
    condition), and ordinary `PutObject` / GET / DELETE are unaffected. Record **absent**, or
    `complete: true`: the verbs serve. Plant each of the three cases as canonical record bytes
    and assert all six verbs, status and code. Read the record and nothing else: write no
    generation counter, add no restore-scoped signal, and do not infer completion from session
    states.
  - **(G) Complete is behind #668's gate.** With the variable unset, Complete answers `503
    ServiceUnavailable` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Serialise every gateway start
    in this file behind one file-local lock across `set_var` and the start, or put this leg in a
    second NEW binary and list it in `Test file`; say which.
  - **(H) Complete is never dropped once it may have committed.** The adapter call into #658's
    Complete runs to its end after the request is gone; no timeout wraps it; its in-doubt error,
    **and its stopped error (a fence it holds and could not release; #658's brief)**, answer
    `500 InternalError`, never a protocol answer, logged with the upload id. Test it at the
    adapter boundary through `MultipartGateway::complete_multipart_upload`, with the held-commit
    wrapper #668's test uses (copy it): hold Complete's fence commit, drop the future, release by
    applying the batch and answering `CommitUnknownResult { may_still_commit: false }`, then
    assert the drop guard and the batch's effect, plus a settling read after release if #658's
    function makes one (confirm it on your base, and say which in `build-notes.md`). Over the
    wire, with every commit answered `may_still_commit: true` unapplied, Complete answers `500
    InternalError`.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #669, Complete answers `501
  NotImplemented`, and `aws s3 cp` of a 16 MB file fails at Complete.
- **Falsifiability:** assertion-red, in-process, on a base carrying #669 and the external
  prerequisites (`Ordering note`): (A)–(E), (G) and (H) assert statuses and store effects the base
  does not give (Complete answers `501`); (F) reds on Complete's `503` and on the served arm. The
  test file references nothing this child adds. Record the base commit, its prerequisites and the
  RED leg's counts in `build-notes.md`.
- **Invariant to restore:** an object is published from exactly the parts the client named, in
  their order, with the ETag those bytes determine, at most once per fingerprint; and no gateway
  publishes from a restored image whose post-restore pass it can see has not finished.
- **Scope:** replace the Complete body of the composition-root impl
  (`crates/server/src/lib.rs:799-890`) with a call into #658's Complete, spawning the post-Complete
  drain with #659's functions; the target check; the in-doubt and stopped answers and the
  cancellation ownership; the restored-image gate (F), applied at #668's gate point so it covers
  all six verbs. In `crates/gateway-s3/src/lib.rs`: replace #667's Complete `501` arm with
  dispatch; the `CompleteMultipartUpload` request grammar (tolerating `Checksum*` children,
  size-capped, decoded-length enforced) and the `CompleteMultipartUploadResult` body. Docs:
  Complete in `docs/design/architecture/06-runtime-view.md`, **and the deployment-order
  requirement**: after a metadata restore, the post-restore pass runs before any gateway is
  re-enabled, with the reason the gate cannot replace it. Capability matrix: if
  `crates/validate/src/matrix.rs` is on your base, move the Complete row as #668 moved its rows,
  and update the exact-row assertion. / out of scope: the ETag computation, fingerprint,
  tombstone and drain themselves (#658, #659); the reaper and `W_tombstone` (#625); the operator
  exit (#633); leg E's telemetry (#668); a restore-scoped signal (no issue; the human may file
  one); the trait (no new arm unless #668 chose an arm for the 503 gates, in which case reuse it);
  single-PUT behaviour; any file under `docs/design/adr/` or `docs/design/specs/`; any edit to
  0016.
- **External dependencies:** `aws cli (S3 gateway round-trip)`, `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_complete.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** child-3
- **Conflicts with:**
- **Ordering note:** wave 4 of #508's split, on #669 (child-3): Complete needs staged parts.
  **Add after acceptance:** `Depends on: 813, 814, 808, 810, 693, 894, 895, 932, 933, 927, 658,
  659` (#658's Complete and #810's fence-generation record are the ones this child calls).
  Sign-off obligation: not ready, not merged, before #625 and #633 have merged
  (`0016:234-268`). This PR carries `Fixes #670`, and #508 closes once #667–#670 have.
- **Verification posture:** (A)–(C), (E)–(H): DEFAULT, in-process. (D): DEFAULT with a deadline.
  **DEFERRED, off-Check:** the issue's headline acceptance, `aws s3 cp <8+ GB file> s3://b/k`
  (auto-multipart, default settings) round-tripping `sha256`-identical, needs a running
  gateway, real disk and the AWS CLI, and is not reachable from `cargo xtask ci`. Do not fake it
  with a smaller object dressed up as one. **Named confirmer: Eduard Ralph at sign-off**, against
  a deploy stack on this host (aws-cli 2.36.1; doctor row `aws cli (S3 gateway round-trip)`),
  with the variable set `true`. Record the command and the `sha256` comparison in the sign-off
  notes.
- **Production reach:** this is the consumer the whole stack exists for: the tests drive real
  HTTP through the real router, SigV4 verifier, gateway, commit protocol and chunk store.
- **Citations expected:** cite `path:line` on your base for every change. Salvage from
  `results/issue_508/s3_multipart_upload.rs`: the harness and the ETag oracle (`:1-389`,
  `expected_multipart_etag` `:362`), `multipart_round_trip_is_byte_identical_and_etag_is_the_settled_composition`
  (`:390`), `verb_by_state_answers_are_exact` (`:881`, the Complete cells),
  `multipart_error_forms_are_exact` (`:1170`) and
  `publication_disposes_of_every_part_record_and_orphans_only_the_unnamed` (`:1656`). Do not
  carry over the single-PUT tests (`:1846`, `:1902`; #671's) or anything from
  `s3_multipart_lifecycle.rs` (#637's). Size budget: about 70–90 KB.
- **Prior-art check (triage cycles):** #508's v2 §9 (ETag composition, base staleness), v7 §9 and
  `review-batch.md` (decoded content length on the Complete body; epoch adoption, now #658's),
  #670's issue text (`Checksum*` children; the restored-image red case). Leg F's design was
  revised on 2026-10-15 after the plan review showed the record cannot be authoritative
  (`crates/core/src/multipart.rs`, `FenceGeneration` doc).
- **Disposition hint:** likely-fix
<!-- pdca:end child-4 -->
