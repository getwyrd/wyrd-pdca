# Adversarial review: issue 1280

**Verdict: I tried to refute the fix and could not.** The red→green evidence is real, and I found no input that breaks a converted reader. One item needs a human: the scope of the follow-up issue. Nothing here needs another build round.

## Needs a human

- NEEDS-HUMAN [human] — The sign-off's list for the follow-up issue (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`, and the `wyrd-server` reads) is missing two things. Neither has any effect until a store raises the error, so both can wait for that issue, but it should name them because it must land before #1282. `build-notes.md` is withheld from me, so it may already list them.
  - **Settle's slot read, `crates/core/src/multipart/commit.rs:1051`.** Failing case, run on both stores: a first part commit lands but is reported unknown, and `slot:<id>:000000` is oversized when settle reads it. Plain redb keeps the doubt with `Stop::Record(MalformedRecordValue { namespace: "slot:" })`; the refusing store keeps it with `Stop::Store(ValueCeilingExceeded)`. So one damaged row is reported as a store fault. The upload stops either way and `may_still_commit` is the same. From reading only, `:1313` (the compensation settle) has the same shape.
  - **Two server doc comments that are false for a refused counter.** `crates/server/src/lib.rs:222-227` says recovery over a counter it cannot read continues, "still seeding the allocator above every inode id". `crates/server/src/cli/store.rs:86-88` says "an unreadable counter is replaced". `leave_refused` (`crates/core/src/inode_alloc.rs:426`) does neither. The patch corrected this wording in core; the round was limited to files already touched, so these were left. `docs/design/architecture/m4-first-deployment-blueprint.md:240-246` also does not mention that a refused counter fails every allocation.

## Attempted, not refuted

- **The hand-captured red (C4-verify is UNVERIFIABLE).** I rebuilt it: the `wyrd-traits` type, the constant and the test, with all other `crates/core/src` edits reverted. 21 of the 23 refusing-store cases fail and all 23 plain-redb cases pass. With the patch, 46 of 46 pass. Every case for criteria (a) to (d) is among the 21.
- **Two refusing-store cases are not red evidence.** `crates/core/tests/oversized_value_readers.rs:801` (a name that still binds the oversized root) and `:945` (the allocation) pass without the reader edits, because the old `?` already returned the store's error. They pin required behaviour and should not be counted as red→green. The allocation case does have teeth: an allocator that writes over a refused counter without its compare-and-set fails it.
- **Whether the tests notice each edit.** I made 37 single changes to the patched code, mostly reverting one converted read at a time, and ran the core unit tests and the new test file. 35 were caught. The two that survived:
  - `crates/core/src/metadata/resolve.rs:300`: using the constant instead of the store's reported ceiling. The two are equal by design, so no test can tell them apart.
  - `crates/core/src/multipart/commit.rs:1033`: treating a refused `part:` value as unchanged on a replacing commit. No test covers that value with the slot still held. I ran that case and the shipped code is right: both stores report the damaged `part:` record. An optional test, not worth a round.
- **The five sign-off items.**
  - Counter: `seed_floor` returns `Ok` and leaves a refused counter alone on both the loop read and the give-up re-read (`crates/core/src/inode_alloc.rs:391`, `:408`). Letting either error escape fails a test. `allocate` returns the store's error and writes nothing (`:224`).
  - Bucket records: unchanged, as decided.
  - The 900 marks are now an exact key and value set (`oversized_value_readers.rs:1015`).
  - The second part read (`commit.rs:1061`) goes red when reverted.
  - `Debug` prints no stored value (`crates/traits/src/lib.rs`, `value_ceiling_tests`).
- **Check order in `read_group_range`.** An oversized row whose key is malformed, or whose index the root does not claim, gives `SegmentKeyMalformed` or `SegmentUnknown` on both stores, never the ceiling fault.
- **Merging and paging** (`crates/core/src/metadata/stored_value.rs:127`). Dropping the cursor, breaking the merge order, or ignoring which key was refused each fails a test.
- **Unconverted readers in `wyrd-core`.** I read the remaining `get`, `scan` and `scan_page` calls looking for one that carries on past undecodable bytes today but would stop healthy work on a refusal. I found none; the differences are in how a stop is classified.

## Not checked

- I did not re-run `cargo xtask ci`, the TiKV clippy gate or the T4 review; for those I relied on the recorded results. The mutation gate (C5) is still pending, and my 37 changes do not replace it.

<!-- pdca:leaf-complete -->
