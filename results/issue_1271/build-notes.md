# Build notes — issue 1271

Lines are `crates/server/tests/s3_bucket_delete.rs` in the patched file unless said otherwise;
production lines are `00f4f49`. Test-only change; the gateway is not touched.

## Cause

The absent keys' second read of the container (`Gateway::delete_pinned`,
`crates/server/src/lib.rs:1012-1026`) raced the test's own `DELETE /photos` + `PUT /photos`. Only the
removal of `photos/first` was held. The gateway behaves as documented; nothing suggests it is wrong.

## Change

- `:409-418`: the store wrapper `Gated` counts finished reads of `bucket-deleting:photos`
  (field `:218-222`, set up at `:265`, getter `:269-272`). The value returned is unchanged.
- `:274-295`: `Gated::until_fence_reads`, after the pattern of `Gate::reached`. It waits for a count,
  bounded by `DEADLINE`, and fails naming how many reads finished if the bulk delete ends first or
  the deadline passes.
- `:2144` and `:2163-2173`: the test takes the count before the bulk delete starts, then waits for
  1 + 15 more finished reads before it deletes `photos`.
- `:2118-2124`: the doc comment says why the absent keys answer `Ok(false)`.

Why the count is exact: `BucketPin::read_name` (`crates/core/src/metadata.rs:243-254`) reads the
fence last, so one finished fence read is one whole container read. The bulk delete makes one up
front (`crates/server/src/lib.rs:967-978`) and one per absent key. `photos/first` makes none before
its held commit (`metadata::unlink`, `crates/core/src/metadata/ops.rs:162-215`), and `photos/last` and
`photos/never` are outside the full window. Probe A below saw exactly 16. The baseline is taken
before the bulk delete starts, since reads may finish before the hold is reached.

No assertion was removed or changed, and `FANOUT` is still 16.

Ruled out: counting `bucket:photos` reads (the first of the three, so the read is not yet over);
holding each absent read on a gate (needs a new kind of hold, and only the order is needed); and
everything the brief excludes.

## Evidence

Binary built with `cargo test -p wyrd-server --test s3_bucket_delete --no-run`; each run is under
`timeout 120`.

| Run | Test | Result |
|---|---|---|
| (1) forced, before the fix | the one test, x20 | **20 of 20 failed**, all `photos/absent-0`: `NoSuchContainer` != `Ok(false)` |
| (2) forced, after the fix | the one test, x20 | **0 of 20 failed** (each took 0.36-0.39 s, so the delay was active) |
| natural, before the fix (extra) | whole binary, x300 | 28 of 300 failed, all at the original `:2139` |
| (3) natural, after the fix, no delay | whole binary, x300 | **0 of 300 failed** (300 x `30 passed; 0 failed`) |

    # (1), (2): with the temporary delay below applied
    for i in $(seq 1 20); do timeout 120 target/debug/deps/s3_bucket_delete-<hash> -q \
      d2_a_bulk_delete_never_removes_from_a_bucket_created_again_while_it_runs; done
    # (3) and its baseline
    for i in $(seq 1 300); do timeout 120 taskset -c 0,1 <copy of that binary> -q; done

For the 300-run legs the binary was copied to scratch first, so a rebuild could not replace it.

The wait's failure paths were each provoked once by a temporary edit:
- A, expecting 17 reads: `16 of 17 reads of bucket-deleting:photos finished, and no more within 30s`
- B, also aborting the bulk delete: `16 of 17 reads ... finished, and it ended first: Err(JoinError::Cancelled(..))`

`cargo xtask ci`: `all checks passed` (fmt, clippy, the full suite, DST, deny, typos and docs). A first
run failed only its two download steps (mermaid from cdn.jsdelivr.net, the RustSec database from
github.com), because the build sandbox refused those hosts. The re-run with them allowed is green.

## Refuting the test

- **(a) Genuine red?** Yes. With the wait absent, 20 of 20 forced and 28 of 300 natural runs fail.
  C4-verify will report green-only, as the brief expects: there is no production change to revert.
- **(b) Production path?** Yes. It drives the real `Gateway::delete_objects` and DeleteBucket /
  CreateBucket through `serve_s3`, over a real redb store. The wrapper only forwards and counts.
- **(c) Fixture includes the fault?** Yes. Runs (1) and (2) inject the slow second read itself. The
  same delay fails without the wait and passes with it.

## Siblings (left alone)

No other test in the file was found with this gap: the other order-dependent ones hold every racing
commit. `e_a_client_that_hangs_up_does_not_stop_the_delete` uses a fixed 100 ms sleep for the server
to notice the hang-up. That cannot make it fail; on a slow machine it could only pass without
exercising the hang-up.

## The temporary delay (not in the patch)

Shown against the fixed file; run (1) applied the same edits to the unfixed one.

```diff
@@ -145,6 +145,8 @@
 /// The bytes every writer writes.
 const BYTES: &[u8] = b"the bytes a writer means to publish in photos";
 
+static DELAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
+static DELAYED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
 type Backend = Gateway<Gated, FsChunkStore, MemCoordination>;
 
 // ---- the store the test keeps a handle on ---------------------------------------------------
@@ -410,6 +412,13 @@
 #[async_trait]
 impl MetadataStore for Gated {
     async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
+        // TEMPORARY (#1271): 300 ms on the 15 reads of the record after the bulk delete's first.
+        if key == RECORD.as_bytes() && DELAYING.load(std::sync::atomic::Ordering::SeqCst) {
+            let nth = DELAYED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
+            if (1..=15).contains(&nth) {
+                tokio::time::sleep(Duration::from_millis(300)).await;
+            }
+        }
         let value = self.inner.get(key).await;
         if key == FENCE.as_bytes() {
             self.fence_reads.send_modify(|reads| *reads += 1);
@@ -2142,6 +2151,7 @@
     let gateway = Arc::clone(&served.gateway);
     let request = keys.clone();
     let reads = served.store.fence_reads();
+    DELAYING.store(true, std::sync::atomic::Ordering::SeqCst);
     let mut bulk = tokio::spawn(async move {
         gateway
             .delete_objects(&request, FANOUT)
@@ -2178,6 +2188,7 @@
         "DELETE /photos, emptied by the bulk delete",
     );
     served.create_bucket(BUCKET).await;
+    DELAYING.store(false, std::sync::atomic::Ordering::SeqCst);
     served.put("/photos/last", BYTES).await.expect(
         200,
         None,
```
