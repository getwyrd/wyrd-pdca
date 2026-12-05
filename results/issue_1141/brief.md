# Brief — issue 1141 / core-metadata-split

- **Slug:** core-metadata-split
- **Track:** foundations
- **Defect:** `crates/core/src/metadata.rs` is 5,914 lines: ~3,700 of production record types and codecs plus four inline test modules from `metadata.rs:3702` (~2,200 lines). Every metadata change reads the whole file, for the human and for each of the five model passes per round (getwyrd/wyrd#1139).
- **Success criterion:** `crates/core/src/metadata.rs` is split with behaviour unchanged: no file in `crates/core/src/metadata*` over 2,500 lines, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/core/src/metadata.rs and crates/core/src/metadata/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
- **Falsifiability:** red is any of: a crate outside crates/core/src/metadata.rs and crates/core/src/metadata/ needing an edit (a public path broke), a compile error, a test failing in its new location, a file over the limit, or a non-moved hunk outside Scope's permitted list — all observable at Check in the bundle's worktree (`cargo xtask ci`, `wc -l`, `git diff --color-moved`).
- **Invariant to restore:** code organisation only — every public path of the crate resolves as before and no behaviour changes (getwyrd/wyrd#1139: "pure, behaviour-preserving refactors … no public API change").
- **Conflicts with:** 1083
- **Ordering note:** #1083 edits `crates/core/src/metadata.rs`; a move under it would conflict with every hunk, so they go in different waves.
- **Repo + branch target:** getwyrd/wyrd @ main (line numbers below are origin/main c4644a2)
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** accepted — move-only refactor: the diff bytes are relocated code, not new logic, and splitting the move would leave a half-moved file on main. Part of getwyrd/wyrd#1139, one PR per file as that issue decided.
- **Move-only:** yes
- **Scope:** relocate code, nothing else. Permitted edits besides moved lines: `mod` / `use` declarations, `pub use` re-exports that keep every existing path compiling, and visibility widened to `pub(super)` / `pub(crate)` on a moved item that its old module still reaches. NOT permitted: renames, signature changes, reformatting, comment rewrites, reordering within a moved block, "while I'm here" fixes. Do the moves MECHANICALLY — extract line ranges with a script (sed/awk/python over exact line spans), never retype or regenerate code; record the script in build-notes.md so Check can replay it.
- **Repro instruction:** `wc -l crates/core/src/metadata.rs` on origin/main; `grep -n 'cfg(test)' crates/core/src/metadata.rs`.
- **External dependencies:** none
- **Test file:** files under `crates/core/src/metadata/` for the four inline modules (`tests` `metadata.rs:3702`, `segmented_shape_invariants` `:3796`, `orphan_mark_codec` `:4579`, `placement_move` `:4769`) — the moved test modules themselves; they are the regression net and must pass unchanged in their new location.
- **Verification posture:** (a) net-new structure, no red to flip: a move-only refactor has no failing assertion to make pass. Check demonstrates (i) the whole workspace builds and `cargo xtask ci` is green with no test edited beyond its location; (ii) `patch.diff` touches only `crates/core/src/metadata.rs and crates/core/src/metadata/`; (iii) `git diff --color-moved=plain --color-moved-ws=allow-indentation-change` over the patch shows no un-moved lines except the permitted edits in Scope — Do lists every non-moved hunk in build-notes.md with its reason; (iv) the line limits in the success criterion, by `wc -l`. C4-verify (advisory) has no red here by design; C5-mutants defers on `Move-only: yes`.
- **Citations expected:** Do must cite path:line on origin/main for every moved block (source span → destination file).
- **Prior-art check (triage cycles):** no open PR touches the split of this file; open bundles editing it are listed under Conflicts with.
- **Disposition hint:** likely-fix
- **Seams:** Split the production half by record kind into `crates/core/src/metadata/*.rs`, `metadata.rs` staying the module root with `pub use` re-exports: orphan marks (`OrphanMark`, `metadata.rs:176`), chunk references and chunk maps (`ChunkRef` `:392`, `ChunkMapError` `:875`, `ChunkMap` `:1285`), segmented maps (`SegmentNonce` `:1019`, `SegmentGroup` `:1057`, `SegmentedMap` `:1130`), and whatever further record kinds follow to `:3700`.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen during the cycle. The PR MUST NOT be marked ready or merged by the model.
