# Adversarial review: issue 1328, listing-page-reads-bounded

I could not refute the walk's correctness or the red→green proof. Two behaviour changes need a human
decision. Both were reproduced by running the pre-fix tree and the patched tree side by side.
Neither is a coding slip, so there is no `[impl]` finding.

## For the human

- NEEDS-HUMAN [human] — **A delimiter listing that answers 200 in about 1 s before the patch can answer
  500 after it, on every retry.** `crates/server/src/container_listing.rs:176-181` gives each group of 32
  or more names a window of its own: two store calls, one after the other.
  - **Reproduced:** a bucket of 1,010 directories with 32 keys each, `GET ?list-type=2&delimiter=/` with
    the default page size, and each store read taking 30 ms. The base answered `200` in 1.05 s with 34
    listing calls. The patch answered `500 InternalError` at the 60 s bound; with no delay it needs 2,002
    calls.
  - **The cliff is sharp.** Groups of 31 keys take 92 calls and 2.8 s at the same 30 ms. At 20 ms a
    read, groups of 32 succeed, but in 40 s against 0.7 s on the base.
  - **Why it needs a decision:** `brief.md:13-15` says every listing that succeeds today answers
    exactly what it does today. The architecture doc states the 30 ms limit
    (`docs/design/architecture/05-building-block-view.md:297`), but the brief does not. Stock clients ask
    for 1,000 keys by default, so "ask for fewer keys" means every user changes a setting.
  - **An option the patch rules out:** the module doc (`container_listing.rs:44-46`) treats an error as
    the only alternative to guessing `IsTruncated`. With two or more entries found at the deadline, the
    page can return all but the last with `more = true`, and that is exact. S3 allows a short truncated
    page. Only the seam's own rule forbids it (`crates/gateway-core/src/lib.rs:297`).

- NEEDS-HUMAN [human] — **An older gateway refuses the new continuation token, so a paged delimiter
  listing can fail during a rolling upgrade or after a rollback.** A page that ends on a common prefix now
  issues a token ending in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284-292`). The old decoder
  requires UTF-8.
  - **Reproduced:** the patched gateway issued `ZzA0L/8=` for `g04/`. The pre-fix gateway answers that
    token with `400`, which SDKs do not retry. The patched gateway answers it with `200`.
  - **Why it needs a decision:** the brief and tests cover only the other direction (old token, new
    gateway). ADR-0050 (Proposed), line 117, says adjacent releases must interoperate over the wire and
    assumes no rollout order. `docs/design/architecture/08-crosscutting-concepts.md:85` says version skew
    is designed for. No doc in this patch mentions the break. It may be acceptable before the first
    production release, but it should be accepted knowingly.

## Lower-severity notes (no action asked)

- **"Two kinds of page take many" calls is incomplete** (`crates/server/src/container_listing.rs:39`).
  There is a third: a delimiter page over sparsely published names. The cap at `:181` drops the window
  back to 32 names after each entry found, though no group is involved. With one published key in every
  65 names, a 1,000-key page takes 3,034 calls with `delimiter=/`, 132 without it, and 67 on the base.
  It needs more than 30 unlistable names per published one, so I expect it only in a damaged bucket.
- **"Every answer is the one a listing gave" has one exception**
  (`crates/server/tests/listing_page_reads_are_bounded.rs:19`). The test at `:934` requires `500` for a
  published object whose name is not UTF-8, where the base answered `200` (`gate-logs/C4-verify.log`,
  `left: 200, right: 500`). The S3 front door decodes keys to valid text, so only a restore or a hand
  edit could plant such a name. The seam doc states the new behaviour; the brief does not.

## Attempted to refute; could not

- **The red→green evidence.** I re-ran both legs: 18 of 18 pass with the patch, and 15 of 18 fail on
  the base. In `gate-logs/C4-verify.log` all 15 failures are assertions about reads, statuses or answers,
  not compile errors. The three that stay green guard answers that must not change. The tests go through signed HTTP to the production `Gateway`, not a copy.
- **Exact answers.** I ran 3,600 random cases of names, prefix, delimiter, resume point and page size,
  with multi-byte delimiters, U+10FFFF and unlistable names. Each was asked for one page in v1 and walked to its end in v2. All
  matched the test's model, and the base matched it on the same cases, so the model is faithful.
- **Tokens.** 2,112 follow-up requests used tokens in the new and the old form, each under another random
  prefix and delimiter. None listed a consumed key again or lost one.
- **Weak tests.** `C5-mutants` is still pending, so I ran one narrow sweep of `container_listing.rs`: 34
  mutants, 20 caught, 14 unviable, none missed. Three hand-made mutants it does not generate were also
  caught: no window growth over small groups, no `yield_now`, and no skip of a listed group's raw names.
- **Refused reads.** By reading only, I found no refusal shape that `refuses_only`
  (`crates/core/src/metadata/stored_value.rs`) wrongly accepts. It now checks both lists, as the last
  round asked.

**Not checked:** real TiKV or FoundationDB latency. The 30 ms figure comes from a simulated delay, so how
often the first finding occurs in practice is unknown.

<!-- pdca:leaf-complete -->
