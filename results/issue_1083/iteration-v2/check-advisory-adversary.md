# Adversarial review — issue 1083 (orphan-identity cleanup gate)

## The evidence

- I re-ran the green leg on a scratch copy of `$PDCA_TARGET`: `cargo test -p wyrd-custodian --test orphan_identity_cleanup` gives **41 passed**.
- The red leg comes from the frozen `gate-logs/C4-verify.log` and is real for G1/G2. On the base, `g1_…`, `g2_…flat` and `g2_…segmented` panic with "`(0, FragmentId { chunk: 1000000, index: 0 })` was reclaimed" (`tests/orphan_identity_cleanup.rs:1222`). That is the exact defect the brief names.
- Most other legs fail on the base only with "no marker within N passes" (`:1206`). They show that the cleanup exists, not that each rule holds. Per-rule discrimination rests on the mutation reds recorded in `build-notes.md`, which I was not given, so I could not check them.
- The gate's summary line "41 test(s) ran red" contradicts its own log ("1 passed; 40 failed"). The one test that passes on the base is `w1_a_position_the_walk_could_have_ended_a_window_on_resumes_the_lap` (`tests/orphan_identity_cleanup.rs:3079-3118`). It asserts only that some events are absent.
  - I mutated `resume` (`orphan_identity.rs:1052`) to restart silently from a canonical stored position. That test still passed; `k2_*` and `g2_…segmented` caught the mutation.
  - So the suite covers the property even though this test does not. This is a reporting nit, not a refutation.

## Refutations

- NEEDS-HUMAN [human] — **One lap costs roughly (ledger size × `inode:` namespace size), so on a modest store under ordinary delete traffic the marker is never written and marked reclamation stops for good.** Production reach (a) and the docs promise the opposite.
  - **Why.** Each 32-mark window re-reads every class from its head. `advance` resets the committed cursor to `after: None` for every window (`crates/custodian/src/orphan_identity.rs:1151-1155`).
    - The constants are `WINDOW_MARKS = 32` (`:169`), `CLASS_PAGE = 256` (`:174`) and `READS_PER_PASS = 256` (`:188`).
    - Sessions are listed one per read (`:1182-1188`).
    - While no marker exists, GC holds every marked fragment (`crates/custodian/src/gc.rs:700-709`). Every unlink or overwrite therefore adds marks that nothing removes, and new chunk ids sort ahead of the cursor.
  - **Probe** (scratch copy, real `Rig`, production `write`/`unlink`; no mark stale; one 30-chunk RS(2,1) object unlinked before each full pass, i.e. 90 marks per pass):
    - Empty namespace: certified on pass 6.
    - 32,768 committed inodes: certified only on pass 168. The ledger grew from 900 to over 15,000 marks, and GC reclaimed none of them.
    - 131,072 inodes: **no marker after 400 passes.** The backlog ahead of the stored position grew from 4,696 to 31,076 marks. The lap judges about 15 marks per pass and loses about 75 per pass. The ledger reached 36,900 marks after 3.3 hours of passes at the default 30 s interval (`crates/server/src/cli.rs:947`).
  - **Extrapolated to 1M objects.** Each window costs about 3,900 inode pages, about 16 passes, so about 2 marks are judged per pass. A 100k-mark ledger then needs about 50k passes, about 17 days, before counting new marks.
  - **Restarts make it worse.** A single block anywhere sends a tainted lap back to the head (`:995-998`). The builder's own test edits record that production repair marks under leftover `part:` records block the lap (`crates/custodian/tests/staged_protection.rs:2862-2863`, `crates/custodian/tests/staged_repair.rs:2340`).
  - Iteration 1 left "store-size lap cost" as a design question for the builder. These numbers say it decides whether the gate ever opens, so a human should choose:
    - accept the cost;
    - restructure the walk so each class is read once per lap, or once per larger batch of windows;
    - bound the ledger in some other way.
