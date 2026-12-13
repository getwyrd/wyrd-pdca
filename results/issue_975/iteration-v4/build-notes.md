# Build notes — issue 975 / post-deadline-publication-owner (iteration 4)

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
`6a34d54`; `git fetch origin main` at build time still gives `6a34d549…`, so this is the PR's real
base). Every `path:line` below is on that commit, or on the patched tree where it says "patched".

No production code changes. Three files: proposal 0016, the §11 risk register, one test leg.
Iteration 3's patch was the starting point (it re-applied cleanly on `6a34d54`).

## For the human first

### 1. Check keeps reading the wrong base (fourth round of the same citation finding)

The `gc.rs` "+40 lines" finding is a harness problem, not a patch problem. Iteration 3's own
check-review says so: its snapshot "identifies its base as `01d4403…`", and applying
`c95d507`'s `gc.rs` hunk to that snapshot "reproduces its exact upstream blob" — "not a C4 failure
or a reason to repeat the previous citation finding". `01d4403` is the **parent** of the base;
`c95d507` (#1220, merged as `6a34d54`) added 40 lines to `gc.rs` above line 302. Re-checked today:

```
/home/eddie/wyrd/wyrd.pdca-wt-l0  6a34d54  Some("event-may-await-write") at gc.rs:1087
/home/eddie/wyrd/wyrd             6a34d54  …:1087
/home/eddie/wyrd/wyrd-verify      01d4403  …:1047
/home/eddie/wyrd/wyrd.pdca-wt     01d4403  …:1047
```

So on the PR's base `gc.rs:1084-1087` **is** the `event-may-await-write` arm, `:1077-1083` the
`draining-retirement` arm, `:1002-1039` the sweep's rules, `:1063-1090` its arms, `:1012-1028`
the drained-retirement trade, `:805-813` the `within-grace` check. I re-read each with `sed -n` on
`6a34d54` and kept them; re-citing to `01d4403` would make them wrong on `main`. Every `gc.rs`
citation past line 302 also names its arm (`event-may-await-write`, `draining-retirement`,
`within-grace`) or function (`Sweep::sweep_fragment_less_marks`), so `grep` finds the code on
either revision. Worth filing upstream (eduralph/pdca-harness): Check's `$PDCA_TARGET` must be
built from the brief's base. Until then, expect the adversary to raise this a fifth time.

### 2. The deferred line-drift finding (0016 grows by 134 lines)

0016 is cited by line from outside: `grep -o '0016:[0-9]\+'` over `crates docs engine xtask`
(excluding 0016 itself) finds 1,256 citations on the base. This patch adds 207 and removes 73
lines in 0016, so citations past patched `:873` move by up to 134 lines (iteration 3 was +112;
this round's residual (3) and the in-place paragraph add 22). Some of those cite the very
passages #975 corrects (e.g. `gc.rs:1017` cites `0016:1406-1408`, "nothing else would ever delete
one", which this patch moves to about `:1485`). They are in production files, which the brief puts
out of scope. The deferral stands as the reviewer filed it: re-point them in a follow-up
(comment-only edits) or accept the drift. I did not restructure 0016 to hold line numbers. Moving
the #975 account to an appendix would keep most in-place edits line-neutral, but it would split
decision 5 rule 1's argument from its residuals, against the brief's "keep 0016's own voice and
structure".

### 3. #1225's body names two leaks; 0016 now names a third

Round 3 found a third late-landing leak (residual (3), below). 0016 gives it to #1225 because
#1225's chosen direction ("reclaim an unreferenced, unmarked fragment once that deadline plus the
orphan grace has passed") closes it as written. #1225's body lists only two cases, though. Text
the human can add to #1225 (I did not edit the issue):

> 3. **A fragment rebuilt in place that lands after its position's mark was swept.** A repair
> that rebuilds a fragment on the server its record already names (the staged re-place on a
> committed `part:`, `crates/custodian/src/reconstruction/staged.rs:17-19`; the committed repair,
> `crate::premark`) writes under no mark of its own. If its publication straddles its deadline
> long enough, it lands after GC swept a mark written there later (a teardown's drained
> retirement mark, `gc.rs:1077-1083`, the trade at `gc.rs:1012-1028`; or a legacy mark), with
> no mark and no record. Proposal 0016 records it as decision 5 rule 1's residual (3) (#975).

## Round-3 findings, one by one

1. **"So every mark this protocol writes has a deleter whether or not its position is ever
   written" (old `0016:1406-1408`).** Fixed (patched `0016:1485-1490`). It now reads "as
   designed", with an inline note: as landed, two kinds of mark have no deleter. The first is the
   owned-staging walk's marks over positions no fragment reaches (residual (1), #1225). The
   second is a mover's pre-mark whose write never landed (deferred: #825). Source for the second:
   `crates/custodian/src/premark.rs:111-116` ("a pre-mark whose write never landed stays in the
   `orphan:` ledger … #825's") and `gc.rs:296-298`.

2. **"No late landing is possible there, since a `part:` record commits only after every write of
   its chunk was answered `Ok`."** The finding is correct; I checked the adversary's case against
   the code:
   - The staged re-place rebuilds a missing fragment of a committed part **in place**. Its pre-mark
     batch pins `mpu == Open@E` and the part record, deletes any mark at that position and writes
     none (`crates/custodian/src/reconstruction/staged.rs:17-19`, code `:558-575`). The write
     then goes out with deadline `stamp + W_write`.
   - An Abort fences the session. The teardown's drain marks the part's positions under the
     session token `s:<id>:<E>` (`crates/core/src/multipart/keys.rs:722-726`) and deletes the
     `part:` record. Once the obligation is gone, the `draining-retirement` arm stops keeping the
     mark (`gc.rs:1077-1083`), and the sweep deletes it past `D` on an empty listing.
   - A publication that straddles its deadline by more than `W_repoint + δ_clock` lands after
     that, with no mark and no record. `gc.rs:1012-1028` names exactly this trade ("such an
     in-place repair's … lands after the sweep and leaves its fragment unmarked, which GC keeps").
   - The absolute is removed. The 4.2 #975 paragraph (patched `0016:1424-1469`) now has its own
     sub-paragraph, "A fragment rebuilt in place is the writer none of these arms covers"
     (`:1447-1454`). It says a mark written over an in-place position after the write was
     authorized can be swept before the write lands. A landing in time behind a mark stamped
     before the repair's batch is #1100's (`gc.rs:277-285`, `staged.rs:49-54`). A publication
     that straddles its deadline past the sweep is #1225's. The `part:`-record sentence now says
     the client's writes all answered `Ok`, but a staged re-place's in-place rebuild can still be
     in flight (`:1464-1469`).
   - **The #1100 attribution was wrong, as the adversary suspected.** #1100 (read with
     `gh issue view 1100`) is an in-place write that lands **in time** behind an unreference
     whose legacy mark was stamped **before** the repair's batch. The straddling write behind a
     mark stamped **after** the batch is the post-deadline publication class, which is #1225's.
     Iteration 3 had pinned all in-place cases on #1100 in three places: the 4.2 drain bullet
     ("The in-place repair's case is #1100's"), invariant (2) (patched `:873-880`) and decision 4
     rule 2 (`:1133-1141`). All three now split the case: #1100 when it lands in time, #1225 when
     its publication straddles.
   - It is now **residual (3)** of decision 5 rule 1 (patched `0016:1690-1697`). It also covers
     a competing move's legacy mark on the vacated in-place position (the adoption at
     `staged.rs:648-677` writes a legacy mark there, which the sweep's legacy arm deletes). The
     headline sites name it: invariant (2) (`:873-880`), decision 4 rule 2 (`:1133-1141`),
     invariant (3) (`:2378-2382`), the risk row, X87, X91 and the `gc.rs` file-change bullet.
     Decision 5's own invariant (2) (`:1889-1894`) is scoped to "the residue of a failed
     **in-flight** part", and residual (3) is a committed part's fragment, so that sentence says
     so and points to decision 2's statement of (2) instead of listing it.
   - The retention bullet's last sentence (`:1650-1653`) said "no write of a multipart attempt
     can still be unsettled under such a mark". It now says a client's part attempt cannot, but
     a staged re-place's in-place rebuild can. "A compensated attempt adds no third" is now "adds
     no fourth" (`:1698`). The adversary confirmed its argument holds for client attempts
     (`stage.rs:2104-2106`), and I did not change it.
   - The "written meaning authorized" qualifier (`:1382-1384`) no longer says the straddle case
     is only "under a drained retirement's mark". It now says "a mark written over its position
     after the authorization", which covers both the drained and the legacy case.

3. **`gc.rs` citations.** Not changed. See "For the human first" §1.

Deferred findings (in `deferred-findings.json`, not build work): the first two were the
plan-review findings the brief already absorbed (residual (2) broadened; the extra sites listed).
The other two are §1 and §2 above.

## Other change this round

- The test leg now advances the clock by the file's own `LATE_WRITE` constant (stated at
  `multipart_session_terminal.rs:148`, used by E3 at `:1769`) instead of importing
  `LATE_WRITE_DEADLINE_MILLIS`. This was the adversary's "two names for one value" note. The
  import line is back to its base form, so the test file's diff is the module-doc lines and the
  new leg only.
- F3 (the summary table, patched `0016:2963`): its evidence cell said abort-race residue is
  "reclaimed within `W_session`". It now adds "(a fragment landing after the teardown aside —
  decision 5 rule 1's residuals, storage leaks owned by #1225, #975)". This is a single table
  line, so no other line moves.

## What changed, by file (patched line numbers)

1. `docs/design/proposals/draft/0016-multipart-commit-protocol.md`
   - `:873-880` invariant (2): exception naming the residuals and the committed in-place case,
     split #1225 / #1100.
   - `:1133-1141` decision 4 rule 2: the same split; residuals (2) and (3).
   - `:1363-1373` `W_repoint` sizing "accepted, not landed"; "as designed" note on the pause.
   - `:1382-1384` "written meaning authorized" qualifier.
   - `:1387-1388`, `:1397-1401`, `:1417-1422` inline "as landed" qualifiers on the sweep.
   - `:1424-1469` the #975 paragraph: per-kind sweep behaviour with arm names and citations; the
     in-place sub-paragraph; the owned-staging walk's marks kept (residual (1)); the `part:`
     teardown marks swept, and residual (3).
   - `:1485-1490` "every mark has a deleter", qualified.
   - `:1560` `W_write` knob row; `:1561` `W_repoint` knob row.
   - `:1626-1700` decision 5 rule 1: coverage, retention, acceptance-not-effect, residuals
     (1)-(3), and the compensated-attempt argument.
   - `:1889-1894` decision 5 invariant (2); `:1903`, `:1913` failure rows.
   - `:2378-2382` invariant (3); `:2648-2649` clock rows.
   - `:2719` X49, `:2756` X87, `:2757` X88, `:2760` X91, `:2769` X100 (notes, history kept).
   - `:2831` file-change `gc.rs` bullet; `:2845-2853` `write.rs` bullet; `:2963` F3.
2. `docs/design/architecture/10-quality-risks-glossary.md:45`: one §11 row, owner #1225, now
   naming the in-place case too.
3. `crates/custodian/tests/multipart_session_terminal.rs`: module doc `:50-52`; new leg
   `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
   `:1779-1837`.

## The test leg

Peer callsites: `retire_by_chunk_id` (`multipart_session_terminal.rs:1679`), E2 (`:1753`) and
E3 (`:1765-1776`) for the clock advance and the kept/gone assertions; B(viii)
(`crates/custodian/tests/gc_mark_sweep.rs:1201-1208`) for the property it depends on.

`retire_by_chunk_id(Untrusted::Entry, 24, &[0,1,2,5], None)` retires the entry, marks the named
positions plus the landed ones, deletes the record, ends the session and runs the past-grace GC
pass. The leg then:
1. reads the raw mark bytes at the never-written named positions 3 and 4;
2. runs three GC passes, each advancing the clock by `LATE_WRITE + GRACE`, and asserts both marks
   are byte-identical;
3. **then** lands a fragment at position 3 and reads its mark back through the rig (`mark_at`);
4. asserts the mark carries an event that is not a retirement token;
5. runs `reclaim_past_grace` and asserts the late fragment is gone, while the committed object's
   fragments (an RS(2,1) chunk on servers 0-2) are kept.

The doc comment says the leg pins only the covered case. For residual (2) it points at E3 and
#1225.

## Red → green

Quick pass: `timeout 1800 cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_ e3_`
in the worktree. The gate runner `./engine/xtask.sh ci` has no single-test subcommand, so the
quick pass is `cargo test` under a `timeout`. The full gate ran once at the end (below). Logs are
under `$PDCA_SCRATCH/pdca-builder-975-work/` (`green-v4.log`, `red-v4.log`, `ci-v4.log`).

- **Green on base + patch:** 3 passed (E2, E3, the new leg).
- **Negation (the brief's demonstrated red):** I deleted the `event-may-await-write` arm
  (`gc.rs:1084-1087`, the `else if !mark.is_reclaiming() && mark.event().is_some()` branch). The
  new leg **FAILED**; E2 and E3 still passed:
  ```
  test e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... FAILED
  panicked at crates/custodian/tests/multipart_session_terminal.rs:1806:13:
  the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it,
  survives the setup's past-grace pass
  test result: FAILED. 2 passed; 1 failed
  ```
  This matches the doc comment: the setup's past-grace pass already runs past the late-write
  deadline, so the marks at 3 and 4 are swept there. I restored the file with
  `git checkout -- crates/custodian/src/gc.rs`; the patch has no `gc.rs` change.

## Refute-your-own-test

- **(a) Genuine red?** Yes. With the event arm removed, the leg fails at
  `multipart_session_terminal.rs:1806` (above). This slice has no production fix to revert, so
  this negation is the red the brief asks for.
- **(b) Production path?** Yes. The walk is the production reaper/retirement step, and GC is the
  production `reconcile_step` over a real `RedbMetadataStore`; marks are read back from that
  store. Only the D servers are the file's in-process double, and the late landing is a direct
  fleet insert, the same stand-in E2's `Late` wrapper uses.
- **(c) Fixture includes the fault?** Yes. The fragment lands after the walk, the record's
  deletion, the session's end, the setup's past-grace pass, and three more passes of
  `LATE_WRITE + GRACE` (about 363 s of clock). The never-written positions are in the fixture.
  The limit: no finite test proves "kept forever". A sweep with a timeout longer than about
  363 s would still pass.

The leg does not test residual (3). That is a documentation finding against today's code. A test
would need a straddling publication through the staged re-place and an Abort's drain. Pinning it
is #1225's work, where it becomes a red test for the fix.

## Acceptance grep (0016, patched)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`
finds 43 hit lines.

| Line | Hit | Verdict |
|---|---|---|
| 1360 | "`W_write` cannot cover it … bounds only the interval *after* authorization" | true as written: about a pause *before* authorization |
| 1363, 1365 | `W_repoint` sizing | fixed: "accepted strictly inside its evidence's grace (accepted, not landed …)" |
| 1366, 1369 | "as designed" note on the pause | fixed (new text): as landed, GC keeps a pre-mark however old |
| 1396, 1397 | "one older than the late-write deadline is deleted" | fixed: inline "as landed, not every such mark …" |
| 1407 | X96 rule: listing after `orphaned_at + W_repoint + W_write + δ_clock` | true as written: the observation condition `gc.rs` applies to the marks it does sweep; which marks it sweeps is stated at 1424-1469 |
| 1411, 1412, 1417 | the deadline is `W_repoint + W_write + δ_clock`; a pre-mark is legitimately fragment-less; "retains any fragment-less mark until …" | true as written for the deadline value (`LATE_WRITE_DEADLINE_MILLIS`, `gc.rs:303`); 1418-1420 carries "as designed … as landed, … kept however old" |
| 1424, 1425, 1427, 1428 | the #975 paragraph | fixed (new text) |
| 1476 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written: it states the cleanup's purpose; that it does not bound the walk's marks is stated at 1397-1401, 1458-1463 and 1485-1490 |
| 1560 | `W_write` knob row | fixed: acceptance, not effect; retention; residuals, #1225 |
| 1561 | `W_repoint` knob row | fixed: "as designed: as landed, GC keeps a fragment-less pre-mark …" |
| 1636 | position coverage, "the straggler's landing positions" | fixed: "for an entry that decodes with its placement intact" |
| 1642 | retention bullet | fixed |
| 1657, 1667, 1669, 1671, 1675 | deadline bullet | fixed; 1669 "can land arbitrarily late after it" is the corrected claim |
| 1682 | residual (1) | fixed (new text) |
| 1903 | late-fragment failure row | fixed: assertion (b) is the retention observable |
| 1913 | caller-side-only failure row | fixed |
| 2648 | clock table, orphan grace | fixed: "accepted strictly before"; landing note |
| 2649 | clock table, fragment-write deadline | fixed: "accepted"; acceptance-not-effect note |
| 2719 | X49 | fixed: property (2) marked superseded; property (1) qualified; note with retention, both residuals of its (in-flight) scenario, #1225 |
| 2756 | X87 | fixed: "in that placement"; what the sweep keys on; walk's marks kept → residual (1); drained-retirement trade → residual (3); #1225 |
| 2757 | X88 | fixed: "as designed" marker and #975 note |
| 2759 | X90 | true as written: names the cleanup's purpose |
| 2760 | X91 | fixed: which marks are kept, which swept, and the in-place landing after the drained sweep (#1225) |
| 2765 | X96 | true as written: a landing "still inside its authorized deadline" and the observation rule; it claims no bound on landing |
| 2769 | X100 | fixed: note |
| 2831 | file-change list, `gc.rs` sweep bullet | fixed: per-kind sweep; residual (3) |
| 2846, 2848, 2849, 2850 | file-change list, `write.rs` bullet | fixed: "bounded in acceptance … not in effect"; retention; #1225 |
| 3041 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written: a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after
its grace, or is bounded in effect by `W_write`. X49's old property (2) is marked superseded in
its own cell. No sentence says an event-carrying fragment-less mark is deleted on the deadline
without saying which kind.

I also ran a second grep for wording rejected in rounds 1-3 over all three files: `no late
landing is possible`, `Outside multipart`, `in-place repair's case is`, `only when no write can
still land`, `never sweeps`, `every structured, event-carrying`, `writer may still be
publishing`, `reaper's marks`, `reaper's teardown marks`. It returns nothing. The one `has a
deleter` hit is the qualified sentence at 1485. Round 3's miss came from a sentence with none of
the brief's grep words, so I also grepped for `deleter|has a reclaimer|needs a reclaimer|unevidenced|no
straggler|without bound|ledger` and read every hit in decisions 2, 4, 5, 6 and 7 and the F-table.
Only F3 (above) needed a note. The decision 7 and `seg:` lines ("never a new unbounded or
unevidenced namespace", patched 2417 and 2520) are about `retire:` namespaces and are true as
written.

## Ruled out / not done

- **Restructuring 0016 to stop line drift.** See §2 above.
- **Rewriting X49/X88/X100 outright.** The brief says to add notes and keep history. The inline
  "superseded" / "as designed" markers stop the old sentences reading as live claims.
- **Production rustdoc that repeats the old claims** (out of scope: no production change). These
  are worth a follow-up, or folding into #1225:
  - `gc.rs:200-201` (`W_WRITE_MILLIS`: lands within `W_write` or not at all);
  - `gc.rs:320-321` ("a fragment authorized before a fence lands within `W_WRITE_MILLIS`");
  - the module heading `gc.rs:59`;
  - `crates/custodian/src/retirement.rs:183` ("A `part:` record's chunk has no write in flight").
    The staged in-place rebuild makes this one false, as found this round.
  - `gc.rs:277-285`: its "one exception" (#1100) leaves out the straddling in-place write behind a
    mark stamped *after* the batch. 0016's in-place paragraph now names that case.
- **Old `0016:` line citations inside code comments** shift with this edit. They are in
  production files, so I left them (§2).

## Formatter and gate

- `cargo fmt --all -- --check`: clean. `typos` over the three touched files: clean.
- The target's commit hooks (`.pre-commit-config.yaml`: a machine-local-file guard and gitleaks):
  no machine-local file is touched; `gitleaks stdin` over `patch.diff`: "no leaks found".
- Full gate `./engine/xtask.sh ci` (= `cargo xtask ci`, with `PDCA_WORKTREE` pointing at the
  worktree, under `timeout 3300`) on the final tree: **exit 0, "xtask ci: all checks passed"**,
  with the new leg in it (`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark
  ... ok`). Log: `$PDCA_SCRATCH/pdca-builder-975-work/ci-v4.log`. `patch.diff` is `git diff` of
  that tree (`git apply --check -R` passes). The test file is also in the bundle at
  `crates/custodian/tests/multipart_session_terminal.rs` (and, as before, at the bundle root).

## Housekeeping

Scratch is under `$PDCA_SCRATCH/pdca-builder-975-work/` (CI and test logs). Per the harness
rules, I did not delete anything.
