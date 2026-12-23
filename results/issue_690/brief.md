# Brief — issue 690 / restore-reports-malformed-placement

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers are `origin/main`
> `00f4f49`.

- **Slug:** restore-reports-malformed-placement
- **Track:** alpha
- **Defect:** the post-restore pass certifies a store that holds a committed chunk whose placement it
  could not trust. `committed_chunks` (`crates/custodian/src/restore.rs:1395`) meets a chunk whose
  `placement` is non-empty and the wrong length, remembers its id only so its fragments are not
  marked (`:1433-1440`), and moves on. No report field, no audit event, no effect on `is_clean()`
  (`:356`) or `needs_human()` (`:392`). `wyrd custodian --reconcile-after-restore` then prints
  "complete", names nothing and exits 0, though it judged nothing about that chunk. Every other
  consumer says so: GC and scrub emit `malformed-placement` (`gc.rs:2459`), the drain answers
  `PendingMalformed` (`desired_state.rs:96`). Restore is the one that stays silent.
- **Success criterion:** `crates/custodian/tests/restore_malformed_placement.rs` passes, RED on the base
  by assertion, over the production `reconcile_after_restore`. A store holds one healthy object and
  one committed object with a malformed placement, its fragment on disk:
  (1) the report is not clean and needs a human;
  (2) the report names the object (its `inode:` key) and the chunk (its hex id);
  (3) the audit target `wyrd.custodian.restore.audit` carries exactly one `malformed-placement` event
  per finding in the report, with both names (a chunk only the first reading found malformed has its
  chunk id and "object not established", in the event and in the report);
  (4) nothing of that chunk is marked, and a genuine stray beside it still is (`stranded_marked == 1`);
  (5) a store fault that ends the pass with `Err` loses nothing already known: when the `pending:` scan
  fails, between the two committed readings, an event names the chunk; when the fleet listing fails,
  after both, the event of (3) is out with both names;
  (6) a chunk with one malformed and one valid reference gets both answers. Two shapes, each with no
  fragment on disk: two objects sharing the chunk id, and one record malformed at the first reading
  and valid at the second. Each report names the malformed finding AND lists the chunk as dangling;
  (7) a store with no malformed placement reports exactly what it reports today.
  The CLI half is pinned in `crates/server/src/cli/tests.rs`: such a report gives exit status "needs
  a human" and a NEEDS-HUMAN paragraph naming the object and the chunk.
- **Falsifiability:** RED on the plain cargo runner, no service needed. Measured at Plan in a
  throwaway clone of `00f4f49`: a store holding only such an object answers `is_clean() == true` and
  `needs_human() == false`.
- **Invariant to restore:** a maintenance pass certifies only what it judged. Any committed reference it
  steps over is attributed to the record that holds it, in the answer the operator reads and on the
  audit seam, and withholds the "clean" verdict. Holds for every consumer of a committed placement;
  restore is the one breaking it. Source: `docs/principles.md` §5 C-1; ADR-0040 decision 4, which
  "turns a corrupt vector into a visible signal".
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1281
- **Ordering note:** 1281 edits the same `inode:` walk in `restore.rs` (`:1399`), so the two must not be
  built on the same base. No genuine dependency either way. 557 edits `gc.rs`, which this brief
  leaves alone, so they may share a wave.
  **Intake cap override:** the human overrode the cap for this id by name in the Plan session of
  2026-12-22 (690 and 766, the two items left over). Alpha stood at 6 of 6; this is
  the 7th.
