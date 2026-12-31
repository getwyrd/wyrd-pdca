## Summary
**User impact:** An upload could report failure while parts of it were still being sent to the storage servers, so data could land there after you had been told the upload failed.

This PR makes such an upload wait for the sends it has already made before it reports the error. So that the wait cannot go on forever, `wyrd put --endpoints` now gives each send at most 60 seconds.

## What to look at
- **The behaviour:** if the metadata store fails partway through a buffered upload, nothing new is sent, and the error comes back once the open sends have ended.
- **A decision to check:** the 60-second limit applies to every send from `wyrd put --endpoints`, whether or not anything else failed. A storage server set to allow requests longer than that is still cut off at 60 seconds, so an upload that used to succeed can now fail. No flag raises the limit.
- **A second effect:** the client-side fix applies to every gRPC client dialed with a timeout. That includes the custodian's, whose repair writes now time out if an answer is never completed.
- **To try it:** run `crates/core/tests/buffered_metadata_fault_drains.rs`. It uses slow chunk writes and a metadata store that fails on cue.

## Root cause
`write::lease_and_write` keeps up to eight chunks in flight. It waited for them when a lease renewal was refused, but an `Err` from a lease or a renewal left through `?` and dropped their fragment writes, although the function's doc promised that none would still be running.

## Fix
- Both metadata errors now set a stop flag, wait for every chunk in flight, and return the metadata error. A fragment write that fails during that wait does not end it or replace the error.
- Each fragment write checks the flag as it starts. A check once per chunk is not enough: above 30 fragments, `try_join_all` can yield before it has polled them all.
- `GrpcChunkStore::connect_with_timeout` now bounds the whole `put_fragment` call. The channel's own timer stops at the response headers.
- `wyrd put --endpoints` dials with 60 s through the new `cluster_put_object`, twice a D server's default request timeout.
- The function docs and section 6.1 of the runtime view describe the three ways a buffered write ends early.

Unchanged: a refused renewal still writes out the chunks it had leased and answers `Conflict`, and a failing fragment write with no metadata fault is still returned without waiting for other chunks.

The promise is about the client's calls, not the D servers. A failed fragment write still ends its own chunk and drops that chunk's other calls. A write whose call was dropped, timed out or hit a transport error may still land later.

## Verification
- **Claim:** after a failed lease, renewal read or renewal commit, every fragment write of the other chunks has answered when the write returns, and none starts after the failure.
  - **Checked:** `crates/core/src/write.rs:302`, `:546`, `:561`, `:575`.
  - **Test:** `crates/core/tests/buffered_metadata_fault_drains.rs`, chunks of 1, 3 and 31 fragments. Two of its six tests fail without the fix; all six pass with it. The other four cover behaviour around the fix.
- **Claim:** the same holds under seeded fault schedules with GC running.
  - **Test:** the new fault leg in `crates/dst/tests/network.rs`, including a 64-seed sweep that checks each failure case is reached.
- **Claim:** a D server that never answers, or never finishes an answer, cannot hold back the metadata error for good.
  - **Checked:** `crates/chunkstore-grpc/src/client.rs:460`, `crates/server/src/cli/store.rs:242`, `crates/server/src/cli/put_get.rs:230`.
  - **Test:** two tests in `crates/server/tests/gateway_cluster.rs` over real gRPC, plus a unit test in `client.rs`. Without the whole-call limit, the "never ends its answer" test and the unit test fail.
- `cargo xtask ci` passes.

## Not covered
- No test would notice `cluster_put` going back to a dial without a timeout.
- `get_fragment`, `delete_fragment` and `health` still have only the channel timer. `wyrd get` and the S3 role still dial without a timeout.
- The doc comment on the gateway's buffered `put_object` still has the old wording about a lost lease.

Fixes #1274
