- **Slug:** custodian-readers-contain-oversized-values
- **Track:** alpha
- **Defect:** the custodian's readers contain and report a row whose value they cannot decode, but
  they `?` a store that refuses to return it. So once stores refuse values over 100,000 bytes (#674,
  the last sibling), one oversized `inode:`, `pending:`, `orphan:`, `part:` or cursor row would fail
  every GC, restore, backfill, rebalance, reconstruction or retirement pass until a human repaired
  it.
- **Success criterion:** `crates/custodian/tests/oversized_value_readers.rs` passes, RED on this
  child's base and GREEN with the change. It drives the public entry points (`reconcile_step`,
  `backfill::reconcile`, `restore::reconcile_after_restore`, `desired_state`) over a test-local
  wrapper on in-memory redb that refuses values over 100,000 bytes with the typed error child-1
  added to `wyrd-traits`. It shows:
  (a) **equivalence:** for each changed reader, a run with an oversized row under key K gives the
  same contained / unresolvable / held / skipped result and counters as a run with a short
  undecodable value under K. Message text may differ;
  (b) **no healthy row lost:** healthy rows on both sides of the oversized one, in the same page or
  the same `scan`, are handled as before;
  (c) **protection:** an oversized owned entry whose key names its chunk holds that chunk whole; an
  oversized `part:` record makes the staged class incomplete;
  (d) **positions:** an oversized GC orphan, retirement or reaper cursor, owned-walk position or
  bookmark restarts its walk from the head and is replaced or cleared, as an unusable one is today;
  (e) **replaced or left records:** an oversized orphan-identity lap record or marker is replaced by a
  new lap, and an oversized mark on a position a committed object's move vacates does not stop it.
  Each case also runs on plain in-memory redb with 100,001 bytes that do not decode.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner. The error type is already on this child's base,
  so the test compiles there, and each `?` lets the error end the pass. The plain-redb legs are
  green before and after; they become the live path when redb itself refuses. Readers with no public
  entry point are tested in their existing test modules, which C4-ci runs.
- **Production reach:** no shipped store raises the error yet; only the test wrapper does. The
  sibling that adds the contract clause wires in every store. Production behaviour is unchanged by
  this child.
- **Invariant to restore:** an oversized row never turns a contained row into a stall and never hides
  a healthy one, over every reader in `wyrd-custodian`. Sources: `docs/principles.md` §5 C-1;
  ADR-0045 decision 3 as the custodian applies it ("the stall decision 3 rules out",
  `crates/custodian/src/gc.rs:1996`); `scan_page` clause 4, no skipped key.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on the wrapper store, seed two healthy committed objects with an oversized
  `inode:` row between them and run a GC step. It returns the store's error; with a short undecodable
  value there, it reports the row and goes on.
