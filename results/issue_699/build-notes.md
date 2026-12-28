# Build notes: issue 699 / restarted-resolve-seeded-coverage (iteration 3)

Base: `e343dac` (`origin/main`). Line numbers are in the **patched** tree unless marked *base*.

## Result

- `cargo xtask ci`: **all checks passed** on the final tree. The DST custodian target has 76 passing
  tests, 2 of them new, over 50 seeds.
- No production code line changed: in `crates/custodian/src` only comment lines differ.
- The property found no defect in repair or drain.
- Four production mutations, run one at a time this round, each turn the property red. None ships.

## What changed since iteration 2

One sentence in the header of property 27 (`crates/dst/tests/custodian.rs:7859-7866`). I started from
the iteration-2 patch the carry-forward points to; nothing else in it differs.

The header said the two P3 mutations fail because "the move requires a root the store no longer
holds". That was wrong: no such commit is ever sent. The chunk starts at a different offset in each
version, so the move looks in the old version at the new version's offset. `chunk_at` finds nothing
(`crates/core/src/metadata/resolve.rs:1215`, `:1269`), and the pass gets `Repoint::Conflict` before any
batch exists (`crates/custodian/src/reconstruction.rs:1411`, `crates/custodian/src/rebalance.rs:705`).
The header now says so, and says the same of the resolver mutation, which fails for the mirrored reason.

**Measured.** For the mutation runs only, I printed how many placement-rewriting commits the pass had
sent when the assertion failed. It was **0 in all 8 failures** of mutations 1 to 3 below.

## The whole patch

| Where | What |
|---|---|
| `crates/dst/tests/custodian.rs:7835-8564` | Property 27: header, fixture, recording store, one run (`a_move_races_a_replacement`, `:8271`), campaign leg (`:8500`), reach leg (`:8533`) |
| `:15508-15519` | Both legs registered with `dst_campaign_test!` |
| `:15848` | Added to `committed_regression_seeds_stay_green`, **last**, so every other property in that shared-rng loop draws what it drew before |
| `:250-257` | `rewrites_placement` now calls a new `holds_placement(key)`: same rule, shared with the new property |
| `crates/custodian/src/backfill.rs:117-122`, `:288-290`, `:372-377` | `deferred: #699` replaced by the rule |
| `crates/custodian/src/rebalance.rs:346-354` | same |
| `crates/custodian/tests/segmented_map_repoint.rs:30-33` | points at properties 19 and 27 instead of `deferred: #682` |

## How the property judges a run

The store wrapper (`RestartMeta`, `:8072`) logs each answer as the simulated TiKV store gives it, so log
order is the store's own order. From that log:

- **Which version the resolve answered from** is the last root read in the unbroken run of root and
  `seg:` page reads that starts at the pass's scan (`restart_resolve`, `:8210`).
- **Every placement commit**, landed or lost, must require exactly that version's root and rewrite
  exactly that version's record of the chunk (`restart_move`, `:8233`). This covers "the old root is
  never written back" and "no old `seg:` record is rewritten".
- **State** is compared as a whole: every `inode:` and `seg:` row, byte for byte.
- **A lost move** must have been caused by the writer: its commit was already sent.
- **A writer that conflicts** must have lost to a lock held by a pass commit that requires the root. The
  TiKV model locks precondition keys too, so this happens; the writer resends, with a limit.

**P2.** The reach leg walks 31 landing times for each of 8 combinations (pass, new shape, record deleted
or not). Each combination must show all four outcomes: writer before the scan, restart with the move
landing, move lost, and move first. That is stricter than P2 asks.

## P3: the red

Each run was `MADSIM_TEST_SEED=1`, `engine/xtask.sh dst` (50 seeds), with one mutation, then undone. The
files' checksums matched the originals after each.

