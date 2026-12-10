# Build notes — #1176 (orphan-identity cleanup, marker and GC's closed gate; child 2 of #1083)

Target: `getwyrd/wyrd @ main`, built on the wave-1 fold: worktree HEAD `6d891f6`
(`pdca-integrate: issue_1175` = `be363db` + child-1 `be78952`). Every `path:line` below is on
that tree with this patch applied unless it says "base".

## Inputs read

`brief.md` and `results/issue_1083/iteration-v9/patch.diff`, plus two files the brief points
at by name:
- `iteration-v9/SUMMARY.md` §5, the adversary probe V1 run 1 reproduces;
- `results/issue_1083/review-rejected.md`, the lines to carry over.

I did not open iteration 9's brief or build notes. Target-source reads were the code the patch
touches and the writers the premise names.

## What I did

1. **Started from #1083's iteration-9 patch** (`results/issue_1083/iteration-v9/patch.diff`).
   `git apply --check` on `6d891f6` was clean, including its `staged_repair.rs` hunk; it applied
   with no edit.
2. **Reconciled iteration 9's `staged_repair.rs` hunks with child-1's** (brief item 5). The two
   don't overlap. Iteration 9 only seeds a certified marker in `Meta::default`
   (`crates/custodian/tests/staged_repair.rs:145-163`). Child-1 only rewords the in-place leg's
   doc and one assertion message (`staged_repair.rs:2400-2402`, `:2426`). Both sets hold together, and the
   whole file is green. Nothing else needed reconciling. Child-1's other files
   (`staged_in_place_marks.rs`, its DST additions in `crates/dst/tests/custodian.rs`) are green
   with the gate and unchanged. `staged_in_place_marks.rs` S2/S3 *require* GC to reclaim marked
   fragments (`staged_in_place_marks.rs:1210-1215`, `:1280-1283`), and they pass because the
   production cleanup certifies inside their reconstruction steps. That is the closed gate
   opening the honest way, not a seeded marker.
3. **Test-store fixture fix** (`crates/custodian/tests/orphan_identity_cleanup.rs:662-670`; the hook fires at `:671`). The
   wrapper spotted a staged adoption as "puts `part:` + deletes `orphan:`". After child-1 an
   all-in-place adoption deletes no mark (`staged.rs:658-664`), so `fail_the_adoption` /
   `before_the_adoption` would never fire. It now also matches "puts `part:` + deletes
   `repair:`". Only the staged adoption does both: `commit_part` deletes slot and `sidx:` keys
   (`crates/core/src/multipart/commit.rs:13`), and the committed repair puts `inode:`/`seg:`. The
   hook docs (`:1036-1046`) say what a lost in-place adoption leaves.
4. **(V) legs added** (`orphan_identity_cleanup.rs:1673-1995`).
   - `v1_run` (doc `:1699`, fn `:1720`) has two tests: `…_by_a_fault` (`:1899`, the iteration-9 probe, two
     fragments one after the other) and `…_by_a_publication` (`:1906`, a production Complete
     publishes the part inside the `before_the_adoption` hook).
   - Steps 1-7 follow the brief. Step 4 is at `:1790-1821` ("no `orphan:` key at any position of
     the placement", plus marker and fence bytes unchanged). Step 7 is at `:1859-1893` (GC-only
     passes at the supersede instant and at `supersede + GRACE - 1`, then the drain's marks, then
     `full_passes_until_gone` with floor `drained_at + GRACE`).
   - Production paths only: `create_session`, `stage_part`/`commit_part`
     (`Rig::commit_staged_part`), `enqueue_repair`, `complete_upload` (`complete_with`), every
     pass through `reconcile_step`. The superseding session's part is staged and committed too,
     not planted.
   - `v2_a_lost_in_place_adoption_holds_no_lap` (doc `:1913`, fn `:1925`). Stated bound: `V2_STEPS = 3`
     (`:1911`), counting the step whose adoption faults. On the candidate it certifies in that
     first step. The lap begins and the ledger is empty at that point (the cleanup runs after a
     reconstruction error: `reconciliation.rs:177`, then the legs, joined at `:243`).
5. **D4b rebased onto a planted stale mark** (`d4b_run`, doc `:2488`, fn `:2506`). `commit_staged_part`,
   then `legacy(STALE)` planted on `at[2]`, then the refusal, then a production Abort (or a
   Complete leaving the part unnamed), then a plain object committed and unlinked, then full
   passes. The marker comes in 1 step. The rest of the leg is as before: the plain object is
   reclaimed in pass 2, the part is kept while the refusal lasts, and after it the teardown marks
   under its token and the fragments go after that mark's grace. **J3a** already used planted
   marks. Only its doc changed (`:2724-2728`). No other leg used the in-place writer (grep for
   `fail_the_adoption|before_the_adoption|with_domains()` finds only V1/V2 now).
