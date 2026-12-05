# Adversarial review — issue 1140 / gateway-s3-lib-split

**Bottom line:** I tried to show that this move-only split changes behaviour and could not. The two findings below are a doc-link problem the builder can fix, and a scope question for a human. The other bullets record what I checked and found clean.

## What I checked independently (all at `$PDCA_TARGET`, base `ede8be4` = c4644a2)

- **The patch is what was checked.** `git apply patch.diff` on a clean `git archive HEAD` gives exactly the `$PDCA_TARGET` working tree (`diff -r` is empty). `patch.diff` touches only `crates/gateway-s3/src/`, which meets brief criterion (ii).
- **Nothing was dropped or invented.** A line-for-line match of base `lib.rs` (7,294 lines) against the 13 post files covers every non-blank base line. The only lines left over are:
  - `use`/`mod` declarations.
  - `fn` → `pub(crate) fn` and field → `pub(crate)` widening. Each widened item is used outside its own module, for example the `AccessLogged {..}` struct literals at `crates/gateway-s3/src/tests.rs:678` and `:780`.
  - The `render_contents` signature re-wrap at `crates/gateway-s3/src/listing.rs:453-458`, which happens because the `pub(crate) ` prefix pushes the line past 100 columns.
  - rustfmt changes in the tests (next bullet).

  Comparing top-level items with whitespace ignored, the production code matches 1098/1098 and the tests match 478/478, apart from those cases.
- **Test edits are formatting only.** De-indenting the base test module by 4 and running `rustfmt --edition 2021` gives back all 65 top-level test functions byte-for-byte as they now appear in `tests.rs`, `tests/responses.rs` and `tests/routing.rs`. So the three token-level changes come from rustfmt, not from the builder, and change nothing:
  - closure braces dropped at `crates/gateway-s3/src/tests.rs:392`
  - trailing commas dropped at `crates/gateway-s3/src/tests/responses.rs:626` and `:710`

  No multi-line string literal changed. All 45 lines that sit inside a string are `\`-continuations, so de-indenting them cannot change the string's value.
- **No test lost.** `cargo test -p wyrd-gateway-s3 --lib -- --list` lists 97 tests on base and 97 on post, with identical names. The 49 crate-root tests are now split 11 / 23 / 15 across `tests`, `tests::responses` and `tests::routing`. Both `mod responses;` and `mod routing;` are declared (`crates/gateway-s3/src/tests.rs:30-31`), so neither file is silently left out of the build.
- **Tests pass after the move.** `cargo test -p wyrd-gateway-s3` reports 97 passed, 0 failed. I forced a rebuild of the post sources first, because a shared target dir otherwise re-lists the stale base binary.
- **No location-sensitive behaviour.**
  - Every `tracing` event in a moved module names its target explicitly (`access_log.rs:132`, `dispatch.rs:69`, `error.rs:128`, `error.rs:140`), so log targets and EnvFilter matching don't change.
  - There are no `module_path!`, `type_name`, `file!`, `include_*!` or `#[cfg]`-gated items in the moved code, and no glob imports in production modules.
  - Every public path resolves as before: `S3Config`, `S3Gateway`, `TlsIdentity` and `UNKNOWN_SERVER_VERSION` stay in `lib.rs:99-286`, and the five `pub mod`s are unchanged.
  - Nothing outside the crate refers to a relocated test path, and `.cargo/mutants.toml` has no path-keyed gateway entries.
- **The C4-verify "fail" is a harness misconfiguration, not a failing test.** The gate ran `cargo test -p wyrd-gateway-s3 --test responses --test routing` (`gate-logs/C4-verify.log`). That treats `src/tests/{responses,routing}.rs` as integration-test targets, but they are unit-test submodules, so cargo answers "no test target named `responses`". The gate never ran a test. The correct green leg is the lib-test run above, and it is green.
- **Line limits hold for every file the patch touches.** `lib.rs` is 526 lines. The largest new file is `tests/responses.rs` at 1,468 lines. The only inline test module in a touched production file is `lib.rs:525-526`.

