# Adversarial review — issue 1083 (orphan-identity cleanup and gate)

Advisory only. I re-read the red→green evidence, tried to break the fix, and ran three probes in a
scratch copy of `$PDCA_TARGET`. The probe tests are saved beside this file as
`adversary-probes.patch`; the production source was unchanged for every result reported below.

**The evidence holds.** `gate-logs/C4-verify.log` shows a real base red: 44 of 45 tests fail with
the production code reverted. G1 and G2 fail because GC reclaims the stale-marked fragment through
`reconcile_step` ("(0, FragmentId { chunk: 1000/2000/3000, .. }) was reclaimed"), which is the
production path, not a copy of it. D2 passes on the base, which is expected: it asserts base
behaviour. Two parts of the fix still fail under concrete inputs, and one rule has no test.

- NEEDS-HUMAN [human] — **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
  - Probe `adversary_a_refusing_reaper_still_pins_the_marker`: `rig.session` → `plant_parts` → production `complete_upload` → `hold_drain(true)` (profile mismatch) → production `md::unlink` → 12 full steps, each advancing the clock one grace window. Result: no marker, the `part:` record is still stored, and the lap is blocked on it.
  - Control `adversary_control_without_refusal_the_marker_is_written`: the same sequence without the refusal certifies within 6 steps.
  - D1 (`crates/custodian/tests/orphan_identity_cleanup.rs:1363`) uses only a plain object, so it cannot see this case.
  - The docs claim that "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`) is false here.
  - Without a refusal, the same block clears only when the records drain catches up. On a store where large just-completed objects are often deleted or overwritten, each such block restarts a lap of ⌈L/W⌉ passes. I did not measure that.
  - This needs a design decision, not a test fix. Options: accept it and document that the marker waits on the operator fixing the profile; let the records drain run under a refusal; or narrow the staged rule for a published part's leftover records, which is what iteration 3 rejected.

- NEEDS-HUMAN [impl] — **Confirmed with a reproduction: the batch review's blocking finding is real.** A lap's identity is only (fence generation, start millisecond) (`crates/custodian/src/orphan_identity.rs:581`). A second lap begun in the same millisecond writes byte-identical `LAP_KEY` bytes, so an older in-flight pass's guards pass again.
  - Probe `adversary_same_millisecond_lap_lets_an_old_pass_certify_over_a_restored_stale_mark` (unit test in `orphan_identity/tests.rs`, all passes at `NOW`):
    1. Restore an image holding a committed object with a stale legacy mark.
    2. Pass A begins a lap, drops the stale mark, and reaches its marker commit.
    3. Before that commit lands: restore the same image again (the mark is back, the lap record is gone, the fence bytes are identical). Pass C then begins a lap at the same `NOW` and stops on a transient `inode:` read fault, which leaves its new lap record exactly as begun.
    4. A's marker commit lands: `Marker { fence_generation: Some(1), certified_at_millis: 50000000 }`, with the restored stale mark `b"1"` still on the committed fragment.
  - From there, G2's bug returns: once that object is superseded and the gate is open, the stale mark is judged by its old stamp.
  - This needs a repeated clock reading, from a clock that was set back (the module already handles that case for the marker) or a test clock, plus a pass in flight across a restore. It is narrow, but it contradicts the docs sentence "a second restore of the same backup included" (`06-runtime-view.md:92`) and the module doc at `orphan_identity.rs:109-114`.
  - Fix direction: give each lap an identity that cannot repeat, for example a counter carried forward in the marker or lap record, or a random nonce. Add this probe as the red test.

- NEEDS-HUMAN [impl] — **The "another obligation names it through a staged record" block has no test.** The path at `crates/custodian/src/orphan_identity.rs:1418-1438` (the set at `:1434`) blocks a structured mark when another session obligation of the same upload owes a staged record naming the position. I disabled that `if` in scratch, and all 13 `orphan_identity::tests` and all 45 `tests/orphan_identity_cleanup.rs` tests still passed.
  - J6's "another obligation" leg (`orphan_identity_cleanup.rs:1881`) only exercises the direct generation-obligation path (`orphan_identity.rs:1573`).
  - P2's staged-namer test (`orphan_identity/tests.rs:770`) uses legacy marks, for which this block never changes the verdict.
  - Missing case: a structured mark of `s:U:0 {parts:{1}}` on a position part 1's record names, plus a second obligation `s:U:1 {session, parts: all}` that also owes part 1. The brief's J6 rule says this blocks; with the path removed, it is left and the lap certifies.
  - C5 mutants are deferred to the settled round and would likely flag this too; adding the case now is cheap.

**Attempted to refute, could not:**
- The drop guards. Unlink and overwrite change the mark's bytes. A Complete changes the inode without touching the mark, and that is reported as unsettled, which restarts the lap (`orphan_identity.rs:1720-1735`).
- The staged → committed → obligations reading order against publish, supersede and records-drain moves.
- The gate's placement in `judge` (`crates/custodian/src/gc.rs:711`, `:729-730`).
- Marker validity across restores by fence generation. Generation 0 is refused both by the fence codec and by `Marker::decode`.
- The lap cursor over decimal (non-fixed-width) `orphan_key`s. Resume and cursor both use byte order, so they agree.
- The two clocks feeding `certified_at`. The deployed loop wires one `LoopClock` to both (`crates/server/src/custodian.rs:718-723`).
- Exact-bytes decode→encode for `Marker` and `Lap`.

I did not raise the seeded-DST gap (`// deferred: #660`) or the expired-lease arm (`// deferred: #1085`). The rubric treats both as settled deferrals.
<!-- pdca:leaf-complete -->
