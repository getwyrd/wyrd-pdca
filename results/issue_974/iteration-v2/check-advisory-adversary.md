# Adversarial review: issue 974

**Result: I tried to refute the evidence, the fix and the new wording, and could not.** There are no
NEEDS-HUMAN findings. I re-ran everything below in a scratch copy of `$PDCA_TARGET`, with the
toolchain available.

## Refutation attempts

- **Red→green evidence: holds.** With `stage.rs` reverted to the base, both refusal tests fail, with
  `Ok(Reserved …)` and `Ok(Staged …)`. With the fix, all 4 tests pass. They call the production
  `stage_part` and `reserve_slot`
  (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:226`, `:245`). They cannot pass vacuously:
  the bound-of-1 staging case shows all four counters (reads, commits, puts, body polls) moving.
- **The check itself (`crates/core/src/multipart/stage.rs:329`): no breaking input found.** Both entry
  points run `check` before their first store read. No other caller passes 0: the server uses
  `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and the custodian, DST and unit-test
  callers use non-zero bounds. An empty body with a bound of 0 is now refused too, which is what the
  brief's criterion (a) asks for.
- **The two pinning tests: each catches a break of the rule it names**
  (`crates/core/tests/multipart_upload_part_stage.rs:4183`, `:4208`). Making the slot-read adoption
  look at the session fails E′3. Dropping the refusal at `stage.rs:2445` fails E′4, and no other test
  in that file. Both pass on the base, as the brief says they should. The E′ tests (`e_prime_`)
  passed 20 repeat runs with no flake.
- **Round 1's rejected claim, now reworded (`stage.rs:1507`): correct.** In a throwaway test, the
  Abort ran after chunk 1's only intent landed, and a renewal then fell due while the body's end was
  pending. The call answered `NoSuchUpload` with all 6 fragments already written, as the new text says.
- **"An Abort staging does not observe can still end `Staged`" (`stage.rs:1505`): correct.** An intent
  found by its first entry read, with an Abort right after that read, ended `Staged` with 6 puts. With
  a second chunk to stage, the same kind of unseen Abort was caught at chunk 2 and answered
  `NoSuchUpload`.
- **"That is safe" (`stage.rs:2443`): no counterexample found, by reading only.** The custodian's walk
  of an `Aborting` session does not wait for leases, so it can delete the owned entry before a late
  fragment lands. It marks every position first and deletes the entry only in a later step, and GC
  keeps a mark whose write has not landed (`crates/custodian/src/retirement/sessions.rs:102`). The
  position therefore stays evidenced.

## Observations (no action needed)

- `stage.rs:2439`: "only this one has read the session" is loose when an intent takes several rounds.
  Round 1 can read an unchanged session, and round 2's entry read can then find round 1's batch. That
  earlier look came before the batch landed, so the comment's conclusion still holds.
- E′4 pins the outcome, not the second entry read: it still passes with that re-read disabled. Two
  existing tests do fail then (`e_a_held_intent_landing_before_the_session_moves_is_adopted` and
  `e_an_intent_read_that_fails_while_a_batch_is_in_doubt_keeps_the_doubt`), so the re-read is covered.
- `C4-verify` and `C4-diff-cov` are evidence for part (a) only, since part (b) changes no behaviour.
  `C5-mutants` is still pending. The mutations above were made by hand, and I ran no `cargo mutants`
  sweep.

<!-- pdca:leaf-complete -->
