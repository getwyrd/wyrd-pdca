## Summary
**User impact:** Anyone relying on the multipart upload design would believe that
a slow disk or object store can never leave unclaimed data behind after an upload
is torn down. It can: some storage space is never freed, and some internal
cleanup records pile up without limit. No data is lost.

This PR corrects the design documents to say what the code does, lists the cases
that still leak, and adds a test for the case that is handled. It changes no
production code. The leaks are not fixed here; #1225 owns that.

Reported in [#975](https://github.com/getwyrd/wyrd/issues/975).

## What to look at
- **The claim that was wrong.** The design said the time limit on a fragment
  write also limits when the data can appear on disk. It only limits when the
  write is accepted. A write that stalls while being saved can finish much later.
- **What still protects a late write.** The cleanup process leaves a note at each
  place an unfinished upload planned to write. Garbage collection keeps those
  notes however old they get, so data that arrives late at one of those places is
  still removed.
- **What is not covered.** Notes for data that never arrives are kept forever.
  Data that arrives where there is no note is kept forever too.
- **Files.** Proposal 0016 (still a draft), one new row in the architecture risk
  register, and one new test. To run the test:
  `cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_`

## Root cause
The storage contract has the caller and the D server check `W_write` before a
fragment is published, and publication itself (a `rename`, an object `PUT`) can
straddle the deadline, in which case the store answers `WriteEffect::Unknown` and
leaves the bytes. Proposal 0016 instead treated `W_write` as a bound on when the
bytes land, and relied on `G_orphan > W_write + δ_clock` to keep every late
fragment covered by an `orphan:` mark.

## Fix
- **Proposal 0016** now says `W_write` bounds acceptance, not effect, at each
  place that claimed otherwise: decisions 4.2 and 5, the knob and clock tables,
  the failure-mode tables, the X rows and the file-change list. The invariant
  statements that promised every byte has a way to be reclaimed now name the
  exceptions. Older X rows keep their history and gain a note.
- **The mechanism** is stated as it is: GC's sweep of fragment-less marks keeps a
  non-`reclaiming` mark whose event is not a retirement token. The reaper's
  owned-staging walk writes `<upload-id>:<epoch>`, which is not one. A retirement
  drain's mark is swept once its obligation is gone.
- **Leaks recorded, owned by #1225:**
  1. walk marks over positions no fragment reaches, so the `orphan:` ledger grows
     without bound;
  2. a late fragment at a position the walk did not mark (undecodable owned
     entry, or a placement damaged where the write went);
  3. a committed part's fragment rebuilt in place that lands after a later
     retirement's mark was swept.
- **Risk register** §11 gains one row for this.
- **Test:** one new leg in `multipart_session_terminal.rs`.

One side effect to know about: the edit moves text in proposal 0016, so code
comments that cite it by line number (`0016:NNNN`) past about line 870 now point
at shifted text. Some comments also still repeat the old claim. Neither is
changed here, to keep this PR free of production code.

## Verification
- **Claim:** publication can straddle the write deadline.
- **Checked:** `crates/traits/src/lib.rs:1128-1141` on `main` (`6a34d54`): the
  store returns `Unknown` rather than `Ok(())` and the bytes stay where they are.
- **Claim:** GC keeps the reaper walk's marks however old.
- **Checked:** `crates/custodian/src/gc.rs:1084-1087` (the
  `event-may-await-write` arm) and `:1077-1083` (the `draining-retirement` arm),
  same commit.
- **Claim:** a fragment landing long after every deadline, at a position the
  entry names, is still reclaimed, and the committed object's fragments stay.
- **Test:**
  `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`
  in `crates/custodian/tests/multipart_session_terminal.rs`. It pins behavior
  `main` already has, so it passes with and without this PR. To show it can fail,
  the `event-may-await-write` arm was removed temporarily: the new test failed
  and the two existing E2 and E3 tests still passed.
- **Not tested:** the three leak cases are documented, not newly pinned. Only the
  undecodable-entry case already has a test (E3).
- **Gate:** `cargo xtask ci` passes.

Fixes #975
