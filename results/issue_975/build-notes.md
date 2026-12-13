# Build notes — issue 975 / post-deadline-publication-owner (iteration 6)

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
`6a34d54`). `git ls-remote origin refs/heads/main` returned `6a34d54977efce9906529e4185b87d69617bc618`
this round, so `6a34d54` is the PR's base. Every `path:line` below is on that commit, or on the
patched tree where it says "patched".

No production code changes. Three files: proposal 0016, the §11 risk register, one test leg.
Iteration 5's patch was the starting point (it applied cleanly on `6a34d54`). This round changes
0016 and the risk row only. The test file is byte-identical to iteration 5.

## The one carry-forward finding: residual (3) named only the teardown

The adversary was right. A staged re-place that rebuilds a committed part's fragment in place
writes under no mark of its own (`crates/custodian/src/reconstruction/staged.rs:17-19`). Any later
retirement that marks the position with a mark GC's sweep deletes can be outrun by that write's
straddling publication, not only the teardown. I checked each retirement in the code:

| Retirement of the part | Token / mark | Source |
|---|---|---|
| The session's teardown (Abort, or the reaper) | `s:<upload-id>:<epoch>` | `crates/core/src/multipart/keys.rs:646-649`, `:682` |
| A client's re-upload of the part number | `{chunks}` for the prior part, `s:<upload-id>:<epoch>:<part>:<attempt>` | `crates/core/src/multipart/commit.rs:13`; `keys.rs:687` |
| A Complete that leaves the part unnamed | `retire:bytes:{parts}` under `s:<upload-id>:<E+1>` | `crates/core/src/multipart/complete.rs:163` |
| Once a Complete has published it: the object's unlink or overwrite | inline legacy marks (bare decimal) for a small flat map, or one `retire:bytes:g:<inode>:<version>` obligation | `crates/core/src/metadata/retirement.rs:13-19`, `:442-455` |

