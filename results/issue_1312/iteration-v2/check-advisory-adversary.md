# Adversarial review: issue 1312

**Not refuted for the four readers in the brief.** One finding needs a scope decision. It is older
than this patch and is not a reason to hold it.

Grounding: `$PDCA_TARGET` is checked out at `00e8c93`, where the patch does not apply. It applies
cleanly to `bd13ee0` (`origin/main`), so I ran everything on a scratch export of that commit. Line
numbers are for the patched tree unless marked otherwise.

## Findings

- NEEDS-HUMAN [human] — `crates/core/src/multipart/create.rs:674` (through `crates/core/src/metadata.rs:249`): a fifth reader still breaks the brief's invariant, and the brief's out-of-scope list does not name it. A create reads the bucket record again after a commit that lost, and `create.rs:413` treats a changed record as a missing bucket.
  - **Failing case:** the bucket exists, the admission commit answers `Conflict`, and `bucket:photos` holds 100,001 undecodable bytes at the re-read. Plain redb answers `Ok(Refused(NoSuchBucket))`. A refusing store answers `Err(CreateError::Store(ValueCeilingExceeded))`. `CommitUnknownResult { may_still_commit: false }` gives the same split.
  - **Why it is the same class:** a refused value is not the bytes the create first pinned. The patch makes that argument for the staging slot.
  - **Limits:** the patch neither causes nor worsens this, and no shipped store refuses a value yet. A first read of a refused bucket record has to stop anyway, because there are no bytes to require.
  - **Decision:** either open a follow-up that lands before #1282, or accept the difference and record it. Until then, "every reader that does more than stop on a damaged one" is not true of create.
- `crates/core/src/multipart/create.rs:158`: small doc gap, not worth a round of its own. The patch updates the doc of `CreateError::Ledger` (`:113`) to cover a refused ledger, but not its twin `Unsettled::Ledger`. That variant now carries a refused ledger too: with `may_still_commit: true` and an oversized ledger, the create ends `InDoubt { cause: Ledger(..) }` on both stores.
- `check-gates.json`, row `C4-verify`: "15 test(s) ran red" overstates the evidence. `gate-logs/C4-verify.log` shows 7 of the 15 failing before the fix. The other 8 pass on the base by design: 7 plain-redb controls and the guard `a_read_that_fails_otherwise_is_a_store_fault`. The 7 are exactly the refusing-store legs the brief asked for, so the pass stands.

## Attempted and could not refute

- **Red→green evidence.** All 15 new core tests pass with the patch, as do the 72 in `oversized_value_readers.rs`. I put each changed read back to a plain `get`, one at a time. Every one turned at least one refusing-store test red: `stage.rs:1718`, `:1738`, `:2380`, `:2387`, `:2410`, `commit.rs:1516` and `create.rs:673`. The tests call the production entry points, not a copy.
- **Bucket delete red**, which the verify gate cannot show (`crates/server/src/container_delete.rs:229-231`).
  - With the base's plain `scan` back, both oversized-session cases fail on the refusing store.
  - With only the sort removed, both fail on descending scans, so the defect from round 1 is now pinned.
  - With only the prefix check in `rows_under` removed, the outside-`mpu:` case fails, and so does the unit test in `stored_value.rs`.
  - Changing that check from `any` to `all` also fails the unit test.
- **An interleaving that splits the two stores.** I ran create, intent, renewal and part commit on a refusing store and on plain redb, and compared the answers over 30,294 scripted schedules. The schedules varied the damaged record, the read at which damage and repair land, session deletion or a new epoch, and a doubtful batch landing late.
  - As a control, a smaller grid (4,998 schedules) on the base sources finds the slot, entry, session and ledger splits the issue describes.
  - With the patch, those are gone. What remains is the bucket record above, and the first read of an intent's entry (`stage.rs:2366`), where only the cause differs and which the brief puts out of scope.
  - The comparison treats a refused and an undecodable value as one cause. I checked separately that a create reports `Ledger` on both stores.
- **The new `rows_under` check harming other callers** (`crates/core/src/metadata/stored_value.rs:170-180`). It only affects a refusal that names a key outside the prefix asked for, which a store keeping its contract never sends. An empty refusal still comes back as the store's own error.
- **Docs.** `docs/design/architecture/06-runtime-view.md:106` says a session record the emptiness read cannot decode is a `500`. That is still true, and now covers a refused record.

Not covered: `C5-mutants` is still pending in `check-gates.json`. The hand-made reverts above cover the changed reads, not the whole diff.

<!-- pdca:leaf-complete -->
