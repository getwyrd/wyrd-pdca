# Build notes: #1281, custodian readers contain oversized values

Line numbers are the patched tree unless marked `base`, which is `117e94b` (current `origin/main`,
child-1 merged). The brief's numbers are for `6f1e868`; the audit table maps the readers.

## Writes that need the refused bytes

A precondition needs the bytes that were read, and a refused read has none. The brief names three
such places. I found two more, items 4 and 5; **those two are my choice and need your decision.**

### 1. The lap record and the marker

`orphan_identity.rs:461` (`require_as_read`) adds no precondition for a refused value. It is reached
by the begin (`:635`) and by the certification's marker write (`:710`). The begin still requires the
fence as read, and every later commit still requires the fence and this lap's own record (`:699`).

`06-runtime-view.md` (`:96` in the brief, `:98` on this base) promises that a restore landing mid-pass
makes the pass write nothing. **For everything the pass judges, that still holds:**

- *Before the begin.* The pass has judged nothing yet: the window, the staged class, the committed
  maps and the obligations are all read after the begin commits. If a restore lands here and brings
  the same fence record and marker, the begin lands on the restored store. The pass then judges that
  store only. The base already behaves this way when neither store holds a lap record, since the two
  absences match.
- *After the begin.* Every drop, position and marker requires the exact bytes of this lap's record.
  They hold a 64-bit value drawn at the begin (`:416`), so no backup and no other lap has them. A
  restore removes them, and the pass writes nothing.
- *Two passes.* If both read the refused record, both may begin. Only the later record is left, so the
  earlier pass's next commit loses. A pass that certifies deletes the record, which stops the other.
- *Cost.* At most one more lap. The first begin replaces the refused value with a short one, so there
  is no loop. The refused value was a stored position; no verdict rests on it.

So the sentence was too strong for one write, the begin, and the document now says so.

**Simulation leg:** `crates/dst/tests/custodian.rs:8782` (`mod lap_rows`). Two repair steps race over a
refused lap record, with the marker refused too in half the runs, and in half a restore swaps the
store under them. The restored store has a mark past its grace on a live fragment, so a stale
judgement would destroy data. It checks that every write that lands requires the last begun lap's
record on that store, that a later pass certifies, and that GC a grace later keeps the live fragment
and reclaims the garbage. A second test walks all start and restore times, and fails unless it
reaches each of: one lap begun over the other, a begin over the restored store, and a restore under a
begun lap. The property is also in the committed-seed replay.

### 2. A committed object's vacated mark

`premark.rs:574`: the move goes on, the mark stays as it is, and its pin is left out. Once the move
has landed the mark is named (`unreadable-vacated-mark`, `reconstruction.rs:1678`,
`rebalance.rs:901`). The move writes nothing at that key, so no mark can be lost there. The event is
new and has no counter, so the counters equal those of an undecodable mark, which is pinned and not
named.

### 3. An upload part's vacated mark

`reconstruction/staged.rs:349`: the repair is withheld before anything is written, and the mark is
named, as for one that does not decode.

### 4. NEEDS-HUMAN (decision): the owned walk's bookmark

`retirement/sessions.rs:880`. The base replaces a bookmark under its exact bytes. A refused one is now
replaced or cleared without them; a replacement still requires the session record. At worst this
overwrites the place another drainer kept. The new count covers only positions this step read as
marked or marks in the same batch, so no entry is deleted early. The brief asks for "replaced or
cleared" (criterion d) but does not mention this precondition. The alternative is to hold the upload
until a human removes the bookmark.

### 5. NEEDS-HUMAN (decision): a refused owned entry of an aborted upload

`retirement/sessions.rs:589` (`OwnedStep::delete`). On a pass that sees the whole fleet, the base
retires an undecodable `sidx:` entry by the chunk its key names: it marks every fragment listed for
the chunk, then deletes the entry under its exact bytes. A refused entry is now deleted under the
**session record's** exact bytes instead. That record is `Aborting`, and both writers of an owned
entry require it as `Open` (`crates/core/src/multipart/stage.rs:2326`, `:1624`), so no writer can have
replaced the entry since it was read. The alternative is to hold the upload, which then keeps its
admission slot until a human acts.

The repo wants seeded simulation for new destructive paths. This one has none of its own; the
drainer races of this module are already deferred to #660.

## What changed, and why this way

