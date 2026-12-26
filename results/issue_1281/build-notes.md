# Build notes: #1281, custodian readers contain oversized values (iteration 3)

This is round 2's patch with the three confirmed bugs fixed. Everything else in it is unchanged. Line
numbers are the patched tree unless marked `base`, which is `00e8c93` (`origin/main`).

## Writes that need the refused bytes

A precondition needs the bytes that were read, and a refused read has none. The brief names three such
places (1 to 3). Round 1 found two more (4 and 5).

### 1. The lap record and the marker (unchanged)

`orphan_identity.rs:463` (`require_as_read`) adds no precondition for a refused value. The begin (`:639`)
and the certification's marker write (`:712`) reach it. The begin still requires the fence as read, and
every later commit still requires the fence and this lap's own record (`:702`).

`06-runtime-view.md` promises that a restore landing mid-pass makes the pass write nothing. **For
everything the pass judges, that still holds:**

- *Before the begin* the pass has judged nothing: every record it judges by is read after the begin
  commits. If a restore with the same fence record and marker lands here, the begin lands on the
  restored store and the pass judges that store only. The base already does this when neither store
  holds a lap record, since two absences match.
- *After the begin* every drop, position and marker requires this lap's exact bytes, which hold a 64-bit
  value drawn at the begin. No backup and no other lap has them.
- *Two passes* that both read the refused record may both begin. Only the later record is left, so the
  earlier pass's next commit loses.
- *Cost:* at most one more lap. The begin replaces the refused value with a short one, so there is no
  loop.

The simulation leg is `mod lap_rows`, `crates/dst/tests/custodian.rs:8782`.

### 2. A committed object's vacated mark (**two bugs fixed this round**)

The move goes on, and a refused mark is never overwritten. Once the move has landed, `settle`
(`premark.rs:653`) reads each such mark again:

| The mark now | What the move does |
|---|---|
| older than the move | re-stamps it, requiring its exact bytes |
| **as young as the move, or younger** | **leaves it (new)** |
| absent | writes one, requiring it to be absent |
| `reclaiming`, or does not decode | leaves it |
| still refused | leaves it and names it (`unreadable-vacated-mark`) |

Each write also requires the record that places the chunk not to name the position again. If that
record cannot be read, **or its placement of this chunk is malformed (new)**, nothing is written and the
mark is named `unsettled-vacated-mark`.

- **Malformed placement** (`premark.rs:725`, `names`): it now uses `checked_fragments`, as ADR-0040
  decision 4 requires. Only the moved chunk's own placement counts; another chunk's damage does not stop
  the write. The only other use of the
  liberal reading in the custodian (`gc.rs:1715`) checks the placement first.
- **Another move's pre-mark** (`premark.rs:671`): the comparison is with the instant the move itself was
  stamped, not with the clock when `settle` runs. A second mover's pre-mark usually falls between the
  two, so comparing with the later one would still overwrite it. A test covers that difference.
- **What is left:** if the second mover's clock runs behind, its pre-mark can look older and is replaced.
  That mover then loses its commit and publishes nothing, and the fragment keeps a fresh mark. No data is
  at risk.

### 3. An upload part's vacated mark (unchanged)

`reconstruction/staged.rs:349`: the repair is withheld before anything is written, and the mark is named,
as for one that does not decode.

### 4. The owned walk's bookmark (unchanged)

`retirement/sessions.rs:883`: a refused bookmark is replaced or cleared without its bytes; a replacement
still requires the session record. At worst this overwrites the place another drainer kept.

### 5. A refused owned entry of an aborted upload (marker added)

`retirement/sessions.rs:588`: the entry is deleted under the session record's exact bytes instead of its
own. The `// deferred: #660` marker for seeded coverage is now at the site (`:599`).

## The third bug: a missed reader in the reaper

`lost_any` (`reaper.rs:1582`, base `:1562`) asks core's `lost` why a fence failed. If the session record
had become refused, `lost` returned the store's error, and the reaper held the upload as a store fault.
It now counts the upload as moved, as it does for a record that does not decode. The match is on the
session's own key, so any other error still passes through. Core is not touched.

**Other reads that go through a core helper.** I listed every `await` in the custodian's production code.
Four core helpers read the store for it, and `lost` was the only one that let a refusal through:

