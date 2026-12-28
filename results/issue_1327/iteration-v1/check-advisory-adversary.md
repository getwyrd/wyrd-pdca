# Adversarial review — issue 1327

**I could not refute the fix against its brief.** The red→green proof reproduces, and I found no input that makes a listing drop a held fragment. Two side effects of listing in pieces need a human decision. Neither appears in the brief or the docs.

## For a human

- NEEDS-HUMAN [human] — **One refused piece throws away the whole listing, so a busy D server that GC could list before can now fail most passes.** `crates/chunkstore-grpc/src/client.rs:330-339` returns on the first error of any class, and the next pass starts again from piece 1.
  - The D server refuses requests above 64 in flight with a "back off and retry" status (`crates/server/src/dserver.rs:61`, `:151`).
  - I ran 100 listings against an in-memory store that refuses 1 request in 50 as busy. That rate is my choice, not a measured production rate.

    | Ids held | Before the fix | With the fix |
    |---|---|---|
    | 150,000 (fits one message) | 99 of 100 succeed | 55 of 100 succeed |
    | 400,000 | cannot be listed | 20 of 100 succeed |

  - By the same arithmetic, 1,000,000 ids (245 pieces) would succeed about 0.7% of the time.
  - The decision: should the client retry a *transient* piece a bounded number of times? The brief says a failed piece fails the call, so adding this is a scope choice. The tests would still allow it, because their injected faults are terminal, not transient.

- NEEDS-HUMAN [human] — **A long listing now holds up repair.** GC runs in the same serial loop as scrub and reconstruction (`crates/server/src/custodian.rs:861`, `:885`), and `crates/custodian/src/gc.rs:829` waits for each server's whole listing.
  - Before the fix, the client's 10 s timeout capped that wait for each server. Now only each piece is capped.
  - I measured the real filesystem store over gRPC (release build, NVMe, warm cache, one fragment per chunk):

    | Chunks | Time to list one server |
    |---|---|
    | 150,000 | 1.9 s |
    | 400,000 | 9.9 s |
    | 1,000,000 | 52 s |

  - At 1,000,000 chunks on each of nine servers, that is about 8 minutes per GC pass with no scrub or reconstruction, in a loop whose default interval is 30 s.
  - The (chunks × pieces) cost itself is deferred to #1364, and I am not reopening it. I could not read #1364, so please check that it covers this effect on repair. If not, decide whether it blocks this change or gets its own issue.

## Minor, not worth a round alone

- **The "root went missing" guard misses a restart.** `crates/chunkstore-fs/src/lib.rs:636-640` makes a missing root an error part way through a walk. A restarted D server first recreates its root (`crates/chunkstore-fs/src/lib.rs:73`). I removed the root after piece 1, reopened the store and resumed: it returned `Ok` with no ids and no cursor, so the client would report the earlier pieces as the whole listing. The practical harm is small, because the next listing of that empty root is `Ok` and empty both before and after this patch.
- **C4-verify's "2 red without the fix" is really one proof.** On the base, `a_listing_that_fails_part_way_is_an_error_and_never_a_shorter_listing` does get its error. It goes red only on the count of store calls, 1 instead of 3 (`crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:159`). The brief does not require that leg to be red.

## Tried and could not refute

- **Red→green:** I re-ran both legs. With production reverted, the 400,000-id call fails with "decoded message length too large: found 9333282 bytes". With the fix, all 4 tests pass. The test uses the real client, service and HTTP/2 path.
- **Lost or repeated fragments on a real disk:** 30 listings over gRPC of 20,000 held fragments, beside about 501,000 rounds of re-writing a held fragment and adding and deleting a sibling. None was missing and none was repeated.
- **A default-body store hiding in production:** the only non-test `ChunkStore` wrapper is `FanoutChunkStore` (`crates/chunkstore-grpc/src/fanout.rs:78`). It does not override the paged method, but nothing in the tree calls that method on it.
- **A listing that never ends because writers keep adding ids after the cursor:** I forced this with an in-memory store delayed by 100 ms per piece. It needs more than 4,096 new, higher ids during each piece. The real store took 0.22 s per piece at 1,000,000 chunks, so that means roughly 18,000 new chunks a second. I do not consider it reachable at the sizes measured.
- **Mixed versions:** by reading, the old-client, old-server and rolled-back-server paths are all whole or an error.

**Not checked:** I did not re-run the simulation legs; `gate-logs/C4-ci.log:6591-6592` shows both passing. The C5 mutants row is still pending, so it is not evidence either way. I did not measure a cold cache or a spinning disk.

<!-- pdca:leaf-complete -->
