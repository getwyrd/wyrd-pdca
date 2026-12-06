# Adversarial review: issue 1140 / gateway-s3-lib-split

**Verdict: not refuted.** I treated this as a move-only refactor and tried to show that it is not one: that it changes behaviour, loses or reorders code, drops tests, adds unpermitted edits, or breaks doc links. Every attack failed. I did all of it myself in a scratch clone at base `c4644a2` with `patch.diff` applied, using the real toolchain (cargo 1.97). None of it relies on the builder's framing. The one remaining item is a scope question about comments in other crates.

## Refutation attempts that failed

- **Hidden edits in the moved code: refuted, the move is clean.** I compared base `lib.rs` + `sigv4.rs` + `streaming.rs` with all 17 post files as multisets of tokens. I first stripped `use` / `mod` declarations, the `pub(crate)` keyword, and `](crate::…)` link targets.
  - What remains is three `mod tests { … }` wrappers, 4 trailing commas and one closure brace pair. All of it is rustfmt reflow.
  - A line-run mapping shows every new file is a few unbroken spans of base lines, kept in base order. For example, `crates/gateway-s3/src/dispatch.rs:23-37` comes from base `lib.rs:696-710` and `dispatch.rs:38-392` from base `lib.rs:1896-2250`. Nothing is reordered inside a span.
  - The only lines git does not mark as moved are `mod` / `use` lines (e.g. `lib.rs:67-75`), `pub(crate)` signatures, rewritten link targets, and rustfmt reflows (`listing.rs:453-458` `render_contents`, the dedented test lines).
- **The tests were retyped rather than moved: refuted.** I re-did the move by dedenting the base test modules and running `rustfmt --edition 2021`.
  - For `sigv4.rs` and `streaming.rs` the output is byte-identical to `crates/gateway-s3/src/sigv4/tests.rs` and `crates/gateway-s3/src/streaming/tests.rs`.
  - For `lib.rs`, the output matches `tests.rs:32-934` + `tests/routing.rs:3-808` + `tests/responses.rs:3-1468`, joined in base order. The only difference is two blank lines where the file was cut.
  - The closure brace removed at `tests.rs:392` (`with_default(&dispatch, || gateway_error_response(…))`) is rustfmt's own change, not a hand edit.
- **Tests lost or renamed: refuted.**
  - `cargo test -p wyrd-gateway-s3 --lib -- --list` lists 97 tests on base and 97 on post, with the same test function names. All 97 pass in my run, matching `gate-logs/C4-ci.log`.
  - 38 tests now live under `tests::routing::*` / `tests::responses::*` (`tests.rs:30-31`). The brief's "Test file" line asks for a single `tests.rs`, but that file would be about 3,220 lines, over the 2,500 cap, so the extra split is required.
  - A grep of the repo finds no reference to any of those 38 test names (validate matrix, docs, CI config, `.cargo/mutants.toml`).
  - The test-module allow `#![allow(clippy::disallowed_methods)]` at `tests.rs:3` also covers both child modules.
- **Broken or retargeted intra-doc links, or unneeded visibility widening: refuted.**
  - `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` gives 7 errors on base and 7 on post, the same set (`lib.rs:5-6`, `sigv4.rs:365`, `streaming.rs:35/137/190`).
  - Every rewritten link target points at the item the bare name used to resolve to.
  - `object.rs:463` `digits_or_empty` is the only widened item that no other module calls. When I made it private again, rustdoc went to 8 errors (unresolved link at `dates.rs:121`), so the brief's doc criterion requires that widening.
  - Every other `pub(crate)` item is used from another module or from the tests.
- **Behaviour changes caused by moving code between modules: none found.**
  - Every log event in the moved code sets an explicit `target:` (`access_log.rs:132`, `dispatch.rs:69`, `error.rs:128/140`), so moving it doesn't change the event's target. The one event without a target (`lib.rs:403`, the duration histogram) stays in the crate root.
  - The server's log formatter emits no file or module path.
  - The crate has no features and no non-test `cfg` gates. No moved code uses `include_*!`, insta snapshots or `type_name`.
  - The new files import no trait that base `lib.rs` did not already import, so no method call can quietly resolve to a different trait.
  - The `pub` items in `lib.rs` are identical (`lib.rs:61-65`, `99-286`). The compile-time `const _` assertion in `bulk_delete.rs:57` still compiles.
- **Size limits: hold.**
  - `lib.rs` is 526 lines and the largest file is `tests/responses.rs` at 1,468.
  - The inline test modules left in production files are all small: `checksum.rs:233` (about 105 lines), `crypto.rs:86`, `request_id.rs:87`.
  - `patch.diff` touches only `crates/gateway-s3/src/`.
- **The reviewer's verdict:** I found no claim in `check-gates.json` or the brief that the evidence doesn't support.
  - The `C4-verify` "fail" row (`gate-logs/C4-verify.log`) is not caused by the patch. The harness ran `cargo test --test responses --test routing`, mistaking the new unit-test submodules under `src/tests/*.rs` for integration-test targets. The brief says no red-to-green check applies to a move.
  - `C4-diff-cov` could not run because `cargo-llvm-cov` is not installed. That does not matter for a move-only change.

## For the human

- NEEDS-HUMAN [human] — This diff makes some comments in other crates point at the wrong file, and the tracking issue #1146 doesn't cover them. The brief scopes #1146 to `crates/validate/src/matrix.rs` only. These comments name `crates/gateway-s3/src/lib.rs`, but the code they mean has moved:
  - `crates/server/tests/multipart_gateway_seam.rs:78` names `MultipartOp::selector`, now at `multipart.rs:42`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs:607` names `xml_escape`, now at `error.rs:14`.
  - `crates/server/tests/request_capacity_planes.rs:25` describes the body-completion deferral, now in `access_log.rs` (`AccessLogged`, `:74`).

  Also, the test at `crates/validate/tests/capability_matrix.rs:320` asserts that every matrix citation starts with `crates/gateway-s3/src/lib.rs:`, so it has to change in the same PR as the #1146 fix. The brief forbids edits outside `crates/gateway-s3/src/`, so this needs a decision, not a builder fix: widen #1146 to cover these, or open a sibling issue. Comments that cite line numbers, such as `s3_client_smoke_verbs.rs:4561` (`lib.rs:935-944`), were already stale on base and are not raised here.

<!-- pdca:leaf-complete -->
