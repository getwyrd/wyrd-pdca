# core,custodian: route unlink and supersede through one retirement obligation behind the cleanup marker (636.6c-3) — issue 1014 child-3

> Child 3 of 3 of #1014's split. Do reads ONLY this file. Keep the `- **Label:** value` lines.
> The design is normative in proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: read **decision 4** rule 1
> (`0016:1079-1106`, the routing) and the batch budgets before writing code. Citations are
> verified on `f54db83` (#1013's PR head); this child's base also carries child-1 (the cleanup
> marker and its gate reading) and child-2 (destination pre-marks), so re-locate every anchor.
>
> **Base.** Do builds on `main` plus #1013's published head (`f54db83`, getwyrd/wyrd PR #1082,
> which carries #1062's drain) plus #1084 and #1083, folded in by the two waves before this one.
> `main` alone (`57aefe0`) has no retirement drain, no `crates/custodian/src/retirement/marks.rs`
> and no retirement leg in `reconcile_step`. #1013 reaches the base only if PR #1082 has merged
> into `main`, or if `1013` is named in the same `pdca flow` command (the run then carries it
> onto its integration line before wave 0); otherwise the driver holds this bundle rather than
> build it on `main` (`src/pdca_harness/flow.py`, `_runnable`, #646/#647). **Check the base
> before writing code, and compile the red leg there:** `retirement/marks.rs` exists and
> `reconcile_step` calls `retirement::reconcile` (`crates/custodian/src/reconciliation.rs:159-172`
> on f54db83); child-1's marker and GC's gate reading are present; the committed movers
> pre-mark their destinations (child-2). If any is missing, stop and say so in
> `build-notes.md`. Do not write the drain, the cleanup, the marker or the move rule yourself:
> they are other bundles' work.
>
> **Re-checked 2026-12-09 on `be363db`** (`origin/main`), for the anchors the plan review touched.
> PR #1082 has merged (`eb65083`), so `main` now carries the drain. `metadata.rs` and
> `multipart.rs` were split into modules (`298afbc`, `73891a5`): `unlink` is
> `crates/core/src/metadata/ops.rs:133` (segmented refusal `:167-169`),
> `commit_chunk_map_superseding` `:253`, `_leased` `:452` (lease guards `:501-503`);
> `write::commit_overwrite` (`crates/core/src/write.rs:323-343`) always takes the leased path;
> `MAX_BATCH_OPS` is `crates/core/src/multipart/knobs.rs:249`, `MAX_BATCH_BYTES` `:210`; GC's
> expired-lease arm is `crates/custodian/src/gc.rs:721-748`, `ExpiredPendingPolicy` `:375`, its
> `Defer` arm `:483-485`. Older anchors below are on `f54db83`; re-locate them.
>
> **The two rules this child keeps:** the routing flips only where the deployed custodian already
> drains (#1062, on the base), and only while child-1's marker is valid (0016 X111). The
> discontinued #636 patch flipped the routing with no drain dispatched: deleting a 30-chunk
> RS(6,3) object left all 270 fragments on disk for good.

- **Slug:** retirement-routing-unlink-supersede
- **Track:** alpha
- **Kind:** enhancement (design proposal 0016, decision 4)
- **Defect:** `unlink` writes every orphan mark inline in its delete batch and refuses a segmented
  object (`crates/core/src/metadata.rs:2143-2195`, refusal `:2174-2179`);
  `commit_chunk_map_superseding{,_leased}` do the same for the prior map (`:2263-2308`,
  `:2462-…`). Past 55 chunks at RS(6,3) that batch exceeds the protocol's `MAX_BATCH_OPS` (500,
  `crates/core/src/multipart.rs:5926`): a 100-chunk object's unlink is 904 operations, a maximal
  object's marks exceed the transaction envelope (`0016:1091-1096`), and a segmented object
  cannot be deleted or overwritten at all. 0016 moves this fan-out to one
  `retire:bytes:g:<inode>:<version>` obligation the drain marks (`0016:1081-1106`), as multipart
  Complete already does for the prior it supersedes (`crates/core/src/multipart/complete.rs:1904-1911`).
  Round 3 of #1014 found three ways such an obligation goes wrong, all also live in Complete's
  path today: a segmented generation retired by its group alone, with a `seg:` row missing,
  drains "complete" across the hole and leaks that row's fragments for good; a flat chunk with a
  wrong-length placement becomes an obligation the drain refuses for ever
  (`Rule::Committed`, `crates/custodian/src/retirement/marks.rs:940-945`), after the inode that exposed it
  is gone; and GC's expired-lease arm reclaims a fragment that is unreferenced and not yet marked
  at once, with no grace, when its chunk holds an expired `pending:` entry
  (`crates/custodian/src/gc.rs:713-739`, under `ExpiredPendingPolicy::Reclaim`, `:367-375`).
- **Success criterion:** A NEW test file `crates/custodian/tests/retirement_routing.rs`, over
  `RedbMetadataStore::in_memory()` and a placement-aware chunk-store double, driving the cleanup,
  the drain and GC **through `reconcile_step`** with the deployed contexts
  (`crates/server/src/custodian.rs:397`); deletes and overwrites through the production
  `metadata::unlink` and `write::commit_overwrite`; the marker made valid by running child-1's
  cleanup to completion, never by writing it by hand. It shows all of:
  **(Gt) The gate.** Without a valid marker, `unlink` and overwrite behave exactly as on the base
  (inline marks; segmented refused). A restore's new fence generation (or anything else that
  invalidates the marker) landing between the routing's gate read and its commit makes the commit
  fail with `Conflict` and remove nothing (a wrapper forces the interleaving).
  **(A) Positive reclamation, marker valid.** (A1) A committed 30-chunk RS(6,3) object (274
  operations inline, which fits one batch) deleted with `unlink`: after passes past grace, all 270
  fragments are gone. (A2) A committed flat 100-chunk RS(6,3) object deleted with `unlink`:
  **before any pass**, its batch installed exactly one `retire:bytes:g:<inode>:<version>` and no
  `orphan:` mark; after passes past the drain's grace, all 900 fragments are gone and no
  `retire:` or `orphan:` record of it remains. **Boundary, preconditions counted:** an 83-chunk
  RS(4,2) object (498 marks + 2 deletes + 2 preconditions = 502; 500 if preconditions were
  ignored) also takes the obligation path. (A3) The same as A2 for an overwrite
  (`commit_overwrite`, and `commit_chunk_map_superseding` direct), for the prior's fragments; and
  for `unlink` and overwrite of a **segmented** object published by the production Complete.
  **(B) The whole batch is counted, lease guards included.** The in-memory redb store enforces
  neither budget (`crates/metadata-redb/src/lib.rs:298-324`), so a store wrapper records every
  batch `unlink` and the superseding commits send, and the file asserts that each one stays
  within `MAX_BATCH_OPS` operations and `MAX_BATCH_BYTES` bytes. Count as production charges a
  batch: each precondition, put and delete is one operation; keys, values and expected values all
  count as bytes. Each boundary is tested from both sides:
  - (B1) `unlink`: the 83-chunk RS(4,2) object above routes; an 82-chunk one (492 marks + 4 = 496)
    stays inline.
  - (B2) Unleased overwrite (`commit_chunk_map_superseding` direct) of a 55-chunk RS(6,3) prior:
    495 marks + inode CAS + inode put = 497. It stays inline.
  - (B3) **Crosses only because of lease guards.** The same 55-chunk prior overwritten through
    `write::commit_overwrite`, which adds one `require` per new chunk (`ops.rs:501-503`): with 3
    new chunks the batch is 500 and stays inline; with 4 it is 501 and must take the obligation
    path.
  - The counts are today's batch shape. If Do's inline batch carries any further precondition,
    shift each pair so it still straddles the limit, and state the counts in `build-notes.md`.
  - Every routed batch in these fixtures is within both budgets too.
  **And present while they must be:** in A2 and A3, GC-only passes between the unreference and
  the drain's marks reclaim none of the object's fragments, and passes inside the drain's grace
  reclaim none; only later passes leave them gone.
  **(S) A segmented object missing a `seg:` row** (the middle one; the last one): `unlink` and
  overwrite each refuse with a typed error and change nothing. A production Complete over it
  refuses with a typed error and publishes nothing: the prior's inode, dirent and `seg:` records
  stay byte-identical, the session is not `Completed`, and no `retire:bytes:g:<inode>:<version>`
  is installed. Complete's own fence-and-release protocol still runs as for any refusal (the
  session released to `Open@E+2`, with its `retire:records:` cleanup obligation if a segment
  batch of the attempt landed, `crates/core/src/multipart/complete.rs:1306-1320`); state in
  `build-notes.md` which state the session ends in and why. GC still reports the hole as before.
  **(L) A wrong-length placement**, in two fixtures: a flat object large enough to route, and a
  segmented object with **every** `seg:` row present, one of which holds a chunk with a
  wrong-length placement (`SegmentRecord::checked` does not check placements,
  `crates/core/src/metadata.rs:1397-1419`; `ChunkRef::checked_fragments` does, `:469-480`):
  `unlink` and overwrite refuse with a typed error before removing the inode (or retire it in a
  way the drain finishes — Do's choice, stated); a Complete superseding it refuses as in (S).
  **(E) Expired lease**, GC under `ExpiredPendingPolicy::Reclaim` (the operator's
  `--gc-expired-pending`; the deployed default is `Defer`,
  `crates/server/src/cli/custodian_role.rs:184-188`). Each store holds two things: an **owed**
  object, whose `pending:` lease was never released (release omitted), and an **unrelated**
  expired fragment (a chunk with an expired `pending:` entry, no reference and no mark, as a
  crashed write leaves it).
  - (E1) **No retirement pending:** GC reclaims the unrelated fragment on its first pass, as on
    the base.
  - (E2) **A retirement pending:** after a routed delete of the owed object, and separately
    after a Complete supersede of it, GC reclaims none of the owed object's fragments before the
    drain's marks and their grace. The unrelated fragment is either reclaimed as in (E1) or
    waits, and only while a `retire:bytes:` obligation is present. `build-notes.md` says which,
    and the test asserts that one.
  - (E3) **Reclamation resumes:** once the drain has finished and no `retire:bytes:` obligation
    is left, the next GC pass reclaims the unrelated fragment.
  - (E4) **A held obligation:** under a refusing reaper (the store's `mpuctl` names another
    profile, so `reconcile_step` holds the marking drain; on `be363db` it holds the whole
    retirement leg, `crates/custodian/src/reconciliation.rs:186-196`), the obligation stays. Run
    GC passes well past every lease's expiry: no owed fragment is reclaimed, and the unrelated
    fragment follows (E2)'s rule. Then end the refusal: (E3) holds.
  - **Settled: a permanently held obligation.** The expired-lease arm may wait on unrelated
    garbage only while a `retire:bytes:` obligation is present. That presence is checked again
    each pass, never through a timer, a sticky flag or a stored state, and nothing else may stop
    the arm. So an obligation held for good holds that garbage for as long as it is held, and no
    longer. This is accepted because:
    - the cost falls only on the opt-in, since under the deployed `Defer` that garbage is never
      reclaimed at all;
    - the ways an obligation is held for good on the base are already named for an operator: the
      reaper's profile refusal (`profile_mismatch_signals_and_mutates_nothing`,
      `crates/server/tests/multipart_reaper.rs:809`), and the drain's `Held` on a record it cannot
      read or trust (`crates/custodian/src/retirement/marks.rs:1063-1080`), which (S) and (L)
      now keep this child's obligations out of.

    The docs state this cost and name the held obligation as what the operator clears.
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian` (and
  `-p wyrd-core`). (A2) is red on the base (the base, which carries child-1, unlinks with 904
  inline marks): a real C4-verify red. (A2)/(A3) are also red on any build where the routing flips
  but `reconcile_step` does not dispatch the drain (the #636 defect). (S) is red on the base for
  Complete (it installs the obligation; the row's fragments leak). (E2) is red on the base for
  Complete (the expired-lease arm reclaims at once). (B1)'s and (B3)'s routing sides are red on
  the base (inline at 502 and 501). (B2), the inline sides, (E1) and (E3) are green on the base
  by design: they are the controls that keep a fix from over-routing or from switching
  expired-lease collection off; each goes red under its mutation in Verification posture.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5 C-1, §6 row *storage lifecycle /
  reclamation*): every durable fragment is, at every instant, named by a record or evidenced for
  reclamation: a delete or overwrite never leaves a fragment unnamed (the obligation names it
  until the drain marks it), no GC arm reclaims an owed fragment before the drain's mark and its
  grace, every installed obligation names exactly what the removed map named (no hole, nothing
  the drain cannot finish), and the routing is taken only under a valid marker. **Sources:** C-1
  (maintainer's rule 2026-07-25); 0016's refutation standard (`0016:2530-2535`), decision 4 rule 1
  (`0016:1079-1106`), X111 (`0016:2650`); the rubric's "absent entries: explicit error, never
  silent success". SELF-TEST: it binds core's routing, Complete's obligation, GC's arms and the
  drain; no single module can satisfy it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1176, 1084, 1013
- **Ordering note:** wave 3 of #1014's split (child-2 in wave 1, child-1 in wave 2, since
  child-1 now depends on child-2). child-1 provides the marker this routing gates on
  (0016 X111); child-2 makes repair and evacuation clear destination marks, without which routing
  regresses `unlink`/overwrite (the inline re-stamp it removes hides a stale destination mark
  today). `1013` is in `Depends on` (added after acceptance; in this split child-1 = #1083, child-2 = #1084, child-3 = #1085) (the drain dispatch, #1062 via #1013).
  **Downstream:** #668, #669, #670 replace `1014` with this child's id in `Depends on`.
  **Re-pointed 2026-12-09:** #1083 was split into #1175 (the staged in-place rule) and #1176
  (the cleanup, marker and gate). `1083` became `1176` in `Depends on`: #1083 now closes as a
  split parent with no patch, so depending on it would let this build on a base without the
  gate. #1176 depends on #1175, so #1175 is on the line too.
  **Intake-cap override (wyrd-pdca-P1):** the human's 2026-11-18 override for #1014's split.
  **Plan review 2026-12-09:** #1098 now depends on #1176 too, and declares `Conflicts with: 1085`
  (both edit `crates/custodian/src/gc.rs`), so it builds one wave after this child.
- **Scope:** with a valid marker, `unlink` and `commit_chunk_map_superseding{,_leased}` retire a
  removed map through one generation obligation whenever the inline batch would exceed one batch's
  budget, and always for a segmented map; every generation obligation (theirs and Complete's)
  names exactly what the removed map named or the operation refuses; no GC arm reclaims an owed
  fragment before the drain's mark and grace; the docs. / out of scope:
  - the cleanup, the marker and GC's mark gate (child-1); move destination marks (child-2); the
    drain (#1062);
  - bulk `DeleteObjects` batching (#509, inside `0016:1107-1122`); the S3 verbs (#668–#670);
  - a new plan whose own lease guards alone exceed one batch (the write path's fan-out, as in
    `create_leased`, `ops.rs:42-67`): (B)'s fixtures keep new plans small;
  - seeded DST (#660); any edit to 0016 or an ADR (ADR-0045's refinement is #811); `Cargo.lock`
    and `deny*.toml`.
- **Repro instruction:** on the base: commit a flat 100-chunk RS(6,3) object and `unlink` it:
  the batch carries 900 inline `orphan:` puts plus 2 deletes and 2 preconditions (904 > 500); a
  segmented object's `unlink` returns `SegmentedMapUnsupported` (`metadata.rs:2174-2179`).
- **Difficulty:** high
- **Do model:** opus
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/custodian/tests/retirement_routing.rs`, a **NEW** file (dry-run of
  `run-verify.sh --classify`: `ADDED_TEST`; crates `crates/custodian`, `crates/core`).
