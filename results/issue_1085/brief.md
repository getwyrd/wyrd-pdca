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
  **(E) Expired lease:** an object whose `pending:` lease was never released (release omitted),
  GC under `ExpiredPendingPolicy::Reclaim`: after a routed delete, and after a Complete
  supersede, GC reclaims none of its fragments before the drain's marks and their grace. The
  docs state what this costs unrelated expired-lease garbage while a retirement is pending.
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian` (and
  `-p wyrd-core`). (A2) is red on the base (the base, which carries child-1, unlinks with 904
  inline marks): a real C4-verify red. (A2)/(A3) are also red on any build where the routing flips
  but `reconcile_step` does not dispatch the drain (the #636 defect). (S) is red on the base for
  Complete (it installs the obligation; the row's fragments leak). (E) is red on the base for
  Complete (the expired-lease arm reclaims at once).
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
- **Depends on:** 1083, 1084, 1013
- **Ordering note:** wave 3 of #1014's split (child-2 in wave 1, child-1 in wave 2, since
  child-1 now depends on child-2). child-1 provides the marker this routing gates on
  (0016 X111); child-2 makes repair and evacuation clear destination marks, without which routing
  regresses `unlink`/overwrite (the inline re-stamp it removes hides a stale destination mark
  today). `1013` is in `Depends on` (added after acceptance; in this split child-1 = #1083, child-2 = #1084, child-3 = #1085) (the drain dispatch, #1062 via #1013).
  **Downstream:** #668, #669, #670 replace `1014` with this child's id in `Depends on`.
  **Intake-cap override (wyrd-pdca-P1):** the human's 2026-11-18 override for #1014's split.
- **Scope:** with a valid marker, `unlink` and `commit_chunk_map_superseding{,_leased}` retire a
  removed map through one generation obligation whenever the inline batch would exceed one batch's
  budget, and always for a segmented map; every generation obligation (theirs and Complete's)
  names exactly what the removed map named or the operation refuses; no GC arm reclaims an owed
  fragment before the drain's mark and grace; the docs. / out of scope:
  - the cleanup, the marker and GC's mark gate (child-1); move destination marks (child-2); the
    drain (#1062);
  - bulk `DeleteObjects` batching (#509, inside `0016:1107-1122`); the S3 verbs (#668–#670);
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
  expired-lease protection removed → (E).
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
reclaimed by the expired-lease arm. Do picks the mechanism, keeps GC's per-pass memory bounded
(no expansion of the `retire:` ledger into memory, `0016:1236-1242`), and documents what it costs
unrelated expired-lease garbage while a retirement is pending (the iteration-3 review called a
blanket deferral a conservative trade-off; T4 called it unbounded under a permanently held
obligation — say which holds and why).

**Docs currency** (`AGENTS.md:169-172`): `06-runtime-view.md`, the GC paragraphs: deletes and
overwrites install a retirement obligation the custodian drains, marking before deleting; grace
starts at the drain; the refusals; the expired-lease rule.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response (2026-11-18, revision pass): all three findings hold, checked on f54db83. (1) The proof and (L) now cover a segmented object with every row present but a wrong-length placement inside a row; `SegmentRecord::checked` does not catch that case. (2) (S) no longer asks Complete to "change nothing". It must publish nothing and install no prior-generation obligation, while its existing fence-and-release (`Open@E+2`, plus a `retire:records:` cleanup if a segment batch landed) runs as for any refusal. (3) A *Base* paragraph names f54db83 (PR #1082) plus #1084 and #1083 as the code this builds on, tells Do to check it and compile the red leg there, and forbids absorbing the drain, cleanup or move work.
