# Build notes: #1281, custodian readers contain oversized values (iteration 2)

This is round 1's patch with its confirmed bug and its test gap fixed. Line numbers are the patched
tree unless marked `base`, which is `00e8c93` (current `origin/main`; it changes nothing under
`crates/custodian` or `crates/core` since round 1's base).

## Writes that need the refused bytes

A precondition needs the bytes that were read, and a refused read has none. The brief names three such
places (1 to 3). Round 1 found two more (4 and 5), and the sign-off said the rest of round 1 holds.

### 1. The lap record and the marker (unchanged from round 1)

`orphan_identity.rs:463` (`require_as_read`) adds no precondition for a refused value. The begin and the
certification's marker write (`:712`) reach it. The begin still requires the fence as read, and every
later commit still requires the fence and this lap's own record (`:701`).

`06-runtime-view.md` promises that a restore landing mid-pass makes the pass write nothing. **For
everything the pass judges, that still holds:**

- *Before the begin* the pass has judged nothing: every record it judges by is read after the begin
  commits. If a restore with the same fence record and marker lands here, the begin lands on the
  restored store and the pass judges that store only. The base already does this when neither store
  holds a lap record, since two absences match.
- *After the begin* every drop, position and marker requires this lap's exact bytes, which hold a 64-bit
  value drawn at the begin (`:418`). No backup and no other lap has them.
- *Two passes* that both read the refused record may both begin. Only the later record is left, so the
  earlier pass's next commit loses.
- *Cost:* at most one more lap. The begin replaces the refused value with a short one, so there is no
  loop.

The document's sentence was too strong for one write, the begin, and now says so. The simulation leg is
`mod lap_rows`, `crates/dst/tests/custodian.rs:8782`.

### 2. A committed object's vacated mark (**fixed in this round**)

The move still goes on, and a refused mark is never overwritten. What round 1 missed: another writer can
replace or clear that mark between the move's read and its commit. The position then stopped being named
under an old stamp, or none, so GC could delete the vacated fragment early or never.

Now, once the move has landed, `settle` (`premark.rs:641`) reads each such mark again:

| The mark now | What the move does |
|---|---|
| readable, not `reclaiming` | re-stamps it, requiring its exact bytes |
| absent | writes one, requiring it to be absent |
| `reclaiming`, or does not decode | leaves it |
| still refused | leaves it and names it (`unreadable-vacated-mark`) |

- **One condition beyond your suggestion.** The second write also requires the record that places the
  chunk to be as the move left it. Without that, a second mover that took the fragment back to the same
  server in between would leave a **mark on a live position**, the defect #1084 fixed. If the record
  changed, `settle` reads it and stops if it names the position again, and otherwise goes on.
- **A lost write is tried again, 8 times at most.** After that, or on a store fault, or if the record
  cannot be read, the mark is named under a new action, `unsettled-vacated-mark`. A fault also fails the
  pass, as any other does. Neither event has a counter, so counters still equal an undecodable mark's.
- **A gap remains, and the code and the document now say so** (`premark.rs:107-112`): the two commits are
  not one. A pass that ends between them leaves what the other writer left. A GC pass that reads the
  placement and then the old mark between them can still delete the fragment early. Each needs a refused
  mark that someone replaces or clears during one move.
- **Alternative not taken:** record a `retire:bytes:` obligation in the move's own commit, which would
  close the gap. The drain holds an obligation whose mark it cannot read, so one refused mark would keep
  every later pass from certifying, and keep expired-lease garbage, until a human acted. That is the
  waiting state the brief's §4 rules out.

### 3. An upload part's vacated mark (unchanged)

`reconstruction/staged.rs:349`: the repair is withheld before anything is written, and the mark is named,
as for one that does not decode.

### 4. The owned walk's bookmark (unchanged)

`retirement/sessions.rs:880`: a refused bookmark is replaced or cleared without its bytes; a replacement
still requires the session record. At worst this overwrites the place another drainer kept. The new count
covers only positions this step read as marked, or marks in the same batch.

### 5. A refused owned entry of an aborted upload (**now tested**)

`retirement/sessions.rs:588`: the entry is deleted under the session record's exact bytes instead of its
own. Nothing tested that guard. `an_unread_owned_entry_outlives_a_session_that_changed` now puts the
session record back to `Open` just before the delete: the entry survives, and the test fails with
`self.pins_session = true` removed.

One cost I left alone: the session leg does not re-read a session record after such a loss, so it spends
the rest of that pass's 16 steps on it. The next pass reads the record afresh. This needs a session to
leave `Aborting`, which no code does; only a restore or a human could. Wider seeded coverage of this walk
stays with #660.

## What else changed in this round

- `desired_state.rs:173`: the `// deferred: #1303` marker. Behaviour is unchanged.
- `06-runtime-view.md`: the repair paragraph describes the second write and its gap, and the cleanup
  paragraph its condition.
- `reconstruction.rs` and `rebalance.rs` claimed a crash at any point leaves only collectable garbage.
  Both now name the exception. Line citations in `orphan_identity.rs` were brought up to date.

## New tests

| Where | What it shows |
|---|---|
| `oversized_value_readers.rs:1662` | mark replaced or cleared just before the move commits, both movers: the fragment is there 1 ms inside its grace and gone 1 ms past it |
| `:1697` | a mark that became `reclaiming` or undecodable is left byte for byte |
| `:1723` | another writer lands before the second write too: mark changed, fragment moved back, elsewhere, object superseded or deleted, record unreadable |
| `:1772` | the 8 tries, the naming, and a failing store |
| `:2668` | the refused owned entry (item 5) |
| `move_destination_marks.rs:1633`, `:1669` | the first and third of these for a **segmented** object as well |
| `crates/dst/tests/custodian.rs:9141` (`mod vacated_rows`) | seeded: the change lands anywhere in the pass, with or without a second mover taking the fragment back. A second test walks every start time and fails unless each kind of interleaving is reached. Also in the committed-seed replay |

The simulation does not run GC between the two commits, because the documented gap would then be a
legitimate outcome.

## Evidence

Project runners: `engine/scripts/run-verify.sh` (V) and `engine/xtask.sh` (X).

| Check | Runner | Result |
|---|---|---|
| New test file, with the change | V, on the shipped `patch.diff` | 117 passed, 0 failed |
| Same, production code reverted | V, same run | 57 passed, **60 failed** |
| `cargo xtask ci`, simulation included | X, on the final tree | all checks passed |
| 14 deliberately broken versions of this round's code | V, on the final code | all 14 caught |
| Simulation, round 1's `adopt` put back | X `dst` | 3 fail: sweep, coverage walk, seed replay |
| Simulation, production reverted to base | X `dst` | 5 fail: those three and both lap-record tests |
| Simulation, second write not requiring the placement record | X `dst` | 2 fail: sweep and coverage walk |
| `cargo fmt --all --check` | | clean |

The 14 broken versions include the two you asked about: round 1's `adopt` fails 4 tests, and removing
`self.pins_session = true` fails exactly one. The other twelve drop or change one condition of `settle`
or its reporting.

**Limits of this evidence**

- Run against round 1's code, my first simulation sweep passed; only its coverage walk failed. The
  check was too weak and I tightened it. The first row for the simulation above is from after that; the
  other two are from before, and I did not repeat them.
- The first `xtask dst` run failed because the coverage walk never reached one interleaving. I changed
  the schedule in the test, not the production code.
- Round 1 made each reader refuse again in turn (83 of 83 caught). I did not repeat that. The base and
  the readers it covered have not changed since, apart from `adopt`.
- Outside the project's runner I used `cargo check`, `cargo test --no-run`, and one time-limited run of
  `move_destination_marks` (59 passed). `xtask ci` runs that file too.
- The repo's commit hook scans for secrets. I ran `gitleaks` by hand over every changed file and it found
  nothing, but I did not run the hook itself, as nothing was committed.
- I could not open round 1's reviews or gate results: access was denied. I worked from the brief's
  carry-forward.

## Refuting my own test

- **(a) Does it fail without the fix? Yes.** 60 of 117 fail with production reverted. The 57 that pass
  are the same cases on a store that returns the oversized value, which the base already handles.
  Against round 1's code 4 fail, and the session guard's test fails with that one line removed.
- **(b) Does it drive the production code? Yes.** The tests call the custodian's public entry points over
  the real in-memory redb store. Only the refusal is simulated: a wrapper returns the real
  `ValueCeilingExceeded` for any value over 100,000 bytes, as redb has no such limit.
- **(c) Does the fixture include the fault? Yes.** The refused row really holds 100,001 bytes, and healthy
  rows stand beside it. The racing writers are real commits to the same store.

Not covered: no run used a real FoundationDB or TiKV store. No shipped store raises this error yet, so
nothing real could have shown it.

## For you to know at sign-off

1. **The gap between the move and its second write** (item 2) is the one safety limit left. It is
   documented rather than closed.
2. **`draining_servers` still skips a refused record silently**, as the carry-forward asks (#1303).
3. **Size:** about 95 KB of production lines added and removed, under the 150 KB you allowed.

## Choices kept from round 1

- **One merge, in core.** Child-1 already had a value that is either bytes or a refusal, and put refused
  rows back among the others in key order (`crates/core/src/metadata/stored_value.rs`). I made it public
  and added three small accessors: 84 changed lines, about a third of them a unit test. A second copy in
  the custodian would have been 113 lines, and could have given two answers to the same question.
- **`checked_page` returns the merged page** (`gc.rs:2416`), so its budget and progress checks run over
  refused rows too.
- **`Observed` remembers the rows a refusal carries** (`orphan_identity.rs:1953`, `:1967`), so a drop can
  still require their exact bytes.
- **Three operator messages** now say a value "cannot be read", which is true of both kinds.

## Audit: every `get`, `scan` and `scan_page` in `crates/custodian/src` (§5)

96 rows. "Contained" means the refused row goes where one that does not decode goes. **Only
`open_generation` stops the pass, as today.** No reader fitted neither rule. Rows marked child-1 already
get a typed error from core's resolver. `repair::queued_repairs` is core's and already handles a refusal.

"Base" line numbers are the same at `117e94b` and `00e8c93`.

| Reader | Base | Now | Reads | A refused value |
|---|---|---|---|---|
| `reconcile` | `backfill.rs:127` | `:127` | `inode:` value | contained: `unresolvable`, pass incomplete |
| `reconcile` | `backfill.rs:156` | `:156` | root re-read, `seg:` rows | contained: core resolver gives a `ChunkMapError` (child-1) |
| `draining_servers` | `desired_state.rs:166` | `:171` | `desired:` value | contained: skipped silently, as today (out of scope to report) |
| `reconciliation_status` | `desired_state.rs:240` | `:248` | presence only | contained: a record is a request |
| `retirement_draining` | `gc.rs:964` | `:966` | obligation presence | contained: protects |
| `commit_sweep` | `gc.rs:1205` | `:1207` | mark after a lost sweep | contained: "mark-changed" |
| `settle_unknown_sweep` | `gc.rs:1264` | `:1266` | mark after an unknown sweep | contained: "mark-changed", disproves nothing |
| `referenced_fragments` | `gc.rs:1432` | `:1434` | `inode:` value | contained: `unresolvable`, nothing reclaimed or certified |
| `referenced_fragments` | `gc.rs:1469` | `:1472` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `staged_fragments_observing` | `gc.rs:1778` | `:1790` | `mpu:` value, never decoded | contained: its ranges are read by the key |
| `staged_committed_parts` | `gc.rs:1877` | `:1890` | `mpu:` value, never decoded | contained: its parts are read by the key |
| `walk_staged_range` | `gc.rs:1949` | `:1963` | `sidx:` / `part:` value | contained: owned entry holds its chunk whole; part, or an entry whose key names no chunk, makes the class incomplete |
| `staged_page` | `gc.rs:1967` | `:1981` | (shared page) | hands the refused row to its caller |
| `revoke_expired_leases` | `gc.rs:2097` | `:2111` | `pending:` value | contained: classified and skipped, lease not revoked |
| `retirement_owed` | `gc.rs:2141` | `:2156` | presence only | contained: an obligation is owed |
| `read` | `gc.rs:2196` | `:2213` | GC cursor | contained: named, restart from the head, replaced |
| `read` | `gc.rs:2225` | `:2241` | `orphan:` value | contained: `ReadMark::Unreadable` |
| `ledger_page` | `gc.rs:2357` | `:2382` | (shared page) | hands the refused row to its caller |
| `checked_page` | `gc.rs:2380` | `:2416` | (shared page) | merges refused rows in key order; budget and progress checks run on the merged page |
| `marked_among` | `gc.rs:2430` | `:2467` | key only | contained: counts as marked |
| `read` | `orphan_identity.rs:432` | `:446` | restore fence | contained: named, no lap runs; gate shut |
| `gate_open` | `orphan_identity.rs:473` | `:493` | marker, at the gate | contained: gate shut |
| `run` | `orphan_identity.rs:568` | `:595` | marker, in a lap | contained: no marker, walked again and replaced (item 1) |
| `run` | `orphan_identity.rs:588` | `:613` | lap record | contained: restart from the head, replaced (item 1) |
| `read_window` | `orphan_identity.rs:1101` | `:1132` | `orphan:` value | contained: left, never acted on |
| `read_staged` | `orphan_identity.rs:1188` | `:1221` | `mpu:` value, never decoded | contained: read by the key |
| `read_staged` | `orphan_identity.rs:1200` | `:1233` | `sidx:` value | contained: names its chunk whole and blocks, or unreadable if the key names none |
| `read_staged` | `orphan_identity.rs:1212` | `:1245` | `part:` value | contained: unreadable, lap not clean |
| `read_committed` | `orphan_identity.rs:1347` | `:1382` | `inode:` value | contained: unreadable, lap not clean |
| `committed_root` | `orphan_identity.rs:1388` | `:1424` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `read_obligations` | `orphan_identity.rs:1487` | `:1523` | `retire:bytes:` value | contained: unreadable, lap not clean |
| `name_by_group` | `orphan_identity.rs:1629` | `:1666` | `seg:` value | contained: unreadable, lap not clean |
| `commit_drops` | `orphan_identity.rs:1846` | `:1884` | mark after a lost drop | contained: moot |
| `get` | `orphan_identity.rs:1896` | `:1945` | read-through `get` | passes the refusal on |
| `scan` | `orphan_identity.rs:1904` | `:1953` | read-through `scan` | passes the refusal on, remembers the carried rows |
| `scan_page` | `orphan_identity.rs:1917` | `:1967` | read-through `scan_page` | passes the refusal on, remembers the carried rows |
| `destination_mark` | `premark.rs:164` | `:191` | destination mark | contained: passed over and named |
| `adopt` | `premark.rs:542` | `:573` | vacated mark, committed object | contained: move goes on without that pin, then settled (item 2) |
| `settle` | new | `premark.rs:655` | the same mark, once the move has landed | contained: left and named |
| `settle` | new | `premark.rs:672` | record that places the chunk, after a lost write | contained: writes nothing, named `unsettled-vacated-mark` |
| `check_admission_profile` | `reaper.rs:506` | `:508` | `mpuctl` value | contained: `AdmissionProfile::Unreadable`, step refused |
| `probe` | `reaper.rs:755` | `:755` | presence only | contained: a session is listed |
| `walk` | `reaper.rs:812` | `:813` | reaper cursor | contained: named, restart from the head, replaced |
| `walk` | `reaper.rs:844` | `:852` | `mpu:` value | contained: session held |
| `read_slots` | `reaper.rs:1229` | `:1243` | `slot:` value | contained: range unjudgeable, session held |
| `latest_psum` | `reaper.rs:1289` | `:1303` | `psum:` value | contained: range unjudgeable, session held |
| `owned_lease_live` | `reaper.rs:1334` | `:1349` | `sidx:` value | contained: range unjudgeable, session held |
| `plan_evacuations` | `rebalance.rs:343` | `:345` | `inode:` value | contained: object contained, pass blocked |
| `plan_evacuations` | `rebalance.rs:372` | `:374` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `still_current` | `rebalance.rs:765` | `:775` | root bytes compared | contained: not the planned generation, a conflict |
| `read_committed` | `reconstruction.rs:686` | `:686` | `inode:` value | contained: object contained, pass blocked |
| `read_committed` | `reconstruction.rs:702` | `:702` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `still_current` | `reconstruction.rs:1406` | `:1414` | root bytes compared | contained: not the planned generation, a conflict |
| `assess` | `reconstruction/staged.rs:342` | `:347` | vacated mark, upload part | contained: repair withheld and named (item 3) |
| `candidate` | `reconstruction/staged.rs:446` | `:456` | presence only | contained: the server is passed over |
| `open_generation` | `restore.rs:985` | `:986` | restore fence | **stops as today**: no next generation, nothing written |
| `fence_open_sessions` | `restore.rs:1086` | `:1094` | `mpu:` value | contained: session unsettled and named |
| `fence_session` | `restore.rs:1135` | `:1143` | session after a lost fence | contained: `ChangedUnderPass` |
| `fence_session` | `restore.rs:1140` | `:1149` | presence only | contained: `ObligationKeyTaken` |
| `recheck_fenced` | `restore.rs:1245` | `:1261` | `retire:records:` value | contained: segment fault `Undecodable` |
| `recheck_fenced` | `restore.rs:1246` | `:1262` | presence only | contained: segments with no deleter |
| `check_attempt` | `restore.rs:1275` | `:1289` | `seg:` value, first page | contained: segment fault `Undecodable` |
| `check_attempt` | `restore.rs:1291` | `:1305` | `seg:` value, later pages | contained: segment fault `Undecodable` |
| `part_chunks` | `restore.rs:1319` | `:1332` | `part:` value | contained: holds no chunk, so its segments are named |
| `committed_chunks` | `restore.rs:1466` | `:1482` | `inode:` value | contained: `unresolvable`, nothing marked |
| `committed_chunks` | `restore.rs:1485` | `:1501` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `pending_chunks` | `restore.rs:1667` | `:1683` | `pending:` value | contained: named, and its chunk held |
| `drain_publication` | `retirement.rs:789` | `:790` | `retire:` value, by page | contained: obligation held |
| `drain_publication` | `retirement.rs:817` | `:815` | `retire:` value, by key | contained: obligation held |
| `walk_ledger` | `retirement.rs:875` | `:873` | either ledger cursor | contained: named, restart from the head, replaced |
| `walk_ledger` | `retirement.rs:905` | `:908` | `retire:` value | contained: obligation held |
| `visit` | `retirement.rs:1045` | `:1049` | obligation after a lost step | contained: obligation held |
| `seg_step` | `retirement.rs:1280` | `:1284` | `seg:` key only | contained: deleted by key |
| `seg_step` | `retirement.rs:1293` | `:1297` | presence only | contained: a segment follows |
| `seg_step` | `retirement.rs:1312` | `:1316` | presence only | contained: a segment is below the cursor |
| `owned_residue` | `retirement/marks.rs:246` | `:246` | presence only | contained: residue is owed |
| `owned_residue` | `retirement/marks.rs:250` | `:250` | `mpu:` value | contained: not known to be walked, obligation held |
| `segments_drained` | `retirement/marks.rs:276` | `:278` | `retire:records:` value | contained: may owe segments, so the drain waits |
| `read_arm` | `retirement/marks.rs:301` | `:302` | `orphan:` value | contained: `Arm::Unreadable`, held |
| `part` | `retirement/marks.rs:526` | `:529` | `mpu:` value | contained: not known to be aborting, part held |
| `parts_set` | `retirement/marks.rs:734` | `:736` | `part:` value | contained: held on the record |
| `parts_all` | `retirement/marks.rs:752` | `:754` | `part:` value | contained: held on the record |
| `segments` | `retirement/marks.rs:1012` | `:1015` | `seg:` value | contained: held on the record |
| `reconcile` | `retirement/sessions.rs:280` | `:285` | `mpu:` value | contained: session held |
| `walk_step` | `retirement/sessions.rs:614` | `:629` | owned-walk position | contained: named, restart from the head, cleared |
| `walk_step` | `retirement/sessions.rs:621` | `:640` | `sidx:` value | contained: retired by chunk id on a whole fleet, else held |
| `walk_step` | `retirement/sessions.rs:625` | `:644` | `sidx:` value, from the head | contained: as above |
| `walk_step` | `retirement/sessions.rs:647` | `:666` | owned-walk bookmark | contained: named, read as absent, replaced (item 4) |
| `walk_step` | `retirement/sessions.rs:872` | `:903` | presence only | contained: an entry follows |
| `terminal` | `retirement/sessions.rs:950` | `:981` | presence only | contained: obligations first |
| `terminal` | `retirement/sessions.rs:956` | `:987` | `slot:` key only | contained: deleted by key |
| `terminal` | `retirement/sessions.rs:975` | `:1006` | presence only | contained: group adopted, its marker kept |
| `terminal` | `retirement/sessions.rs:976` | `:1007` | `mpuctl` value | contained: session held on the ledger |
| `ledger_unusable` | `retirement/sessions.rs:1031` | `:1063` | session, ledger unusable | contained: judged again, held |
| `settle` | `retirement/sessions.rs:1059` | `:1091` | session, after a slot batch | contained: judged again, held |
| `settle` | `retirement/sessions.rs:1067` | `:1099` | session, after a lost delete | contained: judged again, held |
