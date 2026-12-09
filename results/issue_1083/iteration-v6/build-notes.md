# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 6)

Target: `getwyrd/wyrd` @ `main`, base `be363db` (the worktree's base). Worktree
`/home/eddie/wyrd/wyrd.pdca-wt`. Line numbers are on the patched tree unless marked "base".

`patch.diff`: SHA-256 `cb40f662b649298b08bce6309ac12828dc22de8c16188cce92e57046afe21d8f`,
407,384 bytes, 25 files. Applied to a clean `be363db` it gives tree `8b58c44`, the staged tree.

## What this iteration is

The iteration-5 carry-forward is about tests, not behaviour. It lists changes to the production
code that no test noticed ("mutants that survive"), plus one item for a human (T4). The design
was not returned. So I did not rebuild. I applied `iteration-v5/patch.diff` to this base (it
applies cleanly) and added tests.

**No production line changed.** Compared file by file, 23 of the 25 files in `patch.diff` are
byte-identical to their part of `iteration-v5/patch.diff`. The two that differ are test files:

- `crates/custodian/src/orphan_identity/tests.rs`: 1,269 → 2,389 lines, 15 → 33 unit tests.
- `crates/custodian/tests/orphan_identity_cleanup.rs` (the file the brief names): 47 → 52 legs.

What I read besides `brief.md`: `iteration-v5/patch.diff`, `iteration-v5/build-notes.md` and the
iteration-5 check files the carry-forward block points at (to get the exact surviving mutants);
the bundle's `review-rejected.md`, which Do maintains; and `deferred-findings.json`, only to know
which findings are not mine to act on. I acted on none of them (see the last section).

## Carry-forward findings and the tests that close them

Each row is a change to production code that passed every test in iteration 5. Each now fails
the named test. "Unit" is `crates/custodian/src/orphan_identity/tests.rs`; "file" is
`crates/custodian/tests/orphan_identity_cleanup.rs`. All were re-run on the final tree after the
full gate (log: `$PDCA_SCRATCH/pdca-builder-1083-mutants/hand-mutants-final.log`).

| Finding (production line) | Mutant | Test that now fails |
|---|---|---|
| `orphan_identity.rs:686` — a block early in a lap must stop the marker at the lap's end | `let clean = true && …` (the lap forgets an earlier block) | unit `a_block_in_an_early_window_keeps_the_marker_unwritten_at_the_laps_end` (`:1414`) and `an_unreadable_record_met_in_an_early_window_…` (`:1485`): 2 of 33 fail |
| same rule, the other way to break it | the lap record rewritten as `clean` (`:723-727`) | the same two unit tests |
| `:951` — whole-chunk namer on the obligation side | M34: drop `.or(ev.obligation_whole.as_ref())` | unit `j4_j5_an_obligation_with_an_untrusted_placement_names_its_chunk_whole` (`:1547`); file `j4_j5_an_obligation_naming_a_chunk_whole_blocks` (`:1699`) |
| `:1637` — the same rule's recording side | M39: never record `obligation_whole` | the same two tests |
| `:1636` — a mark's own obligation is not "another" | own obligation's whole-chunk naming recorded as another's | unit `j4_j5_…` (`:1547`) |
| `:1688` — a `{chunks}` list is held to the staged placement rule | `Rule::Staged` judged by the committed rule | unit `j4_j5_…` (`:1547`) |
| `:1580` — the `ours` group-key check | a stray key in the `seg:` range decoded as a namer | unit `a_stray_key_in_an_obligations_segment_range_is_unreadable_and_names_nothing` (`:1702`) |
| `:464` — an undecodable fence record blocks | read as "no fence record" | unit `a_fence_record_that_does_not_decode_blocks_the_pass_and_keeps_the_gate_closed` (`:1757`); file `k1_a_fence_record_that_does_not_decode_blocks_and_keeps_the_gate_closed` (`:2783`) |
| `:965` — the staged overflow key blocks under the mark's own obligation | that arm removed | unit `j6a_a_staged_namer_past_the_bound_blocks_under_the_marks_own_obligation` (`:1643`) |
| `:1384-1387` — a committed drop requires its `seg:` record | the segment record left out of the guard | file `r3_a_committed_segment_record_rewritten_before_the_drop_commits_wins` (`:2447`) |
| `:1595-1596` — an obligation drop requires its group's `seg:` record | the segment record left out of the guard | file `r3_an_obligations_segment_record_rewritten_before_the_drop_commits_wins` (`:2453`) |

Notes on the two legs the carry-forward asked for by name:

- **A multi-window test over `run` with window 2** (`:686`). The unit test puts a staged namer on
  the ledger's head mark and six unnamed marks behind it, and runs four passes at window 2. Every
  pass answers `Blocked`, no marker is written, and the lap record is gone at the end. Then the
  part record is deleted and four more passes certify. The second test does the same with an
  undecodable inode that is repaired after pass 1.
- **An obligation-side J4 and a `reclaiming` J5, reachable through a production Complete.** The
  file leg damages a committed flat map to a wrong-length placement (`[0,1]` for three
  fragments), runs the production supersede, and asserts Complete copied the short placement into
  the generation obligation. Two steps then answer `Blocked`, naming that obligation under
  `untrusted-placement` (the legacy mark) and `reclaiming-mark-named` (the `reclaiming` mark). GC
  keeps the fragments. The record is then repaired and the mark is dropped and the marker
  written. The drain is held for the repair step so the drop is the cleanup's own: with the drain
  running, it re-marks the position first and the cleanup has nothing left to drop.

## More gaps, found by running the mutation tool over the whole patch

The carry-forward said "each mutant survives every test" for a short list. I did not trust the
list to be complete, so I ran `cargo mutants` (v27.1.0, a tool that makes one small change to
production code at a time and checks some test fails) over every production line the patch
changes: `--in-diff patch.diff`, tests `--lib --test orphan_identity_cleanup`.

- **First run** (tests as they stood after the table above): 256 mutants, 187 caught, 48 missed,
  5 timeouts, 16 that do not compile.
- **Final run** (final tests): 256 mutants, **233 caught, 5 timeouts, 16 that do not compile, 2
  missed**. Output: `$PDCA_SCRATCH/pdca-builder-1083-mutants/out2/mutants.out/`.
  - The 5 timeouts are loop-bound changes in `commit_drops` (`:1757`, `:1759`, `:1766`) that
    make the pass loop for ever. A test that never ends is a detected failure.
  - The 2 missed are both at `crates/custodian/src/gc.rs:560`, on two `||` that were on the base
    (the patch appends `|| sweep.gate_held` to that line). They are caught by existing tests in
    files outside the selection I gave the tool. Run against the whole custodian package:
    `window.is_partial() && sweep.lost_intent` fails
    `g_a_partial_walk_that_reclaims_nothing_is_not_satisfied` (`tests/gc_ledger_walk.rs:840`);
    `sweep.lost_intent && sweep.lost_sweep` fails four tests in `tests/gc_mark_sweep.rs`, the
    first `d1_a_pass_whose_only_sweep_lost_to_a_restamp_is_not_satisfied` (`:1401`).

What the 46 other first-run survivors were, and the test that now catches each group:

| Production code | What survived | New test |
|---|---|---|
| `parse_incarnation` `:401`, `canonical` `:429`, `:431` | `&&` → `\|\|` in the field parsers | unit `the_field_parsers_refuse_every_non_canonical_spelling_themselves` (`:275`) |
| `run` `:623` (`restarted`) | `&&` → `\|\|` | `restarted` asserted false on a lap's first and later passes, unit `:1414` |
| `Judged::verdict` `:962` | `own.is_some() \|\| own_present`: a structured mark whose obligation is gone treated as if it were present | unit `a_structured_mark_whose_own_obligation_is_absent_is_judged_as_any_stale_mark` (`:1935`) |
| `read_window` `:1064` | `budget + read`: a window reads past its budget | unit `a_window_reads_no_more_than_its_budget_across_pages` (`:1802`) |
| `read_staged` `:1163`, `:1175` | the "next page" arm deleted: only the first page of a session's `sidx:` or `part:` range is read | unit `a_staged_record_past_its_ranges_first_page_still_names_its_position` (`:1830`) |
| `name_by_group` `:1604` | the same, for an obligation's `seg:` range | unit `a_segment_past_the_first_page_of_an_obligations_group_still_names_its_chunks` (`:1884`) |
| `name_staged` `:1269` | `==` → `!=` in the once-per-upload index | unit `p2_a_position_is_listed_once_under_each_upload_that_names_it` (`:2052`) |
| `obligation` `:1475` | `session() && parts()`: an obligation owing only parts, or only the residue, names nothing | unit `j6_another_obligation_owing_only_parts_or_only_the_residue_names_what_it_owes` (`:1991`) |
| `Drop::ops` `:1707`, `Drop::bytes` `:1712-1718` | 12 arithmetic changes in what a drop counts against a batch | unit `a_drop_counts_exactly_what_it_adds_to_its_batch` (`:2102`) |
| `commit_drops` `:1754-1765` | 11 changes to the batch budgets and the loop that fills a batch | unit `a_windows_drops_are_batched_inside_the_operation_budget` (`:2210`), `…inside_the_byte_budget` (`:2249`) |
| `commit_drops` `:1777` | drops that land on the one-by-one retry not counted | unit `a_batch_that_loses_a_precondition_is_retried_drop_by_drop` (`:2304`) |
| `Observed::scan` `:1839` | 4 changes to the read-through store's whole-prefix scan | unit `the_read_through_remembers_every_value_it_hands_out` (`:2357`) |
| `Diagnostics::finish` `:1901-1902`, `emit_unnamed` `:1923`, `emit_certified` `:1944` | the "rest are counted" audit event and the "certified" audit event removed or miscounted | file `k4_a_pass_names_a_bounded_number_of_records_and_counts_the_rest` (`:2851`) |

Three of these are more than bookkeeping. They are data-loss shapes that had no test:

- **Paging inside one session's records** (`:1163`, `:1175`) and inside one obligation's `seg:`
  range (`:1604`). With the "next page" arm gone, a staged record or a segment past the first
  page names nothing. A stale mark it names is then left as GC's input, or the lap certifies
  over it. The existing P1 leg only pages the outer listings. The new tests use a backend whose
  pages hold two rows and put the naming record third.
- **The batch budgets** (`:1754-1765`). Nothing checked that a window's drops stay inside
  `MAX_BATCH_OPS` and `MAX_BATCH_BYTES`. The two new tests send 130 drops through a store that
  measures every drop batch. One uses drops of four operations each, so the operation budget
  splits them 124 + 6. The other uses a 44 KB obligation per drop, so the byte budget splits
  them. Both assert each batch holds every drop that fits and none past it.
- **The verdict for a structured mark whose obligation is gone** (`:962`). The mutant leaves such
  a mark alone on a position a staged record holds, and blocks instead of dropping where a
  committed map names it.

`Observed::scan` is the one case I would call a formality: the shared resolver pages, so no
production path calls the whole-prefix scan through the read-through store. The trait requires
the method, and the test pins that it forwards and remembers like the other reads.

## What the change does (whole patch)

Unchanged from iteration 5. Summary for the reader who has only this file:

1. **New module `crates/custodian/src/orphan_identity.rs`** (1,991 lines with docs).
   - **Records**, both under `custodian:`, so no reference-set scan or ledger walk reads them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`:180`), value
       `fence=<N|none> certified_at=<T>`, exact decode. Replaced only by a later certification.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:192`), value
       `fence=<N|none> lap=<incarnation> clean=<yes|no> after=<head|d:c:i>`.
   - **Gate** `gate_open` (`:495`): open only when the marker decodes, names the current fence
     generation, and `now >= certified_at + grace`.
   - **Pass** `run` (`:574`): fence → marker → lap record (resume, or begin with a commit) → one
     window → one reading of each class in GC's order → verdicts → drops → one position or
     marker commit.
   - **Verdicts** `Judged::verdict` (`:937`), drops (`:1726`, `:1748`), diagnostics (`:1872`).
2. **GC gate** in `crates/custodian/src/gc.rs`: read once per pass (`:442-443`); a closed gate
   holds `reclaiming` marks (`:711`) and stamped marks past grace (`:729`) through `gate_hold`
   (`:792-794`, skip reason `orphan-identity-unproven`). The expired-lease arm is not gated and
   carries `// deferred: #1085` (`:774`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`: the cleanup runs on the
   reconstruction arm after the retirement leg, whatever `reap()` answered (`:217`); its error
   joins last (`:224`, `:256`); never on the no-fleet arm.
