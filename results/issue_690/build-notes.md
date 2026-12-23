# Build notes: issue 690 / restore-reports-malformed-placement

Built on `3e2b556` (the worktree's base; the brief's line numbers are `00f4f49`). Lines below are
post-patch.

## What changed

- `crates/custodian/src/restore.rs`
  - `:225-239`, `:260-293`: `RestoreReport::malformed_placements`, a list of `MalformedReference`
    `{ object: Option<String>, chunk }`. `None` is the finding only the first reading made.
  - `:404-406`, `:420-422`, `:448`, `:462`: `needs_human()` counts it, `is_clean()` follows because
    it is written in terms of it; both doc comments updated. `sessions_settled()` logic is unchanged.
  - `:706`, `:717`: the two audit calls, each straight after its reading and before the next store
    read. `:1563-1608` are the functions, `:1789-1819` the two emitters.
  - `:1360-1366`, `:1501-1509`: `CommittedChunks::malformed` is keyed by (object key, chunk) instead
    of chunk alone. That key gives the one-entry-per-(object, chunk) rule and the stable order.
    `appeared_since` (`:1420`) reads the same chunk ids from it, so the mark gate is unchanged.
  - `:2002`: the count in `emit_summary`.
- `crates/server/src/cli/custodian_role.rs:561`, `:584`, `:675-698`: the count on the summary line
  and the NEEDS-HUMAN paragraph.
- `crates/server/src/cli/tests.rs:623`, `:677`, `:748`, `:774`: a row in the agreement test, and a
  test of the paragraph's wording and cap.
- `docs/design/architecture/m4-first-deployment-blueprint.md:625`, `:652`: six bills, with the new one.

## Choices worth a look

- **`Debug` for `MalformedReference` is written by hand.** The derived one prints the chunk in
  decimal and escapes a key's `\` twice, so a logged report would not match what the operator
  searches for. The brief also asks for the hex id and "object not established" in the report, and
  the test can only read the report through `Debug`.
- **Order:** entries with an object come first, by key then chunk; entries without one follow, by chunk.
- **Repeated references with different wrong lengths** in one object give one finding, and the event
  carries the first reference's lengths. The report itself carries no lengths.
- **The first reading keeps one classification per chunk** (`gc.rs:1292`), so its notice carries the
  lengths of the last malformed reference it read. Changing that means editing `gc.rs`, out of scope.
- **No advice to delete the object.** The paragraph says to repair the placement only, since the
  pass did not judge whether the bytes are good.

## Evidence

- Shipped test: 8 of 8 pass with the fix. With the production files reverted it compiles, and 7 of 8
  fail by assertion. The eighth is the control for criterion (7), which is meant to hold on both.
- `wyrd-server` CLI tests matching `restore_`: 10 of 10 pass.
- Full `engine/xtask.sh ci`: **exited 1**. Every test in it passed; two checks failed, both because
  this sandbox blocked the network (`cdn.jsdelivr.net` for the docs render, `github.com` for the
  advisory database). Re-run alone with those hosts allowed, `render_site.py --check` and
  `cargo xtask advisories` both pass. So no single `ci` run here was green end to end; Check's C4-ci
  is the one to read.
  `cargo deny`'s licence, ban and source checks do not show in that run's log, so treat them as not
  run; the patch changes no dependency.
- `cargo fmt --check` and `typos` are clean. The gitleaks commit hook was not run.
- The tests were run with `cargo test` under `timeout`, the command `engine/scripts/run-verify.sh`
  uses; that script itself needs a finished bundle.

## Refuting the test

- **(a) Genuine red? Yes.** Production reverted with `git apply -R`, test kept: 7 failures, e.g.
  `certified clean: RestoreReport { .. }`.
- **(b) Production path? Yes.** Every leg calls `wyrd_custodian::reconcile_after_restore`. Only the
  metadata store and the D server are doubles, behind the `MetadataStore` / `ChunkStore` traits.
- **(c) Fixture includes the fault? Yes.** The malformed record is in the store the pass reads; the
  `pending:` scan and the fleet listing really return an error; the record really changes between
  the two `inode:` scans. The stray is there too, so a pass that stopped marking would fail.

## Not covered

- A malformed placement inside a **segmented** object has no leg of its own. It goes through the same
  loop over resolved chunks (`restore.rs:1500` on).
- No DST change: what may be marked is the same as before, and the existing DST tests of the two
  readings pass.
