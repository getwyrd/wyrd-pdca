# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 5

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (new files added with
  `git add -N`): 21 files, 2,880 lines. It applies to `main` only once #668 is on it
  (`Depends on: 668`).

## What this iteration changes

I applied iteration 4's patch (`iteration-v4/patch.diff`, clean on `f3bca21`) and fixed the
round-4 carry-forward. Compared file by file with v4's patch (ignoring `index` lines), 17 of 21
files are identical. Four changed:

| File | Change |
|---|---|
| `crates/server/src/multipart.rs` | the clock check in `list_uploads` (`:230-247`), `foreign_clock` (`:259-271`), module doc (`:71-82`, `:91-92`) |
| `crates/gateway-s3/src/multipart_listing.rs` | doc comment only (`:284-288`); no code line moved |
| `docs/design/architecture/06-runtime-view.md` | three sentences added to the ListMultipartUploads paragraph (`:100`) |
| `crates/server/tests/s3_multipart_uploads_listing.rs` | one new test, a stricter `<Initiated>` helper, a `restamp` helper |

### Finding 1 (C5 + T4, one defect): a logical clock's stamp was shown as a 1970 date

`list_uploads` set `initiated: session.created_at_millis()` whatever the session's
`clock_source()`. `SessionRecord::created_at_millis` is in the units of the clock the record
names (`crates/core/src/multipart/session.rs:455`), and the seam promises epoch milliseconds
(`crates/gateway-core/src/lib.rs:612`). A canonical session at logical millisecond 1,000 listed
`<Initiated>1970-01-01T00:00:01.000Z</Initiated>`.

Fix (`crates/server/src/multipart.rs:230-247`): inside the `Listed` arm, before the entry is
built, a session whose `clock_source()` is not `WALL_CLOCK_SOURCE` returns `Err(foreign_clock(..))`.
The front door answers that `500 InternalError` (`gateway_error_response`,
`crates/gateway-s3/src/error.rs:161`) and logs the error text at `error` level. The text names the
upload id, its `<bucket>/<key>`, the clock name, and `wyrd mpu abort --upload-id <id>`
(`:263-270`). The client sees only the generic `500` message, as for every other internal error.

This is what the carry-forward asked for: "Check `clock_source()` against `WALL_CLOCK_SOURCE`
before constructing the entry; return an explicit error for an unconvertible timestamp and cover
that case with a canonical foreign-clock record."

Where the check sits matters, and the test pins each edge:

- **Only for a session the listing would name.** Another bucket's foreign session does not fail
  this bucket's listing, and a foreign `Aborting` or `Completed` session fails nothing: neither is
  shown, so no time is made up. A torn record is different (it still fails every bucket, decision
  5 below) because it cannot be attributed to a bucket; a foreign-clock record decodes, so it can.
- **For both listed states**, `Open` and `Completing`.
- **Whatever `prefix` or page the request asks for.** The seam returns the bucket's whole set and
  the front door pages it, so `list_uploads` cannot know which entries a page will show. A request
  whose page would not name the foreign upload still gets `500`. The runtime-view doc says so and
  the test pins it (`prefix=wall`, `key-marker=foreign`).
- **How it clears.** An abort moves the session to `Aborting`, which no listing names. The S3
  AbortMultipartUpload works for an `Open` one (the test does this); `wyrd mpu abort` works for
  `Open` and `Completing`. The reaper already alarms on such a session every pass and never judges
  it (`crates/custodian/src/reaper.rs:882-912`).

**Alternative: leave `<Initiated>` out and keep listing the upload.** This is the "clean fix" two
reviewers described, and the rubric's serialization-identity line reads that way too ("absent
timestamps are omitted from responses"). It needs `ListedUpload::initiated` to become
`Option<u64>`. Its cost is small, about 5 lines in 3 files:

```diff
 crates/gateway-core/src/lib.rs:612-613
-    /// When the upload was created (epoch millis).
-    pub initiated: u64,
+    /// When the upload was created (epoch millis); `None` when its stamp is no wall-clock reading.
+    pub initiated: Option<u64>,
 crates/server/src/multipart.rs (the entry)
-    initiated: session.created_at_millis(),
+    initiated: (session.clock_source() == WALL_CLOCK_SOURCE).then(|| session.created_at_millis()),
 crates/gateway-s3/src/multipart_listing.rs:335
-    shown_modified(Some(upload.initiated), now_secs)
+    shown_modified(upload.initiated, now_secs)
 crates/gateway-s3/src/multipart_listing.rs:358 (unit-test helper)
-    initiated: 0,
+    initiated: Some(0),
```

