# Build notes: issue 1327, list-fragments-beyond-one-message (attempt 2)

Line numbers are the patched tree. The patch is a diff against the worktree's base, `41503b9`
(`main` with issue_1191 and issue_1276 folded in). It does **not** apply to plain `origin/main`:
1276 and this change both edit `crates/dst/tests/network.rs`, so 1276 has to land first, as the
brief's `Conflicts with` says.

## Result

- 400,000 ids over a real loopback gRPC connection: every id comes back exactly once, with no
  message-size limit raised on either end.
- **New in this attempt:** a whole listing now has its own time budget. A D server that always
  answers in time and never finishes its listing gets an error, not an endless wait.
- `cargo xtask ci`, run through `engine/xtask.sh`, ends with `xtask ci: all checks passed`. After that
  run started I changed one comment in `network.rs`; formatting was re-checked, the suite was not re-run.

## Please decide: the default budget is now the first limit a large D server meets

The default is 10 minutes. I measured the real filesystem store over loopback gRPC (release build,
warm NVMe disk, one empty fragment per chunk, one run):

| Chunks on one D server | Whole listing |
|---|---|
| 150,000 | 2.2 s |
| 400,000 | 9.7 s |
| 1,000,000 | 53 s |
| 2,000,000 | 206 s |

The time grows with the square of the count (#1364), so the default runs out near **3.4 million
chunks** on such a disk. That figure is extrapolated, not measured. Past it, listings of that server
fail until the operator raises `--list-timeout-secs`. I chose a long default because the two mistakes
are not equal: too short, and a healthy large server blocks GC for the whole fleet; too long, and a
faulty server delays the pass longer before the same error. A slower disk reaches the limit sooner.

## The two carry-forward findings

1. **Listing had no overall deadline: fixed.**
   - `client.rs:422` puts one `tokio::time::timeout` around the whole walk (`list_in_pieces`, `:303`).
     It also covers a server that goes silent inside a piece on a channel with no request timeout.
   - The default is `DEFAULT_LISTING_BUDGET` (`client.rs:33`), so every constructor is bounded.
     `with_listing_budget` (`:296`) changes it.
   - The custodian sets it from a new flag, `--list-timeout-secs` (`custodian_role.rs:109`, `:896`;
     `connector.rs:25`). Zero is refused, because every listing would then fail.
   - When it runs out, the error is a *transient* one, like the other timeouts on this client. It
     names the budget and how many ids had been read. None of them are returned.
   - The budget bounds **one listing**, not one pass. A GC pass and the restore reconcile end at the
     first failed listing. The retirement drain lists the fleet per untrusted record it reaches
     (`retirement/marks.rs:593`, `retirement/sessions.rs:797`), so it can spend several budgets.
2. **Prior-art evidence.** I repeated the search today. `git log` over the three brief paths shows only
   `4cd77d2` adding the unary listing, and nothing that pages it. A GitHub search of closed PRs for
   `list_fragments`, `ListFragments` and `fragment listing` gave 19 hits, all **merged**. No
   closed-unmerged PR matched. The one that touches this RPC's shape is #186, the original.

## What changed

- **Wire** (`chunk.proto:93`, `:109`): one new field, `page`, in `FragmentListRequest` and one in
  `FragmentListResponse`. No new RPC, nothing repurposed. Its presence tells each end if the other is
  old.
- **Trait** (`traits/src/lib.rs:1556`): `list_fragments_page(after, limit)` with a default body that is
  correct on any store. `FragmentId` now derives `Ord`, the order the cursor walks.
- **Server** (`server.rs:26`): a request with `page` gets one piece of at most 4,096 ids. One without it
  goes down the old path unchanged.
- **Client** (`client.rs:303`): loops over the pieces, and rejects one that is out of order or does not
  advance.
- **Filesystem store** (`chunkstore-fs/src/lib.rs:629`): its own piecewise walk.
- **Dependency** (`chunkstore-grpc/Cargo.toml:29`, `:36`): `tokio` becomes a normal dependency with only
  the `time` feature, and `madsim-tokio` under the simulator. `tonic` already pulls it in.
- **Docs**: `05-building-block-view.md:193-197` and `08-crosscutting-concepts.md:89`.
- No custodian caller changed.

## Decisions worth a look

1. **The reply carries an explicit cursor, not "resume after the last id".** Reclaim leaves empty chunk
   directories until the next `open`. A piece opens at most 4,096 directories, so it may hold no ids
   and still has to say where to go on.
2. **A root that vanishes part way through a walk is an error** (`chunkstore-fs/src/lib.rs:642`).
3. **An old server can appear in the middle of a walk** (rolled back between two pieces). Its reply is
   the whole listing, so it replaces the earlier pieces.
4. **Small behaviour change:** uppercase chunk directory names are now skipped
   (`chunkstore-fs/src/lib.rs:693`). The store never writes them and cannot read through them.

## Ruled out

- **Checking a clock between pieces** instead of one timeout: needs no new dependency, but it cannot end
  a piece that hangs on a channel without a request timeout.
- **tonic's per-request deadline set to the time left**: the simulator lets it *replace* the channel
  timeout (`madsim-tonic` `client.rs:62`), so simulated and real runs would differ.
- **A cap on the number of ids**: a count that decides whether a server can be listed is the defect
  this issue removes.
- **A server-streaming RPC**: needs a new RPC plus a fallback for servers that lack it.
- **Raising `max_decoding_message_size`**: out of scope in the brief.

## Left alone on purpose

- **Retrying a piece the D server refused as busy.** It is among the findings deferred to you. A retry
  would fit inside the budget.
- **Memory.** Before this change one message capped what a D server could make the client hold. Now
  only the budget does: a hostile server sending large pieces fast could make the custodian hold a
  lot within 10 minutes. The brief puts the memory of a whole listing out of scope.
- **A D server restarted over an empty root in the middle of a walk** still ends the listing as `Ok`. An
  empty root is also what a store with nothing in it looks like. A follow-up issue was proposed in
  round 1.

## Refute your own test

- **(a) Genuine red? Yes.** With every production file back at the base and the test kept, the 400,000-id
  leg fails with `decoded message length too large: found 9333282 bytes, the limit is: 4194304 bytes`.
  The part-way-failure leg is red there too, but only because one reply never reaches a second piece.
  It guards the fix and is not a second proof; the file's header now says so. The two old-client legs
  pass on the base, which the brief allows.
- **(b) Production path? Yes.** The real client, service and tonic transport run over loopback. Only the
  store behind the service is a double, as the brief asks. The custodian's flag is tested through
  `cmd_custodian` and its real gRPC dial.
- **(c) Fixture includes the fault? Yes.** The ids encode to 9.3 MB, over twice the limit. The failing
  store really fails on its third piece. The abuse tests use a server that really does keep advancing,
  and assert that it did.

I broke the new budget on purpose, one fault at a time, and each was caught: budget ignored, the part
read returned as `Ok`, `with_listing_budget` doing nothing, the custodian's dial dropping it, zero
accepted, and (in simulation) a budget nine times too long and one half as long. Three of these did
not compile the first time, which proves nothing, so I rewrote them until they did.

## Simulation

Property 10 in `crates/dst/tests/network.rs` has the brief's two legs (`:2437`, `:2503`) and a third
(`:2579`). In it a D server takes a seed-chosen 0-9 s per piece, always within the custodian's 10 s
request timeout, and never ends. The listing must fail at the default 10 minutes of simulated time,
neither sooner nor later. All pass on the 50 seeds of `cargo xtask dst`.

## Running the gate

`cargo xtask ci` needs network access to `cdn.jsdelivr.net` and `github.com`. The `host-tikv` clippy
commands also pass, as do `typos` and `gitleaks` over the patch. The ignored Tier-1 and Tier-2
container tests were not run. This touches networked D servers, so the next `integration-nightly` run
is worth watching.
