# Brief — issue 1303 / rebalance-names-unreadable-drain-records

- **Slug:** rebalance-names-unreadable-drain-records
- **Track:** alpha
- **Defect:** when rebalance meets a drain record (`desired:dserver:<id>`) it cannot read, it skips
  the record and says nothing. `draining_servers` (`crates/custodian/src/desired_state.rs:167-184`)
  drops a value that is not UTF-8, is no known lifecycle, or that the store refuses to return as too
  large. Rebalance (`crates/custodian/src/rebalance.rs:180-183`) then answers `Satisfied` when no
  other drain is recorded. The operator never learns that the drain is stalled. Destinations exclude
  only the readable drains (`rebalance.rs:557`), so evacuating another server can put fragments on
  the one being retired.
- **Success criterion:** `crates/custodian/tests/unreadable_drain_record.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with a rebalance context, and shows for an
  unreadable record of server S:
  (a) **alone:** the pass answers `Blocked`, not `Satisfied`, and one audit event names the record's
  key. That holds whether S holds fragments or not;
  (b) **not a destination:** with a readable drain on server 1 and S free, the evacuated fragment
  goes to another free server. When S has the only free failure domain, nothing is written to S, the
  fragment stays, and the pass answers `Blocked`;
  (c) **the readable drains are still carried out:** with readable drains on both sides of S's
  record in key order, both servers are emptied in that same pass, which still answers `Blocked`;
  (d) **hold only:** while S has no readable record, fragments on S stay where they are, and the
  record is unchanged byte for byte;
  (e) **recovery:** once the record is replaced by a readable lifecycle, the next pass empties S.
  Once it is deleted instead, the next pass answers `Satisfied`, and S may be chosen again;
  (f) **two rows for one server:** `desired:dserver:2` and `desired:dserver:02` both name server 2.
  With one readable and the other not, whichever is which, that pass empties server 2, never chooses
  it as a destination, names the unreadable row's key, leaves both rows unchanged and answers
  `Blocked`.
  Cases (a) to (d) run for a short value that does not decode, for one that is not UTF-8, and for
  100,001 bytes on a store that refuses them. (a) also runs for a key under the prefix that names no
  server (`desired:dserver:x`). `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner over in-memory redb. On the base, (a) answers
  `Satisfied` with no event, and (b) moves the fragment to S. Plan reproduced both on `bd13ee0`: (a) for
  a short value, a refused one and the key `desired:dserver:x`; (b) with server 1 draining, a record that
  does not decode for server 2 and a chunk on servers 1, 3 and 4. (f) is red by reading: the base
  empties server 2 but emits nothing and does not answer `Blocked`. No shipped store refuses a value
  yet, so the refused leg needs a small wrapper in the test, like the one at
  `crates/custodian/tests/oversized_value_readers.rs:179-267`.
- **Invariant to restore:** a recorded drain request is never lost without a word. Every row under
  the drain prefix is either acted on, or named to the operator, held, and counted against the
  pass's answer, whatever is wrong with it. Rebalance never picks a server as a destination because
  its drain record cannot be read. Sources: `docs/principles.md` §5 C-1 (every state has an actor that exits
  it; here that is the operator, who must be told); ADR-0045 decision 3 (maintenance loops classify,
  skip and emit NEEDS-HUMAN, and never act on or rewrite a malformed record); wyrd `AGENTS.md`,
  "Absent or unsupported entries"; proposal 0016 decision 2
  ("Bounding the drain stall"), whose drain fence tests that the record is absent, whatever its value.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1311