- **Verification posture:** default: a flippable test; the base carries child-1, so the file may
  use child-1's types and still compile on the red leg. **Demonstrated reds (recorded in
  `build-notes.md`):** drain dispatch removed with routing left on → (A2); the budget counting
  mutations only → (A2)'s boundary; the gate pin dropped from the routed batch → (Gt); the row
  check removed → (S); the per-row placement check removed → (L)'s segmented fixture; the
  expired-lease protection removed → (E2); the budget charging marks and inode operations but not
  lease guards → (B3); the route taken one operation early → (B1)/(B2)/(B3)'s inline sides;
  expired-lease collection switched off for every pass (`Defer` everywhere) → (E1), (E3); the
  wait kept after the last obligation drains → (E3).
- **Production reach:** (a) production behaviour changes once the marker is valid: every delete
  and overwrite above one batch's fragments, and every segmented one, installs an obligation the
  deployed custodian drains; reclamation moves from the request to the drain (never earlier than
  today, `0016:1098-1104`). (b) Segmented objects become deletable and overwritable. (c) A damaged
  object (missing row, malformed placement) is now refused loudly by delete, overwrite and
  Complete instead of leaking. The live path traverses all of it at Check.
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  - **Routing:** `metadata::unlink` (`crates/core/src/metadata.rs:2143-2195`),
    `commit_chunk_map_superseding` (`:2263-2308`), `_leased` (`:2462`), `write::commit_overwrite`
    (`crates/core/src/write.rs:323`).
  - **The peer that already installs this obligation:** Complete's `superseded`
    (`crates/core/src/multipart/complete.rs:1904-1911`), its `require_absent(retire:bytes:g:…)`
    row (`:164`) and its install (`:1812-1845`); `RetireObligation::superseded_generation`
    (`crates/core/src/multipart.rs:4713`), `RetiredMap` (`:3708`), `retire_key` (`:1651`).
  - **Budgets:** `MAX_BATCH_BYTES` (`multipart.rs:5887`), `MAX_BATCH_OPS` (`:5926`).
  - **The drain's rule the obligation must satisfy:** `Rule::Committed` in
    `crates/custodian/src/retirement/marks.rs`; segmented range exhaustion in the same file.
  - **GC's arms:** expired-lease (`crates/custodian/src/gc.rs:713-739`), `ExpiredPendingPolicy`
    (`:367-375`).
  - **The gate:** child-1's marker reading, on this child's base.
