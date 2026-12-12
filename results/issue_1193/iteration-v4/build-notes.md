# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 4

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (new files added with
  `git add -N`): 21 files. It applies to `main` only once #668 is on it (`Depends on: 668`).

## What this iteration changes

I applied iteration 3's patch (`iteration-v3/patch.diff`, clean on `f3bca21`) and fixed the two
findings in the round-3 carry-forward. **Only the test file changed.** I compared each file's
hunks with v3's patch (ignoring `index` lines): 20 of 21 files are identical, and the one that
differs is `crates/server/tests/s3_multipart_uploads_listing.rs`. No production line moved, so
every production `path:line` from v3 still holds.

### Finding 1: `<Initiated>` was not pinned

The old check only asked that `<Initiated>` start with `20`. A mutant that set
`initiated: u64::MAX` (`crates/server/src/multipart.rs:222`) survived, because `shown_modified`
(`crates/gateway-s3/src/multipart_listing.rs:332`) caps a future time at the response's clock,
so every upload showed "now".

Fix, in `crates/server/tests/s3_multipart_uploads_listing.rs`:

1. `Served::expect_initiated_as_created` (`:353`): for each `<Upload>`, read the session back from
   the store by its upload id (`Shared::record`, `:145`, which is `Shared::session` +
   `decode_session_record`) and assert `<Initiated>` equals `iso8601_seconds(created_at_millis)`
   exactly. This is the reviewer's suggested fix.
