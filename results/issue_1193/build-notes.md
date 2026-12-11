# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 7

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (new files added with
  `git add -N`): 21 files, 3,290 lines, SHA-256
  `2d5e5953dfd49102c0587fa4f847695be1afb34d5a6aeec332bb7ae0e0cd2455`. It applies to `main` only
  once #668 is on it (`Depends on: 668`).

## What this iteration changes

I applied iteration 6's patch (`iteration-v6/patch.diff`, clean on `f3bca21`) and did what the
iteration-6 sign-off asked: the empty-key fix, its test, and the doc line. Compared file by file
with v6's patch (ignoring `index` lines), 17 of 21 files are identical. Four changed:

| File | Change |
|---|---|
| `crates/server/src/multipart.rs` | the fix: a guard in `list_uploads` (`:246-251`), the error it returns (`empty_key`, `:299`), one module-doc paragraph (`:84-95`) |
| `crates/gateway-s3/src/multipart_listing.rs` | no production code change. A module-doc section *The empty key* (`:34-43`), a comment where the empty `key-marker` is dropped (`:204-206`), and one unit test (`:479`) |
| `docs/design/architecture/06-runtime-view.md` | `:100`: three sentences on the empty key, three on the order of one key's uploads |
| `crates/server/tests/s3_multipart_uploads_listing.rs` | one new test (`:1471`) and two helpers (`:235`, `:376`) |

I also wrote one file outside the three artifacts: `review-rejected.md` (see "The ordering
finding" below). Delete it if you did not mean the builder to write it.

## The bug

An upload on a bucket's empty key made the listing repeat one page forever. I reproduced it on
v6's code with a throwaway probe (removed again; log in scratch,
`pdca-builder-1193-v7-probe-prefix.log`). One upload on the empty key, one on `after-a`,
`max-uploads=1`, each request built from the previous answer's markers:

```
page 1 (max-uploads=1):                                      [("", e9fc…)] truncated, next ("", e9fc…)
page 2 (max-uploads=1&key-marker=&upload-id-marker=e9fc…):   [("", e9fc…)] truncated, next ("", e9fc…)
page 3 (same request):                                       [("", e9fc…)] truncated, next ("", e9fc…)
page 4 (same request):                                       [("", e9fc…)] truncated, next ("", e9fc…)
```

Cause: `UploadsQuery::parse` reads an empty `key-marker` as no marker
(`crates/gateway-s3/src/multipart_listing.rs:207`), and S3's rule drops an `upload-id-marker` that
has no `key-marker` beside it (`:209-210`). So the request that resumes after `("", id)` is read
as "start from the beginning".

