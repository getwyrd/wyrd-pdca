# Build notes — issue #1085, iteration 6

Target: getwyrd/wyrd. Base: `bcbdfbe` ("pdca-integrate: issue_1176"), the tip of the stack branch
`pdca-integration/main-r181e93a18bbe` named in `stack-base`. That is `main` `be363db` plus PR
#1177 (issue #1175) and PR #1178 (issue #1176, child-1). All `path:line` references below are in
the worktree with the patch applied, unless they say "base".

## Short version

- **Production code is byte-identical to iteration 5.** Round 5's review found no defect in it
  and every gating gate passed. I checked this with `diff` against a copy of the iteration-5 tree
  (`retirement.rs` lines 1–531, `identity_marker.rs` lines 1–116, every other production file
  whole).
- **This round adds tests only**: 1,015 lines, in three places (see "What changed").
- **Why add tests if nothing was wrong?** The carry-forward named a gate that has never
  produced a number in five rounds (diff coverage) and the deferred list names another that has
  never run (the mutation sweep). I ran both by hand on the right base. They found real gaps in
  the tests: 34 changed lines no test ran, among them one whole behaviour, and 38 code mutations
  no test noticed. Both are now closed: 8 lines left (listed below), 0 mutations missed.
- **The finding that triggered this rebuild is not something a patch can clear.** See the next
  section. It will most likely come back in round 6 unchanged. That needs a human decision, not
  another Do round.

## The round-5 carry-forward, item by item

### "T4 Contribution — confirm the … prior-art check" (the sign-off rationale)

The reviewer works in a snapshot with one commit and no remote, so it cannot look at merged or
rejected work. It raised the same item in round 3. The loop classed it as an
"implementation-level finding" and rebuilt, but there is nothing in the patch to change for it,
and these notes are withheld from the reviewer, so nothing I write here reaches it either.

What I can do is run the check on the real repository and leave the evidence for sign-off. Done
this round, with `git` on `origin` and `gh` against getwyrd/wyrd:

- **By path, on `origin/main` (`be363db`):** `crates/core/src/metadata/retirement.rs`,
  `crates/core/src/metadata/identity_marker.rs`, `crates/custodian/src/orphan_identity.rs` and
  `crates/custodian/tests/retirement_routing.rs` do not exist. `unlink` still refuses a segmented
  map (base `crates/core/src/metadata/ops.rs:167`). The only code that installs a
  `superseded_generation` obligation is Complete (`crates/core/src/multipart/complete.rs:1969`).
  So `main` routes nothing, as the brief says (`brief.md:230-232`).
- **Issues:** #636 closed "not planned" (2026-10-10). #1014 open. #1013, #1062, #1084 closed as
  completed (2026-11-25); #1084 is in `main` through PR #1104 (`49651fa`). #1085, #1083, #1175,
  #1176 open.
