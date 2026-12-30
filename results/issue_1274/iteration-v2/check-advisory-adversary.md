# Adversarial review: issue 1274, iteration 2

**Result:** the main criterion holds; I could not refute it. Two things break. The new wait can hang
for good on the client `wyrd put --endpoints` uses, and one documented promise is false for chunks of
more than 30 fragments.

## Findings

- NEEDS-HUMAN [human] — **A metadata fault beside a silent D server now hangs the PUT, where it used
  to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The
  brief accepts that because the wait "stays bounded … by the chunk store", but that premise is
  false for the cluster CLI: `cluster_put` dials with `connect_fanout`
  (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect`
  (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says
  such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`).
  Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never
  answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call
  was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s.
  The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no
  admission layer. A live Wyrd D server cuts a stuck handler after 30 s
  (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no
  metadata fault already hangs there, and so does the wait after a refused renewal. Only the
  metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout`
  dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should
  not choose.

- NEEDS-HUMAN [impl] — **The doc says the wait is bounded, and for that client it is not**
  (`crates/core/src/write.rs:507-508`). The sentence was there before for the refused renewal; this
  patch extends it to the metadata fault, which had no wait.
  `docs/design/architecture/06-runtime-view.md:30` gives no bound at all. Both should say that the
  wait lasts as long as the chunk store lets a write last, and that a client dialed without a
  request timeout sets no limit. This is wording only; a timeout belongs to the decision above.

- NEEDS-HUMAN [impl] — **"Returned at once" is false for a chunk of more than 30 fragments, and the
  tests leave that case out** (`crates/core/src/write.rs:501`, `:506`;
  `docs/design/architecture/06-runtime-view.md:28`, `:30`). Above 30 futures `try_join_all` uses
  `FuturesOrdered`, which reports results in index order. A failed fragment is therefore reported
  only after every lower-numbered fragment of its chunk has answered. Reproduced with fragment 1
  refused, fragment 0 never answering and no metadata fault. RS(2,1) and RS(20,10) return the error.
  RS(20,11), 31 fragments, had not returned after 3 s. The behaviour is older than this patch, but
  the patch restates the promise in both documents, and the brief wants them exact. The same applies
  to "a chunk one of whose fragment writes fails ends there".
  `a_failed_fragment_write_is_still_returned_at_once` runs only `[ONE, THREE]`
  (`crates/core/tests/buffered_metadata_fault_drains.rs:469`), and the "ends at once" assertion is
  guarded by `scheme == THREE` (`:433`). Neither place says why the 31-fragment scheme is excluded.
  Fix the wording and note the exclusion in the test. The default RS(6,3) is not affected.

## Attempted and could not refute

- **Red→green** (`crates/core/tests/buffered_metadata_fault_drains.rs:374`, `:423`). Re-run in a scratch
  copy: 6 of 6 pass with the fix; with `write.rs` reverted, 2 fail, the first with 8 writes begun and 1
  answered. It calls the public `lease_and_write`, not a copy. The other four pass either way: they are
  guards for (d) and (e), and a control.
- **Iteration 1's 31-fragment dispatch defect** (`crates/core/src/write.rs:302`). Fixed. Moving the flag
  check back to once per chunk fails both the new test file and the simulation leg.
- **Weak tests.** I applied seven hand mutations: flag per chunk, flag never set, drain ending at the
  first failed chunk, fragment error replacing the metadata error, no drain after a renewal fault, no
  drain after a lease fault, and a refused renewal that also stops. The new test file catches all seven.
  The simulation leg catches the first six; the seventh is outside what it covers. The C5 mutation gate
  has not run yet.
- **A flaky simulation leg** (`crates/dst/tests/network.rs`,
  `a_put_whose_metadata_call_fails_waits_out_its_writes_beside_gc`). It expects the chosen metadata call
  to be reached at every seed. 8,400 seeds passed, against the 50 that CI runs.
- **The refused-renewal wording from iteration 1** (`crates/core/src/write.rs:491-494`). It now matches
  the code: chunks already leased are begun and written out before `Conflict`.

<!-- pdca:leaf-complete -->
