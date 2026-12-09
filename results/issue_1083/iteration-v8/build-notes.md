# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 8)

Target: `getwyrd/wyrd` @ `main`, base `be363db` (the worktree's base; it carries #1019's merge,
`c4644a2`). Worktree `/home/eddie/wyrd/wyrd.pdca-wt`. Line numbers are on the patched tree unless
marked "base".

`patch.diff`: SHA-256 `6157ba8ec51048f1a464a1f1c1cbbbd405345daa4074aac6c739e7f021012e5b`,
480,407 bytes, 25 files. Applied to a clean `be363db` it gives tree `1ab3679`, the staged tree.

## What this iteration is

The iteration-7 carry-forward returns one test gap and no defect: the J6a exemption's "other
upload" boundary had no test. The design and the production code were not returned, so I did not
rebuild. I applied `iteration-v7/patch.diff` to this base (it applies cleanly) and changed two
test files. The other 23 files of the patch are byte-identical to iteration 7, production code
included (checked section by section against `iteration-v7/patch.diff`, and
`crates/custodian/src/orphan_identity.rs` and `reconciliation.rs` with `cmp` against iteration
7's saved copies).

| File | Change |
|---|---|
| `crates/custodian/src/orphan_identity/tests.rs` | 2,994 → 3,116 lines, 42 → 43 unit tests |
| `crates/custodian/tests/orphan_identity_cleanup.rs` (the file the brief names) | 4,150 → 4,365 lines, 60 → 62 legs |

**No production line changed.** The rule the finding is about was already right; it had no test.

What I read besides `brief.md`: `iteration-v7/patch.diff` and `iteration-v7/build-notes.md` (my
own previous output, which the carry-forward block points at), `iteration-v7/session-carry-forward`
(the same text as the brief's block), the bundle's `review-rejected.md` (which Do maintains), and
my scratch scripts from iteration 7. I did not open the check, review or advisory files, nor
`deferred-findings.json`.

## The gap: another upload's staged record under a mark's own obligation

**The rule** (brief, Design, *Precedence*): a structured mark under its own obligation is exempt
only from the staged records its own payload owes. "Every other staged record, of the same upload
or not, still blocks."

**Where it is in the code.** `owes` (`crates/custodian/src/orphan_identity.rs:1659`) answers
false for a record of another upload at `:1663-1665`. `own_obligation` (`:1523`) keeps the first
staged record the mark's own obligation does not owe (`:1531-1537`), and `Judged::verdict` blocks
on it (`:974`, cause `SharedWithOwnObligation`, audit action `own-obligation-shared`).

**What was missing.** `j6a_the_own_obligation_exemption_is_exact` covers a record of the *same*
upload the payload does not owe (part 2 under `{parts: {1}}`). Nothing covered a record of
*another* upload. With `:1663-1665` removed, every test passed.

**Tests added.**

- Unit `j6a_a_staged_record_of_another_upload_is_never_owed_by_the_marks_own_obligation`
  (`crates/custodian/src/orphan_identity/tests.rs:2679`; helper `staged_residue`, `:2656`). It
  drives the production `Reading` and the production `run` over real redb. Two uploads each hold
  a staged record naming chunk 77, of the same kind and, for a part, the same number, so only the
  upload tells them apart. The own upload's record also names chunk 78. Both positions carry a
  structured mark under the own upload's obligation. Eight cases: four payload/record pairs, each
  with the own upload's session read first and read second.

  | Own obligation's payload | The other upload's record |
  |---|---|
  | `{"parts":[[1,1]]}` | `part:…:1` |
  | `{"session":true,"parts":"all"}` | `part:…:1` |
  | `{"session":true,"parts":"all"}` | an owned `sidx:` entry |
  | `{"session":true}` | an owned `sidx:` entry |

  Each case asserts:
  - the shared position keeps both records, none past the bound;
  - its verdict is `Block(SharedWithOwnObligation, <the other upload's record>)`, never the own
    record;
  - the position only the own record names is `Leave`;
  - the pass answers `Blocked`, names exactly that one record, and writes no marker;
  - with the other upload's record deleted, the next pass certifies and both marks are
    byte-identical. So that record was the only block.
- File leg `j6a_another_uploads_part_of_the_owed_number_blocks`
  (`crates/custodian/tests/orphan_identity_cleanup.rs:2580`). This is the case the carry-forward
  spells: A's `part:…:1` and B's `{parts: {1}}` own obligation on one position. Through
  `reconcile_step`: the step answers `Blocked`, the audit names A's part record under
  `own-obligation-shared` for the shared mark, never B's part record or B's obligation, never the
  position B alone names; no marker. GC before the drain keeps the fragments. Then the production
  Complete publishes A's part and another Complete supersedes it: the lap still blocks on A's
  part record (its records drain is held), no marker, and GC before the drain reclaims nothing.
- File leg `j6a_another_uploads_record_is_the_only_block_whatever_the_payload_owes` (`:2617`).
  The same four payload/record pairs as the unit test, each in both session orders, through
  `reconcile_step`. After the block it removes the other upload's record: the next step writes
  the marker, the marks are byte-identical and the fragments kept.
- Both file legs share the fixture `j6a_another_uploads_record` (`:2480`). Sessions come from the
  production `create_session`; the records and marks are planted, because no production writer
  stages one chunk under two sessions (the finding itself calls the state damage-only).

**Why two session orders.** The staged class is read session by session in key order. With the
own upload read first, the exempt record is the first the position keeps and the blocking one
the second. A check that looked only at the first record (or only at the last) would pass one
order and fail the other; breaks M8 and M9 below show both orders are needed.

**One thing I checked and did not test separately.** `owes` has a second caller (`:1490-1500`:
another obligation naming a position through a staged record it owes). There the upload check
cannot change a verdict or the record named. For it to matter, records of two different uploads
must name the position, and then the mark's own obligation (one upload's) cannot owe both, so the
position already blocks on the first unowed record, which `verdict` names before any other
obligation (`:974` before `:976`). It is one function, so the break below covers both callers.

## Bounds (stated; unchanged from iteration 7)

- **Passes per clean lap:** at most `⌈L / (W − a)⌉ + 1`, `L` ledger marks, `W = ORPHAN_WINDOW =
  65,536`, `a < W` marks added ahead of the position per pass. K3 (unit `:637`, window 16, ledger
  40, `a = 6`, bound 5): the same count at 12 and 48 objects. The window is lowered in the inline
  unit test, which drives the same pass function (`run`).
- **Reads per pass:** 3 keyed reads and one clock reading; at most `W` ledger entries (unit
  `:2408`); every `mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:` record once; each segmented
  root's `seg:` range plus the resolver's one root re-read; each segmented obligation's group
  once per obligation naming it; one keyed read per drop that loses its commit. P3 (file `:3841`)
  counts in a step whose other legs' reads the wrapper tells apart.
- **Writes per pass:** one begin commit (a lap's first pass only), the drop batches, one position
  or marker commit. Each drop batch is inside `MAX_BATCH_OPS` and `MAX_BATCH_BYTES` (unit
  `:2937`, `:2976`).
- **Memory per pass:** O(W): each window mark, its evidence (≤ 4 records plus 2 staged namers),
  and index entries bounded per window position (P2, unit `:941`, `:992`, `:1059`, `:2779`).
- **Names per pass:** 16 (`NAMED_PER_PASS`). **Metric events per pass:** at most 8, one per
  cause, each carrying its full count; plus one per dropped mark.

## What the change does (whole patch; unchanged from iteration 7)

1. **New module `crates/custodian/src/orphan_identity.rs`** (2,039 lines with docs).
   - **Records**, both under `custodian:`, so no reference-set scan or ledger walk reads them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`:180`), value
       `fence=<N|none> certified_at=<T>`, exact decode. Writer: a certifying pass. Replaced only
       by a later certification; never deleted.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:192`), value
       `fence=<N|none> lap=<incarnation> clean=<yes|no> after=<head|d:c:i>`. Writer: the pass.
       Deleted at a lap's end (certified or not).
   - **Gate** `gate_open` (`:496`): open only when the marker decodes, names the current fence
     generation, and `now >= certified_at + grace`.
   - **Pass** `run` (`:575`): fence → marker → lap record (resume, or begin with a commit) → one
     window → one reading of each class in GC's order → verdicts → drops → one position or
     marker commit.
   - **Verdicts** `Judged::verdict` (`:947`), drops (`:1736`, `:1758`), diagnostics (`:1889`).
2. **GC gate** in `crates/custodian/src/gc.rs`: read once per pass (`:443`); a closed gate holds
   `reclaiming` marks (`:711`) and stamped marks past grace (`:730`) through `gate_hold`
   (`:792`, skip reason `orphan-identity-unproven`). The expired-lease arm is not gated and
   carries `// deferred: #1085` (`:774`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`: the cleanup runs on the
   reconstruction arm after the retirement leg, whatever `reap()` answered (`:217`); its error
   joins last (`:224`); never on the no-fleet arm.
4. `crates/custodian/src/lib.rs:27`: `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42`: `async-trait` and `bytes` move from dev-dependencies to
   dependencies. `Cargo.lock` is unchanged.
6. **Docs**: `docs/design/architecture/06-runtime-view.md:92`, one paragraph.

## Where each leg lives

`crates/custodian/tests/orphan_identity_cleanup.rs`, 62 `#[tokio::test]` legs (60 in iteration
7). It compiles against the base API: records by key bytes, verdicts through the audit seam,
counters through the base's `DurabilityTelemetry`. **New** marks this iteration's legs. Every
other line number moved only because lines were inserted above it.

| Leg | Line(s) |
|---|---|
| G1 | `:1269` |
| G2 | `:1335`, `:1343` |
| G3, G4 | `:1353`, `:1399` |
| D1, D2, D3 | `:1434`, `:1474`, `:1525`; a fault inside a committed map's read `:1563` |
| J1 | `:1603` |
| J2 | `:1654`, `:1662` |
| J3a, J3b/c | `:1672`, `:1708` |
| J4 | `:1748`; obligation side with J5 `:1810`; staged side, untrusted placement `:1916` |
| J5 | `:1975`, `:2028`; iteration-2 cycle `:2135` |
| J5a | `:2115`, `:2123` |
| J6 | `:2162`, `:2185`, `:2221`, `:2253`; committed whole-chunk namer `:2326` |
| J6a | same upload `:2392`; another upload (**new**) `:2580`, `:2617` |
| J7, J8 | `:2659`, `:2675` |
| R1, R1+R3 | `:2708`, `:2778`; `:2734` |
| R3 segment records | `:2906`, `:2912` |
| R2 | publish `:3011`, `:3027`; supersede `:3133`, `:3143`; part commit `:3302` |
| K1 (10 fixtures) | `:3347`–`:3534`; the session key `:3470` |
| K4 | audit events `:3602`; exported counters `:3686` |
| P1, P3 | `:3784`, `:3841` |
| T1 | `:3964` |
| T2 | `:4016`, `:4077`, `:4182` |
| W1, W2 | `:4275`, `:4335` |

Unit tests, `crates/custodian/src/orphan_identity/tests.rs` (43, was 42). **New:** `:2679`.
Carried: codecs (`:135`, `:179`, `:283`), W1 (`:342`), the gate (`:403`), K2 (`:501`), K3
(`:637`), K4 (`:695`, `:761`), P2 (`:941`, `:992`, `:1059`, `:2779`), T2 (`:1274`, `:1329`), the
incarnation (`:1393`), the clock (`:1432`), W2 (`:1465`), early-window blocks (`:1558`, `:1629`),
damage-only rules (`:1691`, `:1791`, `:1873`, `:1934`, `:1994`, `:2145`, `:2201`, `:2239`,
`:2298`, `:2354`), the marker (`:2033`, `:2104`), paging (`:2408`, `:2436`, `:2490`),
own-obligation rules (`:2541`, `:2597`), drop batches (`:2829`–`:3031`), the read-through store
(`:3084`).

## Existing tests touched

The same files and the same edits as iterations 6 and 7; this iteration changed none of them.
Each gets a valid marker by fixture (certified at 0, no restore generation), so the gate is open
from `grace` on. No assertion is weakened. Files:
`crates/custodian/tests/{gc,gc_delete_backstop,gc_telemetry,reconstruction,
segmented_map_reconstruction,segmented_map_repoint,gc_ledger_walk,gc_mark_sweep,staged_repair,
gc_reclaim_intent,staged_protection}.rs`, `crates/server/tests/custodian_gc.rs`,
`multipart_retirement_{drain,marks}.rs`, `multipart_session_terminal.rs`, `restore_reconcile.rs`
(runs the real cleanup after the restore), `crates/dst/tests/custodian.rs` (`open_the_gate`,
`:163`).

## Verification

- **Full gate, the project's runner:** `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree)
  under a timeout: `xtask ci: all checks passed`, exit 0. Log:
  `$PDCA_SCRATCH/pdca-builder-1083-logs/ci-v8.log`.
  - 242 test binaries report `ok`, none `FAILED`.
  - `tests/orphan_identity_cleanup.rs`: 62 passed. `wyrd-custodian` lib: 125 passed.
  - DST tier: `crates/dst/tests/custodian.rs` 56 passed, 1 ignored (the existing known-gap row).
  - `typos`, `lint_docs: OK`, the docs render check, `cargo fmt --all -- --check`, `cargo clippy`
    (workspace and `wyrd-dst`), `cargo-machete` clean, `cargo deny` with `advisories ok` on both
    legs, and the statics gate: `no DST-reachable shared mutable global state (ADR-0035)`.
- **The gate ran on the tree `patch.diff` was cut from.** The staged diff's SHA-256 taken when
  the gate started (`ci-v8.start.sha`), taken again when it finished (`ci-v8.end.sha`), and
  `patch.diff`'s are the same (`6157ba8e…2e5b`), and the worktree had no unstaged change at the
  end (`ci-v8.exit`). Every break-it run and the base-red run ended before the gate started;
  each restored what it changed, checked by hash or `cmp`.
- **Base red** (the shape of the C4-verify gate): in the worktree I reverse-applied the patch for
  every file but the named test, so the tree was `be363db` plus only
  `crates/custodian/tests/orphan_identity_cleanup.rs`, and ran `cargo test -p wyrd-custodian
  --test orphan_identity_cleanup` under a timeout. It compiles; **61 of 62 legs fail** (`running
  62 tests`, `1 passed; 61 failed`). Log: `…/pdca-builder-1083-logs/base-red-v8.log`.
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

All re-run on this tree. A script applies one change at a time, runs the tests under a timeout,
restores the file and checks it byte for byte. Every row is a failed test of a build that
compiled.

**This iteration's gap** (`$PDCA_SCRATCH/pdca-builder-1083-v8/mutants.py`, `mutants.jsonl`). Each
break ran all 43 unit tests and all 62 file legs.

| Break of `orphan_identity.rs` | Unit tests failed | File legs failed |
|---|---|---|
| M1 `owes`: no upload check (`:1663-1665` removed) — **the reviewer's mutant** | 1 (the new one) | 2 (the new ones) |
| M2 `owes`: check skipped for part records | 1 | 2 |
| M3 `owes`: check skipped for residue entries | 1 | 1 |
| M4 `owes`: check skipped under `parts: all` | 1 | 1 |
| M5 `owes`: check skipped under a part set | 1 | 2 |
| M6 `owes`: check skipped under a session-only payload | 1 | 1 |
| M7 `owes`: check inverted | 3 | 4 |
| M8 `own_obligation`: only the first staged namer checked (`:1534`) | 1 | 2 |
| M9 `own_obligation`: only the last staged namer checked | 1 | 2 |
| M10 `verdict`: an unowed staged record does not block (`:974` removed) | 1 | 4 |

Under M1 only the three new tests fail; the 42 older unit tests and the 60 older legs pass. That
is the finding reproduced, and now closed. M3, M4 and M6 fail only because the residue and
`all` cases exist; the single case the carry-forward asks for would not have caught them.

**The brief's list** (`…/pdca-builder-1083-v8/brief-reds.py`, the same script as iteration 7;
results `brief-reds.jsonl`): 34 mutations, 40 runs, **40 red**. The brief's nineteen:

