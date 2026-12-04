## Summary
**User impact:** some finished multipart uploads can never be cleaned up, and each one
permanently holds one of the cluster's limited upload slots. This affects uploads that were
completed but recorded under a clock the cleanup process doesn't use, for example after a
restore or with a differently configured gateway. Nothing ever removes them, and the existing
`wyrd mpu abort` command refuses them because they have already finished. If enough pile up,
every new multipart upload is rejected with `503 SlowDown` until someone edits the metadata
store by hand.

This PR adds `wyrd mpu expire --upload-id ID`. With it, an operator marks one such upload for
removal, and the custodian's normal cleanup deletes it and frees its slot.

Tracked in #1019. It completes the operator exit started by `wyrd mpu abort` (#1103).

## What to look at
- **The new command.** `wyrd mpu expire` takes the same strict flags as `wyrd mpu abort`:
  exactly one upload id, no wildcards, and no clock flag. It deletes nothing itself. It only
  records the operator's go-ahead on that upload, then prints the cleanup command to run and
  when to stop running it.
- **The cleanup rule.** The custodian removes an approved upload only if two things hold: the
  upload's clock really differs from the one the custodian uses, and the upload's normal
  teardown has finished. An upload on the custodian's own clock is never removed this way, and
  neither is an upload nobody approved.
- **The trade-off.** After an approved upload is removed, a client that retries "complete" for
  it gets `NoSuchUpload` instead of the original result. The docs and usage text say this.
- **Try it:** seed a completed upload stamped with clock `"logical"` in a local redb store. Run
  `wyrd mpu expire --upload-id <ID> --data-dir <DIR>`, then run the printed
  `wyrd custodian --reap-abandoned-uploads …` until the printed check says the upload is gone.
  On `main` the first command fails with `unknown mpu verb 'expire'` (exit 2), and the upload is
  never removed.

## Root cause
The custodian deletes a completed upload's record only after its tombstone window has passed.
That window is measured on the clock the upload was stamped with, so a foreign-clocked upload
is never judged. The design's operator exit (proposal 0016, decision 6) covered open and
completing uploads through `abort`, but nothing covered a completed one. That left the state
with no way out.

## Fix
- **Session record** (`crates/core/src/multipart.rs`): the `Completed` state gets one optional
  field, `operator_expiry_authorized`. Absent means unauthorized, so the field is omitted and
  never written as `false`. When present it is `true`, the last key after `completion`. Decode
  refuses `false`, `null`, and the field under any other state, so each record still has
  exactly one byte encoding.
- **Core verb** (`crates/core/src/multipart/expire.rs`, new): `operator_expire` reads the
  session. It refuses anything other than a `Completed` session under a clock other than
  `WALL_CLOCK_SOURCE`, which is the definition the deployed reaper is built with. It writes the
  authorized record in one commit that requires the session's exact prior bytes, so a session
  deleted concurrently is never brought back. On a lost CAS it answers from what the record now
  holds. If the store cannot say whether a commit landed, it settles by re-reading within a
  bounded number of rounds, like `operator_abort`. A cancelled attempt that a later read proved
  never landed is dropped, so the verb never claims a write it didn't make.