How such an upload comes to exist: the S3 front door cannot make one (`/b/` is the bucket's own
path, `crates/gateway-s3/src/routing.rs:289-294`). But `Gateway::create_multipart_upload("b", "")`
succeeds (the reviewers' point, and the new test does exactly that), and the session decoder
accepts the target `b/`, so a restore or a hand edit can leave one too.

## The fix, and why this one of the two the sign-off allowed

The sign-off allowed either: (A) keep a non-empty `upload-id-marker` when `key-marker` is present
but empty, or (B) refuse an empty-key session loudly, as the foreign-clock case does. I built
**(B)**.

`crates/server/src/multipart.rs:246-251`, inside the arm for a session the listing names:

```rust
if object_key.is_empty() {
    return Err(empty_key(&upload_id, session.object()));
}
```

`empty_key` (`:299`) builds the error, in the same shape as `foreign_clock` (`:284`). It names
the upload id, the target (`"b/"`) and the operator's command (`wyrd mpu abort --upload-id …`).
The wire answers `500 InternalError` and logs the text, through the path the foreign-clock error
already uses (`gateway_error_response`). The check sits where the foreign-clock check sits, so a
session the listing does not name (`Aborting`, `Completed`, another bucket's) fails nothing. Once
the operator's abort has fenced the upload, it is `Aborting` and the bucket lists again.

**Why not (A).** Cost is not the reason: (A) is the smaller change, 5 lines in one function:

```rust
-let key_marker = single(query, "key-marker")?.filter(|marker| !marker.is_empty());
-let upload_id_marker = single(query, "upload-id-marker")?
-    .filter(|marker| !marker.is_empty() && key_marker.is_some());
+let sent_key_marker = single(query, "key-marker")?;
+let upload_id_marker = single(query, "upload-id-marker")?
+    .filter(|marker| !marker.is_empty() && sent_key_marker.is_some());
+let key_marker =
+    sent_key_marker.filter(|marker| !marker.is_empty() || upload_id_marker.is_some());
```

The reason is that (A) fixes one of three ways a client can resume that page. I applied exactly
that diff, switched my guard off, and ran a probe (script and log in scratch,
`pdca-builder-1193-v7-alt-probe.*`; the tree was restored and compared byte for byte afterwards):

| The client's next request | Under (A) |
|---|---|
| `key-marker=&upload-id-marker=<id>` (both markers sent back) | advances to `after-a`: fixed |
| `upload-id-marker=<id>` (the empty `key-marker` left out) | page 1 again, truncated: still loops |
| `key-marker=` (paging by key marker alone, which the brief's leg B supports) | page 1 again, truncated: still loops |

The last two cannot be fixed without making a lone `upload-id-marker`, or an empty `key-marker`,
mean something S3 does not: S3's marker pair has no way to say "after the empty key". The
brief's invariant is "every page a client receives either lets it resume without loss or
repetition or is refused", so I chose the refusal, which holds for every client. Two more points
for (B): under (A) the listing would show an upload that no S3 request can abort (`DELETE
/b/?uploadId=…` is `400`, the new test checks it), and (B) is the pattern you kept for the
foreign clock.

On the second row: I recall that minio-go builds its query with `key-marker` only when the
marker is non-empty, which would make it that client. That is from memory; I did not check it
here.

**What (B) costs, so you can overrule it:** while an `Open` or `Completing` upload sits on a
bucket's empty key, that bucket's listing is `500` for every request, also ones whose page would
not name it (a `prefix`, a later marker), until an operator aborts the upload. That is the same
blast radius as the foreign clock. It is also strict on a read path, where AGENTS.md's ADR-0045
line says contextual checks are "liberal on read". I judged that a page that cannot be resumed
is worse than a refused one, and the foreign-clock check sets the precedent in this function.
Switching to (A) is the 5-line diff above plus removing the guard, and the new test's `500`
expectations would become paging expectations.

**Not changed, and you may want an issue for it:** `Gateway::create_multipart_upload` still
accepts an empty key (`crates/server/src/multipart.rs:133`, #668's code). Refusing it there
would stop the only in-process way to make such an upload, but it is #668's verb and the seam
has no refusal arm that fits (the brief puts `MultipartRefusal` out of scope). The listing check
is needed either way, for records that arrive by restore or hand edit.

**The wire crate.** `multipart_listing.rs` has no code change. Its paging is correct as long as
no listed upload has an empty key, and the only implementer of the seam that lists uploads is
the composition root (I searched: every other `impl MultipartGateway` is a test double with the
default body). The new module-doc section (`:34-43`) and the comment at `:204-206` say what the
empty `key-marker` reading depends on and where that is enforced.

## The test

`crates/server/tests/s3_multipart_uploads_listing.rs` (the bundle's copy is byte-equal to the
worktree's), 11 tests (was 10).

New test `an_upload_on_the_empty_key_fails_the_listing_and_never_repeats_a_page` (`:1471`), in
section (B). It is the "paging leg with an empty-key upload followed by another key":

1. Three uploads on two keys (`after-a` twice, `after-b`) through the real front door, one in
   `b2`. `b` lists them.
2. A `Completed` session on the empty key (`:1482`): `b` still lists. A session no listing
   names fails nothing.
3. An `Open` upload on the empty key, made by `create_on_empty_key` (`:376`), which calls the
   served gateway's own `create_multipart_upload(bucket, "", None)` and checks the stored target
   is `b/` (`:1492`). Then eight requests (`:1498-1528`), each `500 InternalError` with no
   `<Upload>`, no `<IsTruncated>` and no next markers: the whole listing; `max-uploads=1` (the
   page that looped); the same with `encoding-type=url`; `max-uploads=1&key-marker=`; a prefix
   and a marker that would not name the upload; and the two requests a client would resume that
   page with (`key-marker=&upload-id-marker=<id>` and `upload-id-marker=<id>` alone).
4. The gateway's error names the upload id, `"b/"` and `wyrd mpu abort` (`:1534`).
5. `b2` still lists (`:1543`). No listing sent a commit.
6. `DELETE /b/?uploadId=<id>` is `400 InvalidArgument` and the session bytes are unchanged
   (`:1561`): no client can abort it.
7. The operator's abort (`operator_fences`, `:235`, which calls
   `wyrd_core::multipart::abort::operator_abort`, the function `wyrd mpu abort` runs,
   `crates/server/src/cli/mpu.rs:141`) fences it. `b` lists again, and `page_through` with
   `max-uploads=1` gives each upload once on three pages (`:1572-1587`).
8. A `Completing` session on the empty key fails the listing the same way, until the operator's
   abort fences it (`:1591-1608`).

The fixture makes the upload through the production Create, not by editing bytes. (My first
draft rewrote the record's `object` field; I replaced that when I saw the seam's Create takes
the empty key.)

Also new, in the wire crate: unit test `a_refusal_answers_the_status_it_holds`
(`crates/gateway-s3/src/multipart_listing.rs:479`). It is for the one mutant round 6's C5 gate
reported missed (`iteration-v6/gate-logs/C5-mutants.log:13`: "replace `ParameterRefusal::response`
with `Default::default()`"). That gate runs only the mutated crate's tests, and the tests that
read those responses are in `crates/server/tests`. The new test calls `response()` in
`wyrd-gateway-s3` itself.

### Mutants, run one at a time, then restored

Each was a scripted edit. The source file was restored after each batch and checked against its
SHA-256 ("OK") or with `cmp`. Scripts and one log per mutant are in scratch
(`pdca-builder-1193-v7-mutant*`).

| # | Mutant | Result |
|---|---|---|
| M1 | no guard (v6's code) | red at `Reply::expect` (`:473`): `left: (200, None)`, `right: (500, Some("InternalError"))`, the body showing `<Key></Key>`. 10 passed, 1 failed |
| M2 | guard before the state check, so a `Completed` session fails too | red: `ListMultipartUploads of b` got `500`, wanted `200` (step 2) |
| M3 | skip the upload silently (`continue`) | red at the first `500` expectation: got `200` |
| M4 | error text without the upload id | red at `:1535`: "the error names e29d…" |
| M5b | guard applied to every bucket's sessions | red: `ListMultipartUploads of b2` got `500`, wanted `200` (step 5) |
| M6 | `ParameterRefusal::response` returns `Default::default()` | red in the new unit test: `left: 200`, `right: 400` |

Two honest notes. My first tries at M3, M4 and M6 did not compile (dead code and unused-variable
errors, which this workspace denies), so they proved nothing; the rows above are the reruns in a
form that builds. And my first M5 was caught by the same assertion as M2, so it showed nothing
new; M5b is the version that isolates the other-bucket property.

Mutants from rounds 3 to 6 were not rerun. Those lines are unchanged and their tests are green.

## Red → green (the named test)

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `11 passed; 0 failed`.
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the split
  C4-verify makes), then the same command. The file **compiled** on the base and ran
  `0 passed; 11 failed`, every failure an assertion. Ten fail at `:473` (`Reply::expect`) with
  `left: (501, Some("NotImplemented"))` against `right: (200, None)` (nine tests) or `right:
  (503, Some("ServiceUnavailable"))` (E's undeclared half). Leg D fails at `:486`
  (`expect_message_naming`): its first `501` matches, but the base's message names `uploads`, not
  `` `delimiter` ``.
- **RED against v6 (this round's change only):** with the new test added to v6's code, `10
  passed; 1 failed`, the failure being M1 above.
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched.
- `./engine/scripts/run-verify.sh --classify results/issue_1193/patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; `CRATE crates/gateway-s3`,
  `crates/server`, `crates/validate`.

The project has no single-test subcommand (`cargo xtask` offers `ci`, `dst`, `integration`, …;
`engine/xtask.sh` only forwards to it). So for the single-file runs I used the `cargo test`
command `run-verify.sh` runs (`engine/scripts/run-verify.sh:441`), bounded with `timeout 1500`. I
did not run `run-verify.sh` itself: it resets the lane's shared verify worktree that Check's
C4-verify uses. The full gate went through the project's runner (below).

## Refute your own test

- **(a) Genuine red?** Yes, twice over. With the whole fix reverted the file builds on the base
  and all 11 tests fail by assertion. That alone does not show the new assertions bind, because
  the base answers `501` to everything. So I also ran the new test against v6's code, which
  serves the listing: it fails there (`200` with `<Key></Key>` where `500` is wanted), and
  mutants M2 to M5b each turn it red for a different assertion.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parse and paging, and the composition root's
  `list_uploads` (`crates/server/src/multipart.rs:215`). The empty-key upload is opened by that
  same served gateway's `create_multipart_upload`, and ended by core's `operator_abort`, the
  function the operator command runs. The only double is the metadata backend,
  `RedbMetadataStore::in_memory`, behind a forwarding `Shared` that counts commits and reverses
  scan order.
- **(c) Fixture includes the fault?** Yes. The fault is a listed upload on the empty key with
  other keys after it. The fixture has exactly that, `Open` and then `Completing`, plus a
  `Completed` one as the control, and it sends the very requests that looped before the fix
  (`max-uploads=1`, then the resume request with the markers that page gave). The earlier
  rounds' faults all stay in the file (see v6's list: undecodable records, a non-root parent, a
  second bucket on the same key, page breaks inside one key, the U+0001 key, repeated empty
  delimiters, a reversed scan, foreign-clock sessions, future-stamped sessions, the undeclared
  reaper).

## The three items you settled

1. **Order within one key** stays key, then upload id. I changed no code. The doc line is in
   `docs/design/architecture/06-runtime-view.md:100`: "Uploads on the same key are therefore
   listed in upload-id order, the order the gateway's seam returns and the marker pair resumes
   by. AWS S3 lists them by initiation time. This is an accepted deviation: upload ids here are
   random and carry no time order, so a client that needs a key's uploads oldest first sorts
   them by `Initiated`." I do not know the tracking issue's number, so the doc names none; add
   it if you want it there.
2. **Foreign-clock refusal** kept as it was. No seam type change.
3. **`<Initiated>`** kept as stored, uncapped.

### The ordering finding and `review-rejected.md`

Your carry-forward says the T4 ordering finding "is to be recorded as rejected with that
reason". v6's notes had asked you for that decision and said the builder would not make it. I
read your answer as the decision, and recorded it where the gate reads it:
`results/issue_1193/review-rejected.md`, six rows. All six are the one decision. The gate
matches a row by file, class and a phrase from the finding's text, and the reviewers have worded
this finding two ways (round 5: "ahead of older uploads sharing the same key … ordered by
initiation time"; round 6: "before older uploads of the same key … initiation-time ordering"),
so there are three phrases (`older uploads`, `ordered by initiation time`, `initiation-time
order`) for each of the two files the order is made in (`multipart_listing.rs:317`, the `page`
call, and `crates/server/src/multipart.rs:272`, the sort).

I checked the rows with the gate's own `load_rejected` / `is_rejected`: both past wordings of
the ordering finding match; the empty-key finding and round 5's `<Initiated>` finding ("S3
defines it as the actual initiation time") do not. I kept the phrases off the bare words
"initiation time" for that reason.

I recorded nothing else. If you meant to write this file yourself, delete it; the gate will then
block on the ordering finding again until you record it.

## Gate status and a harness note

- `C4-diff-cov` has failed every round with "patch.diff does not apply on origin/main". That is
  not a patch defect: this patch needs #668 (PR #1187, open), and that row does not get the
  stacked base. C4-verify, which does, passed every round. It will keep failing this way until
  #668 merges or the row gets the stacked base. A harness/config question, not build work.
- `C5-mutants` (advisory) reported 1 missed of 40 in round 6. That mutant is M6 above and the
  new unit test catches it.
- No external dependency was missing: `typos` and the docs renderer ran inside the full gate.

## Deferred findings (not build work)

`deferred-findings.json` is empty this round (`{"items": []}`). The items v6's notes listed
stand as you settled them above. One open product call carried from round 6 that the sign-off
did not mention: an upload stamped past year 9999 is listed with no `<Initiated>` (v6 notes,
kept in `iteration-v6/build-notes.md`); unchanged here.

## Decisions carried from iterations 1–6 (unchanged unless marked)

1. Parameters are read before the reaper gate, as #668's Create key-length check is. So
   `?uploads&delimiter=/` is `501` and a bad `max-uploads` is `400` whatever the deployment
   declares.
2. Parameters come from the decoded query (`DecodedQuery::values`), not ListObjects' raw
   `query_param`, so `d%65limiter=/` is not silently ignored.
3. `delimiter` goes through `single()` like every other parameter: sent twice is `400`, empty
   values included; one non-empty value is `501`.
4. `max-uploads=0` is refused `400`: an empty page would claim "no uploads" while uploads exist.
5. A torn record fails every bucket's listing (`500`), never skipped (ADR-0045, rubric "absent or
   unsupported entries").
6. `scan(MPU_PREFIX)`, not `scan_page`: admission bounds live sessions under `SCAN_CAP / 2`, and
   `scan` fails loud past the cap.
7. `<Initiated>` is the session's `created_at_millis`, shown only for a session stamped under
   `WALL_CLOCK_SOURCE`, and shown as stored: no cap, no clock read, no `Date` header set by the
   listing. A time past year 9999 is left out.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind.
9. `<Initiated>` is pinned to the stored `created_at_millis` cut to whole seconds; the test's
   store scans in descending order so both sort keys matter.
10. A foreign-clock session the listing would name fails that bucket's listing `500`.
11. **New this round.** A session the listing would name on the bucket's empty key fails that
    bucket's listing `500`, in the same place and the same way as item 10.

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single`, `page_size`
(takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared surface with
#1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and `Served` /
`served` in `crates/gateway-s3/src/multipart.rs`.

ListParts has both clock questions (`ListedPart::modified` is "epoch millis" too,
`crates/gateway-core/src/lib.rs:602`), so it needs the `clock_source()` check `list_uploads` has
and a decision on capping `<LastModified>`. It does not have the empty-key question for its own
paging: `part-number-marker` is a number, and a part number is never 0. But ListParts on an
upload whose key is empty cannot be asked for through the front door at all, for the same
routing reason.

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), bounded with
`timeout 6600`, run once on the final tree: `xtask ci: all checks passed`, exit 0. Steps it
reported: `typos`, `lint_docs: OK`, `render_site` (100 pages, link audit OK), `cargo fmt --all --
--check`, `cargo clippy --workspace --all-targets`, build, `cargo test --workspace` (247 `test
result: ok` lines, no failed test; the named file: `11 passed; 0 failed`, 1.15 s; the new unit
test `multipart_listing::tests::a_refusal_answers_the_status_it_holds ... ok`), `cargo-machete`,
`cargo deny` (advisories, bans, licenses, sources; the all-features advisories run too:
`advisories ok`), `xtask conformance`, `xtask statics`, `deploy-guard`, and the DST crate under
`--cfg madsim` (clippy and tests).

After that run I reverted and re-applied the patch twice (the RED leg and the option-(A)
probe). Each time `git diff HEAD | cmp - <the diff the gate ran on>` matched, so the tree the
gate passed is the tree in `patch.diff`. Also: `git apply --check -R patch.diff` succeeded,
`git diff HEAD --check` found no whitespace errors, `cargo fmt --all -- --check` is clean, and
the bundle's test copy equals the worktree's.

The commit hooks' formatter is `cargo fmt`, which the gate ran in check mode and which I also ran
after each edit.

## Scratch and worktree state

This round wrote 21 files under `$PDCA_SCRATCH`, all named `pdca-builder-1193-v7-*`: test and
gate logs, one log per mutant, four small scripts, two `.orig` copies and a checksum used to
restore mutated files, and the candidate diff. The gate also left its docs render there
(`wyrd-docs-build-663022`). I deleted nothing: the harness reclaims the scratch root, and the
builder's rules say no `rm` is the builder's to run.

The worktree's index holds two intent-to-add entries (`git add -N`) for the two new files, as in
earlier rounds. Nothing is staged or committed, nothing was pushed, and no PR was opened or
touched.
