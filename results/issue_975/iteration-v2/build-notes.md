# Build notes — issue 975 / post-deadline-publication-owner (iteration 2)

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
`6a34d54`). Every `path:line` below is on that commit, or on the patched tree where it says
"patched".

No production code changes. Three files: proposal 0016, the §11 risk register, and one test leg.

## What iteration 1 got wrong, and what changed

Iteration 1's patch was the starting point (re-applied cleanly on `6a34d54`). The carry-forward
findings, one by one:

1. **The negation comment in the test was wrong.** With the `event-may-await-write` arm removed, the
   leg does not fail "during the long passes": `retire_by_chunk_id` ends with
   `reclaim_past_grace` (`crates/custodian/tests/multipart_session_terminal.rs:976-983`), which
   advances the clock by `GRACE + 1` = 60 001 ms, already past `LATE_WRITE_DEADLINE_MILLIS` =
   41 000 ms (`crates/custodian/src/gc.rs:303`). So the marks at 3 and 4 are swept there, and the
   leg fails when it reads them back. Fixed: the doc comment now says exactly that, and the
   capture's panic message says "survives the setup's past-grace pass", so the failure reads
   correctly (patched `multipart_session_terminal.rs:1779-1794`, `:1801-1810`). I re-ran the
   negation and it fails at that read (below).

2. **"The citations do not match this base."** I checked this before changing anything. The
   reviewers read `gc.rs` from `01d4403`, not from the brief's base `6a34d54`: on `01d4403` the
   `event-may-await-write` arm is at `gc.rs:1044-1047` (2 599 lines); on `6a34d54` it is at
   `gc.rs:1084-1087` (2 639 lines; commit `c95d507` added 40 lines). Proof:
   `git show 01d4403:crates/custodian/src/gc.rs | grep -n 'Some("event-may-await-write")'` → 1047;
   the same on `6a34d54` → 1087. So `gc.rs:1084-1087` was right and stays. The other cites the
   finding named **were** wrong on `6a34d54` too, and are fixed in every added line:
   - `gc.rs:1060-1088` (arms) → `gc.rs:1063-1090` (`let kept = …` to the closing `};`), plus the
     rules list at `gc.rs:1002-1040`.
   - `gc.rs:171-176` (inclusive grace check; on `6a34d54` that is a batch-size doc comment) →
     `gc.rs:806-813` (the `ReadMark::Stamped` arm: `now < orphaned_at + grace` → `within-grace`).
   - `AGENTS.md:181-183` (that is *grammar strictness*, `AGENTS.md:180`) → `AGENTS.md:196`
     (*await discipline*).
   - `gc.rs:287-299` → `gc.rs:287-302` (the full "`D` bounds acceptance, not effect" paragraph).
   - Two pre-existing stale cites that sat on lines I was rewriting anyway:
     `crates/core/src/write.rs:474-478` for the renewal refusal (on `6a34d54` that is the doc of
     the lease+write helper) → `crates/core/src/multipart/stage.rs:122-123` (a renewal that finds
     the session gone from `Open` stops staging); `write.rs:305-313` →
     `crates/core/src/write.rs:306-307` (overwrite orphans in the same atomic commit). I did not
     touch stale cites on lines the patch does not otherwise change.
   To make the key cites survive line drift, the #975 paragraph also names the function
   (`sweep_fragment_less_marks`).

3. **"Only when no write can still land under it" was false.** Removed everywhere (0016 sweep
   section, X87, file-change list). `gc.rs` sweeps a drained retirement's mark even though a
   compensated attempt's or in-place repair's straddling publication may still land after it
   (`gc.rs:1012-1028`, B(ix) `crates/custodian/tests/gc_mark_sweep.rs:1264`), and legacy marks
   have the #1100 in-place-repair exception (`gc.rs:277-285`). The new #975 paragraph in 4.2
   (patched `0016:1402-1429`) now lists what the sweep does per kind of mark, with each trade.

