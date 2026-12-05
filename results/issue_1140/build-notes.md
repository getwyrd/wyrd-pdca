# Build notes: issue 1140 / gateway-s3-lib-split (iteration 2)

Target: getwyrd/wyrd @ main, base **c4644a2** (origin/main has not moved since Plan, so the brief's
line numbers hold). Every `lib.rs:N`, `sigv4.rs:N` or `streaming.rs:N` prefixed `c4644a2:` is a
base line. An unprefixed `<file>:N` is a line of the patched tree (`crates/gateway-s3/src/<file>`).

## 0. Carry-forward: what changed since iteration 1, and why

The carry-forward said to reuse attempt 1's line-range split of `lib.rs` and to address three
things. I replayed attempt 1's recorded `split.py` and `cargo fmt` on c4644a2. The result is
**byte-identical** to `iteration-v1/patch.diff` (`cmp` clean), so the seams, spans, destination
files, `use` headers and 65 widenings are reused unchanged. The v2 script adds only the changes
below. Pre-fmt, the v2 output differs from the v1 output in exactly **16 lines**: 15 doc-comment
lines and one widening.

1. **16 broken intra-doc links: fixed by rewriting the link target only.** Each shortcut link
   `[`x`]` whose target moved to a sibling module becomes `[`x`](crate::<mod>::x)`. The bracketed
   text and the prose are unchanged. There are 16 links on 15 lines (`listing.rs:632` carries
   two). The table is in §3 (`DOCLINKS`).
   - One link target is private: `[`digits_or_empty`]` at `dates.rs:121` (from
     `c4644a2:lib.rs:3418`). Rustdoc resolves paths with privacy, so with the target rewritten
     alone the build still failed: `unresolved link to crate::object::digits_or_empty … no item
     named digits_or_empty in module object`. I widened `digits_or_empty` (`object.rs:463`, from
     `c4644a2:lib.rs:3159`) to `pub(crate)`. Scope permits this: it is a moved item, and the moved
     doc comment of its old module (the crate root) still reaches it. That makes 66 widenings in
     total.
   - Result: `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` reports the **same
     7 errors as base**, with identical messages and spans (§5). Attempt 1 had 23.
2. **The oversized inline test modules in `sigv4.rs` and `streaming.rs` move out.**
   - `c4644a2:sigv4.rs:819-1269` goes to `sigv4/tests.rs:1-450`.
   - `c4644a2:streaming.rs:616-1299` goes to `streaming/tests.rs:1-673`.
   - Each file keeps `#[cfg(test)]` and gets `mod tests;` in place of `mod tests {`
     (`sigv4.rs:817-818`, `streaming.rs:614-615`). Its closing `}` goes.
   - The module paths `sigv4::tests` and `streaming::tests` are unchanged, so `use super::*;`
     still names the same scope and no visibility changes.
3. **rustfmt reflow comes only from `cargo fmt`.** No line was hand-formatted. §4(e) gives a
   token-level proof that the reflow is layout only.

Also unchanged from attempt 1: the `lib.rs` test body is 3,220 lines, which is over the brief's
2,500-line file limit. So the brief's single `tests.rs` is `tests.rs` plus two child modules,
`tests/routing.rs` and `tests/responses.rs`. The cut points (`c4644a2:lib.rs:4987` and `:5802`)
were chosen so that every fixture is defined before its first use.

## 1. Result against the success criterion

| criterion | measured (patched tree) | base |
|---|---|---|
| no file in `crates/gateway-s3/src/` over 2,500 lines | largest is `tests/responses.rs` **1,468** | `lib.rs` 7,294 |
| `lib.rs` under 1,000 | **526** | 7,294 |
| no inline `#[cfg(test)]` module over 300 lines | largest inline is `checksum.rs:232` **107** (also `crypto.rs:85` 64, `request_id.rs:86` 34); `lib.rs:525`, `sigv4.rs:817`, `streaming.rs:614` are `mod tests;` | `lib.rs:4072` 3,223; `streaming.rs:614` 687; `sigv4.rs:817` 454 |
| `patch.diff` touches only `crates/gateway-s3/src/` | 17 files: 3 modified (`lib.rs`, `sigv4.rs`, `streaming.rs`), 14 added, all under it | |
| workspace builds, `cargo xtask ci` green | see §5 | |
| rustdoc `--document-private-items` errors ≤ base | **7** (same 7 as base). `grep -c '^error'` = 8 on both, because the trailing `error: could not document` line also matches | 7 (8 by `grep -c`) |
| every hunk is a move or a permitted edit | §4 | |

File sizes (`wc -l`): `lib.rs` 526, `routing.rs` 350, `multipart.rs` 79, `dispatch.rs` 421,
`bulk_delete.rs` 461, `listing.rs` 640, `access_log.rs` 339, `object.rs` 693, `dates.rs` 385,
`error.rs` 281, `tests.rs` 934, `tests/routing.rs` 807, `tests/responses.rs` 1,468, `sigv4.rs` 818,
`sigv4/tests.rs` 450, `streaming.rs` 615, `streaming/tests.rs` 673. `checksum.rs` (338),
`crypto.rs` (148) and `request_id.rs` (119) are untouched.

## 2. Design decisions (inherited from iteration 1, re-checked) and what I ruled out

**Seams.** The production half splits by the brief's families:
- request decoding and routing: `routing.rs`
- multipart: `multipart.rs`
- the verb table: `dispatch.rs`
- bucket operations: `listing.rs` and `bulk_delete.rs`
- access logging: `access_log.rs`
- object serving: `object.rs`
- shared date helpers: `dates.rs`
- the error-response plane: `error.rs`

Bucket operations are two files, not one `bucket.rs`. The bulk-delete constants
(`c4644a2:lib.rs:712-757`) sit before the listing block (`c4644a2:lib.rs:832`), so one file would
either detach them from their handler (`c4644a2:lib.rs:2312-2710`) or reorder blocks. Reordering is
forbidden.

**What stays in `lib.rs` (behaviour invariant).** Four `tracing` callsites have no explicit
`target:`, so their target is `module_path!()`:
- the RED metric events at `c4644a2:lib.rs:368`, `:395`, `:397`
- the `s3.request` span in `handle` at `c4644a2:lib.rs:1805`

Moving them would change the observable log `target` from `wyrd_gateway_s3` to
`wyrd_gateway_s3::<mod>`. So the RED block (`c4644a2:lib.rs:283-404` → `lib.rs:291-412`) and
`handle` (`c4644a2:lib.rs:1786-1895` → `lib.rs:414-523`) stay in the crate root. The alternative,
moving them and pinning `target: "wyrd_gateway_s3"`, takes 4 code edits that Scope does not
permit. Every other `tracing` callsite in moved code already has an explicit `target:`
(`c4644a2:lib.rs:135`, `1576`, `1927`, `3916`, `3928`). The sigv4 and streaming test moves keep
the module path (`sigv4::tests`, `streaming::tests`), so nothing there changes either.

**Choosing the `gateway` option was unnecessary.** `S3Config`, `AppState` and `S3Gateway` stay in
`lib.rs`. With them, `lib.rs` is 526 lines, under 1,000. No public item moved, so no `pub use`
re-export is needed, and every public path (`wyrd_gateway_s3::{S3Config, S3Gateway, TlsIdentity,
UNKNOWN_SERVER_VERSION, checksum, crypto, request_id, sigv4, streaming}`) resolves as before. The
dependents `wyrd-server` and `wyrd-validate` (the only crates that depend on it) build unmodified.

