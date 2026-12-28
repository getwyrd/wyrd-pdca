# Adversarial review: issue 1327, list-fragments-beyond-one-message

**Verdict:** the message-size fix holds, and I could not produce a silently short listing over a store that stays in place. One finding blocks my agreement: a D server that sheds load now breaks listings that worked before this patch, and all but stops the large ones the patch is for.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-grpc/src/client.rs:315-319`: one shed request throws away the whole listing. The D server admits 64 requests at once and rejects the rest immediately with `RESOURCE_EXHAUSTED` (`crates/server/src/dserver.rs:61`, `:1180-1182`), and its own comment calls that status retryable. A listing used to need one admission. It now needs one per piece, and `map_err(transport_error)?` ends the call on the first rejection. GC then ends its pass there (`crates/custodian/src/gc.rs:829`) and starts again from nothing at the next interval.
  - **Measured** with the real `DServer`, `FsChunkStore` and `GrpcChunkStore`, default admission control. The load was synthetic: two clients each sent 40 reads of 5 ms every 100 ms, and about 20% of those reads were shed.

    | Fragment ids | Pieces | Unfixed base | This patch | Patch plus a scratch retry |
    |---|---|---|---|---|
    | 4,000 | 1 | 48/50 listed | 45/50 | not run |
    | 100,000 | 25 | 49/50 | **13/50** | 50/50 |
    | 400,000 | 98 | cannot list (message too large) | **1/50** | 10/10 |

  - **Why it matters:** 100,000 ids fits one message, so that row is a regression. At the 1 million chunks the docs quote (245 pieces) the odds are worse still. That breaks the brief's C-1 invariant by another route: GC over a busy, large D server does not finish.
  - **A fix that worked in scratch:** ask for the same piece again, up to 5 times with a short backoff, only when `class_of(status.code()).is_transient()`. Repeating a piece is safe, because the server keeps nothing between pieces, and the listing budget still bounds the call. The `wyrd-chunkstore-grpc` tests passed with it. The simulation's failing store returns a plain error, which the server maps to a terminal status, so the "later piece fails" leg should still hold; I did not run the simulation with the retry.
  - **Missing test:** no listing test covers a shed or otherwise transient piece.

- NEEDS-HUMAN [human] — `docs/design/architecture/14-threat-model.md:217-222`: the memory held for one listing is deferred without a tracking issue. The text says only that "#1327 left it out of its scope". The iteration 2 carry-forward asked for a follow-up issue, and the rubric settles a deferral by "tracked in #N". Someone needs to open or name that issue. I am not disputing the deferral, which the brief makes.

- `crates/chunkstore-fs/src/lib.rs:634-646` (no action requested): the guard against a root lost part way through a walk catches a missing root but not an emptied one, such as a detached volume that leaves its mount point. In my test, 10 chunks were listed 4 at a time and the root was swapped for an empty directory after the first piece. The next piece returned `Ok` with no ids and no cursor, so the walk ended as a complete listing of 4. The wider hazard is older than this patch: a listing started over an empty mount point already returns `Ok([])`. The comment there claims more than the code covers.

## Attempted and not refuted

- **Red to green:** reproduced in scratch copies. On the base, 2 of 4 tests fail, and the 400,000-id leg fails with "decoded message length too large: found 9333282 bytes". With the patch all 4 pass. The second red is not evidence of the defect, as the test file itself says. The test drives the real client and service, but over the trait's default page body, not the filesystem store's.
- **No raised limit:** the diff changes no gRPC message-size setting.
- **GC's mark sweep:** its rule that every listing is taken after `now_millis` (`crates/custodian/src/gc.rs:1139-1148`) still holds when the listing comes in pieces, including one that takes minutes.
- **Cursor arithmetic:** I read `list_page` at both ends of the id space, with a full last piece, runs of empty directories and one chunk spanning pieces, and found no skip or repeat.
- **Version skew:** old client, old server, and a server rolled back in the middle of a walk all give the whole listing or an error.
- **Store wrappers:** no production wrapper around `FsChunkStore` falls back to the costly default body.
- **Cost claim:** 100,000 chunks took 0.83 s and 200,000 took 2.78 s on this machine, which fits the roughly quadratic growth in the docs. I did not repeat the 1 and 2 million runs or test a slow disk (#1364).

`C5-mutants` is still pending in `check-gates.json`. I ran no mutation sweep and did not re-run the simulation suite; its three new legs show as passed in `gate-logs/C4-ci.log:6592-6597`.

<!-- pdca:leaf-complete -->
