# Build notes: issue 1288 / published-write-answers-success (iteration 3)

Line numbers: "base" is `4e912a7` (the worktree's HEAD), "patched" is the tree with `patch.diff`.

I started from iteration 2's `patch.diff`, which the carry-forward cites by line. Its approach was not
rejected, so the fix is the same. I also read its `build-notes.md`, this bundle's `review-batch.md` and
`deferred-findings.json`.

## What changed since iteration 2

| Finding | What I did |
|---|---|
| The living doc promised success once the commit has "landed" | It now says "has answered `Committed`" (`06-runtime-view.md:36`). It also says that an unknown outcome still answers its error, even if the commit landed, and that the entries then stay. The same wording is corrected in `05-building-block-view.md:309`, `write.rs:451-461`, `write.rs:651-653` and `lib.rs:378-380` (patched). |
| The test left out a publishing commit that was applied and then answered an error | New `Publishing::UnknownButApplied` (test `:100`, `:224`). Both (e) tests run it: the write answers the error, the object is there, no removal is sent, the entries stay, and no removal warning is logged. |
| The fixture's S3 server was never stopped | `World` keeps the `JoinHandle` and aborts it in `Drop` (test `:346`, `:350`), as `s3_key_length_limit.rs:118` does. |
| Prior art was not substantiated | Checked; see below. |

The gateway (e) test now also gives each write its own key. Before, three writes shared one key, so an
applied one would have hidden what the next one did.

## The fix

- **New `release_published`** (`crates/core/src/write.rs:482`, patched). It runs `release`, and if the
  store answers an error it logs one warning and returns nothing. It has no `Result`, so a caller cannot
  pass the failure on by accident. It carries `// deferred: #1301` (`:488`), the only place where a failed
  removal is reported.
- **Three callers** use it in place of `release(...).await?`: base `write.rs:643` and `:715` (patched
  `:698`, `:771`), and base `crates/server/src/lib.rs:480` (patched `:483`). The buffered PUT, the
  streaming PUT and CopyObject all go through the last one. Nothing after it can fail the write.
- **`release` still answers the store's error** (`write.rs:446`), as the brief allows.

Choices:

- **One helper, not three `if let Err` blocks.** Each block would be about 12 lines and need its own copy
  of the text about the leftovers, which is the text that was wrong in iteration 1.
- **An empty object is skipped.** It leased nothing, so a warning about its entries would be false.
- **No seeded DST added.** The patch adds no destructive or concurrent path. It makes the same store calls
  in the same order, minus an empty commit.

## Prior art, by affected path

- **Merged:** the base has 1447 commits. None names #1288, and `git log -S` shows the three `release(..)?`
  calls untouched since the commits that introduced them (`f0cfeea`, `17cfb91`, `ee431d9`).
- **Closed without merging:** GitHub's public API lists 595 closed PRs, 30 of them unmerged. 27 are
  dependabot bumps. Of the others (#336, #400, #647) only #647 touches these files. It is the July
  segmented-chunk-map PR, and no line it changes in `write.rs` or `lib.rs` mentions a release.
- **Open:** #1408, #1409, #1411, #1413, #1414, #1415 and #1416 touch the two docs, and #1416 (issue
  #1274) also touches `write.rs`. #1416, #1414 and #1409 are for issues already folded into this base. None
  is about #1288.

`gh` has no login in this sandbox, so I read the public API without one.

## For the human at sign-off

- **This is a partial fix, as the brief says.** Nothing removes the leftovers until #1301 is done, and in
  a default deployment nothing ever does. The PR text must name #1301, and should name #1314.
- **#1288's symptom can still occur when the publishing commit itself answers "unknown" but landed.**
  Criterion (e) asks for exactly that. It is now documented and tested.
- **The write still waits for the removal to answer** (deferred finding, not addressed here). A store that
  stalls right after the publishing commit delays the success by up to its own limit, 50 s by default on
  TiKV. A client with a shorter timeout sees a failure. A shorter limit or a detached removal is a design
  choice, because `core::write` is runtime-agnostic. The docs now state the wait.
- **Two statements in the brief's Scope do not hold with `--gc-expired-pending` on.** GC can delete an
  entry while its object lives (`crates/custodian/src/gc.rs:680-682`, after a repair or evacuation leaves
  an old copy). A leftover can also cost a named fragment, if a GC pass overlaps a move (`gc.rs`, at
  `deferred: #1314`). The patch's text follows the code. I re-checked it by reading; the probe runs behind
  it are iteration 2's and I did not repeat them.

## Refuting the test

`crates/server/tests/published_write_release_fault.rs`: 7 tests, naming no symbol the patch adds.

- **(a) Genuine red? Yes.** From the project's own `engine/scripts/run-verify.sh`, pointed at a scratch
  clone by its documented overrides:

      PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix)

  The two (e) tests are green on both sides, as the brief predicts. The red messages read `the object is
  published, and the write answered "simulated store fault"`.

  Nine mutants, run through the same script, all turn the test red: each call site reverted alone, the
  empty-object guard dropped, the removal never sent, the count wrong, the message saying entries "were"
  left, and an unknown publishing commit taken for a success in core and in the gateway's create path. The
  last two are caught only by the (e) tests.
- **(b) Production path? Yes.** It drives the real `Gateway`, `S3Gateway`, `write_new_object` and
  `write_new_object_placed`. Only the store's answers to the two commits are scripted.
- **(c) Fixture includes the fault? Yes.** The wrapper records each removal commit, and the test asserts
  that the faulted one was sent with the expected number of entries, then counts what is left in the ledger.

The teardown fix was checked with a throwaway probe: after `World` is dropped, a client that outlives it
gets no answer. With the abort taken out, the same client is still answered.

## Gates

- `cargo xtask ci` through `engine/xtask.sh ci`: exit 0, "all checks passed", on exactly this patch.
- Commit hooks: `gitleaks` finds nothing in the five changed files, and `cargo fmt --check` is clean.
- No external dependency was missing.
