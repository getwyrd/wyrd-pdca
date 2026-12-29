# Adversarial review: issue 974

**Result: not refuted.** I tried to break the evidence, the check and the new wording. Nothing here
needs a human decision or another build round, so no bullet is tagged NEEDS-HUMAN. I re-ran the tests
and mutations below in a scratch copy of the target.

## Attempted, could not refute

- **The red→green proof is real** (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:282`, `:296`).
  With `stage.rs` reverted, both refusal tests fail for the stated defect: `stage_part` returns
  `Ok(Staged)` with no chunks, `reserve_slot` returns `Ok(Reserved)`. With the fix, 3 of 3 pass. The
  tests call the production entry points. The "nothing was touched" assertion is not vacuous: the
  bound-of-1 test (`:312`) shows the same log records `get`, `scan`, `commit`, `put` and `body`.
- **The check covers both entry points, and no production caller is newly refused**
  (`crates/core/src/multipart/stage.rs:329`). The one production request uses the constant
  `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and a stored profile with 0 is already
  refused (`crates/core/src/multipart/admission.rs:215`).
- **The two pinning tests catch the behaviour changes they are for**
  (`crates/core/tests/multipart_upload_part_stage.rs:4185`, `:4208`). A session read added before the
  slot-read adoption turns only E′3 red. Adopting without `moved_on` at `stage.rs:2439` turns E′4 red
  (and one older test). Both pass on the base too, as the brief says. 200 runs of the E′ tests gave no
  failure.

## Observations, not blocking

- **The public doc names one exception, and there is another** (`stage.rs:1495-1498`). It says a session
  observed to have left `Open` is answered `NoSuchUpload`, except for `WriteEffectUnknown`. Failing case,
  which I ran: E′4's schedule, plus a store fault on the entry re-read that follows the session read.
  Staging has then read the session as `Aborting`, but answers `Err(InDoubt { cause: Store(..) })`. The
  behaviour is right, since the doubt is kept. The sentence is what the brief asked for, and a store
  fault overriding a refusal is the module's general rule, so I do not ask for a rebuild. If the doc is
  edited again, "unless a store fault leaves an intent or renewal in doubt" would close the gap.
- **Two of the three "adopted without a look at the session" paths have no test**
  (`stage.rs:2433-2435`). I added a session read before adoption on the `Committed` path (`:2366`), and
  separately on the entry-read path (`:2383`). All 94 tests in the two files stayed green each time. The
  brief asked only for the slot-read path and the moved-session path, so this meets the criterion. But the
  comment's claim about the ordinary `Committed` path rests on reading the code, not on a test.
- **E′4 does not prove that the commented branch ran** (`stage.rs:2419-2439`). With that whole branch
  disabled, E′4 still passes, because the `moved_on` at `:2443` gives the same refusal. The branch itself
  is covered: two older tests fail without it (`multipart_upload_part_stage.rs:3888`, `:3980`). So E′4
  pins the outcome, not the route.
- **Cosmetic:** `stage.rs:1491` is a 115-column doc line left unwrapped by the edit. `cargo fmt` does not
  catch it, and I found no written line-length rule in `AGENTS.md` or `CONTRIBUTING.md`.

## Gate evidence

- `C5-mutants` is `pending` in `check-gates.json`, so no whole-diff mutation sweep backs this round. The
  five hand mutations above cover the adoption logic. I did not mutate the new check separately, because
  the red leg already removes it.

<!-- pdca:leaf-complete -->
