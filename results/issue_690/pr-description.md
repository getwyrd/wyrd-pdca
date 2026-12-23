## Summary

**User impact:** after restoring from a backup, an operator could run the
post-restore check, see it say "complete" and succeed, and still have a file
whose record of where its data lives was damaged. The check could not judge
that file's data and did not mention it.

The check now names each damaged file and chunk and fails, so someone looks at
it before trusting the restore.

## What to look at

- The new NEEDS-HUMAN paragraph in the command's output and the new MALFORMED
  entry in the restore runbook. Is the advice (repair the record, run the check
  again) something an operator can act on during a real restore?
- The advice is deliberately narrow. It says the damaged entry tells us nothing
  about the data, so it calls the data neither lost nor safe.
- To reproduce: commit an object whose single unreplicated chunk lists two
  storage servers instead of one, put its fragment on a server, and run
  `wyrd custodian --reconcile-after-restore`. Before this change it reports
  nothing wrong.

## Root cause

`committed_chunks` in `crates/custodian/src/restore.rs` skipped a chunk whose
non-empty `placement` had the wrong length (ADR-0040 decision 4). It kept only
the chunk id, to protect its fragments from marking, so no report field, audit
event, `is_clean()` or `needs_human()` ever saw it.

## Fix

- `RestoreReport::malformed_placements` lists one entry per (object, chunk), in
  a stable order. It counts toward `needs_human()`, and so `is_clean()`.
- The pass reads the committed objects twice, and the report is the union of
  both. A chunk only the first read found malformed is listed without an object.
- Two audit events: `malformed-placement-seen` (chunk id only) right after the
  first read, and `malformed-placement` (one per finding, and the only one that
  ticks the counter) right after the second. A store error later in the pass
  does not lose what was already known.
- The CLI adds the count to its summary line and a capped list of names. The
  summary still says "complete", because the records were read.
- The restore runbook goes from five outcomes to six.

What gets marked for reclamation does not change, and neither do upload session
fencing or `gc.rs`.

One known wording limit: the output and runbook say a verdict on the same chunk
elsewhere "comes from another reference to it". If the record itself was
repaired between the two reads, that verdict comes from the same record.

## Verification

- **Claim:** a malformed placement makes the report not clean and in need of a
  human, and names the object and chunk.
  - **Checked:** `crates/custodian/src/restore.rs:444-448` (`needs_human`),
    `:1582-1606` (`attribute_malformed`).
- **Claim:** each audit event goes out before the next store read.
  - **Checked:** `restore.rs:704-717`.
- **Claim:** nothing of the damaged chunk is marked, and a real stray beside it
  still is.
  - **Checked:** the first test in the file below.
- **Claim:** the CLI exit status, predicate and printed paragraph agree, and the
  paragraph does not call the data lost or safe.
  - **Checked:** `crates/server/src/cli/custodian_role.rs:675-698`;
    `crates/server/src/cli/tests.rs:597` and `:779`.
- **Test:** `crates/custodian/tests/restore_malformed_placement.rs`, 8 tests
  over the production `reconcile_after_restore`. All pass with the change.
  Without it, 7 fail by assertion; the eighth is a control showing that a store
  with no malformed placement reports what it did before.
- **Not covered:** no dedicated test for a segmented object's chunk map, and no
  test asserts that only the attributed event ticks the counter.

Fixes #690
