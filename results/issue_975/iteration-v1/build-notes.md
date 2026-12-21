# Build notes — issue 975 / post-deadline-publication-owner

Target: getwyrd/wyrd @ `main` `6a34d54` (worktree `/home/eddie/wyrd/wyrd.pdca-wt-l1`). Line
numbers below are on the patched tree unless marked "base".

## What changed

No production code. Three files:

1. **`docs/design/proposals/draft/0016-multipart-commit-protocol.md`** — every site that claimed
   `W_write` bounds when a late fragment *lands*, or that GC deletes an event-carrying
   fragment-less mark on the deadline, now says what the code does:
   - Decision 5 late-fragment argument (`:1563-1620`, base `:1546-1583`): rewritten as three
     bullets plus residuals. "Position coverage" kept (qualified to an entry that decodes with its
     placement intact); "A landing deadline the grace window covers" became "The fragment-write
     deadline bounds acceptance, not effect" (both ends judge before publishing; the publishing
     step can straddle → `WriteEffect::Unknown`, cites `crates/traits/src/lib.rs:1128-1141`,
     `:872-892`, `crates/chunkstore-fs/src/lib.rs:367`, `:403`, `gc.rs:287-299`); new
     "Retention" bullet (`event-may-await-write`, `gc.rs:1084-1087`, B(viii), the new E2 leg);
     new "Residuals" bullet naming (1) unbounded ledger and (2) unmarked late landing — both the
     undecodable entry (E3) and the damaged-but-decodable placement (`retirement.rs:184-188`,
     `retirement/sessions.rs:765-785`) — each called a leak, never a loss, owner #1225. The
     closing "coverage-plus-deadline mechanism an ordinary streaming write relies on" sentence was
     narrowed to position coverage only, because I could not source that ordinary writes rely on
     retention.
   - Fragment-less mark sweep (`:1370-1410`): inline qualifier on "is deleted" (`:1373-1374`), on
     "nothing is retained past its grace" (`:1392-1393`), and a new paragraph (`:1398-1410`)
     stating what `gc.rs:1060-1088` sweeps and keeps, and that teardown marks stay (residual 1).
   - `W_repoint` paragraph (`:1350-1352`): "lands strictly inside its evidence's grace" →
     "is accepted strictly inside … (accepted, not landed … #975)".
   - `W_write` knob row (`:1497`), failure-mode rows (`:1813` late fragment, rewritten to the
     retention observable; `:1823` caller-side-only, rationale qualified), clock table rows
     (`:2555`, `:2556`), X49 (`:2626`), X87 (`:2663`), X91 (`:2667`), X100 (`:2676`): each gains a
     "Note (#975)" and, where the old sentence would otherwise still assert the false property,
     an inline "*(superseded / qualified by the #975 note that ends this cell)*" marker. History
     kept, per the brief's scope.
   - File-change list: `write.rs` bullet (`:2752-2759`, base `:2712-2719`) and the `gc.rs`
     fragment-less sweep bullet (`:2738`).