| Helper | Callers | A refused value |
|---|---|---|
| `abort::lost` | reaper | was the store's error; **fixed** |
| `resolve_chunk_map` | five `inode:` walks and the cleanup lap | already a `ChunkMapError` (child-1) |
| `repoint_chunk` | both movers, three calls | already a `ChunkMapError` (child-1); a test now covers a move's own read |
| `queued_repairs` | reconstruction | already reads keys only (child-1) |

The audit below left out `lost`, `repoint_chunk` and `queued_repairs` in round 2. They are in it now.

## New tests

| Where | What it shows |
|---|---|
| `oversized_value_readers.rs:1813` | `[2,3,1]` cut to `[2,3]` and `[2,1,3]` cut to `[2]`: nothing written, mark named. Flat root and `seg:` record, mark cleared or stale, both movers |
| `:1869` | a pre-mark as young as the move, or younger, survives byte for byte, whether the move reads it first or loses to it, and also when the clock moved on in between. One a millisecond older is re-stamped. GC then keeps the fragment for its grace and reclaims it after |
| `:2368` | the reaper case, through `same_as_undecodable`, on both stores |
| `:2069` | a segment damaged between the pass's listing and the move's own read, on both stores |
| `crates/dst/tests/custodian.rs:9143` (`mod vacated_rows`) | seeded: once the second mover's pre-mark lands, it is still there byte for byte when that mover places the fragment, and the placement always lands. The coverage walk now fails unless some run has the first mover read that pre-mark |

## Evidence

Project runners: `engine/scripts/run-verify.sh` (V) and `engine/xtask.sh` (X).

| Check | Runner | Result |
|---|---|---|
| New test file, with the change | V, on the shipped `patch.diff` | 123 passed, 0 failed |
| Same, production code reverted | V, same run | 60 passed, **63 failed** |
| This round's tests on round 2's code | V | 3 failed, one per bug, each with the symptom you reported |
| `cargo xtask ci`, simulation included | X, on the final tree | all checks passed |
| 17 deliberately broken versions of `settle`, `lost_any` and the entry guard | V | 16 caught, 1 harmless (below) |
| Simulation with the pre-mark fix removed | X `dst` | 3 fail: sweep, coverage walk, seed replay |
| `cargo fmt --all --check` | | clean |

**Limits of this evidence**

- The harmless version treats an unreadable placement record as gone. Its write then requires the record
  to be absent, which it is not, so it loses all 8 tries and ends in the same place with another message.
  A version that would really write over such a record is caught.
- The segment test (`:2069`) passes on the base too, because child-1 already handles that read. It guards
  the audit's claim; it is not evidence of a fix.
- Rounds 1 and 2 broke more of the code on purpose (83 readers, 14 versions). I repeated only the ones
  that touch what I changed.
- For the V runs I pointed the runner at a clone in the scratch area, as the sandbox cannot write its
  usual worktree.
- The repo's commit hook scans for secrets. I ran `gitleaks` by hand over every changed file and it found
  nothing, but I did not run the hook itself, as nothing was committed.

## Refuting my own test

- **(a) Does it fail without the fix? Yes.** 63 of 123 fail with production reverted. Of the 60 that pass,
  59 are the same cases on a store that returns the oversized value, which the base already handles, and
  one is the segment test above.
  Each of this round's three fixes has a test that fails without it.
- **(b) Does it drive the production code? Yes.** The tests call the custodian's public entry points over
  the real in-memory redb store. Only the refusal is simulated: a wrapper returns the real
  `ValueCeilingExceeded` for any value over 100,000 bytes, as redb has no such limit.
- **(c) Does the fixture include the fault? Yes.** The refused row really holds 100,001 bytes, and healthy
  rows stand beside it. The racing writers are real commits to the same store.

Not covered: no run used a real FoundationDB or TiKV store. No shipped store raises this error yet.

## For you to know at sign-off

1. **Open, by your decision: the gap between the move and its second write** (`premark.rs:117-122`). The
   two commits are not one. A pass that ends between them leaves what the other writer left, and a GC pass
   that reads the placement and then the old mark between them can delete the vacated fragment early. It
   takes a refused mark that someone replaces or clears during one move. Closing it needs a durable
   record. The code and `06-runtime-view.md` say so. **It has no tracking issue yet**, so there is no
   `deferred:` marker, and a reviewer may raise it again.
