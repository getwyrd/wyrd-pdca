# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 2

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`. `origin/main` was re-fetched today and is still `20d7937`, so #668 has not merged.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21`: 21 files, +1845 / −114. It
  applies to `main` only once #668 is on it (`Depends on: 668`).

## What this iteration changes

I started from iteration 1's patch (`iteration-v1/patch.diff`, applied cleanly to `f3bca21`) and
fixed the three findings in the carry-forward. Nothing else changed. The full delta from v1 is
the three items below (`diff` of the two patch files, ignoring `index` lines).

### 1. `delimiter` sent twice is now refused `400`, empty values included (T4 blocking, C5)

- `crates/gateway-s3/src/multipart_listing.rs:173`: `delimiter` is now read through `single()`
  (`:90`), like every other parameter. A repeat is `400 InvalidArgument` before its value is
  looked at; then one non-empty value is `501 NotImplemented`. Before, it was
  `query.values("delimiter").any(|d| !d.is_empty())`, so `delimiter=&delimiter=` (and
  `delimiter=&d%65limiter=`, `delimiter&delimiter`) parsed and listed `200`, against the module
  doc (`:17`) and `06-runtime-view.md:100`.
- One behaviour moved with it: `delimiter=&delimiter=x` was `501` and is now `400` (the repeat
  wins). That matches the stated rule "a parameter sent twice is `400`, never first-wins".
- Unit test `a_parameter_sent_twice_or_a_delimiter_is_refused` (`multipart_listing.rs:431`):
  the five repeated-delimiter spellings at `:442-446` expect `400`; one `delimiter=` and one bare
  `delimiter` still parse.
- Integration leg D, `a_delimiter_and_an_absent_bucket_are_refused`
  (`crates/server/tests/s3_multipart_uploads_listing.rs:964`): over the wire,
  `delimiter=&delimiter=`, `delimiter=&d%65limiter=` and `delimiter&delimiter` answer `400
  InvalidArgument` naming `` `delimiter` `` (`:976-984`), and one `delimiter=` answers `200`
  with the upload.
- Doc: `06-runtime-view.md:100` now says "a parameter sent twice (`delimiter` too, even with
  empty values)".

### 2. Test for "a record that does not decode fails the listing, never skipped" (T4 blocking)

New test `a_session_record_the_listing_cannot_read_fails_it`
(`crates/server/tests/s3_multipart_uploads_listing.rs:740`), part of leg A:

- Plants `not a session record` at `mpu:ffff…` (32 hex digits, a well-formed key). Both `b`'s
  and `b2`'s listings must answer `500 InternalError`. The record decodes to no bucket, so it
  could be any bucket's; failing every listing is the stance the module doc already states
  (`crates/server/src/multipart.rs:54-70`). Then it deletes the record and `b`'s listing must be
  `200` with its two uploads again. That step shows the `500` came from the planted record.