4. `crates/custodian/src/lib.rs:27`: `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42`: `async-trait` and `bytes` move from dev-dependencies to
   dependencies. `Cargo.lock` is unchanged.
6. **Docs**: `docs/design/architecture/06-runtime-view.md:92`, one paragraph.

## Bounds (stated)

Unchanged from iteration 5.

- **Passes per clean lap:** at most `⌈L / (W − a)⌉ + 1`, `L` ledger marks, `W = ORPHAN_WINDOW =
  65,536`, `a < W` marks added ahead of the position per pass. K3 (unit `:629`, window 16, ledger
  40, `a = 6`, bound 5): the same count at 12 and 48 objects.
- **Reads per pass:** 3 keyed reads and one clock reading; at most `W` ledger entries (now pinned
  across pages, unit `:1802`); every `mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:` record
  once; each segmented root's `seg:` range plus the resolver's one root re-read; each segmented
  obligation's group once per obligation naming it; one keyed read per drop that loses its
  commit. P3 (file `:2971`).
- **Writes per pass:** one begin commit (a lap's first pass only), the drop batches, one position
  or marker commit. **New evidence this iteration:** each drop batch is inside `MAX_BATCH_OPS`
  (500, one of them the lap-record precondition) and `MAX_BATCH_BYTES` (5 MB for the per-drop
  part), unit `:2210` and `:2249`.
- **Memory per pass:** O(W): each window mark, its evidence (≤ 4 records plus 2 staged namers),
  and index entries bounded per window position (P2, unit `:802`, `:853`, `:915`, `:2052`).
- **Names per pass:** 16 (`NAMED_PER_PASS`), every diagnostic counted (K4: unit `:645`, file
  `:2851`).

## Where each leg lives

`crates/custodian/tests/orphan_identity_cleanup.rs`, 52 `#[tokio::test]` legs (47 in iteration
5). It compiles against the base API: records by key bytes, verdicts through the audit seam.
**New** marks this iteration's legs.

| Leg | Line(s) |
|---|---|
| G1 | `:1217` |
| G2 | `:1283`, `:1291` |
| G3, G4 | `:1301`, `:1347` |
| D1, D2, D3 | `:1382`, `:1422`, `:1473` |
| J1 | `:1508` |
| J2 | `:1559`, `:1567` |
| J3a, J3b/c | `:1577`, `:1613` |
| J4 | `:1650`; obligation side with J5 (**new**) `:1699` |
| J5 | `:1799`, `:1852`; iteration-2 cycle `:1959` |
| J5a | `:1939`, `:1947` |
| J6 | `:1986`, `:2009`, `:2045`, `:2077` |
| J6a | `:2146` |
| J7, J8 | `:2200`, `:2216` |
| R1, R1+R3 | `:2249`, `:2319`; `:2275` |
| R3 segment records (**new**) | `:2447`, `:2453` |
| R2 | `:2552`, `:2568` |
| K1 (8 fixtures) | `:2619`–`:2761`; a ninth, the fence record (**new**), `:2783` |
| K4 audit events (**new**) | `:2851` |
| P1, P3 | `:2914`, `:2971` |
| T1 | `:3094` |
| T2 | `:3146`, `:3207`, `:3312` |
| W1, W2 | `:3405`, `:3465` |

Unit tests, `crates/custodian/src/orphan_identity/tests.rs` (33, was 15). Carried: codecs
(`:127`, `:171`), W1 restarts (`:334`), the gate (`:395`), K2 (`:493`), K3 (`:629`), K4 (`:645`),
P2 ×3 (`:802`, `:853`, `:915`), T2 ×2 (`:1130`, `:1185`), the incarnation (`:1249`), the clock
(`:1288`), W2 (`:1321`). New: the 18 named in the two tables above (`:275`, `:1414`–`:1757`,
`:1802`–`:2357`).

## Existing tests touched

The same files and the same edits as iteration 5; this iteration changed none of them. Each gets
a valid marker by fixture (certified at 0, no restore generation), so the gate is open from
`grace` on. No assertion is weakened. Files:
`crates/custodian/tests/{gc,gc_delete_backstop,gc_telemetry,reconstruction,
segmented_map_reconstruction,segmented_map_repoint,gc_ledger_walk,gc_mark_sweep,staged_repair,
gc_reclaim_intent,staged_protection}.rs`, `crates/server/tests/custodian_gc.rs`,
`multipart_retirement_{drain,marks}.rs`, `multipart_session_terminal.rs`, `restore_reconcile.rs`
(runs the real cleanup after the restore), `crates/dst/tests/custodian.rs` (`open_the_gate`,
`:163`).

## Verification

- **Full gate, the project's runner:** `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree)
  under a 55-minute timeout: `xtask ci: all checks passed`, exit 0. Log:
  `$PDCA_SCRATCH/pdca-builder-1083-logs/ci-v6.log`.
  - 242 test binaries report `ok`, none `FAILED`.
  - `tests/orphan_identity_cleanup.rs`: 52 passed. `wyrd-custodian` lib: 115 passed.
  - DST tier: `crates/dst/tests/custodian.rs` 56 passed, 1 ignored (the existing known-gap row).
  - `typos`, `lint_docs: OK`, `cargo-machete` clean, `cargo deny` with `advisories ok` on both
    legs, and the statics gate: `no DST-reachable shared mutable global state (ADR-0035)`.
  - `fmt` and `clippy` are steps of that gate. `cargo fmt --all -- --check` and `cargo clippy -p
    wyrd-custodian --all-targets -- -D warnings` are also clean on their own.
- **The gate ran on the tree `patch.diff` was cut from.** The staged diff's SHA-256 taken when the
  gate started, taken again when it finished, and `patch.diff`'s are the same (`cb40f662…e21d8f`),
  and the worktree had no unstaged change. After the red leg and the mutant runs below, the
  staged diff still has that hash and the tree is still `8b58c44`.
- **Base red** (the shape of the C4-verify gate): in the worktree I reverse-applied the patch for
  every file but the named test, so the tree was `be363db` plus only
  `crates/custodian/tests/orphan_identity_cleanup.rs`, and ran `cargo test -p wyrd-custodian
  --test orphan_identity_cleanup` under a timeout. It compiles; **51 of 52 legs fail** (`running
  52 tests`, `1 passed; 51 failed`). Log: `…/pdca-builder-1083-logs/base-red-v6.log`.
  - G1 and both G2 legs fail at `assert_kept` with `(0, FragmentId { chunk: 1000 | 2000 | 3000,
    index: 0 }) was reclaimed`: the live gap.
  - D2 passes on the base by construction (nothing runs on the no-fleet arm) and is red under its
    own mutation.
  - I did not run `./engine/scripts/run-verify.sh` myself. It resets and builds in the shared
    `../wyrd-verify` checkout, which is outside the two roots I may write to. The driver runs it
    at Check; the run above is the same two legs inside my worktree.
- **Runner note.** The quick loop while writing tests was `cargo test --locked --offline -p
  wyrd-custodian …`, always under `timeout`. The evidence above is from the project's gate.

## Demonstrated reds (mutations)

- **The brief's list.** A script applied one mutation at a time to the worktree source, ran the
  named legs under a timeout, and restored the file: 34 mutations, 40 runs, **40 red**, each a
  failed test of a build that compiled. Results: `…/pdca-builder-1083-mutants/brief-reds.jsonl`.
  This ran before the last 13 tests were added (12 unit tests and the K4 file leg) and before
  two `restarted` assertions went into the early-window unit test. None of the legs those 40
  runs use changed afterwards, and no production line did. Sample failures: G1 `(0, FragmentId { chunk: 1000, index: 0 }) was
  reclaimed`; D1 `the lap judged the ledger: []`; J5a `finished at 10015000, certified
  10015000`; P3 `inode:400 handed out 2 times`; T2 `no marker for the old generation`; K3 `no
  marker within 5 passes over 12 objects`.
  - One row needs a remark. Under "marker written after an unreadable record → K1", 8 of the 9
    `k1_` legs fail. The new fence-record leg passes under that mutation because a pass that
    cannot decode the fence returns before the `clean` flag is computed. That leg has its own
    mutation (the table at the top), which it fails.
- **This iteration's mutants:** the two tables above. 11 hand-written mutants in 14 runs (9
  against the unit tests, 5 against the file), all red on the final tree, and the tool's 256.
