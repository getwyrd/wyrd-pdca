# Adversarial review: issue 1328

**Not refuted on answers.** I found no input where one unchanged walk loses, repeats or misorders a key. The cost claim has a gap: a `delimiter` page over 1,000 directories of 10 keys makes about 180 times as many store calls as before. Three findings follow, two of them for the human.

## Findings

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):

  | keys per directory | base: calls (rows) | patch: calls (rows) |
  |---|---|---|
  | 2 | 3 (2,000) | 27 (1,996) |
  | 7 | 8 (7,000) | 105 (6,845) |
  | 8 | 9 (8,000) | **2,001** (7,979) |
  | 10 | 11 (10,000) | **2,001** (7,979) |
  | 100 | 101 (100,000) | 2,001 (7,979) |

  At 10 keys per directory the patch saves 20% of the rows for about 180 times the calls. Each call on TiKV or FoundationDB is its own transaction, so at an assumed 1 ms per call the page takes 2 s where the base's calls take about 11 ms. This is the request `aws s3 ls` sends. The brief bounds rows and never mentions calls, so the patch meets criterion (c) as written. The module doc discusses round trips only for unlistable runs (`:27-28`), and the seam doc does not mention this cost. Decide whether 8 rows per prefix is the right trade, or whether windows should grow over mid-sized groups at a looser literal bound.

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:116`: **no test covers the rule that grows windows over small groups.** I replaced `(found * per_entry)` with plain `per_entry`. All of `listing_page_reads_are_bounded`, `listing_reads_inodes_together` and `s3_list_objects` still passed (11, 5 and 24 tests). That rule is all that keeps small directories at 27 to 105 calls. The new test counts calls, but asserts on them only for the unlistable run (`crates/server/tests/listing_page_reads_are_bounded.rs:401`). Add a call bound to a `delimiter` page over small groups. `cargo mutants` does not generate this mutant, so the pending C5 row will not show it.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.

## Open findings from the T4 gate (already blocking, not raised again)

- `crates/gateway-s3/src/listing.rs:113`, token reuse: **confirmed, but narrow.** With keys `c/1`, `c/\u{10FFFF}z` and `d`, I took the token from a `delimiter=/&max-keys=1` page and resumed without the delimiter. The patch lists `c/\u{10FFFF}z` again; the base answers only `d`. Resuming with the delimiter unchanged is correct on both. It needs a client that changes `delimiter` mid-walk and a key with U+10FFFF straight after the group. Repeating that character out to the 1,024-byte key limit would put the token past every key an object PUT accepts.
- `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `content-length` check: **confirmed.** It is a substring match, so `content-length: 100` satisfies a 10-byte body. Parse the header value and compare it.
- `crates/server/tests/listing_page_reads_are_bounded.rs:202`, dropped server handle: **no practical effect.** Each `#[tokio::test]` has its own runtime, which drops the task when the test ends. The peer rig the brief names does the same (`crates/server/tests/s3_list_objects.rs:96`).

## Minor note, not an item

- `crates/server/src/container_listing.rs:175-187`: when the store refuses an oversized record, `fault` still holds that read's other records while the names before it are read again. That one path can hold nearly two windows, against the seam doc's "one window at most". Found by reading, not measured.

## Tried and could not refute

- **Red→green evidence.** I re-ran the green leg in a scratch clone: 11 of 11 pass. For the red leg I read the frozen log: 10 of 11 fail with the production code reverted. All 10 are assertion failures in the test file, not compile errors. The tests use HTTP over the production gateway. The one that stays green is the answers-unchanged guard, as the brief expects.
- **Resume rule.** The new cursor rule gives the same answers as the old "group sorts after the resume point" rule, including multi-byte separators and resume points inside or naming a group.
- **Endless walk.** Every window either advances the position or ends the page. `checked_page` refuses an empty page that carries a cursor.
- **Resume points outside the prefix.** All three stores use the shared `page_start` rule (`crates/traits/src/lib.rs:649`), so no inverted range reaches TiKV or FoundationDB.
- **Very long client resume points on FoundationDB.** Comments in the custodian say a backend would refuse an oversized cursor. FoundationDB's 7.3 client source shortens an oversized range bound instead of failing, so I dropped this. I did not test it on a cluster.
- **Mutants.** A narrow sweep of 13 mutants on the window, cursor and damage lines of `container_listing.rs` left no survivors: 12 were caught and 1 timed out.
- **Seeded race.** `crates/dst/tests/listing.rs` passes in the C4 log and asserts that writes land between pages. It never uses a separator, so skipping a group under concurrent writes has no seeded coverage. The brief did not ask for it.

<!-- pdca:leaf-complete -->
