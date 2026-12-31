# Build notes: issue 1173, listing order across pages

Line numbers are those of the patched worktree (base `6ee83b6`: `main` plus the folded bundle 1105).

## What changed
- `crates/validate/src/s3/document.rs:212-219, 327-338`: `Page::answering` takes `after`, the last key
  of the earlier pages, and refuses a page whose first key is less than it in UTF-8 bytes. The page's own
  keys are already shown to ascend, so its first key is its least. The comparison is strict `<`, so the
  last key listed again stays the caller's (oracle) to judge.
- `crates/validate/src/s3/verbs.rs:349-354, 483-488, 779`: the client's own v2 and v1 calls pass the last
  key read so far. An empty page adds none, so the key from before it still holds.
- `crates/validate/src/s3/verbs.rs:378-409, 417-448`: the single-page calls take `after` from the caller.
- `crates/validate/src/smoke/observe.rs:308` and `smoke.rs:785-795`: `smoke`'s walk passes
  `Pages::last_key()`. The two one-page listings (run-prefix guard, probe bucket) pass `None`.
- `docs/design/architecture/05-building-block-view.md:346`: both lists, what ends a listing at a page and
  what makes a page `protocol`.
- Tests: `crates/validate/tests/s3_client_listing_order.rs` (new, criteria a to e, each in v1 and v2), and
  three legs in `crates/validate/tests/smoke_loopback.rs:2404-2520`: out of order in v2, in v1, and a key
  repeated out of order.

## Why there
Both ways of following pages go through `S3Client::page` and `Page::answering`, which already turn a page
that is not the one asked for into a refused answer (`protocol`). So one check covers both, and it runs
before `Pages::add` compares entries with what the run wrote. This is what makes (e) `protocol`.

Ruled out: checking in `Pages::add` as well as in the client's loops. That is the same rule in two places,
and `Pages` would have to build a refused answer of its own.

The v1 marker check still runs first. A v1 page with no `<NextMarker>` continues from the last key, so a
page out of order there keeps today's marker message, also `protocol`.

## For sign-off
- (e) changes class from `oracle` to `protocol`, as the brief decided at Plan. It reads the issue's "a key
  listed again stays the oracle's fact" as a repeat that keeps the order.
- An unknown key on a later page that also sorts backwards becomes `protocol` too, for the same reason:
  the order is judged first.

## Refute your own test
- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh`, run on a scratch clone, reverted production
  and kept the test: 4 of 5 tests failed (a, b, c, e), each because the base returned the whole listing as
  a success. (d) passes on both sides, as it should: it guards against refusing too much.
  The smoke legs were checked the same way, with `smoke_loopback.rs` copied to a scratch test file: 49
  passed with the fix; on the base exactly the 3 new legs failed. There, the v2 and v1 order legs were
  INCONCLUSIVE (the run went on to page 3) and the repeat leg was `oracle`.
- **(b) Production path? Yes.** The new test calls the real `S3Client::list_objects_v2` and
  `list_objects_v1` over loopback. The smoke legs run the real `wyrd-validate` binary.
- **(c) Fixture includes the fault? Yes.** The endpoint sends the out-of-order pages themselves, and each
  refused page says another follows. The test asserts the exact number of requests, so asking for that
  page fails it. The v1 `NextMarker` sorts before every key, so the marker check cannot hide the fault.

## Checks
- `cargo xtask ci` through `engine/xtask.sh`: all checks passed on the final tree.
- `cargo fmt --check`, `git diff --check` and `typos` on the touched paths: clean.
- No external dependency was missing.