- **K3's namespace assertion** is carried, not re-run, as in iteration 5: no small edit makes the
  pass count depend on the namespace; the brief pairs K3 with P3 for that class, and P3 is red.

## Refute my own test

- **(a) Genuine red?** Yes.
  - **Base.** With every other file reverted to `be363db` and only the named test file kept, it
    compiles and 51 of 52 legs fail. The gate legs fail on a reclaimed fragment, the live gap.
  - **Previous attempt.** Every mutant the carry-forward names passed all tests in iteration 5
    and fails a named test now (first table). The same holds for the 46 further survivors the
    tool found (second table): the tool's final run misses none of them.
  - **The brief's mutations:** 40 of 40 runs red.
- **(b) Production path?** Yes.
  - File legs drive `reconcile_step` with the deployed contexts and one `ManualClock`. Writers
    are the production write path, `metadata::unlink`, `commit_overwrite`, `create_session` and
    `complete_upload`. The new J4/J5 leg reaches the damaged obligation through the production
    supersede, and asserts the obligation it produced holds the short placement.
  - Unit tests call the production `run`, `gate_open`, `Reading` readers, `Judged::verdict`,
    `drop_batch`, `Drop::ops`/`bytes` and `Observed`, over real redb. Nothing is re-implemented.
  - The batch tests' store wrapper only measures the batches it forwards. Its one write is the
    "another writer got in first" record in the retry test, written through the real store, so
    the precondition failure is the store's own.
