# Adversarial review: issue 1288, published-write-answers-success

**Result: could not refute the fix.** No finding needs a rebuild or a human decision. Below is what I tried. I ran everything in a scratch copy whose `crates/` matched the target, and the target's changes match `patch.diff`.

## The evidence

- **Red→green reproduces.** With the fix, 7 of 7 tests in `crates/server/tests/published_write_release_fault.rs` pass. With the base `crates/core/src/write.rs` and `crates/server/src/lib.rs`, 5 fail and the 2 (e) tests pass, as the brief predicts and as the `C4-verify` row says.
- **The test covers each production site by itself.** I put `release(..).await?` back at one site at a time, and the test went red each time: `crates/server/src/lib.rs:483` (4 tests fail), `crates/core/src/write.rs:703` (1 test) and `crates/core/src/write.rs:776` (1 test). The test drives the production `Gateway`, the S3 front door for copies, and the two core functions. It is not a parallel copy of them.
- **The warning assertions are not tautologies.** Each of these changes in `crates/core/src/write.rs` turned the test red: dropping the empty-object guard (`:485`), reporting a count that is one too high in the warning (`:488-503`), dropping the cause texts (`:499`), and inverting the guard so that nothing is released.
- **Not flaky here.** 200 runs, 16 at a time, all passed, as did one run with `--test-threads=1`. I looked because round 4's `C5-mutants` run failed on an unmutated tree. That row is still pending this round, so mutation testing of the whole diff has not been settled by the gate. I ran only the hand-made mutations above, not a sweep.

## The fix

- **A removal that answers `Ok(Conflict)`.** `release` drops the `CommitOutcome` (`crates/core/src/write.rs:446-449`), so a removal that lost a race would leave its entries with no warning. This cannot happen on a conforming store. The removal batch has no preconditions, and such a batch never answers `Conflict` (`crates/traits/src/lib.rs:1969-1977`, `:1989`). TiKV turns that race into `Err` (`crates/metadata-tikv/src/lib.rs:1420`), and a shared conformance contract pins the rule (`crates/metadata-conformance/src/lib.rs:1421`).
- **Another step after the commit that can still fail.** Found none. After `commit_written` returns, `put_object` and the streaming path only build their answer (`crates/server/src/lib.rs:354`, `:725`), the copy only renders its result, and both `wyrd put` paths only pass on or print the outcome (`crates/server/src/cli/put_get.rs:109`, `crates/server/src/cli/store.rs:207`).
- **Another caller that still passes the removal's error on.** Found none. Apart from the call inside `release_published` (`crates/core/src/write.rs:488`), every direct call of `write::release` is in test code.
- **A warning nobody sees under `wyrd put`.** Not so. The log subscriber is installed before any command runs (`crates/server/src/cli.rs:136-150`).
- **A removal that hangs.** The write waits for it with no limit of its own. The TiKV adapter bounds each commit at 50 s by default (`crates/metadata-tikv/src/lib.rs:175-181`), so a client with a shorter timeout can still give up on a published write. This wait was there before the patch, which adds no delay and states it openly (`crates/core/src/write.rs:456-457`, `docs/design/architecture/06-runtime-view.md:38`). I note it for information and do not count it against the fix.

## The text about leftover entries

- I checked the claims at `crates/core/src/write.rs:466-482` and `docs/design/architecture/06-runtime-view.md:36-38` against the code, and they hold: when GC deletes the entry (`crates/custodian/src/gc.rs:680-684`), that a grace mark outranks the lease (`:953`), the #1314 overlap (`:984-990`), and that a post-restore pass skips the chunk (`crates/custodian/src/restore.rs:855-860`).
- The comments that rounds 3 and 5 found wrong are now right (`crates/core/src/write.rs:971-975`, `:1084-1088`). I searched the crates and the architecture docs for other text the patch makes false and found none.

## The verdict

- I found no unwarranted claim in the `C4` rows. The removal of leftover entries is deferred to #1301, both in the brief and in the code (`crates/core/src/write.rs:492`), so I treat it as settled.

<!-- pdca:leaf-complete -->