| Brief's mutation → leg | Result (filter: passed / failed) |
|---|---|
| gate read as open with no marker → G1 | `g1_`: 0 / 1, `(0, FragmentId { chunk: 1000, index: 0 }) was reclaimed` |
| cleanup only when `reap()` answers true → D1 | `d1_`: 0 / 1, `the lap judged the ledger: []` |
| cleanup run on the no-fleet arm → D2 | `d2_`: 0 / 1 |
| a staged-named stale mark dropped → J3 | `j3`: 0 / 2 |
| a whole-chunk namer allowed to drop → J4 | `j4_`: 1 / 2 |
| a `reclaiming` mark under a committed reference not blocking → J5 | 0 / 1 |
| gate opened on the marker alone, no grace → J5a | `j5a_`: 0 / 2, `finished at 10015000, certified 10015000` |
| the "another obligation" block removed → J6 | `j6_`: 2 / 3 |
| exemption widened to every staged record of the same upload → J6a | `j6a_`: 2 / 1 |
| a drop without the judged records' bytes → R1/R3 | `r1`: 2 / 1 |
| committed maps read before the staged class → R2 | `r2_`: 3 / 2 |
| marker written after an unreadable record → K1 | `k1_`: 1 / 9 |
| committed maps read without the resolver's extents check → K1 bounds | 0 / 1 |
| a class read more than once → K3/P3 | `p3_`: 0 / 1, `inode:400 handed out 2 times`; K3 unit 0 / 1, `no marker within 5 passes over 12 objects` |
| any `orphan:`-prefixed position accepted → W1 | `w1_`: 0 / 1 |
| resume position not advancing past a malformed key → W2 | unit `w2_`: 0 / 1 |
| marker read without its generation → T1 | `t1_`: 0 / 1 |
| marker commit not pinned to the fence bytes → T2 | 0 / 1, `no marker for the old generation` |
| a committed drop allowed over a staged namer → J3b | `j3b`: 0 / 1 |