- **Surfaces:** data
- **Difficulty:** low (one production file in `wyrd-custodian`, one CLI rendering, one runbook section)
- **Scope:** report and count the finding, in `restore.rs`, the CLI verdict and the runbook.
  - **The report.** It carries each malformed committed placement with its object and its chunk, in a
    stable order, one entry per (object, chunk) however many references repeat it. Names go through
    `gc::object_name` (`gc.rs:1973`), which escapes, so two damaged records never share a name.
  - **Two readings.** The pass reads the committed namespace twice: `referenced_fragments` for marks,
    `committed_chunks` for verdicts (`:641-652`). Report the union. The first reading keeps only the
    chunk id (`gc.rs:1292`, `:1467`), so a chunk only it found malformed is one finding by id, saying
    the object was not established. Never drop it. A chunk the second reading also found malformed
    is reported by its (object, chunk) entries alone.
  - **Two audit events, with two action names.** Each goes out as soon as its reading returns, before
    the next store read; the comment at `:632-638` gives the reason.
    - After the first reading: `malformed-placement-seen`, once per malformed chunk, with the chunk id
      and the expected and actual lengths, saying the object is not established yet. It is a notice,
      not a finding: it feeds no report field and no counter. If the `pending:` scan or the second
      reading then fails, the chunk id is all the operator gets, and that is accepted.
    - After the second: `malformed-placement`, once per finding in the report, with object and chunk
      (or the chunk and "object not established"). Only this one ticks the counter.
  - **It needs a human (decided at Plan).** Nothing repairs such a record: GC keeps it, and
    reconstruction, rebalance and backfill skip it. ADR-0040 decision 4 already flags it NEEDS-HUMAN
    in two of those loops. So it belongs in `needs_human()`, and `is_clean()` follows, being
    written in terms of it. Update both doc comments.
  - **Not a session finding.** `sessions_settled()` and the restore-fence generation are unaffected: a
    bad committed placement says nothing about multipart sessions.
  - **"complete" stays.** The summary says INCOMPLETE only when a record could not be read. This one
    was read, and an existing test ties the word to `unresolvable` alone (`cli/tests.rs`, the
    agreement test ending near `:745`). Add the count to the summary line and to `emit_summary` (`:1839`).
  - **Verdicts from valid references stay.** Each reference is judged on its own (`:1288-1292`), so a
    chunk with a malformed reference can also be dangling, misplaced or under-replicated through a
    valid one. Do not suppress or change those verdicts.
  - **CLI.** `restore_verdict` (`crates/server/src/cli/custodian_role.rs:551`) gains the paragraph: what
    is damaged, what to repair, and to re-run. It speaks of the malformed **reference**, never of the
    chunk as a whole: that reference gave no verdict on the bytes, this pass marked none of the
    chunk's fragments, and a verdict on the same chunk elsewhere in the output comes from another
    reference and stands. It neither calls the data lost nor says it is safe. Use `named_records`
    (`:780`) for the capped list.
  - **Docs, same PR.** `docs/design/architecture/m4-first-deployment-blueprint.md:624-660` tells the
    operator the command "distinguishes five bills" and lists them. Add the sixth and correct the count.
- **Out of scope:** the mark gate (already right: such a chunk is never marked); repairing a malformed
  placement; `gc.rs` and `ReferenceSet`; the GC, scrub, drain and backfill signals; the order of the pass's
  store reads; the staged class
  (`staged_untrusted`), which stays information only.
- **Repro instruction:** on `origin/main`, commit an `InodeRecord` in state `Committed` whose one
  `ChunkRef` has scheme `None` and `placement: vec![0, 0]`, put its fragment on D server 0, and run
  `reconcile_after_restore`. The report is clean.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/restore_malformed_placement.rs` (NEW, `#![forbid(unsafe_code)]`).
  **It must compile on the base**: C4-verify's red leg reverts production and keeps only added
  `*/tests/*.rs` files, so naming a field this fix adds would be a compile error, not a red. Assert
  through `is_clean()`, `needs_human()`, the report's `Debug` text and the captured audit events.
  Peer that does exactly this: `crates/custodian/tests/restore_staged_report.rs` (header, and its
  audit capture from `:307`). Doubles to copy: `fail_scans_of` (`segmented_map_restore.rs:80-141`) for
  the `pending:` fault, and `commit_after_first_read` (`restore_reconcile.rs:41-106`), which can replace
  a record between the two readings. Tests that name the new field go in
  `crates/server/src/cli/tests.rs`.
- **Citations expected:** path:line on the target branch for every change. Peers: `attribute_unresolvable`
  and `attribute_staged` (`restore.rs:1485`, `:1501`) for once-per-object attribution;
  `emit_untrusted_staged` (`:1694`) for an event carrying record and chunk; `emit_malformed`
  (`gc.rs:2459`) for the action name and the expected/actual lengths; the agreement test in
  `cli/tests.rs:597-745` for holding paragraph, predicate and exit status together (add a row).
- **Prior-art check (triage cycles):** searched by path (`crates/custodian/src/restore.rs`). Merged #651's
  work is the pattern this follows, and it left this case out on purpose. No open PR touches the
  file; the only closed-unmerged one is #647, unrelated.
- **Disposition hint:** likely-fix

Plan-review response: both findings hold on `00f4f49` and are addressed above.
1. *Attribution.* The brief now has a chunk-only notice after the first reading and an attributed
   finding after the second, with one finding event per report entry; criterion (5) puts a fault between
   the readings. Keeping the object in the first reader was the alternative. It is not taken: it changes
   `ReferenceSet` in `gc.rs`, which GC, scrub and the drain status share, in a file 557 is editing.
2. *Contradicting paragraph.* The wording is now about the malformed reference only, verdicts from
   valid references are kept, and criterion (6) covers both overlaps.
