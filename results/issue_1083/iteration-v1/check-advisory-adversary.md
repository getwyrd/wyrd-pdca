# Adversarial review — issue 1083 (orphan-identity cleanup gate)

**What I tried to refute and couldn't.**
- **The red→green evidence holds.** In `gate-logs/C4-verify.log`, G1 and both G2 legs go red on the base for the right reason: "(0, FragmentId …) was reclaimed" at `crates/custodian/tests/orphan_identity_cleanup.rs:1118`. They go green through `reconcile_step` with the deployed contexts (`orphan_identity_cleanup.rs:1006-1063`) and through the production `commit_overwrite`, `unlink` and `complete_upload`.
- **The gate arm is correct.** `crates/custodian/src/gc.rs:700` holds `Stamped` and `Reclaiming` marks while the gate is closed.
- **The read order is sound.** Staged, then committed, then pending is kept across passes (`orphan_identity.rs:1048-1058`). I found no move that runs against that order. There is no chunk-sharing copy (CopyObject is refused).
- **Drops are safe.** Every drop requires the mark's exact bytes and the namer's exact bytes. Unlink and overwrite rewrite the mark, and Complete replaces the root, so a racing drop loses.
- **The J5a grace-delay argument holds.**
- **One clock.** The certification instant and GC's `now_millis` both read `LoopClock` (`crates/server/src/custodian.rs:718-723`).
- **Restore invalidates the marker.** `open_generation` opens a new fence generation, so a marker brought back by an image no longer counts.

**What I could refute** is scale, the record-only side effect, and test coverage.

- NEEDS-HUMAN [human] — **The lap's cost grows with the size of the whole store, not with the number of stale marks, and marked reclamation stays stopped until it finishes.**
  - Every new window starts its class reading over from the beginning (`crates/custodian/src/orphan_identity.rs:1018`, `:1048-1058`). It lists every `mpu:` session one key per read (`:1076-1086`), then reads that session's `sidx:` and `part:` ranges. It also reads all of `inode:` and all of `retire:bytes:` again.
  - A window holds only `WINDOW_MARKS = 32` marks (`:165`), and a pass gets `READS_PER_PASS = 256` reads (`:184`). The deployed loop runs every 30 s (`crates/server/src/cli.rs:947`).
  - **Concrete case: 1M committed inodes.** The committed class alone needs about 3,907 reads per window, which is at least 16 passes (about 8 minutes) per 32 marks. A ledger of 100k marks is about 3,125 windows, so about 17 days with every marked fragment held (`gc.rs:700`).
  - **Sessions make it worse.** 1,000 listed sessions add at least 3,000 reads per window, about 12 more passes.
  - **The backlog grows meanwhile.** Inline unlinks keep writing marks, about half of them ahead of the walk, and GC reclaims none of them while the gate is closed. Deleting one RS(4,2) object a minute already outpaces the roughly 4 marks a minute this case judges.
  - **Claims that don't hold at this scale:**
    - the brief's Production reach (a), "completes in a few passes";
    - the docs line "on a store with no stale records, a few passes" (`docs/design/architecture/06-runtime-view.md:84`);
    - K3's 4-pass bound, which is proven on 30 objects only (`orphan_identity_cleanup.rs:2402-2423`).
  - **Decision needed:** accept this cost, or require a bound that holds at any store size (for example, read the reference classes once for many windows).
- NEEDS-HUMAN [human] — **The operator one-shot's exit status now depends on the cleanup.**
  - The cleanup also runs on the record-only arm (`crates/custodian/src/retirement.rs:603-615`, through `reconcile_record_only` at `:571-583`). That arm is the operator one-shot `wyrd custodian --reap-abandoned-uploads`.
  - **Concrete case:** a store with no marker, nothing to reap, and one `inode:` value that won't decode.
    - On the base, the one-shot exits 0, "satisfied".
    - With this patch, the cleanup marks the inode unreadable (`orphan_identity.rs:1216-1221`). The leg answers `Blocked`, and the one-shot prints "BLOCKED … (NEEDS-HUMAN)" and exits with FAILURE (`cli.rs:1212-1229`).
    - On a large store it prints "partial — re-run" for as many runs as the lap takes (see the scale finding above).
  - **The test edits hide this.** `crates/server/tests/multipart_reaper.rs`, `multipart_operator_abort.rs` and `crates/custodian/src/reaper/tests.rs` plant a marker so the old one-shot assertions stay green. No test pins the new behaviour.
  - **The docs don't cover it.** The new paragraph says only that the cleanup "rides every repair-loop pass" (`06-runtime-view.md:84`), and the doc comment on `reconcile_record_only` doesn't mention it either.
  - **Decision needed:** the brief did ask for both arms. Should the cleanup's blocks fail the reaper one-shot? Either way, the behaviour needs a test and a docs line.