Notes on three rows:
- **J6a, 2 / 1.** That mutation widens the exemption inside one upload and leaves the upload
  check alone, so this iteration's two new legs rightly pass under it;
  `j6a_the_own_obligation_exemption_is_exact` fails. The new legs have their own breaks (M1–M9).
- **K1, 1 / 9.** The fence-record leg passes under that mutation because a pass that cannot
  decode the fence returns before the `clean` flag is computed. It has its own mutation in
  iteration 7's sweep, which it fails.
- **K3/P3.** In this design a pass judges one window, so "one class reading per window rather
  than per pass" is not a small edit. The stand-ins are a class read twice in a pass (P3) and a
  pass that judges a quarter of its window (K3). K3's "same count at two namespace sizes" has no
  mutation of its own; that is carried from iteration 7, not new evidence.

The other 15 mutations of that script are the earlier iterations' defects (memory bounds, the
lap incarnation, the clock, the counters' naming cap) and are all red in the same file.

**Not re-run:** iteration 7's 73 hand-written breaks (72 red, one unreachable defensive arm at
`:1400`). The production file is byte-identical and no existing test was changed or removed, so
those results stand, but they are iteration 7's evidence, not this iteration's.

## Refute my own test

- **(a) Genuine red?** Yes.
  - **Base.** With every other file reverted to `be363db` and only the named test file kept, it
    compiles and 61 of 62 legs fail. The gate legs fail on a reclaimed fragment, the live gap.
    The two new legs fail there too (no cleanup exists, so nothing blocks or names a record).
  - **Previous attempt's gap.** With the upload check removed (M1), the new unit test and both
    new file legs fail, and nothing else does. I ran it: `mutants.jsonl`, first row.
  - **The brief's mutations:** 40 of 40 runs red, on this tree.