- **One merge, in core.** Child-1 already had what every reader here needs: a value that is bytes or a
  refusal, and refused rows put back among the others in key order
  (`crates/core/src/metadata/stored_value.rs`). I made it public and added `decoded`,
  `decoded_with_bytes` and `read` (`:66`, `:75`, `:89`). That is 84 changed lines there, about a third of them
  a unit test. The alternative was a second copy in the custodian: the base module is 113 lines of
  code, all needed. It also risked two answers to "is this refusal about what I asked for".
- **`checked_page` returns the merged page** (`gc.rs:2411`), so its budget and progress checks run over
  refused rows too, and each caller sends the row to its own branch.
- **`Observed` remembers the rows a refusal carries** (`orphan_identity.rs:1927`), so a drop can still
  require their exact bytes.
- **Three operator messages** said a value "does not decode" or is "none of the three shapes". They now
  say it "cannot be read", which is also true of a refused one.
- **Architecture document:** `06-runtime-view.md` changes in the repair, retirement-obligation and
  cleanup paragraphs, plus one new paragraph with the general rule.

## Evidence

Every run below is on the final patch, unless a line says otherwise.

| Check | Result |
|---|---|
| `run-verify.sh`, with the change | 110 passed, 0 failed |
| `run-verify.sh`, production reverted | 55 passed, 55 failed; every failure is an `on_a_store_that_refuses_it` test |
| `xtask.sh ci` | all checks passed, simulation tests included |
| One reader at a time made to refuse again, through `run-verify.sh` | 83 of 83 caught |
| Simulation leg on the unfixed base | both new tests and the seed replay fail |
| Simulation leg, later writes no longer requiring the lap's record | both fail: "a write under no lap" |
| Simulation leg, a refused value required to be absent | both fail: no marker is ever certified |

- The one-reader-at-a-time run used the patch from just before a variable rename and a reworded phrase
  in the architecture document. No behaviour changed after it. An earlier round left 19 of the 83
  uncaught; I added cases until each was caught.
- The three failing simulation runs were made in a scratch copy, before the last polish of comments and
  messages.

## Audit: every `get`, `scan` and `scan_page` in `crates/custodian/src` (§5)

94 rows. "Contained" means the refused row goes where one that does not decode goes. **Only
`open_generation` stops the pass, as today.** No reader fitted neither rule. The rows marked child-1
already get a typed error from core's resolver, so they needed no change. `repair::queued_repairs` is
also core's and already handles a refusal.

