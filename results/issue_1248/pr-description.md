## Summary
**User impact:** A gateway whose metadata store has grown past a fixed size
limit refuses to start at all. The operator sees startup fail with a "scan
exceeded the cap" error, and no object on that gateway can be read or
written until the store is made smaller.

This PR makes startup recovery read the records in small batches instead of
all at once, so a large store starts normally.

## What to look at
Startup recovery has to find the highest inode id in the store so it can
resume handing out ids above it. It used to ask for every `inode:` record in
one request, and the store refuses that request past its limit. It now asks
for a page at a time and takes the highest id across all pages.

To try it, run `cargo test -p wyrd-server --test recovery_pages_past_scan_cap`.
It builds a real store with a low scan limit and more records than that
limit, then starts a gateway on it. Before this change every case fails with
the cap error.

## Root cause
`high_water_marks` listed `inode:` with one `scan`
(`crates/core/src/metadata/ops.rs`, the call this PR replaces). That call
fails with `ScanCapExceeded` past `SCAN_CAP` (`crates/traits/src/lib.rs:286`),
so `Gateway::recover` (`crates/server/src/lib.rs:222-230`) failed too.

## Fix
- `high_water_marks` (`crates/core/src/metadata/ops.rs`) walks `inode:` with
  `scan_page`, 1,024 rows per page. Each row still goes through the same
  body as before: key first, then value, damaged rows attributed and
  skipped, and a store error on any page propagates.
- The mark is the largest id on any page, not the last key read. Pages come
  in byte order, so `inode:9` is read after `inode:12`.
- New `crates/core/src/metadata/paging.rs` holds one page check, written
  once in core. It refuses a page unless it has at most `limit` rows, every
  key is under the prefix and strictly past the one before it (the first
  past the cursor), and `next` is `None` or exactly the last key returned.
  So an empty page with a cursor, or a cursor that does not advance, is an
  error naming the page. This is stricter than the custodian's
  `checked_page` (`crates/custodian/src/gc.rs:2277-2280`, `:2291`), which
  hands `next` back unchecked and would accept a stalled cursor. That helper
  is left as it is.
- Paging takes no snapshot (`crates/traits/src/lib.rs:1061`), so the mark
  can land below an id another gateway creates during the walk. This is
  harmless: the allocator skips every id whose `inode:` record exists (#1247)
  and the seed never lowers a readable counter. The function doc and
  `docs/design/architecture/m4-first-deployment-blueprint.md:219-228` say so.
- No new key namespace or record kind, and no change to write order.

Prior art: no earlier merged or closed PR paged this walk. #689 made it
total over unreadable records and kept the single `scan`; this PR keeps all
of its rules and `gateway_recover_totality.rs` still passes. #647 touched
the function only to resolve segmented roots.

## Verification
- **Claim:** Recovery succeeds on a store past the scan cap, and seeds the
  floor to exactly the highest stored id + 1.
- **Checked:** `crates/server/tests/recovery_pages_past_scan_cap.rs:513-525`
  (ids 1-12 over cap 3, so the highest id is on page 2 and the last key read
  is `inode:9`). The test deletes `meta:next_inode` first, reads it back
  right after recovery, then checks the next `alloc_inode` returns the same
  value.
- **Claim:** Damaged rows on page boundaries are attributed once and skipped,
  and the floor still holds.
- **Checked:** `recovery_pages_past_scan_cap.rs:531-556` (damaged rows at
  page edges, exact audit list) and `:561-576` (every row damaged, highest
  id 89 on the final page, each row attributed exactly once).
- **Claim:** A store fault on a later page comes out of `recover` as that
  fault, not as `ScanCapExceeded`.
- **Checked:** `recovery_pages_past_scan_cap.rs:603-611`.
- **Claim:** A page that breaks the `scan_page` contract is refused with an
  error naming the page, with no loop and no rows read from it.
- **Checked:** `recovery_pages_past_scan_cap.rs:613-632` (oversized page,
  stalled cursor, empty page with a cursor), each under a 60 s deadline.
  `crates/core/src/metadata/paging.rs:187-229` checks each clause on its
  own.
- **Test:** `recovery_pages_past_scan_cap.rs` (7 tests) fails pre-fix, 0 of 7
  passing, each on an assertion with `ScanCapExceeded`, and passes post-fix.
  `crates/server/tests/gateway_recover_totality.rs` still passes (4 of 4)
  and `cargo test -p wyrd-core --lib metadata::` passes (65).
  Wrong walks tried against the tests all fail them: keeping the last
  parsed id, folding only the first page, dropping the final page's rows,
  and accepting any `next`.

Fixes #1248