- **(b) Production path?** Yes.
  - The unit test calls the production `Reading` readers, `Judged::verdict` and `run` over real
    redb. Nothing is re-implemented; the test never calls `owes` itself.
  - The file legs drive `reconcile_step` with the deployed contexts and one `ManualClock`.
    Sessions are made by the production `create_session`; the publish and supersede in the first
    leg are the production `complete_upload`.
  - The staged records, the obligation and the marks are planted through the real store, in the
    codecs' own spelling (each is decoded by the production decoder before it is stored).
- **(c) Fixture includes the fault?** Yes.
  - The other upload's record is in the store and names the marked position: the unit test
    asserts the position kept **both** records, and the legs assert the audit names the other
    upload's record for that exact mark.
  - The exempt path is in the same fixture, so the test cannot pass by blocking everything: the
    position only the own upload names must not block, and the own record must never be named.
  - Removing the other upload's record makes the same store certify, so no other block was
    hiding behind it.

## Not done / for the human

- **`deferred-findings.json` is untouched and unread.** The carry-forward says its items need
  human judgement and are not build work. Iteration 7's notes recorded two of them as being about
  how this patch behaves. Production code is unchanged, so both still apply:
  - A reaper refusal still keeps the marker from being written whenever a stale mark is named by
    a staged record, because the drain that retires those records runs only when the reaper does.
    That is at odds with two sentences at `docs/design/architecture/06-runtime-view.md:92` ("a
    refused budget profile pauses multipart retirement and nothing else"; "clears without a
    human once the drain retires that part record") and with
    `crates/custodian/src/reconciliation.rs:203-207`. Whether to change the rule or the wording
    is a design call.
  - The existing GC suites plant a marker by fixture; they do not earn it through the cleanup.
- **The docs paragraph says each blocking record "is named to the operator".** With more than 16
  in a pass, the rest are counted, not named. Unchanged since iteration 4; no review has raised
  it; I left it.
- **T4 Contribution, prior-art search:** unchanged (no earlier or rejected attempt found in the
  real repository; the item is the human's to close).
- **`review-rejected.md` re-anchored, text unchanged.** A script finds each anchor by its text;
  only line numbers in the two test files moved (and the "iteration 8" header line). No line was
  added or removed. The previous file is saved at
  `$PDCA_SCRATCH/pdca-builder-1083-v8/review-rejected.before`.
- **No seeded DST for the cleanup** (#660, declined by the brief), and **the expired-lease arm is
  unchanged** (#1085, declined by the brief). Both carry in-code `deferred:` markers.
- **Drops still do not require the fence bytes** (unchanged since iteration 4): a drop needs the
  judged records' exact bytes and the lap record.
- **No NEEDS-HUMAN external dependency.** Nothing the build or the tests needed was missing.
- **Commit-readiness.** Format, lint, typos and the docs lint are steps of the gate that passed.
  The commit itself needs `--signoff` (the target's DCO check), which is the publisher's step.
  The worktree's index holds the patch staged (`git add -A`); nothing is committed or pushed.
- **Scratch left for the harness to reclaim.** `$PDCA_SCRATCH/pdca-builder-1083-v8/` (the two
  break-it scripts and their results, the re-anchor script, a copy of the staged diff; no build
  caches, under 1 MB) and `$PDCA_SCRATCH/pdca-builder-1083-logs/` (`ci-v8.log`,
  `base-red-v8.log`, the hash and exit files). I removed nothing: the filesystem rule says the
  harness reclaims its own roots, and these are the logs this file cites.
