# Build notes — issue 1328 / listing-page-reads-bounded (iteration 2)

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

The brief's carry-forward names the previous attempt's files and lines, so I read that attempt's
patch, test and notes in `iteration-v1/` and built on them. I read none of its check files. The
design is kept; the five findings are fixed.

## What changed since the last attempt

| Finding | Fix |
|---|---|
| The group token's upper bound was wrong (`c/` + U+10FFFF is before `c/\u{10FFFF}z`) | The end of a group is now said outright. The seam's resume point is `Name` or `Group` (`crates/gateway-core/src/lib.rs:282`), the walk turns `Group` into a cursor past every name of the group (`crates/server/src/container_listing.rs:64`), and the v2 token holds the prefix followed by the byte 0xFF, which no key can contain (`crates/gateway-s3/src/listing.rs:284-308`). |
| ...and it had no test | `a_token_never_lists_its_page_again_under_another_prefix_or_delimiter` (test file, `:934`) has the finding's exact case. It then follows every token the awkward bucket gives under all 40 prefix and delimiter pairs, and compares each answer with the old token's. |
| The response length was matched as a substring | The header is parsed and compared as a number (`:305-322`). |
| The server task was detached | `World` keeps its handle and aborts it on drop (`:171-184`), as `multipart_gateway_seam.rs:289` does. |
| No test covered how windows grow over small groups | `a_page_of_small_groups_takes_few_calls` (`:568`): 1,000 prefixes over groups of 1, 2, 5 and 7 keys, at most 120 calls each. By the window rule these take 8, 28, 68 and 106 calls. With the finding's mutation they take 252 to 1,008. |

A token that no page could have issued (0xFF alone, or not text) answers `400`, as before; that is
tested too (`:987`).

## The whole change

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266-312`, `:806` | `list_container` takes a `ListingRequest` (prefix, separator, resume point, limit) and answers a `ListingPage` (objects and groups, and whether more follow). Its doc says what a page reads, when damage fails it, and that a page is not one cut. |
| `crates/server/src/lib.rs:1287-1343` *base* → `:1287` | The whole-bucket `scan` (`:1301` *base*) is gone. The method reads the bucket record, then calls the new module. |
| `crates/server/src/container_listing.rs` (new) | The walk: `page` (`:44`), `window` (`:152`). The `deferred: #1244` marker is kept at the record read (`:174`). |
| `crates/gateway-s3/src/listing.rs:73-191`, `:372` *base* → `:79`, `:109`, `:288` | `compute_page` is gone. The wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:81` | `read_inodes` gives each id its own result, so an undecodable record is that id's error and not the whole read's. The listing is its only production caller. |
| `crates/core/src/metadata/paging.rs:32` *base*, `metadata.rs` | `checked_page` is public. A listing that trusted a store page that goes backwards could loop. |
| `crates/dst/tests/listing.rs` | Listers walk in pages of 1, 2, 3 or 1,000 keys while the writers run. An assertion shows that writes do land between pages. |
| Docs | `05-building-block-view.md` (the point-reads sentence and the seam's description), `06-runtime-view.md` (ListMultipartUploads no longer pages "as a ListObjects page is"). |

## For the human at sign-off

1. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
   It fails a request only if the walk reaches it before the page is settled. `max-keys=0` reads no
   names, so it no longer fails on damage either.
2. **One listing that succeeds today now fails.** An entry whose *name* is not UTF-8 was listed under
   a made-up name (`from_utf8_lossy`); a page that meets one now answers `500`
   (`container_listing.rs:84`). This departs from the letter of "every listing that succeeds today
   answers exactly what it answers today". No S3 request can write such a name, since keys are text.
   I kept the error because pages now resume by key: resuming after the made-up name can sort
   *before* the real one, and a client would be sent the same page for ever.
3. **A page of common prefixes over groups of 8 or more keys makes many more round trips.** Each such
   prefix costs one `scan_page` and one `get_many`, one after the other: by the window rule, about
   2,000 calls for a full page of 1,000, where it was one scan and one record read per 1,000 keys.
   This follows from not reading groups through, and I have not measured it on a networked store. The
   knob is `NAMES_PER_ENTRY` (`container_listing.rs:40`): a larger value moves the cliff to larger
   groups, and reads that many records for each large group.
4. **During a rolling upgrade, an older gateway refuses a new token that follows a common prefix**
   (`400 InvalidArgument`), since its payload is not text. Tokens that follow a key work both ways,
   and old tokens work on the new gateway (tested). The last attempt's token was meant to work on old
   gateways too, but no short text is past every key of a group, which is the bug it had.

## Alternatives ruled out

- **Pad the token with many U+10FFFF** so that it stays text. It is past every key only up to some key
  length, so it moves the bug instead of removing it, and tokens grow to that length.
- **Keep grouping in the S3 crate, over a seam that returns the next N objects.** For 1,000 prefixes
  that is up to 1,000 seam calls, each with its own bucket-record read, and a damaged record in the
  surplus would fail the page.
- **Keep `read_inodes` all-or-nothing.** Damage past the settling name would then fail a page or not
  depending on the window size. The change is about 6 lines in core, plus its test.

## Refuting my own test

- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh` reverted everything but the test and re-ran
  it: 11 of 14 tests fail. Examples: `3000 keys, ?list-type=2&max-keys=10: read 3000 entries and 3000
  records, over 14`; one prefix read 30,000 entries; the bucket past the scan cap answered `500`; so
  did `prefix=a/` with damage elsewhere. The three that pass on the base do so on purpose: two compare
  answers with a small model of the old rule, so passing there shows the model is right, and the third
  is the refusal of malformed tokens, which did not change.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb.
  The only wrapper is the counting store, which forwards every call.
- **(c) Fixture includes the fault? Yes.** Missing and unpublished records, undecodable and oversized
  entries and records, a non-UTF-8 name, a store with a lowered scan cap, and the finding's
  `c/\u{10FFFF}z` are all in the store that is read.

I also made five mutations by hand, and each turned exactly one test red: windows that do not grow;
the last attempt's token; a group resumed as a name; a resumed group not widened to the new request's
group; an empty group accepted. I did not run `cargo mutants`; Check's C5 row does.

## Gate

`cargo xtask ci`, run through `engine/xtask.sh ci` on the final tree: all checks passed, the madsim DST
tier included. My sandbox needs network access for two of its steps (the Mermaid asset and the RustSec
database). `crates/server/tests/s3_list_objects.rs` is unchanged and passes. No dependency was added.

`run-verify.sh` ran against a scratch clone at `7ad0390`, because my sandbox cannot write
`../wyrd-verify`.
