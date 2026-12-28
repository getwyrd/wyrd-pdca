# Adversarial review: issue 1327

The success criterion holds; I could not refute it. I did refute one half of the invariant, "a listing is either complete or an error", in one narrow case (first bullet). I ran everything below in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:633`: **a store root that disappears between two pieces ends the listing as a short `Ok`.** `walk` answers `NotFound` on the root with an empty page and `next: None`, even when `after` is set. The client reads that as "complete".
  - **Failing case, run over real gRPC:** an `FsChunkStore` holding 100 fragments, answering 4 per piece, with its root renamed away after the first piece. `GrpcChunkStore::list_fragments` returned `Ok` with 4 ids. `health()` on the same store said `Unhealthy`.
  - **This is new.** The old single walk returned `Err("No such file or directory")` when I renamed the root during it, because opening the next chunk directory failed (`:486` before the patch).
  - **Why it matters:** GC deletes old marks whose position no listing reported (`crates/custodian/src/gc.rs:826-841`), which is the harm the brief names.
  - **How narrow it is:** the root must vanish after one piece has opened its last directory and before the next piece opens the root. A shed piece stretches that gap by up to 9.1 s. A listing that starts after the root is gone returns an empty `Ok`, as it did before the patch.
  - **Fix:** return the empty page only when `after` is `None`; with a cursor, a missing root is an error. The new test covers only the `None` case (`crates/chunkstore-fs/tests/conformance.rs:263`).
  - This fix does not catch a root that is itself a mount point and is left behind as an empty directory.

- NEEDS-HUMAN [impl] — **two statements in the architecture docs are wrong.**
  - `docs/design/architecture/14-threat-model.md:180-181` says #1327 "bounded the time and left the size". It did not leave the size alone. Before the patch, tonic's 4 MiB decode limit capped a listing at about 174,700 ids, roughly 5.6 MB in the caller. The patch removes that cap.
  - `docs/design/architecture/05-building-block-view.md:202` says "Two limits remain" and names the root's directory names and the caller's memory. The five-minute budget described at `:200` is a third. On a slow disk each piece stops after 2 s of opening directories, so the budget caps how many chunks can be listed.

- NEEDS-HUMAN [human] — `crates/chunkstore-grpc/src/client.rs:228-245`, `:365`: **a compromised D server can now exhaust the custodian's memory well inside the five-minute budget.**
  - **Measured:** a peer that always advances and sends 170,000 ids per answer made the real client accept 41.8 million ids in 4 s on loopback (release build). That is about 1.3 GB at 32 bytes an id, and the budget allows 75 times as long. A real network would be slower.
  - `accept_piece` also does not enforce the `page_limit` the client sent. It asked for at most 65,536 ids and took 170,000 per answer.
  - The brief puts caller memory out of scope, and the threat model admits the gap. But the exposure is new with this patch, and the follow-up issue that iteration 3 asked for still does not exist ("no issue tracks that yet", `14-threat-model.md:181-182`).
  - **Decide:** file that issue and accept the gap for now, or require a cap on ids per listing in this PR.

- NEEDS-HUMAN [human] — `crates/chunkstore-grpc/src/client.rs:207`, `crates/server/src/cli/connector.rs:17`: **the five-minute budget is fixed in the deployed custodian, and it lets one D server hold up repair for longer.**
  - Iteration 1 asked for a *configurable* budget. `with_listing_budget` exists, but no code in `crates/server` calls it and there is no CLI flag. An operator whose disk needs longer has no remedy.
  - Scrub, reconstruction and GC run one after another in one interval, and a stop request is honoured only between intervals (`crates/server/src/custodian.rs:695-702`). One listing used to end within the 10 s request timeout. It can now take 300 s per D server, delaying the next repair pass and a clean shutdown by that much.
  - **Decide:** whether five minutes with no operator setting is acceptable.

## Attempted, could not refute

- **Red to green.** Reproduced. Without the production change, the 400,000-id test fails with "decoded message length too large: found 9511110 bytes"; with it, all 3 tests pass. The test uses the real client, the real service and a real socket.
- **What the second red shows.** `a_listing_that_fails_part_way…` is red on the old code only because its own "at least 2 calls" check fails, not because the old code returned a short listing. The brief did not require it to be red.
- **The real filesystem store at size.** The binding test uses an in-memory double, so I listed 400,000 real chunk directories over gRPC with a 10 s request timeout. It returned all 400,000 in 4.4 s, in 7 pieces of at most 0.7 s each. The disk cache was warm; I did not measure a cold or slow disk.
- **The simulation legs.** Both passed over 3,000 seeds, so their "reached the race" checks do not look flaky. They also catch real bugs: skipping the rest of a chunk cut between pieces failed both legs, and returning the partial list on a failure failed the second.
- **Version skew, cursor edges and message size.** I read the paths for an old client, an old server, `page_limit` 0, a cursor at the last index or last id, and the widest possible ids. I found no failing case.
- **GC with a longer listing.** Each position is still observed after the pass's clock reading, which is what the mark sweep relies on.

## Not checked

- `C5-mutants` is still pending in `check-gates.json`. I ran only the two hand-made mutations above.
- I did not re-run the full `cargo xtask ci`; I relied on its log.

<!-- pdca:leaf-complete -->