- **CLI** (`crates/server/src/cli.rs`): adds the `mpu expire` dispatch, `cmd_mpu_expire` (which
  reuses abort's flag set), the backend open, and the answer mapping. Exit codes are 0 for
  authorized or already authorized, and 1 for refused, missing, possibly ended, or still in
  doubt. Abort's refusal of a completed session now points at `wyrd mpu expire`, and it keeps
  its existing wording.
- **Custodian** (`crates/custodian/src/retirement/sessions.rs`, `retirement.rs`,
  `reconciliation.rs`): the terminal-delete gate lets an authorized `Completed` session through
  only when its `clock_source` differs from the clock of the reaper running that step. That
  identity is passed into the retirement leg through a crate-private change. A step with no
  reaper passes `None` and honours no authorization. Nothing changes after the gate: the
  obligation scan, the empty-residue check, the single delete-and-release batch, and the drain
  order (session leg before the ledger walk) all stay as they are. `reaper.rs` is not touched.
- **Docs:** `docs/design/architecture/06-runtime-view.md` §6.7,
  `08-crosscutting-concepts.md` (the multipart bullet), and the `wyrd` usage text. They cover
  the verb, the field, the trade-off, and the runbook line: when the foreign-clock alarm names
  an upload, abort an open or completing one and expire a completed one.

**Compatibility:** the session record is a closed format (`deny_unknown_fields`). A build
without this change refuses to decode an authorized record and holds that session as
undecodable. Wyrd has not shipped a release, so no older decoder exists. ADR-0050 (upgrade and
metadata-migration policy) is still Proposed. If it is accepted before this merges, the new
field will need a format epoch. That is a follow-up, not a blocker for this PR.

**Not in this PR:** the foreign-clock alarm (already on `main`), the tombstone-window
measurement (#1099), and any change to `wyrd mpu abort` beyond its refusal message. A related
"claimed an unattributed write after a settled doubt" pattern probably also exists in
`operator_abort` (`crates/core/src/multipart/abort.rs`). This was found by reading the code
only, and should be a separate follow-up issue.

## Verification
All `path:line` references below are on this branch, which is `main` with the change applied.

- **Claim:** the verb records a durable authorization and deletes nothing. The next one-shot
  then removes exactly that session, its slot records and one admission count, and leaves an
  unauthorized foreign session alone.
  - **Checked:** gate at `crates/custodian/src/retirement/sessions.rs:928`; predicate
    `expiry_authorized` at `:1002-1007`; CAS write in `crates/core/src/multipart/expire.rs`
    (`operator_expire` from `:278`; the exact-bytes `require` at `:324-326`).
  - **Test:** `crates/server/tests/multipart_operator_expire.rs:499`
    (`expire_authorizes_and_the_next_one_shot_ends_that_session_alone`).
- **Claim:** the delete still waits for teardown on the drain's existing schedule. The session
  is retained while it owns residue or an obligation, and through the pass that clears the last
  obligation. It is then deleted within a bounded number of passes, and the count is released
  exactly once.
  - **Checked:** drain order unchanged (`crates/custodian/src/retirement.rs`, `Drain`
    `:586-600`).
  - **Test:** `multipart_operator_expire.rs:587`. An independent reviewer swapped the drain
    order as an experiment, and this leg went red.
- **Claim:** the verb refuses open, completing and aborting sessions, missing sessions, and
  sessions on the reaper's own clock. Each refusal exits 1 and writes nothing.
  - **Checked:** refusal plan at `crates/core/src/multipart/expire.rs:364-379`.
  - **Test:** `multipart_operator_expire.rs:720`.
- **Claim:** only flags are accepted, for exactly one session. Rejected input is refused before
  the store opens.
  - **Checked:** `MPU_EXPIRE_FLAGS` at `crates/server/src/cli.rs:3642`; `cmd_mpu_expire` at
    `:3663`.
  - **Test:** `multipart_operator_expire.rs:774`.
- **Claim:** re-authorizing is idempotent: it exits 0 and changes no bytes.
  - **Test:** `multipart_operator_expire.rs:814`.
- **Claim:** the field has one spelling. Records round-trip byte-identically with the field
  absent and present. `false`, `null` and the field on a non-`Completed` state are decode
  errors.
  - **Checked:** field and `de_expiry_authorized` at `crates/core/src/multipart.rs:2387-2436`.
  - **Test:** `multipart_operator_expire.rs:846`.
- **Claim:** abort's refusal of a completed session names `wyrd mpu expire`.
  - **Checked:** `cli.rs:3610-3617`.
  - **Test:** `multipart_operator_expire.rs:904`.
- **Claim:** the custodian judges foreignness itself. An authorized record under the reaper's
  own clock (`"wall"`) is never removed.
  - **Checked:** clock identity passed in at `crates/custodian/src/reconciliation.rs:191`
    (fleet) and `:209` (one-shot).
  - **Test:** `multipart_operator_expire.rs:934`. This guard leg is green on `main` by design.
    It goes red if the foreign check is dropped from `expiry_authorized`.
- **Claim:** the printed commands act on the right store when `--data-dir` is relative, even if
  they are run from another directory.
  - **Test:** `multipart_operator_expire.rs:979`.
- **Claim:** under concurrency, the verb never resurrects a deleted session, never releases a
  count twice, and never claims a write it didn't see. This covers a rival delete, a rival
  authorization, and an unknown commit outcome that was applied, applied then torn down, or
  never applied.
  - **Test:** core rows appended to `crates/core/tests/multipart_abort.rs:1467-1887`, including
    `:1736`, `:1775`, `:1822` and `:1859` for settled doubt. Seeded DST rows appended to
    `crates/dst/tests/custodian.rs:9844-10143` cut the verb at every step over the simulated
    TiKV model.
- **Claim:** a fleet step with no reaper honours no authorization, and the correct consuming
  identity deletes.
  - **Test:** `crates/custodian/tests/multipart_session_terminal.rs:1316-1421`.
- **Red → green:** `cargo test -p wyrd-server --test multipart_operator_expire` on `main`
  (`48057b1`) with only the new test file added runs 9 tests: 8 fail and the guard leg passes.
  The failures are `unknown mpu verb 'expire'`, `unknown field operator_expiry_authorized`, and
  abort's stderr not naming `expire`. With the change, all 9 pass. `cargo xtask ci` passes in
  full (fmt, clippy, tests, docs, deny, and seeded DST). The `tikv` feature build compiles.

Fixes #1019
