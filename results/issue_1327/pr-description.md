## Summary

**User impact:** once a storage server holds more than about 175,000 fragments
(around 170 GiB with 6+3 erasure coding and 1 MiB chunks), the system can no
longer ask it what it holds. Cleanup of unused data cannot finish, so that
server's space, and the space on servers checked after it, is not reclaimed.
The check that runs after a restore, and retirement of old data, are stuck in
the same way.

This PR sends the list in several smaller parts, so its size is no longer
limited by one network message. The caller gets the whole list or an error,
never a shortened list.

## What to look at

- **Mixed versions.** Old and new clients and servers still work together. A
  list too large for one message still fails if either side is old.
- **Changes while listing.** If the server's storage directory is removed or
  replaced part way through, the listing fails and can be started again. A
  shortened list would make cleanup believe the missing data is gone.
- **New host requirement.** Listing from disk now needs Linux with `/proc`
  mounted. A disk that has been listed cannot be unmounted, except lazily,
  until the server stops.

To try it:
`cargo test -p wyrd-chunkstore-grpc --test list_fragments_beyond_one_message`
lists 400,000 fragments over a real loopback connection.

## Root cause

`ListFragments` was one unary RPC that put every fragment id into a single
`FragmentListResponse`. At about 24 bytes an id, the answer passed tonic's
default 4 MiB decode limit near 174,700 ids, and the client rejected it.

## Fix

- **Wire (additions only).** The request gains `page_limit` and a cursor,
  `after`. The response gains `next` and echoes `after`. A request without
  `page_limit` gets the whole listing, or `OUT_OF_RANGE` if it does not fit one
  message.
- **Trait.** `ChunkStore::list_fragments_page` is new and has a default body.
  `list_fragments` keeps its signature and meaning.
- **Filesystem store.** A piece covers at most 65,536 chunk directories and
  opens no more after 2 s. It reads through a held directory handle
  (`/proc/self/fd`), and the cursor carries a random number for that directory.
  This uses std only and adds no shipped dependency such as `rustix`.
- **gRPC client.** It checks that every piece advances and continues the
  request, retries a piece rejected with `RESOURCE_EXHAUSTED`, and ends a
  listing after five minutes (`with_listing_budget` changes this).
- **Fan-out store.** It can be listed whole but refuses to be listed in pieces.
- **Docs.** Architecture sections 5, 8 and 14 describe the listing, the version
  rules and the limits.

## Known limits

- The caller holds the whole list in memory. The message limit used to cap this
  by accident; nothing caps it now, including against a hostile D server that
  keeps sending ids until the time budget ends.
- Each piece reads all directory names in the store root again, so very large or
  slow disks can still fail to list. This has not been measured (#1364).
- The five-minute budget is per listing, not per custodian pass, and the
  deployed custodian has no flag to change it.
- The default `list_fragments_page` does not reject a cursor from another store.
  The filesystem, gRPC and fan-out stores all override it.
- If the store root has been replaced by a FIFO, opening it blocks. The old code
  failed at once.
- A root that is already missing when a listing starts still lists as empty, as
  it did before.

## Verification

Line numbers are in the tree with this change applied.

- **Claim:** 400,000 ids are each returned exactly once, with no message limit
  raised.
  **Checked:**
  `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:112`. It
  fails without the fix (`decoded message length too large`) and passes with it.
- **Claim:** a failure part way is an error, and an old client gets the whole
  list or an error.
  **Checked:** same file, lines 138 and 163.
- **Claim:** pieces that stall, repeat or never end are stopped.
  **Checked:** `crates/chunkstore-grpc/src/client.rs:747` and `:887`.
- **Claim:** a storage directory swapped between or during pieces never produces
  a shortened list.
  **Checked:** `crates/chunkstore-fs/tests/conformance.rs:285`, `:456` and
  `:490`; over a real connection, `crates/chunkstore-grpc/src/client.rs:943`.
- **Claim:** adds and deletes during a listing lose nothing that was held
  throughout, and a failed later piece fails the call.
  **Checked:** `crates/dst/tests/network.rs:2501` and `:2569`, simulation at
  50 seeds.
- **Checks run:** `cargo xtask ci` passes.
- **Not verified:** behaviour under a real mount or lazy unmount (the tests
  rename and delete directories), and listing speed on a cold or slow disk.

Fixes #1327
