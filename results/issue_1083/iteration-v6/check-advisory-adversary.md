# Adversarial review — issue 1083 (orphan-identity cleanup gate)

Bottom line: the gate, the walk and the drop guards held up. I re-ran the tests, ran 42 hand-made mutations and wrote two probe tests. I could not make GC reclaim a fragment early. One design claim does not hold: a persistent reaper refusal can still keep the marker unwritten. There are also two untested block rules, and I confirm the counter defect the T4 gate already blocks on.

## Findings

- NEEDS-HUMAN [human] — **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
  - **Probe** (run in a scratch copy, then deleted): J3b's fixture (a production Complete, then a stale legacy mark on the published fragment) with `hold_drain(true)`.
    - 50 steps, with the clock advanced one grace window each: no marker.
    - Then an unrelated object was unlinked through production `unlink`. After 5 more full passes (step + GC), its fragments were all still kept. Marked GC stopped for good.
  - **How it arises without damage.** The brief's Production reach (c) (`brief.md:432-435`) names a source that comes from normal operation: a repair's mark on a position that a leftover part record still names. Under a refusal, every Complete leaves its part records in place for good, so any repair of a multipart object's fragment produces this block.
  - **Claims this makes false.** The brief's invariant ("nothing outside the cleanup's own inputs (a reaper refusal) can hold", `brief.md:294-297`) and Production reach (d) (`brief.md:436`). The new docs sentences are also wrong in this case (`docs/design/architecture/06-runtime-view.md:92`): "a refused budget profile pauses multipart retirement and nothing else" and "clears without a human once the drain retires that part record". The D1 test (`crates/custodian/tests/orphan_identity_cleanup.rs:1382`) only uses a store with no staged block, so it cannot catch this.
  - **Decision needed.** Accept the coupling and correct the docs and brief wording, or decouple the records drain (or the published-part rule) from the profile check.

- NEEDS-HUMAN [impl] — **The T4 blocking finding is real.** In `crates/custodian/src/orphan_identity.rs:1884-1890`, the `orphan_identity_blocks` counter is incremented inside `emit_noted` (`:1908-1912`), which only runs while `named.len() < NAMED_PER_PASS` (16). `emit_unnamed` (`:1922`) only logs and counts nothing.
  - **Concrete case.** K4's 40 unreadable records add 16 to the metric, not 40. Any cause first met after the cap adds nothing.
  - **Second problem with the same counter.** It is named "blocks" but also counts `MalformedKey`, which the code calls "named, not a block" (`:901-902`), and `NoPosition`.
  - **Fix.** Count every `note` (or add the unnamed remainder per cause in `finish`). Count only real blocks under the "blocks" name, or rename it.

- NEEDS-HUMAN [impl] — **Two block rules the brief requires have no test behind them.** Each mutant below passes all 85 tests (52 integration + 33 unit).
  - **(a) J4, staged side** — `orphan_identity.rs:1242`. Changing `Err(_) => self.positions_of(chunk.id)` to `Err(_) => Vec::new()` survives. J4 only tests an *undecodable* `sidx:` entry, which goes through the other path at `:1203-1206`. Nothing tests a *decodable* `part:` or `sidx:` record whose placement the staged rule refuses.
    - Concrete case, as a probe test: part 1 names chunk 9900 with placement `[0, 1]` (RS(2,1) needs 3), there is a legacy stale mark at `(0, 9900:0)`, and 3 steps run.
    - With the fix: no marker. With the mutant: the marker is written (`fence=none certified_at=10000000`) and the stale mark is still in place.
  - **(b) J6, committed whole-chunk namer** — `orphan_identity.rs:943-947`. Dropping `.or_else(|| ev.committed_whole.clone())` survives. In the own-obligation arm (`:962-970`), that line is the only thing that reaches `committed_whole`.
    - Concrete case: a structured mark whose own `retire:bytes:` obligation is present and owes the position, plus a committed inode naming the same chunk with a wrong-length placement.
    - With the fix: blocked (`own-obligation-shared`). With the mutant: left, and the lap certifies.
  - Both paths are reachable only through damage, so this is low priority. Add one test for each.

## Attempted, could not refute

- **Red→green evidence.**
  - Green: rebuilt in a scratch copy; 52/52 integration and 33/33 unit tests pass.
  - Red: the frozen log fails G1/G2 with `(0, FragmentId { chunk: 3000, index: 0 }) was reclaimed` (`tests/orphan_identity_cleanup.rs:1048`). That is the base defect, reached through production code: `reconcile_step`, `complete_upload`, `commit_create`, `md::unlink`.
  - The other 50 tests fail on the base because no cleanup exists to write a marker. That is expected, not a false red.
- **Mutations killed** (each one breaks at least one test):
  - gate closed for stamped and `reclaiming` marks;
  - grace delay after certification, in the gate and in GC's call to it;
  - fence-generation check, in both the gate and the cleanup;
  - drop guards: inode/`seg:` bytes, lap record, unsettled-vs-moot classification;
  - no drops on an incomplete reading;
  - staged class read before committed (R2);
  - own-obligation exemption: five variants;
  - whole-chunk obligation namers;
  - `lap.clean` carried across windows;
  - `clean=no after=head` refused;
  - ahead-of-clock re-walk and its skew budget;
  - stray key in an obligation's `seg:` range;
  - GC answering `Partial` while the gate holds a mark.
- **Mutations that survived but cannot change behaviour:**
  - the marker precondition on lap begin and on certification (`:638`, `:708`): the lap-record precondition already blocks the same races;
  - the re-encode check in `Marker::decode` (`:269`): `fields`, `canonical` and `parse_fence` already reject every other spelling;
  - certification instant from `now_millis` only (`:703`): one `LoopClock` feeds both views (`crates/server/src/custodian.rs:718-723`).
- **Clock (ADR-0009):** the certification instant, the ahead-of check and GC's gate all read the loop's one clock. No second clock source.
- **Ledger key parsing:** GC (`gc.rs:2108`) and the cleanup (`orphan_identity.rs:1069`) use the same canonical-key filter, so the cleanup never skips a key GC would act on.
- **Read-through store:** `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:436`) never commits, so the error returned by `Observed::commit` (`orphan_identity.rs:1859-1863`) cannot be reached.
- **Existing tests now plant a marker** (`staged_protection.rs`, `staged_repair.rs`, `server/tests/custodian_gc.rs`, the DST rows) instead of earning one through a lap. This does not weaken the production gate. It runs those GC tests with the gate open, which is GC's less cautious mode, so their assertions are at least as strong as before.
- **Missing evidence:** C4-diff-cov timed out (`unverifiable`), so there is no coverage measure of the changed lines. The mutation run above partly makes up for it.
- **Not re-raised, settled by deferral markers:** the expired-lease arm (`// deferred: #1085`, `gc.rs:773-778`, `orphan_identity.rs:1736-1737`) and seeded DST (`// deferred: #660`, `reconciliation.rs:211-215`).

<!-- pdca:leaf-complete -->