GC sweeps every one of these marks: a token mark once its obligation is gone (the
`draining-retirement` arm, `crates/custodian/src/gc.rs:1077-1083`; `retire_token()` accepts both
`s:` and `g:` tokens, `crates/core/src/metadata/orphan.rs:119-135`), and a legacy mark past the
late-write deadline (it falls through every keep arm, `gc.rs:1063-1090`). `staged.rs:38-40` and `:44-47` name
the same later markers ("a fence rewrites the session, a re-upload the part record,
and the drain each installs marks only after"; "once the part is published and a later Complete
supersedes the object").

The fourth row goes past what the adversary listed. I added it because a list of three would be
the next round's finding: the publication can straddle arbitrarily long, so it can outlive the
object too.

What changed (patched line numbers):

1. **Residual (3), decision 5 rule 1** (`0016:1701-1717`). "The teardown that retires the part
   later marks that position under the session's token" is now "Whatever later retires the part
   marks that position under its own retirement token", followed by the four cases above, each
   with its token and source, then "Whichever mark it is, a publication that straddles its
   deadline past the sweep lands with no mark and no record, and GC keeps it".
2. **Decision 4.2's #975 paragraph** (`0016:1476-1480`). It explains how a teardown's marks split.
   Its last sentence named only the teardown for residual (3). It now adds: "The teardown is one
   retirement of the part among several: a re-upload of its part number and a Complete that leaves
   it unnamed each mark its positions under their own token, swept once drained the same way, and
   the object's later removal marks a published part's positions, so the rebuild can outlive any of
   those marks (residual (3) lists them)."
3. **X87 note** (`0016:2776`). "under a teardown's mark" is now "under the mark a later retirement
   of its part wrote (the session's teardown, a re-upload of its part number, or a Complete that
   leaves it unnamed; once a Complete has published it, the object's removal)".
4. **X96 note** (`0016:2785`). "under a teardown's drained mark" is now the same list.
5. **Risk row** (`docs/design/architecture/10-quality-risks-glossary.md:45`). The title was
   "Late-landing fragments after a multipart teardown"; residual (3) is not tied to a teardown, so
   it is now "Late-landing multipart fragments". "the teardown's drained mark" is now "the mark a
   later retirement of its part wrote over its position (the session's teardown, a re-upload of its
   part number, a Complete that leaves it unnamed, or, once a Complete has published it, the
   object's removal)".

The other places that state residual (3) already say it in general terms ("after its position's
mark was swept", "whose mark the sweep retired first"), so I left them: invariant (2)
(`0016:873-880`), decision 4 rule 2 (`:1133-1141`), the retention bullet (`:1661-1666`), decision
5's invariant (2) (`:1909-1914`), invariant (3) (`:2397-2402`), X91 (`:2780`) and the file-change
bullet (`:2851`). `grep -n -i -E "teardown's (drained )?mark|teardown that retires|teardown marks
(that|its) position|under a teardown|the teardown's"` over the three files now hits only
`0016:1463` and `:1470`, both in the paragraph about a teardown's own marks, which now ends with
the sentence in item 2.

## For the human (unchanged from iteration 5, still deferred)

### 1. `gc.rs` line numbers: base mismatch, not a builder slip

Check's reviewers read a snapshot at `01d4403`. The brief's base and the PR's is `6a34d54` (the
remote's `main`, re-checked this round). Between them is `c95d507` (#1220), which adds 40 lines to
`gc.rs` above line 302. On `6a34d54`, `gc.rs:1084-1087` is the `event-may-await-write` arm,
`:1077-1083` the `draining-retirement` arm, `:1012-1028` the doc on that arm, `:805-813` the
`within-grace` check. I re-read each with `sed -n` this round. Re-citing to `01d4403` would make
them wrong on `main`, so I did not. 0016 says which tree its #975 line numbers are on (patched
`0016:1429-1430`), and every `gc.rs` citation names its arm or function. The fix belongs in the
harness: Check's `$PDCA_TARGET` should be built from the brief's base (eduralph/pdca-harness).

### 2. Other deferred items

- **0016 line drift.** 0016 grows by 154 net lines (228 added, 74 removed; iteration 5 was 142).
  About 645 `0016:N` citations in code comments past line 870 move, some onto the passages #975
  corrects (`gc.rs:1017` cites `0016:1406-1408`). Production files, out of the brief's scope.
- **Code comments that repeat the retracted claim** (production files, out of scope):
  `gc.rs:200-201`, `gc.rs:320-321`, `gc.rs:59`, `crates/custodian/src/retirement.rs:183`,
  `crates/traits/src/lib.rs:890-891`, `crates/chunkstore-fs/src/lib.rs:415`.
- **#1225's body** names two cases; 0016 now gives it more. Text to add to #1225 (I did not edit
  the issue):

  > 3. **A fragment rebuilt in place that lands after its position's mark was swept.** A repair
  > that rebuilds a fragment on the server its record already names (the staged re-place on a
  > committed `part:`, `crates/custodian/src/reconstruction/staged.rs:17-19`; the committed repair,
  > `crate::premark`) writes under no mark of its own. If its publication straddles its deadline
  > long enough, it lands after GC swept a mark written there later, with no mark and no record.
  > For a staged re-place that mark comes from any later retirement of the part: the session's
  > teardown, a re-upload of its part number, a Complete that leaves it unnamed, or, once a
  > Complete has published it, the object's removal (a `retire:bytes:g:` drain or an inline legacy
  > mark). Proposal 0016 records it as decision 5 rule 1's residual (3) (#975).
  > 4. **A damaged-but-decodable owned entry.** The walk marks the positions the entry names plus
  > the fragments the listings find (`crates/custodian/src/retirement/sessions.rs:765-785`); a late
  > write to a position its damaged placement does not name escapes both
  > (`crates/custodian/src/retirement.rs:184-188`).
  >
  > (And replace "every structured, non-`reclaiming` mark that carries an event" with "every
  > non-`reclaiming` mark whose event is not a retirement token".)

- **Threat model** (iteration 5 security review, not in the carry-forward):
  `docs/design/architecture/14-threat-model.md:102` ("pending-chunk ledger makes a failed write's
  chunks collectable") and `:128` ("its orphans are collected"). Both are about an ordinary write
  (ADR-0015, M0), not the multipart teardown; their late-landing gaps are #825's and #1100's, which
  the brief puts out of scope. I left them. If the human wants a cross-reference, it is one line in
  §14.8 pointing at the §11 row.

## The test leg (unchanged from iteration 5)

`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
(`crates/custodian/tests/multipart_session_terminal.rs:1779-1837`, patched; module doc `:50-52`).
Peer callsites: `retire_by_chunk_id` (`:1677`), E2 and E3 (`:1746-1775`), B(viii)
(`crates/custodian/tests/gc_mark_sweep.rs:1200-1210`).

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

It pins only the covered case (a named position) and points at E3 and #1225 for residual (2). It
does not test residual (3): that needs a straddling publication through the staged re-place plus a
later retirement's drain, and pinning it is #1225's work, where it becomes the red test.

## Red → green (re-run this round)

Quick pass through `cargo test` under `timeout`, because the gate runner
(`/home/eddie/wyrd/wyrd-pdca/engine/xtask.sh` = `cargo xtask`) has no single-test subcommand. Logs
in `$PDCA_SCRATCH/pdca-builder-975-work/` (`green-v6.log`, `red-v6.log`, `ci-v6.log`).

- **Green on base + patch:** `timeout 1800 cargo test -p wyrd-custodian --test
  multipart_session_terminal -- e2_ e3_`: 3 passed (E2, E3, the new leg).
- **Negation (the brief's demonstrated red):** I deleted the `event-may-await-write` arm
  (`gc.rs:1084-1087`, the `else if !mark.is_reclaiming() && mark.event().is_some()` branch). The
  new leg **failed**; E2 and E3 still passed:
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
  is empty, and the patch has no `gc.rs` change.

## Refute-your-own-test

- **(a) Genuine red?** Yes. With the event arm removed, the leg fails at
  `multipart_session_terminal.rs:1806` (above). There is no production fix to revert in this
  slice, so this negation is the red the brief asks for. (Iteration 4's adversary also limited the
  arm to keep marks for 100 s only: the setup capture then passes and the leg fails at `:1819`, so
  the long passes catch time-bounded retention too.)
- **(b) Production path?** Yes. The walk is the production reaper/retirement step, GC is the
  production `reconcile_step` over a real `RedbMetadataStore`, and the marks are read back from
  that store. Only the D servers are the file's in-process double, and the late landing is a
  direct fleet insert, the same stand-in E2's `Late` wrapper uses. The leg pins GC's retention, not
  the store's `Unknown`.
- **(c) Fixture includes the fault?** Yes. The fragment lands after the walk, the record's
  deletion, the session's end, the setup's past-grace pass and three more passes of
  `LATE_WRITE + GRACE` (about 363 s of clock). The never-written positions are in the fixture.
  The limit: no finite test proves "kept forever"; a sweep that kept marks for longer than about
  363 s would still pass.

## Acceptance grep (0016, patched)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`
finds 44 hit lines, the same 44 as iteration 5. Lines up to `:1434` did not move; later ones moved
by +4 (decision 4.2's new sentence) and then +12 (residual (3) grew by 8 lines). No new hit: the
new text uses "past the deadline", not a grep word.

| Line | Hit | Verdict |
|---|---|---|
| 1360 | "`W_write` cannot cover it … bounds only the interval *after* authorization" | true as written: about a pause *before* authorization |
| 1363, 1365 | `W_repoint` sizing | fixed: "accepted strictly inside its evidence's grace (accepted, not landed …)" |
| 1366, 1369 | "as designed" note on the pause | fixed: as landed, GC keeps a pre-mark however old |
| 1396, 1397 | "one older than the late-write deadline is deleted" | fixed: inline "as landed, not every such mark …" |
| 1407 | X96's rule in prose: listing after `orphaned_at + W_repoint + W_write + δ_clock` | fixed: followed by the `:1410-1413` qualifier |
| 1411 | the qualifier ("can straddle `W_write`, so neither proves …") | fixed (#975 text) |
| 1415, 1416, 1421 | the deadline is `W_repoint + W_write + δ_clock`; a pre-mark is legitimately fragment-less; "retains any fragment-less mark until …" | true as written for the deadline value (`LATE_WRITE_DEADLINE_MILLIS`, `gc.rs:303`); `:1422-1425` carries "as designed … as landed, … kept however old" |
| 1428, 1431, 1433, 1434 | the #975 paragraph | fixed |
| 1487 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written: states the cleanup's purpose; that it does not bound the walk's marks is said at `:1397-1401`, `:1463-1470` and `:1496-1501` |
| 1571 | `W_write` knob row | fixed: acceptance, not effect; retention; residuals, #1225 |
| 1572 | `W_repoint` knob row | fixed: "as designed: as landed, GC keeps a fragment-less pre-mark …" |
| 1647 | position coverage, "the straggler's landing positions" | fixed: "for an entry that decodes with its placement intact" |
| 1653 | retention bullet | fixed |
| 1668, 1678, 1680, 1682, 1686 | deadline bullet | fixed; `:1680` "can land arbitrarily late after it" is the corrected claim |
| 1693 | residual (1) | fixed |
| 1923 | late-fragment failure row | fixed: assertion (b) is the retention observable |
| 1933 | caller-side-only failure row | fixed |
| 2668 | clock table, orphan grace | fixed: "accepted strictly before"; landing note |
| 2669 | clock table, fragment-write deadline | fixed: "accepted"; acceptance-not-effect note |
| 2739 | X49 | fixed: property (2) marked superseded; property (1) qualified; note with retention, residuals, #1225 |
| 2776 | X87 | fixed; residual (3) example widened this round |
| 2777 | X88 | fixed: "as designed" marker and #975 note |
| 2779 | X90 | true as written: names the cleanup's purpose |
| 2780 | X91 | fixed |
| 2785 | X96 | fixed; residual (3) example widened this round |
| 2789 | X100 | fixed: note |
| 2851 | file-change list, `gc.rs` sweep bullet | fixed: per-kind sweep; residual (3) |
| 2866, 2868, 2869, 2870 | file-change list, `write.rs` bullet | fixed: "bounded in acceptance … not in effect"; retention; #1225 |
| 3061 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written: a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after
its grace, or is bounded in effect by `W_write`; no sentence says an event-carrying fragment-less
mark is deleted on the deadline without saying which kind; no sentence treats a post-deadline
listing as proof that a position under an ahead-of-fragment mark stays empty; and residual (3) is
no longer tied to the teardown. The wording rejected in rounds 1-3 (`no late landing is possible`,
`Outside multipart`, `in-place repair's case is`, `only when no write can still land`, `never
sweeps`, `every structured, event-carrying`, `writer may still be publishing`, `reaper's marks`,
`reaper's teardown marks`) and this round's `teardown's drained mark` return nothing in the added
lines.

## Ruled out / not done

- **Re-citing `gc.rs` to `01d4403`.** Wrong on the PR's base (§1 above).
- **Listing only the three retirements the adversary named.** The object's later removal outruns
  the same write the same way (`staged.rs:38-40` says so for a superseding Complete), so leaving it
  out would repeat the defect this round fixes.
- **A test for residual (3).** It is a documented leak with no fix in this slice; a test that pins
  "the fragment is kept unmarked" would pin the bug. It is #1225's red test.
- **Restructuring 0016 to stop line drift; editing production comments or the threat model.**
  Out of the brief's scope (§2 above).

## Formatter and gate

- `cargo fmt --all -- --check`: clean. `typos` (whole repo, as `cargo xtask ci` runs it): clean.
- `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check`: link audit OK.
- The target's commit hooks (`.pre-commit-config.yaml`: a machine-local-file guard and gitleaks):
  no machine-local file is touched; `gitleaks stdin` over `patch.diff` and over each of the three
  touched files: "no leaks found".
- Full gate `/home/eddie/wyrd/wyrd-pdca/engine/xtask.sh ci` (= `cargo xtask ci` in the worktree,
  `PDCA_WORKTREE` set, under `timeout 3300`): **exit 0, "xtask ci: all checks passed"**, 251
  `test result: ok` lines, no `test result: FAILED`, and the new leg is in it (`ci-v6.log:1619`,
  `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... ok`).
  My first launch ran `./engine/xtask.sh` from the worktree, where it does not exist (exit 127,
  nothing ran); the run above is the second launch, from the PDCA repo.
- The gate's prose step (typos, `lint_docs.py`, render) runs first, and I made markdown-only edits
  to 0016 after it had passed that step (a citation change and two rewraps in residual (3), and
  the "each mark … under their own token" wording in decision 4.2). So I re-ran `typos`,
  `lint_docs.py`, `render_site.py --check` and `cargo fmt --check` by hand on the final text: all
  clean. No Rust changed after the gate started.
- `patch.diff` is `git diff` of the final worktree (`git apply --check -R` passes). The test file
  is in the bundle at `crates/custodian/tests/multipart_session_terminal.rs` and at the bundle
  root, byte-identical to iteration 5's.

## Housekeeping

Scratch is under `$PDCA_SCRATCH/pdca-builder-975-work/` (logs and the docs render). Per the harness
rules, I did not delete anything.