4. **"Every structured, event-carrying, non-`reclaiming` mark" / "never sweeps an event-carrying
   mark" named the wrong class.** A retirement drain's mark is structured, non-`reclaiming` and
   carries an event (its token), and the retirement-token arm (`gc.rs:1077-1083`) runs before the
   event arm and sweeps it once the obligation is gone. The class actually kept is a
   non-`reclaiming` mark carrying an event *other than a retirement token* — the owned-staging
   walk's `<upload-id>:<epoch>` (`crates/custodian/src/retirement/sessions.rs:89-90`) or a repoint
   pre-mark's nonce (`crates/core/src/metadata/orphan.rs:119-126`). Every site now names that class:
   0016 sweep qualifier, #975 paragraph, retention bullet, knob row, late-fragment failure row,
   caller-side failure row, both clock-table rows, X49, X87, X91, X100, both file-change bullets,
   the risk row, and the test doc. The test also gained an assertion that the late fragment's mark
   has no retirement token (`found.retire_token().is_none()`), so the leg pins the class it
   depends on. **This departs from the brief's own wording** ("keeps every structured,
   event-carrying, non-`reclaiming` mark"), because the code says otherwise and the brief's
   invariant is that claims be sourced.

5. **Headline invariants still claimed the missing property.** Each now carries a one-clause
   exception naming the #975 residuals and #1225:
   - patched `0016:870-876` (invariant (2), "fourth category … closed");
   - patched `0016:1830-1835` (decision 5's "Invariant preserved. (2) … within `W_session`");
   - patched `0016:2317-2321` (invariant (3), "no residency is unbounded").

6. **Minor: "Two properties … the second is retention" but three bullets followed.** Bullets
   reordered: position coverage, retention, the deadline bullet, residuals; the lead-in says the
   first two are the properties and what the third and fourth are (patched `0016:1584-1589`).

## One addition the findings implied: the drained-retirement leak

Finding 3 made me describe the drained-retirement trade in 0016. That trade is a third way a late
fragment ends up unmarked and kept (a compensated attempt's publication that straddles its
deadline long enough to land after the sweep's listing). The brief's invariant wants every
uncovered case named with an owner. #1225's title is "reclaim a fragment that lands after its
authorization deadline, by the deadline it carries", and its direction is "GC may reclaim an
unreferenced, unmarked fragment once that deadline plus the orphan grace has passed" (read with
`gh issue view 1225`), which covers this case. So 0016 says "it is #1225's to reclaim too", and the
risk row mentions it. **Human check at sign-off:** #1225's body lists only the two teardown costs;
you may want to add a line there for this one.

## What changed, by file (patched line numbers)

1. `docs/design/proposals/draft/0016-multipart-commit-protocol.md`
   - `:870-876` invariant (2) exception.
   - `:1352-1355` `W_repoint` sizing: "is accepted strictly inside its evidence's grace (accepted,
     not landed …)".
   - `:1376-1378`, `:1395-1399` inline "as landed" qualifiers on the fragment-less sweep.
   - `:1402-1429` new #975 paragraph: what the sweep does past the deadline per kind of mark
     (legacy / `reclaiming` swept, #1100 exception; retirement mark kept while its obligation is
     present, swept after, with the straddle trade; other event marks kept however old), and that
     teardown marks are kept → residual (1), #1225.
   - `:1518` `W_write` knob row: acceptance, not effect; retention of the walk's marks; #1225.
   - `:1584-1647` decision 5 rule 1 late-fragment argument: coverage, retention, deadline bounds
     acceptance only (now also citing `crates/core/src/multipart/stage.rs:46-56`, which says the
     staging module does not bound when a straggler lands), residuals (1) and (2) with both
     sub-cases, owner #1225.
   - `:1830-1835` decision 5 invariant (2) exception.
   - `:1843` late-fragment failure row: assertion (b) is now the retention observable.
   - `:1853` caller-side failure row: refusal bounds acceptance; retention evidences the straggler.
   - `:2317-2321` invariant (3) exception.
   - `:2587`, `:2588` clock-table rows.
   - `:2658` X49 (property (2) marked superseded; note), `:2695` X87 (note), `:2699` X91 (note),
     `:2708` X100 (note).
   - `:2770` file-change list, `gc.rs` sweep bullet; `:2784-2791` `write.rs` bullet.
