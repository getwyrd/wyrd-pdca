# Adversarial review — issue 1288 / published-write-answers-success

**Result:** I could not refute the behaviour fix or its red→green proof. I did refute two factual claims
the patch writes about leftover entries. Both are wording errors, low severity, with no runtime effect.

## Finding

- NEEDS-HUMAN [impl] — The patch describes the fate of a leftover `pending:` entry wrongly in two ways, although the brief asks for it to be stated "truthfully". The text is at `crates/core/src/write.rs:458-462`, in the call-site comments at `crates/core/src/write.rs:682-683`, `:757-758` and `crates/server/src/lib.rs:482-483`, and in the living doc at `docs/design/architecture/06-runtime-view.md:40`. The brief makes the same two statements, so the builder probably copied them.
  - **"Nothing removes the entry while the object lives" is false when `--gc-expired-pending` is armed.** GC deletes the entry once it has reclaimed any fragment of the chunk and no *unprotected* one is left (`crates/custodian/src/gc.rs:680-684`). A fragment the live object names returns at the safety gate without being counted as held (`gc.rs:862-869`), so it does not keep the entry. Failing case, run in a scratch copy: a committed one-chunk object on D server 0, its expired leftover entry, and a second, unnamed copy of the fragment on D server 1, as a move leaves behind. One `Reclaim` pass deleted the stray copy **and the entry**, while the object and its named fragment stayed. The result was the same with the stray copy unmarked and with it marked past its grace.
  - **"Costs no bytes, because GC never reclaims a fragment that a committed object names" has a known exception in this same code path.** `gc.rs:986-990` says of a fragment just moved back to a position: "that fragment is named, and is deleted here all the same" (`deferred: #1314`). That arm runs only for a chunk whose expired lease was revoked (`gc.rs:949`), so on a published object it needs exactly the entry this patch now leaves behind on a success answer. The GC defect is tracked and is not raised again here. I did not reproduce that race; this rests on the in-tree comment. The defect in this diff is that a new architecture paragraph promises the opposite without a qualifier.
  - Suggested fix, text only: say that the entry normally stays while the object lives, that an armed GC may remove it earlier when it reclaims a stray fragment of the chunk, and that "costs no bytes" holds except for the race in #1314.

## Attempted and not refuted

- **The proof is real, and wider than the gate log shows.** `gate-logs/C4-verify.log` shows red only for the plain error, because each test loops over the faults and panics on the first. I re-ran the base with each entry of `REMOVAL_FAULTS` (`crates/server/tests/published_write_release_fault.rs:81`) alone. All four release tests fail for the plain error and for both `CommitUnknownResult` forms by answering the injected error, and for `Conflict` by logging no warning. Both publishing-commit tests are green before and after, as criterion (e) asks. With the fix, 6 of 6 pass.
- **Each call site is pinned.** Restoring `release(..)?` only in `write_new_object_placed` (`crates/core/src/write.rs:759`) fails the whole-write test at `placed: true`. Restoring it only in the gateway (`crates/server/src/lib.rs:484`) fails the buffered, streaming and copy tests. Dropping the removal in `write_new_object` (`write.rs:684`) fails too.
- **The tests use the production path.** They drive the real `Gateway`, the S3 wire for CopyObject, and both core functions; only the metadata store is wrapped, and it forwards to redb.
- **I found no missed write path.** `write::release` has no production caller left, and `sweep_pending` is reached in production only through `release` and `release_published`. Nothing after a winning commit in `commit_written` or `stream_publish` can still fail (`crates/server/src/lib.rs:479-489`, `:725-731`).
- **The warning reaches the operator of `wyrd put`.** `install_logging` runs before every subcommand (`crates/server/src/cli.rs:145`), and the default level is `info`.
- **A slow removal still delays a success answer.** The removal is awaited before the write answers, as before this patch. On TiKV the commit has a deadline (`crates/metadata-tikv/src/lib.rs:1406`), so the wait is bounded. Not a finding.
- **The one uncovered line is harmless.** `crates/core/src/write.rs:467` returns early for an empty object, which has no entries. No test in the new file covers it.

`C5-mutants` was still pending; I ran no `cargo mutants` sweep, only the three hand-made edits above, in a scratch copy that I have deleted.

<!-- pdca:leaf-complete -->