2. **`draining_servers` still skips a refused record silently** (`desired_state.rs:173`, #1303).
3. **Size:** about 102 KB of production lines added and removed, under the 150 KB you allowed.

## Choices kept from rounds 1 and 2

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

101 rows; the last five reach the store through a core helper. "Contained" means the refused row goes
where one that does not decode goes. **Only `open_generation` stops the pass, as today.** No reader fitted
neither rule. Rows marked child-1 already get a typed error from core.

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
| `destination_mark` | `premark.rs:164` | `:201` | destination mark | contained: passed over and named |
| `adopt` | `premark.rs:542` | `:583` | vacated mark, committed object | contained: move goes on without that pin, then settled (item 2) |
| `settle` | new | `premark.rs:668` | the same mark, once the move has landed | contained: left and named |
| `settle` | new | `premark.rs:687` | record that places the chunk, after a lost write | contained: writes nothing, named `unsettled-vacated-mark`; so does a malformed placement |
| `check_admission_profile` | `reaper.rs:506` | `:509` | `mpuctl` value | contained: `AdmissionProfile::Unreadable`, step refused |
| `probe` | `reaper.rs:755` | `:756` | presence only | contained: a session is listed |
| `walk` | `reaper.rs:812` | `:814` | reaper cursor | contained: named, restart from the head, replaced |
| `walk` | `reaper.rs:844` | `:853` | `mpu:` value | contained: session held |
| `read_slots` | `reaper.rs:1229` | `:1244` | `slot:` value | contained: range unjudgeable, session held |
| `latest_psum` | `reaper.rs:1289` | `:1304` | `psum:` value | contained: range unjudgeable, session held |
| `owned_lease_live` | `reaper.rs:1334` | `:1350` | `sidx:` value | contained: range unjudgeable, session held |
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
| `walk_step` | `retirement/sessions.rs:614` | `:632` | owned-walk position | contained: named, restart from the head, cleared |
| `walk_step` | `retirement/sessions.rs:621` | `:643` | `sidx:` value | contained: retired by chunk id on a whole fleet, else held |
| `walk_step` | `retirement/sessions.rs:625` | `:647` | `sidx:` value, from the head | contained: as above |
| `walk_step` | `retirement/sessions.rs:647` | `:669` | owned-walk bookmark | contained: named, read as absent, replaced (item 4) |
| `walk_step` | `retirement/sessions.rs:872` | `:906` | presence only | contained: an entry follows |
| `terminal` | `retirement/sessions.rs:950` | `:984` | presence only | contained: obligations first |
| `terminal` | `retirement/sessions.rs:956` | `:990` | `slot:` key only | contained: deleted by key |
| `terminal` | `retirement/sessions.rs:975` | `:1009` | presence only | contained: group adopted, its marker kept |
| `terminal` | `retirement/sessions.rs:976` | `:1010` | `mpuctl` value | contained: session held on the ledger |
| `ledger_unusable` | `retirement/sessions.rs:1031` | `:1066` | session, ledger unusable | contained: judged again, held |
| `settle` | `retirement/sessions.rs:1059` | `:1094` | session, after a slot batch | contained: judged again, held |
| `settle` | `retirement/sessions.rs:1067` | `:1102` | session, after a lost delete | contained: judged again, held |
| `fence`, through core's `lost` | `reaper.rs:1571` | `:1591` | session after a lost fence | contained: it moved, so the fence is lost and nothing is held (**fixed this round**) |
| `evacuate_chunk`, through `repoint_chunk` | `rebalance.rs:623` | `:625` | `seg:` record, re-read by the move | contained: core gives a `ChunkMapError` (child-1), the object is contained |
| `confirm_refusal`, through `repoint_chunk` | `rebalance.rs:734` | `:744` | the same record again | contained: a `ChunkMapError`, a conflict |
| `repair_chunk`, through `repoint_chunk` | `reconstruction.rs:1283` | `:1283` | `seg:` record, re-read by the move | contained: a `ChunkMapError`, the object is contained |
| `reconcile`, through `queued_repairs` | `reconstruction.rs:236` | `:236` | `repair:` key only | contained: the repair is queued (child-1) |
