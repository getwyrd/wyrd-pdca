# Adversarial review: issue 1328, listing-page-reads-bounded (iteration 3)

I re-ran the patch's test and added probes in a scratch copy, on both the patched tree and the base. The listing **answers** held up. The **round trips** of a `delimiter` page did not, and the time bound turns that into errors.

## Refuted

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:152`: **a `delimiter` page over groups of 8 or more keys makes about 2,000 store calls, one after the other, and the test stops at 7.** The next window is `found * 8` names. When a group fills the window, `found` is 1, so the window never grows. Every prefix then costs its own `scan_page` and `get_many`.
  - Measured with `GET ?list-type=2&delimiter=/` over 1,200 groups of published keys:

    | Keys per group | Calls, patch | Calls, base | Time at 5 ms a call, patch | Time at 5 ms a call, base |
    |---|---|---|---|---|
    | 7 | 106 | 10 | 0.5 s | 0.06 s |
    | 8 | 2,002 | 11 | 10.0 s | 0.06 s |
    | 20 | 2,002 | 25 | 10.0 s | 0.13 s |

    The base's one `scan` may be several round trips on a networked store, so its real count is higher than shown.
  - `a_page_of_small_groups_takes_few_calls` (`crates/server/tests/listing_page_reads_are_bounded.rs:627`) samples groups of 1, 2, 5 and 7, just below the jump. The mixed-size test (`:644`) checks names read, not calls. No doc gives this cost.
  - It can be fixed within the brief, which asks only for *a* literal bound per prefix. I let the window double while total names read stayed within 32 per prefix. Groups of 20 fell from 2,002 calls to 188, and groups of 8 to 94. The only tests that failed were the two that hard-code 8 names per prefix (`:65`).
  - Raise the budget, and assert calls for groups of 8, 20 and 100.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.
  - With 1,200 groups of 20 keys and 31 ms a call, the patch answers `500 InternalError` at 60 s. The base answers `200` in 0.8 s. A retry repeats the same walk, and the error carries no resume token, so the client has to know to lower `max-keys`.
  - The brief says every listing that succeeds today answers exactly what it does today. The docs name only runs of *unlistable* names as able to reach the bound (`container_listing.rs:33`, `docs/design/architecture/14-threat-model.md:116`).
  - The [impl] fix above removes this for small and medium groups. For groups of hundreds of keys, about two calls per prefix remain under any skipping design.
  - Decide whether a full page of 1,000 large groups may fail once calls average about 30 ms, or whether the bound or the reads per prefix should change.

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:63`: **the blocking T4 finding is real, but its impact is small.** `tokio::time::timeout` polls the listing before it checks the timer. I gave a one-key bucket a store whose reads each hold the thread for 21 s: the request answered `200` after 63 s.
  - The seam doc says a page not settled by the bound is an `Err` (`crates/gateway-core/src/lib.rs:791`), so code and contract disagree. The late page is still exact, so no client gets a wrong answer.
  - `a_page_of_many_quick_reads_ends_at_its_time_bound` (`listing_page_reads_are_bounded.rs:945`) covers late errors but never a late success.
  - Either compare the elapsed time after the `timeout` returns, or change the doc to say an exact page that finishes late is still returned. Add the case to the test either way.

## Evidence notes, no action needed on their own

- **The red→green proof is genuine.** I got 16 of 16 green with the fix. The gate log shows 13 of 16 red without it, over real HTTP and the production `Gateway`. One red is weaker than it looks: `a_page_of_small_groups_takes_few_calls` fails on the base for *entries* read (8,400 over 8,008, `gate-logs/C4-verify.log:113`). The base makes only 10 calls, so that red says nothing about the call count in the test's name.
- **One hand-made mutant survives.** Dropping `after = Some(key)` in the group skip (`container_listing.rs:117`) passes every test. It matters only for a group with a full window of names past a 0xFF byte. The S3 layer decodes keys to text, so only a corrupt store could hold those.
- **Names that are not text now fail.** A published object with such a name was listed on the base under a replacement character, and now answers `500` (`container_listing.rs:188`). This departs from "answers what it answers today", but no S3 request can create such a name, and the rubric prefers an explicit error. The seam doc states it.

## Attempted, could not refute

- **Listing answers.** I sent 7,590 random requests: names, prefixes, delimiters of up to three characters, `start-after` values, and tokens reused under another prefix and delimiter. All matched the test's model of the old rule. That model is sound: its own tests are also green on the base.
- **Cursors outside the prefix.** The `scan_page` contract defines both cases, and TiKV handles them explicitly (`crates/metadata-tikv/src/lib.rs:1345`).
- **Oversized records.** `stored_values_at` relies on the `get_many` clause that a refusal carries every other present row (`crates/traits/src/lib.rs:1832`), and no record is read twice.
- **Other window rules.** Removing the doubling, the `yield_now`, or the growth by entries found, or shortening the bound to 57 s, each turns a test red.
- **Not re-run:** the DST sweep and the TiKV and FoundationDB backends. For those I relied on the gate logs and on reading the code. `C5-mutants` is still pending.

<!-- pdca:leaf-complete -->