- **Scope:** how `wyrd-custodian`'s readers handle the typed error (Design §1-§6). / out of scope:
  the error type and the core readers (child-1); any store raising it, the contract text and the
  conformance suite (sibling); moving a reader between `scan` and `scan_page` (its snapshot must not
  change); making `draining_servers` report what it skips.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/oversized_value_readers.rs` (NEW, the patch's only added
  `*/tests/*.rs`)
- **Difficulty:** high
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for the branch an
  oversized key must reach: `referenced_fragments`, `crates/custodian/src/gc.rs:1388-1408`.
- **Depends on:** 1280
- **Size budget:** accepted — one change to how readers handle a refused value; round 1 is about 86 KB of production code, and splitting it would discard a patch that mostly holds.
- **Ordering note:** needs child-1's error type, and its resolver change, so that an oversized `seg:`
  row or root reaches the custodian as a `ChunkMapError`. Must land before the sibling that makes
  stores refuse.
- **Disposition hint:** new-feature

## Design

**The rule.** An oversized row takes the branch an undecodable value under the same key takes today,
and every admissible row of the read is handled as before. The typed error names each oversized key
and, for `scan` and `scan_page`, carries the read's other rows and the page's `next`. A reader that
stops on an undecodable value keeps stopping. Line numbers are `origin/main` `6f1e868`.

**§1. Whole-`scan` readers.** Handle the carried rows, and send each oversized key to its branch:

- the five `inode:` walks: `gc.rs:1388` (into `unresolvable`), `restore.rs:1399`, `backfill.rs:127`,
  `rebalance.rs:343`, `reconstruction.rs:686`;
- the `pending:` readers: `gc.rs:2006`, and `restore.rs:1551`, which also **holds** the key's chunk;
- `draining_servers` (`desired_state.rs:166`), which skips silently today and keeps doing so.

**§2. Paged walks.** `checked_page` (`gc.rs:2261-2296`) must hand oversized keys to its caller in
their place in the walk, and hold its budget and progress checks over the **merged** key sequence.
Logging and skipping there is not enough, because each caller needs the key for its own state. Its
callers:

- the staged class through `staged_page` (`gc.rs:1734`, `:1833`, `:1905`; rules at `:1561-1600`),
  and restore's (`restore.rs:1020`, `:1180`, `:1209`, `:1225`, `:1253`);
- the `orphan:` ledger (`gc.rs:2113`), and `marked_among` (`gc.rs:2318`), which asks only whether a
  key exists, so an oversized mark counts as marked;
- `reaper.rs:755`, `:844`, `:1229`, `:1289`, `:1334`;
- `retirement.rs:789`, `:905`, `:1280`, `:1293`, `:1312`; `retirement/marks.rs:246`, `:752`, `:1012`;
  `retirement/sessions.rs:280`, `:621`, `:950`, `:956`, `:975`;
- `orphan_identity.rs:1101`, `:1188`, `:1200`, `:1212`, `:1347`, `:1487`, `:1629`.

Several of these ask only "is there a row?" or delete by key. An oversized row is a row for them.
`retirement_owed` (`gc.rs:2029`) reads `scan_page` directly for the same question.

**§3. `get` readers.**

- Stored positions: `gc.rs:2085`, `retirement.rs:875`, `reaper.rs:812`, `sessions.rs:614`, `:647`.
  Take the unusable-position branch. The reaper's error arm holds and returns, so without this it
  would hold on every pass.
- Records that are classified when they do not decode: `premark.rs:164`,
  `reconstruction/staged.rs:342`, `marks.rs:250`, `:276`, `:301`, `:526`, `:734`, `restore.rs:1179`,
  `reaper.rs:506`, `orphan_identity.rs:432` and the gate at `:473`. Take the undecodable branch.
- `Observed` (`orphan_identity.rs:1894-1927`) remembers every row it hands out, so that a drop can
  require the exact bytes. It must remember the carried rows too.

**§4. Writes that need the refused bytes.** Three places put a precondition on the value they read. A
refused read has no bytes. The defaults below keep today's outcome, because waiting for a human would
be a state nothing exits (C-1). For plan review to confirm:

- *lap record and marker* (`orphan_identity.rs:568`, `:588`, `:611-614`, `:680`): leave out the
  precondition on the refused key only, and replace the record as today. The fence precondition stays,
  and every commit after the begin still requires this lap's own bytes. The begin comes before
  anything is judged. If a racing pass certified meanwhile, the cost is one extra lap.
  `06-runtime-view.md:96` promises that a restore landing mid-pass makes the pass write nothing. Argue
  in `build-notes.md` why that still holds for everything the pass judges, and add a seeded
  simulation leg to `crates/dst/tests/custodian.rs` for two passes racing over an oversized lap record
  (ADR-0009). If the argument fails, it is a NEEDS-HUMAN item.
- *a committed object's vacated mark* (`premark.rs:542`, `Vacated::Kept` at `:579`): go on with the
  move, leave the mark untouched, name it, and leave out its pin. Never overwrite it (ADR-0045
  decision 3). Withholding the move would leave a damaged chunk unrepaired for good.
- *an upload part's vacated mark* (`reconstruction/staged.rs:342`): withhold and name it, as the code
  and `06-runtime-view.md:88` already say for one that cannot be read.

`build-notes.md` opens with these three.

**§5. Audit.** `build-notes.md` lists every `get`, `scan` and `scan_page` caller in
`crates/custodian/src` that does anything with an unreadable value other than `?`, with its branch
for the typed error: contained, or stops as today. A missed reader is this change's main risk. A
reader that fits no rule is a NEEDS-HUMAN item there, never a silent choice.

**§6. Architecture document.** Update `docs/design/architecture/06-runtime-view.md` in the same PR
(`AGENTS.md`, "Docs currency") where this child changes what it says: at least `:96`, for a lap record
or marker the store refuses. `:33`, `:82` and `:88` already state the rules this child keeps.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Rebuild to fix one confirmed bug and one test gap. The rest of the round-1 patch holds: keep its design and its tests, and add to them. (Paths are the round-1 patched tree.) 1. BUG, must fix: a refused vacated mark loses the reader's grace window. `crates/custodian/src/premark.rs:574` (`Vacated::Refused` in `adopt`) adds no precondition. If another writer replaces or clears that mark between adopt's read and its commit, the move still lands and leaves the older stamp, or no mark. GC can then delete the vacated fragment too early, or never. Reproduced at sign-off: with a short undecodable mark the raced move answers `Blocked`; with a refused one it answers `Changed` and the old stamp stays. This breaks success criterion (a) and `06-runtime-view.md:82`. - Suggested fix, inside brief Design §4 (the move goes on, a refused mark is never overwritten): after the commit lands, re-read each mark left behind. Readable and not `reclaiming`: re-stamp it under its exact bytes. Absent: write one under `require_absent`. `reclaiming`, undecodable or still refused: leave it, and name a refused one. Handle a lost precondition on that second write too. - A crash between the two commits still leaves a gap. Say so where the code claims otherwise: `premark.rs:93-95` ("costs is no safety ... whatever lands on it meanwhile") is false. Correct it, and `06-runtime-view.md` if it needs it. - Tests: extend the raced-vacated-mark regression (`d4_vacated_raced`, `crates/custodian/tests/move_destination_marks.rs`) or `oversized_value_readers.rs` to a refused mark that is replaced by an older stamp, and one that is cleared, just before the adoption commits. Show the fragment keeps its full grace and is still reclaimed afterwards. Both must fail on the round-1 code. - Add a seeded DST case for this race. The `deferred: #682` markers do not cover it: #682 is closed. 2. TEST GAP, must fix: the guard on deleting a refused owned entry is untested. `crates/custodian/src/retirement/sessions.rs:600` (`self.pins_session = true`) can be removed and every `wyrd-custodian` test still passes (checked at sign-off). Add a race test where the session record changes (for example back to `Open`) just before the delete commits: the entry must survive, and the test must fail with that line removed. Wider seeded coverage of the session walk stays with #660, which is open. Do not widen the scope: `draining_servers` skipping a refused record silently (`desired_state.rs:174`, three of the six batch-review rows) is out of scope in the brief, so leave its behaviour as it is. It is deferred to #1303: add an in-code `// deferred: #1303` marker there, which settles those rows for review (AGENTS.md, "Deferrals are settled"). Size: the human overrode the size warning at sign-off. Under 150 KB of production code is fine; round 1 has about 86 KB of added and removed production lines (the warning's 214 KB also counts unchanged context and the architecture document). Keep this as one slice; do not split it.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Rebuild to fix one confirmed bug and one test gap. The rest of the round-1 patch holds: keep its design and its tests, and add to them. (Paths are the round-1 patched tree.)

  1. BUG, must fix: a refused vacated mark loses the reader's grace window. `crates/custodian/src/premark.rs:574` (`Vacated::Refused` in `adopt`) adds no precondition. If another writer replaces or clears that mark between adopt's read and its commit, the move still lands and leaves the older stamp, or no mark. GC can then delete the vacated fragment too early, or never. Reproduced at sign-off: with a short undecodable mark the raced move answers `Blocked`; with a refused one it answers `Changed` and the old stamp stays. This breaks success criterion (a) and `06-runtime-view.md:82`.
     - Suggested fix, inside brief Design §4 (the move goes on, a refused mark is never overwritten): after the commit lands, re-read each mark left behind. Readable and not `reclaiming`: re-stamp it under its exact bytes. Absent: write one under `require_absent`. `reclaiming`, undecodable or still refused: leave it, and name a refused one. Handle a lost precondition on that second write too.
     - A crash between the two commits still leaves a gap. Say so where the code claims otherwise: `premark.rs:93-95` ("costs is no safety ... whatever lands on it meanwhile") is false. Correct it, and `06-runtime-view.md` if it needs it.
     - Tests: extend the raced-vacated-mark regression (`d4_vacated_raced`, `crates/custodian/tests/move_destination_marks.rs`) or `oversized_value_readers.rs` to a refused mark that is replaced by an older stamp, and one that is cleared, just before the adoption commits. Show the fragment keeps its full grace and is still reclaimed afterwards. Both must fail on the round-1 code.
     - Add a seeded DST case for this race. The `deferred: #682` markers do not cover it: #682 is closed.

  2. TEST GAP, must fix: the guard on deleting a refused owned entry is untested. `crates/custodian/src/retirement/sessions.rs:600` (`self.pins_session = true`) can be removed and every `wyrd-custodian` test still passes (checked at sign-off). Add a race test where the session record changes (for example back to `Open`) just before the delete commits: the entry must survive, and the test must fail with that line removed. Wider seeded coverage of the session walk stays with #660, which is open.

  Do not widen the scope: `draining_servers` skipping a refused record silently (`desired_state.rs:174`, three of the six batch-review rows) is out of scope in the brief, so leave its behaviour as it is. It is deferred to #1303: add an in-code `// deferred: #1303` marker there, which settles those rows for review (AGENTS.md, "Deferrals are settled").

  Size: the human overrode the size warning at sign-off. Under 150 KB of production code is fine; round 1 has about 86 KB of added and removed production lines (the warning's 214 KB also counts unchanged context and the architecture document). Keep this as one slice; do not split it.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Rebuild for three local fixes. The rest of the round-2 patch holds: keep its design and tests, and add to them. Both round-1 fixes were confirmed. All three bugs below were reproduced at sign-off. (Paths are the round-2 patched tree.) 1. BUG, must fix: `settle` trusts a malformed placement. `names` (`crates/custodian/src/premark.rs:704-711`) uses the liberal `ChunkRef::fragments` on the re-read record. ADR-0040 decision 4 requires `checked_fragments` in maintenance code. - Seen: `[2,3,1]` rewritten as `[2,3]` before the settle commit gets a fresh mark; `[2,1,3]` rewritten as `[2]` gets none. Neither is reported. - Fix: a malformed placement of the affected chunk gives `MarkLeft::Unsettled` and writes nothing, as an undecodable record does. - Tests: both cases, for a flat root and a `seg:` record, beside `a_vacated_marks_second_write_is_raced`. 2. BUG, must fix: `settle` overwrites another move's live pre-mark (`premark.rs:655-662`). `Vacated::Stamped` also matches a structured pre-mark a second mover has just written to return to this position. - Seen: `{"orphaned_at_millis":10000000000,"event":"repoint:the-other-move"}` became the legacy mark `10000000000`. - Suggested fix: leave a mark that is already at least as young as the adoption. An older stamp must still be re-stamped. - Tests: the pre-mark survives byte for byte; the seeded vacated-mark race in `crates/dst/tests/custodian.rs` also asserts the second mover's pre-mark survives. 3. BUG, must fix: a missed reader, which breaks success criterion (a). `lost_any` (`crates/custodian/src/reaper.rs:1577`, called at `:1535`) goes through core's `lost`, whose session `get` returns the refusal as an error. - Seen with `abandoned(mpu 2).landing_under_a_pass()`: a short undecodable value gives `reaper_fences_lost=1` and no hold; a refused one gives `reaper_fences_lost=0`, `reaper_sessions_held=1` and a `store-fault` event. - Fix: classify a refused session record as moved, in the reaper; core's readers are out of scope. - Test: that case through `same_as_undecodable`, on both stores. Add the row to the build-notes audit, and check for other reads that reach the store through a core helper. Not in this round: the gap between the adoption and `settle` (`premark.rs:594`, three of the six batch-review rows). Closing it needs a durable record and is not a local fix, so do not attempt it. Keep the code and `06-runtime-view.md` describing it honestly. No tracking issue number was given at sign-off, so do not invent a `deferred:` marker; list it as open in `build-notes.md`. The batch-review row on `retirement/sessions.rs:599` (seeded coverage) is already deferred to #660, which is open. Put a `// deferred: #660` marker at that site too, since the existing one is at `:264`. Size: the brief already accepts it. Keep this as one slice.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Rebuild for three local fixes. The rest of the round-2 patch holds: keep its design and tests, and add to them. Both round-1 fixes were confirmed. All three bugs below were reproduced at sign-off. (Paths are the round-2 patched tree.)

  1. BUG, must fix: `settle` trusts a malformed placement. `names` (`crates/custodian/src/premark.rs:704-711`) uses the liberal `ChunkRef::fragments` on the re-read record. ADR-0040 decision 4 requires `checked_fragments` in maintenance code.
     - Seen: `[2,3,1]` rewritten as `[2,3]` before the settle commit gets a fresh mark; `[2,1,3]` rewritten as `[2]` gets none. Neither is reported.
     - Fix: a malformed placement of the affected chunk gives `MarkLeft::Unsettled` and writes nothing, as an undecodable record does.
     - Tests: both cases, for a flat root and a `seg:` record, beside `a_vacated_marks_second_write_is_raced`.

  2. BUG, must fix: `settle` overwrites another move's live pre-mark (`premark.rs:655-662`). `Vacated::Stamped` also matches a structured pre-mark a second mover has just written to return to this position.
     - Seen: `{"orphaned_at_millis":10000000000,"event":"repoint:the-other-move"}` became the legacy mark `10000000000`.
     - Suggested fix: leave a mark that is already at least as young as the adoption. An older stamp must still be re-stamped.
     - Tests: the pre-mark survives byte for byte; the seeded vacated-mark race in `crates/dst/tests/custodian.rs` also asserts the second mover's pre-mark survives.

  3. BUG, must fix: a missed reader, which breaks success criterion (a). `lost_any` (`crates/custodian/src/reaper.rs:1577`, called at `:1535`) goes through core's `lost`, whose session `get` returns the refusal as an error.
     - Seen with `abandoned(mpu 2).landing_under_a_pass()`: a short undecodable value gives `reaper_fences_lost=1` and no hold; a refused one gives `reaper_fences_lost=0`, `reaper_sessions_held=1` and a `store-fault` event.
     - Fix: classify a refused session record as moved, in the reaper; core's readers are out of scope.
     - Test: that case through `same_as_undecodable`, on both stores. Add the row to the build-notes audit, and check for other reads that reach the store through a core helper.

  Not in this round: the gap between the adoption and `settle` (`premark.rs:594`, three of the six batch-review rows). Closing it needs a durable record and is not a local fix, so do not attempt it. Keep the code and `06-runtime-view.md` describing it honestly. No tracking issue number was given at sign-off, so do not invent a `deferred:` marker; list it as open in `build-notes.md`.

  The batch-review row on `retirement/sessions.rs:599` (seeded coverage) is already deferred to #660, which is open. Put a `// deferred: #660` marker at that site too, since the existing one is at `:264`.

  Size: the brief already accepts it. Keep this as one slice.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