2. `docs/design/architecture/10-quality-risks-glossary.md:45` — one §11 row, owner #1225.
3. `crates/custodian/tests/multipart_session_terminal.rs` — module doc `:50-52`; import of
   `LATE_WRITE_DEADLINE_MILLIS` `:127`; new leg
   `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
   `:1779-1837`.

## The test leg

Peer callsites: `retire_by_chunk_id` (`multipart_session_terminal.rs:1679`), E2 (`:1753`) and E3
(`:1765-1776`, for the clock advance and the kept/gone assertions); B(viii)
(`gc_mark_sweep.rs:1201-1208`) for the property it depends on.

`retire_by_chunk_id(Untrusted::Entry, 24, &[0,1,2,5], None)` retires the entry, marks the five
named positions plus the landed ones, deletes the record, ends the session and runs the past-grace
GC pass. The leg then reads the raw mark bytes at the two never-written named positions 3 and 4,
runs three GC passes each advancing the clock by `LATE_WRITE_DEADLINE_MILLIS + GRACE`, asserts both
marks are byte-identical, **then** puts a fragment at position 3, reads its mark back through the
rig (`mark_at`), asserts it carries an event and that the event is not a retirement token, runs
`reclaim_past_grace`, and asserts the late fragment is gone while the committed object's fragments
(session 90+24's RS(2,1) chunk on servers 0–2) are kept. The doc comment says it pins only the
covered case (a named position) and points at E3 and #1225 for the uncovered one.

## Red → green

Fast check: `timeout 1800 cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_ e3_`
(the project's gate runner is `./engine/xtask.sh ci` = `cargo xtask ci`, which has no single-test
subcommand, so I used `cargo test` under a `timeout` for the quick pass and the full gate once at
the end).

- **Green on base + patch:** 3 passed (E2, E3, the new leg).
- **Negation (the brief's demonstrated red):** removed the `event-may-await-write` arm
  (`crates/custodian/src/gc.rs:1084-1087`) → the new leg **FAILED**, E2 and E3 still passed:
  ```
  thread 'e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark'
  panicked at crates/custodian/tests/multipart_session_terminal.rs:1806:13:
  the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it,
  survives the setup's past-grace pass
  test result: FAILED. 2 passed; 1 failed
  ```
  That is where the doc comment now says it fails. Restored with
  `git checkout -- crates/custodian/src/gc.rs`; the patch does not include the negation.
- **After restoring:** `multipart_session_terminal` 45 passed, `gc_mark_sweep` 21 passed.

## Refute-your-own-test

- **(a) Genuine red?** Yes. With the event-class arm removed the leg fails at
  `multipart_session_terminal.rs:1806` (the mark at position 3 is gone). The slice has no
  production fix to revert; this negation is the red the brief asks for.
- **(b) Production path?** Yes. The walk is the production reaper/retirement step and GC is the
  production `reconcile_step` pass over a real `RedbMetadataStore`; marks are read back from that
  store. Only the D servers are the file's existing in-process double, and the late landing is a
  direct fleet insert, the same stand-in E2's `Late` wrapper uses.
- **(c) Fixture includes the fault?** Yes. The fault is a fragment landing at a delay no `W_write`
  bound covers. The fragment lands after the walk, after the record's deletion, after the session
  ended, after the setup's past-grace pass and after three more passes of
  `LATE_WRITE_DEADLINE_MILLIS + GRACE` each (≈ 363 s of clock in total). The never-written
  positions are in the fixture, not curated out. Limit: no finite test can show "kept forever"; a
  sweep with a timeout longer than ~363 s would still pass.

## Acceptance grep (0016, patched)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`

