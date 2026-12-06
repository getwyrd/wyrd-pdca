## Summary
**User impact:** none at runtime. This is a maintainer-facing change: the S3 gateway no longer
lives in one 7,294-line file, so changes to S3 handlers are cheaper to review.

`crates/gateway-s3/src/lib.rs` is split into modules by S3 operation family. Behaviour, every
public path and every log target are unchanged.

Reported in [#1140](https://github.com/getwyrd/wyrd/issues/1140). Part of #1139, which splits
the four largest source files one PR at a time.

## What to look at
- **`crates/gateway-s3/src/lib.rs`** (now 526 lines): the module docs and imports, the
  gateway's configuration and state, then the `mod` and `pub use` declarations.
- **Read the diff with moves highlighted:**
  `git diff --color-moved=plain --color-moved-ws=allow-indentation-change origin/main...`.
  Apart from moved blocks, you'll see:
  - `mod`/`use` lines and `pub(crate)` visibility;
  - a few rustfmt reflows of moved lines;
  - 16 intra-doc links whose target now names the item's new module, for example
    ``[`http_date`](crate::dates::http_date)``. Only the link target changes, never the prose.
    Without these, the moved doc comments would link by bare name to items now in sibling
    modules, which `broken_intra_doc_links = "deny"` rejects.
- **Log targets are unchanged.** Every `tracing` event in the moved code already sets an
  explicit `target:` (`wyrd.gateway.s3.access`, `.auth`, `.error`).
- **Not in this PR:** a few comments and citations in other crates name
  `crates/gateway-s3/src/lib.rs` for code that now lives in a submodule. They are in
  `crates/validate` (the capability matrix and its test) and in some `crates/server` tests.
  They are tracked in #1146, so this PR stays inside `crates/gateway-s3`.

| Was (`lib.rs` on `main`) | Now |
|---|---|
| request routing, query decoding, `parse_part_number` | `routing.rs` |
| the per-operation dispatch | `dispatch.rs` |
| GetObject / PutObject / HeadObject, conditionals | `object.rs` |
| ListObjects / ListBuckets | `listing.rs` |
| `MultipartOp` | `multipart.rs` |
| DeleteObjects | `bulk_delete.rs` |
| access logging (`AccessLogged`) | `access_log.rs` |
| HTTP and ISO-8601 dates | `dates.rs` |
| error responses, `xml_escape` | `error.rs` |
| inline `mod tests` (`:4072-7294`) | `tests.rs`, `tests/routing.rs`, `tests/responses.rs` |
| `sigv4.rs` inline tests (`:817`) | `sigv4/tests.rs` |
| `streaming.rs` inline tests (`:614`) | `streaming/tests.rs` |

## Verification
- **No caller changed.** The diff touches only `crates/gateway-s3/src/`.
- **Behaviour unchanged.** `cargo xtask ci` is green on the patched tree, with no test edited
  except in location. The TiKV-featured build is clean too.
- **Docs.** `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` reports the same
  7 errors as on `main`, none new.
- **Sizes.** `lib.rs` is 526 lines. The largest file is `tests/responses.rs` at 1,468 lines.
  No inline test module over 300 lines is left in the crate.

Fixes #1140
