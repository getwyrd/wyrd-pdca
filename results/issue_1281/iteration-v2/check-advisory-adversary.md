# Adversarial review: issue 1281, round 2

**Verdict: both sign-off fixes hold, but the new settle step breaks on two inputs, and one reader was missed.** I ran everything below on a scratch copy of the target. Each "Reproduced" line comes from a throwaway test over the patch's own harness.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:704-711` (`names`, called from `settle`, `:641-690`): `settle` re-reads the placement with the liberal `ChunkRef::fragments`, so a malformed placement gets a confident answer. `crates/core/src/metadata/chunk_map.rs:115-125` says every maintenance loop goes through `checked_fragments`, and the other loops in this crate do. It goes wrong both ways, silently. Two of the six T4 rows report this, and they are correct.
  - Reproduced, position hidden: the placement `[2,3,1]` vacates server 1, and the record is rewritten as `[2,3]` before the settle commit. `settle` writes a fresh `orphan:` mark and names nothing. If a human restores `[2,3,1]`, that mark stands on a named position, which the module doc forbids.
  - Reproduced, position invented: the placement `[2,1,3]` is rewritten as `[2]`. Identity fill "names" server 1, so no mark is written and nothing is reported.
  - An undecodable record at the same point correctly gives `MarkLeft::Unsettled`. A malformed placement should too. No test covers it.

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:655-662`: `settle` overwrites another move's live pre-mark. `Vacated::Stamped` matches any structured mark, including one a second mover has just written to come back to this position. Its adoption has not landed, so the record check still passes.
  - Reproduced: `{"orphaned_at_millis":…,"event":"repoint:the-other-move"}` becomes the legacy mark `10000000000`. The second mover's adoption requires those exact bytes, so it must then lose (read from `adopt`, not run).
  - Reproduced: with no fragment on that server, the next GC pass after grace sweeps the downgraded mark. Left alone, the same pre-mark is kept.
  - This removes the `event-may-await-write` protection (`crates/custodian/src/gc.rs:304-314`). A write that lands late with an unknown outcome is then unmarked for good. It also contradicts `premark.rs:64-67` ("only the adoption deletes it").
  - The harm needs a rare chain of races, but the fix is small: leave a mark already as young as the adoption. The seeded property 24 has a second mover but never asserts that its pre-mark survives.

- NEEDS-HUMAN [impl] — `crates/custodian/src/reaper.rs:1586` (`lost_any`, called at `:1535`): this reader was missed, and it breaks success criterion (a). When a session record is damaged between the reaper's read and its fence commit, the re-read goes through core's `lost`, which returns the refusal as an error. The caller then holds the session as `store-fault` (`:872-875`).
  - Reproduced with `abandoned(mpu 2).landing_under_a_pass()`. A short undecodable value gives `reaper_fences_lost=1` and no held event. A refused value gives `reaper_fences_lost=0`, `reaper_sessions_held=1` and a `store-fault` audit event for a healthy store.
  - The same race is handled and tested in the session leg, the restore fence and GC's sweep. The harm is a wrong operator signal, not data loss. The reaper can classify the refusal itself, without touching core.

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:594` and `:621-690`: the remaining grace gap is wider than the one accepted at sign-off, which named only a crash between the two commits. An ordinary overlapping GC pass is enough, and nothing reports it.
  - Reproduced: the refused mark is replaced by an expired one, the adoption lands, and GC runs before the settle commit. The vacated fragment is deleted with the clock not advanced at all. The move answers `Changed`, and `settle` writes a fresh mark over nothing and returns `Ok(None)`, so no `unsettled-vacated-mark` is emitted.
  - The module doc (`:107-112`) and `06-runtime-view.md` do disclose the GC case. Three of the six blocking T4 rows are this gap.
  - Decision needed: accept it and record that for T4, or ask for a durable follow-up or at least an audit event when `settle` finds the mark gone or `reclaiming` after first reading it as stale.

## Tried and could not refute

- **Red→green evidence.** All 117 tests pass with the patch. `gate-logs/C4-verify.log` shows 60 failing with production reverted. No plain-redb leg is among them, as the brief predicts. The tests drive the public entry points. The gate's "117 test(s) ran red" wording overstates this: 57 of them passed.
- **Sign-off item 1 (grace window).** With `settle` disabled, which is round-1 behaviour, 8 tests fail across the two test files, on flat and segmented maps. The loops stop at their first failing variant, so I did not see the replaced and cleared marks fail separately.
- **Sign-off item 2 (`sessions.rs:600`).** Removing `pins_session = true` fails `an_unread_owned_entry_outlives_a_session_that_changed`, and only that test.
- **Weak tests on the new code.** `C5-mutants` is still deferred, so I ran a narrow sweep of `settle`, `names`, `chunks_of`, `Vacated::read` and `adopt`: 19 mutants, 6 caught, 13 unviable, none survived. A second sweep, over the lap and owned-walk code, hit my time limit before finishing. Its only survivors on changed lines were two in the byte-cost sum at `sessions.rs:590`, and I ran it without the other retirement test files.
- **Other missed readers.** Searching `crates/custodian/src` for direct `get`, `scan` and `scan_page` calls left only the `Observed` wrapper, which is handled. The reaper case above comes through a core helper.
- **Lap record begun without its precondition.** I found no judgement that rests on a read made before the begin. The seeded race legs ran green in `gate-logs/C4-ci.log`.
- **T4 row on `sessions.rs:599` (no seeded coverage).** Settled: it is deferred to #660, with an in-code marker at `sessions.rs:264`.

<!-- pdca:leaf-complete -->