2. **`docs/design/architecture/10-quality-risks-glossary.md:45`** — one §11 risk row naming #1225.
3. **`crates/custodian/tests/multipart_session_terminal.rs`** — new leg
   `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
   (`:1779-1825`), import of `LATE_WRITE_DEADLINE_MILLIS` (`:127`), one sentence in the module doc
   (`:48-51`).

## The test leg

Peer callsites used: `retire_by_chunk_id` (`:1677`) with `Untrusted::Entry`, session 24, landed
`[0,1,2,5]`, no in-run late landing. After it returns (entry retired, marks at all five named
positions, past-grace GC already run, session ended), the leg reads the raw mark bytes at the two
never-written named positions 3 and 4, runs three GC passes each advancing the clock by
`LATE_WRITE_DEADLINE_MILLIS + GRACE` (as E3 does with `LATE_WRITE + GRACE`), asserts both marks
are byte-identical, **then** puts a fragment at position 3, reads its mark back through the rig
(`mark_at`), runs `reclaim_past_grace`, and asserts the late fragment is gone and the committed
object's fragments (session 90+24's RS(2,1) chunk on servers 0–2, recomputed with
`positions(chunk(...))` because `retire_by_chunk_id` does not return them) are kept. The doc
comment says it pins the covered case only and points at E3/#1225 for the uncovered one.

I used `LATE_WRITE_DEADLINE_MILLIS` from `wyrd_custodian::gc` rather than the file's local
`LATE_WRITE` const so the advance is tied to the production constant.

## Red → green

Runner: the only configured runner is `./engine/xtask.sh ci` (`cargo xtask ci`, the whole gate).
For the fast red/green check I ran the single test file with a timeout wrapper
(`timeout 1500 cargo test -p wyrd-custodian --test multipart_session_terminal e2_`), then the
full `./engine/xtask.sh ci` once over the final tree (result below).

- **Green on base + patch:** both E2 legs pass (2 passed, 0 failed).
- **Negation (demonstrated red):** removed the `event-may-await-write` arm
  (`crates/custodian/src/gc.rs:1084-1087`) → the new leg **FAILED**, panicking at
  `multipart_session_terminal.rs:1800` ("the walk marked … on 3"; that line is `:1803` in the final file, after I added three lines to the module doc). Restored with
  `git checkout crates/custodian/src/gc.rs`; the patch does not include the negation.
  Honest detail: the failure fires *earlier* than the brief predicted. `retire_by_chunk_id`
  already ends with `reclaim_past_grace` (clock + `GRACE + 1` = 60 001 ms, which is past the
  41 000 ms late-write deadline), so without the keep the fragment-less marks at 3 and 4 are
  swept during that first past-grace GC pass, before the three long passes. Same arm, same
  property (an event-carrying fragment-less mark swept on the deadline), so the late fragment
  would then land unmarked and be kept; the leg just catches it at the first read.

## Refute-your-own-test

- **(a) Genuine red?** Yes — with the `event-may-await-write` arm removed the leg fails at the mark pre-read
  (`:1803` final; mark gone). There is no production fix to revert (doc-only slice); this negation is the red
  the brief asks for.
- **(b) Production path?** Yes — the walk is the production `reconcile_step` reaper/retirement
  path and GC is the production `reconcile_step` GC pass over a real `RedbMetadataStore`; the
  marks are read back from that store. Only the D servers are the file's existing in-process
  double.
- **(c) Fixture includes the fault?** Yes — the late fragment lands after the walk, after the
  record's deletion, after the session ended, and after GC passes totalling
  3 × (41 000 + 60 000) ms beyond the grace: a delay no `W_write` bound covers. The fault the
  doc describes is exactly that delay.

## Acceptance grep (0016)

`grep -n -i -E 'arbitrarily late|cannot land|can not land|can \*\*not\*\* land|W_write|straggler|fragment-less|late-write deadline'`
on the patched 0016. Every hit:

| Line | Hit | Verdict |
|---|---|---|
| 1347 | "`W_write` cannot cover it, because `W_write` bounds only the interval *after* authorization" (repoint pause) | true as written — about the pre-authorization pause, no landing claim |
| 1350, 1352 | `G_orphan > W_repoint + W_write + δ_clock` … "is accepted strictly inside its evidence's grace (accepted, not landed …)" | fixed (was "lands strictly inside") |
| 1372-1374 | "fragment-less marks … older than the late-write deadline is deleted … *(as landed, only when no write can still land under it …)*" | fixed (qualified inline) |
| 1381 | "listing … taken after `orphaned_at + W_repoint + W_write + δ_clock`" | true as written — X96's observation rule, which the code still applies to the marks it does sweep |
| 1385-1386 | "deadline is `W_repoint + W_write + δ_clock` … pre-mark is legitimately fragment-less" | true as written — the deadline value is `LATE_WRITE_DEADLINE_MILLIS` (`gc.rs:303`) |
| 1391 | "retains any fragment-less mark until … so, as designed, nothing would be retained past its grace *(as landed, an event-carrying mark is kept however old …)*" | fixed |
| 1397, 1398, 1400, 1401 | the new #975 paragraph | fixed (new text) |
| 1416 | "the fragment-less-mark cleanup that is supposed to bound this very namespace" | true as written — states the cleanup's purpose; whether it bounds teardown marks is now qualified above |
| 1497 | `W_write` knob row | fixed ("accepted within `W_write`", acceptance-not-effect note, retention, residuals, #1225) |
| 1498 | `W_repoint` knob row | true as written — bounds a caller-side action, no landing claim |
| 1571, 1577, 1587, 1589, 1590, 1593, 1595, 1610 | rewritten late-fragment argument | fixed; 1589 "can land arbitrarily late after it" is the corrected claim |
| 1813 | late-fragment failure-mode row | fixed (assertion (b) is now the retention observable) |
| 1823 | caller-side-only failure-mode row | fixed (refusal bounds acceptance; straggler evidenced by retention) |
| 2555 | clock table, orphan grace | fixed ("accepted strictly before"; landing note) |
| 2556 | clock table, fragment-write deadline | fixed ("accepted"; acceptance-not-effect note) |
| 2626 | X49 | fixed (property (2) marked superseded; note with retention + both residuals + #1225) |
| 2663 | X87 | fixed (qualified marker + note: teardown marks kept, residual 1, #1225) |
| 2664 | X88 | true as written — "`W_write` cannot cover it — it bounds only the interval *after* authorization"; no landing-time claim |
| 2666 | X90 | true as written — "fragment-less-mark cleanup that is supposed to bound this very namespace" (purpose) |
| 2667 | X91 | fixed (note: event-carrying marks incl. pre-marks kept; deadline sweeps only legacy/`reclaiming`/drained-retirement) |
| 2672 | X96 | true as written — "a fragment lands … still inside its authorized deadline" describes a scenario; the observation rule still applies to swept marks |
| 2676 | X100 | fixed (qualified marker + note) |
| 2738 | file-change list, `gc.rs` sweep bullet | fixed (event-carrying marks kept, `gc.rs:1084-1087`, #975) |
| 2753, 2755, 2756 | file-change list, `write.rs` bullet | fixed ("bounded in acceptance … not in effect"; retention; #1225) |
| 2947 | iteration list naming "the fragment-less orphan-mark sweep (X87)" | true as written — a name in a changelog list |

After the edit no sentence says a fragment cannot land arbitrarily late, cannot land at or after
its grace, or is bounded in effect by `W_write` (the X49 sentence that did is now explicitly
marked superseded in the same cell); and no sentence says an event-carrying fragment-less mark is
deleted on the deadline without the "as landed" qualifier.

## Ruled out / not done

- **Rewriting X49/X100 outright** — the brief says add notes, keep history. I added inline
  "superseded/qualified by the note" markers instead so the old sentence is not read as a live
  claim (the acceptance grep would otherwise still hit it as a claim).
- **Editing the production doc comments in `crates/custodian/src/gc.rs`** — `W_WRITE_MILLIS`'s
  doc (`gc.rs:200-201`, "a fragment write lands within `W_write` of the instant its writer
  authorized it, or not at all"), `gc.rs:249` ("the write it then authorizes lands within [`W_WRITE_MILLIS`]") and `G_ORPHAN`'s
  doc (`gc.rs:320`, "a fragment authorized before a fence lands within …") repeat the old claim in rustdoc. The brief puts production
  files out of scope ("GC … stay as they are"), so I left them. **Follow-up worth filing** (or
  folding into #1225): correct those two rustdoc sentences to "is accepted within".
- **Line-number currency for the old `0016:` cites inside code** — several code comments cite
  `0016:1547-1550`, `0016:1551-1576`, `0016:1557-1564`; this edit shifts those lines. Out of scope
  (production files); the anchors still land inside decision 5's late-fragment argument.

## Housekeeping

An earlier shell command of mine hung on a stray `cat` and I killed it; it left an empty file
`$PDCA_SCRATCH/pdca-builder-975-new1.txt` (and the gate log
`$PDCA_SCRATCH/pdca-builder-975-ci.log`). Both are under the harness scratch root; per the
harness rules I did not `rm` them.

## Gate

`./engine/xtask.sh ci` (= `cargo xtask ci`) over the final tree: **exit 0, "xtask ci: all checks passed"**, including
the new leg (`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark ... ok`).
`cargo fmt --all -- --check` and `typos` over the three touched files also pass locally.
