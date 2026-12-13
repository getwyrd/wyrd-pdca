# Build notes — issue 975 / post-deadline-publication-owner (iteration 3)

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
`6a34d54`; `git ls-remote origin main` → `6a34d549…` at build time, so this is the PR's real base).
Every `path:line` below is on that commit, or on the patched tree where it says "patched".

No production code changes. Three files: proposal 0016, the §11 risk register, one test leg.
Iteration 2's patch was the starting point (it re-applied cleanly on `6a34d54`).

## For the human first: Check ran on the wrong base, twice

The "+40 lines" citation finding (round 1 and round 2, adversary and code review) is a harness
problem, not a patch problem. Check's `$PDCA_TARGET` was built from `01d4403` (the check-review
says so itself: "Its synthetic base identifies `01d4403…`, whereas the brief identifies
`6a34d54`"). `01d4403` is the **parent** of the base: `c95d507` (#1220, merged as `6a34d54`) added
40 lines to `gc.rs` above line 302 (the new `G_ORPHAN_MILLIS` block). Proof:

```
01d4403: Some("event-may-await-write") at gc.rs:1047 / 2599 lines
6a34d54: Some("event-may-await-write") at gc.rs:1087 / 2639 lines
```

So on the PR's base, `gc.rs:1084-1087` **is** the `event-may-await-write` arm, `:1077-1083` the
`draining-retirement` arm, `:1002-1039` the sweep's rules, `:1063-1090` its arms, `:1012-1028` the
drained-retirement trade, `:805-813` the inclusive grace check (`within-grace`). I re-checked each
with `sed -n` on `6a34d54` and kept them. Re-citing to `01d4403` would make them wrong on `main`.

Where the stale tree likely comes from: the shared checkouts `/home/eddie/wyrd/wyrd-verify`
(`pdca-verify`) and `/home/eddie/wyrd/wyrd-cov` (`pdca-cov`) are both still at `01d4403`, while
the per-lane `wyrd-verify-l0` / `-l1` are at `6a34d54`. That is a harness bug worth filing
upstream (eduralph/pdca-harness): Check's target must be built from the brief's base. If Check
runs on `01d4403` again, the same finding will come back for a third time.

What I did so the citations can be checked on any revision: every `gc.rs` citation past line 302
now carries the arm's reason string (`event-may-await-write`, `draining-retirement`,
`within-grace`) or the function name (`Sweep::sweep_fragment_less_marks`), so `grep` finds the
code even when lines move.

## Round-2 findings, one by one

