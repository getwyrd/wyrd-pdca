# Brief — issue 1173 / listing-order-across-pages

- **Slug:** listing-order-across-pages
- **Track:** alpha
- **Defect:** the validation tool passes a listing whose pages are out of order. It checks that keys
  ascend within one page (`Page::answering`, `crates/validate/src/s3/document.rs:299-311`), but never
  compares a page with the ones before it: `Pages::add` appends (`crates/validate/src/smoke/observe.rs:322`),
  and so do the client's own page-following calls (`crates/validate/src/s3/verbs.rs:321`, `:446`). So a
  listing that serves `[c, d]` and then `[a, b]` passes as long as every key appears once.
- **Success criterion:** a listing whose page starts with a key that sorts before the last key of an
  earlier page is a protocol error on that later page, found before the next page is asked for. A new
  test, `crates/validate/tests/s3_client_listing_order.rs`, answers from a scripted loopback endpoint, for
  `list_objects_v2` and `list_objects_v1`:
  (a) pages `[c, d]` then `[a, b]`: the call fails on page 2 with a detail naming both keys, and page 3 is
  never requested although page 2 says it exists;
  (b) the same with an empty page between the two;
  (c) order is by UTF-8 bytes: `Z` then `a` passes and `a` then `Z` fails;
  (d) a listing in order passes, and a key listed again at a page boundary (`[a, b]`, `[b, c]`) is not an
  order error: that stays the oracle's fact, as today;
  (e) a key listed again **out of order** (`[a, b]` then `[a]`) is an order error on page 2, as (a) is.
  A leg in `crates/validate/tests/smoke_loopback.rs` shows the same through the binary: a sweep listing
  whose second page sorts before its first ends in FAIL with class `protocol` on that listing's row,
  naming the order, and the next page is never asked for. A second leg shows (e) through the binary:
  `protocol`, where the base says `oracle`. The existing legs that expect `oracle` for a repeated or
  unknown key stay as they are: the repeated key there is the last key of the page before. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner over loopback: on the base (a) and (b) return the
  whole listing as a success. For v1, use a `NextMarker` that sorts before the second page's keys, since
  the marker check at `document.rs:312-325` already catches keys at or before the marker.
- **Invariant to restore:** S3 lists keys in ascending UTF-8 byte order across the whole listing, however
  it is cut into pages. Source: the S3 ListObjectsV2 contract, as the client already states it for one
  page (`crates/validate/src/s3/document.rs:299-302`).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1105, 1328
- **Ordering note:** may share `crates/validate/src/s3/verbs.rs` and `smoke/observe.rs` with 1105, and
  shares `docs/design/architecture/05-building-block-view.md` with 1328. None needs another. Intake cap: the human overrode the cap for this id on 2026-12-28; it is bundle 9 of 6 in
  track alpha.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** the order of keys between the pages of one listing, for both listing versions and for both
  ways the tool follows pages (the client's own calls and `smoke`'s page-by-page walk). A page that breaks
  the order is judged before its entries are compared with what the run wrote. **Decided at Plan:** this
  changes the class of one case, a repeated key that also goes backwards, from `oracle` to `protocol`. One
  page is judged that way already: `[a, b, a]` is refused for its order (`document.rs:303-312`), and only a
  repeat that keeps the order is left to the oracle. The issue asks for both ("a key that does not sort
  after it is `protocol`" and "a key listed again stays the oracle's fact, as it is today"), and they
  conflict only here. Docs in the same PR: the
  list of what ends a listing at a page, in `docs/design/architecture/05-building-block-view.md:346`. / out of scope: how
  a repeated key that keeps the order, an unknown key or a missing key is judged; the order within a page; the page limit; the opaque v2
  token.
- **Repro instruction:** script two `ListObjectsV2` pages, the first `[c, d]` truncated with a token, the
  second `[a, b]` and final. `list_objects_v2` returns all four entries.
- **External dependencies:** none
- **Test file:** `crates/validate/tests/s3_client_listing_order.rs` (NEW). It must be the only file the
  patch adds under a `tests/` directory and must not name a symbol the patch adds.
- **Citations expected:** path:line on the target branch for every change. Peers Do may open: scripted
  listing pages in `crates/validate/tests/s3_client_smoke_verbs.rs:3150-3230`; how a page that is not the
  one asked for becomes a refused answer, `crates/validate/src/s3/verbs.rs:731-762`.
- **Prior-art check (triage cycles):** by path. Follow-up of #939 (PR #1167). No commit on `main` names
  #1173, no open PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): the finding holds; brief revised. `[a, b]` then `[a]` is `oracle` today and becomes `protocol`.
The brief now says so, gives the reason (one page is already judged that way) and tests it in (e). **For
the human at sign-off:** this reads the issue's sentence "a key listed again stays the oracle's fact" as
meaning a repeat that keeps the order.