- **(c) Fixture includes the fault?** Yes.
  - Early-window legs: the block (a real staged record, or an undecodable inode) is in window 1
    and the lap ends three windows later.
  - J4/J5 obligation side: the wrong-length placement is in the stored obligation, asserted.
  - Paging legs: the naming record is the third of its range on a two-row page, asserted by key
    order for the `sidx:` case.
  - Budget legs: 130 real drops whose measured cost exceeds one batch, with the test asserting
    the budget that binds is the one under test.
  - Retry leg: the guard record is rewritten between the reading and the commit; the test
    asserts the batch of five was sent and lost before the five single retries.
  - R3 legs: the segment record is rewritten before the drop's commit, on the committed side and
    on the obligation side.

## Not done / for the human

- **T4 Contribution (NEEDS-HUMAN in iteration 5): prior-art search, run in the real repository.**
  The reviewer could not check this in its synthetic snapshot. What I ran in the worktree, which
  shares the real repository's history and remote:
  - `git log --all --oneline -S'orphan-identity'`: one commit, `c35d39d docs(626)`, proposal
    0016's own text.
  - `git log --all --oneline -S'orphan_identity'`: nothing.
  - No path named `orphan_identity*` in any ref's history. On the base, only proposal 0016
    mentions the cleanup.
  - `gh pr list --state all --search "orphan identity"`: #340, #559, #792, #627, #555, all
    merged; none adds a cleanup, a marker or a gate. `--search "1083"`: two dependabot PRs.
  - So I found no earlier or rejected attempt at this change. This is my search, not a sign-off:
    the item is the human's to close.