1. **C5 — the pre-mark pause account (decision 4.2, X88).** Fixed. As landed, GC cannot remove a
   fragment-less pre-mark: the grace arm reaches a mark only through a listed fragment
   (`gc.rs:60-62`), and the sweep keeps a pre-mark (event = per-move nonce, not a token) however
   old (`gc.rs:1084-1087`). The paragraph and X88 now mark the pause scenario "as designed", say
   what GC actually does, and say the rule still binds the movers (`PreMarked::authorize`,
   `crates/custodian/src/premark.rs:497-510`) and is needed again once a pre-mark's event joins the
   swept set (staged re-place: #825). Same qualifier on the `W_repoint` knob row, which repeated
   the claim (patched `0016:1546`). Also qualified "no fragment is written after its evidence may
   have been reclaimed" (patched `0016:1379-1381`): "written" means authorized; a straddling
   publication can land after a drained retirement's mark is swept.

2. **`gc.rs` citations "+40".** Not changed — see the section above. Reason-string anchors added.

3. **"Add the compensated-attempt leak to each headline exception."** I checked this against the
   code before doing it, and **it does not hold for multipart**, so I did not add it. Instead I
   removed the claim that it does (iteration 2 had said, in the 4.2 paragraph, "Such a fragment …
   is #1225's to reclaim too", which is what the finding built on) and wrote down why:
   - GC does sweep a drained retirement's mark and accepts that a write still unsettled under it
     lands unmarked (`gc.rs:1012-1028`). That trade is generic.
   - But a multipart attempt only compensates from the part commit
     (`crates/core/src/multipart/commit.rs:14`), and the commit only receives
     `StageOutcome::Staged`, whose contract is "every chunk the attempt holds is registered and its
     fragments are written" (`crates/core/src/multipart/stage.rs:363-364`; produced only at
     `stage.rs:1527`). A write answered `Ok` was "published strictly before the deadline"
     (`stage.rs:42`); a write abandoned or answered `Unknown` stops staging with
     `Stop::WriteEffectUnknown` (`stage.rs:44`, `:126-135`), and `upload_part` returns that as an
     error with no compensation (`commit.rs:1715-1720`). The owned entries then stay for the
     reaper's owned-staging walk, whose marks are kept.
   - So no multipart compensation has a write in flight under its token marks. Same for an Abort
     teardown's token marks over committed `part:` records: a part commits only after every write
     of its chunk answered `Ok` (`crates/custodian/src/retirement.rs:183-184`).
   0016 now says this in decision 5 rule 1's residuals bullet ("A compensated attempt adds no
   third", patched `0016:1680-1688`) and in the 4.2 paragraph (patched `0016:1438-1440`). The
   in-place repair's late landing under a drained mark is real but is #1100's; it is named in 4.2
   and in the two headline sentences that speak of *every* durable byte (invariant (2), patched
   `0016:873-878`; decision 4 rule 2, patched `0016:1131-1136`). Decision 4 rule 2 got the
   one-clause qualifier the finding asked for. **Human check:** this departs from the reviewer's
   requested fix; the evidence above is why. If you think a multipart path can compensate with a
   write still pending, that is the line to check.

4. **Blanket class statements.** Fixed. "One whose writer may still be publishing is kept" is gone
   from all three sites (4.2 inline note, X87 note, file-change `gc.rs` bullet); each now says what
   the code keys on: a non-`reclaiming` mark whose event is not a retirement token is kept; legacy,
   `reclaiming` and drained-retirement marks are swept. "The reaper's marks" / "the reaper's
   teardown marks" now say "the reaper's owned-staging walk's marks" everywhere (4.2, knob row,
   rule 1, failure rows, clock rows, X49, X87, X100, file-change list, risk row). The 4.2 paragraph
   now also says the Abort teardown's `part:`-record marks carry the session token
   `s:<upload-id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`) and are swept once
   drained, which is safe for the reason in item 3.

Smaller consistency fixes the same reading turned up: X49 property (1) and X87's "covers a
straggler wherever it lands" and the 4.2 sentence "covered wherever it lands" now say "in that
placement" / "for an entry that decodes with its placement intact", pointing at residual (2).

## What changed, by file (patched line numbers)

1. `docs/design/proposals/draft/0016-multipart-commit-protocol.md`
   - `:873-878` invariant (2): exception naming both residuals, #1225; #1100 pointer.
   - `:1131-1136` decision 4 rule 2: qualifier for late landings (#1225) and in-place repair (#1100).
   - `:1360-1370` `W_repoint` sizing "accepted, not landed"; "as designed" note on the pause.
   - `:1379-1381` "written meaning authorized" qualifier.
   - `:1384-1385`, `:1394-1398`, `:1415-1419` inline "as landed" qualifiers on the sweep.
   - `:1421-1457` the #975 paragraph: per-kind sweep behaviour with arm names and citations; the
     owned-staging walk's marks kept → residual (1); `part:`-record token marks swept, safely.
   - `:1545` `W_write` knob row; `:1546` `W_repoint` knob row ("as designed").
   - `:1611-1688` decision 5 rule 1: coverage, retention, the deadline bounds acceptance only,
     residuals (1) and (2), and why a compensated attempt adds no third.
   - `:1870-1873` decision 5 invariant (2) exception; `:1882`, `:1892` failure rows.
   - `:2357-2360` invariant (3) exception; `:2626-2627` clock rows.
   - `:2697` X49, `:2734` X87, `:2735` X88, `:2738` X91, `:2747` X100 — notes, history kept.
   - `:2809` file-change `gc.rs` bullet; `:2823-2831` `write.rs` bullet.
2. `docs/design/architecture/10-quality-risks-glossary.md:45` — one §11 row, owner #1225 (the
   iteration-2 sentence about compensated attempts removed, per item 3).