- **Prior-art check (triage cycles):** by path: `metadata.rs`/`write.rs` on `main` route nothing
  (unlink still inline, `:2174-2179` refusal); Complete's obligation came with #1008/#1009
  (merged 2026-11-12). The new test file does not exist on `f54db83`. Rejected: #636's routing
  flip without dispatch; #1014's three unpublished attempts, whose routing was reviewer-confirmed
  red→green but carried the (S), (L) and gate-pin defects this brief now tests.
- **Disposition hint:** new-feature

## Design

**Routing** (`0016:1081-1106`). With a valid marker, `unlink` and the superseding commits remove
the references and install **one** `retire:bytes:g:<inode>:<version>` in the same batch, under
`require_absent` on it and a precondition that pins the marker's validity, instead of inline
marks. A small flat object keeps the inline path when its **whole** batch fits — preconditions plus
deletes plus mark puts against `MAX_BATCH_OPS`, its bytes against `MAX_BATCH_BYTES`; above that,
and for every segmented object, the obligation is the only path. The drain re-reads each `seg:`
record's current placement at drain time.

**What the obligation must name.** Before removing the root, the operation proves the obligation
names everything the removed map named, in a form the drain can finish: for a segmented map,
every row its root's table expects, **and**, for each chunk in each row, a placement the drain
accepts; for a flat map, a placement the drain accepts for each chunk. "A placement the drain
accepts" is the drain's own `Rule::Committed` (empty, or exactly the chunk's fragment count,
`crates/custodian/src/retirement/marks.rs:940-945`), which is what
`ChunkRef::checked_fragments` checks (`crates/core/src/metadata.rs:469-480`). The row check
needs no extra read: it looks at the rows the completeness proof already reads. Otherwise
`unlink` and overwrite refuse with a typed error and change nothing. Complete's superseded
prior goes through the same proof, and its refusal publishes nothing and installs no
prior-generation obligation, while its own fence-and-release protocol runs as usual (S).