6. **Dropped** iteration 9's `j3a_a_lost_in_place_rebuilds_pre_mark_blocks_while_its_upload_is_open`
   (was `:2686`). V2 replaces it.
7. **Docs** (Design, *Docs currency*):
   - `crates/custodian/src/orphan_identity.rs:106-110`: the "one writer leaves a mark under an
     `Open` upload" claim is corrected. No in-tree writer does; only a restored or pre-0016 mark,
     and the block names it for a human.
   - New section `# What the certification rests on` (`orphan_identity.rs:129-162`): the
     premise, each writer it covers with `path:line`, the aliased-chunk exception, and that V1
     drives the writer that once broke it.
   - `docs/design/architecture/06-runtime-view.md:92` (§6.7 item 2) gains the rate-limit
     sentence (W = 65,536, `a < W`, and what happens at or above it) and the premise with its
     writers.
   - `06-runtime-view.md:94`: the "still-open upload's records" sentences are rewritten, with the
     in-place writer claim and "goes once the upload is completed, aborted or reaped" removed.
   - Test module doc (`orphan_identity_cleanup.rs:34-38`, `:45-46`) gains the V group and D4b's
     wording.
   - `review-rejected.md` in the bundle carries iteration 9's lines (DST → #660, expired-lease
     arm → #1085), re-anchored to this tree.

No production logic changed relative to iteration 9: the `src/` diff on top of it is doc
comments only (`orphan_identity.rs` module doc).

## Writers the premise covers (checked, not assumed)

`grep -rn 'orphan_key(' crates/*/src` lists every production mark writer. Beyond the brief's
list there are two more, and neither breaks the premise:
- **The session leg's owned-`sidx:` walk** (`crates/custodian/src/retirement/sessions.rs:511`)
  marks each position an `Aborting`/`Completed` session's `sidx:` entry names. The commit that
  deletes the entry comes later. That is the marking drain's marks-before-deletes shape, and the
  mark is the event that unreferences the position. It is listed beside the drain in the module
  doc and the runtime view.
- **The post-restore pass** (`crates/custodian/src/restore.rs:799`) marks only stranded
  fragments no record names, and only under a new fence generation, which invalidates any marker
  anyway.

So no new §6 item from this search.

## Verification (all through the project's runners; scratch under `$PDCA_SCRATCH`)

- **Candidate green.**
  - `cargo test -p wyrd-custodian --test orphan_identity_cleanup`: 76 passed (74 − 1 dropped + 3 new).
  - `cargo test -p wyrd-custodian --no-fail-fast`: every binary green.
  - `RUSTFLAGS=--cfg madsim MADSIM_TEST_NUM=4 cargo test -p wyrd-dst --test custodian`: 58 passed,
    1 ignored (a pre-existing known gap).
  - `cargo xtask ci` on the final tree: `xtask ci: all checks passed`, exit 0. That covers typos, docs lint, `render_site --check` (link audit OK), the gitlink/unsafe/blackbox guards, fmt, clippy (workspace, and `wyrd-dst` under madsim), build, the workspace tests, the DST tier at 50 seeds, cargo-machete and cargo-deny (both configs).
- **Base red** (`git archive HEAD` of `6d891f6` + only the new test file, so no production change
  of this patch). The file compiles against the base's public API, and 74 of 76 fail. The two
  that pass are the D2 legs, which by design assert base behaviour on the no-fleet arm.
  - V1 (both runs) fails at step 1: `no marker within 2 full passes`. The base has no cleanup.
  - V2 fails on certification progress, `[false, false, false]`: no lap at all.
  - D4b (both runs) fails.