3. `crates/custodian/tests/multipart_session_terminal.rs` — module doc `:50-52`; import
   `LATE_WRITE_DEADLINE_MILLIS` `:127`; new leg
   `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
   `:1779-1838` (unchanged from iteration 2 except the doc names "residual (2)").

## The test leg

Peer callsites: `retire_by_chunk_id` (`multipart_session_terminal.rs:1679`), E2 (`:1753`), E3
(`:1765-1776`) for the clock advance and kept/gone assertions; B(viii)
(`crates/custodian/tests/gc_mark_sweep.rs:1201-1208`) for the property it depends on.

`retire_by_chunk_id(Untrusted::Entry, 24, &[0,1,2,5], None)` retires the entry, marks the named
positions plus the landed ones, deletes the record, ends the session and runs the past-grace GC
pass. The leg reads the raw mark bytes at the never-written named positions 3 and 4, runs three GC
passes each advancing the clock by `LATE_WRITE_DEADLINE_MILLIS + GRACE`, asserts both marks are
byte-identical, **then** lands a fragment at position 3, reads its mark back through the rig
(`mark_at`), asserts it carries an event that is not a retirement token, runs
`reclaim_past_grace`, and asserts the late fragment is gone while the committed object's fragments
(RS(2,1) chunk on servers 0-2) are kept. The doc comment says it pins only the covered case and
points at E3 and #1225 for residual (2).

## Red → green

Quick pass: `timeout 1800 cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_ e3_`
(the gate runner `./engine/xtask.sh ci` has no single-test subcommand — its subcommands are
listed at `xtask/src/main.rs:119-151` — so the quick pass uses `cargo test` under a `timeout`;
the full gate ran once at the end).

- **Green on base + patch:** 3 passed (E2, E3, the new leg).
- **Negation (the brief's demonstrated red):** deleted `gc.rs:1084-1087` (the
  `event-may-await-write` arm) → the new leg **FAILED**, E2 and E3 still passed:
  ```
  thread 'e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark'
  panicked at crates/custodian/tests/multipart_session_terminal.rs:1806:13:
  the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it,
  survives the setup's past-grace pass
  test result: FAILED. 2 passed; 1 failed
  ```
  This matches the doc comment: the setup's past-grace pass already runs past the late-write
  deadline, so the marks at 3 and 4 are swept there. Restored with
  `git checkout -- crates/custodian/src/gc.rs`; the patch has no `gc.rs` change.

## Refute-your-own-test

- **(a) Genuine red?** Yes. With the event arm removed the leg fails at
  `multipart_session_terminal.rs:1806`. There is no production fix to revert in this slice; this
  negation is the red the brief asks for.
- **(b) Production path?** Yes. The walk is the production reaper/retirement step, and GC is the
  production `reconcile_step` over a real `RedbMetadataStore`; marks are read back from that
  store. Only the D servers are the file's in-process double, and the late landing is a direct
  fleet insert, the same stand-in E2's `Late` wrapper uses.
- **(c) Fixture includes the fault?** Yes. The fragment lands after the walk, the record's
  deletion, the session's end, the setup's past-grace pass and three more passes of
  `LATE_WRITE_DEADLINE_MILLIS + GRACE` (about 363 s of clock). The never-written positions are in
  the fixture. Limit: no finite test proves "kept forever"; a sweep with a timeout longer than
  ~363 s would still pass.

## Acceptance grep (0016, patched)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`
— 43 hit lines.