- NEEDS-HUMAN [impl] — **The brief requires the marker write to require the fence record's bytes. No test checks that requirement, or the lap's own compare-and-swap.**
  - The mutant `pinned -> Default::default()` survives (`orphan_identity.rs:1694-1698`; `gate-logs/C5-mutants.log`). Under it, every precondition in `certify` (`:1656-1661`) and `persist` (`:1683-1686`) is gone, and the whole suite still passes.
  - No leg runs a second pass (for example, a deposed leader's pass still in flight) or `open_generation` between a certifying or persisting pass's reads and its commit.
  - **Fix:** add a leg where that interleaving makes the loser write nothing.
- NEEDS-HUMAN [impl] — **Four completeness and resume branches are never exercised (surviving mutants).**
  - **(a) `:1368` (`||` → `&&` survives).** No fixture has a `retire:bytes:` obligation with only a `{parts}` component, or only a `session` component, whose `mpu:` record is gone.
    - Under the mutant, a stale legacy mark that only that unlisted part names is judged "named by nothing" (`:1520-1523`), and the lap certifies.
  - **(b) `:1282` (guard → `true` survives).** No committed segmented root has a gap in its `seg:` indices, such as segments 0 and 2 of a 3-segment table.
    - Under the mutant the walk ends with `next == count` and certifies over the missing segment.
  - **(c) `:735` and `:621` (both decode arms can be deleted).** No test ends a pass partway through an `sidx:` range, or partway through a pending segmented generation's `seg:` walk, and then resumes it.
    - The round-trip unit test (`:2012-2032`) leaves out both phases. So R2's "each class's reading spans passes" is unproven for these two sub-states.
    - Under the mutant, every such pass would restart the lap from the head, and no test would notice.
  - **(d) `:1753` (`names -> true` survives).** The R hook fires at commit time (`orphan_identity_cleanup.rs:421-430`), after `pins` (`orphan_identity.rs:1559-1614`) has already re-read the namer.
    - So no test moves the namer between the class reading and the drop's re-read, and the "namer no longer names it → unsettled" path (`:1530-1532`) is dead in tests.
- NEEDS-HUMAN [human] — **A marker stays valid across a custodian rollback.**
  - Validity depends only on the restore-fence generation (`orphan_identity.rs:301-307`).
  - Suppose the custodian is rolled back to a pre-#1083 build after certification, then rolled forward. The rollback build ignores the gate. On roll-forward, the old marker reopens the gate at once, and nothing re-checks marks written in between.
  - 0016's own list of stale-mark sources includes "older custodians". I can't name a specific shipped build that leaves such a mark, so this is a question about the validity model, not a proven failing case.
- **I agree with the existing T4 blocking findings and add one piece of evidence; I am not re-filing them.**
  - The lap-record decoder does not check that the stored state is consistent. `Lap::decode` (`:699-770`) accepts `Phase::Staged { session: Some(b"mpu:x"), range: Part(..) }`, and the unit test at `:2014-2016` builds exactly this state and asserts that decode accepts it.
  - Resuming that state panics at `:1101-1104` (`expect("a range is begun only for a session key that parses")`). One damaged `custodian:orphan-identity:lap` key therefore crash-loops the whole reconcile step, not just the cleanup.
  - `Phase::Judge { next }` past `positions.len()` (`:749`, `:1478`) certifies without judging any mark.
  - I also agree with T4 that the drop and certification paths have no seeded Tier-0 DST coverage. The changed DST scenarios only seed a marker (`crates/dst/tests/custodian.rs`, `certified(...)`).
<!-- pdca:leaf-complete -->