- **Pull requests:** searches for "1014", "636", "1085", "retire:bytes:g unlink", "route unlink
  supersede obligation" and "segmented unlink" return only #1178 (open draft, child-1) and
  merged PRs on other subjects (#1135, #1032, #1102, #1041, #1051, #1066). Open PRs: #1177 and
  #1178, both drafts, both this bundle's base.
- **Closed without merging:** all dependabot, except #647 ("segmented chunk maps beyond one
  value"), closed 2026-07-30 by eduralph with "This PR will not work as is and needs to be amde
  smaller. closing". That is a size objection, not a rejected design, and it has no obligation
  routing in it.

Result: no merged work that already does this, and no rejected attempt at this approach beyond
the two the brief already names (#636's flip without dispatch; #1014's unpublished attempts).

**For the human:** this item needs a person (or a reviewer snapshot that carries history). If the
loop rebuilds on it again, the round will produce this same patch. That looks like a harness
matter, the auto-iterate step treating a "confirm this" item as build work, and is yours to raise
if you agree.

### "C4 diff coverage … not measured — patch.diff does not apply on origin/main" (the failing gate)

Same line in all five rounds. The cause has not changed and is not in the patch:

- `coverage/diff-cov.json` records `"base_ref": "origin/main"`. The gate row is `pdca.toml:1640`,
  `verifies_base = false`. The red→green row at `pdca.toml:1603` has `verifies_base = true` and
  uses a base where the patch applies.
- Checked again today: `git ls-remote origin main` is still `be363db`; PRs #1177 and #1178 are
  still open drafts. The patch cannot apply on `origin/main` because it edits files those PRs
  add.
- The only patch-side way to make it apply there is to fold #1175 and #1176 into this patch.
  `git diff --shortstat be363db bcbdfbe` is 29 files, 14,306 insertions, 140 deletions, and the
  brief forbids it (`brief.md:21`: "Do not write the drain, the cleanup, the marker or the move
  rule yourself").

So I measured what the gate would have measured, on the base where the patch applies. I did not
run `engine/scripts/run-diff-cov.sh` itself: it makes a worktree in the main Wyrd checkout, which
is outside this leaf's roots. I ran the same steps in the cycle worktree: `timeout 2400 cargo
llvm-cov test --no-report` for `-p wyrd-custodian --test retirement_routing`, `-p wyrd-core` and
`-p wyrd-server` (build directory under scratch), then `cargo llvm-cov report --lcov`, then the
gate script's own scoring hooks (`run-diff-cov.sh --changed-lines <patch>` and `--score`).

| tree | scored lines run by tests | missed |
|---|---|---|
| iteration 5 (as submitted) | 527 of 561 = 93.9% | 34 |
| iteration 6 (this patch) | 410 of 418 = **98.1%** | 8 |

The floor is 80%, so iteration 5 would have passed too. The total dropped from 561 to 418
because iteration 5's five unit tests sat inside `retirement.rs` and were scored as changed
lines; they now live in a `tests.rs` file the scorer does not score (it prints `NOFILE` for the
two `tests.rs` files, which is harmless: `crates/core` itself is measured). Of 2,123 changed
lines, 1,705 are comments, docs, declarations and test code that the scorer leaves out.

The 34 lines iteration 5 missed were not noise. They included the whole path taken when a
removal finds the object already retired by someone else (`Retirement::Moved`,
`retirement.rs:307`, and the `Conflict` answers at `ops.rs:194`, `:317`, `:531`), and the gate's
branches for a marker that is present but not valid. Tests for both are new this round.

The 8 lines still not run, and why I left them:

- `retirement.rs:126`, `:133`, `:144`, `:153`, `:158`: the `?` after each `write!` in the
  refusal's `Display`. The line runs; the error branch of `?` does not, because writing to a
  `String` cannot fail.
- `retirement.rs:276`: the `?` after building a segmented obligation. A segmented obligation is a
  fixed-size range, so the build does not fail in practice.
- `complete.rs:1984`: `Err(fault) => Stop::Store(fault)`, a store fault while Complete runs the
  proof. The same fault path is tested for the three removals
  (`retirement/tests.rs:977`); for Complete it would need a store that fails one `seg:` read in
  the middle of a multipart Complete. About 60 lines of rig for one match arm that only passes
  the error on.
- `custodian/src/orphan_identity.rs:586` (`emit_marker_ahead`): child-1's branch. The custodian's
  own unit tests run it; my measurement only ran this bundle's test file for that crate.

## The mutation sweep (C5-mutants), run for the first time

`deferred-findings.json` carries a T5 item: the mutation row has been "pending" every round and
nine hand-picked mutations do not stand in for it. So I ran the gate's own script,
`scripts/mutants-in-diff` (`pdca.toml:1708`), under `timeout 4200`, with `MUTANTS_JOBS=4
CARGO_BUILD_JOBS=6`, on a frozen copy of the tree and of the bundle under scratch. The worktree
was not touched while it ran.

| tree | mutants | caught | missed | could not compile | timed out | exit |
|---|---|---|---|---|---|---|
| iteration 5 | 116 | 62 | **38** | 16 | 0 | 2 |
| iteration 6 (final layout) | 116 | **100** | **0** | 16 | 0 | 0 |

The 16 that cannot compile are all "return `Default::default()`" or `Box::leak` stand-ins for
types that have no `Default`; cargo-mutants generates them and the compiler rejects them. They
are not survivors.

Why 38 were missed although the test file was green on all 24 tests: **the tool judges a mutant
only with the tests of the package it lives in.** All 38 were in `wyrd-core`. The brief's test
file lives in `wyrd-custodian`, so it never ran against them. I confirmed this by hand: changing
`prove_retirable`'s `Ok(None) => return Ok(false)` (`retirement.rs:368`) to `Ok(true)` makes the
custodian file fail, yet the sweep had it as missed.

Where the 38 were:

- 28 in `identity_marker.rs`. The marker codec moved from the custodian to core in this patch
  (so core's routing can read the marker), and its tests did not move with it. Any change to
  `encode`, `decode`, `parse_fence`, `canonical` or `fields` went unnoticed inside core.
- 2 in `resolve.rs:398` (`read_retiring_segments` returning "nothing" or "no rows").
- 7 in `retirement.rs`: the gate reading "no marker" always, the gate's validity comparison
  flipped, `judge`'s segmented check negated, `prove_retirable` answering always yes or always
  no, the value ceiling off by one (`>` to `>=`), and the refusal's `source()` returning nothing.
- 1 in `metadata.rs:122`: `OrphanKey`'s `Display` printing nothing.

A sweep run at Check should now show the second row. If it does not, the difference is in how
the gate runs it, not in this tree.

## What changed this round

Tests only. Three places.

### 1. `crates/core/src/metadata/retirement/tests.rs` (new, 996 lines)

`retirement.rs` used to end in an inline `mod tests { … }` with five unit tests. It now ends in
`mod tests;` (`retirement.rs:535`) and the tests live in this file. Twelve tests in two parts.

Part 1, on the module's own helpers (`:25`). The five from iteration 5, moved without change in
what they assert (`:50`, `:156`, `:198`, `:219`, `:281`), plus two new:

- `the_cursor_ceiling_edge_is_exact` (`:79`): an obligation whose value is exactly
  `RETIRE_VALUE_CEILING` bytes is accepted; one byte more is refused with `ValueOverCeiling`.
  Kills the `>` to `>=` mutant.
- `an_obligation_its_codec_refuses_keeps_the_fault_as_its_source` (`:129`): an empty flat list
  is refused as `Unretirable::Obligation(RecordError::RetireObligationOwesNothing { component:
  "generation.chunks" })`, the error's `source()` is that fault, and the message text is exact.

Part 2, through the public operations over a real store (`:307`). `Recording` (`:324`) wraps
the in-memory redb store the rest of core's tests use. It forwards every call, keeps a copy of
each batch sent, can run one function just before the first `seg:` range read, and can make
`seg:` reads fail. All three removals (`unlink`, `commit_chunk_map_superseding`,
`commit_chunk_map_superseding_leased`) run through `remove` (`:580`).

- `with_no_valid_marker_a_removal_does_what_it_always_did` (`:682`): seven store states with no
  valid marker (`invalid_gates`, `:637`: no marker; a marker that does not decode; four
  mismatches between the marker's fence generation and the store's, among them "marker for no
  fence record, store at generation 1" and the reverse; a fence record that does not decode).
  In each, a 100-chunk RS(6,3) delete is one inline batch of 904 ops with 900 marks, one mark is
  checked by its literal key and value (`orphan:8:1099:8`, `1700000000000`), and a segmented
  object is refused with `SegmentedMapUnsupported` by all three removals.
- `under_a_valid_marker_a_removal_past_one_batch_installs_one_pinned_obligation` (`:749`): the
  routed batch's exact precondition set, including the marker pin and the fence pin, with and
  without a fence record; both overwrites; a segmented object; and a small flat object that
  stays inline at 22 ops.
- `a_generation_an_obligation_could_not_name_whole_is_refused_and_nothing_is_sent` (`:843`): the
  damaged shapes, each refused with its typed reason, with zero batches sent and the store
  byte-identical.
- `a_generation_retired_under_the_removals_own_read_is_a_conflict_and_sends_nothing` (`:951`):
  the root is deleted, or replaced, between the removal's read and its proof, for each of the
  three removals. The answer is `Conflict` and nothing is sent.
- `a_store_fault_under_the_proof_is_passed_on_and_is_not_a_refusal` (`:977`): a failing `seg:`
  read comes back as the store's error, not as "unretirable" and not as "nothing to do".

### 2. `crates/core/src/metadata/identity_marker/tests.rs` (new, 113 lines)

Declared at `identity_marker.rs:120`. Four tests on the codec: it round-trips through its one
spelling (`:11`); any other spelling is no marker (`:33`); the field parsers take canonical
decimals only, so no leading zeros, signs or spaces (`:61`); `fields` reads exactly the named
fields in order (`:98`).

### 3. `crates/custodian/tests/retirement_routing.rs` (+107 lines; 24 → 25 tests)

- `GcRead` is now `ParkedRead` (`:355`) with one more read to park on, `Segments` (`:362`): any
  range read whose prefix starts with `seg:`.
- `Rig::parked_after` (`:791`) is the pause helper made generic over the operation. It panics
  with "ended … without its … read" if the operation finishes without making the read, so a
  wrong read can not turn into a hang or a silent pass. `gc_parked_after` (`:811`) now calls it;
  the two read-order tests from iteration 5 (`:2203`, `:2238`) are otherwise unchanged.
- New test `a3_a_removal_that_loses_a_segmented_object_mid_read_answers_conflict` (`:1534`).
  Four pairings of loser and winner (unlink/unlink, unleased overwrite/unlink, leased
  overwrite/unlink, unlink/unleased overwrite). The loser is paused right after its segment
  read; the winner's real removal commits in the gap; the loser resumes. Asserted: the loser
  answers `Conflict`; exactly one batch was sent, the winner's, carrying the one
  `retire:bytes:g:` key; no `orphan:` record exists; then the drain and GC reclaim the object as
  usual. Without this, an operation that lost such a race could have removed the object's rows a
  second time or installed a second obligation, and no test would have said so.

The other 24 tests assert what they asserted in iteration 5. The header comment gained three
lines for the new A3 leg.

### Why the core tests sit in `tests.rs` files

The harness size check counts everything outside its test globs as production logic
(`pdca.toml:415-429`; warning at 150 KB of logic or 15 logic files), and says so itself: an
inline `#[cfg(test)] mod tests` counts as logic. Measured on the final patch with those globs:

| layout | logic | tests |
|---|---|---|
| iteration 5 | 122,903 B | — |
| new core tests inline in `retirement.rs` / `identity_marker.rs` (computed: the two `tests.rs` diffs added to logic) | about 159 KB (over 150 KB) | about 99 KB |
| **this patch (`<module>/tests.rs`)** | **114,835 B, 11 files** | 143,604 B, 4 files |

`*/tests.rs` is one of the globs, and the custodian already uses the same layout
(`crates/custodian/src/orphan_identity/tests.rs`). The red→green gate's classifier still sees
one added test file, the brief's (`run-verify.sh --classify` on the final patch: `ADDED_TEST
crates/custodian/tests/retirement_routing.rs`), because `<module>/tests.rs` is not under a
`tests/` directory.

## What I ruled out, with the cost

- **Hand back iteration 5 unchanged, notes only.** 0 lines. Rejected because the two
  measurements above showed real gaps (34 lines, 38 mutants), and "nothing to do" would have
  hidden them for another round.
- **Put the new tests in the brief's custodian file instead of core.** Same line count, and that
  file does catch these faults when run by hand. But the mutation gate would still report all 38
  as missed, because it tests per package. The tests have to live in `wyrd-core` to count.
- **`crates/core/tests/<name>.rs` (an integration test of core).** It cannot reach
  `inline_fits`, `install`, `generation_obligation` or `RoutingGate`: the module is private
  (`metadata.rs:33`, `mod retirement;`). Making them `pub` to be testable would widen core's API
  by 4 items for the tests' sake. It would also be a second `ADDED_TEST` for the red→green gate.
  For the same reason I did not use `retirement/tests/<name>.rs`.
- **Fold the base PRs into the patch so the coverage gate can apply it.** 14,306 lines of other
  bundles' work, forbidden by `brief.md:21`. See above.
- **Cover `complete.rs:1984` too.** About 60 lines of rig for one pass-through arm. Not worth
  it at 98.1%.

## Demonstrated reds

### This round, on this round's tree

Each mutation was applied in the worktree, the tests run under `timeout`, and the file restored
from a saved copy and checked with `cmp`.

| what was broken | result |
|---|---|
| The whole fix: the 10 tracked files put back to `bcbdfbe`, the test file kept | `retirement_routing`: 25 ran, **20 failed**, 5 passed |
| `prove_retirable`: `Ok(None) => return Ok(true)` at `retirement.rs:368` (a removal that lost the race goes ahead anyway) | `retirement_routing`: 24 passed, **1 failed**, the new A3 test ("one batch: left 2", so the loser sent a second batch). Core: only the new race test failed ("unlink, deleted") |
| Drain dispatch removed with routing left on (the #636 defect; `crates/custodian/src/reconciliation.rs:211` made to skip `retirement::reconcile`) | `retirement_routing`: 25 ran, **15 failed**, 10 passed: A2 ×2, A3 ×3 (the new one among them), B2, B3, B4 ×2, E2 ×3, E4, both read-order tests |
| 100 generated mutations of the changed code (the sweep above) | all 100 caught |

On the drain mutation: my first try simply deleted the call, which left `retirement::reconcile`
unused; the build failed under `-D warnings` and no test ran. That is not a red, so I redid it
as `if false { reconcile } else { the records-only drain }`, which compiles, and got the result
in the table.

### Iterations 1–5

Production code is byte-identical to iteration 5, so these stand. They were run in the rounds
named in `iteration-v3/`, `iteration-v4/` and `iteration-v5/build-notes.md`. Only the drain row
was re-run this round (above). Together they cover every red the brief lists at
`brief.md:202-209`.

| mutation | red tests |
|---|---|
| drain dispatch removed, routing on | A2 ×2, A3, B2 routed, B3 routed, E2, E4 (re-run above) |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped from the routed batch | Gt restore race; also A2 ×2, A3, B3 on the routed op count |
| row check removed | S middle, S last |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4, the session E2 |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them |
| `Defer` everywhere | E1; E2 ×2 and E4 fail first at their "held is not certified" check |
| wait kept after the last obligation | E3 in E2 ×2 and E4; E1 too |
| GC hold narrowed to `retire:bytes:g:` | the session E2 |
| routed-batch budget check disabled / one op early / bytes dropped | both B4; unit `a_routed_batch_is_refused_past_either_budget` |
| `orphan_key_len` off by one | unit `the_counted_inline_marks_are_the_built_ones` |
| obligation read moved before the reference-set read | `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation` |
| obligation read moved after the ledger-window read | `e_gc_reads_for_an_obligation_before_it_reads_its_ledger_window` |

## Refuting my own test

- **(a) Genuine red?** Yes, re-run this round on the final test file. I saved the patched copies
  of the 10 modified tracked files, put those files back to the base (`git checkout HEAD --
  <files>`), and kept the new test file. The new core modules stayed on disk, but the base does
  not declare them, so they were not compiled. `timeout 1500 cargo test -p wyrd-custodian --test
  retirement_routing`: **25 ran, 20 failed, 5 passed.** The 5 that pass are the controls the
  brief says are green on the base by design: A1 (inline, 274 ops), B1 (inline, 496), E1, and
  two Gt legs (no marker; marker invalidated by a restore). The new test fails for the right
  reason: `SegmentedMapUnsupported { operation: "unlink" }` at `retirement_routing.rs:1569`,
  because the base cannot delete a segmented object at all. I then copied the patched files back
  (`cp`, so fresh timestamps; iteration 5's stale-build trap did not recur), checked each with
  `cmp`, and ran the tests and the full gate again (below). The test file is the same bytes as
  in that red run.
- **(b) Production path?** Yes. In the custodian file both removals in the new test are the real
  `metadata::unlink` / superseding commits, the drain is the retirement leg through
  `reconcile_step`, and the marker is certified by the real cleanup. In the core tests the
  removals are the same three public functions over a real redb store. The two wrappers
  (`Recording` in core, `Store` in the custodian file) forward every call and add only a record
  of batches, a pause, and an injected read failure. Nothing the fix does is re-implemented in a
  test. One limit, stated plainly: the core tests write the marker with the production codec
  (`Marker::encode`) because core does not depend on the custodian crate and so cannot run the
  cleanup that certifies it. The end-to-end path, cleanup included, is the custodian file's job.
- **(c) Fixture includes the fault?** Yes. The race is really run: the winner's removal commits
  while the loser is paused after its read, and the test asserts it landed (one batch sent, the
  obligation key in it). The damaged objects are really built: a missing middle row, a missing
  last row, a wrong-length placement in a flat map and in a segment row. The seven "no valid
  marker" states are real records in the store. The store fault is a real error returned from
  the `seg:` read. No fixture leaves the failing element out.

## Batch counts asserted

Unchanged from iteration 5. No precondition was added to the inline batch, so the brief's pairs
hold unshifted. ops = preconditions + puts + deletes.

| case | inline | routed |
|---|---|---|
| unlink 100×RS(6,3), no or invalid marker (Gt; and core, 7 marker states) | 904 (900 marks) | — |
| unlink 2×RS(6,3), valid marker (core) | 22 | — |
| unlink 30×RS(6,3) (A1) | 274 | — |
| unlink 82×RS(4,2) (B1) | 496 | — |
| unlink 83×RS(4,2) (A2/B1 boundary) | would be 502 | 8 |
| unlink 100×RS(6,3) (A2) | would be 904 | 8 |
| unleased overwrite of 55×RS(6,3) (B2) | 497 | — |
| unleased overwrite of 56×RS(6,3) (B2) | would be 506 | routed |
| leased overwrite of 55×RS(6,3), 3 new chunks (B3) | 500 | — |
| leased overwrite of 55×RS(6,3), 4 new chunks (B3) | would be 501 | 10 |
| leased overwrite of 56×RS(6,3), 494 new chunks (B4) | would be 1,000 | **500**, committed |
| leased overwrite of 56×RS(6,3), 495 new chunks (B4) | would be 1,001 | would be 501: **refused**, nothing sent |
| leased overwrite of a segmented prior, 494 new chunks (B4) | — | **500**, committed |
| leased overwrite of a segmented prior, 495 new chunks (B4) | — | would be 501: **refused**, nothing sent |

Every writer batch, and every drain step on the obligation, is asserted within 500 ops and
5,000,000 bytes. **Not asserted for GC's own batches**: GC's cleanup commits up to
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`), which is older
than this patch and outside (B); the brief scopes (B) to the batches `unlink` and the
superseding commits send.

## (S) end state

The Complete returns `CompleteError::Stopped` with `fence: FenceState::Released { .. }`; the
session is `Open` at epoch E+2; inode, dirent and every `seg:` row are byte-identical; nothing
is at the fresh inode; the `retire:` range is unchanged. No `retire:records:` was added, because
the new upload was flat and wrote no segment batch. GC then answers `Blocked` (the hole).

## (L) choice

`unlink` and both overwrites **refuse** with a typed error (`UnretirableGeneration`, naming the
placement length against the scheme's fragment count, and the segment for a segmented object)
before removing anything. They do not retire the damaged object some other way.

## E2 rule chosen

The unrelated expired fragment **waits** while any `retire:bytes:` obligation is present, and
the tests assert that, for a generation obligation and for a session obligation.
`retirement_owed()` (`gc.rs:1988`) is one `scan_page(RETIRE_BYTES_PREFIX, None, 1)`, read only
on a pass with expired-lease input (`gc.rs:527`). Nothing is stored between passes, so a
permanently held obligation holds unrelated garbage exactly as long as it is held, which is the
brief's settled rule. The answer is taken once per pass: a pass that read "none" reclaims even
if an obligation lands a moment later; a pass that read "present" holds, and the next pass
reclaims.

## The whole patch, by file

Unchanged since iteration 5 unless marked.

| file | what |
|---|---|
| `crates/core/src/metadata/retirement.rs` (new, 535 lines) | the gate (`RoutingGate`, `:195`), inline or obligation (`judge` `:255`, `retire` `:297`), the proof (`prove_retirable` `:352`), the budget count (`inline_fits` `:468`, `install` `:507`), the typed refusal (`Unretirable` `:59`, `UnretirableGeneration` `:109`). **Iteration 6:** lines 1–531 unchanged; the inline test module became `mod tests;` (`:535`) |
| `crates/core/src/metadata/retirement/tests.rs` (**new in iteration 6**, 996 lines) | 12 tests: the 5 moved, 7 new |
| `crates/core/src/metadata/identity_marker.rs` (new, 120 lines) | `Marker` / `MARKER_KEY`, moved here from the custodian so core's routing can read the marker child-1 writes. **Iteration 6:** `mod tests;` at `:120` |
| `crates/core/src/metadata/identity_marker/tests.rs` (**new in iteration 6**, 113 lines) | 4 codec tests |
| `crates/core/src/metadata/ops.rs` | `unlink` (base `:133`, refusal base `:167-169`), `commit_chunk_map_superseding` (base `:253`) and `_leased` (base `:452`, lease guards base `:501-503`) call the routing instead of writing marks inline; lost race answers `Conflict` (`:194`, `:317`, `:531`) |
| `crates/core/src/metadata/resolve.rs` | `read_retiring_segments` (`:393`): the row-completeness read the proof uses |
| `crates/core/src/metadata.rs` | module wiring (`:27`, `:33`); `orphan_key_len` (`:102`) so the budget can count a mark without building it |
| `crates/core/src/staged_publication.rs` | `batch_bytes` / `batch_ops` (base `:827`, `:840`) made `pub(crate)` so the routing counts a batch the way the committer does |
| `crates/core/src/multipart/complete.rs` | `read_target` (base `:1934-1957`) runs the same proof; `Stop::Unretirable` |
| `crates/custodian/src/gc.rs` | the `retirement-owed` hold on the expired-lease arm (`:803`), the obligation read (`:527`, `:1988`), module and policy docs |
| `crates/custodian/src/orphan_identity.rs`, `crates/custodian/tests/orphan_identity_cleanup.rs` | follow the marker's move to core |
| `crates/server/src/lib.rs` | doc comments only, on the overwrite and delete paths (base `:306-308`, `:693-714`) |
| `docs/design/architecture/06-runtime-view.md` | §6.7: deletes and overwrites install an obligation the custodian drains; grace starts at the drain; the refusals; the expired-lease rule and its cost |
| `crates/custodian/tests/retirement_routing.rs` (new, 2,265 lines) | the brief's test file, 25 tests. **Iteration 6:** +107 lines |

15 files, 4,427 insertions, 274 deletions against `bcbdfbe`. Iteration 5 was 13 files, 3,412
insertions, 274 deletions. The difference is the two `tests.rs` files and the test-file lines;
no production line differs.

## Self-review against the target's review rubric (`AGENTS.md`)

Read against this round's diff (tests only) and the standing patch.

- **One clock per lifecycle:** no clock is read. The core tests pass one fixed timestamp
  (`AT`, `retirement/tests.rs:312`) into each removal; the custodian test uses the rig's one
  `ManualClock`.
- **Dependency direction, narrow seams:** no new trait, seam or dependency. The core tests use
  `wyrd-metadata-redb` and `pollster`, which core's other co-located tests already use.
  `Cargo.toml` and `Cargo.lock` are not in the patch; `cargo-machete` and the three `cargo deny`
  runs pass. No production item was made more visible for the tests.
- **Metadata validation boundaries:** unchanged in production. The new tests check both sides:
  a record that fails validation is refused with its typed reason, and a store error is passed
  on as an error.
- **No shared mutable global state:** none. `Recording`'s `Mutex` and `AtomicBool` are fields of
  a per-test value; the module-level items are `const`. `xtask statics` passes.
- **`#![forbid(unsafe_code)]`:** no new crate root. The `tests.rs` files are modules of
  `wyrd-core`, whose root already forbids it; the unsafe guard passes.
- **Docs currency:** no behaviour, API, flag, port or stored field changed this round, so no
  doc change.
- **Grammar strictness, serialization identity:** the marker codec's "one spelling" rule now has
  tests in the crate that owns it (round trip, every other spelling refused, canonical decimals
  only).
- **Absent or unsupported entries:** the tests assert an explicit answer in each case: typed
  refusal, `Conflict`, `SegmentedMapUnsupported` with no valid marker, or the store's error.
  None of them falls through to a default.
- **Transactions:** every routed batch is asserted with its full precondition set, and every
  refused or losing operation is asserted to have sent nothing.
- **Await discipline:** the only new awaits are in the test pause helper. It ends when the test
  resumes it, and an operation that never reaches the read is a panic with a message, not a
  wait.
- **Test fidelity:** see "Refuting my own test" (b) and (c).
- **Workflow edits:** none.

## Gates run here (on the final tree)

- **`./engine/xtask.sh ci`** (the project's gate, `cargo xtask ci`), with `$PDCA_WORKTREE` set,
  under `timeout 5400`: **exit 0, "xtask ci: all checks passed", 4 min 22 s.** Steps: `typos`;
  docs lint; docs render ("link audit OK"); gitlink, unsafe and blackbox guards; `cargo fmt
  --all -- --check`; clippy on the workspace; build; `cargo test --workspace --exclude wyrd-dst`
  (244 "test result: ok" lines, none failed; `retirement_routing` **25/25** in 0.69 s; the 12
  `metadata::retirement::tests` and 4 `metadata::identity_marker::tests` all ok;
  `custodian_day_one` 15/15); `cargo-machete`; the three `cargo deny` runs; conformance vectors;
  statics; deploy-guard; DST clippy and tests under `--cfg madsim`.
- One earlier full run this round also ended exit 0, but I moved the core tests into their
  `tests.rs` files while it was running, so I do not count it. The run above started after the
  last edit, and the tree has not changed since (`patch.diff` is still byte-for-byte the tree's
  diff, checked after the run).
- `cargo fmt --all -- --check`: clean. `cargo clippy -p wyrd-core -p wyrd-custodian
  --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-core --lib metadata::`: 62 passed. `cargo test -p wyrd-custodian --test
  retirement_routing`: 25 passed.
- Whitespace check over the whole patch, new files included (`git diff --cached --check` on a
  throwaway index): clean.
- Coverage and mutation runs: see their sections above.

Quick runs were `cargo test` scoped to a package and test, under `timeout`; `cargo xtask` has no
per-test subcommand. I did not run `engine/scripts/run-verify.sh` or `run-diff-cov.sh`
themselves, because both create a worktree and branch in the main Wyrd checkout. Check runs
them.

## Deferred findings (not build work)

`deferred-findings.json` has six entries. None was acted on as a code change.

- A corrupt grace record on an owed position (a drain hold the proof does not cover), and a
  healthy flat object near the obligation's value ceiling being refused: both are design
  questions for the human. For the second, a single PUT is at most `MAX_MAP_CHUNKS` = 158 chunks
  (`crates/server/src/lib.rs:80-93`), so no real flat obligation comes near the ceiling. The new
  edge test (`retirement/tests.rs:79`) pins where the ceiling is; it does not change it.
- The two plan-review findings: already folded into the brief as (B) and (E).
- The T5 item on the pending mutation sweep: this round's sweep result is above (0 missed).
- The last entry reads only "external dependency." It appears to have been lifted from the
  sentence in iteration 5's notes that said there was none. It is not a real item. This file
  avoids that wording.

## External dependencies

The brief lists `typos` and `docs-renderer`. Both ran inside `cargo xtask ci` and passed.
`cargo-llvm-cov` and `cargo-mutants`, which I used for the two measurements, were installed.
Nothing was missing, so there is nothing to declare here.

## Scratch

Everything this leaf made outside the worktree and the bundle was under `$PDCA_SCRATCH`, in
directories named `pdca-builder-1085-*`: logs, coverage data, saved copies of files for the
restore steps, throwaway git index files, the coverage build directory, and the tree and bundle
copies for the three mutation runs.

**They are still there.** At the end I ran one `rm -rf` naming exactly these eight directories,
and the sandbox refused the command. I did not try another way to delete them. Nothing is
running in them. They are safe to remove, about 16.2 GB in all:

| directory under `/var/tmp/pdca/wyrd-pdca-9c587031/issue_1085/` | size | what |
|---|---|---|
| `pdca-builder-1085-covtarget` | 16 GB | the coverage build directory |
| `pdca-builder-1085-mutsrc`, `-mutsrc2`, `-mutsrc3` | 45 MB, 44 MB, 44 MB | tree copies for the three mutation runs, with their `mutants.out` |
| `pdca-builder-1085-mutbundle`, `-mutbundle2`, `-mutbundle3` | under 300 KB each | bundle copies for those runs |
| `pdca-builder-1085-r6` | 12 MB | logs (`ci-final.log`, `red.log`, `mutants-baseline.log`, `mutants-final2.log`, `cov3.score`, …), saved file copies, throwaway index files |

The logs quoted in these notes are in `pdca-builder-1085-r6` until someone removes it.

The real git index was never touched, nothing was committed or pushed, and no PR was opened. The
`.tmp*` and `wyrd-docs-build-*` directories in the same root come from the gate's own tests and
docs render and are left to the harness.

## Patch

`patch.diff`: 258,439 bytes; applies cleanly on a fresh index of `bcbdfbe` (`git apply --cached
--check`); `git apply -R --check` passes on the worktree; and it is byte-for-byte the output of
the tree's diff against `bcbdfbe`. The bundle's `retirement_routing.rs` is byte-identical to
`crates/custodian/tests/retirement_routing.rs` in the worktree (`cmp`).
