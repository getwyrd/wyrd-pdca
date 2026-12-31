# Adversarial review — issue 1288

I could not refute the fix. I found one comment that the patch makes false, in the file it edits.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:971-974`: the doc of `stream_write_data` is now wrong. It tells the caller to drive "phase 4 ([`release`]) exactly as the buffered path does". After this patch no write path in the tree does that: `write_new_object` (`:703`), `write_new_object_placed` (`:776`) and the gateway's shared commit step (`crates/server/src/lib.rs:483`) all call `release_published`. The new doc of `release` (`:444-445`) says the opposite of this one: a write that must answer its client goes through `release_published`. **Failing case:** a new front door follows this doc, calls `release(..).await?` after its commit, and answers an error for an object that exists, which is #1288 again. The effect today is on the comment only, since the one production caller is already right. Fix: name `release_published` there. This is the same kind of finding as round 3's, on another comment in the same file.

## Attempts that did not refute it

- **Red→green evidence.** I re-ran it in a scratch copy. With `write.rs` and `lib.rs` reverted, 5 of 7 tests fail, each because a published write answered the injected error (`crates/server/tests/published_write_release_fault.rs:570`, `:776`, `:807`). With the fix, 7 of 7 pass. The two (e) tests are green both ways, as the brief says. The tests drive the real `Gateway`, the S3 front door and the core functions; only the metadata store's answers are faked.
- **Weak assertions.** I made six wrong versions of the fix, and the new test caught each one: only `write_new_object_placed` reverted; the removal sent again after a failure; only the first cause logged; a wrong publication time answered; a message saying the entries "were" left; no early return for an empty object. The `C5-mutants` row is still `pending`, so this does not replace that sweep.
- **Flakiness**, because C5 failed in round 4 on an unmutated tree. The new test binary passed 150 runs with default threads, 60 with one thread, and 288 with 24 copies at once. `cargo test -p wyrd-core` with the fix exits 0 (879 passed). I did not find what failed in round 4.
- **A removal that fails without an error.** `release` drops the `CommitOutcome` (`crates/core/src/write.rs:447`), so an `Ok(Conflict)` would go unreported. The store contract rules it out: a batch without preconditions is never `Conflict` (`crates/traits/src/lib.rs:1969-1977`), and the TiKV and FoundationDB adapters say they follow that.
- **A write path the patch missed.** The only non-test callers of the removal are the three sites the patch changes. Nothing that can fail follows it in `stream_publish`, in the S3 copy handler (`crates/gateway-s3/src/copy.rs:247-250`) or in the CLI's `put`.
- **A warning nobody sees.** `wyrd put` installs the log subscriber before it dispatches (`crates/server/src/cli.rs:191`, `install_logging`), at level `info` by default, so the `wyrd.write` warning reaches stderr there too.
- **What the text says about a leftover entry** (`crates/core/src/write.rs:465-482`, `docs/design/architecture/06-runtime-view.md:36-38`). I checked each statement against `crates/custodian/src/gc.rs` (`reconcile`, `Sweep::judge`, `revoke_expired_leases`) and the pending-lease skip in `crates/custodian/src/restore.rs:855-862`. They hold.

## Known limits, not raised as findings

- **A slow removal still delays the answer.** The write waits for the removal as long as the store allows: by default 50 s on TiKV (`crates/metadata-tikv/src/lib.rs:175-181`), and 10 s per transaction on FoundationDB (`crates/metadata-fdb/src/lib.rs:383-397`). A client that gives up sooner may retry over a later write, which is the harm #1288 describes. The wait was there before the patch, the doc now states it, and relying on the store's own limit is this project's practice (`crates/custodian/src/gc.rs:2194-2196`), so I do not call it a defect.
- **The diagram that section 6.1 points to** still says "Crash 3→4 → custodian sweep" (`docs/design/architecture/diagrams/write-path-sequence.mermaid:22`). The patch corrected that same statement in `05-building-block-view.md:309`. The diagram's wording is older than this patch; it is worth one line if the docs are opened again.

<!-- pdca:leaf-complete -->
