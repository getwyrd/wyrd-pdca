# Adversarial review — #1083 orphan-identity cleanup gate

One refutation landed, and I confirmed it by running it. It is a design interaction, not a coding slip: a reaper refusal still stops all marked GC, by way of the staged-block rule. Everything else I attacked held. I could build and run the tests in a scratch copy, so this verdict is not provisional.

## Findings

- NEEDS-HUMAN [human] — **A reaper refusal still stops marked reclamation store-wide, through the staged block** (`crates/custodian/src/reconciliation.rs:190` vs `:217`; `crates/custodian/src/orphan_identity.rs:982-983`; `crates/core/src/metadata/ops.rs:176-178`). The cleanup now runs whatever `reap()` answers. But the records drain sits inside the refused retirement leg, and it is the only thing that removes a published upload's leftover `part:`/`psum:` records. The "any other mark" rule blocks on any mark that a leftover part record names. An ordinary `unlink` or overwrite writes plain-timestamp marks (`ops.rs:176-178`). So once a multipart object published during a refusal is deleted or overwritten, every lap blocks and no marker is ever written.
  **Concrete failing case.** I ran this through the new test file's own rig, in a scratch copy. Setup: D1's refusing reaper (`hold_drain(true)`); one object published by the production `complete_upload`; then a production `unlink` of that object and of an unrelated plain object. No stale mark was planted.
  - Patched tree, 30 full passes with the clock moving one grace window each: every step answered `Blocked`, with 90 `staged-named` blocks naming `part:00000000000000000000000000000001:000001`. No marker was written, and the plain object's 3 fragments were never reclaimed.
  - Base tree (production files reverted), same probe: the plain object's fragments were reclaimed.
  - Patched tree with a working reaper: marker on step 1, and the plain fragments were reclaimed.

  The 2026-12-04 decision rejected the reaper coupling to avoid exactly this outcome ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included").
  **Claims this refutes:**
  - brief Production reach (d): "A profile mismatch pauses multipart retirement as on the base, and nothing else";
  - `docs/design/architecture/06-runtime-view.md:92`: "a refused budget profile pauses multipart retirement and nothing else", and that the repair-mark staged block "clears without a human once the drain retires that part record" (under a refusal the drain never runs);
  - the comment at `reconciliation.rs:206`: "a refusal that recurs must not pin the gate shut".

  D1 (`crates/custodian/tests/orphan_identity_cleanup.rs:1433-1468`) only deletes a plain object, so it cannot see this.
  **Why this is a human call:** there are two ways out.
  1. Accept the limit. Document it in the docs and code comment, and add a test that pins the behaviour.
  2. Change the design. For example, retire a published upload's leftover records without the reaper, or stop blocking when the committed map names the same position through the same placement. The second option reopens the iteration-3 staged rule that the brief rejected.

## Attempted, could not refute

- **The red→green evidence.** G1 and G2 go red on the base for the right reason: `assert_kept` at `crates/custodian/tests/orphan_identity_cleanup.rs:1100` reports "was reclaimed" (`gate-logs/C4-verify.log`). They do not fail just because no marker exists. Many other legs fail on the base only because the base never writes a marker (for example `:959`, "no marker within 2 steps"). Those legs depend on the mutation reds the brief names, which I did not re-run.
- **Drop guards (R1/R3).** A drop requires all of these to be unchanged: the mark's bytes, the lap record's bytes, and either the inode root plus the `seg:` record that named the position, or the obligation plus its `seg:` record (`orphan_identity.rs:1736-1751`, `:1394-1404`, `:1605-1606`). Every unreference I found (unlink, overwrite, Complete, repoint) changes at least one of them.
- **Restore and repeated laps (T2).** Starting a lap and every later commit require the lap record's exact bytes, which carry a random incarnation (`orphan_identity.rs:394-396`, `:636-641`, `:696-699`). The fence generation cannot be 0 (`NonZeroU64`, `crates/core/src/multipart/fence.rs:36`), so building the marker directly at `orphan_identity.rs:705-708` cannot produce one that fails to decode.
- **Staged and committed reading vs GC.** The cleanup walks sessions first, exactly as GC's `staged_fragments_observing` does (`crates/custodian/src/gc.rs:1617-1662`), including a damaged `sidx:` value naming its whole chunk. Both skip inodes that are not committed (`orphan_identity.rs:1336`, `gc.rs:1304`). I found no record one reader sees and the other misses.
- **A window of malformed keys.** The `NoPosition` exit (`orphan_identity.rs:1093-1100`) needs a full 65,536-key window of malformed ledger keys. It is named for a human, which the brief allows.
- **Existing tests.** The existing GC tests (for example `crates/custodian/tests/gc.rs`) are born with a marker certified at instant 0. That is a valid marker plus one grace window, not a weakened gate.
<!-- pdca:leaf-complete -->
