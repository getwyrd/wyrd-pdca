# Brief — issue 975 / post-deadline-publication-owner

> Do reads ONLY this file. #975 asks for a decision, and the human took it at Plan
> (2026-12-13): **for Alpha, document the gap truthfully and pin today's behaviour with a test;
> the gap's later owner is getwyrd/wyrd#1225 (reclaim by the deadline a fragment carries).**
> This slice writes no production code. Line numbers are getwyrd/wyrd @ `origin/main` `6a34d54`;
> re-locate them on your base.

- **Slug:** post-deadline-publication-owner
- **Track:** alpha
- **Kind:** documentation + regression pin
- **Defect:** proposal 0016 claims a property the landed code does not give, and credits the
  wrong mechanism for the one it does give. It says a fragment write authorized before a fence
  "can **not** land arbitrarily late" because `W_write` is an end-to-end deadline enforced at
  both ends (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1546-1576`; the knob
  row `:1480`; the clock-table rows `:2518-2519`; X49 `:2589`; X100 `:2639`), so
  `G_orphan > W_write + δ_clock` keeps every straggler evidenced. The storage contract that
  landed with #932 says otherwise: both ends judge the deadline *before* publishing, but the
  publishing step (a `rename`, an object `PUT`) can straddle it with no bound the store
  controls, and the store then answers `WriteEffect::Unknown` and leaves the bytes
  (`crates/traits/src/lib.rs:1128-1141`, rationale `:872-892`; `crates/chunkstore-fs/src/lib.rs:367`,
  `:403`). So `W_write` bounds **acceptance, not effect** (GC already says so,
  `crates/custodian/src/gc.rs:287-299`). What actually keeps a late multipart-part fragment
  evidenced today is that GC **never sweeps** a structured, event-carrying mark on the deadline
  (`event-may-await-write`, `gc.rs:1084-1087`, pinned by
  `crates/custodian/tests/gc_mark_sweep.rs` B(viii), `:1200-1210`), and the reaper's owned-staging
  walk writes exactly such marks over the full planned placement. Two residuals follow, and 0016
  names neither: (1) those marks are kept forever over positions where no fragment ever lands
  (an aborted upload's unwritten positions), so the `orphan:` ledger grows without bound; (2) a
  late fragment that lands, after the reaper's chunk-id listing, at a position the owned entry
  does not name is unmarked and kept forever. That happens when the entry's value will not decode
  (no position is known in advance; `crates/custodian/tests/multipart_session_terminal.rs`, E3,
  `:1757-1775`, "the stated residual") **and** when it decodes but its placement is damaged where
  the write went (`crates/custodian/src/retirement.rs:184-188`). The walk marks the positions the
  entry names plus the other fragments of its chunk the fleet listings find at that moment
  (`crates/custodian/src/retirement/sessions.rs:765-785`); a write to any other position after
  that listing escapes both. Both residuals are storage leaks, never data loss.
- **Success criterion:** (1) Proposal 0016 (`status: draft`, so editable) is made consistent at
  **every** site that makes the deadline claim or its corollaries:
  - the late-fragment argument (`:1546-1576`), the `W_write` knob row (`:1480`), the clock-table
    rows (`:2518-2519`), X49 (`:2589`), X100 (`:2639`);
  - the late-fragment row of the required-observables table (`:1776`), whose assertion (b) — the
    fragment write is `W_write`-bounded so it cannot land at or after its position's grace — is
    rewritten to the observable the code gives (the late fragment lands on an `orphan:`-covered
    position, which GC keeps because the mark carries an event);
  - the file-change list's late-fragment bound (`:2712-2719`: "bounded by the fail-closed
    `W_write` write deadline … so no straggler lands unevidenced");
  - the fragment-less mark sweep (`:1368-1390`) and X87 (`:2626`), which say GC deletes a
    fragment-less mark once it is older than the late-write deadline: qualified to what `gc.rs`
    does — it sweeps such a mark only when no write can still land under it, and keeps every
    structured, event-carrying, non-`reclaiming` mark (`event-may-await-write`, `gc.rs:1084-1087`,
    reasoning at `:287-299`), which is why the reaper's teardown marks over never-written
    positions stay (residual 1).
  At those sites 0016 states that the fragment-write deadline bounds *acceptance* at both ends,
  not when the bytes land; that a late landing at a marked position stays evidenced because the
  reaper's event-carrying marks are never swept on the deadline (citing `gc.rs` and B(viii)); the
  two residuals above, each called a leak, never a loss, with residual (2) covering both the
  undecodable entry and the damaged-but-decodable placement; and getwyrd/wyrd#1225 as the owner
  that closes them. **Acceptance check:** after the edit, no sentence of 0016 says or implies that
  a fragment cannot land arbitrarily late, cannot land at or after its grace, or is bounded in
  *effect* by `W_write`; and none says an event-carrying fragment-less mark is deleted on the
  deadline. Do greps 0016 for `arbitrarily late`, `cannot land`, `can not land`, `W_write`,
  `straggler`, `fragment-less` and `late-write deadline`, reads every hit, and lists in
  `build-notes.md` each hit with "fixed" or "true as written, because …". (2) The architecture risk register
  (`docs/design/architecture/10-quality-risks-glossary.md` §11, table at `:36`) gains one row for
  this gap naming #1225. (3) A new test leg in `crates/custodian/tests/multipart_session_terminal.rs`
  passes: an aborted session's owned entry is retired by the reaper walk (the E2 setup,
  `retire_by_chunk_id`, `:1677`), then GC runs several passes with the clock advanced far past
  `LATE_WRITE_DEADLINE_MILLIS + G_orphan` (as E3 advances it, `:1766-1769`), and only **then** a
  fragment lands at a position the entry named. It finds the walk's mark — read back through the
  rig — and is gone after the grace, while the committed object's fragments on the same servers
  are kept. This is the late landing 0016 now describes, at a delay no `W_write` bound covers. It
  pins the covered case only (a named position); the uncovered case is residual (2), already
  pinned for the undecodable entry by E3, and the new leg's doc comment says so rather than
  claiming more.
- **Falsifiability:** the doc change has no red; the test leg pins behaviour the base already has,
  so it is green on the base (posture below). Its red is **demonstrated** by negation: Do
  temporarily removes the event-class arm of the mark sweep (`gc.rs:1084-1087`, the
  `event-may-await-write` keep) and records in `build-notes.md` that the new leg then fails (the
  mark is swept during the long GC passes, and the late fragment lands unmarked and is kept), then
  restores it. The patch ships without the negation. On the in-process custodian rig the test
  already uses; no external environment.
- **Invariant to restore:** what the design record says about a late-landing fragment is what the
  code does: every claim 0016 makes about when a fragment can land, and what evidences it, is
  backed by a mechanism on `main` (cited), and every case that mechanism does not cover is named as
  a residual with an owner (`docs/principles.md`: a stated invariant must be sourced, not asserted).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** independent of every other bundle in this batch (511's children touch no file
  this slice does). Open #1122 also edits proposal 0016, at `:1726-1728` (the lease promise), a
  different section — no overlap expected, but rebase over it if it lands first. Plan-cap
  override: the human put 975 in over the alpha cap (6/6, then 7/6 with #511) in the Plan session
  of 2026-12-13.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** edit proposal 0016 at every site the criterion lists (and any further hit the
  acceptance grep turns up that makes the same claim) so the late-fragment argument is true of
  the landed code; add the risk-register row; add the one test leg. Keep 0016's own
  voice and structure (the X-row tables stay tables; add a note to X49 and X100 rather than
  deleting their history). / out of scope: any production change — GC, the reaper, the storage
  servers and the `ChunkStore` contract stay as they are; implementing or designing #1225's
  reclaim-by-deadline (it needs its own design note); the ledger-growth bound itself; #1122's
  0016 edits; #825 and #1100 (other writers' late-landing gaps, already owned).
- **Repro instruction:** read `0016:1554-1576` ("it can **not** land arbitrarily late") against
  `crates/traits/src/lib.rs:1128-1141` ("on a hung device it can straddle the deadline … returns
  `Unknown` rather than `Ok(())` … The bytes, if any, stay where they are").
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/multipart_session_terminal.rs` (a new leg appended beside
  E2/E3; it needs that file's rig)
- **Verification posture:** (a) net-new coverage. The slice changes documentation and adds a test
  that pins behaviour already on `main`, so the test is green before and after; C4-verify's red
  leg cannot apply (no production change to revert) and it degrades to green-only. The red is the
  demonstrated negation in Falsifiability, recorded in `build-notes.md`. What is built and
  exercised at Check: the test leg, run by `cargo xtask ci`. Nothing is deferred off-Check.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites: the E2 and E3 legs (`crates/custodian/tests/multipart_session_terminal.rs:1746-1775`)
  for the late-landing rig, the clock advance and the kept/gone assertions; the B(viii) leg
  (`crates/custodian/tests/gc_mark_sweep.rs:1200-1210`) for the property the new leg depends on.
- **Prior-art check (triage cycles):** searched getwyrd/wyrd issues and PRs (all states) for
  "late landing", "straddle deadline", "stranded fragment", "unreferenced unmarked", "reclaim
  deadline", and by path (0016, `gc.rs`, `crates/traits/src/lib.rs`): no PR touches the 0016
  claim. Related and open: #825 (staged re-place pre-marks), #1100 (in-place repair), #723
  (placement CAS strand), #566 (grace is a lease-derived floor), #1122 (other 0016 corrections).
  The owner issue did not exist; filed at this Plan as getwyrd/wyrd#1225.
- **Disposition hint:** likely-fix

Plan-review response: both findings accepted and the brief revised (2026-12-13). (1) Residual (2)
now covers a late write at any position the walk did not mark — the undecodable entry and the
decodable entry with a damaged placement (`retirement.rs:184-188`) — and the new test leg is
stated to pin only the covered, named-position case. (2) The criterion now lists the further 0016
sites that repeat the claim (`:1776`, `:2712-2719`) or its corollary about sweeping fragment-less
marks on the deadline (`:1368-1390`, X87 `:2626`), with an acceptance grep whose every hit Do
accounts for in `build-notes.md`.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/custodian/tests/multipart_session_terminal.rs:1790-1791`: the doc comment says that under the negation "the mark is swept during the long passes and the first assertion fails". That is not what happens. With the arm removed, the leg panics at `:1802` (`"the walk marked FragmentId { chunk: 24007, index: 3 } on 3"`), before any long pass runs. The cause: `retire_by_chunk_id` already calls `reclaim_past_grace` (`:976-985`), which advances the clock 60_001 ms, and that is past `LATE_WRITE_DEADLINE_MILLIS` = 41_000 (`gc.rs:215,231,244`). So the three "past every deadline" passes (`:1806-1809`) are not what turns the leg red; it fails the same way without them. The pin is still valid. Fix the comment so it says the mark is already swept during the setup's grace pass and the capture at `:1802` fails.; The new citations do not match this base. Twelve added lines cite `gc.rs:1084-1087` as the `event-may-await-write` keep (0016:1402, 1497, 1597, 1813, 2555, 2556, 2626, 2663, 2667, 2676, 2738, 2757). On this tree, those lines are `commit_sweep`'s doc comment; the arm is `gc.rs:1044-1047`. `gc.rs:1060-1088` (0016:1405, "past the deadline it sweeps only…") points at the end of the loop and that same doc comment; the arms are `gc.rs:1020-1050`. The rewritten sentence at 0016:1591 again places the inclusive-`≥` grace check at `gc.rs:171-176`, but that range is a batch-size doc comment; the check is `gc.rs:767-771`. The rewritten 0016:1578 and 0016:2754 cite `AGENTS.md:181-183` for *await discipline*, but that range is *grammar strictness*; await discipline is `AGENTS.md:196`. The brief said "re-locate them on your base", and the whole point of #975 is that claims must be sourced.; 0016:1397 (and the inline note at 0016:1373-1374) says "As landed, the sweep deletes a fragment-less mark **only when no write can still land under it**". `gc.rs` says the opposite for one class. A retirement drain's mark is swept once its `retire:bytes:` obligation is gone, even though "a write that may still be unsettled there is a compensated attempt's … or such an in-place repair's", and "a publication that straddles its deadline by longer lands after the sweep and leaves its fragment unmarked" (`gc.rs:975-988`). Legacy marks have a similar documented exception (#1100, `gc.rs:276-285`). This repeats the defect class #975 exists to remove: a design claim the code does not give. (The brief's own criterion text used this phrase, so the builder copied it.) Reword to what `gc.rs` does: the sweep keeps marks whose writer may still be publishing and has not settled, and sweeps a drained retirement's mark accepting that a straddling write lands unmarked — kept, never lost.; "GC keeps **every** structured, event-carrying, non-`reclaiming` mark however old" (0016:1401-1402, 0016:1596) and "never sweeps an event-carrying mark on the deadline" (the knob row at 0016:1497, the risk row at `docs/design/architecture/10-quality-risks-glossary.md:45`, the test doc at `multipart_session_terminal.rs:1785`) are false as written. A retirement drain's mark is structured, non-`reclaiming`, and carries an event (its retire token). `gc.rs:1037-1043` sweeps it once its obligation is gone, and that arm runs before the event arm. 0016:1401 and 0016:1404 contradict each other within three lines. The class actually kept is "an event that is not a retirement token" — the owned walk's `<upload-id>:<epoch>` or a repoint nonce (`crates/core/src/metadata/orphan.rs:124-126`). The late-fragment argument still holds, because the owned walk's event is never a token, but each sentence should name the right class.; The headline invariants still claim the property the patch now says is missing. 0016:1803-1804 (decision 5's "Invariant preserved. (2) — the residue of a failed in-flight part is garbage-with-a-sound-reclamation-path within `W_session`") sits directly above the failure-table row the patch rewrote (0016:1813). Residual (2), a late fragment with no mark and no record, kept forever, has no reclamation path. Residual (1), marks kept forever, is not bounded by `W_session`. The same applies to 0016:870-873 (every durable byte classifiable, "fourth category … closed") and 0016:2287-2289 ("no residency is unbounded"). These lines are not hits for the brief's grep, but they say what the brief's invariant forbids: a stated property with no mechanism behind it. Each needs a one-clause exception naming the #975 residuals and #1225.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1397`: The new claim that GC sweeps a fragment-less mark **only when no write can still land under it** overstates the implementation. Retirement-token marks are structured, event-carrying, non-`reclaiming` marks too, but `crates/custodian/src/gc.rs:1037` sweeps them after their obligation disappears. The source explicitly permits a compensated attempt's or in-place repair's publication to land after that sweep and remain unmarked (`crates/custodian/src/gc.rs:983`); B(ix) pins the retirement-mark exception (`crates/custodian/tests/gc_mark_sweep.rs:1264`). Listing that exception at line 1405 does not reconcile the blanket guarantee or the adjacent “every structured” retention claim. Qualify these new statements, including their repetitions in X87 and the file-change list, to distinguish the owned-walk marks retained indefinitely from drained retirement marks whose removal still admits a late-landing leak. This requires a documentation correction, not a production change to the deferred paths.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Qualify the remaining deadline-driven pre-mark deletion account in decision 4.2 and X88 — it contradicts indefinite retention and leaves the brief's no-overclaim criterion unmet (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1347`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2696`, `crates/custodian/src/gc.rs:1044`).; **The `gc.rs` line citations are still wrong on this base. This is the same finding the iteration-1 carry-forward raised, and it is not fixed.** Every new `gc.rs` citation past line 302 is exactly 40 lines too high. `gc.rs:1084-1087` is cited 13 times as the `event-may-await-write` keep (0016:1424, 1518, 1601, 1843, 1853, 2587, 2588, 2658, 2695, 2699, 2708, 2770, 2790). On the target, `crates/custodian/src/gc.rs:1084-1087` is `commit_sweep`'s doc comment ("An `Err` ends the pass…"). The arm is `gc.rs:1044-1047`. The same +40 shift breaks the other new citations: `gc.rs:1077-1083` for the retirement-drain arm (0016:1414, 2699) should be `:1037-1043`; `gc.rs:1063-1090` for "its arms" (0016:1408) should be `:1020-1050`; `gc.rs:1002-1040` for "its rules" (0016:1407) should be `:962-999`; `gc.rs:1012-1028` for the accepted late landing (0016:1419, 2695, 2770) should be `:972-988`; and `gc.rs:806-813` for the inclusive `≥` grace check (0016:1628, 2587) points at the expired-pending `None` arm, when the check is `gc.rs:766-771`. The citations below line 302 (`:60-63`, `:277-285`, `:287-302`) are correct. A constant +40 shift suggests the builder read a different `gc.rs` revision than the harness's pre-fix base. Either re-locate the citations on the base the PR targets, or confirm that base and re-run Check on it. Today the patch's central citation, the one #975 exists to make honest, points at unrelated text.; **The headline invariant exceptions leave out the leak the patch itself now documents.** The new decision 4.2 paragraph (0016:1414-1420) says a compensated attempt's straddling publication can land after GC swept its drained retirement mark, and is then "left unmarked, and GC keeps it" (`gc.rs:983-988`). That fragment is residue of a failed in-flight part (decision 5 rule 2, 0016:1648), and nothing reclaims it. But the three exceptions the patch adds name only "the two late-fragment residuals rule 1 names": 0016:873-876, 0016:1831-1834 and 0016:2318-2321. Decision 4 rule 2 is also untouched: "There is therefore no instant at which a durable byte is both unprotected and unevidenced — invariant (2) restated" (0016:1128-1129). Residual (2) and the compensated-attempt leak are both exactly such bytes. The fix is to add the compensated-attempt leak to each exception and give 0016:1128 the same one-clause qualifier. This is the headline-invariant class iteration 1 raised; these sites were missed.; **Blanket class statements are still contradicted within the same sentence or cell** (the iteration-1 class, reworded but not removed). 0016:1377 says "one whose writer may still be publishing is kept however old". X87's bold note (0016:2695) says "as landed, the sweep keeps a mark whose writer may still be publishing". The file-change list (0016:2770) says "not a mark whose writer may still be publishing: … while a retirement drain's mark is swept …, accepting that a straddling write then lands unmarked". Each statement then names the case it gets wrong: a compensated attempt's writer may still be publishing, and its mark is swept (`gc.rs:983-988`, arm `:1037-1043`). Separately, "the reaper's marks" and "The reaper's teardown marks are of the last kind" (0016:1426, 1518, 1596, 2789; risk row `docs/design/architecture/10-quality-risks-glossary.md:45`) name the wrong class. An Abort teardown also marks `part:` records under the session's `retire:bytes:` token `s:<id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`; the test file's `teardown()` at `crates/custodian/tests/multipart_session_terminal.rs:1102-1108`, used by `retired_under` at `:1665-1669`). The sweep removes those marks once their obligation drains. The late-fragment argument is unaffected, because a `part:` chunk's fragments all land before its commit (`crates/custodian/src/retirement.rs:183`). But the class that is actually kept is "the owned-staging walk's marks" (`<upload-id>:<epoch>`), and the sentences should say that.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1407`: Re-ground the new GC citations on the supplied target. The thirteen references to `gc.rs:1084-1087` point into `commit_sweep` error-handling documentation; the `event-may-await-write` arm is actually at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1414 is at `crates/custodian/src/gc.rs:1037`, its late-publication rationale cited at line 1419 is at `crates/custodian/src/gc.rs:983`, and the inclusive grace check cited at line 1628 is at `crates/custodian/src/gc.rs:767`. The sweep overview's ranges at lines 1407–1408 also miss the described rules/arms. Correct these references throughout the changed prose and tables so readers can verify the documented mechanism against the code.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1473-1475` still says, unqualified: "So every mark this protocol writes has a deleter whether or not its position is ever written". This closes the very paragraph whose sweep the patch qualifies. It contradicts residual (1), which the patch states 20 lines earlier at `0016:1449-1453` (the owned-staging walk's marks over never-written positions are "kept, not swept") and again at `0016:1664-1667`. It also fails the brief's acceptance check ("none says an event-carrying fragment-less mark is deleted on the deadline"). It slipped past because none of the brief's grep words appear in it. The code cites this exact sentence as the source for "nothing else would ever delete one" (`crates/custodian/src/gc.rs:977`, as `0016:1406-1408` on the base). Fix: give it the same #975 qualifier the other sweep sentences got. The owned-staging walk's marks have no deleter until #1225.; `0016:1453-1457` (new text) says a teardown's marks over committed `part:` records are swept once the obligation drains, and that "no late landing is possible there, since a `part:` record commits only after every write of its chunk was answered `Ok`". That is false for writes made *after* the record committed. Here is a concrete case:; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1444`: Re-ground the added GC citations on the supplied target. The cited `gc.rs:1084-1087` is `commit_sweep` error-handling documentation; the `event-may-await-write` retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1434 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1438 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1658 is at `crates/custodian/src/gc.rs:767`. The sweep overview ranges at proposal lines 1426–1427 also miss the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — **X96 is the one acceptance-grep hit still left unqualified, and the patch's own residual (3) contradicts it.** `0016:2765` (X96, unchanged; it contains `W_write`, one of the brief's grep words) says outcome (a), "unreferenced and unevidenced", is closed by making the sweep wait for a listing taken after `orphaned_at + W_repoint + W_write + δ_clock`. That implies such a listing proves the position stays empty. Here is a case that breaks it, taken from the patch's own text at `0016:1690-1697` and its X91 note at `0016:2760`. A staged re-place rebuilds a committed part's fragment in place, with no mark of its own. Abort's teardown then marks that position under `s:<id>:<epoch>`, and the obligation drains. A post-deadline listing shows the position empty, and `gc.rs:1037-1043` sweeps the mark. The straddling publication then lands with no mark and no record: X96's outcome (a). The patch added a #975 note to X87, X88 and X91 but not to X96. Fix: add the same one-line note to X96. The post-deadline listing licenses the delete only for marks written after their fragment, or for a drained retirement's mark, which accepts the late landing (residual (3), #1225). Marks written ahead of their fragment are kept.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1445`: The added GC citations still point to unrelated code on the supplied target. `gc.rs:1084-1087` documents `commit_sweep` error handling; the cited retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1435 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1439 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1673 is at `crates/custodian/src/gc.rs:767`. The sweep overview at proposal lines 1429–1430 also misses the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — **Residual (3) is narrowed to the teardown, but the same leak follows any retirement of a committed part.** Two places name only the teardown: `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1699-1701` ("The teardown that retires the part later marks that position under the session's token") and the risk row (`docs/design/architecture/10-quality-risks-glossary.md:45`, "the teardown's drained mark"). Two other retirements carry a retirement token and drain the same way. A client re-upload of the part number installs a `{chunks}` obligation for the prior part (`crates/core/src/multipart/commit.rs:13`), under the token `s:<id>:<E>:<n>:<attempt>` (`crates/core/src/multipart/keys.rs:727-734`). A Complete that leaves the part unnamed installs `retire:bytes:{parts}`. A concrete failing case:. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
