# Build notes: issue 699 / restarted-resolve-seeded-coverage (iteration 2)

Base: `e343dac` (`origin/main`). Line numbers are in the **patched** tree unless marked *base*.

## Result

- `cargo xtask ci`: **all checks passed** (7m52s) on the final tree. The DST custodian target has 76
  passing tests, of which 2 are new, and takes 156.81 s.
- `cargo xtask dst` (50 seeds) is green on the real code.
- No production code line changed: in `crates/custodian/src` only comment lines differ.
- The property found no defect in repair or drain.
- Three production mutations, one at a time, each turn the property red. None ships.

This iteration starts from the previous patch and fixes the two carried-forward findings.

## What the two findings changed

1. **The property could not tell which version the chunks were planned from.** Fixed. The new version
   now has its own chunk ahead of the moved one, two bytes long instead of one
   (`crates/dst/tests/custodian.rs:7870-7875`). The moved chunk therefore starts at offset 1 in the old
   version and 2 in the new one. A move finds its chunk by offset, so chunks from one version cannot be
   moved on the other. "Same chunk on the same servers" still holds. I gave the longer sibling its own
   chunk id, because one id with two lengths is not a state a real store can hold.
2. **The rule was stated too widely.** Fixed at `crates/custodian/src/rebalance.rs:346-354`. "Every
   maintenance pass that writes a chunk map" now covers only the precondition. "Does not certify" is a
   separate paragraph about this pass alone. Backfill, which may certify after a lost commit, is no
   longer misdescribed.

I also corrected a comment and its failure message near the end of `a_move_races_a_replacement`. They
said a placement always names server 3 by then, which is false when the writer deleted that record.

## The whole patch

| Where | What |
|---|---|
| `crates/dst/tests/custodian.rs:7835-8563` | Property 27: header, fixture, recording store, one run (`a_move_races_a_replacement`, `:8270`), campaign leg (`:8499`), reach leg (`:8532`) |
| `:15507-15518` | Both legs registered with `dst_campaign_test!` |
| `:15847` | Added to `committed_regression_seeds_stay_green`, **last**, so every other property in that shared-rng loop draws what it drew before |
| `:250-257` | `rewrites_placement` now calls a new `holds_placement(key)`: same rule, shared with the new property |
| `crates/custodian/src/backfill.rs:117-122`, `:288-290`, `:372-377` | `deferred: #699` replaced by the rule |
| `crates/custodian/src/rebalance.rs:346-354` | same |
| `crates/custodian/tests/segmented_map_repoint.rs:30-33` | points at properties 19 and 27 instead of `deferred: #682` |

## How the property judges a run

The store wrapper (`RestartMeta`, `:8071`) logs each answer as the simulated TiKV store gives it, so log
order is the store's own order. From that log:

- **Which version the resolve answered from** is the last root read in the unbroken run of root and
  `seg:` page reads that starts at the pass's scan (`restart_resolve`, `:8209`).
- **Every placement commit**, landed or lost, must require exactly that version's root and rewrite
  exactly that version's record of the chunk (`restart_move`, `:8232`). This covers "the old root is
  never written back" and "no old `seg:` record is rewritten".
- **State** is compared as a whole: every `inode:` and `seg:` row, byte for byte.
- **A lost move** must have been caused by the writer: its commit was already sent.
- **A writer that conflicts** must have lost to a lock held by a pass commit that requires the root. The
  TiKV model locks precondition keys too, so this happens; the writer resends, with a limit.

**P2.** The reach leg walks 31 landing times for each of 8 combinations (pass, new shape, record deleted
or not). Each combination must show all four outcomes: writer before the scan, restart with the move
landing, move lost, and move first. That is stricter than P2 asks.

## P3: the red

Each run was `MADSIM_TEST_SEED=1 cargo xtask dst` with one mutation, then undone. The mutated files'
checksums matched the originals afterwards. Every failure below is the same assertion,
`crates/dst/tests/custodian.rs:8386`: "the resolve answered from the new version, so the move lands on it
in this pass; the pass answered Blocked (restarted: true, ...)".

