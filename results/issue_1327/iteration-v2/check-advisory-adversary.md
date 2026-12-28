# Adversarial review — issue 1327 / list-fragments-beyond-one-message

**Verdict: could not refute the fix against its success criterion.** The red→green is real and I
reproduced both legs. What I did break is around it: the listing now takes many requests and up to
10 minutes, and three consequences of that need a human decision. No finding is a defect the
builder can fix without that decision, so none is tagged `[impl]`.

## Needs a decision

- NEEDS-HUMAN [human] — **The blocking T4 memory finding is a real mechanism, but the brief scopes it out; someone has to pick.** `crates/chunkstore-grpc/src/client.rs:346` extends `listed` with no bound except the time budget. I served endless, correctly ordered pieces of 200,000 ids over loopback (release build, 3 s budget): the client had read 24.8 million ids when the budget fired. At 32 bytes per `FragmentId` that is about 265 MB/s, so roughly 160 GB over the default 600 s (extrapolated, not run). On the base, one 4 MiB message capped the same peer at about 175,000 ids (~6 MB), so the exposure is new in this diff. Against that, `brief.md` puts "the memory a caller uses to hold a whole listing" out of scope. Either record a rejection citing that clause, or ask for an id cap and accept that the cap is a new ceiling on D-server size. Iterating without that choice will hit the same gate again.
- NEEDS-HUMAN [human] — **The budget is per listing, not per pass, so repair can wait far longer than 10 minutes, even with healthy servers.** GC lists servers one after another (`crates/custodian/src/gc.rs:829`) inside the custodian's serial loop, which starts no scrub or reconstruction until GC ends (`crates/server/src/custodian.rs:793`).
  - *Healthy case:* the patch's own figure is 206 s for 2 million chunks (`docs/design/architecture/05-building-block-view.md:197`). Nine such servers make each GC pass about 31 minutes, against a 30 s default interval. On the base that listing failed within the 10 s request timeout, so repair kept running.
  - *Faulty case:* the retirement leg lists again for each held `Aborting` session and each ledger step (`crates/custodian/src/retirement/sessions.rs:797`; bounds at `crates/custodian/src/retirement.rs:213`). With one never-ending peer and the maximum 46 + 16 records that need retiring by chunk id, that is 62 × 600 s, about 10 hours in one pass. This needs many damaged records, so it is unlikely.
  - *Unwarranted claim:* `05-building-block-view.md:195` presents the budget as what stops a faulty server holding the loop, and does not say that the hold multiplies. The brief forbids changing the custodian callers, so the choice is to accept and document it, or to open a follow-up (a per-pass budget, or GC off the repair loop).
- NEEDS-HUMAN [human] — **One transient failure on any piece throws away the whole listing, which makes GC less reliable on servers that list fine today.** `crates/chunkstore-grpc/src/client.rs:315` returns on the first error, although the client holds the cursor and the server keeps no state. The D server sheds requests above 64 in flight (`crates/server/src/dserver.rs:61`, `:1180`). At 170,000 ids, which one message carries today, a listing is now 42 requests. If 1% of requests are shed, a listing succeeds about 66% of the time instead of 99%, and a nine-server GC pass about 2% instead of 91% (calculated, assuming independent sheds). In a run where every 40th request was answered with a transient fault, 0 of 40 such listings completed. The brief's "fails part way makes the whole call an error" can be read as requiring this. A bounded retry of the same piece, for transient errors only and inside the budget, would not break the binding tests, whose injected faults are not transient.

## Notes on the evidence (no action required)

- **Only one of the two reds reproduces the defect.** The gate's "2 red without the fix" includes `a_listing_that_fails_part_way…`, which fails on the base at `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:161` because a one-reply listing never reaches a third piece. The test file says so itself. The 400,000-id leg is the real proof: "decoded message length too large: found 9333282 bytes".
- **The simulated race never runs the filesystem store's walk.** `ListedDServer` (`crates/dst/tests/network.rs:2354`) uses the trait's default body, and the filesystem test (`crates/chunkstore-fs/tests/conformance.rs:263`) adds and deletes only between pieces. The brief allows a double here. I covered the gap once by hand, as listed below.
- **A known, deferred data-loss window gets longer.** The race deferred at `crates/custodian/src/gc.rs:986` (#1314) opens when the mark window is read (`gc.rs:618`) and closes at the delete, with the listings in between. Those listings can now take minutes per server instead of at most 10 s. It applies only with `--gc-expired-pending`. The deferral stands; #1314 should record the new length.
- **C5 mutation results are still pending**, so nothing here relies on them.

## Attempted and could not refute

- **Red→green:** re-ran both legs in a scratch copy. Four pass with the fix; with production reverted, the same two fail as in `gate-logs/C4-verify.log`.
- **Real store, end to end:** `FsChunkStore` with 9,000 chunk directories and 18,000 fragments, listed five times through the real service and client while another task added and deleted fragments. Every held fragment was present, and none was listed twice.
- **Production path:** no non-test store wraps `FsChunkStore` and falls back to the default body, so the D server does use the bounded walk (`crates/chunkstore-fs/src/lib.rs:478`).
- **Cursor handling:** index 65535, empty directories, a cursor whose fragment was deleted, a cursor that stalls or moves back, and overlapping pieces are all handled or rejected.
- **Version skew:** an old client gets the whole listing or an error; an old server's reply is taken as whole, including after a rollback mid-walk.
- **GC mark sweep:** its rule that every listing starts after the pass's clock reading (`gc.rs:1139` onward) still holds for a listing in pieces.
- **Runtime timer:** `tokio::time::timeout` needs a Tokio runtime with time enabled, and the custodian's has it (`crates/server/src/cli/store.rs:227`).
- **Not raised:** the cost of re-reading the root for each piece, which is deferred to #1364.

<!-- pdca:leaf-complete -->