**How the doc links are written: inline destination, not a reference definition.** I used the
inline form the brief gives as its example, `[`http_date`](crate::dates::http_date)`. It puts 15
doc-comment lines over 100 columns (107 to 146). rustfmt does not wrap comments here (no
`rustfmt.toml`, so `wrap_comments` is off), and no gate measures comment width.
- Rejected: reflowing those lines. That is a prose edit, which Scope forbids.
- Rejected: a reference-style definition (`/// [`http_date`]: crate::dates::http_date`) under
  each doc block. It keeps the lines short but adds 16 new doc lines, one per link. Scope permits
  rewriting the bracketed target, not adding lines.
- Rejected: `#[cfg(doc)] use …;` imports. That is 10 `use` lines across 7 files plus the same
  widening, and it changes what the module imports under `cfg(doc)`. That is more surface than a
  target rewrite, and the brief names the target rewrite as the fix.

**Widening style.** I used `pub(crate)`, not `pub(super)`. Every new module is a direct child of
the crate root, so the two are equivalent, and attempt 1 used `pub(crate)` for the other 65.

## 3. Procedure (mechanical, replayable)

1. `python3 -I split.py <base crate src dir> crates/gateway-s3/src headers.py`. Run it from a
   directory holding `split.py`, `rustlex.py` and `headers.py`; the base dir is
   `git archive c4644a2 crates/gateway-s3/src`. The script:
   - builds every destination from exact base line spans in base order;
   - de-indents the three test-module bodies by exactly 4 spaces, asserting every multi-line
     literal in them is a `\`-newline continuation, whose leading whitespace the compiler skips;
   - prefixes `pub(crate) ` on the listed definitions;
   - appends `(crate::…)` to the 16 listed shortcut links, asserting each link occurs once on its
     line and has no destination yet;
   - inserts the `mod`/`use` header text;
   - asserts that every base `lib.rs` line 1-7294 is claimed exactly once.

   No other byte is written. The production halves of `sigv4.rs` and `streaming.rs` (lines
   1-817 and 1-614) are copied byte for byte.
2. `cargo fmt -p wyrd-gateway-s3`, or equivalently `rustfmt --edition 2021
   crates/gateway-s3/src/lib.rs`, which follows every `mod` including `sigv4/tests.rs` and
   `streaming/tests.rs`.

**Replay check (done).**
- I ran `git archive c4644a2 crates/gateway-s3/src` into a fresh scratch directory, then step 1,
  then `rustfmt --edition 2021 …/lib.rs`, then `diff -r` against the patched worktree tree. The
  result was **identical**.
- I ran `git read-tree c4644a2` into a fresh index file, then
  `git apply --cached --check patch.diff`. It **applies cleanly**, and every resulting blob
  matches the worktree file's `git hash-object`.

The scripts are verbatim in the appendix. `split.py` and `headers.py` are v2. `rustlex.py` and
`tokeq.py` are unchanged from iteration 1. `doclinks_eq.py` is new (§5).

### Move map: base span → destination (citations for every moved block)

```
c4644a2:lib.rs:1-65       -> lib.rs:1-65                [crate docs, forbid, pub mods: kept]
c4644a2:lib.rs:86-404     -> lib.rs:94-412              [TlsIdentity, S3Config, UNKNOWN_SERVER_VERSION, SERVER_PRODUCT, server_header_value, is_token, impl S3Config, S3Gateway, AppState, impl Clone for AppState<G>, impl S3Gateway<G>, OPS, op_label, emit_into, preregister_red, emit_request_red: kept]
c4644a2:lib.rs:1786-1895  -> lib.rs:414-523             [handle: kept]
c4644a2:lib.rs:406-509    -> routing.rs:5-108           [UNSUPPORTED_SUBRESOURCES, MULTIPART_KEYS, DecodedQuery, impl DecodedQuery, QueryTarget]
c4644a2:lib.rs:555-696    -> routing.rs:110-251         [QueryRoute, parse_part_number, classify_query, is_delete_subresource]
c4644a2:lib.rs:759-830    -> routing.rs:253-324         [foreign_subresource_on_delete, split_bucket_key, bucket_scoped_path, query_param]
c4644a2:lib.rs:3773-3797  -> routing.rs:326-350         [percent_decode_utf8]
c4644a2:lib.rs:511-553    -> multipart.rs:7-49          [MultipartOp, impl MultipartOp]
c4644a2:lib.rs:2252-2280  -> multipart.rs:51-79         [multipart_response, multipart_not_implemented]
c4644a2:lib.rs:698-710    -> dispatch.rs:24-36          [MAX_KEY_BYTES]
c4644a2:lib.rs:1897-2250  -> dispatch.rs:38-391         [dispatch, query_route_response]
c4644a2:lib.rs:2282-2310  -> dispatch.rs:393-421        [invalid_bucket_name, declared_content_length]
c4644a2:lib.rs:712-757    -> bulk_delete.rs:16-61       [MAX_DELETE_BODY_BYTES, DELETE_FANOUT, const assertion]
c4644a2:lib.rs:2312-2710  -> bulk_delete.rs:63-461      [BufferError, buffer_capped, DeleteRequest, DeleteRequestError, UNHONOURABLE_OBJECT_FIELDS, impl From<()>, malformed_xml, delete_objects, parse_delete_request, char_data, render_delete_result]
c4644a2:lib.rs:832-1454   -> listing.rs:13-640          [iso8601, ListPage, compute_page, list_objects, decode/encode_continuation_token, url_encode_value, project_value, render_contents, render_common_prefixes, ListView, render_list_v2, render_list_v1, list_response]
c4644a2:lib.rs:1456-1784  -> access_log.rs:11-339       [PartialFailure, worst_class, AccessLogged, record_access, impl AccessLogged<S>, impl Stream, impl Drop, finish_response]
c4644a2:lib.rs:2712-3300  -> object.rs:16-604           [serve_get, serve_head, apply_object_headers, full_object_response, partial_content_response, precondition_response, head_partial_content_response, not_modified_response, precondition_failed, range_not_satisfiable, no_such_key, honoured_range, parse_range, digits_or_empty, Conditionals, impl Conditionals, Precondition, evaluate_conditionals, etag_matches]
c4644a2:lib.rs:3625-3712  -> object.rs:606-693          [empty_response, put_object_response, quote_etag, etag_header, content_type_header]
c4644a2:lib.rs:3302-3623  -> dates.rs:5-326             [parse_http_date, epoch_secs_now, shown_modified, date_header, parse_date_field, parse_imf_fixdate, parse_rfc850_date, parse_asctime_date, month_index, is_weekday_abbrev, is_weekday_full, ymd_hms_to_epoch, days_from_civil, days_in_month, is_leap_year]
c4644a2:lib.rs:3714-3771  -> dates.rs:328-385           [http_date, civil_from_days]
c4644a2:lib.rs:3799-4070  -> error.rs:10-281            [xml_escape, error_response, CauseChain, impl Display, record_gateway_error, gateway_error_response, classify]
c4644a2:lib.rs:4074-4077  -> tests.rs:1-4               [wall-clock-exempt comment, #![allow], use super::*]
c4644a2:lib.rs:4079-4986  -> tests.rs:33-934            [error-plane / access-row tests + fixtures]
c4644a2:lib.rs:4988-5801  -> tests/routing.rs:3-807     [path / op-label / key-limit / query-classifier / router tests]
c4644a2:lib.rs:5803-7293  -> tests/responses.rs:3-1468  [formatter, listing/header time, stored-metadata, conditional, range-seam tests]
c4644a2:sigv4.rs:1-817     -> sigv4.rs:1-817            [production half + #[cfg(test)]: byte-identical]
c4644a2:sigv4.rs:819-1269  -> sigv4/tests.rs:1-450      [the sigv4 test module body]
c4644a2:streaming.rs:1-614    -> streaming.rs:1-614     [production half + #[cfg(test)]: byte-identical]
c4644a2:streaming.rs:616-1299 -> streaming/tests.rs:1-673 [the streaming test module body]
```

Every row was checked mechanically. The first and last line of each base span equal the first and
last line of its destination span, modulo the 4-space de-indent, a `pub(crate) ` prefix and a
`(crate::…)` link destination. Destination ends are post-rustfmt.

## 4. Every non-moved hunk, with its reason

I ran `git diff --color-moved=plain --color-moved-ws=allow-indentation-change c4644a2 --
crates/gateway-s3/src`. It reports 14,779 moved lines (7,372 `+` and 7,407 `-`) and 814 blank
lines. That leaves **335 non-moved, non-blank lines: 215 added and 120 removed.** Each belongs to
one of the classes below.

**(a) `mod` declarations (17 lines).**
- `lib.rs:67-75` declares the nine private modules.
- `mod tests {` becomes `mod tests;` in three files:
  - `c4644a2:lib.rs:4073` → `lib.rs:526`
  - `c4644a2:sigv4.rs:818` → `sigv4.rs:818`
  - `c4644a2:streaming.rs:615` → `streaming.rs:615`
- Their closing `}` lines go away: `c4644a2:lib.rs:7294`, `sigv4.rs:1270`, `streaming.rs:1300`.
- `tests.rs:30-31` declares `mod responses; mod routing;`.

**(b) `use` declarations (about 87 lines).**
- The `lib.rs` use block (`c4644a2:lib.rs:67-84`) is rewritten to what the retained code uses
  (`lib.rs:77-92`).
- Each new production module has its own import header in std / external / crate groups.
- `tests.rs:6-28` imports, for the test tree, the names that left the root namespace.
- `tests/routing.rs:1` and `tests/responses.rs:1` are `use super::*;`.
- `sigv4/tests.rs` and `streaming/tests.rs` add no `use`. Their `use super::*;` (and
  `streaming/tests.rs:2` `use crate::sigv4::signing_key_for;`) are moved lines.

**(c) Visibility widened to `pub(crate)` (66 added lines; the matching base lines show as
removed).**
- 52 items. These are attempt 1's 51 plus `digits_or_empty` (`object.rs:463`), which is needed
  by the `dates.rs:121` doc link (§0). The 51 are: `AccessLogged`, `Conditionals`,
  `DecodedQuery`, `MAX_DELETE_BODY_BYTES`, `MAX_KEY_BYTES`, `MultipartOp`, `PartialFailure`,
  `Precondition`, `QueryRoute`, `QueryTarget`, `apply_object_headers`, `bucket_scoped_path`,
  `civil_from_days`, `classify`, `classify_query`, `content_type_header`, `date_header`,
  `delete_objects`, `dispatch`, `empty_response`, `epoch_secs_now`, `error_response`,
  `etag_header`, `etag_matches`, `evaluate_conditionals`, `finish_response`,
  `foreign_subresource_on_delete`, `gateway_error_response`, `http_date`,
  `is_delete_subresource`, `iso8601`, `list_objects`, `list_response`, `multipart_response`,
  `not_modified_response`, `parse_http_date`, `parse_imf_fixdate`, `parse_part_number`,
  `parse_rfc850_date`, `percent_decode_utf8`, `put_object_response`, `query_param`,
  `quote_etag`, `record_gateway_error`, `render_contents`, `serve_get`, `serve_head`,
  `shown_modified`, `split_bucket_key`, `worst_class`, `xml_escape`.
- 2 associated fns:
  - `DecodedQuery::decode` (`c4644a2:lib.rs:478` → `routing.rs:77`), called from `op_label`
    in the root and from the tests.
  - `Conditionals::from_headers` (`c4644a2:lib.rs:3183` → `object.rs:487`), called from the
    tests.
- 12 fields of `AccessLogged` (`c4644a2:lib.rs:1520-1524`, `1530-1532`, `1536-1537`,
  `1541-1542`), because the tests build the struct literally.
- Minimality:
  - Attempt 1 removed each of its 65 widenings in turn and rebuilt
    `-p wyrd-gateway-s3 --all-targets`. All 65 removals broke the build, and those 65 lines are
    byte-identical here.
  - The 66th breaks only rustdoc. Without it, `cargo doc … --document-private-items` reports
    `unresolved link to crate::object::digits_or_empty` (measured).

**(d) Intra-doc link targets (15 added lines carrying 16 links; the 15 base lines show as
removed).** Only `(crate::…)` is inserted, directly after the bracketed text:

| patched line | base line | link → new target |
|---|---|---|
| `routing.rs:66` | `c4644a2:lib.rs:467` | `sigv4::canonical_query` → `crate::sigv4::canonical_query` |
| `multipart.rs:10` | `c4644a2:lib.rs:514` | `parse_part_number` → `crate::routing::parse_part_number` |
| `dispatch.rs:33` | `c4644a2:lib.rs:707` | `MAX_DELETE_BODY_BYTES` → `crate::bulk_delete::MAX_DELETE_BODY_BYTES` |
| `bulk_delete.rs:23` | `c4644a2:lib.rs:719` | `MAX_KEY_BYTES` → `crate::dispatch::MAX_KEY_BYTES` |
| `bulk_delete.rs:33` | `c4644a2:lib.rs:729` | `MAX_KEY_BYTES` → `crate::dispatch::MAX_KEY_BYTES` |
| `listing.rs:15` | `c4644a2:lib.rs:834` | `http_date` → `crate::dates::http_date` |
| `listing.rs:19` | `c4644a2:lib.rs:838` | `http_date` → `crate::dates::http_date` |
| `listing.rs:28` | `c4644a2:lib.rs:847` | `http_date` → `crate::dates::http_date` |
| `listing.rs:442` | `c4644a2:lib.rs:1261` | `http_date` → `crate::dates::http_date` (the `[`iso8601`]` on that line is local, so it is untouched) |
| `listing.rs:632` | `c4644a2:lib.rs:1446` | `AccessLogged` → `crate::access_log::AccessLogged`; `empty_response` → `crate::object::empty_response` |
| `access_log.rs:162` | `c4644a2:lib.rs:1607` | `gateway_error_response` → `crate::error::gateway_error_response` |
| `dates.rs:58` | `c4644a2:lib.rs:3355` | `evaluate_conditionals` → `crate::object::evaluate_conditionals` |
| `dates.rs:85` | `c4644a2:lib.rs:3382` | `iso8601` → `crate::listing::iso8601` (the `[`http_date`]` on that line is local, so it is untouched) |
| `dates.rs:121` | `c4644a2:lib.rs:3418` | `digits_or_empty` → `crate::object::digits_or_empty` |
| `dates.rs:334` | `c4644a2:lib.rs:3720` | `iso8601` → `crate::listing::iso8601` |

These are exactly the 16 links attempt 1's rustdoc run reported, and no others. Re-running
rustdoc over attempt 1's replayed tree gave the same 16 locations.

**(e) rustfmt reflow (the remaining lines, about 78).** `cargo fmt` re-joins lines it had wrapped
at the deeper indent, because the de-indent frees 4 columns:
- `tests.rs:392`, `:528`, `:907`
- `tests/routing.rs:71`, `:341`, `:391`, `:434`, `:754`, `:761`, `:779`
- `tests/responses.rs:467`, `:626`, `:710`, `:715`, `:734`, `:1175`, `:1225`, `:1260`, `:1293`
- `sigv4/tests.rs:13`
- `streaming/tests.rs:75`, `:252`, `:254`, `:283`, `:322`, `:408`, `:448-450`, `:517`

It also wraps one signature at `listing.rs:453-458`: the `pub(crate) ` prefix pushes
`render_contents`' one-line signature (`c4644a2:lib.rs:1272`) from 95 to 106 columns.

**Proof that (e) is layout only.** I ran `tokeq.py`, a token comparison with whitespace and
`\`-continuations normalised and trailing commas before a closing bracket ignored, on the step-1
output against the step-2 output.
- It is **token-identical for every file rustfmt touched but one**: `listing.rs` (2,834 tokens),
  `sigv4/tests.rs` (1,996), `streaming/tests.rs` (3,835), `tests/responses.rs` (6,459) and
  `tests/routing.rs` (5,164).
- The exception is the single rewrite attempt 1 already recorded, at `tests.rs:392`. rustfmt
  turns `with_default(&dispatch, || { gateway_error_response(…) })` into
  `with_default(&dispatch, || gateway_error_response(…))`. That drops a redundant block around a
  single-expression closure body, so behaviour is the same. With that one substitution applied,
  `tests.rs` is token-identical too (4,018 tokens).

Nothing else is edited: no rename, no signature or body change, no prose change, no reordering
within a block, no `#[allow]`, no new dependency, no `Cargo.toml` change.

## 5. Verification evidence

- **Project gate:** `./engine/xtask.sh ci`, which runs `cargo xtask ci` in `$PDCA_WORKTREE`.
  **GREEN: `xtask ci: all checks passed`, exit 0.** No step was skipped. The steps that ran:
  - typos, `lint_docs`, `render_site --check`
  - the gitlink, unsafe and blackbox guards
  - `cargo fmt --all -- --check`
  - workspace `cargo clippy --all-targets` and `cargo build --all-targets`
  - `cargo test --workspace --exclude wyrd-dst`: 204 test binaries plus 22 doc-test runs, 0
    failures
  - cargo-machete; `cargo deny` (offline, including all-features advisories)
  - conformance vectors, statics, deploy-guard
  - DST clippy and the madsim `cargo test -p wyrd-dst`
- **The 81 moved tests run in their new locations.** The `wyrd_gateway_s3` unit binary ran **97
  tests, 97 passed**. Base has the same 97: 49 from `lib.rs`, 13 sigv4, 19 streaming, and 16
  across checksum, crypto and request_id. The runner's names show the new paths
  (`sigv4::tests::…`, `streaming::tests::…`, `tests::routing::…`, `tests::responses::…`).
- **Test inventory:** for each moved module, the base and new (name, test-attribute set) multisets
  are equal: `lib` 49 = 49, `sigv4` 13 = 13, `streaming` 19 = 19. No test body changed except
  rustfmt layout (§4(e)).
- **Rustdoc, with private items** (`cargo doc -p wyrd-gateway-s3 --no-deps
  --document-private-items`): base and patched each report exactly these 7 errors, with identical
  messages and spans:
  - `lib.rs:5:40`, `lib.rs:6:7`, `lib.rs:6:43`: `Gateway::…`
  - `sigv4.rs:365:12`: public-to-private link
  - `streaming.rs:35:8`: public-to-private link
  - `streaming.rs:137:50`: `tests::aws_published_streaming_example`, unresolvable outside
    `cfg(test)` on base too
  - `streaming.rs:190:13`: `crate::Gateway::…`

  The base run was on a `git archive c4644a2` tree in scratch. `grep -c '^error'` gives 8 on
  both, because it also counts the final `error: could not document` line. The brief's "7"
  counts the link errors.
- **Rustdoc, public API only** (`cargo doc -p wyrd-gateway-s3 --no-deps`): base and patched
  report the same 7 errors at the same 7 locations (a `diff` of the location lists is empty).
- **No doc link was silently re-pointed.** "No new error" does not prove that a bare link still
  resolves to the *same* item, so I checked targets.
  - I built both trees' HTML docs with `RUSTDOCFLAGS="--cap-lints warn"`, so the 7 base errors
    do not abort the build.
  - `doclinks_eq.py` (appendix) compares every hyperlink in every item page's main content,
    after resolving relative hrefs and mapping `wyrd_gateway_s3/<new mod>/X` back to
    `wyrd_gateway_s3/X`. It skips the two things a move changes by design: the breadcrumb and
    the source-file links.
  - Result: **171 item pages on both sides, 0 pages with any differing link target, 5,398 links
    on each side.** Every intra-doc link and signature type link points at the same item as on
    base, including the 16 rewritten ones.
- **Public paths:** no `pub` item moved and the crate's `pub mod` set is unchanged. Workspace
  clippy and build `--all-targets` in the gate are green, including the only two dependents,
  `wyrd-server` and `wyrd-validate`. No crate outside
  `crates/gateway-s3/src/` needed an edit.
- **Commit hooks** (`.pre-commit-config.yaml`):
  - `gitleaks stdin --no-banner --redact --ignore-gitleaks-allow` over all 17 changed files, as
    the staged-blob hook runs it: clean.
  - No changed path matches the machine-local-file guard.
  - `cargo fmt --all -- --check` (in the gate) is clean.
- **No outside reference to the moved test paths.** I grepped the repo, excluding
  `crates/gateway-s3/src`, for every moved test fn name. The only hit is an unrelated fn of the
  same name in `crates/server/tests/s3_streaming_trailer.rs:831`. No CI filter or doc names
  `tests::…` paths of this crate.

## 6. Refute-your-own-test (forced)

The verification posture is (a): net-new structure, with no behavioural red to flip. I answer
each question against what *can* go red here.

- **(a) Genuine red?**
  - The success criterion's measurable checks are red on base and green on the patch:
    - `wc -l lib.rs`: 7,294 on base, 526 patched (limit 1,000).
    - Largest inline test module: 3,223 lines at `c4644a2:lib.rs:4072`, plus 687 at
      `streaming.rs:614` and 454 at `sigv4.rs:817` (limit 300). On the patch it is 107
      (`checksum.rs:232`).
  - The rustdoc criterion went red to green across iterations: attempt 1's tree had 23 errors
    and this patch has 7, the same as base.
  - The rustdoc fix also has a measured red with the fix reverted. With the 16 link rewrites
    removed (attempt 1's tree), rustdoc lists the 16 new errors. With only the `digits_or_empty`
    widening removed, it lists 1 new error.
  - The behavioural net (the 81 moved tests plus the workspace's S3 integration tests) is green
    before and after. That is the point of a move: no behavioural red exists to revert to.
- **(b) Production path?** Yes.
  - The tests are the original test code, compiled against the moved production items, not
    copies. No item is defined twice: `split.py` asserts every base line is claimed exactly once,
    and the sigv4 and streaming production halves are byte-identical.
  - The doc-link proof runs real `rustdoc` over the real crate on both sides.
- **(c) Fixture includes the fault?** Not applicable in the usual sense, since no fault is
  injected. The honest residual is that no existing test asserts the `tracing` target of the RED
  events or of the `s3.request` span. A move that changed those targets would have stayed green.
  That is why those four callsites stay in the crate root by construction (§2) rather than
  relying on the suite.

## 7. For the human at sign-off

- **15 doc-comment lines are now 107 to 146 columns wide** (§2). That is the cost of the inline
  link form the brief prescribes without touching prose. rustfmt and the gate accept it. If you
  prefer short lines, the alternative is a reference-definition line per link: +16 lines, which
  Scope does not list as permitted.
- **Stale `lib.rs:<line>` citations outside the crate.** This is out of scope: the brief limits
  the patch to `crates/gateway-s3/src/`, and getwyrd/wyrd#1146 tracks `crates/validate`.
  Besides `crates/validate/src/matrix.rs`, `crates/validate/src/s3/body.rs` and
  `crates/validate/tests/{capability_matrix,s3_client_smoke_verbs}.rs`, these files also cite
  `crates/gateway-s3/src/lib.rs` for items that now live in a sibling module:
  - `docs/design/proposals/draft/0017-blackbox-validation-tool.md:102`, `:264`, `:630`, `:889`,
    `:953`
  - `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2733`
  - `docs/design/adr/0046-bucket-model-real-namespace.md:18`
  - `docs/design/adr/0047-object-metadata-model.md:17`
  - `crates/server/tests/multipart_gateway_seam.rs:78` (`MultipartOp::selector`, now in
    `multipart.rs`)
  - `crates/server/tests/request_capacity_planes.rs:25`
  - `crates/server/src/consistency_observable.rs:14`

  Most of the line numbers were already stale on base. Nothing breaks; these are prose
  pointers. They may be worth folding into #1146.
- **Callsite metadata.** Relocated `tracing` callsites keep their `target`. Their `file`, `line`
  and `module_path` metadata change, as any line-shifting edit does. The server's log layers emit
  `target`, not file, line or module path, so this is invisible in production logs.
- **Test path names change** for 38 `lib.rs` tests (`tests::routing::…`, `tests::responses::…`).
  The sigv4 and streaming test paths are unchanged.
- **Ordering:** this conflicts with #939, which edits `lib.rs`. Land them in different waves, as
  the brief says.
- **Scratch left behind.** The sandbox refused an `rm -rf` of
  `$PDCA_SCRATCH/pdca-builder-1140-split`, so it is still on disk. It holds the base
  `git archive` trees, the base rustdoc build cache (`basetree-target`, the large part), the
  tools and the logs. Everything needed to replay is in the appendix, so the directory is safe to
  delete.
- No new crate root, dependency, `Cargo.toml` change or clock read. The rubric's
  clock/seam/serialization/transaction/await classes do not apply to a move.

## Appendix: the scripts, verbatim

Run all of them from one directory: `split.py` and `tokeq.py` import `rustlex.py` from beside
them. Usage:
- `python3 -I split.py <base src> <dest src> headers.py`
- `python3 -I tokeq.py <dir with rustlex.py> <step-1 file> <step-2 file>`
- `python3 -I doclinks_eq.py <base target/doc/wyrd_gateway_s3> <new target/doc/wyrd_gateway_s3>`

**`split.py`** (v2)

```python
#!/usr/bin/env python3
"""Mechanical, replayable split of crates/gateway-s3/src (getwyrd/wyrd#1140), iteration 2.

Usage: split.py <base crate src dir> <dest crate src dir> <headers.py>

Every destination file is built ONLY from:
  * exact line spans of the base files (1-indexed, inclusive), in base order, joined by one
    blank line where two spans meet;
  * a test-module body de-indented by exactly 4 spaces (it leaves its `mod tests { }`
    wrapper; every one of its lines is blank or starts with 4 spaces, and the only multi-line
    string literals in it are `\\`-newline continuations, whose leading whitespace the compiler
    skips -- checked by rustlex.line_states, asserted below);
  * `pub(crate) ` prefixed onto the definition line of each item in WIDEN (asserted to be a
    unique column-0 definition in the base);
  * an intra-doc link target appended to a bracketed link that a move left unresolvable
    (DOCLINKS: `[`x`]` -> `[`x`](crate::m::x)`, nothing else on the line changes);
  * the hand-written `mod` / `use` header text from headers.py.
No other byte is produced.

Iteration 1 built lib.rs's split from the same spans, widenings and headers (byte-identical
replay of iteration-v1/patch.diff without DOCLINKS / SIBLING_TESTS). Iteration 2 adds
DOCLINKS (16 links) and SIBLING_TESTS (sigv4.rs, streaming.rs test modules).
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rustlex  # noqa: E402

base_dir, src_dir, headers_path = sys.argv[1:4]
BASE_TEXT = open(os.path.join(base_dir, "lib.rs")).read()
BASE = [None] + BASE_TEXT.split("\n")  # BASE[n] is line n
assert len(BASE) - 1 == 7295 and BASE[7295] == "", "unexpected base (want origin/main c4644a2)"
STATES = [None] + rustlex.line_states(BASE_TEXT)

H = {}
exec(open(headers_path).read(), H)
WIDEN = H["WIDEN"]

# ---- production spans: destination -> base line spans (source order) -------------------------
SPANS = {
    "routing.rs": [(406, 509), (555, 696), (759, 830), (3773, 3797)],
    "multipart.rs": [(511, 553), (2252, 2280)],
    "dispatch.rs": [(698, 710), (1897, 2250), (2282, 2310)],
    "bulk_delete.rs": [(712, 757), (2312, 2710)],
    "listing.rs": [(832, 1454)],
    "access_log.rs": [(1456, 1784)],
    "object.rs": [(2712, 3300), (3625, 3712)],
    "dates.rs": [(3302, 3623), (3714, 3771)],
    "error.rs": [(3799, 4070)],
}
# ---- test spans: the body of `mod tests { ... }` (base 4073..7294), de-indented ---------------
TEST_SPANS = {
    "tests.rs": [(4074, 4077), (4079, 4986)],
    "tests/routing.rs": [(4988, 5801)],
    "tests/responses.rs": [(5803, 7293)],
}
# lib.rs keeps base 1-65 (crate docs, forbid, pub mods), 85-282 (config, state, S3Gateway),
# 283-404 (the request plane's RED metrics) and 1786-1895 (`handle`): the four `tracing`
# callsites that take their target from `module_path!()` (lib.rs:368, 395, 397, 1805) stay in
# the crate root so their target stays `wyrd_gateway_s3`. Its `use` block (67-84) and the inline
# test module (4073-7294) are replaced by headers.
LIB_SPANS = [(85, 404), (1786, 1895)]

# ---- visibility widening ---------------------------------------------------------------------
DEF_RE = re.compile(r"^(async fn|fn|struct|enum|const|type) ([A-Za-z_][A-Za-z0-9_]*)\b")
defs = {}
for n in range(1, 4072):
    m = DEF_RE.match(BASE[n] or "")
    if m:
        defs.setdefault(m.group(2), []).append(n)
edited = {}
for name in WIDEN:
    lines = defs.get(name, [])
    assert len(lines) == 1, f"{name}: want one column-0 definition, found {lines}"
    edited[lines[0]] = "pub(crate) " + BASE[lines[0]]
# Associated fns / struct fields reached from another module: (base line, expected prefix,
# which is the member's 4-space indent followed by `fn <name>(` or `<field>:`).
for n, prefix in H.get("WIDEN_MEMBERS", []):
    assert BASE[n].startswith(prefix), (n, prefix, BASE[n])
    assert re.match(r"^    (fn [a-z_]+\(|[a-z_]+:)$", prefix), prefix
    assert n not in edited
    edited[n] = "    pub(crate) " + BASE[n][4:]

# ---- intra-doc link targets ------------------------------------------------------------------
# (base line, link text, new target): the shortcut link `[`<text>`]` on a doc-comment line gets
# the inline destination `(<target>)` appended; the prose and the bracketed text are untouched.
WIDENED_LINES = set(edited)
for n, text, target in H.get("DOCLINKS", []):
    assert n not in WIDENED_LINES, n  # no doc-link line is also a widened definition line
    cur = edited.get(n, BASE[n])
    assert cur.lstrip().startswith("///"), (n, cur)
    link = "[`" + text + "`]"
    assert cur.count(link) == 1, (n, link, cur)
    after = cur[cur.index(link) + len(link):]
    assert not after.startswith(("(", "[", ":")), (n, link, cur)  # a shortcut link, not one with a destination
    assert target.startswith("crate::") and target.endswith(text.split("::")[-1]), (text, target)
    edited[n] = cur.replace(link, link + "(" + target + ")")
DOCLINK_LINES = {n for n, _, _ in H.get("DOCLINKS", [])}


def line(n):
    return edited.get(n, BASE[n])


def take(spans, dedent=False):
    chunks = []
    for start, end in spans:
        out = []
        for n in range(start, end + 1):
            text = line(n)
            if dedent and text:
                assert text.startswith("    "), (n, text)
                assert STATES[n] in (None, "cont"), (n, STATES[n])
                text = text[4:]
            out.append(text)
        chunks.append("\n".join(out))
    return "\n\n".join(chunks) + "\n"


def write(rel, text):
    path = os.path.join(src_dir, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


# Every base line 1..7294 is accounted for exactly once (kept, moved, or a replaced header /
# wrapper / blank separator), so nothing is dropped or duplicated.
REPLACED = set(range(66, 85)) | {4071, 4072, 4073, 4078, 4987, 5802, 7294}
claimed = {}
for dest, spans in list(SPANS.items()) + list(TEST_SPANS.items()) + [("lib.rs", [(1, 65)] + LIB_SPANS)]:
    for s, e in spans:
        for n in range(s, e + 1):
            assert n not in claimed, (n, dest, claimed[n])
            claimed[n] = dest
blank_gaps = [n for n in range(1, 7295) if n not in claimed and n not in REPLACED]
assert all(BASE[n] == "" for n in blank_gaps), [n for n in blank_gaps if BASE[n] != ""]
assert BASE[4071] == "" and BASE[4072] == "#[cfg(test)]" and BASE[4073] == "mod tests {"
assert BASE[4078] == BASE[4987] == BASE[5802] == "" and BASE[7294] == "}"
# every doc-link rewrite lands in a production span (never in the tests, never in a header)
assert all(claimed.get(n) in SPANS for n in DOCLINK_LINES), [(n, claimed.get(n)) for n in DOCLINK_LINES]

for dest, spans in SPANS.items():
    write(dest, H["HEADERS"][dest] + "\n" + take(spans))

write("tests.rs", take([TEST_SPANS["tests.rs"][0]], dedent=True) + H["HEADERS"]["tests.rs"]
      + "\n" + take([TEST_SPANS["tests.rs"][1]], dedent=True))
for dest in ("tests/routing.rs", "tests/responses.rs"):
    write(dest, H["HEADERS"][dest] + "\n" + take(TEST_SPANS[dest], dedent=True))

lib = (take([(1, 65)]) + "\n" + H["HEADERS"]["lib.rs:mods"] + "\n" + H["HEADERS"]["lib.rs:uses"]
       + take(LIB_SPANS) + "\n" + BASE[4072] + "\nmod tests;\n")
write("lib.rs", lib)

# ---- the inline test modules of the pre-existing sigv4.rs / streaming.rs ---------------------
# `#[cfg(test)]` (line a) stays; `mod tests {` (a+1) becomes `mod tests;`; the body (a+2..b-1)
# moves, de-indented by 4, to `<stem>/tests.rs`; the closing `}` (b, the file's last line) goes.
# Lines 1..a are kept byte for byte, so the production half of the file is untouched.
SIBLING_TESTS = {"sigv4.rs": (817, 1270), "streaming.rs": (614, 1300)}
for fname, (a, b) in SIBLING_TESTS.items():
    text = open(os.path.join(base_dir, fname)).read()
    L = [None] + text.split("\n")
    st = [None] + rustlex.line_states(text)
    assert len(L) - 1 == b + 1 and L[b + 1] == "", (fname, len(L))  # `}` is the last line
    assert L[a] == "#[cfg(test)]" and L[a + 1] == "mod tests {" and L[b] == "}", fname
    assert sum(1 for n in range(1, b + 1) if L[n] == "#[cfg(test)]") == 1, fname
    body = []
    for n in range(a + 2, b):
        t = L[n]
        if t:
            assert t.startswith("    "), (fname, n, t)
            assert st[n] in (None, "cont"), (fname, n, st[n])
            t = t[4:]
        body.append(t)
    stem = fname[: -len(".rs")]
    write(fname, "\n".join(L[1 : a + 1]) + "\nmod tests;\n")
    write(os.path.join(stem, "tests.rs"), "\n".join(body) + "\n")
```

**`headers.py`** (v2)

```python
HEADERS = {}
HEADERS['routing.rs'] = """\
use axum::http::Method;

use crate::multipart::MultipartOp;
"""
HEADERS['multipart.rs'] = """\
use axum::http::StatusCode;
use axum::response::Response;

use crate::error::error_response;
use crate::request_id::RequestId;
"""
HEADERS['dispatch.rs'] = """\
use std::time::SystemTime;

use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use futures_util::StreamExt;
use wyrd_gateway_core::{ContainerGateway, ContentHash, MultipartGateway, ObjectGateway};
use wyrd_traits::BoxError;

use crate::bulk_delete::delete_objects;
use crate::error::{error_response, gateway_error_response};
use crate::listing::list_objects;
use crate::multipart::multipart_response;
use crate::object::{empty_response, put_object_response, serve_get, serve_head};
use crate::request_id::RequestId;
use crate::routing::{
    bucket_scoped_path, classify_query, foreign_subresource_on_delete, is_delete_subresource,
    percent_decode_utf8, split_bucket_key, DecodedQuery, QueryRoute, QueryTarget,
};
use crate::sigv4;
use crate::streaming;
use crate::AppState;
"""
HEADERS['bulk_delete.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::StreamExt;
use wyrd_gateway_core::{ContainerGateway, MultipartGateway, ObjectGateway};
use wyrd_traits::{BoxError, ErrorClass};

use crate::access_log::{worst_class, PartialFailure};
use crate::crypto;
use crate::error::{classify, error_response, record_gateway_error, xml_escape};
use crate::listing::list_response;
use crate::request_id::RequestId;
use crate::sigv4;
use crate::AppState;
"""
HEADERS['listing.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use wyrd_gateway_core::{ContainerGateway, ListedObject, MultipartGateway, ObjectGateway};

use crate::dates::{civil_from_days, date_header, epoch_secs_now, shown_modified};
use crate::error::{error_response, gateway_error_response, xml_escape};
use crate::object::{etag_header, quote_etag};
use crate::request_id::RequestId;
use crate::routing::query_param;
use crate::AppState;
"""
HEADERS['access_log.rs'] = """\
use std::time::SystemTime;

use axum::body::Body;
use axum::http::Method;
use axum::response::Response;
use wyrd_traits::ErrorClass;

use crate::emit_request_red;
use crate::request_id::RequestId;
"""
HEADERS['object.rs'] = """\
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use wyrd_gateway_core::{
    resolve_byte_range, ByteRange, ObjectGateway, ObjectMeta, ObjectRead, ObjectStream,
    RangeOutcome, RangeRead,
};

use crate::dates::{date_header, epoch_secs_now, http_date, parse_http_date, shown_modified};
use crate::error::{error_response, gateway_error_response};
use crate::request_id::RequestId;
use crate::AppState;
"""
HEADERS['dates.rs'] = """\
use std::time::SystemTime;

use axum::http::HeaderValue;
"""
HEADERS['error.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use wyrd_gateway_core::GatewayError;
use wyrd_traits::BoxError;

use crate::request_id::RequestId;
use crate::streaming;
"""
HEADERS['lib.rs:uses'] = """\
use std::sync::Arc;
use std::time::SystemTime;

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method};
use axum::response::Response;
use axum::Router;
use tracing::Instrument;
use wyrd_gateway_core::{ContainerGateway, MultipartGateway, ObjectGateway};
use wyrd_traits::ErrorClass;

use crate::access_log::{finish_response, PartialFailure};
use crate::dispatch::dispatch;
use crate::request_id::RequestIds;
use crate::routing::{bucket_scoped_path, is_delete_subresource, DecodedQuery};
use crate::sigv4::Credentials;
"""
HEADERS['tests.rs'] = """\

use axum::body::Body;
use axum::http::StatusCode;
use wyrd_gateway_core::{
    ByteRange, ContentHash, GatewayError, ListedObject, ObjectMeta, ObjectRead, ObjectStream,
    RangeOutcome, RangeRead,
};
use wyrd_traits::BoxError;

use crate::access_log::AccessLogged;
use crate::bulk_delete::MAX_DELETE_BODY_BYTES;
use crate::dates::{date_header, http_date, parse_imf_fixdate, parse_rfc850_date, shown_modified};
use crate::dispatch::MAX_KEY_BYTES;
use crate::error::{classify, error_response, gateway_error_response, xml_escape};
use crate::listing::{iso8601, render_contents};
use crate::multipart::MultipartOp;
use crate::object::{
    apply_object_headers, content_type_header, empty_response, etag_header, etag_matches,
    evaluate_conditionals, not_modified_response, Conditionals, Precondition,
};
use crate::routing::{
    classify_query, foreign_subresource_on_delete, parse_part_number, percent_decode_utf8,
    split_bucket_key, QueryRoute, QueryTarget,
};

mod responses;
mod routing;
"""
HEADERS['tests/routing.rs'] = """\
use super::*;
"""
HEADERS['tests/responses.rs'] = """\
use super::*;
"""
HEADERS['lib.rs:mods'] = """\
mod access_log;
mod bulk_delete;
mod dates;
mod dispatch;
mod error;
mod listing;
mod multipart;
mod object;
mod routing;
"""
WIDEN = [
    'AccessLogged',
    'Conditionals',
    'DecodedQuery',
    'MAX_DELETE_BODY_BYTES',
    'MAX_KEY_BYTES',
    'MultipartOp',
    'PartialFailure',
    'Precondition',
    'QueryRoute',
    'QueryTarget',
    'apply_object_headers',
    'bucket_scoped_path',
    'civil_from_days',
    'classify',
    'classify_query',
    'content_type_header',
    'date_header',
    'delete_objects',
    'digits_or_empty',
    'dispatch',
    'empty_response',
    'epoch_secs_now',
    'error_response',
    'etag_header',
    'etag_matches',
    'evaluate_conditionals',
    'finish_response',
    'foreign_subresource_on_delete',
    'gateway_error_response',
    'http_date',
    'is_delete_subresource',
    'iso8601',
    'list_objects',
    'list_response',
    'multipart_response',
    'not_modified_response',
    'parse_http_date',
    'parse_imf_fixdate',
    'parse_part_number',
    'parse_rfc850_date',
    'percent_decode_utf8',
    'put_object_response',
    'query_param',
    'quote_etag',
    'record_gateway_error',
    'render_contents',
    'serve_get',
    'serve_head',
    'shown_modified',
    'split_bucket_key',
    'worst_class',
    'xml_escape',
]
WIDEN_MEMBERS = [
    (478, '    fn decode('),
    (1520, '    inner:'),
    (1521, '    request_id:'),
    (1522, '    started:'),
    (1523, '    status:'),
    (1524, '    bytes:'),
    (1530, '    declared:'),
    (1531, '    finished:'),
    (1532, '    span:'),
    (1536, '    op:'),
    (1537, '    class:'),
    (1541, '    partial_failure:'),
    (1542, '    metrics:'),
    (3183, '    fn from_headers('),
]
# Intra-doc links a move left unresolvable: (base lib.rs line, link text, new target).
DOCLINKS = [
    (467, 'sigv4::canonical_query', 'crate::sigv4::canonical_query'),
    (514, 'parse_part_number', 'crate::routing::parse_part_number'),
    (707, 'MAX_DELETE_BODY_BYTES', 'crate::bulk_delete::MAX_DELETE_BODY_BYTES'),
    (719, 'MAX_KEY_BYTES', 'crate::dispatch::MAX_KEY_BYTES'),
    (729, 'MAX_KEY_BYTES', 'crate::dispatch::MAX_KEY_BYTES'),
    (834, 'http_date', 'crate::dates::http_date'),
    (838, 'http_date', 'crate::dates::http_date'),
    (847, 'http_date', 'crate::dates::http_date'),
    (1261, 'http_date', 'crate::dates::http_date'),
    (1446, 'AccessLogged', 'crate::access_log::AccessLogged'),
    (1446, 'empty_response', 'crate::object::empty_response'),
    (1607, 'gateway_error_response', 'crate::error::gateway_error_response'),
    (3355, 'evaluate_conditionals', 'crate::object::evaluate_conditionals'),
    (3382, 'iso8601', 'crate::listing::iso8601'),
    (3418, 'digits_or_empty', 'crate::object::digits_or_empty'),
    (3720, 'iso8601', 'crate::listing::iso8601'),
]
```

**`rustlex.py`** (unchanged from iteration 1)

```python
r"""Minimal Rust lexer: enough to know, for each line, whether it STARTS inside a string
literal (and of which kind), and to blank out comments + literals for identifier scans.

line_states(text) -> list per line of one of:
    None            line starts in code (or inside a comment)
    "cont"          line starts inside a non-raw string literal right after a `\`-newline
                    escape (leading whitespace is skipped by the compiler)
    "literal"       line starts inside a string literal whose newline is PART of the value
"""


def _scan(text):
    """Yield (kind, start, end) spans: kind in {'code','comment','string','char'}."""
    i, n = 0, len(text)
    out = []
    code_start = 0

    def flush(upto):
        if upto > code_start:
            out.append(("code", code_start, upto))

    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            flush(i)
            j = text.find("\n", i)
            j = n if j == -1 else j
            out.append(("comment", i, j))
            i = code_start = j
            continue
        if two == "/*":
            flush(i)
            depth, j = 1, i + 2
            while j < n and depth:
                if text[j:j + 2] == "/*":
                    depth, j = depth + 1, j + 2
                elif text[j:j + 2] == "*/":
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            out.append(("comment", i, j))
            i = code_start = j
            continue
        # raw strings: r"..", r#".."#, br#".."#
        prev_ident = i > 0 and (text[i - 1].isalnum() or text[i - 1] == "_")
        if not prev_ident and (c == "r" or (two == "br")):
            k = i + (2 if two == "br" else 1)
            hashes = 0
            while k < n and text[k] == "#":
                hashes += 1
                k += 1
            if k < n and text[k] == '"':
                flush(i)
                close = '"' + "#" * hashes
                j = text.find(close, k + 1)
                assert j != -1, "unterminated raw string"
                j += len(close)
                out.append(("rawstring", i, j))
                i = code_start = j
                continue
        if c == '"' or (two == 'b"' and not prev_ident):
            flush(i)
            j = i + (2 if c == "b" else 1)
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(("string", i, j))
            i = code_start = j
            continue
        if c == "'" or (two == "b'" and not prev_ident):
            s = i + (2 if c == "b" else 1)
            # char literal: 'x' or '\..' ; otherwise a lifetime / label
            if s < n and text[s] == "\\":
                j = text.find("'", s + 2)
                # handle '\'' : escape then quote
                if text[s + 1] == "'":
                    j = s + 2
                flush(i)
                out.append(("char", i, j + 1))
                i = code_start = j + 1
                continue
            if s + 1 < n and text[s + 1] == "'":
                flush(i)
                out.append(("char", i, s + 2))
                i = code_start = s + 2
                continue
            # multi-byte char like '\u{e9}' handled above; 'é' (2+ bytes in str is 1 char)
            i += 1
            continue
        i += 1
    flush(n)
    return out


def line_states(text):
    spans = _scan(text)
    line_starts = [0]
    for idx, ch in enumerate(text):
        if ch == "\n":
            line_starts.append(idx + 1)
    states = [None] * len(line_starts)
    for kind, s, e in spans:
        if kind not in ("string", "rawstring"):
            continue
        for li, ls in enumerate(line_starts):
            if s < ls < e:
                # the newline just before this line is inside the literal
                prev = text[s:ls - 1]
                # count trailing backslashes of the previous physical line
                bs = len(prev) - len(prev.rstrip("\\"))
                if kind == "string" and bs % 2 == 1:
                    states[li] = "cont"
                else:
                    states[li] = "literal"
    return states


def code_only(text):
    """Text with comments and literals blanked to spaces (newlines kept)."""
    chars = list(text)
    for kind, s, e in _scan(text):
        if kind != "code":
            for k in range(s, e):
                if chars[k] != "\n":
                    chars[k] = " "
    return "".join(chars)
```

**`tokeq.py`** (unchanged from iteration 1)

```python
"""Assert two Rust sources are token-identical modulo whitespace and trailing commas."""
import re, sys
sys.path.insert(0, sys.argv[1])
import rustlex

def toks(path):
    text = open(path).read()
    out = []
    for kind, s, e in rustlex._scan(text):
        seg = text[s:e]
        if kind == "comment":
            out.append(("comment", re.sub(r"\s+", " ", seg).strip()))
        elif kind in ("string", "rawstring", "char"):
            # `\`-newline continuations: the compiler skips the newline + leading whitespace
            out.append((kind, re.sub(r"\\\n\s*", "\\\n", seg) if kind == "string" else seg))
        else:
            for t in re.findall(r"[A-Za-z_0-9]+|::|->|=>|\S", seg):
                out.append(("code", t))
    # drop trailing commas (a comma directly before a closing bracket)
    res = []
    for i, t in enumerate(out):
        if t == ("code", ",") and i + 1 < len(out) and out[i + 1][0] == "code" and out[i + 1][1] in ")]}":
            continue
        res.append(t)
    return res

a, b = toks(sys.argv[2]), toks(sys.argv[3])
assert a == b, next((i, a[i], b[i]) for i in range(min(len(a), len(b))) if a[i] != b[i])
print("token-identical:", sys.argv[3], len(a), "tokens")
```

**`doclinks_eq.py`** (new)

```python
"""Compare every hyperlink in every item page's main content between two rustdoc HTML trees.

Usage: doclinks_eq.py <base doc/wyrd_gateway_s3> <new doc/wyrd_gateway_s3>

An item page (fn./struct./enum./const./type./trait./constant./static. *.html, at any depth) is
keyed by its path with the nine split modules' directory stripped, so base
`wyrd_gateway_s3/fn.http_date.html` and new `wyrd_gateway_s3/dates/fn.http_date.html` are the
same key. Each `href` in the page's `<section id="main-content">` is resolved against the page's
own location and normalised the same way (anchor kept), giving the *target item*. The two trees
must have the same set of item pages and, per page, the same multiset of link targets: so every
intra-doc link (and signature type link) points at the same item as before the split.
"""
import collections
import os
import posixpath
import re
import sys

SPLIT = {"access_log", "bulk_delete", "dates", "dispatch", "error", "listing", "multipart",
         "object", "routing"}
ITEM = re.compile(r"^(fn|struct|enum|constant|const|type|trait|static|macro)\.[A-Za-z0-9_]+\.html$")


def norm(rel):
    parts = rel.split("/")
    if len(parts) >= 2 and parts[0] == "wyrd_gateway_s3" and parts[1] in SPLIT:
        parts = parts[:1] + parts[2:]
    return "/".join(parts)


def links(doc_root):
    top = os.path.dirname(doc_root.rstrip("/"))
    out = {}
    for d, _, files in os.walk(doc_root):
        for f in files:
            if not ITEM.match(f):
                continue
            path = os.path.join(d, f)
            rel = os.path.relpath(path, top)
            html = open(path).read()
            m = re.search(r'<section id="main-content"[^>]*>(.*)</section>', html, re.S)
            assert m, path
            body = m.group(1)
            # drop the [src] links (source files/lines, which a move changes by design) and the
            # breadcrumb (the item's own module path, which a move changes by design)
            body = re.sub(r'<a class="src[^"]*"[^>]*>.*?</a>', "", body, flags=re.S)
            body, nb = re.subn(r'<div class="rustdoc-breadcrumbs">.*?</div>', "", body, count=1,
                               flags=re.S)
            assert nb == 1, path
            targets = collections.Counter()
            for href in re.findall(r'<a [^>]*href="([^"]+)"', body):
                if href.startswith(("http://", "https://", "#")):
                    targets[href] += 1
                    continue
                if "/src/" in href or href.startswith("src/"):
                    continue
                frag = ""
                if "#" in href:
                    href, frag = href.split("#", 1)
                    frag = "#" + frag
                tgt = posixpath.normpath(posixpath.join(posixpath.dirname(rel), href))
                targets[norm(tgt) + frag] += 1
            out[norm(rel)] = targets
    return out


base, new = links(sys.argv[1]), links(sys.argv[2])
only_b, only_n = sorted(set(base) - set(new)), sorted(set(new) - set(base))
print("item pages: base", len(base), "new", len(new))
print("only in base:", only_b)
print("only in new:", only_n)
diff = 0
for k in sorted(set(base) & set(new)):
    if base[k] != new[k]:
        diff += 1
        print("DIFF", k, "base-only:", dict(base[k] - new[k]), "new-only:", dict(new[k] - base[k]))
print("pages compared:", len(set(base) & set(new)), "pages with differing link targets:", diff)
print("total links base", sum(sum(c.values()) for c in base.values()),
      "new", sum(sum(c.values()) for c in new.values()))
```