| Line | Hit | Verdict |
|---|---|---|
| 1350 | "`W_write` cannot cover it, because `W_write` bounds only the interval *after* authorization" | true as written: about a pause before authorization; no landing-time claim |
| 1353, 1355 | `W_repoint` sizing | fixed: "is accepted strictly inside its evidence's grace (accepted, not landed …)" |
| 1375, 1376 | "fragment-less marks … older than the late-write deadline is deleted" | fixed: inline "(as landed, not every such mark …)" |
| 1385 | X96 rule: listing taken after `orphaned_at + W_repoint + W_write + δ_clock` | true as written: the condition `gc.rs` applies to the marks it does sweep (`gc.rs:991-1000`); which marks it sweeps is now stated at 1402-1429 |
| 1389, 1390 | deadline is `W_repoint + W_write + δ_clock`; a pre-mark is legitimately fragment-less | true as written: `LATE_WRITE_DEADLINE_MILLIS` (`gc.rs:303`) |
| 1395 | "retains any fragment-less mark until … nothing would be retained past its grace" | fixed: inline "(as landed, a non-`reclaiming` mark carrying an event other than a retirement token is kept however old …)" |
| 1402, 1403, 1405, 1406 | the new #975 paragraph | fixed (new text) |
| 1437 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written: states the cleanup's purpose; whether it bounds teardown marks is qualified at 1376 and 1402-1429 |
| 1518 | `W_write` knob row | fixed |
| 1519 | `W_repoint` knob row | true as written: bounds a caller-side action |
| 1593 | position coverage, "the straggler's landing positions" | fixed: qualified to an entry that decodes with its placement intact |
| 1599 | retention bullet | fixed |
| 1613, 1623, 1625, 1627, 1630 | deadline bullet | fixed; 1625 "can land arbitrarily late after it" is the corrected claim |
| 1637 | residual (1) | fixed (new text) |
| 1843 | late-fragment failure row | fixed: assertion (b) is the retention observable |
| 1853 | caller-side-only failure row | fixed |
| 2587 | clock table, orphan grace | fixed: "accepted strictly before"; landing note |
| 2588 | clock table, fragment-write deadline | fixed: "accepted"; acceptance-not-effect note |
| 2658 | X49 | fixed: property (2) marked superseded; note with retention, both residuals, #1225 |
| 2695 | X87 | fixed: note; teardown marks kept; residual (1); #1225 |
| 2696 | X88 | true as written: "`W_write` cannot cover it — it bounds only the interval *after* authorization"; no landing-time claim |
| 2698 | X90 | true as written: names the cleanup's purpose |
| 2699 | X91 | fixed: note on which marks are kept and which swept |
| 2704 | X96 | true as written: a scenario plus the observation rule the code applies to swept marks |
| 2708 | X100 | fixed: note |
| 2770 | file-change list, `gc.rs` sweep bullet | fixed |
| 2785, 2787, 2788, 2789 | file-change list, `write.rs` bullet | fixed: "bounded in acceptance … not in effect"; retention; #1225 |
| 2979 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written: a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after its
grace, or is bounded in effect by `W_write` (the X49 sentence that did is marked superseded in the
same cell). No sentence says an event-carrying fragment-less mark is deleted on the deadline without
naming which kind; and no sentence claims the sweep deletes only marks no write can land under.
A second grep for the previous round's wrong phrasings
(`only when no write can still land|never sweeps|every structured, event-carrying|event-carrying`)
over all three files returns nothing.

## Ruled out / not done

- **Rewriting X49/X100 outright.** The brief says add notes and keep history. The inline
  "superseded / qualified by the note" markers stop the old sentence reading as a live claim.
- **Production rustdoc that repeats the old claim.** `gc.rs:200-201` (`W_WRITE_MILLIS`: "a
  fragment write lands within `W_write` … or not at all"), `gc.rs:249` ("the write it then
  authorizes lands within [`W_WRITE_MILLIS`]"), `gc.rs:320-321` (`G_ORPHAN_MILLIS`: "a fragment
  authorized before a fence lands within …"), and the module-doc heading `gc.rs:59` ("swept once no
  fragment can still land under it", the phrase finding 3 objected to). The brief puts production
  files out of scope, so I left them. **Follow-up worth filing** (or folding into #1225): change
  those to "is accepted within" and name the per-kind sweep.
- **Old `0016:` line cites inside code comments** (`0016:1547-1550`, `0016:1551-1576`, …) shift
  with this edit. Production files, out of scope; they still land inside decision 5's
  late-fragment argument.
- **Stale cites on 0016 lines this patch does not touch** (for example `write.rs:474-500` in the
  slot and owned-lease clock rows, and `write.rs:474-478` in the unchanged `write.rs` file-change
  line). Left alone to keep the diff to the #975 sites.

## Formatter and gate

- `cargo fmt --all -- --check`: clean. `typos` over the three touched files: clean.
- Full gate `./engine/xtask.sh ci` (= `cargo xtask ci`, run with `PDCA_WORKTREE` pointing at the
  worktree, under `timeout 3000`) on the final tree: **exit 0, "xtask ci: all checks passed"**,
  with the new leg in it (`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... ok`).
  `patch.diff` is byte-identical to `git diff` of that tree.

## Housekeeping

Scratch files are under `$PDCA_SCRATCH/pdca-builder-975-work/` (the 0016 replacement text, the
replacement script, the CI log). Per the harness rules I did not delete them.