I did **not** reject it on cost: it is smaller than what I shipped (about 20 production lines in
one file). I did not ship it because it changes a seam type, the brief keeps the seam out of scope
("the trait and `MultipartRefusal` (no new arm)"), the reviewers themselves tagged that route
`[human]` in `deferred-findings.json`, and the carry-forward names the explicit error as the build
work. The two routes are compatible: if you allow the seam change later, the `Err` at `:234-240`
becomes `initiated: None`, and the new test's `500` expectations become "listed, no `<Initiated>`".
Both remove the made-up date. The difference is what a client sees while such a session exists:
a failed listing for that bucket (shipped) or a listing with one entry that has no date (the
alternative). **This is a product call for the human**; the shipped behaviour is the fail-closed
one.

Docs that claimed more than the code did, now corrected: the module doc
(`crates/server/src/multipart.rs:71-82`, was "the only production writer"), the response doc
(`crates/gateway-s3/src/multipart_listing.rs:284-288`), and the runtime view
(`docs/design/architecture/06-runtime-view.md:100`).

Clock rule (ADR-0009): the listing makes no clock read of its own. It hands on a session's stamp
as a wall-clock time only when the session names the wall clock, so the cap in `shown_modified`
(`multipart_listing.rs:335`) now always compares two wall-clock readings.

### Finding 2 (T4 Contribution): closed or rejected alternatives

The reviewer could not establish that no declined implementation is being repeated. I searched
getwyrd/wyrd with `gh` (read-only) on 2026-12-11:

- `gh pr list --state closed --search "ListMultipartUploads … is:unmerged"`: none.
- Closed-unmerged PRs matching `multipart`, `uploads listing`, `list uploads`, `508`, `669`: one
  hit, #647 ("segmented chunk maps beyond one value", closed 2026-07-30).
- All closed-unmerged PRs among the last 300 closed: 18. Seventeen are dependabot bumps. The
  other is #647 again.
- #647's 50 files share two paths with this patch (`crates/server/src/lib.rs`,
  `docs/design/architecture/06-runtime-view.md`) and touch nothing under `crates/gateway-s3` and
  no listing. It is a chunk-map change, not a declined version of this verb.
- All PRs mentioning ListMultipartUploads: #1187 (open, #668) and #1042 (merged, the validate
  probes).

So no closed or declined PR implements this listing. This is evidence for the human; the
reviewer does not see this file, so the same check may show as open again in T4 unless the
reviewer reruns it.

### The test

