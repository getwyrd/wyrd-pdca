# Adversarial review: issue 1019 (`wyrd mpu expire` + the consumer-side `foreign ∧ authorized` term)

Scope: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Every `path:line` below refers to the target tree at `$PDCA_TARGET`. I re-ran the parts I could in a scratch copy, which I have since removed: `cargo test -p wyrd-core --test multipart_abort` with three extra rows added, then with one hand-applied mutant.

## Refutations that landed

- NEEDS-HUMAN [impl] — **The T4 blocking finding reproduces when run. The verb reports a write it never made.** In `crates/core/src/multipart/expire.rs:287`/`:303`, `landed` is "the read found one of `doubt.puts`". `puts` is only ever appended to (`expire.rs:405-406`). `settle` (`expire.rs:429-438`) clears `unsettled` but never removes the put of an out-of-flight commit that the next read showed was not applied.
  - **Failing case** (scripted wrapper of `crates/core/tests/multipart_abort.rs`): `script([Unknown { applied: false, may_still_commit: false }, RivalExpireFirst])`. The verb returned `Ok(AuthorizedUnattributed { epoch: 2 })` and made 2 commits. The variant's own doc expects `AlreadyAuthorized`, because this run's only unknown commit was read back unapplied and its retry lost.
  - **Effect:** the CLI then writes the `operator-expire-authorized-unattributed` audit line (`crates/server/src/cli.rs:3780`) for a run that provably wrote nothing. That breaks the brief's "claim no more than the store showed" (brief.md:395-396).
  - **Fix shape:** in `settle`, once a successful read finds none of `puts` and nothing is `held`, clear `puts`. An out-of-flight commit followed by a read of the old bytes never landed, because a `Completed` record cannot move back from authorized. Add the row above. The shipped (X) rival row (`multipart_abort.rs:1564`) has no earlier unknown outcome, so it cannot see this.
- NEEDS-HUMAN [impl] — **Nothing tests `Doubt::settle`. This is half of the doubt-tracking design.** C5 lists `replace Doubt::settle with ()` (`expire.rs:430`) as MISSED. I confirmed it by hand: with `settle` turned into a no-op, all five (X) rows still pass. The brief's "unknown outcome, unapplied" row (`multipart_abort.rs:1655`) ends in an acknowledged commit, so it never shows whether the doubt was cleared. The (Y) fates (`Unknown`, `crates/dst/tests/custodian.rs:9312`) don't either.
  - Two concrete cases answer correctly today. I added both as rows: they pass on the patch and fail under the mutant. No shipped test would catch either one regressing:
    - **(a)** `[Unknown { applied: false, may_still_commit: false }, Fail { transient: true }]` must be `Err(Stopped)`. The mutant answers `InDoubt` ("may have been applied").
    - **(b)** `[Unknown { applied: false, may_still_commit: false }, DeletedFirst]` must be `NoSuchUpload`. The mutant answers `AbsentAfterDoubt`.
  - Add (a), (b) and the T4 row to the (X) set.
- NEEDS-HUMAN [impl] — **Nothing tests a relative `--data-dir` for the expiry, so the one-shot command it prints can name the wrong store without any test failing.** C5 lists `cli.rs:3699:31 replace == with !=` as MISSED. The abort's copy of the same branch (`cli.rs:3330`) is guarded by a relative-path leg (`crates/server/tests/multipart_operator_abort.rs:928-986`). The new file always passes an absolute directory (`crates/server/tests/multipart_operator_expire.rs:105`, `:181`).
  - **Failing case under the mutant:** run `wyrd mpu expire --upload-id X --metadata-backend redb --data-dir store` from `/a`. It prints `wyrd custodian --reap-abandoned-uploads … --data-dir 'store'`, which acts on a different store when run from anywhere else.
  - Severity is low. Either add the relative-path leg (the brief's "copy, don't share" list at brief.md:289-295 omitted it) or route both verbs through one shared flag/path resolver.

## Claims in the record that are overstated (no action on the patch)

- **C4-verify count.** `check-gates.json:48` says "8 test(s) ran red". The RED leg actually reads `1 passed; 7 failed` (`gate-logs/C4-verify.log:400`). The one that passed is D10, a guard leg that brief.md:99-101 says is green on the base. So the red→green evidence is what the brief designed, and only the harness's count is wrong. Not a refutation.
- **The other three MISSED mutants are not real coverage gaps:**
  - `de_expiry_authorized → Ok(true)` (`crates/core/src/multipart.rs:2422`) accepts and rejects exactly the same inputs. `decode_session_record` runs `require_canonical` (`multipart.rs:3092`, `:2273-2283`), which still refuses `false` and `null` because they re-encode as `true`. Only the error text changes.
  - The two `state_name` mutants (`expire.rs:381`) would be killed by the server D5 leg, which asserts `Open@2`, `Completing@3` and `Aborting@3`. cargo-mutants only runs a core-crate mutant against the core crate's tests, so that leg never saw them.
  - The `ExpireStop` Display mutant (`expire.rs:223`) only changes message text. Trivial.

## Tried to refute and could not

- **Red→green and production reach.** The new file drives the real `CARGO_BIN_EXE_wyrd` over a real redb store. It does not call a re-implementation. D2 consumes the authorization through #625's real one-shot (`reconcile_step` record-only, `crates/custodian/src/reconciliation.rs:196-209`). D1 first shows the defect: a one-shot alone leaves both sessions in place. The base reds are the ones the brief predicted: unknown verb with exit 2, and an unknown field at decode.
- **Resurrection.** Every round commits `require(mpu:<id> == read)` (`expire.rs:321`). A late landing after the terminal delete gets `Conflict`; the (Y) `InFlight` fate and the (X) `DeletedFirst` row both show this.
- **Foreignness is judged where it is consumed.** See `crates/custodian/src/retirement/sessions.rs:1002-1007`. A step with no reaper honours no authorization (`d_an_authorized_foreign_session_ends_only_on_a_pass_that_reaps`). An authorization on a `wall` session ends nothing (D10). The verb and the consumer use the same identity in production (`crates/server/src/custodian.rs:520-524`).
- **Drain preconditions and order.** Only the tombstone gate at `sessions.rs:928` changed. The obligation scan, the owned-range precondition and the order (session leg before ledger walk) are untouched. D4 asserts the session is retained through the pass that clears the last obligation, and that the count is released exactly once.
- **Codec identity.** The field has one spelling and one position, and is refused under any other state or at the top level (D8). The widest-`Completed` size bound now includes the field (`multipart.rs:2671-2682`).
- **Not raised, settled under the rubric.** The tombstone term's `¬foreign` conjunct carries an in-code `// deferred: #1099` marker (`sessions.rs:993`).

<!-- pdca:leaf-complete -->