- **Writer-premise red (required).** A scratch copy of the candidate with **only**
  `crates/custodian/src/reconstruction/staged.rs` replaced by `git show be363db:…` (child-1's
  production change reverted):
  - V1 `…_by_a_fault`: step 1 passes (the marker is written), then it fails at step 4 (`:1803`):
    `the lost in-place adoption left a mark at (2, FragmentId { chunk: 11000, index: 2 }):
    Some(Ok(OrphanMark { orphaned_at_millis: 10060000, event:
    Some("replace:…2af8:10060000"), reclaiming: false }))`.
  - V1 `…_by_a_publication`: same, at step 4, the same `replace:` pre-mark.
  - V2: `no marker within 3 steps; whether each lap blocked naming
    part:00000000000000000000000000000001:000001: [true, true, true]`. That is certification
    progress, with every lap blocked naming the upload's part record.
  - V2 fails at `:1956`.
  - V1 with step 4's assertion disabled on the scratch copy fails at step 7 (`:1868`).
    `…_by_a_fault`: `reclaimed [(1, …index: 1), (2, …index: 2)] at 10300000, inside the grace of
    the supersede at 10300000; 1 of 3 fragments left of a k=2 chunk`. This matches the
    iteration-9 probe's output exactly (`iteration-v9/SUMMARY.md` §5). `…_by_a_publication`:
    `reclaimed [(2, …index: 2)] at 10240000 …; 2 of 3 fragments left`.
- **Demonstrated reds, one mutation each** (scratch copy, applied, run, restored by
  `driver/mutate.py`; the scratch tree diffed identical to the worktree after every batch):

  | mutation (where) | leg(s) red |
  |---|---|
  | gate read open with no marker (`gate_open`, `orphan_identity.rs:564`) | G1 |
  | cleanup only when `reap()` is true (`reconciliation.rs`, cleanup leg) | D1 |
  | records drain on the no-fleet refusal | `d2_a_refused_no_fleet_step_leaves_the_store_byte_identical` (`multipart_reaper` 809/858 stay green) |
  | cleanup on the no-fleet arm | both D2 legs |
  | records drain only when `reap()` is true | all three D4 legs |
  | whole retirement leg on a refusal | both D4 runs (session record) + `tests/gc.rs` `deployed_step_with_reconstruction_and_reaper_refuses_or_drains_in_one_step` |
  | staged-named mark not blocked (`verdict`, `staged_class` arm) | J3a, J3b/J3c |
  | teardown-owed record kept in the staged class (`staged_class`) | both D4b runs, both J3d runs |
  | reclassification widened to every staged record | `j3d_the_rule_reaches_no_other_staged_record` |
  | reclassification widened to a `reclaiming` mark | `j3d_the_rule_reaches_no_other_staged_record` |
  | whole-chunk namer allowed to drop | `j4_a_whole_chunk_namer_blocks_never_drops`, `j4_j5_an_obligation_naming_a_chunk_whole_blocks` |
  | `reclaiming` under committed not blocking | `j5_a_reclaiming_mark_under_a_live_reference_blocks` |
  | gate open on the marker alone, no grace | all four J5a legs |
  | certification instant = step's `now_millis` | both `j5a_a_supersede_inside_the_certifying_step_*` |
  | "another obligation" block removed | 3 J6 legs |
  | own-obligation exemption widened | 3 J6a legs |
  | drop without the guard records' bytes (`drop_batch`) | `r1_a_complete_before_the_drop_commits_wins`, both R3 legs |
  | committed maps read before the staged class | 2 R2 publish legs |
  | marker after an unreadable record (`clean`) | 9 of 10 K1 legs |
  | lap forgets an earlier block (`clean = !blocked`) | unit tests `a_block_in_an_early_window_…`, `an_unreadable_record_met_in_an_early_window_…` |
  | block counter only inside the name cap | both K4 integration legs + unit `k4_…` |
  | lap position parser and exact re-encode loosened | W1 integration leg + units `a_lap_record_decodes_exactly_…`, `the_field_parsers_refuse_…` |
  | marker read without its generation | T1 |
  | marker/lap commit not pinned to the fence bytes | `t2_a_restore_before_the_marker_commit_wins` |
  | lap incarnation constant (identity from generation and clock alone) | `t2_a_lap_begun_again_at_the_same_instant_takes_no_marker_in_flight` + unit `t2_a_lap_begun_again_…` |

  - Two first tries proved nothing and were replaced:
    - W1 with only the exact re-encode check removed stayed green. The field parsers already
      refuse non-canonical text (`orphan_identity.rs:488-498`), so that check is a second line.
      Loosening both goes red, as listed.
    - K2 run against `k2_an_interrupted_pass…` stayed green. That test covers interruption, not
      block memory. The block-memory tests are the two unit tests listed.
  - **Not re-run here:**
    - the resolver's extents check skipped (K1 bounds);
    - one class reading per window (K3/P3);
    - an uncapped auxiliary index (P2);
    - the position not advancing past a malformed key (W2).

    Their production code and legs are byte-identical to iteration 9's, which passed its own
    per-fix verify (74 tests). This child changes no production logic.
