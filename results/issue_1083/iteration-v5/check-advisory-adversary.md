# Adversarial review — #1083 orphan-identity cleanup gate

**Short version.** The core fix held up. I could not make GC reclaim a stale-marked fragment early, and I could not land a drop over a moving reference. G1 and G2 go red on the base for the right reason. Three things are still open. Two rules the design requires have no test that goes red without them; for each I wrote a probe that passes on the fix and fails on the mutant, so these are real gaps, not equivalent mutants. And the reaper-refusal decoupling (D1) is narrower than the docs and code comments claim.

All tests and mutations ran in a scratch copy of `$PDCA_TARGET`. Baseline: 47/47 integration tests and 15/15 `orphan_identity::tests` green. I ran 42 one-line mutations: 33 killed, 9 survived (details below).

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:686`: **no test checks that a block early in a lap stops the marker at the lap's end.** Mutating `let clean = lap.clean && …` to `let clean = true && …` (the lap no longer remembers an earlier block) passes every test. The integration legs (J3a, J4, K1, …) all run with the 65,536 window, so none of them crosses a window boundary after a block. Concrete failing case, as a unit test over `run` with window 2:
  - Setup: a legacy mark at `orphan:0:77:0`, named by an unpublished `part:` record of upload 1 (`staged_namer(&meta, 1, 1, 77)`), plus six unnamed legacy marks on D server 1. Then four passes.
  - Real code: no marker.
  - Mutant: `[(Blocked,false),(Partial,false),(Partial,false),(Changed,true)]`. It certifies with the staged-named stale mark still in place. Once that part is published and superseded, that mark is G2's early reclaim again.
  - Fix: add this test, or a variant that uses an unreadable record (K1) instead of a staged namer. The brief's K1 red ("the marker written at the end of a lap that met an unreadable record") is only demonstrated within a single pass.

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:951` and `:1637`: **the "whole-chunk namer ⇒ block" rule has no test for the obligation side.** Two mutants survive every test: dropping `.or(ev.obligation_whole.as_ref())` (M34), and never recording `obligation_whole` (M39). Concrete failing case, through the production `Reading`:
  - Setup: a legacy mark at `(0, 77, 0)`, and a `{chunks}` obligation of another upload whose entry for chunk 77 lists one D server too few.
  - Real code: `Block(UntrustedNamer, …)`, naming the obligation's key.
  - M39: `Leave`.
  - Why it matters: a regression here would let the lap certify. The drain holds that obligation forever because its placement can't be trusted (`retirement/marks.rs`, `Hold::UntrustedPlacement`), so GC would judge the legacy stamp with the obligation still present. That is G2's early reclaim again.
  - The same path is reachable through production: a Complete over J4's wrong-length committed map yields a generation obligation with the same untrusted placement.
  - The brief's J4/J5 rules say "a whole-chunk namer" without limiting it to the committed or staged class. Add an obligation-side case to J4, and a `reclaiming` case to J5.

- NEEDS-HUMAN [human] — **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
  - `j3b_j3c_a_published_part_blocks_until_its_records_drain` holds the reaper refusing (`hold_drain(true)`, `crates/custodian/tests/orphan_identity_cleanup.rs:1618`), and the lap blocks on the part record.
  - The marker is written only after the refusal is lifted (`:1628-1629`). The only exit from J3b is the records drain, and a refusal skips the whole retirement leg (`crates/custodian/src/reconciliation.rs:190`).
  - So under a lasting `mpuctl` profile mismatch, one published part awaiting its records drain stops marked GC indefinitely, on a fresh deploy or after a restore. That part only needs a stale mark on one of its positions; the docs' own example is a repair's mark on a moved published fragment.
  - This contradicts `docs/design/architecture/06-runtime-view.md:92` ("a refused budget profile pauses multipart retirement and nothing else"), `reconciliation.rs:203-207` ("a refusal that recurs must not pin the gate shut") and the brief's Production reach (d).
  - D1's test (`orphan_identity_cleanup.rs:1378`) only covers a store with no staged block.
  - Decision needed: accept this narrower coupling and correct the wording, or let records-mode retirement of *published* parts run under a refusal. That leg writes no profile-sized multipart record.