- NEEDS-HUMAN [impl] — **The claim of "a few passes" is unwarranted, and K3 cannot catch the problem.**
  - `docs/design/architecture/06-runtime-view.md:84` says marked reclamation resumes "(on a store with no stale records, a few passes)". The probe above has zero stale marks and needs 168 passes at 32k inodes and never finishes at 131k. Restate it as a cost in terms of ledger and namespace size.
  - K3 (`crates/custodian/tests/orphan_identity_cleanup.rs:2969-2994`) uses 30 objects: the whole ledger is three windows and every class is one page. It passes for any per-window cost. It needs a leg whose `inode:` count makes one window cost more than one pass's reads, with the stated bound expressed against store size.
- NEEDS-HUMAN [human] — **The cleanup runs only on steps where the multipart reaper ran, so a reaper refusal now holds all marked GC.**
  - `reconcile_step` dispatches the retirement leg, and so the cleanup, only `if reap(...)` (`crates/custodian/src/reconciliation.rs:189`, `:203`). `reap` answers `false` on `Reaped::Refused` (`:279-282`).
  - The reaper refuses whenever the stored `mpuctl` profile differs from the custodian's own or does not decode (`crates/custodian/src/reaper.rs:16-20`).
  - On the base a refusal paused only multipart retirement. Now, until the first certification and again after every restore, it keeps the marker unwritten. GC then reclaims **no** marked fragment, including plain unlink and overwrite marks that have nothing to do with multipart.
  - The docs line "The cleanup rides every repair-loop pass" (`06-runtime-view.md:84`) is false on a refused step.
  - Decide whether to accept and document this, or to dispatch the cleanup independently of the reaper's verdict.

## The verdict (where the gates and the review may mis-weight)

- NEEDS-HUMAN [human] — **T4 finding #2 (a drop under a pending obligation exposes the fragment to the expired-lease arm) looks out of scope, not a blocker for this diff.**
  - The lease arm (`crates/custodian/src/gc.rs:746-772`) already reclaims every *unmarked* fragment of a superseded generation whose chunk holds an expired `pending:` entry. That applies only under `ExpiredPendingPolicy::Reclaim`, which is not the deployed default.
  - The entry is chunk-wide, so a dropped stale mark only puts that fragment where its unmarked siblings already are.
  - On the base the same fragment was reclaimed early through its stale stamp anyway.
  - The brief lists the expired-lease arm as child-3's. Consider declining it with an issue reference rather than counting it as blocking.
- I agree with T4 findings #1 and #3. `segments` (`orphan_identity.rs:1385-1447`) checks only segment indices and the table count, never the root's `SegmentRef` extents. So it treats a map the shared resolver rejects as readable, which breaks K1's "an unreadable record keeps the marker unwritten" rule. I did not re-derive it; it is already gating.

## Attacks I tried and could not refute

- **The gate arm.** It sits after the committed and staged protection and holds both `Stamped` and `Reclaiming` marks; `Unreadable` stays held. The only fragment deletes are `gc.rs:769` and `:858`.
- **Ledger keys.** GC and the cleanup accept the same canonical keys (`gc.rs` `classify_ledger_entry`; `orphan_identity.rs:869-871`). No mark is reachable by GC but skipped by the lap.
- **The marker.** Its decode is exact-spelling. Certification pins the fence bytes and the stored lap and position, so a concurrent pass, or the one-shot run beside the loop, writes nothing.
- **Restore.** `open_generation` (`crates/custodian/src/restore.rs:918-950`) invalidates both a restored marker and a restored lap.
- **The J5a argument.** GC creates no `reclaiming` mark while no valid marker exists. The lap's pending reading comes before `C`, so the supersede happened before `C`, and the grace delay covers it.
- **The "changed since the window read it" skip.** Every in-tree writer that can change a mark during a lap writes a fresh mark: unlink, overwrite, the drain's re-stamp, the repoint pre-mark.
- **The judgment read budget.** `READS_PER_JUDGMENT = 5` exactly covers the worst path (mark, own obligation, namer, `seg:`, re-read after a lost drop). `Reads::spend` cannot panic.
- **An obligation that owes a session's records with no session record.** This cannot happen in normal operation: the terminal session delete waits for session-scoped obligations to go (`crates/custodian/src/retirement/sessions.rs`, *The terminal delete*).
<!-- pdca:leaf-complete -->
