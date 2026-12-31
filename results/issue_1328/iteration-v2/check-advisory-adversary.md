# Adversarial review: issue 1328, listing-page-reads-bounded

I re-ran both legs in a scratch clone, added probes of my own, and ran one narrow mutation sweep. Two defects reproduce; the rest held.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:138`: **a delimiter listing that answered 200 before the patch now answers 500.** This confirms the blocking T4 finding, and it is a regression, not only a broken doc promise. Bucket: `a`, `b/1`, `c`, plus an entry with the raw name `b/\xFFx`. For `GET ?list-type=2&delimiter=/`, the base answers 200 with `a`, `c` and the prefix `b/`; the patch answers `500 InternalError`. `past_group` ends the cursor at `b/\xFF`, and `b/\xFFx` sorts after that. So the walk meets a name of a group it has already listed and fails at the UTF-8 check (`:84`). `b/\xFF` and `b/\x80` in the same place answer 200, so the outcome depends on which byte is damaged. That contradicts the seam doc, which says a page that lists its group by an earlier name does not fail. The doc comment at `:134` ("past every name of `group`") is false for such names. One fix: skip raw keys that start with the listed group's bytes before decoding them, both within a window and after a resume. The existing test plants only `b\xFF` and never sends a `delimiter` (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), so it cannot catch this.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:

  | Keys per group | Calls, base | Calls, patch | Entries read, base | Entries read, patch |
  |---|---|---|---|---|
  | 7 | 10 | 106 | 8,400 | 6,846 |
  | 8 | 11 | 2,002 | 9,600 | 7,980 |
  | 16 | 21 | 2,002 | 19,200 | 7,980 |
  | 50 | 61 | 2,002 | 60,000 | 7,980 |

  A window of 8 names that falls inside one group finds one entry, so the next window is 8 again (`:120`) and never grows. At 1 ms per call that is about 2 s for one page, and on TiKV each `scan_page` also opens its own transaction (`crates/metadata-tikv/src/lib.rs:1353`). Listing "directories" this way is an ordinary use of `delimiter=/`. The brief bounds names read per prefix, not calls, so criterion (c) passes. The module doc says small groups make the windows grow, and `docs/design/adr/0051-multi-key-read-on-the-metadata-seam.md:163` planned one record read per page. **Decision:** accept this cost, or trade more rows for fewer calls. A larger `NAMES_PER_ENTRY` only moves the jump to a larger group size. If it is accepted, add a case of 8 or more keys to the test so the cost is on record.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.

## Weaker claim, for information

- `crates/server/tests/listing_page_reads_are_bounded.rs:783`: the gate's "11 red without the fix" includes this test, whose red is the behaviour change above and not the reported defect. The other ten do show the defect or its bound.
- `crates/gateway-s3/src/listing.rs:284`: a token that ends on a common prefix now carries the byte 0xFF, which a gateway from before this change refuses with `400 InvalidArgument`, since it requires UTF-8. A delimiter walk that moves from a new gateway to an old one during a rolling upgrade or a rollback fails. The brief asks only for the other direction, old token to new gateway, and that works.

## Tried and could not refute

- **Red to green.** Reproduced: 14 pass with the fix; 11 fail and 3 pass without it. The test goes through signed HTTP over the production `Gateway`, not a copy of it.
- **Exact answers.** 150 random buckets (nested and repeated separators, `é`, U+10FFFF, many unlistable names), walked by token with random prefix, delimiter, `start-after` and page size: 12,723 pages all match the test's whole-bucket model, which the base also matches.
- **Resume points on other backends.** By reading only, not run: a cursor before or past the prefix is handled by the shared `page_start` rule in redb, FoundationDB and TiKV (`crates/metadata-fdb/src/lib.rs:2079`, `crates/metadata-tikv/src/lib.rs:1345`), so no inverted range is built.
- **Weak tests.** `C5-mutants` is still pending, so I swept `container_listing.rs` alone against the two listing test files: 29 mutants, 19 caught, 9 unviable, 1 timed out (`:79`, `<=` to `>`), none survived.
- **Iteration 1 findings.** The group token, the exact `Content-Length` check, the server abort on drop and the call bound for small groups are all in place. The call bound is incomplete, as the second finding says.

<!-- pdca:leaf-complete -->