- **K3:** `W = 16` (lowered in the inline unit test, `orphan_identity/tests.rs:580`, `K3_WINDOW`),
  `a = 6` (`K3_ADDED`: one inline delete and one overwrite per pass, three positions each),
  `L = 40`. Bound ⌈40 / (16 − 6)⌉ + 1 = 5 passes, at namespaces of 12 and 48 committed objects,
  with the same count at both. The production window is GC's `ORPHAN_WINDOW` (65,536).
- **P3:** the integration leg `p3_one_reading_per_class_per_pass`
  (`orphan_identity_cleanup.rs:5161`). The wrapper tells the cleanup's reads apart (counting from
  its marker read: it is the step's last leg). The linear bound is the module doc's
  (`orphan_identity.rs:186-195`):
  - three keyed reads (fence, marker, lap);
  - at most `W` ledger entries;
  - every staged, `inode:` and `retire:bytes:` record once;
  - each segmented root's `seg:` range plus its one root re-read;
  - each segmented generation obligation's `seg:` range;
  - one keyed read per lost drop.

## Refute my own test (forced)

- **(a) Genuine red? Yes.**
  - With this patch's production change absent (base + test file), 74/76 fail, V1/V2/D4b among
    them.
  - With only child-1's `staged.rs` reverted, V1 goes red at step 4, and at step 7 once step 4 is
    disabled. V2 goes red on certification progress.
  - All of these were actually run, not reasoned.
- **(b) Production path? Yes.**
  - Every pass is `reconcile_step` with the deployed contexts.
  - The in-place rebuild is the real `reconstruction::staged::repair` (the step returns the
    injected adoption fault from inside it).
  - The part comes from `stage_part`/`commit_part`, publication and the supersede from
    `complete_upload`, and the unlink from `metadata::unlink`.
  - The only test-side intervention is the store wrapper's fault or hook on the adoption commit,
    which is the fault the brief names.
- **(c) Fixture includes the fault? Yes.**
  - V1/V2 lose a real fragment from a live server, queue scrub's real repair obligation, and make
    the real adoption commit fail (or lose to a real Complete).
  - V1 then supersedes with a real Complete while the marking drain is held by a real profile
    refusal.
  - D4b plants the stale legacy mark on a fragment the part record names, where a restored image
    leaves it.

## Existing tests touched

None beyond iteration 9's 17 files, and those hunks are iteration 9's unchanged. Each existing
file stays green by a certified marker in its store's default (instant 0, no fence). For a mark
stamped at `t`, GC's own grace already needs `now ≥ t + grace ≥ grace`, so the gate is open by
then:
- `crates/custodian/tests/`: `gc.rs`, `gc_delete_backstop.rs`, `gc_ledger_walk.rs`,
  `gc_mark_sweep.rs`, `gc_reclaim_intent.rs`, `gc_telemetry.rs`,
  `multipart_retirement_drain.rs`, `multipart_retirement_marks.rs`,
  `multipart_session_terminal.rs`, `reconstruction.rs`, `segmented_map_reconstruction.rs`,
  `segmented_map_repoint.rs`, `staged_protection.rs`, `staged_repair.rs`;
- `crates/server/tests/custodian_gc.rs`;
- `crates/dst/tests/custodian.rs`, via `open_the_gate` at `:163`;
- `restore_reconcile.rs`, whose two legs run the cleanup to a marker.

The two refusal tests keep their assertions unchanged: `crates/custodian/tests/gc.rs:1550`
(only `MemMeta`'s default changed) and `crates/server/tests/multipart_reaper.rs:809`/`:858` (the
file is untouched).

## Alternatives ruled out

- **Asserting "no mark at the in-place position" in V2 as well, before the progress check.**
  The brief wants V2's writer-premise red on certification progress. An earlier mark assertion
  would move the red to the wrong step, so V2 checks marks only at its end.
- **Superseding through `Rig::supersede`** (planted part records). V1 says "production paths
  only", so the superseding part is staged and committed for real (`orphan_identity_cleanup.rs:1846-1847`).
- **Keeping iteration 9's `Open`-upload residual test with a planted mark.** J3a and J3d's "an
  Open upload" control already pin that block with a planted mark. The residual test existed
  only to pin the in-tree writer, which child-1 removed.

## Formatting

`cargo fmt --all` applied, and `cargo fmt --all -- --check` is clean. `cargo xtask ci` runs fmt,
clippy (with the madsim tier), typos, the docs renderer and the suite.