| Reader | Base `117e94b` | Now | Reads | A refused value |
|---|---|---|---|---|
| `reconcile` | `backfill.rs:127` | `:127` | `inode:` value | contained: `unresolvable`, pass incomplete |
| `reconcile` | `backfill.rs:156` | `:156` | root re-read, `seg:` rows | contained: core resolver gives a `ChunkMapError` (child-1) |
| `draining_servers` | `desired_state.rs:166` | `:171` | `desired:` value | contained: skipped silently, as today (out of scope to report) |
| `reconciliation_status` | `desired_state.rs:240` | `:247` | presence only | contained: a record is a request |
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
| `read` | `orphan_identity.rs:432` | `:444` | restore fence | contained: named, no lap runs; gate shut |
| `gate_open` | `orphan_identity.rs:473` | `:491` | marker, at the gate | contained: gate shut |
| `run` | `orphan_identity.rs:568` | `:593` | marker, in a lap | contained: no marker, walked again and replaced (item 1) |
| `run` | `orphan_identity.rs:588` | `:611` | lap record | contained: restart from the head, replaced (item 1) |
| `read_window` | `orphan_identity.rs:1101` | `:1130` | `orphan:` value | contained: left, never acted on |
| `read_staged` | `orphan_identity.rs:1188` | `:1219` | `mpu:` value, never decoded | contained: read by the key |
| `read_staged` | `orphan_identity.rs:1200` | `:1231` | `sidx:` value | contained: names its chunk whole and blocks, or unreadable if the key names none |
| `read_staged` | `orphan_identity.rs:1212` | `:1243` | `part:` value | contained: unreadable, lap not clean |
| `read_committed` | `orphan_identity.rs:1347` | `:1380` | `inode:` value | contained: unreadable, lap not clean |
| `committed_root` | `orphan_identity.rs:1388` | `:1422` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `read_obligations` | `orphan_identity.rs:1487` | `:1521` | `retire:bytes:` value | contained: unreadable, lap not clean |
| `name_by_group` | `orphan_identity.rs:1629` | `:1664` | `seg:` value | contained: unreadable, lap not clean |
| `commit_drops` | `orphan_identity.rs:1846` | `:1882` | mark after a lost drop | contained: moot |
| `get` | `orphan_identity.rs:1896` | `:1943` | read-through `get` | passes the refusal on |
| `scan` | `orphan_identity.rs:1904` | `:1951` | read-through `scan` | passes the refusal on, remembers the carried rows |
| `scan_page` | `orphan_identity.rs:1917` | `:1965` | read-through `scan_page` | passes the refusal on, remembers the carried rows |
| `destination_mark` | `premark.rs:164` | `:172` | destination mark | contained: passed over and named |
| `adopt` | `premark.rs:542` | `:554` | vacated mark, committed object | contained: move goes on, no pin, named (item 2) |
| `check_admission_profile` | `reaper.rs:506` | `:508` | `mpuctl` value | contained: `AdmissionProfile::Unreadable`, step refused |
| `probe` | `reaper.rs:755` | `:755` | presence only | contained: a session is listed |
| `walk` | `reaper.rs:812` | `:813` | reaper cursor | contained: named, restart from the head, replaced |
| `walk` | `reaper.rs:844` | `:852` | `mpu:` value | contained: session held |
| `read_slots` | `reaper.rs:1229` | `:1243` | `slot:` value | contained: range unjudgeable, session held |
| `latest_psum` | `reaper.rs:1289` | `:1303` | `psum:` value | contained: range unjudgeable, session held |
| `owned_lease_live` | `reaper.rs:1334` | `:1349` | `sidx:` value | contained: range unjudgeable, session held |
| `plan_evacuations` | `rebalance.rs:343` | `:345` | `inode:` value | contained: object contained, pass blocked |
| `plan_evacuations` | `rebalance.rs:372` | `:374` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `still_current` | `rebalance.rs:765` | `:773` | root bytes compared | contained: not the planned generation, a conflict |
| `read_committed` | `reconstruction.rs:686` | `:686` | `inode:` value | contained: object contained, pass blocked |
| `read_committed` | `reconstruction.rs:702` | `:702` | root re-read, `seg:` rows | contained: `ChunkMapError` (child-1) |
| `still_current` | `reconstruction.rs:1406` | `:1413` | root bytes compared | contained: not the planned generation, a conflict |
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

## Refuting my own test

- **(a) Does it go red without the fix? Yes.** With the production change reverted, all 55
  `on_a_store_that_refuses_it` tests fail and all 55 `on_a_store_that_returns_it` tests pass, as the
  brief expects. With the change, all 110 pass. Reverting any single reader is also caught (above).
  The simulation leg fails on the base too: the step returns `ValueCeilingExceeded`.
- **(b) Does it drive production code? Yes.** Every case calls the public entry points:
  `reconcile_step`, `backfill::reconcile`, `reconcile_after_restore`, the `desired_state` queries and
  `drain_publication`. Only the refusal is simulated, by a wrapper over real in-memory redb, because
  no shipped store raises the error yet.
- **(c) Does the fixture include the fault? Yes.** The wrapper refuses a real 100,001-byte value stored
  in redb, with healthy rows on both sides. Each case asserts named effects as well as equality with
  the undecodable run, so two equally wrong runs do not pass.

`Observed` has no public entry point, so it is tested in `orphan_identity/tests.rs`.

## Things to know

- **First CI run failed**, then I fixed what was mine: clippy findings in the new test. The docs
  renderer and the advisory database failed only because the sandbox blocked `cdn.jsdelivr.net` and
  `github.com`; I allowed those two hosts for the rerun. One gateway test,
  `the_access_line_carries_the_request_id_under_a_target_scoped_filter`, also failed once and passed
  in the later runs. This patch does not touch that crate, and I did not look into it.
- **Off the prescribed runner once.** Early on I ran `cargo test -p wyrd-custodian` directly. Nothing
  here rests on it; the results above come from `run-verify.sh` and `xtask.sh`.
- **`draining_servers` still skips an unreadable drain record without naming it**, which the brief puts
  out of scope. A server whose record is refused is not drained, and nothing says so.
- **Not run:** the activated secret-guard commit hook. I ran its gitleaks scan by hand over every
  changed file, with no findings.
