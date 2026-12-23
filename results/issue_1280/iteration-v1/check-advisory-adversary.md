# Adversarial review: issue 1280

**Result: partly refuted.** Criteria (a)-(d) hold, and the red leg is real. But the patch leaves at
least four `wyrd-core` readers that treat an undecodable value differently from a refused one. One of
them still lets a single bad row stop gateway startup, which is the defect the brief describes.

I probed with the patch's own `Refusing` wrapper and with plain redb, on a scratch copy. No shipped
store raises the error yet, so none of this is live until the sibling lands. `build-notes.md` is
withheld from me, so I cannot tell whether its §5 audit already lists these readers.

## Findings

- NEEDS-HUMAN [impl] — **An oversized `meta:next_inode` still stops gateway startup.**
  `seed_floor` reads the counter with a bare `?` (`crates/core/src/inode_alloc.rs:373`).
  `Gateway::recover` returns that error (`crates/server/src/lib.rs:229`) and `serve_s3` propagates it
  (`crates/server/src/cli/s3_role.rs:458`). Probe: a store holding only that key with a 100,001-byte
  value, then `seed_floor(&store, 7)`. Plain redb answers `Ok(())`; the refusing store answers
  `Err(ValueCeilingExceeded)`. An undecodable counter is attributed and survived today, and the
  `recover` doc promises startup is total over a counter it cannot read
  (`crates/server/src/lib.rs:215-219`). The patch edits this file (`is_free`) but not this read, and
  no test covers it. `seed_floor` already has an arm that warns and lets the gateway start
  (`inode_alloc.rs:388-399`), so a refused counter could be attributed and take it.

- NEEDS-HUMAN [human] — **With that same row, no inode can be allocated, and §2 gives no answer.**
  `allocate` has the same bare read (`crates/core/src/inode_alloc.rs:210`). Probe: plain redb answers
  `Ok(1)` and repairs the counter; the refusing store errors on every call, so every new-object write
  fails until someone repairs the key by hand. The undecodable branch replaces the counter under a
  compare-and-set on its exact bytes, and a refused read has no bytes. Someone must choose: fail
  closed, or claim ids by `require_absent` alone without touching the counter.
  `BucketPin::read_name` has the same gap for an oversized bucket marker
  (`crates/core/src/metadata.rs:246`): plain redb pins the raw bytes, the refusing store errors.

- NEEDS-HUMAN [impl] — **An Abort reports a settled fence as in doubt.** After a fence commit of
  unknown outcome, `fence_rounds` re-reads the session with a raw `get`
  (`crates/core/src/multipart/abort.rs:547`). Probe: `abort_session`, commit outcome unknown with
  `may_still_commit: false`, session then oversized. Plain redb answers
  `AbortError::Stopped { cause: Record }`, class `Terminal`. The refusing store answers
  `AbortError::InDoubt { cause: Store }`, class `Indeterminate`. This is more than the `Stop::Record`
  / `Stop::Store` relabelling §5 allows for: it changes whether the fence is reported as possibly
  landed. The patch converted the same settling read for Create (`read_own` in `multipart/create.rs`)
  and tested it. `crates/core/src/multipart/expire.rs:344` has the same shape (read, not run).

- NEEDS-HUMAN [impl] — **A Complete's release reports `FenceState::Unknown` where it reported
  `Gone`.** Probe: `fence_complete` whose session becomes oversized after the fence lands and whose
  named part disappears, so the release conflicts. Plain redb reaches `moved` and answers
  `Gone { epoch: 1 }` (`crates/core/src/multipart/complete.rs:1477`). The refusing store takes the
  failed-read arm and answers `Unknown { epoch: 1 }` (`complete.rs:1420-1425`). A refusal does show
  the session is no longer the fence's bytes, so `Gone` is still known.

- NEEDS-HUMAN [impl] — **Presence-only reads were converted in some places and missed in others.**
  `obligation_key_free` (`crates/core/src/multipart/commit.rs:834`) and `session_gone`
  (`commit.rs:855`) ask only whether a key exists. An oversized record there should answer
  `Stop::ObligationKeyTaken` and `RecordError::SessionRecordMissing`; it now answers `Stop::Store`.
  The patch converted the matching obligation-key read in `lost`
  (`crates/core/src/multipart/abort.rs:606-607`). From reading the code, not run.

- NEEDS-HUMAN [impl] — **One converted read has no test.** The own-commit proof's second part read
  (`crates/core/src/multipart/commit.rs:1061`) runs only for a first upload, where the part key was
  required absent. Reverting it to the old `doubt.read(..)` with `decode_part_record` leaves all 38
  new tests and the whole `wyrd-core` suite green. The only settle case re-uploads over an existing
  part (`crates/core/tests/oversized_value_readers.rs:1012`). The diff-coverage log lists
  `commit.rs:1035-1036` and `:1061-1062` as missed for the same reason. A first-upload case would
  cover them.

## Gate evidence

- **C4-verify "unverifiable" is not a defect.** I built the red leg the brief asks for: type and
  constant present, `crates/core/src` reverted, test kept. 18 of the 19 wrapper legs fail, covering
  (a)-(d), and all 19 plain-redb legs pass. With the fix, 38 of 38 pass. The tests call the production
  functions, not copies. The one wrapper leg green before the fix is
  `an_oversized_root_under_a_name_that_holds_is_reported`; it pins a default and proves no change.
- **The T4-batch-review blocker is correct about the test, but narrow.** Writing a zero timestamp into
  every orphan mark leaves all 38 new tests green, because
  `crates/core/tests/oversized_value_readers.rs:895` only counts keys. Three existing `wyrd-core` unit
  tests do catch that mutant, so the marks themselves are not unprotected.

## Attempted and not refuted

- Page merging: order, duplicates, an oversized row as cursor, the limit, keys outside the prefix.
- The startup walk across a page boundary, and the lease sweep's reclaim beside a skipped row.
- A `get` refusal that names a different key passes through as the store's own error.
- Named reads restart when the name moved and otherwise return the store's error unchanged, as §3 asks.

<!-- pdca:leaf-complete -->