- Same again with a canonical record (a copy of a real session's bytes) at `mpu:not-an-upload-id`,
  which `parse_mpu_key` rejects. This drives the key-parse error path (`multipart.rs:208`), where
  the first case drives the record-decode path (`:209`).
- Moves the session Create opened for `/b/hidden` under parent `42` (rewrites the record's
  leading `"parent":0` and checks it still decodes, `Open`, named `b/hidden`). `b`'s listing must
  then be exactly `[open]`, and `b2`'s unchanged. This drives the `parent != ROOT` filter
  (`multipart.rs:212`).
- The store's commit counter is unchanged across the listings: the listing writes nothing.

I proved each path binds by mutating production and re-running the file (then restoring):

| Mutant in `crates/server/src/multipart.rs` | Result |
|---|---|
| `:208` key-parse error → `continue` | red, `:344` `left: (200, None)`, `right: (500, Some("InternalError"))` |
| `:209` record-decode error → `continue` | red, same assertion |
| `:212` `parent != ROOT` filter removed | red, `:815`: `hidden` listed in `b` |
| `multipart_listing.rs:173` back to `values().any(..)` | red in the unit test and in leg D (`left: (200, None)`, `right: (400, Some("InvalidArgument"))`) |

### 3. `05-building-block-view.md:137` (docs currency)

The sentence "each multipart call runs on a task of its own" now says "each multipart call that
commits, create and abort, runs on a task of its own … List uploads only reads, so it runs on the
request's own task." That matches the server module doc (`crates/server/src/multipart.rs:56`)
and the inline await at `crates/server/src/lib.rs:917`.

## Red → green (the named test)

Test: `crates/server/tests/s3_multipart_uploads_listing.rs` (NEW; copy in the bundle, byte-equal
to the worktree's).

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `7 passed; 0 failed` (6 from v1 plus the new leg).
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the same
  split C4-verify makes), then the same command → the file **compiled** and ran
  `0 passed; 7 failed`, every failure an assertion. Six show `left: (501, Some("NotImplemented"))`
  against `right: (200, None)` or `right: (503, Some("ServiceUnavailable"))` (E's undeclared half).
  Leg D's 501 cases match the base's status and code, so D goes red on its other halves (the base
  names `uploads` in its message, not `` `delimiter` ``, and answers `501` where D expects `400`
  and `200`). The new leg goes red on its first listing (`501` where `200` is expected).
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched
  byte for byte, and the file ran `7 passed` again.
- `run-verify.sh --classify patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; crates `gateway-s3`, `server`, `validate`.
- Unit tests: `cargo test -p wyrd-gateway-s3 --lib multipart_listing` → `7 passed`.

The project has no single-test runner subcommand (`cargo xtask` offers `ci`, `dst`,
`integration`, …; `engine/xtask.sh` only forwards to it). So I ran the same `cargo test` command
`run-verify.sh` runs (`:441`), bounded with `timeout 1500`. I did not run `run-verify.sh` itself:
it resets the lane's shared `../wyrd-verify-l1` worktree and branch that Check's C4-verify uses.

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted, all 7 tests fail by assertion and the file
  builds (above). The new leg uses only base API: `WriteBatch::{require, require_absent, put,
  delete}`, `decode_session_record`, `SessionRecord::{parent, object}`, `mpu_key`, `UploadId`.
  The four mutants in the table above each go red on their own.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parameter parse and paging
  (`crates/gateway-s3/src/multipart_listing.rs`), the error mapping (`gateway_error_response`)
  and the composition root's `list_uploads` (`crates/server/src/multipart.rs:189`, reached from
  `crates/server/src/lib.rs:917`). The only double is the metadata backend,
  `RedbMetadataStore::in_memory`, wrapped by a forwarding `Shared` that counts commits.
- **(c) Fixture includes the fault?** Yes. The new leg plants the exact faults the finding named:
  garbage bytes at an `mpu:<id>` key, a record at an `mpu:` key that does not parse, and a session
  under a non-root parent whose name still starts `b/` (so a listing without the parent filter
  would show it). Leg D sends the three repeated-empty-delimiter spellings the reviewer
  reproduced. The v1 legs keep their faults: `Completed` and `Aborting` sessions in the bucket,
  a second bucket with a session on the same key, page boundaries inside one key's uploads, the
  U+0001 key between two plain keys, and a gateway with the reaper variable removed.

## Gate status and a harness note

- `C4-diff-cov` failed last round with "patch.diff does not apply on origin/main". That is not a
  patch defect. Its row in `pdca.toml` has `verifies_base = false`, so the driver does not export
  the base ladder to it. `run-diff-cov.sh` then gets `origin/main` from `run-verify.sh
  --print-base` (I reproduced: with only `PDCA_BUNDLE` set it prints `origin/main`), and this
  patch needs #668. C4-verify, which does get the base, passed last round on the stacked base.
  The row will keep failing this way until #668 merges or the row gets the stacked base. That is
  a harness/config question for the human, not build work.
- `cargo fmt --all` applied. `cargo clippy -p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate
  --all-targets -- -D warnings`: clean.
- Full gate result is recorded at the end of this file.

## Decisions carried from iteration 1 (unchanged)

These held through v1's review with no finding against them; kept for the human's context.

1. Parameters are read before the reaper gate, as #668's Create key-length check is
   (`crates/gateway-s3/src/multipart.rs`, before the gate). So `?uploads&delimiter=/` is `501`
   and a bad `max-uploads` is `400` whatever the deployment declares.
2. Parameters come from the decoded query (`DecodedQuery::values`, `routing.rs`), not
   ListObjects' raw `query_param`, so `d%65limiter=/` is not silently ignored.
3. `multipart_response` takes the `RoutedRequest` instead of an eighth argument (clippy's
   `too_many_arguments` limit is 7 and the workspace denies `clippy::all`).
4. `max-uploads=0` is refused `400`: an empty page would claim "no uploads" while uploads exist.
5. A torn record fails every bucket's listing (`500`), never skipped (ADR-0045, rubric "absent
   or unsupported entries"). Cost: one torn record anywhere fails all listings. Now tested.
6. `scan(MPU_PREFIX)`, not `scan_page`: admission bounds live sessions under `SCAN_CAP / 2`
   (`crates/core/src/multipart/knobs.rs`, `MAX_SESSIONS`), and `scan` fails loud past the cap.
7. Clock: `<Initiated>` is the session's `created_at_millis` (stamped under
   `WALL_CLOCK_SOURCE` by `create`, the only production writer), capped at the response's one
   `epoch_secs_now()` reading, which also renders `Date`.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind. (Now stated correctly in `05-building-block-view.md` too.)

## Deferred findings (not build work)

`deferred-findings.json` holds three items for the human: the release-ordering obligation
(#1187/#625/#633 must merge first; the brief's sign-off obligation), and two plan-level items the
brief's revision pass already answered (second bucket and `prefix` legs are in A/B; `Conflicts
with: 1194` is set). None asks for a code change.

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single` (`:90`),
`page_size` (takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared
surface with #1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and
`Served` / `served` in `crates/gateway-s3/src/multipart.rs`.

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), run on the final tree:
`xtask ci: all checks passed`, exit 0. Steps it ran: `typos`, `lint_docs: OK`, `render_site:
link audit OK`, gitlink / unsafe / blackbox guards, `cargo fmt --check`, `cargo clippy
--workspace`, build, `cargo test --workspace` (the new file: 7 passed), `cargo-machete`,
`cargo deny` (advisories, bans, licenses, sources; the all-features advisories run too),
`xtask statics`, `deploy-guard`, and the DST crate under `--cfg madsim` (clippy + tests). After
the run, `git diff HEAD | cmp - patch.diff` matched and the bundle's test copy equals the
worktree's. `typos` over the files changed this round and over this file: clean.