- NEEDS-HUMAN [impl] — **smaller guards that are implemented but untested** (each mutant survives every test; all are damage-only paths, so low priority):
  - `orphan_identity.rs:1580`: the `ours` group-key check in `name_by_group`. Without it, a non-canonical key under a generation's `seg:` range is decoded and its chunks named (so marks can be dropped), instead of the pass being marked incomplete.
  - `orphan_identity.rs:464`: an undecodable fence record makes the pass `Blocked`. The mutant reads it as "no fence record", so the lap certifies as `fence=none` and `gate_open` accepts that marker.
  - `orphan_identity.rs:965`: the staged overflow key blocks a mark under its own obligation (J6a past `STAGED_NAMERS`).

## What I tried and could not break

- **The evidence.** In the frozen C4-verify log, 46 of 47 tests are red on the base. G1 and both G2 legs panic at `orphan_identity_cleanup.rs:1044` with "…was reclaimed": the stale-marked fragment is really reclaimed on the base. `d2` passes on the base, as it should ("answers as on the base"), and goes red when I run the cleanup on the no-fleet arm. The tests drive production code (`reconcile_step`, `commit_overwrite`, `unlink`, `complete_upload`, `reconcile_after_restore`) over in-memory redb; they don't re-implement it.
- **Mutations killed**: every brief-listed red that fits a one-line edit is killed:
  - gate without its grace window; committed maps read before the staged class;
  - own-obligation exemption widened; the "another obligation" block removed (both the direct and the staged path);
  - drop without guard records; unsettled drop counted as moot; drops committed despite an unreadable record;
  - marker read without its generation; lap/marker commit not pinned to the fence or lap record; constant lap incarnation;
  - ahead-of-clock re-walk removed;
  - D1 cleanup skipped on refusal; D3 error swallowed; D2 cleanup on the no-fleet arm;
  - both GC gate arms off; GC `gate_held` answering `Satisfied`.
- **Equivalent or harmless survivors.**
  - M10 and M48 (dropping the round-trip check in `Lap::decode` and `Marker::decode`) survive, but the field parsers already reject everything the round trip would.
  - M21 (dropping the `seg:` record from a segmented committed drop's guard, `orphan_identity.rs:1387`) survives. I found no in-tree writer that changes a `seg:` record without also rewriting the mark at the vacated position (`premark.rs:552-561` pins and rewrites it), so the mark-bytes guard already covers that race.
- **Races and liveness I attacked without success:**
  - A drop racing an unlink, overwrite, Complete or move: mark bytes, namer bytes and the lap record are all pinned.
  - The J5a grace argument across a multi-pass lap: any supersede the lap saw happened before it certified.
  - The drain: it never moves past a position without marking it (`retirement/marks.rs` header), so a mark dropped under a pending obligation is always re-marked later.
  - A deadlock between the drain's `AWAITING_GC` wait and a staged block: the ledger walk visits every obligation once a lap, so one stuck obligation doesn't stall the rest (`retirement.rs:42-45`).
  - Other reclaim paths: only `gc.rs:779` and `gc.rs:876` delete fragments, and both are behind `judge`.
  - T2 with the same backup restored twice in the same millisecond: the incarnation tells the laps apart.
- **Where the review may have been too easy.** T4 found nothing, and C5 (mutants) is `pending` in `check-gates.json`. So no gate this round checked the module doc's claim that each rule has a red test; the M17 and M34/M39 survivors show it doesn't hold. Separately, the existing GC suites plant `Marker::new(None, 0)` instead of earning it the way G3 does (`staged_protection.rs:186`, re-planted after each restore at `:559-560`). That doesn't weaken production code, but it means none of those legs shows its store could actually reach an open gate.

<!-- pdca:leaf-complete -->