## Findings

- NEEDS-HUMAN [impl] — **The split breaks 16 intra-doc links, against the workspace's `broken_intra_doc_links = "deny"` (`Cargo.toml:291`).**
  - Doc comments moved word-for-word into new modules still link by bare name to items that now live in sibling modules.
  - `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` goes from 7 errors on base to 23 on post.
  - The new failures:
    - `crates/gateway-s3/src/dates.rs:58`: `evaluate_conditionals`
    - `dates.rs:85` and `:334`: `iso8601`
    - `dates.rs:121`: `digits_or_empty`
    - `listing.rs:15`, `:19`, `:28` and `:442`: `http_date`
    - `listing.rs:632`: `AccessLogged` and `empty_response`
    - `bulk_delete.rs:23` and `:33`: `MAX_KEY_BYTES`
    - `dispatch.rs:33`: `MAX_DELETE_BODY_BYTES`
    - `access_log.rs:162`: `gateway_error_response`
    - `multipart.rs:10`: `parse_part_number`
    - `routing.rs:66`: `sigv4::canonical_query`
  - The fix fits within the brief's Scope without rewriting any comment: add `#[cfg(doc)] use crate::<module>::<item>;` declarations, which Scope permits as `use` declarations, in each affected module. That puts the names back in scope for rustdoc only.
  - Low severity: `cargo doc` already fails on base and no CI gate runs it. A human may waive this, but it is new link rot that this diff introduces.
- NEEDS-HUMAN [human] — **One success criterion fails if read literally.** The brief's criterion "no inline `#[cfg(test)]` module over 300 lines left in a production file" (brief.md:6) does not hold across `crates/gateway-s3/src/`:
  - `crates/gateway-s3/src/sigv4.rs:817` opens a 454-line inline test module.
  - `crates/gateway-s3/src/streaming.rs:614` opens a 687-line one.

  The patch doesn't touch either file. #1139 has "one PR per file", so the criterion is most likely meant to cover only the pieces carved out of `lib.rs`, and those pass. The human should confirm that reading at sign-off, and confirm that `sigv4.rs` and `streaming.rs` are tracked under #1139, rather than recording the criterion as met crate-wide.
- NEEDS-HUMAN [human] — **The capability matrix's source citations now point at the wrong file, and no test catches it.**
  - `crates/validate/src/matrix.rs:250-253` (the `gw!` macro) builds every row's citation as `crates/gateway-s3/src/lib.rs:<line>`. The cited lines run from 855 to 3404 (`matrix.rs:286-336`).
  - After the split, `lib.rs` is 526 lines, so every citation points past the end of the file. The cited code now lives in other modules, for example the CopyObject refusal is at `crates/gateway-s3/src/dispatch.rs:190`.
  - `crates/validate/tests/capability_matrix.rs:320` and `:341` only check the citation's prefix and line-number text, so they stay green.
  - The line numbers were already wrong on base: it cites `:1865-1871`, but the code was at base `lib.rs:2049`. The split newly makes the file part wrong as well.
  - Fixing this means editing `crates/validate`, which the brief forbids (a "crate outside crates/gateway-s3/src/ needing an edit" counts as red). The right handling is to decline it here with a follow-up issue reference under #1139, not to fix it in this PR.

## Claims I tested and could not refute

- I tried to break "behaviour unchanged" five ways and every attempt failed: name-resolution or trait-method drift, tracing target drift, string-literal whitespace drift, a lost or unwired test module, and a broken public path.
- "No test changed except in location" holds, apart from the rustfmt-required changes listed above.
- Check criterion (iii) needs every non-moved hunk listed in build-notes, which I was not given. The rustfmt test changes and the `render_contents` re-wrap will show as un-moved under `--color-moved`, so the reviewer should confirm build-notes lists them. Whether or not it does, none of them changes behaviour.

<!-- pdca:leaf-complete -->
