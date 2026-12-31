# Build notes: issue 1288 / published-write-answers-success (iteration 2)

Line numbers: "base" is `4e912a7` (the worktree's HEAD), "patched" is the tree with `patch.diff`.

## What changed

- **`crates/core/src/write.rs:479` (patched), new `release_published`.** It runs the existing
  `release` and, if the store answers an error, logs one warning and returns nothing. It has no
  `Result`, so a caller cannot pass the failure on by accident. The warning site carries
  `// deferred: #1301` (`:485`).
- **The three callers** use it in place of `release(...).await?`:
  - `write_new_object`: base `write.rs:643`, patched `:694`
  - `write_new_object_placed`: base `write.rs:715`, patched `:767`
  - `Gateway::commit_written`: base `crates/server/src/lib.rs:480`, patched `:482`. The buffered PUT,
    the streaming PUT and CopyObject all go through it.
- **`write::release` still answers the store's error** (`write.rs:446`), as the brief allows. About 30
  test call sites use it that way.
- **Living docs:** `06-runtime-view.md:36` (new paragraph) and `05-building-block-view.md:309`. The old
  line 309 said a crash between commit and release "leaves the ledger to a custodian sweep". That is
  not true by default, so it now points to section 6.1.

## The carry-forward: the leftover's fate was described wrongly

The carry-forward says the text was wrong "in two ways" and that the brief makes the same two
statements, but its text ends before naming them. I did not open `iteration-v1/` or
`deferred-findings.json`. I read the custodian code and then ran the real GC and post-restore passes
in a throwaway probe. Two statements in the brief's Scope do not hold, both only where the operator
runs `--gc-expired-pending`:

1. **"Nothing removes it while the object lives", and "GC deletes the entry together with the chunk's
   last fragment".** GC deletes the entry in a pass that reclaimed bytes of the chunk and left no
   *unprotected* fragment of it (`crates/custodian/src/gc.rs:680-682`, `:1407`). A protected fragment
   returns early and is never counted as held (`:867`). So after a repair or an evacuation, reclaiming
   the copy left at the old position deletes the entry of a live object.
2. **"It costs no bytes: GC never reclaims a fragment a committed object names."** The expired-lease
   arm can delete a named fragment when the pass overlaps a move. The code says so itself, at the
   `deferred: #1314` marker (`gc.rs:990`). The arm needs a revoked `pending:` entry, so a leftover entry
   is exactly what exposes a committed chunk to it.

Probe results, all as the new text says:

| Setting | Result |
|---|---|
| Default, object deleted | fragments reclaimed by their marks; entry stays for good, even if GC is armed later |
| Armed, live object, no move | entry stays, revoked |
| Armed, live object, copy left by a move | copy reclaimed, **entry deleted, object still live** |
| Armed, object deleted | nothing goes inside the grace; then the last fragment and the entry go together |
| Armed, pass overlaps a move | **the named fragment is deleted**; it is kept without the entry, and kept by default |
| Post-restore pass, stray copy of the chunk | left unmarked, and a default GC never reclaims it; without the entry it is marked and reclaimed |

The full account is now in one place, the doc of `release_published`. The living doc has a short
version, and the call sites say only that nothing may answer a failure from there on.

## For the human at sign-off

- **The harm in row 5 is not new, but it is real.** A crash between the two commits, or a failed
  release on the base, leaves the same entry. Accepting this patch still means accepting that a leftover
  can expose a live object to #1314 where `--gc-expired-pending` is on. Criterion (d) itself (read,
  overwrite and delete still work) holds and is tested.
- **This is a partial fix, as the brief says.** Removing the leftovers is #1301. The PR text must name
  #1301, and should name #1314 as well.
- **Large installations:** by default the entries now only accumulate. An armed GC pass and the
  post-restore pass both read the whole `pending:` prefix, which has a cap of 1,048,576 rows. This is
  existing behaviour and belongs to #1301.

## Choices

- **One helper, not three `if let Err` blocks.** Three copies of the warning would be about 12 lines
  each and would need three copies of the fate text, which is what drifted from the truth last time.
- **Not changed: `release` returning nothing.** That would take the error away from callers that want
  it.
- **The wording avoids "failed".** After `CommitUnknownResult` the store may have removed the entries,
  so the message says the commit "answered an error" and the entries "may have been left behind". The
  count is a field, `entries_attempted`.
- **An empty object is skipped.** It leased nothing. Without the guard, the base sent an empty commit,
  and an error there would have warned about entries that never existed.
- **`Conflict` is not handled.** The removal has no preconditions, and the store contract says such a
  batch never answers `Conflict` (`crates/traits/src/lib.rs:1969-1977`).
- **No metric.** This repo emits a counter as a second `warn!` event, and the brief asks for one warning
  event per write.
- **No seeded DST added.** The patch adds no destructive or concurrent path. The store calls are the
  same ones in the same order, minus the empty commit.

## The test

`crates/server/tests/published_write_release_fault.rs`: 7 tests over in-memory redb behind a wrapper. It
names no symbol the patch adds. CopyObject goes through the real S3 front door with the stock SDK,
because the copy is composed there.

**(a) Genuine red? Yes.** Run with the project's own `engine/scripts/run-verify.sh`, pointed by its
documented overrides at a scratch clone:

    PASS: red without the fix, green with it (7 test(s) ran, 5 red without the fix)

The two leg (e) tests are green on both sides, as the brief predicts. The gateway and core messages read
`the object is published, and the write answered "simulated store fault"`; the test has read the object
back before it says so.

I also broke the patch nine ways, one at a time, and each one turned the test red: reverting each of the
three call sites alone, dropping the empty-object guard, never sending the removal, and a warning with
the wrong count, without the key, without the error, or saying the entries "were" left.

**(b) Production path? Yes.** It drives the real `Gateway`, `S3Gateway`, `write_new_object` and
`write_new_object_placed`. Only the store's answers to the two commits are scripted.

**(c) Fixture includes the fault? Yes.** The wrapper records every removal commit, and the test asserts
that the faulted commit was sent with the expected number of entries. It then counts what is left in the
ledger: all of them for "failed" and "unknown, not applied", none for "unknown, but applied".

## Gates

- `cargo xtask ci` through `engine/xtask.sh ci`: exit 0, "all checks passed", with typos, docs lint, fmt,
  clippy, all tests, cargo-deny and DST.
- Commit hooks: `gitleaks` finds nothing in the patch or the test, and `cargo fmt --check` is clean.
- No external dependency was missing.
