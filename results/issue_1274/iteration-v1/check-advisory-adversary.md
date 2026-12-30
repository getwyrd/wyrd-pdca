# Adversarial review: issue 1274

The core fix holds. When a metadata call fails, every call already made to the chunk store is waited
for, for all three faults. I could not refute that. I could refute three claims the patch makes around
it. All results below come from probes run in a scratch copy of the target (since deleted).

## Findings

- NEEDS-HUMAN [human] — **The new wait has no bound on the cluster write path, so a PUT that used to
  report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's
  await is, by the chunk store" (`crates/core/src/write.rs:481`,
  `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But
  `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain
  `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel
  has no request deadline, and that a call to a silent peer "would hang the future indefinitely"
  (`crates/chunkstore-grpc/src/client.rs:308-312`).
  Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the
  patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s
  timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result.
  In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a
  refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one
  partition cuts off both the metadata store and a D server.
  Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout
  (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out
  of scope, so the builder should not choose alone.

- NEEDS-HUMAN [impl] — **"Starts no further fragment write" is false for chunks of more than 30
  fragments** (`crates/core/src/write.rs:469`, `06-runtime-view.md:24`). The `faulted` flag is read once per
  chunk (`write.rs:514`), before `try_join_all` (`write.rs:286`). Above 30 futures, `try_join_all` switches to
  `FuturesOrdered`, which can return before it has polled every fragment. The drain then starts the rest.
  I reproduced it with a store whose writes wake themselves while being polled. RS(20,10), 30 fragments,
  started 0 writes after the fault. RS(20,11), 31 fragments, started 203 of its 248. RS(16,16) started 210
  of 256. `--durability` accepts such schemes (`crates/server/src/cli/put_get.rs:12-23`). The default RS(6,3)
  is not affected.
  Every one of those writes was still waited for, so the brief's main criterion holds; only the stronger
  sentence and the comment at `write.rs:497-498` fail. Either check the flag per fragment and add a case with
  more than 30, or narrow the text to "starts no further chunk". The T4 gate's three `write.rs:514` findings
  are this defect, and they are correct.

- NEEDS-HUMAN [impl] — **The docs say a refused renewal also starts no further fragment write. It does.**
  `06-runtime-view.md:24` says the write "stops as it does at a refused renewal: it leases no further chunk,
  starts no further fragment write", and `write.rs:468-469` says it "stops the same way". The `Conflict`
  branch (`write.rs:531`) never sets `faulted`, so its wait begins chunks that were leased but not yet polled.
  Failing case: a store that answers on the first poll, with the first chunk's lease lapsed. The refused
  renewal ends with 8 of 8 chunks written (24 fragments under RS(2,1)), 7 of them begun after the refusal.
  The same schedule with a failing renewal ends with 1 chunk written.
  Fix the wording, not the code. Existing tests pin the refusal behaviour: setting the flag there breaks three
  tests in `crates/core/tests/buffered_lease_renewal.rs`, including the one at `:322`. The brief also wants
  that path unchanged. The text should say the two endings differ here.

- NEEDS-HUMAN [impl] — **No seeded DST run covers a metadata fault during a buffered PUT.** This is the T4
  gate's test-gap finding, and it matches the rubric's *Test fidelity* rule. Property 9 can delay a renewal
  (`crates/dst/tests/network.rs:1431`), but none of its legs (`:1647-1661`) fails a lease or a renewal. The new
  tests use one fixed schedule per case (`crates/core/tests/buffered_metadata_fault_drains.rs:283`), and the
  31-fragment defect above depends on the schedule. A leg added to the existing `network.rs` respects the
  brief's limit of one new test file. The brief did not ask for it, so recording a reason to decline is the
  alternative.

## Attempted and not refuted

- **Red→green evidence.** Reproduced against the production `lease_and_write`. The gate log only shows the
  first failing case, because each test stops at its first assertion, so I ran all 12 combinations of fault,
  shape and failing write. Before the fix, each returned with only the first chunk answered (1 of 8 writes, or
  3 of 24). After it, all answered, except the 2 dropped siblings in the failing RS chunk, which is the
  documented exception.
- **The returned error.** The metadata error came back in all 12, including those where a waited-for write
  also failed.
- **The `faulted` flag.** The tests do guard it: with the flag never set,
  `a_chunk_not_yet_begun_is_not_begun_after_the_fault` fails. The C5 mutants gate is still pending; this
  settles only that one mutant.
- **Criterion (e).** A refused renewal still answers `Conflict` after its wait, and a failing write with no
  metadata fault is still returned at once.
- **T4's bounded-await finding (`write.rs:543`).** It cites `FsChunkStore`. The brief rules a deadline on these
  writes out of scope, so I do not support it as an implementation defect. The gRPC case in the first finding
  is the concrete form of it that needs a decision.

<!-- pdca:leaf-complete -->
