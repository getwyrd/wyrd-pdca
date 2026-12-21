# Build notes — issue 975 / post-deadline-publication-owner (iteration 5)

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
`6a34d54`, which is `origin/main` in that checkout). Every `path:line` below is on that commit, or
on the patched tree where it says "patched".

No production code changes. Three files: proposal 0016, the §11 risk register, one test leg.
Iteration 4's patch was the starting point (it applied cleanly on `6a34d54`). This round changes
0016 only; the test leg and the risk row are byte-identical to iteration 4.

## For the human first

### 1. The `gc.rs` line-number finding is a base mismatch (fifth round)

Check's reviewers read a snapshot at `01d4403`. The brief's base, and the PR's, is `6a34d54`.
Between them is `c95d507` (#1220, "Let the reaper end multipart uploads stuck in Completing"),
which adds 40 lines to `gc.rs` above line 302. Re-checked this round with `git show`:

```
01d4403  Some("event-may-await-write") at gc.rs:1047   "draining-retirement" at :1043   "within-grace" at :772
6a34d54  Some("event-may-await-write") at gc.rs:1087   "draining-retirement" at :1083   "within-grace" at :812
```

So on the PR's base, `gc.rs:1084-1087` **is** the `event-may-await-write` arm, `:1077-1083` the
`draining-retirement` arm, `:1002-1039` the sweep's rules doc, `:1063-1090` its arms, `:1012-1028`
the doc bullet on the `draining-retirement` arm (the accepted late landing), and `:805-813` the
`within-grace` check. I re-read each with `sed -n` on `6a34d54`. Re-citing to `01d4403` would make
every one of them wrong on `main`, so I did not. Iteration 4's own adversary and reviewer reached
the same conclusion ("treat it as a base mismatch, not a builder slip … A fifth `[impl]` round
will not converge"; the reviewer: "a target-state caveat, not … a renewed citation-defect
finding"). The carry-forward still listed the code-review copy as `[impl]`.

What I changed so a reader on either tree can check the citations without trusting the line
numbers:
- 0016 now says which tree its #975 line numbers are on (patched `:1429-1430`): "Line citations in
  the #975 notes are to `main` at `6a34d54`; on another revision, the arm and function names given
  with the `gc.rs` ones find them."
- The four `gc.rs:1012-1028` citations had no name next to them. Each now reads "the sweep's doc
  on that arm" (patched `:1445`, `:1704`, X87 `:2764`, file-change bullet `:2839`).
- One `gc.rs:287-302` citation in the central paragraph now says "the doc on
  `LATE_WRITE_DEADLINE_MILLIS`" (patched `:1434`).
- The others already carried a name: `event-may-await-write`, `draining-retirement`,
  `within-grace`, `Sweep::sweep_fragment_less_marks`.

Worth filing upstream (eduralph/pdca-harness): Check's `$PDCA_TARGET` must be built from the
brief's base, not its parent.

### 2. Deferred, still for the human (unchanged from iteration 4)

- **0016 line drift.** 0016 grows by 142 net lines (216 added, 74 removed; iteration 4 was 134).
  About 645 `0016:N` citations in code comments past line 870 move. Some cite exactly the passages
  #975 corrects (`gc.rs:1017` cites `0016:1406-1408`; `crates/traits/src/lib.rs:828-829` cites
  `0016:1557-1564`). They are in production files, which the brief puts out of scope. Options: a
  comment-only follow-up that re-anchors them by section name, or accept the drift. I did not
  restructure 0016 to hold line numbers (moving the #975 text to an appendix would split decision 5
  rule 1's argument from its residuals, against "keep 0016's own voice and structure").
- **Code comments that repeat the retracted claim** (out of scope, production files): `gc.rs:200-201`
  (`W_write`: lands within it "or not at all"), `gc.rs:320-321`, the module heading `gc.rs:59`,
  `crates/custodian/src/retirement.rs:183` ("A `part:` record's chunk has no write in flight", false
  for the staged in-place rebuild), `crates/traits/src/lib.rs:890-891` and
  `crates/chunkstore-fs/src/lib.rs:415` ("garbage their position's evidence covers").
- **#1225's body** lists two cases. 0016 now gives it three more: the damaged-but-decodable
  placement (residual (2)'s second half), residual (3) (the staged in-place rebuild that outlives
  its drained mark), and a committed object's in-place repair whose publication straddles its
  deadline. Its body also repeats "GC keeps every structured, non-`reclaiming` mark that carries an
  event forever", which 0016 no longer says. Text to add to #1225 (I did not edit the issue):

  > 3. **A fragment rebuilt in place that lands after its position's mark was swept.** A repair
  > that rebuilds a fragment on the server its record already names (the staged re-place on a
  > committed `part:`, `crates/custodian/src/reconstruction/staged.rs:17-19`; the committed repair,
  > `crate::premark`) writes under no mark of its own. If its publication straddles its deadline
  > long enough, it lands after GC swept a mark written there later (a teardown's drained
  > retirement mark, the `draining-retirement` arm `gc.rs:1077-1083`, the trade in the sweep's doc
  > on that arm `gc.rs:1012-1028`; or a legacy mark), with no mark and no record. Proposal 0016
  > records it as decision 5 rule 1's residual (3) (#975).
  > 4. **A damaged-but-decodable owned entry.** The walk marks the positions the entry names plus
  > the fragments the listings find (`crates/custodian/src/retirement/sessions.rs:765-785`); a late
  > write to a position its damaged placement does not name escapes both
  > (`crates/custodian/src/retirement.rs:184-188`).
  >
  > (And replace "every structured, non-`reclaiming` mark that carries an event" with "every
  > non-`reclaiming` mark whose event is not a retirement token".)

- **Threat model** (iteration 4 security review, not in the carry-forward):
  `docs/design/architecture/14-threat-model.md:102` ("a failed write's chunks collectable") and
  `:128` ("its orphans are collected"). Both are about an ordinary write and its pending-chunk
  ledger (ADR-0015, M0), not the multipart teardown; their late-landing gaps are #825's and
  #1100's (out of scope per the brief). I left them. If the human wants the threat model to point
  at the §11 row, it is a one-line cross-reference in §14.8.

## Iteration-4 findings, one by one

1. **X96 was the one grep hit left unqualified (`0016:2765` in iteration 4, patched `:2773`).**
   Fixed. The adversary's case is right: a staged re-place rebuilds a committed part's fragment in
   place with no mark of its own (`crates/custodian/src/reconstruction/staged.rs:17-19`); Abort's
   teardown marks that position under `s:<id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`);
   the obligation drains; a post-deadline listing shows the position empty; the
   `draining-retirement` arm stops keeping the mark (`gc.rs:1077-1083`) and the sweep deletes it;
   the straddling publication lands with no mark and no record. `gc.rs:1012-1028` names this exact
   trade. X96's cell now ends with a `**Note (#975): either observation is necessary, not
   sufficient.**` It says:
   - a publication can straddle `W_write` (`crates/traits/src/lib.rs:1128-1141`), so neither a
     post-deadline listing nor a fresh existence check proves a position under a mark written
     *ahead of* its fragment stays empty (`gc.rs:287-302`);
   - as landed, the post-deadline listing licenses the delete only for a mark written *after* its
     fragment (legacy, `reclaiming`; an in-place repair aside: #1100 in time, #1225 straddling)
     and for a drained retirement's mark, where the sweep accepts the late landing (residual (3),
     #1225), named as this row's outcome (a), a storage leak, never data loss;
   - a mark whose writer marks ahead of its fragment (a repoint pre-mark, the owned-staging
     walk's mark, each with an event that is not a retirement token) is kept however old
     (`event-may-await-write`, `gc.rs:1084-1087`). I first wrote "a mark written ahead of its
     fragment, i.e. a non-token event mark", but a drained retirement mark can also sit ahead of
     an in-place rebuild, so the final wording names the writers instead.

   The row's history is kept; a `*(qualified by the #975 note that ends this cell)*` marker sits
   where the old rule ends, as on X87 and X100.

   **The same claim in prose.** Decision 4.2 states X96's rule in prose (patched `:1400-1409`:
   "either the listing that showed the position empty was taken after `orphaned_at + W_repoint +
   W_write + δ_clock`, or … a fresh targeted existence check"). Iteration 4's notes called it
   "true as written" because the #975 paragraph 20 lines below says which marks are swept. But it
   reads as the same claim the adversary flagged in X96, and the "fresh targeted existence check"
   half has the same hole (a check at delete time also cannot see a publication still under way).
   So it now has a three-line inline qualifier too (patched `:1410-1413`).

2. **`gc.rs` citations.** Kept on `6a34d54`, with names added. See §1.

## What changed, by file (patched line numbers)

1. `docs/design/proposals/draft/0016-multipart-commit-protocol.md`
   - `:873-880` invariant (2): exception naming the residuals and the committed in-place case,
     split #1225 / #1100.
   - `:1133-1141` decision 4 rule 2: the same split; residuals (2) and (3).
   - `:1363-1373` `W_repoint` sizing "accepted, not landed"; "as designed" note on the pause.
   - `:1382-1384` "written meaning authorized" qualifier.
   - `:1387-1388`, `:1397-1401`, `:1422-1425` inline "as landed" qualifiers on the sweep.
   - **`:1410-1413` (new this round)** X96's rule in prose: "either observation is necessary, not
     sufficient".
   - `:1428-1475` the #975 paragraph: **`:1429-1430` (new) the `6a34d54` pin**; `:1434` (new)
     "the doc on `LATE_WRITE_DEADLINE_MILLIS`"; per-kind sweep behaviour with arm names; `:1445`
     (new) "the sweep's doc on that arm"; the in-place sub-paragraph; the owned-staging walk's marks
     kept (residual (1)); the `part:` teardown marks swept, and residual (3).
   - `:1492-1497` "every mark has a deleter", qualified.
   - `:1567` `W_write` knob row; `:1568` `W_repoint` knob row.
   - `:1608-1714` decision 5 rule 1: coverage, retention, acceptance-not-effect, residuals
     (1)-(3) (`:1704`, new anchor), and the compensated-attempt argument.
   - `:1897-1902` decision 5 invariant (2); `:1911`, `:1921` failure rows.
   - `:2385-2390` invariant (3); `:2656-2657` clock rows.
   - `:2727` X49, `:2764` X87 (new anchor), `:2765` X88, `:2768` X91, **`:2773` X96 (new note)**,
     `:2777` X100.
   - `:2839` file-change `gc.rs` bullet (new anchor); `:2840-2861` `write.rs` bullet; `:2971` F3.
2. `docs/design/architecture/10-quality-risks-glossary.md:45`: one §11 row, owner #1225.
3. `crates/custodian/tests/multipart_session_terminal.rs`: module doc `:50-52`; new leg
   `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
   `:1779-1837`.

## The test leg

Peer callsites: `retire_by_chunk_id` (`multipart_session_terminal.rs:1677`), E2 and E3
(`:1746-1775`) for the late-landing rig, the clock advance and the kept/gone assertions; B(viii)
(`crates/custodian/tests/gc_mark_sweep.rs:1200-1210`) for the property it depends on.

`retire_by_chunk_id(Untrusted::Entry, 24, &[0,1,2,5], None)` retires the entry through the real
reaper walk, marks the named positions plus the landed ones, deletes the record, ends the session
and runs the past-grace GC pass. The leg then:
1. reads the raw mark bytes at the never-written named positions 3 and 4;
2. runs three GC passes, each advancing the clock by `LATE_WRITE + GRACE`, and asserts both marks
   are byte-identical;
3. **then** lands a fragment at position 3 and reads its mark back through the rig (`mark_at`);
4. asserts the mark carries an event that is not a retirement token;
5. runs `reclaim_past_grace` and asserts the late fragment is gone, while the committed object's
   fragments (an RS(2,1) chunk on servers 0-2) are kept.

Its doc comment says it pins only the covered case (a named position) and points at E3 and #1225
for residual (2).

## Red → green

Quick pass: `timeout 1800 cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_ e3_`
in the worktree. The gate runner `./engine/xtask.sh` (`cargo xtask`) has no single-test
subcommand (`xtask/src/main.rs:119-151`), so the quick pass is `cargo test` under `timeout`. The
full gate ran once at the end (below). Logs are in `$PDCA_SCRATCH/pdca-builder-975-work/`
(`green-v5.log`, `red-v5.log`, `ci-v5.log`).

- **Green on base + patch:** 3 passed (E2, E3, the new leg).
- **Negation (the brief's demonstrated red), re-run this round:** I deleted the
  `event-may-await-write` arm (`gc.rs:1084-1087`, the
  `else if !mark.is_reclaiming() && mark.event().is_some()` branch). The new leg **failed**; E2
  and E3 still passed:
  ```
  test e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... FAILED
  panicked at crates/custodian/tests/multipart_session_terminal.rs:1806:13:
  the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it,
  survives the setup's past-grace pass
  test result: FAILED. 2 passed; 1 failed
  ```
  This matches the leg's doc comment: the setup's past-grace pass already runs past the late-write
  deadline, so the marks at 3 and 4 are swept there. Restored with
  `git checkout -- crates/custodian/src/gc.rs`; `git diff --stat -- crates/custodian/src/gc.rs`
  is empty. The patch has no `gc.rs` change.

## Refute-your-own-test

- **(a) Genuine red?** Yes. With the event arm removed, the leg fails at
  `multipart_session_terminal.rs:1806` (above). This slice has no production fix to revert, so
  this negation is the red the brief asks for. (Iteration 4's adversary also limited the arm to
  keep marks for 100 s only: the setup capture then passes and the leg fails at `:1819`, so the
  long passes catch time-bounded retention too.)
- **(b) Production path?** Yes. The walk is the production reaper/retirement step, GC is the
  production `reconcile_step` over a real `RedbMetadataStore`, and the marks are read back from
  that store. Only the D servers are the file's in-process double, and the late landing is a
  direct fleet insert, the same stand-in E2's `Late` wrapper uses. What the leg pins is GC's
  retention, not the store's `Unknown`.
- **(c) Fixture includes the fault?** Yes. The fragment lands after the walk, the record's
  deletion, the session's end, the setup's past-grace pass and three more passes of
  `LATE_WRITE + GRACE` (about 363 s of clock). The never-written positions are in the fixture.
  The limit: no finite test proves "kept forever"; a sweep with a timeout longer than about 363 s
  would still pass.

The leg does not test residual (3). That is a documentation finding against today's code; a test
needs a straddling publication through the staged re-place and an Abort's drain. Pinning it is
#1225's work, where it becomes the red test for the fix.

## Acceptance grep (0016, patched)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`
finds 44 hit lines (iteration 4: 43; the new one is `:1411`).

| Line | Hit | Verdict |
|---|---|---|
| 1360 | "`W_write` cannot cover it … bounds only the interval *after* authorization" | true as written: about a pause *before* authorization |
| 1363, 1365 | `W_repoint` sizing | fixed: "accepted strictly inside its evidence's grace (accepted, not landed …)" |
| 1366, 1369 | "as designed" note on the pause | fixed: as landed, GC keeps a pre-mark however old |
| 1396, 1397 | "one older than the late-write deadline is deleted" | fixed: inline "as landed, not every such mark …" |
| 1407 | X96's rule in prose: listing after `orphaned_at + W_repoint + W_write + δ_clock` | **fixed this round**: followed by the `:1410-1413` qualifier |
| 1411 | the new qualifier ("can straddle `W_write`, so neither proves …") | fixed (new text) |
| 1415, 1416, 1421 | the deadline is `W_repoint + W_write + δ_clock`; a pre-mark is legitimately fragment-less; "retains any fragment-less mark until …" | true as written for the deadline value (`LATE_WRITE_DEADLINE_MILLIS`, `gc.rs:303`); `:1422-1425` carries "as designed … as landed, … kept however old" |
| 1428, 1431, 1433, 1434 | the #975 paragraph | fixed |
| 1483 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written: states the cleanup's purpose; that it does not bound the walk's marks is said at `:1397-1401`, `:1462-1469` and `:1492-1497` |
| 1567 | `W_write` knob row | fixed: acceptance, not effect; retention; residuals, #1225 |
| 1568 | `W_repoint` knob row | fixed: "as designed: as landed, GC keeps a fragment-less pre-mark …" |
| 1643 | position coverage, "the straggler's landing positions" | fixed: "for an entry that decodes with its placement intact" |
| 1649 | retention bullet | fixed |
| 1664, 1674, 1676, 1678, 1682 | deadline bullet | fixed; `:1676` "can land arbitrarily late after it" is the corrected claim |
| 1689 | residual (1) | fixed |
| 1911 | late-fragment failure row | fixed: assertion (b) is the retention observable |
| 1921 | caller-side-only failure row | fixed |
| 2656 | clock table, orphan grace | fixed: "accepted strictly before"; landing note |
| 2657 | clock table, fragment-write deadline | fixed: "accepted"; acceptance-not-effect note |
| 2727 | X49 | fixed: property (2) marked superseded; property (1) qualified; note with retention, residuals, #1225 |
| 2764 | X87 | fixed |
| 2765 | X88 | fixed: "as designed" marker and #975 note |
| 2767 | X90 | true as written: names the cleanup's purpose |
| 2768 | X91 | fixed |
| 2773 | X96 | **fixed this round** (was "true as written" in iteration 4; the adversary's residual (3) case shows it was not) |
| 2777 | X100 | fixed: note |
| 2839 | file-change list, `gc.rs` sweep bullet | fixed: per-kind sweep; residual (3) |
| 2854, 2856, 2857, 2858 | file-change list, `write.rs` bullet | fixed: "bounded in acceptance … not in effect"; retention; #1225 |
| 3049 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written: a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after
its grace, or is bounded in effect by `W_write`; no sentence says an event-carrying fragment-less
mark is deleted on the deadline without saying which kind; and no sentence now treats a
post-deadline listing (or a delete-time check) as proof that a position under an ahead-of-fragment
mark stays empty. I also grepped for `observed after|observed absent|targeted existence|proof of
absence|stale observation|absence itself` to find other copies of X96's rule: the hits are `:1400`
and `:1408` (the prose, now qualified), X87 (its note already says the sweep keys on the event),
X96, the file-change bullet (already "as landed, by event"), and `:668-679` / X73, which are about
the drain's `require_absent(orphan:<pos>)` guard on the metadata key, not a fragment listing.

The wording rejected in rounds 1-3 (`no late landing is possible`, `Outside multipart`, `in-place
repair's case is`, `only when no write can still land`, `never sweeps`, `every structured,
event-carrying`, `writer may still be publishing`, `reaper's marks`, `reaper's teardown marks`)
still returns nothing.

## Ruled out / not done

- **Re-citing `gc.rs` to `01d4403`.** Wrong on the PR's base (§1).
- **Dropping line numbers for names only.** Base-independent, but 0016 and the code cite by
  `path:line` everywhere, and the rubric asks for `path:line`. Names next to line numbers, plus the
  commit pin, gives both.
- **Restructuring 0016 to stop line drift** (§2).
- **Editing production comments or the threat model** (§2; out of the brief's scope).

## Formatter and gate

- `cargo fmt --all -- --check`: clean. `typos` (whole repo, as `cargo xtask ci` runs it): clean.
- `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check`: link audit OK. Both
  re-run on the final 0016 text. After the full gate had started I rewrapped two paragraphs and
  reworded X96's last sentence (markdown only, no Rust change), so the gate's own prose step ran on
  the earlier wording and I re-ran `typos`, `lint_docs.py` and the render by hand on the final one.
- The target's commit hooks (`.pre-commit-config.yaml`: a machine-local-file guard and gitleaks):
  no machine-local file is touched; `gitleaks stdin < patch.diff`: "no leaks found".
- Full gate `./engine/xtask.sh ci` (= `cargo xtask ci`, `PDCA_WORKTREE` set to the worktree,
  under `timeout 3300`): **exit 0, "xtask ci: all checks passed"**, no `test result: FAILED`
  line, and the new leg is in it (`ci-v5.log:1613`,
  `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... ok`).
  Log: `$PDCA_SCRATCH/pdca-builder-975-work/ci-v5.log`.
- `patch.diff` is `git diff` of the final worktree (`git apply --check -R` passes). The test file
  is in the bundle at `crates/custodian/tests/multipart_session_terminal.rs` and at the bundle
  root.

## Housekeeping

Scratch is under `$PDCA_SCRATCH/pdca-builder-975-work/` (logs and the docs render). Per the harness
rules, I did not delete anything.
