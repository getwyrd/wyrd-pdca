# Build notes — issue 1181, sixth build

Withheld from the reviewer. For the human at sign-off. Base is `6c64510`; "base" line numbers are there,
the others are after the patch.

I read `brief.md` with its five carry-forward blocks, the callsites it cites, and the rubric in
`AGENTS.md`. I did not open `iteration-v1` to `iteration-v5` (builder rule), so what I say about earlier
rounds comes from the carry-forward text only.

## What was wrong

On the base, the drain stops at a mark it cannot read and holds the whole obligation, every pass
(`crates/custodian/src/retirement/marks.rs:483-492` base). The object's other fragments stay, and under
`--gc-expired-pending` GC keeps all expired-lease garbage in the cluster while any such obligation is
present (`crates/custodian/src/gc.rs:613` base).

## What it does now

At a position no kept record names, whose mark cannot be read, the drain leaves the grace it owes as a
settlement record beside the mark (the `vacated:` record #1311 introduced for moves), and goes on. The
damaged mark is never touched.

**It takes two commits, and that is the point of this round** (`crates/custodian/src/retirement/unmarkable.rs:70`):

1. **Claim.** Under `require_absent`, it puts `{"claimed_by":"<obligation key>"}`. This states no grace,
   but any settlement record blocks GC: a swap to `reclaiming` requires both keys absent
   (`crates/custodian/src/gc.rs:798`), and the two deletes that make no commit read the records first.
2. **Grace.** The same visit plans again (`crates/custodian/src/retirement.rs:1065`), reads the mark
   **again**, and only if it is still unreadable replaces the claim, under its exact bytes, with the mark
   the drain owes.

A reclaim GC authorized before the claim shows at that second read as `reclaiming` or as no mark. The
drain then withdraws the claim and leaves the fragment to GC, or marks as usual. So no grace is recorded
over a fragment that is about to be deleted. This works for a refused mark too, which gives no bytes to
require. Until the second commit the position does not count as covered, and the cursor stays before it.

**Two keys** (`crates/custodian/src/vacated.rs:124`). ADR-0045 decision 3 forbids rewriting a damaged
settlement record. If `vacated:` holds one, the drain uses `vacated-spare:`
(`crates/core/src/metadata.rs:552`). Only when both are damaged is the obligation held, as
`unreadable-settlement-records` (`crates/custodian/src/retirement.rs:432`).

**GC does not make the drain's record wait for obligations** (`crates/custodian/src/vacated.rs:553`).
That wait protects against a move's old stamp. The drain's stamp is the removal's own grace. This answers
the brief's question about "GC settles nothing while an obligation is present": it holds for moves and
must not hold here, or one stuck obligation keeps a repaired fragment for good.

## The carry-forward findings

| Round | Finding | Where it is handled | Test |
|---|---|---|---|
| 1 | Endless wait: damaged record beside a `reclaiming` mark | `unmarkable.rs`: waits for GC only if every record there can be read | `s_*` with `PutsReclaiming` |
| 1 | Leak: obligation finished over a record that states no grace | a damaged record never answers for the position | `s_*`, mutant M10 |
| 1 | Diff coverage below 80% | 198 of 222 changed lines (89%) from the new test alone, my own count | — |
| 2 | Threat model claimed seeded coverage | the row says deterministic only, not seeded, #660 | — |
| 3 | Header claimed cases its table did not run | the record-damaged-between-steps case runs all 4 repairs × at once/late × record cleared first/last × 4 damage pairs | `s_between_two_steps_of_the_drain` |
| 4 | Damaged settlement records were rewritten | second key; damaged bytes compared after passes | `s_*`, mutant M7 |
| 5 | Grace recorded after GC had authorized the delete | claim, then read again | `r_*`, mutant M1 |
| 5 | Regression that pauses GC after its authorization | GC is stopped just before the delete, the drain runs, GC resumes | `Gc::AboutToDelete` in `r_*` |
| 5 | An unrelated stuck obligation held the fragment for good | see above | `t_another_obligation_held_for_good…`, mutant M4 |

## Refuting the test

**(a) Genuine red? Yes.** I put the base versions of every changed file under `crates/custodian/src` and
`crates/core/src` back, removed the new module, kept the test, and ran it: it compiles, 0 passed, 17
failed. Typical message: `the obligation is there after 6 passes, held as ["unreadable-mark", …]`. With the
fix restored: 17 passed.

I also broke the fix one rule at a time. Every mutant went red:

| | Mutant | Caught by |
|---|---|---|
| M1 | grace recorded over a reclaim GC had already authorized | `r_*`: "deleted 0 of 60000 ms into the grace", the round-5 failure |
| M2 / M3 | the swap / the keyed reads ignore the second key | `r_*_beside_*`, `s_*` |
| M4 | the drain's record waits for other obligations | `t_another_obligation…` |
| M5 / M11 | a spent claim is never deleted / a live one is | `r_*` |
| M6 | waits for GC beside a damaged record | `s_*` |
| M7 | replaces a damaged record it can read the bytes of | `s_*`, `r_*_beside_*` |
| M8 | keeps its claim while waiting for GC | `r_*` |
| M9 | the claim counts as the answer | `a_to_d_*` and most others |
| M10 | a damaged record counts as the answer | `s_*` |
| M12 | GC ignores a record that is only a claim | `r_*`, `s_*` |
| M13 | no hold when neither record can be read | `s_neither_record_can_be_read` |

My first version of M1 did not compile (dead variant), so it proved nothing; the result above is from a
second version that keeps the claim but ignores what the second read finds.

**(b) Production path? Yes.** The object is written, published and removed by `commit_create`,
`create_session`/`complete_upload`, `unlink` and `commit_overwrite`; the marker comes from the production
cleanup; drain and GC run through `reconcile_step`. Two things are planted: the `part:` and `psum:` records
of the uploads, as `retirement_routing.rs` does, and fragments as placeholders, since no byte of them is read.

**(c) Fixture includes the fault? Yes.** The damaged mark is really there, in both kinds, and the store
wrapper really refuses the large one. The paused GC pass has really committed its swap. Every fragment
delete in the file checks that no mark or record at the position says its grace is still running.

## Ruled out

| Alternative | Cost | Why not |
|---|---|---|
| One commit that requires the damaged mark's bytes | about 40 lines less | A refused mark has no bytes to require, and that is half of the criterion |
| One commit, record written at once | no claim: about 45 lines less in `vacated.rs` and `unmarkable.rs` | This is the round-5 race |
| GC looks for a record again just before each delete | about 8 lines in `record_intents`, plus 2 reads for every reclaimed fragment | Guards the symptom: a record can still land between that read and the delete |
| A store-wide counter each GC swap bumps and the drain requires | about 25 lines and one more persisted row | Every swap then conflicts with every other, on the hot path |
| Replace a damaged settlement record | no second key: about 60 lines less | ADR-0045 decision 3; rejected in round 4 |
| Hold the obligation at a damaged settlement record | same saving | Strands the object's healthy fragments again; rejected in round 1 |

Line counts are my estimates from the finished diff, not built variants.

## For you to know at sign-off

- **New persisted format:** the claim value and the `vacated-spare:` prefix. A custodian that has #1311 but
  not this patch does not see the second key and could delete a fragment it protects. Section 8.7's
  existing rule now names that key. ADR-0050 decision 7 asks for a line in the release notes; the repo has
  no release-notes file, so that line is yours to add.
- **A `reclaiming` mark an operator puts in before the grace is on record is honoured.** GC finishes it at
  once, as on the base. After the grace is on record it ends nothing. `Race::taken` in the test lists the
  cases.
- **GC cost:** a swap is four operations instead of three, so a commit carries 125 swaps, not 166
  (`crates/custodian/src/gc.rs:232`). Each pass also reads one more, normally empty, key range.
- **Two limits the patch does not remove.** If a drain's settlement record is damaged after the drain has
  moved on and an operator clears both it and the mark, nothing is left that states the grace; the same is
  true of a move's record today. And if a record is damaged in the instant after GC authorized a reclaim,
  the drain may record a grace for a fragment that reclaim still takes. Both are written down in the module docs.
- **No seeded simulation of the drain's side**, deferred to #660 as the brief asks (marker in `past`).

## Existing tests changed

- `multipart_retirement_marks.rs`: the test the brief names no longer expects the hold. It still checks that
  the mark is never rewritten. Renamed `…_holds_its_own_fragment_and_is_never_restamped`.
- `oversized_value_readers.rs`: `the_drain_holds_a_mark` pinned the same old hold; now `the_drain_goes_on_past_a_mark`.
  The brief did not list this one.
- `gc_reclaim_intent.rs`: the pinned batch size, 166 to 125.
- `multipart_keys.rs`: the new prefix in the prefix table.

## What I ran

- `engine/xtask.sh ci` (the configured gate), full: green on the finished code, and green again
  after the last wording changes, on exactly the tree in `patch.diff`.
- Single tests: `timeout N cargo test -p … --test …`. The project's runner has no single-test command; this
  is the form the gate uses, with a time limit added.
- `cargo fmt --all --check` and `typos`: clean. The repo's pre-commit hooks look only for
  secrets and machine-local files. I ran the installed `gitleaks` over `patch.diff` by hand (no finding), not
  the hooks themselves. The patch adds no machine-local file.
- Coverage was measured with `cargo llvm-cov` in a scratch directory, not with the harness's own script.
- Nothing was committed or pushed.