Mutations 1 to 3 all fail the same assertion, `crates/dst/tests/custodian.rs:8387`: "the resolve answered
from the new version, so the move lands on it in this pass; the pass answered Blocked (restarted: true,
...)".

**1. Repair** (brief). `reconstruction.rs:849`: `prior: resolved.record.as_ref().clone()` ->
`prior: record.clone()`. 2 failed, 74 passed.

```
campaign leg: RestartArm { pass: Repair, successor: Flat, reclaimed: Some(0), leaving: 2, step: 8 }   seed 6
reach leg:    RestartArm { pass: Repair, successor: Flat, reclaimed: None, leaving: 1, step: 4 }      seed 1
```

**2. Drain** (brief). `rebalance.rs:491`: `prior: prior.as_ref().clone()` -> `prior: record.clone()`,
and `:417` `record: prior,` -> `record: _,` (otherwise the unused variable is reported). 3 failed, 73
passed.

```
campaign leg:      RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 }   seed 1
reach leg:         RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 1, step: 1 }   seed 1
regression replay: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 2 }   seed 1
```

**3. Old chunks beside the new root** (the case iteration 1 missed). In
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

```
campaign leg:      RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 }    seed 1
reach leg:         RestartArm { pass: Repair, successor: Flat, reclaimed: None, leaving: 1, step: 4 }   seed 1
regression replay: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 2 }    seed 1
```

This one also changes what readers get, so `segmented_resolve_never_tears` and
`restore_two_readings_cover_the_divergence_window` go red too. 5 failed, 71 passed.

**4. The move's commit no longer requires the root** (new this round, not in the brief). Mutations 1 to 3
never send a placement commit, so none of them shows that the check on the commit's precondition can
fail. This one does. `resolve.rs:1212`: `let root_pin = WriteBatch::new();`. Both new legs fail at
`crates/dst/tests/custodian.rs:8242`:

```
a move requires exactly the root its resolve answered from
campaign leg: RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 }    seed 1
reach leg:    RestartArm { pass: Repair, successor: Flat, reclaimed: None, leaving: 1, step: 0 }   seed 1
  left: []      right: [Some(b"{\"size\":56, ... \"version\":3}")]
```

Property 19 and the regression replay go red as well, both in property 19's own check (`:7523`). 4
failed, 72 passed.

## Refuting my own test

- **(a) Genuine red? Yes, by mutation.** There is no fix to revert, because no production behaviour
  changes. The red is the four mutations above.
- **(b) Production path? Yes.** Both passes run through the real `reconcile_step` and the real resolver.
  Only the store, the D servers and the writer are test doubles.
- **(c) Fixture includes the fault? Yes.** The writer is a separate simulator task. The reach leg fails
  unless the restart and the lost move both happen, for each pass.

## Worth knowing at sign-off

- **One campaign seed often misses the restart**; the reach leg gets there on every seed. The 8 fixed
  regression seeds caught the drain mutation but not the repair one.
- **After "move first", a repair leaves the new version short a fragment with nothing queued.** The move
  drained the obligation, and the writer then published the pre-move placement. That follows from the
  fixture the brief asks for. I did not check whether a real writer can do it. The property asserts only
  what P1 lists for that case.
- **Two comments still defer a seeded property for these moves to #682**: `reconstruction.rs:1379` and
  `rebalance.rs:725`. Property 27 covers part of that, but the scope names only the #699 ones, so I left
  them.
- **Not repeated this round:** two controls from earlier rounds, on code that has not changed since. With
  both versions sharing an offset, mutation 3 stays green; with `RESTART_SPAN = 2`, the reach leg fails.

## Ruled out

- **Scripted landing points**, as property 19 uses: the brief requires a separate writer at a seed-drawn
  time, and the two scripted tests already cover fixed points.
- **Giving the moved chunk a different placement in the new version**, as another way to tell the versions
  apart: the brief fixes "the same chunk on the same servers".

No undeclared external dependency was needed. The formatter, clippy and typos pass.
