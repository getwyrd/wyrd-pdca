# Adversarial review: issue 1328 / listing-page-reads-bounded

One finding, for the human. I could not refute the listing logic or the red→green evidence. All runs below were in a scratch copy of the target, on in-memory redb. I had no TiKV or FoundationDB cluster.

## Refuted

- NEEDS-HUMAN [human] — **A delimiter listing that answers `200` today can now answer `500`.** `crates/server/src/container_listing.rs:64` (`NAMES_PER_ENTRY = 32`), `:71` (`PAGE_BOUND`, 60 s) and `:180-187` (window size).
  - **Failing case:** 1,000 groups of 32 published keys (32,000 objects), `GET /bkt?delimiter=%2F&list-type=2` at the default page size, with a store that takes 30 ms a call.
  - **Measured** with the new test's own `World` and `Pace::Suspends`, the same probe on both trees (one key fewer per group shows the step):

    | Keys per group | Latency per call | Base | Patch |
    |---|---|---|---|
    | 31 | 30 ms | 200, 32 calls, 0.99 s | 200, 92 calls, 2.79 s |
    | 32 | 5 ms | 200, 33 calls, 0.17 s | 200, 2,001 calls, 10.0 s |
    | 32 | 30 ms | **200, 33 calls, 1.02 s** | **500 after 60 s, 2,000 calls** |
    | 100 | 30 ms | 200, 101 calls, 3.06 s | 500 after 60 s, 2,000 calls |

  - **Caveat:** the base's whole-bucket `scan` counts as one call here. TiKV reads it 1,024 keys at a time (`crates/metadata-tikv/src/lib.rs:433`), so the base would make about 64 round trips for the 32-key case, not 33. That is still far below 2,001.
  - **Unwarranted claim:** the brief's criterion says "every listing that succeeds today answers exactly what it answers today" (`brief.md:14-15`). The brief records the damaged-record change as decided, but not this one. The patch discloses it (`docs/design/architecture/05-building-block-view.md:297`, `docs/design/architecture/14-threat-model.md:116`), and the new test accepts about 2,000 calls for these groups. No gate tests it against the criterion.
  - **To decide:** accept the slowdown and the possible `500` for buckets with many groups of 32 or more keys, or ask for a different trade. Options are more names read per prefix, or groups read concurrently. The documented way out, a smaller `max-keys`, needs the client to change its request.

## Attempted, could not refute

- **Red→green evidence.** Reproduced. With `crates/server/tests/listing_page_reads_are_bounded.rs` on the base, 17 of 20 tests fail; on the patch all 20 pass. It drives signed HTTP through the production `Gateway`, not a copy. The three that also pass on the base guard behaviour that was already right: the full answer comparison, tokens reused under other parameters, and refused tokens. `s3_list_objects.rs` is unchanged and passes 24 of 24.
- **Same answers as the base.** I wrote a random comparison against the base's `compute_page` rule: 400 buckets of up to 3,000 names, with multi-byte names, mixed unlistable names, several delimiters, resume points inside and outside groups, and lowered scan caps. 37,622 pages (17,149 truncated) matched in entries, order, `more` and the record behind each key. In fully published buckets, entry reads stayed within 32 for each entry plus one with a delimiter, and within one extra name without.
- **Resume points outside the prefix** (`crates/server/src/container_listing.rs:140`). An inverted range would panic in the TiKV client, but `page_start` returns an empty last page first (`crates/traits/src/lib.rs:671`), and the redb, TiKV and FoundationDB stores all use it.
- **The 60 s bound dropping a TiKV read midway** (`crates/server/src/container_listing.rs:86`). By reading only: transactions open with `drop_check(CheckLevel::Warn)`, so a dropped one logs and does not panic.
- **Weak tests.** The `C5-mutants` row is still pending, so I swept `container_listing.rs` alone against the new test: 40 mutants, 26 caught, 14 unviable, none missed. Five hand-made mutants (no yield, cursor taken from the group only, resumed group not widened, no look-ahead, cursor not moved over passed names) were also caught. Two more did not compile and prove nothing. I did not sweep the `core` or `gateway-s3` changes.
- **Seeded race** (`crates/dst/tests/listing.rs`). By reading, and from `gate-logs/C4-ci.log:6761-6762`: both tests pass, and the sweep asserts that writes do land between the pages of a walk. It walks flat listings only, which is what the brief asks for.

## Notes, no action asked

- A v2 token issued after a common prefix now ends in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284`). A gateway from before this patch answers it `400`, because it requires the token to be text. This matters only while old and new gateways serve the same clients. The brief asks only for old tokens to work on the new gateway, and they do.
- ADR-0046 still lists a paging contract for the container listing as `[OPEN]` (`docs/design/adr/0046-bucket-model-real-namespace.md:161`). This patch settles it for objects but not for ListBuckets.

<!-- pdca:leaf-complete -->
