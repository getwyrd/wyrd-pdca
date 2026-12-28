# Build notes: issue 699 / restarted-resolve-seeded-coverage

Base: `e343dac` (`origin/main`). Line numbers are in the **patched** tree unless marked *base*.

## Result

- `cargo xtask ci`: **all checks passed** (7m34s, fresh time-based seeds). The DST custodian target
  went from 74 to 76 passing tests, and its run time did not change (154.75 s before, 153.55 s after).
- No production code line changed. In `crates/custodian/src` only comment lines differ.
- The property found no defect in repair or drain.
- P3: both production mutations turn P1 red (seeds and output below). Neither ships.

## What changed

| Where | What |
|---|---|
| `crates/dst/tests/custodian.rs:7835-8547` | Property 27: header, fixture, recording store, one run (`a_move_races_a_replacement`, `:8263`), campaign leg (`:8483`), reach leg (`:8516`) |
| `:15492`, `:15498` | Both legs registered with `dst_campaign_test!` |
| `:15831` | Added to `committed_regression_seeds_stay_green`, **last**, so the draws of every other property in that shared-rng loop are unchanged |
| `:250-257` | `rewrites_placement` now calls a new `holds_placement(key)`. Same rule, shared with the new property |
| `crates/custodian/src/backfill.rs:119-122`, `:288-290`, `:372-377` | `deferred: #699` replaced by the rule |
| `crates/custodian/src/rebalance.rs:346-353` | same |
| `crates/custodian/tests/segmented_map_repoint.rs:30-33` | points at properties 19 and 27 instead of `deferred: #682` |

## How the property judges a run

The store wrapper (`RestartMeta`, `:8064`) logs each answer as the store gives it. In the simulated
TiKV model a read is answered when it is taken, and a commit that lands is answered when it is
applied, so log order is the store's own order. From that log:

- **Which version the resolve answered from** is the last root read in the unbroken run of root and
  `seg:` page reads that starts at the pass's `inode:` scan (`restart_resolve`, `:8202`).
- **Every placement commit**, landed or lost, must require exactly that version's root and rewrite
  exactly that version's record of the chunk (`restart_move`, `:8225`). This covers "old root never
  written back" and "no old `seg:` record rewritten" even when the writer deleted that record.
- **State** is compared as a whole: every `inode:` and `seg:` row, byte for byte, against what the
  outcome should leave.
- **A lost move must have been caused by the writer:** its commit was already sent.
- **A writer that conflicts** must have lost to a lock held by a pass commit that requires the root.
  The TiKV model locks precondition keys too, so this happens. The writer resends, with a limit.

## P2: the walk

Landing map from an instrumented run of the walk (seed 1), one character per half millisecond.
`n` = writer before the scan, `R` = restart and the move landed, `L` = move lost, `o` = move first.
It was taken with a 3 ms lead and a longer span:

```
Repair Flat None         nnnnnnnnnRRRRLLLLLLLLLLLLLLLLoooooooo...
Repair Segmented Some(1) nnnnnnnnRRRRRLLLLLLLLLLLLLLLLoooooooo...
Drain  Flat None         nnnnnnRRRRLLLLLLLLLLLLLLLLLoooooooooo...
Drain  Segmented Some(1) nnnnnnRRRRRLLLLLLLLLLLLLLLLoooooooooo...
```

I then cut the lead to 1 ms and the span to 30 steps. The walk requires all four outcomes for each of
8 combinations (pass, new shape, record deleted or not). That is stricter than P2 asks.

Shown to fail: with `RESTART_SPAN = 2` and `MADSIM_TEST_SEED=1000`, only the walk leg went red:

```
Repair onto a Flat version, `seg:` record deleted None: no landing in the span ended
MovedNew { restarted: true }: [(0, MovedNew { restarted: false }), (1, ...), (2, ...)]
```

## P3: the red, one mutation at a time

Run as `MADSIM_TEST_SEED=1 cargo xtask dst`, then undone.

**Repair**, `reconstruction.rs:849`: `prior: resolved.record.as_ref().clone()` -> `prior: record.clone()`.
2 failed, 74 passed: the campaign leg (seed 6) and the walk leg (seed 1).

```
panicked at crates/dst/tests/custodian.rs:8371
the resolve answered from the new version, so the move lands on it in this pass; the pass answered
Blocked (restarted: true, RestartArm { pass: Repair, successor: Flat, reclaimed: Some(0), leaving: 2, step: 8 })
note: run with `MADSIM_TEST_SEED=6` environment variable to reproduce this error
```

**Drain**, `rebalance.rs:490`: `prior: prior.as_ref().clone()` -> `prior: record.clone()`.
3 failed, 73 passed: the campaign leg (seed 1), the walk leg and the regression-seed replay.

```
panicked at crates/dst/tests/custodian.rs:8371
the resolve answered from the new version, so the move lands on it in this pass; the pass answered
Blocked (restarted: true, RestartArm { pass: Drain, successor: Flat, reclaimed: None, leaving: 0, step: 4 })
note: run with `MADSIM_TEST_SEED=1` environment variable to reproduce this error
```

To repeat the drain one, also change `record: prior,` to `record: _,` at `rebalance.rs:416`. Without
that the unused variable is a compile error, which is not a red (my first attempt hit this). The
panic line is `:8372` in the shipped file: a doc comment grew by one line afterwards.

## Refuting my own test

- **(a) Genuine red? Yes, by mutation.** There is no fix to revert, because no production behaviour
  changes. The red is P3's.
- **(b) Production path? Yes.** Both passes run through the real `reconcile_step`. Only the store, the
  D servers and the writer are test doubles.
- **(c) Fixture includes the fault? Yes.** The writer is a separate simulator task. The walk fails
  unless the restart, the lost move and both sides of them are reached.

## Worth knowing at sign-off

- **One campaign seed often misses the restart.** About one draw in seven restarts, split over the two
  passes, so I estimate a 50-seed sweep of the campaign leg alone catches a given pass's mutation most
  of the time but not always. The walk leg reaches it on every seed. The 8 fixed regression seeds
  caught the drain mutation and not the repair one.
- **After "move first", a repair leaves the new version short a fragment with nothing queued.** The
  move drained the obligation, and the writer then published the pre-move placement. That comes from
  the fixture the brief asks for (new version, same chunk, same servers); I did not check whether a
  real writer can do it. The property asserts only what P1 lists for that case.
- **Two comments still defer a seeded property for these moves to #682**, `reconstruction.rs:1379` and
  `rebalance.rs:724`. Property 27 covers part of that, but the scope named only the #699 ones.

## Ruled out

- **Scripted landing points**, as property 19 does: the brief requires a separate writer at a
  seed-drawn time, and the scripted tests already cover the fixed points.
- **Walking all three deletion choices over 60 steps** (my first version): 732 runs per seed, over 60 s
  under the 50-seed sweep. The shipped walk is 248 runs per seed. The third choice, deleting the
  sibling's record, is left to the campaign leg.

No undeclared external dependency was needed. Formatter, clippy, typos and gitleaks pass on the
touched files.
