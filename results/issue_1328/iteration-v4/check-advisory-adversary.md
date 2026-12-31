# Adversarial review — issue 1328

Three findings: one for the builder, two for the human. I could not break the page walk, its answers or its read bounds.

## Findings

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:41` (with `:62` and `:179-181`): **a delimiter listing that succeeds quickly today can now fail with `500` after 60 seconds.** Round 3 raised the threshold from 8 to 32 keys a group. It did not remove the case. Each group of 32 or more keys still costs two store calls, one after the other.
  - I listed 1,010 directories of 100 keys with `?list-type=2&delimiter=/` (default `max-keys`), over the test's own paced store. The base ran the same test.

    | Time per store call | Base | Patch |
    |---|---|---|
    | 5 ms | `200` in 0.5 s, 102 calls | `200` in 10.0 s, 2,002 calls |
    | 20 ms | `200` in 2.1 s | `200` in 40.1 s |
    | 30 ms | `200` in 3.1 s | **`500` after 60 s** |

  - Groups of 40 keys give the same patch timings; the base needs only 42 calls. The store counts the base's bucket scan as one call. A networked backend pages it internally, so the real gap is nearer 10 times than 20.
  - This contradicts the brief's "every listing that succeeds today answers exactly what it answers today". The code (`:41-47`), section 5 and the threat model row (`docs/design/architecture/14-threat-model.md:116`) say so openly. Their remedy is a smaller `max-keys`, which a plain `aws s3 ls` does not try by itself.
  - The next group cannot be found before the last one is passed, so the calls are inherent in criterion (c)'s literal bound per prefix. Decide whether that trade is right for the production store, or whether a page may read more names per group to save calls. The new test accepts it: `crates/server/tests/listing_page_reads_are_bounded.rs` allows two calls a group at 32 and 100 keys.

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/stored_value.rs:199`: **the blocking T4 finding is real, but its practical severity is low.** The check looks only at the refusal's `oversized` keys, though the doc at `:186` promises that a refusal naming *any* other key is returned as the store's own error.
  - Reproduced: ids 1 and 2 asked, refusal with `oversized = [1]` and `admissible = [99]`. `read_inodes` answers `[Err, Ok(None)]`. Id 2 reads as having no record, so a listing would leave out that object without an error.
  - It takes a store that breaks the `get_many` contract. The shared `ManyRows` builder that every backend uses cannot produce this refusal.
  - Fix: apply the same check to the `admissible` keys. Add that case to the test at `:421`, whose three bad refusals (`:440-442`) never have a foreign admissible key.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:217`: **a published object whose stored name is not UTF-8 now fails a listing that answered `200` before.** For the names `a`, `b\xFF` and `c`, `GET ?list-type=2` answers `200` with three keys on the base and `500 InternalError` on the patch.
  - Brief (f) allows a failure for an *entry or record that does not decode*. Here both decode, and only the name is damaged. The seam doc (`crates/gateway-core/src/lib.rs:796`) states the new rule, but the brief does not sanction it.
  - Reach is small: the S3 layer decodes request keys lossily (`crates/gateway-s3/src/routing.rs:412`), so a client cannot create such a name. Only damage or an out-of-band write can. Once there, it blocks a plain walk of the bucket at that name.
  - Failing loudly is defensible. It needs an explicit yes at sign-off, because it is an exception to the success criterion.

## Notes, no action required

- `crates/gateway-s3/src/listing.rs:292`: the token after a common prefix now ends in the byte 0xFF, and a pre-patch gateway answers it `400 InvalidArgument` (confirmed on the base). In a mixed fleet or after a rollback, a delimiter walk in progress breaks. ADR-0050 decision 4 asks adjacent releases to interoperate over the wire, but it is only Proposed and there is no release yet.
- `crates/server/src/container_listing.rs:135`: no test covers the look-ahead in the first window. Without the `+ 1` the new test file still passes. Answers stay the same, but a full page takes a second pair of calls.

## Attempted and could not refute

- **Red to green.** Re-run in a scratch copy. On the base, 15 of the 18 tests fail and 3 pass, as the gate says; with the patch all 18 pass. The logged failures are the claimed defects (3,000 entries read for a ten-key page, for example). The test drives the production gateway over HTTP. The patch does not touch `s3_list_objects.rs`, and its 24 tests pass.
- **The walk's answers.** I ran 520,552 random listings at the seam against a model I wrote from the seam doc. They mixed prefixes, separators, both kinds of resume point, page sizes, scan caps down to 3, unlistable and damaged rows, and names that are not text. Every entry, `more` flag and failure matched.
- **The time bound.** Removing the late-success check or the yield between windows each fails a test. The two paused-clock tests passed 25 of 25 runs with 24 busy loops alongside.
- **Test strength.** `C5-mutants` is still pending, so this is no substitute for it. Of nine hand-made changes to the walk and token code that compiled, eight were caught. The ninth is the look-ahead note above.
- **Not re-run by me:** the simulated listing race and the full `cargo xtask ci`. The frozen `gate-logs/C4-ci.log` shows both race tests passing.

<!-- pdca:leaf-complete -->
