# Brief — issue 1142 / server-cli-split

- **Slug:** server-cli-split
- **Track:** foundations
- **Defect:** `crates/server/src/cli.rs` is 5,468 lines: ~3,970 of production code (backend selection, the D-server connector, argument parsing, every subcommand body) plus a ~1,500-line inline `mod tests` from `cli.rs:3971`. Every CLI change reads the whole file (getwyrd/wyrd#1139).
- **Success criterion:** `crates/server/src/cli.rs` is split with behaviour unchanged: no file in `crates/server/src/cli*` over 2,500 lines, and no inline `#[cfg(test)]` module over 300 lines left in a production file; `patch.diff` touches only crates/server/src/cli.rs and crates/server/src/cli/; the whole workspace builds and `cargo xtask ci` is green with no test changed except in location; every hunk is a move or one of the permitted edits in Scope.
- **Falsifiability:** red is any of: a crate outside crates/server/src/cli.rs and crates/server/src/cli/ needing an edit (a public path broke), a compile error, a test failing in its new location, a file over the limit, or a non-moved hunk outside Scope's permitted list — all observable at Check in the bundle's worktree (`cargo xtask ci`, `wc -l`, `git diff --color-moved`).
- **Invariant to restore:** code organisation only — every public path of the crate resolves as before and no behaviour changes (getwyrd/wyrd#1139: "pure, behaviour-preserving refactors … no public API change").
- **Repo + branch target:** getwyrd/wyrd @ main (line numbers below are origin/main c4644a2)
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** accepted — move-only refactor: the diff bytes are relocated code, not new logic, and splitting the move would leave a half-moved file on main. Part of getwyrd/wyrd#1139, one PR per file as that issue decided.
- **Move-only:** yes
- **Scope:** relocate code, nothing else. Permitted edits besides moved lines: `mod` / `use` declarations, `pub use` re-exports that keep every existing path compiling, and visibility widened to `pub(super)` / `pub(crate)` on a moved item that its old module still reaches. NOT permitted: renames, signature changes, reformatting, comment rewrites, reordering within a moved block, "while I'm here" fixes. Do the moves MECHANICALLY — extract line ranges with a script (sed/awk/python over exact line spans), never retype or regenerate code; record the script in build-notes.md so Check can replay it.
- **Repro instruction:** `wc -l crates/server/src/cli.rs` on origin/main; `grep -n 'cfg(test)' crates/server/src/cli.rs`.
- **External dependencies:** none
- **Test file:** `crates/server/src/cli/tests.rs` (from `cli.rs:3971-5468`) — the moved test modules themselves; they are the regression net and must pass unchanged in their new location.
- **Verification posture:** (a) net-new structure, no red to flip: a move-only refactor has no failing assertion to make pass. Check demonstrates (i) the whole workspace builds and `cargo xtask ci` is green with no test edited beyond its location; (ii) `patch.diff` touches only `crates/server/src/cli.rs and crates/server/src/cli/`; (iii) `git diff --color-moved=plain --color-moved-ws=allow-indentation-change` over the patch shows no un-moved lines except the permitted edits in Scope — Do lists every non-moved hunk in build-notes.md with its reason; (iv) the line limits in the success criterion, by `wc -l`. C4-verify (advisory) has no red here by design; C5-mutants defers on `Move-only: yes`.
- **Citations expected:** Do must cite path:line on origin/main for every moved block (source span → destination file).
- **Prior-art check (triage cycles):** no open PR touches the split of this file; open bundles editing it are listed under Conflicts with.
- **Disposition hint:** likely-fix
- **Seams:** Split the production half into `crates/server/src/cli/*.rs`, `cli.rs` staying the module root: backend selection (`MetadataBackend` `cli.rs:146`, `CoordinationBackend` `:368`), the D-server connector (`GrpcDServerConnector`, `:2142`), argument parsing (`StoreSpelling` `:3410`, `ParsedArgs` `:3909`), and the subcommand bodies grouped by subcommand.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen during the cycle. The PR MUST NOT be marked ready or merged by the model.
