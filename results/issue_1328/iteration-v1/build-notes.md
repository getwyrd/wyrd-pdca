# Build notes — issue 1328 / listing-page-reads-bounded

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

## What changed

A ListObjects page is now one walk of the bucket's names, from its resume point to the name that
settles it. Neither layer holds a bucket.

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266-300`, `:793` | `list_container` takes a `ListingRequest` (prefix, separator, after, limit) and answers a `ListingPage` (entries, each an object or a group, and `more`). The doc comment states what a page reads, when damage fails it, and that a page is not one cut. The "bounded Alpha debt" paragraph is gone. |
| `crates/server/src/lib.rs:1287-1343` *base* → `:1287` | The whole-bucket `scan` (`:1301` *base*) is gone. The method reads the bucket record, then calls the new module. |
| `crates/server/src/container_listing.rs` (new, 211 lines) | The walk: `page` (`:44`), `window` (`:148`). |
| `crates/gateway-s3/src/listing.rs:73-191`, `:310` *base* → `:78`, `:112`, `:242` | `compute_page` is gone. The wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:81` | `read_inodes` gives each id its own result, so an undecodable record is that id's error and not the whole read's. The listing is its only production caller. |
| `crates/core/src/metadata/paging.rs:32` *base*, `metadata.rs` | `checked_page` is public. A listing that trusted a store page that goes backwards could loop. |
| `crates/dst/tests/listing.rs` | Listers walk in pages of 1, 2, 3 or 1,000 keys while the writers run. A new assertion shows that writes do land between pages. |
| Docs | `05-building-block-view.md` (the point-reads sentence and the seam's description) and `06-runtime-view.md` (ListMultipartUploads no longer pages "as a ListObjects page is"). |

The `deferred: #1244` marker is kept at the record read (`container_listing.rs:170`).

## For the human at sign-off

1. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
   It fails a request only if the walk reaches it before the page is settled. This does not depend on
   window sizes: a window that reads past the settling name ignores damage there. The DeleteBucket
   emptiness check already judges its sessions this way (`container_delete.rs`, `is_empty`).
   `max-keys=0` reads no names now, so it no longer fails on damage either.
2. **One listing that succeeds today now fails.** An entry whose *name* is not UTF-8 was listed under
   a made-up name (`from_utf8_lossy`); a page that meets one now answers `500`
   (`container_listing.rs:80`). This departs from the letter of "every listing that succeeds today
   answers exactly what it answers today". No S3 request can write such a name, since keys are text.
   I chose the error because pages now resume by key: resuming after the made-up name can sort
   *before* the real one, and a client would be sent the same page for ever.
3. **A delimiter listing over groups of 8 or more keys makes more round trips than before.** Each such
   prefix costs one `scan_page` and one `get_many`, one after the other. A page of 1,000 prefixes over
   groups of exactly 8 keys was 1 scan and 8 record reads; it is now about 1,000 pairs of calls. I
   derived this from the window rule and have not measured it on a networked store. Reading more names
   per prefix trades the other way: a value of 32 would read up to 32 records, each with its chunk
   map, for every large group. The knob is `NAMES_PER_ENTRY` (`container_listing.rs:40`). Smaller
   groups and plain keys make the windows grow, so they stay cheap.
4. **The v2 token after a common prefix has a new payload**: the prefix followed by U+10FFFF, not the
   group's last key, which can only be known by reading the group. Old tokens still work (tested). A
   gateway from before this change should accept the new ones, by reading its code; that direction is
   not tested.

## Alternatives ruled out

- **Leave grouping in the S3 crate, over a seam that returns the next N objects.** The S3 layer would
  then loop over the seam: for 1,000 prefixes, up to 1,000 seam calls, each with its own bucket-record
  read. It would also have to ask for more than it needs to batch at all, and a damaged record in that
  surplus would fail the page. The brief says the seam "carries what a page asks for".
- **Put the prefix alone in the token.** One line shorter, but a client that drops `delimiter` between
  two pages would be listed the group.
- **Keep `read_inodes` all-or-nothing.** Damage past the settling name would then fail a page or not
  depending on the window size. The change is about 6 lines of code in core, plus its own test.
- **Seek past a group with its last byte raised** (`a/` → `a0`). `scan_page`'s cursor is exclusive, so
  a key named exactly `a0` would be skipped. The walk seeks to the group followed by byte 0xFF, which
  no text contains.

## Refuting my own test

- **(a) Genuine red? Yes.** I reverted everything but the test file and re-ran it: 10 of 11 tests
  fail. Examples: `3000 keys, ?list-type=2&max-keys=10: read 3000 entries and 3000 records, over 14`;
  one prefix read 30,000 entries; the bucket past the scan cap answered `500`; so did `prefix=a/` with
  damage elsewhere. The eleventh,
  `every_listing_answers_what_it_did_when_it_read_the_whole_bucket`, passes on the base **on
  purpose**. It holds several thousand requests to a small model of today's rule, and passing on the
  base shows the model is right.
  In the run-of-unlistable-names tests the exact answers hold on the base too, as the brief says; what
  fails there is the window bound.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb.
  The only wrapper is the counting store, which forwards every call.
- **(c) Fixture includes the fault? Yes.** Missing and unpublished records, undecodable and oversized
  entries and records, a non-UTF-8 name, and a store with a lowered scan cap are all planted in the
  store that is read.

I also applied 17 hand-made mutations to the walk and the token. 15 were caught at once. One exposed a
gap (a full page of 1,000 had no bound), which the test now covers. One survives and changes neither
the answers nor the names read: it leaves the look-ahead out of the window size, at the cost of one
more window. I did not run `cargo mutants`; Check's C5 row does.

## Gate

`cargo xtask ci`, run through `engine/xtask.sh ci` on the final tree: all checks passed, the madsim
DST tier included. A first run failed only two steps, because my sandbox blocked their downloads (the
pinned Mermaid asset from `cdn.jsdelivr.net` and the RustSec database from `github.com`); the passing
run had those two hosts allowed. `crates/server/tests/s3_list_objects.rs` is unchanged and passes.
No dependency was added.
