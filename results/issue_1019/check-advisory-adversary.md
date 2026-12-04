# Adversarial review — issue 1019 (`wyrd mpu expire`)

**Verdict: not refuted.** I tried to break the evidence, the fix and the verdict, rebuilt the patch in a scratch copy and re-ran the proof myself. Every attack below failed. **No finding needs a human or another build (no NEEDS-HUMAN items).** The bullets record what I tried, so sign-off can see what was covered. Line numbers are on `$PDCA_TARGET`, which has the patch applied.

## The evidence

- **I re-ran red→green and it holds.** I copied the target to scratch.
  - **Green:** `cargo test -p wyrd-server --test multipart_operator_expire` passed 9 of 9.
  - **Red:** I reverted the five production files to base and kept the new test. 8 failed and 1 passed. Each failure was for the right reason:
    - `unknown mpu verb \`expire\`` for D1–D7 and the relative-`--data-dir` leg;
    - D8 failed with `unknown field \`operator_expiry_authorized\``;
    - D9 failed because abort's stderr does not name `expire`.
  - The one pass on base is D10 (`crates/server/tests/multipart_operator_expire.rs:933`). The brief made it a guard leg that is green on base by design.
  - Every leg drives the real binary (`CARGO_BIN_EXE_wyrd`) over a real redb store. None runs a copy of production code.
- **One gate claim is overstated (wording only).** The C4-verify `path_line` in `check-gates.json` says "9 test(s) ran red". The log (`gate-logs/C4-verify.log:472`) and my own run show **8 red + 1 guard leg green**. The gate result is right; only the summary sentence overcounts.
- **D4's conditional retention check really runs.** The leg asserts "retained through the one-shot that clears the last obligation" only inside an `else if owed_before` branch (`multipart_operator_expire.rs:676-684`). I suspected that branch never fires.
  - I logged each run. The branch fires at one-shot 4 (`owed_before=true owed=false owning=false present=true`), and the delete follows at one-shot 5.
  - The order is forced by production, not by luck. The ledger walk waits on a session obligation while the session still owns `sidx:` entries (`crates/custodian/src/retirement/marks.rs:250-259`).
  - I then swapped the drain's order (`walk_ledger` before `sessions::reconcile`, `crates/custodian/src/retirement.rs:606-607`). D4 went red at `:679-683`. So D4 does pin the order the brief forbids changing.
  - Optional hardening, not a defect: the leg never asserts that this branch fired (`:699-702` checks only `ended_owing_obligation && ended_owning_entry`). A future drain-timing change could make it vacuous without anyone noticing.
- **Negation 6 holds.** I made `expiry_authorized` (`crates/custodian/src/retirement/sessions.rs:1002-1007`) honour any reaper, so it no longer checks that the session is foreign. D10 went red at `multipart_operator_expire.rs:951-955`: the wall-clocked authorized record was deleted.

## The fix

- **Core verb's doubt handling (`crates/core/src/multipart/expire.rs:436-473`): no case found that breaks it.** I traced cases the (X) rows do not script directly:
  - a held commit (`may_still_commit`), then an out-of-flight unknown on the same bytes, then a rival authorization → `AuthorizedUnattributed`;
  - a held commit, then a read that fails → `InDoubt`;
  - a held commit, then the record is gone → `AbsentAfterDoubt`;
  - an out-of-flight commit with `applied:true`, then a read that fails → `InDoubt`;
  - a held commit kept until the rounds run out → `InDoubt{may_still_commit}`.

  Each answers no more than the reads showed. The CAS (`:325`) blocks resurrection; the `DeletedFirst` row and DST `Fate::InFlight` exercise this, and both ran green under C4-ci (`gate-logs/C4-ci.log:989,5177`). The bug the last sign-off reproduced (a settled cancelled attempt followed by a rival → `AlreadyAuthorized`) is fixed in `settle` (`:456-473`), and the three rows it asked for are present and green (`C4-ci.log:985-987`).
- **Clock identity: no gap between where the verb checks and where the custodian consumes.** The verb refuses against `WALL_CLOCK_SOURCE` (`expire.rs:372`). The consumer compares against the step's reaper `clock_source`, which every production reaper shape sets to that same constant (`crates/server/src/custodian.rs:523`).
  - The fleet loop's only retirement-bearing pass carries the reaper (`custodian.rs:847`). So production never runs the leg with `clock_source: None`, the case where no authorization is honoured.
  - The fleet arm is covered by `d_an_authorized_foreign_session_ends_only_on_a_pass_that_reaps` (`C4-ci.log:2075`).
- **No path overwrites the authorization.** No production code rebuilds a `Completed` state from an existing one; the only constructors are `completed()` from `Completing` and `expiry_authorized()`. The post-restore pass treats `Completed` as `Settled` (`crates/custodian/src/restore.rs:1139`). An authorization can't be silently dropped or carried forward.
- **Missing `¬foreign` on the tombstone term: not raised.** It is marked `// deferred: #1099` (`sessions.rs:993`), which the rubric treats as settled. It is also unreachable today: `ReaperPolicy` defaults the tombstone input to `Retain` (`crates/custodian/src/reaper.rs:316`), and the server only uses the default.

## The verdict and the C5 survivors

- **`state_name` → `""` / `"xyzzy"` (`expire.rs:385`) is not a real gap.** cargo-mutants only ran the mutated package's tests (≈6 s per mutant, core only). I applied `Open => ""` and ran the server suite: D5 went red at `multipart_operator_expire.rs:758-761`, because the refusal no longer names `Open@2`.
- **`de_expiry_authorized` → `Ok(true)` (`crates/core/src/multipart.rs:2421`) behaves the same as the real code in production.** `decode_session_record` re-encodes the record and compares bytes (`multipart.rs:3092`). So `false` or `null` read as `true` still fails to decode, and no production code decodes `SessionRecord` any other way.
- **`ExpireStop` Display → empty (`expire.rs:227`) survives because nothing tests that text.** If it broke, the operator's stderr on an `InDoubt`/`Stopped` exit would lose its cause. That is a cosmetic, optional test addition, not a correctness defect.
- **C4-diff-cov is unverifiable because `cargo-llvm-cov` is not installed.** That is a missing tool, not evidence against the fix.
- **One question was already open before this review.** ADR-0050 is Proposed; once Accepted, it would require a format epoch for a field added to a closed record. The brief leaves this to sign-off, and I found nothing that changes it.

Attacks tried and failed:
- the red→green proof, re-run independently;
- whether D4 is vacuous, and a drain-reorder negation;
- negation 6 (drop the consumer's `foreign` check);
- doubt-settling cases beyond the scripted rows;
- a mismatch between the verb's clock and the consumer's;
- an authorization dropped by another writer;
- the four C5 survivors.

Nothing here needs a human decision or another round with the builder.
<!-- pdca:leaf-complete -->