**Expired leases.** A fragment an obligation owes and the drain has not marked yet is not
reclaimed by the expired-lease arm. Do picks the mechanism and keeps GC's per-pass memory
bounded (no expansion of the `retire:` ledger into memory, `0016:1236-1242`). What it may cost
unrelated expired-lease garbage is settled, not left to Do (criterion E): with no `retire:bytes:`
obligation present the arm works as on the base; while one is present it may wait, judged
afresh each pass; once none is left it reclaims on the next pass. Under a permanently held
obligation that garbage waits as long as the obligation does. This is accepted because it touches
only the `--gc-expired-pending` opt-in, and because what holds an obligation for good is already
named for an operator. A precise mechanism that reclaims unrelated garbage while an obligation
is pending is also allowed. A blanket switch-off is not.

**Docs currency** (`AGENTS.md:169-172`): `06-runtime-view.md`, the GC paragraphs: deletes and
overwrites install a retirement obligation the custodian drains, marking before deleting; grace
starts at the drain; the refusals; the expired-lease rule.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response (2026-11-18, revision pass): all three findings hold, checked on f54db83. (1) The proof and (L) now cover a segmented object with every row present but a wrong-length placement inside a row; `SegmentRecord::checked` does not catch that case. (2) (S) no longer asks Complete to "change nothing". It must publish nothing and install no prior-generation obligation, while its existing fence-and-release (`Open@E+2`, plus a `retire:records:` cleanup if a segment batch landed) runs as for any refusal. (3) A *Base* paragraph names f54db83 (PR #1082) plus #1084 and #1083 as the code this builds on, tells Do to check it and compile the red leg there, and forbids absorbing the drain, cleanup or move work.

Plan-review response (2026-12-09, revision pass; both findings hold on `be363db` and are fixed in place). (1) New leg (B) records every batch through a store wrapper, because redb enforces no budget. It tests each boundary from both sides, including a 55-chunk RS(6,3) overwrite that crosses 500 only because of `commit_overwrite`'s lease guards (3 new chunks = 500, inline; 4 = 501, routed). A new demonstrated red drops the guards from the count. (2) (E) now carries an unrelated expired fragment: reclaimed with no retirement pending (E1), allowed to wait only while a `retire:bytes:` obligation is present (E2), reclaimed on the next pass once none is left (E3), and checked under a held obligation (E4). The rule for a permanently held obligation is now settled in the brief, not left to Do: the garbage waits as long as the obligation is held and no longer. That cost falls only on the `--gc-expired-pending` opt-in. A switch-off of the arm (`Defer` everywhere) is a demonstrated red. A Base note re-anchors the moved files (`metadata/ops.rs`, `multipart/knobs.rs`) and records that PR #1082 has merged.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/metadata/retirement.rs:280`: The routed flat-map path clones the base batch and materializes every inline orphan mark before checking the budget, then discards those marks when installing the obligation. The 100-chunk RS(6,3) case therefore formats and allocates 900 unused entries on each delete or overwrite; the temporary allocation grows with the full fragment count. Count the candidate operations before expanding marks, or stop expansion when a budget is crossed, and finish constructing the inline batch only when that route is needed (including the no-marker fallback).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Final routed batches still violate the transaction envelope: 495 replacement lease guards become 501 operations, so checking only the inline candidate does not establish bounded commits (`crates/core/src/metadata/retirement.rs:280`, `crates/core/src/metadata/retirement.rs:293`, `reviewer-budget.log:16`).; **A routed batch is never checked against `MAX_BATCH_OPS`, in either arm.** `crates/core/src/metadata/retirement.rs:279-281` (segmented) and `:287-293` (flat) both call `install` (`:461-466`), which adds 4 operations (two pins, a `require_absent` and a put) with no count. I added a probe test to a scratch copy of `retirement_routing.rs`, using the rig's production `commit_overwrite` with a valid marker certified by the cleanup:; `crates/core/src/metadata/retirement.rs:280`: The newly supported segmented-overwrite path returns the installed retirement batch without checking its final budget. With 495 live replacement-chunk leases, the inode CAS/put plus lease guards total 497 operations (`crates/core/src/metadata/ops.rs:509`); `install` adds two gate preconditions, the obligation precondition and its put (`crates/core/src/metadata/retirement.rs:461`), yielding 501 against `MAX_BATCH_OPS = 500`. The replacement's guards alone fit, so this is within the brief's scope. Validate the completed routed batch against both budgets and refuse an oversized batch before committing; add a segmented-overwrite boundary test with 494/495 replacement chunks. This confirms the frozen T4 review finding; exceeding the budget erodes the intended backend transaction margin.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C4 Verification (red→green) — Resolve the incomplete full-gate evidence — the independent focused rerun is 21/21 green, but full CI timed out and diff coverage was never measured against a compatible base; neither log establishes a patch defect; `reviewer-green.log:29`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-diff-cov.log:10`.; T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — the brief records historical checks, but this snapshot exposes only one synthetic base commit and no remote, so their completeness cannot be independently established; `brief.md:230`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:16`.; `crates/custodian/src/gc.rs:814-819`: the soundness argument for the expired-lease arm still says "every in-tree writer of a mark that dereferences (unlink, supersede, repoint, evacuation) writes it in the SAME commit that dereferences the fragment". After this patch that is false for routed unlink and supersede: they write no mark at all, and the arm is safe for them only because of the new `retirement-owed` hold above it (`:789-800`). The new paragraph further down (`:824-828`) covers this, but the false sentence is still the premise of the argument. Reword it to name the obligation-routed removals as the exception the hold covers. (Comment only, no behaviour change.); `docs/design/architecture/06-runtime-view.md:92`: "every chunk's placement has exactly one server per fragment" overstates the proof. The code also accepts an **empty** placement, the identity fallback: `proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid` (`crates/core/src/metadata/chunk_map.rs:111-113`), and the patch's own module comment says "empty or exactly the fragment count" (`retirement.rs:34-35`). An operator reading the doc would expect a pre-placement (empty) object to be refused, and it is not. Add "or none, for an object written before placement was recorded".. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/custodian/src/gc.rs:521`: whether the expired-lease hold is safe under concurrency depends only on the order of reads: reference set (`:487`), then the `retire:bytes:` presence read (`:521`), then the ledger window (`:526`). The comment at `:517-520` and the paragraph at `:814-828` argue this order. No test pins it. I tried both wrong orders and **all 22 tests stayed green**: (a) presence read moved before `staged_fragments`/`referenced_fragments` (`:472`); (b) presence read moved after `OrphanWindow::read` (`:526`). Concrete failing case for (a), under `--gc-expired-pending`: an object has an expired `pending:` lease that was never released. GC reads "no obligation". A routed `unlink` of that object then commits (inode gone, obligation installed, no marks). GC's reference-set read now misses the object, and the window has no mark. The arm at `:837` deletes the owed fragment at once, with no grace — exactly the C-1 break this hold exists to stop. Concrete failing case for (b): the drain writes its marks and deletes the obligation between the window read and the presence read. The window saw no mark and the presence read sees no obligation, so the fragment is reclaimed at once. The test file already has the tool for this: Gt forces a restore between two reads with a store-wrapper hook (`crates/custodian/tests/retirement_routing.rs:440`, `restore_before_routed`). Add the same kind of hook:. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — this snapshot has one synthetic commit and no remote, so the brief’s historical check cannot be independently confirmed (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:45`, `brief.md:230`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