| Line | Hit | Verdict |
|---|---|---|
| 1357 | "`W_write` cannot cover it … bounds only the interval *after* authorization" | true as written: about a pause before authorization |
| 1360, 1362 | `W_repoint` sizing | fixed: "accepted strictly inside its evidence's grace (accepted, not landed …)" |
| 1363, 1366 | the new "as designed" note on the pause | fixed (new text) |
| 1393, 1394 | "fragment-less marks … older than the late-write deadline is deleted" | fixed: inline "as landed, not every such mark …" |
| 1404 | X96 rule: listing after `orphaned_at + W_repoint + W_write + δ_clock` | true as written: the observation condition `gc.rs` applies to the marks it does sweep (`gc.rs:991-1000`); which marks it sweeps is stated at 1421-1457 |
| 1408, 1409, 1414 | the deadline is `W_repoint + W_write + δ_clock`; a pre-mark is legitimately fragment-less; "retains any fragment-less mark until …" | true as written for the deadline value (`LATE_WRITE_DEADLINE_MILLIS`, `gc.rs:303`); 1414-1419 carries the "as landed … kept however old" qualifier |
| 1421, 1422, 1424, 1425 | the #975 paragraph | fixed (new text) |
| 1464 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written: states the cleanup's purpose; whether it bounds the walk's marks is qualified at 1394 and 1421-1457 |
| 1545 | `W_write` knob row | fixed |
| 1546 | `W_repoint` knob row | fixed: "as designed: as landed, GC keeps a fragment-less pre-mark …" |
| 1621 | position coverage, "the straggler's landing positions" | fixed: "for an entry that decodes with its placement intact" |
| 1627 | retention bullet | fixed |
| 1642, 1652, 1654, 1656, 1660 | deadline bullet | fixed; 1654 "can land arbitrarily late after it" is the corrected claim |
| 1667 | residual (1) | fixed (new text) |
| 1882 | late-fragment failure row | fixed: assertion (b) is the retention observable |
| 1892 | caller-side-only failure row | fixed |
| 2626 | clock table, orphan grace | fixed: "accepted strictly before"; landing note |
| 2627 | clock table, fragment-write deadline | fixed: "accepted"; acceptance-not-effect note |
| 2697 | X49 | fixed: property (2) marked superseded; property (1) qualified; note with retention, both residuals, #1225 |
| 2734 | X87 | fixed: "in that placement"; note on what the sweep keys on; walk's marks kept → residual (1); #1225 |
| 2735 | X88 | fixed: "as designed" marker and #975 note |
| 2737 | X90 | true as written: names the cleanup's purpose |
| 2738 | X91 | fixed: note on which marks are kept and which swept |
| 2743 | X96 | true as written: a scenario plus the observation rule the code applies to swept marks |
| 2747 | X100 | fixed: note |
| 2809 | file-change list, `gc.rs` sweep bullet | fixed |
| 2824, 2826, 2827, 2828 | file-change list, `write.rs` bullet | fixed: "bounded in acceptance … not in effect"; retention of the walk's marks; #1225 |
| 3019 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written: a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after its
grace, or is bounded in effect by `W_write` (X49's old property (2) is marked superseded in its own
cell). No sentence says an event-carrying fragment-less mark is deleted on the deadline without
saying which kind. A second grep for the wording rejected in rounds 1 and 2
(`only when no write can still land|never sweeps|every structured, event-carrying|writer may still be publishing|reaper's marks|reaper's teardown marks|position the reaper marked|marked position`)
over all three files returns nothing.

## Ruled out / not done

- **Rewriting X49/X88/X100 outright.** The brief says add notes and keep history; the inline
  "superseded" / "as designed" markers stop the old sentences reading as live claims.
- **Production rustdoc that repeats the old claim** (out of scope: no production change).
  `gc.rs:200-201` (`W_WRITE_MILLIS`: lands within `W_write` or not at all), `gc.rs:249`, the new
  `G_ORPHAN_MILLIS` doc at `gc.rs:320-321` ("a fragment authorized before a fence lands within
  [`W_WRITE_MILLIS`] of its authorization"), and the module-doc heading `gc.rs:59` ("swept once no
  fragment can still land under it"). **Follow-up worth filing** (or folding into #1225): change
  those to "is accepted within" and name the per-kind sweep.
- **Old `0016:` line cites inside code comments** shift with this edit; production files, left.
- **Stale cites on 0016 lines this patch does not touch** (e.g. `write.rs:474-500` in the slot
  and owned-lease clock rows). Left alone to keep the diff to the #975 sites.
- **#1225's body** lists only the two teardown costs. Since a compensated attempt adds no third
  (item 3), nothing to add there from this round.

## Formatter and gate

- `cargo fmt --all -- --check`: clean. `typos` over the three touched files: clean.
- The target's commit hooks (`.pre-commit-config.yaml`: a machine-local-file guard and gitleaks):
  no machine-local file touched; `gitleaks stdin` over `patch.diff`: "no leaks found".
- Full gate `./engine/xtask.sh ci` (= `cargo xtask ci`, `PDCA_WORKTREE` pointing at the worktree,
  under `timeout 3300`) on the final tree: **exit 0, "xtask ci: all checks passed"**, the new leg
  in it (`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ...
  ok`). Log: `$PDCA_SCRATCH/pdca-builder-975-work/ci-v3.log`. `patch.diff` is byte-identical to
  `git diff` of that tree (`git apply --check -R` passes).

## Housekeeping

Scratch is under `$PDCA_SCRATCH/pdca-builder-975-work/` (the CI logs, iteration 2's replacement
scripts). Per the harness rules I did not delete anything.