**1. Repair** (brief). `reconstruction.rs:849`: `prior: resolved.record.as_ref().clone()` ->
`prior: record.clone()`. 2 failed, 74 passed.

```
campaign leg: RestartArm { pass: Repair, successor: Flat, reclaimed: Some(0), leaving: 2, step: 8 }
  note: run with `MADSIM_TEST_SEED=6` environment variable to reproduce this error
reach leg:    RestartArm { pass: Repair, successor: Flat, reclaimed: None, leaving: 1, step: 4 }
  note: run with `MADSIM_TEST_SEED=1` environment variable to reproduce this error
```

**2. Drain** (brief). `rebalance.rs`, in `EvacObject`: `prior: prior.as_ref().clone()` ->
`prior: record.clone()`, and `record: prior,` -> `record: _,` where the resolve is unpacked (otherwise the
unused variable is reported). 3 failed, 73 passed.

```
campaign leg: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 }   seed 1
reach leg:    RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 1, step: 1 }   seed 1
regression replay: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 2 }   seed 1
```

**3. Old chunks beside the new root** (the case the last round missed). In
`crates/core/src/metadata/resolve.rs`:

```diff
-    if let Some(dropped) = root_dropped(store, root_key, group).await? {
-        return Ok(dropped);
+    match root_dropped(store, root_key, group).await? {
+        None | Some(Resolution::Superseded) => Ok(Resolution::Answer(found)),
+        Some(dropped) => Ok(dropped),
     }
-    Ok(Resolution::Answer(found))
@@ resolve_chunk_map
-            record: Cow::Borrowed(record),
+            record: match read_root_record(store, root_key).await? {
+                Some(live) if record.chunk_map.segmented().is_some() => Cow::Owned(live),
+                _ => Cow::Borrowed(record),
+            },
```

All three legs go red, for both passes:

```
campaign leg: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 }    seed 1
reach leg:    RestartArm { pass: Repair, successor: Flat, reclaimed: None, leaving: 1, step: 4 }   seed 1
regression replay: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 2 }   seed 1
```

My version of this mutation is broader than the reviewer's: it also changes what readers get and adds one
read. So `segmented_resolve_never_tears` and `restore_two_readings_cover_the_divergence_window` go red
too.

**Control.** Same mutation, with the new sibling cut back to one byte so both versions share an offset:
all three legs stay **green**. The offset is what catches it.

## Refuting my own test

- **(a) Genuine red? Yes, by mutation.** There is no fix to revert, because no production behaviour
  changes. The red is the three mutations above.
- **(b) Production path? Yes.** Both passes run through the real `reconcile_step` and the real resolver.
  Only the store, the D servers and the writer are test doubles.
- **(c) Fixture includes the fault? Yes.** The writer is a separate simulator task. The reach leg fails
  unless the restart and the lost move both happen, for each pass.

## Worth knowing at sign-off

- **One campaign seed often misses the restart.** The previous round estimated about one draw in seven,
  split over the two passes. The reach leg gets there on every seed. The 8 fixed regression seeds caught
  the drain mutation but not the repair one.
- **After "move first", a repair leaves the new version short a fragment with nothing queued.** The move
  drained the obligation, and the writer then published the pre-move placement. That follows from the
  fixture the brief asks for. I did not check whether a real writer can do it. The property asserts only
  what P1 lists for that case.
- **Two comments still defer a seeded property for these moves to #682**, in `reconstruction.rs` and
  `rebalance.rs` (above the pre-mark step). Property 27 covers part of that, but the scope names only the
  #699 ones, so I left them.
- **Not repeated this round:** the check that the reach leg fails when its span is too short. The
  previous round showed it with `RESTART_SPAN = 2`, and that leg's code has not changed.

## Ruled out

- **Scripted landing points**, as property 19 uses: the brief requires a separate writer at a seed-drawn
  time, and the two scripted tests already cover fixed points.
- **Giving the moved chunk a different placement in the new version**, as another way to tell the versions
  apart: the brief fixes "the same chunk on the same servers".

No undeclared external dependency was needed. The formatter, clippy, typos and gitleaks pass.
