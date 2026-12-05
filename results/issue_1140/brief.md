# Brief — issue 1140 / gateway-s3-lib-split

- **Slug:** gateway-s3-lib-split
- **Track:** foundations
- **Defect:** `crates/gateway-s3/src/lib.rs` is 7,294 lines: ~4,070 of production code (config, state, `S3Gateway`, query decoding, `MultipartOp`, access logging, and every S3 handler) plus a ~3,220-line inline `mod tests` from `lib.rs:4072`. Every change to the gateway reads the whole file, for the human and for each of the five model passes per PDCA round (getwyrd/wyrd#1139).
- **Success criterion:** `crates/gateway-s3/src/lib.rs` is split with behaviour unchanged: no file in `crates/gateway-s3/src/` over 2,500 lines, `lib.rs` under 1,000, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/gateway-s3/src/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope. The two oversized inline test modules in files that already existed also move out: `sigv4.rs:817` (~453 lines) and `streaming.rs:614` (~686), since the 300-line limit covers the whole crate. No new rustdoc errors: `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items` reports no more errors than on origin/main (7 there today), so no intra-doc link the move broke is left broken.
- **Falsifiability:** red is any of: a crate outside crates/gateway-s3/src/ needing an edit (a public path broke), a compile error, a test failing in its new location, a file over the limit, or a non-moved hunk outside Scope's permitted list — all observable at Check in the bundle's worktree (`cargo xtask ci`, `wc -l`, `git diff --color-moved`).
- **Invariant to restore:** code organisation only — every public path of the crate resolves as before and no behaviour changes (getwyrd/wyrd#1139: "pure, behaviour-preserving refactors … no public API change").
- **Conflicts with:** 939
- **Ordering note:** #939 edits `crates/gateway-s3/src/lib.rs`; a move under it would conflict with every hunk, so they go in different waves.
- **Repo + branch target:** getwyrd/wyrd @ main (line numbers below are origin/main c4644a2; re-check them if main has moved)
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** accepted — move-only refactor: the diff bytes are relocated code, not new logic, and splitting the move would leave a half-moved file on main. Part of getwyrd/wyrd#1139, one PR per file as that issue decided.
- **Move-only:** yes
- **Scope:** relocate code, nothing else. Permitted edits besides moved lines: `mod` / `use` declarations, `pub use` re-exports that keep every existing path compiling, and rustfmt's reflow of a moved line (run `cargo fmt`, never hand-format), intra-doc link targets rewritten to the item's new path (only the bracketed link target inside a doc comment, for example `[`http_date`]` → `[`http_date`](crate::dates::http_date)`; never the prose), and visibility widened to `pub(super)` / `pub(crate)` on a moved item that its old module still reaches. NOT permitted: renames, signature changes, reformatting, comment rewrites, reordering within a moved block, "while I'm here" fixes. Do the moves MECHANICALLY — extract line ranges with a script (sed/awk/python over exact line spans), never retype or regenerate code; record the script in build-notes.md so Check can replay it.
- **Repro instruction:** `wc -l crates/gateway-s3/src/lib.rs` on origin/main; `grep -n 'cfg(test)' crates/gateway-s3/src/lib.rs`. `grep -n 'cfg(test)' crates/gateway-s3/src/*.rs`; `cargo doc -p wyrd-gateway-s3 --no-deps --document-private-items 2>&1 | grep -c '^error'` (7 on base).
- **External dependencies:** none
- **Test file:** `crates/gateway-s3/src/tests.rs` (from `lib.rs:4072-7294`), `crates/gateway-s3/src/sigv4/tests.rs` (from `sigv4.rs:817`) and `crates/gateway-s3/src/streaming/tests.rs` (from `streaming.rs:614`), each leaving `#[cfg(test)] mod tests;` behind. These are the moved test modules themselves: the regression net, and they must pass unchanged in their new locations.
- **Verification posture:** (a) net-new structure, no red to flip: a move-only refactor has no failing assertion to make pass. Check demonstrates (i) the whole workspace builds and `cargo xtask ci` is green with no test edited beyond its location; (ii) `patch.diff` touches only `crates/gateway-s3/src/`; (iii) `git diff --color-moved=plain --color-moved-ws=allow-indentation-change` over the patch shows no un-moved lines except the permitted edits in Scope — Do lists every non-moved hunk in build-notes.md with its reason; (iv) the line limits in the success criterion, by `wc -l`. C4-verify (advisory) has no red here by design; C5-mutants defers on `Move-only: yes`.
- **Citations expected:** Do must cite path:line on origin/main for every moved block (source span → destination file).
- **Prior-art check (triage cycles):** no open PR touches the split of this file; open bundles editing it are listed under Conflicts with.
- **Disposition hint:** likely-fix
- **Seams:** Split the production half by S3 operation family into submodules beside the existing `checksum`, `crypto`, `request_id`, `sigv4`, `streaming` (`lib.rs:61-65`): bucket operations, object operations, multipart operations (`MultipartOp`, `lib.rs:531`), request decoding/routing (`DecodedQuery`, `lib.rs:477`), and access logging (`AccessLogged`, `lib.rs:1602-1660`). `lib.rs` keeps the crate docs, `S3Config`/`AppState`/`S3Gateway` (`lib.rs:173-470`) or moves them to a `gateway` module re-exported at the root — Do chooses, by keeping lib.rs under 1,000 lines.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen during the cycle. The PR MUST NOT be marked ready or merged by the model.

## Iteration 1 — carry-forward (from the previous attempt)
- Re-planned after attempt 1 (archived in `iteration-v1/`). That attempt's line-range split of `lib.rs` was sound and should be reused: same seams, same destination files. Three things changed in the brief:
  1. **16 intra-doc links broke.** Doc comments moved word for word still link by bare name to items now in sibling modules (`dates.rs:58, 85, 121, 334`, `listing.rs:15, 19, 28, 442, 632`, …; `cargo doc … --document-private-items` went from 7 errors to 23). Scope now permits rewriting the link target only.
  2. **Two inline test modules in pre-existing files were over the limit** (`sigv4.rs` 453 lines, `streaming.rs` 686). They now move out too.
  3. **rustfmt reflowed some moved lines.** Scope now permits that, through `cargo fmt` only.
- Out of scope, tracked in getwyrd/wyrd#1146: `crates/validate/src/matrix.rs` cites `crates/gateway-s3/src/lib.rs:<line>`, and those citations go stale with the split. Do not edit `crates/validate`.