2. `iso8601_seconds` (`:480`) builds the expected string from `format_amz_date`, a public base
   function the file already imports (SigV4's `YYYYMMDDThhmmssZ`), with the separators and
   `.000Z` put in. It is not the production `listing::iso8601` (that is `pub(crate)`), so the
   test does not check production against itself.
3. The check runs on every page `page_through` reads (`:699`), on every `listed()` call (`:345`),
   and on leg A's first listing (`:808`).
4. **Why the reviewer's fix alone is not enough.** If a session is created in the same second the
   listing answers, "now" and the creation time render as the same whole second, so the
   `u64::MAX` mutant could still pass by timing. Leg A now backdates its `Open` session to
   `1_000_000_000_123` ms with a new `Shared::backdate` (`:151`, rewrites the one
   `"created_at_millis":N,` field, checks the result decodes as canonical, and commits it with a
   `require` on the old bytes) at `:790`. Leg A then asserts that upload shows the literal
   `2001-09-09T01:46:40.000Z` (`:810`). That value is far from any "now", it is 123 ms past a
   whole second (so truncation is checked), and it is a fixed literal (so it also checks
   `iso8601_seconds` itself).

   The session record has no cross-field rule on `created_at_millis`
   (`crates/core/src/multipart/session.rs:754-795`), so a backdated record is canonical.

### Finding 2: the upload-id sort key was not tested

Removing `.then_with(|| a.upload_id.cmp(&b.upload_id))` (`crates/server/src/multipart.rs:231`)
passed every test, because redb's `scan` returns `mpu:<id>` keys in upload-id order and a
stable sort keeps that order. The trait leaves scan order unspecified
(`crates/traits/src/lib.rs:1353`).

Fix: the test's `Shared::scan` (`:88-91`) now returns its pairs in **descending** key order. Leg
B's doc and the module doc say so. Every caller of `scan` through this store gets that order;
Create and Abort still pass, so nothing else in those paths depends on scan order.

### Mutants, run one at a time against the named test, then restored

Each was a hand edit to `crates/server/src/multipart.rs`. The file was restored from a copy after
each run and compared byte for byte (`cmp`) at the end.

| # | Mutant | Result |
|---|---|---|
| M1 | `initiated: u64::MAX` (`:222`) | red: leg A at `:356`, `left: "2026-12-11T14:34:45.000Z"`, `right: "2001-09-09T01:46:40.000Z"` |
| M2 | `initiated: 0` (`:222`) | red: 5 tests, e.g. `left: "1970-01-01T00:00:00.000Z"` |
| M3 | drop the upload-id tiebreak (`:231`) | red: `the_listing_is_paged_and_resumes_without_loss` (`:965`, resuming inside a key's uploads gives the wrong page count) and `a_prefix_selects_before_the_page_is_cut` (`:1011`, `logs/b`'s two uploads out of order) |
| M4 | drop the sort entirely (`:228-232`) | red: 4 tests (`:717`, `:795`, `:965`, `:1011`) |
| M3-control | M3 with the old forward-order `Shared::scan` | **8 passed**: confirms the reversed scan is what catches M3 |

## Red → green (the named test)

Test: `crates/server/tests/s3_multipart_uploads_listing.rs` (NEW; the bundle's copy is byte-equal
to the worktree's).

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `8 passed; 0 failed`.
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the split
  C4-verify makes), then the same command → the file **compiled** and ran `0 passed; 8 failed`,
  every failure an assertion. Seven fail at `:395` (`Reply::expect`) with
  `left: (501, Some("NotImplemented"))` against `right: (200, None)`, or `right: (503,
  Some("ServiceUnavailable"))` for E's undeclared half. Leg D fails at `:408`
  (`expect_message_naming`): its first case's `501` matches, but the base's message names
  `uploads`, not `` `delimiter` ``.
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched,
  and the file ran `8 passed` again.
- `./engine/scripts/run-verify.sh --classify results/issue_1193/patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; `CRATE crates/gateway-s3`,
  `crates/server`, `crates/validate`.

The project has no single-test subcommand (`cargo xtask` offers `ci`, `dst`, `integration`, …;
`engine/xtask.sh` only forwards to it). So I ran the `cargo test` command `run-verify.sh` runs,
bounded with `timeout 1500`. I did not run `run-verify.sh` itself: it resets the lane's shared
verify worktree and branch that Check's C4-verify uses.

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted, all 8 tests fail by assertion and the file
  builds (above). The four mutants in the table each go red with the fix otherwise in place, so
  the new checks bind the `<Initiated>` value and the upload-id order themselves. The M3 control
  shows the reversed scan is what makes the order check bind.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parse, paging and XML rendering
  (`crates/gateway-s3/src/multipart_listing.rs`), and the composition root's `list_uploads`
  (`crates/server/src/multipart.rs:189`). The `<Initiated>` checks read the bytes the gateway
  sent and compare them with the record the store holds. The only double is the metadata
  backend, `RedbMetadataStore::in_memory`, behind a forwarding `Shared` that counts commits and
  reverses scan order (an order the trait allows).
- **(c) Fixture includes the fault?** Yes. The fixture now has a session whose creation time is
  far from the listing's clock and not on a whole second, and a store whose scan order is not
  the listing's order, so both faults the reviewer named can show. The v1–v3 faults stay:
  Completed and Aborting sessions, a second bucket with a session on the same key, undecodable
  records, a session under a non-root parent, page boundaries inside one key's uploads, the
  U+0001 key between two plain keys, repeated empty delimiters, echoed markers, and a gateway
  with the reaper variable unset.

## Gate status and a harness note

- `C4-diff-cov` has failed every round with "patch.diff does not apply on origin/main". That is
  not a patch defect: this patch needs #668 (PR #1187, open), and that row does not get the
  stacked base (`verifies_base = false` in `pdca.toml`, so `run-diff-cov.sh` takes `origin/main`
  from `run-verify.sh --print-base`). C4-verify, which does get the stacked base, passed every
  round. The row will keep failing this way until #668 merges or the row gets the stacked base.
  This is a harness/config question for the human, not build work.
- `cargo fmt --all -- --check`: clean. `typos` on the test file: clean. `cargo clippy -p
  wyrd-server --all-targets -- -D warnings`: clean.
- Full gate result is at the end of this file.

## Deferred findings (not build work)

`deferred-findings.json` holds items for the human, none asking for a code change here:

- The release-ordering obligation (#1187 must merge first; #625 still open; the brief's sign-off
  obligation).
- Two plan-level items the brief's revision pass already answered (second bucket and `prefix`
  legs are in A/B; `Conflicts with: 1194` is set).
- `<Initiated>` is the session's `created_at_millis()` whatever its `clock_source()`
  (`crates/server/src/multipart.rs:222`). A session stamped under another clock would list a
  1970-era time. Today the only production writer stamps `WALL_CLOCK_SOURCE`. The clean fix makes
  `ListedUpload::initiated` optional (`crates/gateway-core/src/lib.rs:613`), a seam change the
  brief keeps out of scope. This round's test pins `<Initiated>` to `created_at_millis` as stored,
  which is the current stated rule (`crates/server/src/multipart.rs:71-73`); if the human picks
  the optional-time follow-up, that test changes with it.
- C5's mutation-evidence row is scheduled for the settled round. The hand-run mutants above are
  not a substitute for it.

## Decisions carried from iterations 1–3 (unchanged)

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
7. Clock: `<Initiated>` is the session's `created_at_millis` (stamped under `WALL_CLOCK_SOURCE` by
   `create`), capped at the response's one `epoch_secs_now()` reading, which also renders `Date`.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind (`05-building-block-view.md:137` says so).

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single`, `page_size`
(takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared surface with
#1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and `Served` /
`served` in `crates/gateway-s3/src/multipart.rs`. The test file's `Reply::expect_xml10`,
`expect_initiated_as_created` and the reversed-scan `Shared` are good models for ListParts' own
answers (its `<LastModified>` per part and its part-number order).

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), run twice: once while
I reflowed three doc comments (comment-only edits), then again on the final tree. Both ended
`xtask ci: all checks passed`, exit 0. Steps the final run reported: `typos`, `lint_docs: OK`,
`render_site` (100 pages, link audit OK), the gitlink / unsafe / blackbox guards, `cargo clippy
--workspace`, build, `cargo test --workspace` (the named file: `8 passed`), `cargo-machete`,
`cargo deny` (advisories, bans, licenses, sources; the all-features advisories run too), `xtask
conformance`, `xtask statics`, `deploy-guard`, and the DST crate under `--cfg madsim`. After the
run, `git diff HEAD | cmp - patch.diff` matched, `git apply --check -R patch.diff` succeeded,
`git diff HEAD --check` found no whitespace errors, and the bundle's test copy equals the
worktree's.