`crates/server/tests/s3_multipart_uploads_listing.rs` (the bundle's copy is byte-equal to the
worktree's), 9 tests (was 8).

1. New test `an_upload_stamped_by_another_clock_is_never_listed_with_a_made_up_time` (`:990`):
   - a foreign-clock `Completed` session is in the bucket from the start and fails nothing
     (`:1003-1014`);
   - a foreign-clock `Completing` session → `500 InternalError`; stamped by the wall clock again it
     is listed (`:1016-1033`);
   - a foreign-clock `Open` session at logical ms 1,000 → `500 InternalError` on five requests: the
     whole listing, `max-uploads=1`, `encoding-type=url`, `prefix=wall`, `key-marker=foreign`. Each
     answer shows no `<Upload>`, no `<Initiated>` and no `1970` (`:1035-1061`);
   - the error the gateway answers the front door names the upload id, `"b/foreign"`, `"logical"`
     and `wyrd mpu abort` (`:1062-1078`). The test reads it from the same `Gateway` object
     `serve_s3` serves (`Served::gateway`, `:268`, an `Arc` clone made in `serve`, `:312`);
   - `b2` still lists (`:1079-1083`); no listing sent a commit (`:1084`);
   - after `DELETE /b/foreign?uploadId=…` (`204`) the session is `Aborting`, still foreign, and
     `b` lists again (`:1086-1111`).
2. `Shared::restamp` (`:161`) rewrites the one `"created_at_millis":N,"clock_source":"…",` pair,
   checks the result decodes as canonical, and commits it with a `require` on the old bytes.
   `backdate` (`:186`) is now `restamp` with the wall clock.
3. `expect_initiated_as_created` (`:382`) now also asserts the listed upload's record names
   `WALL_CLOCK_SOURCE` (`:385-390`). The reviewer noted the old helper "locks the current
   behaviour in"; it now does the opposite. It runs on every page `page_through` reads and every
   `listed()` call.

`FOREIGN_CLOCK` is `"logical"`, the spelling core's own tests use
(`crates/core/tests/multipart_abort.rs:1471`).

### Mutants, run one at a time against the named test, then restored

Each was a scripted edit to `crates/server/src/multipart.rs`. The file was restored after each
batch and its SHA-256 compared with the original ("restored byte-equal: True" each time). Where
removing the check left `foreign_clock` unused, the mutant carried `#[allow(dead_code)]`, so the
**test** judged it, not the compiler (round 2's reviewer flagged mutants that "only died through
`dead_code`").

| # | Mutant | Result |
|---|---|---|
| M1 | no clock check (v4's behaviour) | red, `:431`: `left: (200, None)`, `right: (500, Some("InternalError"))`. Before the `Completing` step was added, the same mutant printed the reviewer's exact observation: `<Key>logical</Key>…<Initiated>1970-01-01T00:00:01.000Z</Initiated>` |
| M2 | skip the upload (`continue`) | red, `:431`: `200` with the upload left out, expected `500` |
| M3 | check before the state match (any in-bucket foreign session fails) | red, `:431`: `500` on the first listing, over the foreign `Completed` session; expected `200` |
| M4 | check before the bucket filter (a listed foreign session fails every bucket) | red, `:431`: `b2` answers `500`, expected `200` |
| M5 | check `Open` sessions only | red, `:431`: the foreign `Completing` upload is listed `200`, expected `500` |
| M6 | generic error text | red, `:1074`: "the error names 7e0bee…: multipart list uploads: a session is stamped under another clock" |
| M7 | check `Completing` sessions only | red, `:431`: the foreign `Open` upload's listing answers `200`, expected `500` |

Round 3's mutants (the `<Initiated>` value, the sort keys) were not rerun; those lines and their
tests are unchanged and the suite is green.

## Red → green (the named test)

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `9 passed; 0 failed`.
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the split
  C4-verify makes), then the same command. The file **compiled** on the base and ran
  `0 passed; 9 failed`, every failure an assertion. Eight fail at `:431` (`Reply::expect`) with
  `left: (501, Some("NotImplemented"))` against `right: (200, None)`, or `right: (503,
  Some("ServiceUnavailable"))` for E's undeclared half. Leg D fails at `:444`
  (`expect_message_naming`): its first `501` matches, but the base's message names `uploads`, not
  `` `delimiter` ``.
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched.
- `./engine/scripts/run-verify.sh --classify results/issue_1193/patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; `CRATE crates/gateway-s3`,
  `crates/server`, `crates/validate`.

The project has no single-test subcommand (`cargo xtask` offers `ci`, `dst`, `integration`, …;
`engine/xtask.sh` only forwards to it). So I ran the `cargo test` command `run-verify.sh` runs,
bounded with `timeout 1500`. I did not run `run-verify.sh` itself: it resets the lane's shared
verify worktree and branch that Check's C4-verify uses.

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted the file builds and all 9 tests fail by
  assertion (above). On the base the new test fails at its first listing (`501`, the base serves
  no listing at all), so the base alone does not show the clock check binding. The mutants do:
  with everything else in place, M1–M7 each turn the new test red, and M1 is exactly the v4 code
  this round was sent back for.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parse, paging and XML rendering, and the composition
  root's `list_uploads` (`crates/server/src/multipart.rs:200`). The error-text check calls
  `list_multipart_uploads` on the same `Gateway` object the server holds, not a second one. The
  only double is the metadata backend, `RedbMetadataStore::in_memory`, behind a forwarding
  `Shared` that counts commits and reverses scan order (an order the trait allows).
- **(c) Fixture includes the fault?** Yes. The fixture holds the fault the reviewer named: a
  canonical session record under clock source `"logical"` at millisecond 1,000, in each of the
  three places it can sit (`Open`, `Completing`, `Completed`), and after the abort, `Aborting`. It
  is planted as bytes `decode_session_record` accepts, with a wall-clock upload beside it in the
  same bucket and another in `b2`, so "fail", "skip" and "fail everything" are told apart. The
  v1–v4 faults stay: Completed and Aborting sessions, a second bucket with a session on the same
  key, undecodable records, a session under a non-root parent, page breaks inside one key's
  uploads, the U+0001 key, repeated empty delimiters, echoed markers, a backdated session, a
  reversed scan, and a gateway with the reaper variable unset.

## Gate status and a harness note

- `C4-diff-cov` has failed every round with "patch.diff does not apply on origin/main". That is
  not a patch defect: this patch needs #668 (PR #1187, open), and that row does not get the
  stacked base (`verifies_base = false` in `pdca.toml`, so `run-diff-cov.sh` takes `origin/main`
  from `run-verify.sh --print-base`). C4-verify, which does get the stacked base, passed every
  round. The row will keep failing this way until #668 merges or the row gets the stacked base.
  This is a harness/config question for the human, not build work.
- No external dependency was missing: `typos` ran, and the docs renderer ran inside the full gate.
- Full gate result is at the end of this file.

## Deferred findings (not build work)

`deferred-findings.json` holds items for the human. None asks for a further code change here:

- The release-ordering obligation (#1187 must merge first; #625 still open; the brief's sign-off
  obligation).
- Two plan-level items the brief's revision pass already answered (second bucket and `prefix`
  legs are in A/B; `Conflicts with: 1194` is set).
- The two `<Initiated>` items: fixed this round by the explicit error. The `Option<u64>` route
  they describe is the product call above.
- Sorting one key's uploads by upload id, not by initiation time: the seam's contract
  (`crates/gateway-core/src/lib.rs:682`, `:835`) and what the pair of markers resumes by. Changing
  only the sort would lose or repeat uploads across a page break. Unchanged.
- C5's mutation-evidence row is scheduled for the settled round. The hand-run mutants above are
  not a substitute for it.

## Decisions carried from iterations 1–4 (unchanged)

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
7. Clock: `<Initiated>` is the session's `created_at_millis`, shown only for a session stamped
   under `WALL_CLOCK_SOURCE` (new this round), capped at the response's one `epoch_secs_now()`
   reading, which also renders `Date`.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind (`05-building-block-view.md:137` says so).
9. `<Initiated>` is pinned to the stored `created_at_millis` cut to whole seconds, with one upload
   backdated to 2001 so a "now" answer cannot pass; the test's store scans in descending order so
   both sort keys matter.

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single`, `page_size`
(takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared surface with
#1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and `Served` /
`served` in `crates/gateway-s3/src/multipart.rs`.

**ListParts has the same clock question.** `ListedPart::modified` is also "epoch millis"
(`crates/gateway-core/src/lib.rs:602`), and a part's `committed_at_millis` is stamped under its
session's clock. A foreign-clock session's parts would list 1970 dates unless ListParts checks
`clock_source()` the way `list_uploads` now does (`crates/server/src/multipart.rs:234`). The
test file's `restamp`, `expect_initiated_as_created` and the reversed-scan `Shared` are models for
it.

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), bounded with
`timeout 6600`, run on the final tree: `xtask ci: all checks passed`, exit 0. Steps it reported:
`typos`, `lint_docs: OK`, `render_site` (100 pages, link audit OK), the gitlink / unsafe /
blackbox guards, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`, build,
`cargo test --workspace` (247 `test result: ok` lines, 0 `FAILED`; the named file: `9 passed`),
`cargo-machete`, `cargo deny` (advisories, bans, licenses, sources; the all-features advisories
run too: `advisories ok`), `xtask conformance`, `xtask statics`, `deploy-guard`, and the DST crate
under `--cfg madsim` (clippy and tests).

I started this gate twice before and stopped my own run each time to make a further edit (a doc
sentence, then the `Completing` and error-text checks in the test), so neither partial run is
evidence. The run above is the only one that counts, and nothing changed after it: `git diff HEAD
| cmp - patch.diff` matched, `git apply --check -R patch.diff` succeeded, `git diff HEAD --check`
found no whitespace errors, and the bundle's test copy equals the worktree's.

Scratch: the gate's log is `$PDCA_SCRATCH/pdca-builder-1193-xtask-ci.log` (one file, about 4,700
lines). I left it in place for the harness to reclaim with the rest of the scratch root.