- **`deferred-findings.json` (six items in the file) is untouched.** The carry-forward says these
  need human judgement and are not build work, so I changed nothing for them. Two of them are
  about how this patch behaves, and the reader should know they still hold:
  - A reaper refusal still keeps the marker from being written whenever a stale mark is named by
    a staged record, because the drain that retires those records runs only when the reaper does.
    That is at odds with the wording at `docs/design/architecture/06-runtime-view.md:92` and
    `crates/custodian/src/reconciliation.rs:203-207`. Whether to change the rule or the wording
    is a design call.
  - The existing GC suites plant a marker by fixture; they do not earn it through the cleanup.
- **`review-rejected.md` re-anchored and three lines added.** All lines are re-anchored to this
  tree by a script that finds each anchor by its text. Three new lines for the same brief
  decision (no seeded DST, #660) sit on this iteration's new race tests: the two R3 legs (file
  `:2447`, `:2453`) and the retry test (unit `:2304`). Delete them if you would rather see such
  a finding raised.
- **No seeded DST for the cleanup** (#660, declined by the brief), and **the expired-lease arm is
  unchanged** (#1085, declined by the brief). Both carry in-code `deferred:` markers.
- **Drops still do not require the fence bytes** (unchanged since iteration 4): a drop needs the
  judged records' exact bytes and the lap record.
- **No NEEDS-HUMAN external dependency.** Nothing the build or the tests needed was missing.
- **Commit-readiness.** Format, lint, typos and the docs lint are steps of the gate that passed.
  The commit itself needs `--signoff` (the target's DCO check), which is the publisher's step.
- **Scratch left for the harness to reclaim.** `$PDCA_SCRATCH/pdca-builder-1083-mutants/` (the
  mutation scripts, their results, and the tool's two output directories; no build caches) and
  `$PDCA_SCRATCH/pdca-builder-1083-logs/` (`ci-v6.log`, `base-red-v6.log`). I removed nothing:
  the filesystem rule says the harness reclaims its own roots.
