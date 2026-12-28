# Build notes: issue 1327, list-fragments-beyond-one-message (attempt 3)

Line numbers are the patched tree. The patch is a diff against the worktree's base, `41503b9`
(`main` with issue_1191 and issue_1276 folded in). It does **not** apply to plain `origin/main`:
1276 and this change both edit `crates/dst/tests/network.rs`, so 1276 has to land first, as the
brief's `Conflicts with` says.

## The T4 batch review will probably stay red until you decide this

Both blocking findings are one concern: the client holds every id of a listing in memory, and only
the 10-minute budget stops a faulty D server from filling it (`client.rs:352`). It is real, and it is
new with this fix: before it, one 4 MiB message was the cap, about 175,000 ids.

I did **not** fix it. The brief puts "the memory a caller uses to hold a whole listing" out of scope,
and `deferred-findings.json` holds the choice for you ("someone has to pick"). I cannot record a
rejection either: that file is in the bundle and is yours. No issue tracks it. I searched the public
tracker, and #1364 is about directory reads, not memory. So the code carries no `deferred: #N`
marker, and the review can raise the finding again.

**Option A: reject it as out of scope.** File the issue drafted below, then put this line in
`review-rejected.md`, with the issue number filled in. It matches both findings:

```
crates/chunkstore-grpc/src/client.rs:352 | BUG | memory | Out of scope per brief.md ("the memory a caller uses to hold a whole listing"); recorded in the threat model, section 14.9. Deferred, tracked in #N.
```

**Option B: cap the number of ids.** I tried it and took it out again: 37 lines in `client.rs`,
including a test, and all 22 unit tests of the crate passed. The core is:

```rust
if listed.len() + ids.len() > self.listing_max_ids {
    return Err(broken_listing("more ids than this client may hold"));
}
```

With a default of 2^26 ids (2 GiB) it should not stop an honest server before the time budget does.
That budget runs out near 3.4 million chunks, which is about 31 million ids even if one server holds
all nine fragments of each. An operator who raises the budget could meet the cap, so it probably
needs a flag too, which I did not count. **I would pick B**, but it adds a new limit on D-server size,
and the brief ruled that kind of change out.

Draft issue for option A:

> **custodian: one D server can fill the custodian's memory through its fragment listing**
>
> `GrpcChunkStore::list_fragments` holds every id of a D server's listing, 32 bytes each, until the
> listing ends. Since #1327 the listing arrives in pieces, and only the time budget
> (`--list-timeout-secs`, 10 minutes by default) bounds how many ids a D server can send. A faulty or
> compromised one can make the custodian hold on the order of 100 GB over a 1 Gbit/s link (calculated,
> not run). Before #1327 one 4 MiB message was the limit, about 175,000 ids.
>
> Needed: a limit on what one listing may hold, set above what an honest D server can list within the
> budget, or callers that work through a listing piece by piece.

## What changed since attempt 2

No behaviour changed: only comments and docs.

- **Threat model** (`14-threat-model.md`): it said nothing about listings. It now covers what a
  compromised D server can do through one (`:69`), the defence (`:95`, `:109`), the abuse case
  (`:141`), the tests (`:161`), and two open gaps, memory and total hold time (`:217`, `:223`).
- **Building-block view** (`05-building-block-view.md:195-197`): it read as if the budget limits how
  long a faulty D server can hold the custodian. It limits one listing. GC can wait one budget for
  each D server, and the retirement of damaged records can list the fleet up to 78 times in a pass
  (`crates/custodian/src/retirement.rs:213`). It now says so.
- **Client comments** (`client.rs:34`, `:349`) state the same limits.

## Left for you, not built

These are in `deferred-findings.json`, which the brief says is not build work:

- **Retrying a piece the D server refused as busy.** Today one refused piece fails the whole listing.
  `finding-triage.md` lists this one as "to build", but the brief holds it for you, and I followed the
  brief.
- **The hold time per pass**, now documented. Fixing it means changing custodian callers, which the
  brief excludes.
- **The default budget of 10 minutes** is the first limit a large D server meets. Measured in attempt
  2 on warm NVMe, one run each: 53 s for 1 million chunks, 206 s for 2 million. The 3.4 million figure
  is extrapolated from that.

Also worth a comment on #1314: the race it describes now spans listings that can take minutes.

## The fix, for reference

- **Wire** (`chunk.proto:93`, `:109`): one added field, `page`, in the request and one in the reply.
  Its absence tells each end that the other is old.
- **Server** (`server.rs:26`, `:189`): at most 4,096 ids a piece. A request without `page` goes down
  the old path unchanged.
- **Client** (`client.rs:306`, `:431`): joins the pieces, refuses one that is out of order or does not
  advance, and bounds the whole call. The custodian sets that budget with `--list-timeout-secs`
  (`custodian_role.rs:896`, `connector.rs:25`).
- **Trait** (`traits/src/lib.rs:1556`): `list_fragments_page`, with a default body that is correct on
  any store. **Filesystem store** (`chunkstore-fs/src/lib.rs:629`): its own bounded walk, with
  `// deferred: #1364` where it reads the root's names again.
- No custodian caller changed.

Ruled out: a server-streaming RPC (a new RPC plus a fallback for servers without it), and raising
`max_decoding_message_size` (out of scope in the brief).

## Refute your own test

- **(a) Genuine red? Yes.** I reverted every production file this round and kept the test. The
  400,000-id leg fails with `decoded message length too large: found 9333282 bytes, the limit is:
  4194304 bytes`. With the fix restored, all four pass. The part-way-failure leg is red on the base too,
  but only because one reply never reaches a third piece. It guards the fix and is not a second proof.
  The two old-client legs pass on the base, which the brief allows.
- **(b) Production path? Yes.** The real client, service and tonic transport run over loopback. Only
  the store behind the service is a double, as the brief asks.
- **(c) Fixture includes the fault? Yes.** The ids encode to 9.3 MB, over twice the limit, and the
  failing store really fails on its third listing.

## Gates run on the final tree

- `cargo xtask ci` through `engine/xtask.sh`: all checks passed. That includes the docs lint and
  render, and the 50-seed simulation with property 10's three legs (`network.rs:2437`, `:2503`,
  `:2579`).
- The `host-tikv` clippy commands pass, and `gitleaks` finds nothing in the patch.
- Not run: the ignored Tier-1 and Tier-2 container tests, and the mutation gate. This touches networked
  D servers, so the next `integration-nightly` run is worth watching.