- **Ordering note:** 1311 edits `rebalance.rs` and `06-runtime-view.md` too, so the two must not be
  built on the same base. Neither needs the other. #1282 depends on both.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** rebalance's silent loss of a drain request it cannot read, and the false `Satisfied`
  and the unsafe destinations that follow from it. / out of scope: emptying a server whose record is
  unreadable (Decision 1); `reconciliation_status` and the multipart staging writer
  (`crates/core/src/multipart/stage.rs:1121`), which already treat any record as a request; the
  drain fence on a committed move's own commit, and the drain filter for repairs of committed objects,
  which 0016 requires and the code lacks (#1120 owns both); rewriting or
  deleting a damaged record; making stores refuse values (#1282).
- **Repro instruction:** on in-memory redb, commit an object with a fragment on server 2, put
  `not-a-lifecycle` under `desired:dserver:2`, and run one rebalance step. It answers `Satisfied`,
  moves nothing and emits nothing about the record.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/unreadable_drain_record.rs` (NEW). It must be the only file
  this patch adds under any `tests/` directory: the verify gate runs every added one as a test of its
  own. It must not name a symbol this patch adds, or the red leg will not compile.
- **Citations expected:** path:line on the target branch for every change. Peers in the same file:
  a contained object withholds the certification at `rebalance.rs:231`, and `emit_unresolvable`
  (`rebalance.rs:840`) names a record on the audit seam. Escape the key with `crate::gc::object_name`
  as that callsite does.
- **Prior-art check (triage cycles):** searched by file path (`desired_state.rs`, `rebalance.rs`) in
  merged history, open PRs and closed unmerged PRs, on `bd13ee0`. No earlier attempt. #1281 (merged
  as PR #1313) left this out on purpose and put `// deferred: #1303` at `desired_state.rs:173`.
- **Disposition hint:** likely-fix

## Decisions this brief makes

1. **Report and hold; do not empty the server.** The value is what says which lifecycle was asked
   for, and it is unreadable. ADR-0045 decision 3 forbids acting on a malformed record. Holding loses
   no data, and the operator fixes it by writing the record again.
   **A readable record for the same server wins over the hold.** The id is parsed as a number
   (`crates/core/src/metadata.rs:482`), so two keys can name one server. The readable row is a drain
   request in its own right, and the issue asks that every readable one is still carried out. Acting
   on it does not act on the damaged row, which is still named and still withholds `Satisfied`.
2. **The answer is `Blocked`.** Its documented meaning fits: the loop did all it could read and
   refuses to certify the rest (`crates/custodian/src/reconciliation.rs`). `Partial` would say the
   next pass finishes the job, and it would not.
3. **A key that names no server is reported too.** It is the same silent skip in the same loop. There
   is no server to hold back, so it is only named and withholds `Satisfied`.

## Notes for Do

- Remove the `// deferred: #1303` marker, and correct the doc comment above it that says such a
  record is skipped.
- `draining_servers` is public (`crates/custodian/src/lib.rs:39`) and
  `drain_records_are_read_past_a_damaged_one` (`oversized_value_readers.rs:1561`) pins what it lists.
  Keep that answer and that test: it lists a server that has a readable row, whatever its other rows
  hold. `rebalance_passes_a_drain_record` (`:1652`) must stay green as well.
- Put `// deferred: #1120` where rebalance chooses its destinations (`rebalance.rs:557`): a drain
  recorded after the pass read the records can still lose to a move already under way.
- Name each record once per pass.
- A pass whose only drain records are unreadable has no evacuation to plan. It still must not
  answer `Satisfied`.
- Update the Rebalance item in `docs/design/architecture/06-runtime-view.md:45` in the same PR
  (`AGENTS.md`, "Docs currency").

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

Plan-review response: accepted. Two keys can name one server; Decision 1 now says the readable row
wins, and (f) tests it.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/custodian/tests/unreadable_drain_record.rs:318` (`blocked_pass`): no test puts two unreadable drain records in one pass, so "every row is named and held" is not tested.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the prior-art conclusion by affected path, including closed/rejected work — the brief records that search, but its results are not supplied and stale local merged history cannot establish them; this matters to avoiding a previously rejected approach (`brief.md:72`, `reviewer-checks.log:35`, `reviewer-checks.log:77`).; `crates/custodian/src/rebalance.rs:882`: no test covers the new counter `rebalance_unreadable_drain_records` or the action `unreadable-drain-record` (`:885`), yet `docs/design/architecture/06-runtime-view.md:45` publishes both names. **Failing case:** I deleted the counter line, and `unreadable_drain_record`, `oversized_value_readers` and `rebalance` all stayed green. Blanking the `fault` text also stays green (first two suites). The cause is `Audit::naming` (`crates/custodian/tests/unreadable_drain_record.rs:195`), which accepts any audit event with any field equal to the key. The repo already treats this as a gap for the sibling event in the same loop: `crates/custodian/tests/segmented_map_rebalance.rs:459` says an action check alone leaves the counter "free to be dropped or renamed", and that the counter "is what an operator's alert is wired to". `C5-mutants` will not catch it: the mutant `emit_unreadable_drain -> ()` does not build under `-D warnings`. Fix: in `blocked_pass`, assert the action, and one counter tick per unreadable row.; `crates/custodian/src/rebalance.rs:888`: the audit message gives a wrong remedy for a key that names no server. It says the pass certifies nothing "until the record is written again or deleted". **Failing case:** I put `not-a-lifecycle`, then `draining`, then `decommissioning` under `desired:dserver:x`. Every pass answered `Blocked` with the same message. Only deleting the row clears it. The patch's own test shows this too: it expects `Blocked` for the value `draining` under that key (`unreadable_drain_record.rs:361`). The doc comment at `:879` says the same. Low severity, since the `fault` field gives the true cause. Fix: say that a row whose key names no server can only be deleted.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
