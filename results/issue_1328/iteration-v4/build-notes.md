# Build notes — issue 1328 / listing-page-reads-bounded (iteration 4)

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

I started from the previous attempt (`iteration-v3/`, which the brief's carry-forward names): its
patch, test and notes, and its adversary, check and code reviews. I also read
`deferred-findings.json`; nothing here was built for the items it holds for the human. The design is
kept. Only what is listed next has changed since that attempt.

## The findings, and what was done

| Finding | Fix |
|---|---|
| A page that finished after 60 seconds was still answered | `within_bound` takes one monotonic deadline and checks it before it accepts a page (`crates/server/src/container_listing.rs:73`, `:90`). A page settled at 60 seconds or later is `500 InternalError`. A late *failure* keeps its own message. Test: `a_page_settled_at_its_time_bound_or_later_is_an_error` (test file `:1023`), with a last read that holds the thread: 57 s answers, 60 s and 63 s fail. |
| A `delimiter` page over groups of 8 or more keys made about 2,000 store calls | A page may now read 32 names for each prefix, not 8 (`:62`), and the next window is sized from what the last one found (`:178`). Calls are in the table below. Test: `a_page_of_common_prefixes_takes_few_calls` (`:636`), groups of 1, 2, 7, 8, 20, 31, 32 and 100 keys. |
| One hand-made fault passed every test (the walk not moving on inside a group it skips) | The test client now fails any request that reads an entry twice (`:292`), and the damaged run in `damage_in_a_group_that_is_dealt_with_fails_no_page` is longer than a window. |
| The cost of a page of large groups was in no doc | It is in the module doc, in `05` and in the time-limit row of `14`. |
| Prior art cannot be checked from the review snapshot | Checked again, see below. |

Calls for one page of 1,000 common prefixes, counted by the test's store:

| Keys per group | Last attempt | Now | Names read now |
|---|---|---|---|
| 7 | 106 (from the review) | 20 | 6,991 |
| 8 | 2,002 | 22 | 8,008 |
| 20 | 2,002 (from the review) | 50 | 19,952 |
| 31 | not measured | 92 | 30,236 |
| 32 and 100 | not measured | 2,002 | 32,032 |

## Decisions for the human at sign-off

1. **A page of 1,000 large groups can still fail on a slow store.** From 32 keys a group, each prefix
   costs two calls, one after another, so the page reaches the 60-second limit at about 30 ms a call.
   The old code answered such a page, so this is an exception to "every listing that succeeds today
   answers the same". A client gets through with a smaller `max-keys`. A larger number at `:62` moves
   the jump to larger groups, and each large group then costs that many more reads.
   - *An option I did not build:* once half the time is gone, end the page at the next published name.
     `IsTruncated` stays exact, since that name is what follows. It is about three lines at the
     `page.entries.len() == request.limit` check, but it returns fewer keys than `max-keys` where
     today's answer is full.
2. **The 60-second limit is new behaviour, and the number is a choice.** It is above TiKV's own
   50-second limit on one call. A run of unlistable names too long to cross in that time hides the
   keys after it, except from a `start-after` or a prefix beyond it.
3. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
4. **An object whose name is not text fails the page that would list it by that name.** Before, it was
   listed under a made-up name. No S3 request can write such a name.
5. **Large groups cost more reads than in the last attempt:** 32 names and records a prefix, not 8.

## The whole change

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266`, `:296`, `:808` | `list_container` takes a `ListingRequest` and answers a `ListingPage`. Its doc says what a page reads, that its time is bounded, and when damage fails it. |
| `crates/server/src/lib.rs:1287-1301` *base* → `:1292` | The whole-bucket `scan` is gone. |
| `crates/server/src/container_listing.rs` (new) | The walk. The `deferred: #1244` marker is kept at the record read (`:257`). |
| `crates/gateway-s3/src/listing.rs:73` *base* → `:69`, `:288`, `:302` | `compute_page` is gone; the wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:84`, `crates/core/src/metadata/stored_value.rs:188` | `read_inodes` gives each id its own result, from one read. The listing is its only production caller. |
| `crates/core/src/metadata/paging.rs:32` | `checked_page` is public, so the walk cannot loop on a store page that goes backwards. |
| `crates/server/src/lib.rs`, one unit test | It lists a bucket, so it runs on a tokio runtime with a timer, not on `pollster`. |
| `crates/dst/tests/listing.rs` | Listers walk in pages while the writers run. |
| Docs | `05` (the point-reads passage and the seam), `06` (one clause), two rows in `14-threat-model.md`. |

## Prior art, by path

Checked on GitHub, read only and without a login. Merged: `git log` on the listing paths, and #1349,
which the brief names. Closed without merging: 30 pull requests; 27 are dependency or CI bumps. Of
the other three only #647 (segmented chunk maps) is code; it touches `core/src/read.rs`,
`core/src/metadata.rs` and `server/src/lib.rs` for another purpose. Open: 12. I compared each one's
files with this patch's: #1417 also edits `server/src/lib.rs`, four edit `core/src/metadata.rs`, and
several edit `05`, `06` or `14`. None touches the listing code, so expect small merge conflicts only.

## Refuting my own test

- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh` reverted everything but the test and ran
  it: 15 of 18 fail. The three that pass on the base are meant to: two hold answers to a model of the
  old rule, and one covers refused tokens, which did not change. The two new findings were also red
  against the last attempt's code: `groups of 8: 2002 calls, over 120`, and `200` where `500` is due.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb.
  The only wrapper is the counting store, which forwards every call and, in two tests, lets time pass.
- **(c) Fixture includes the fault? Yes.** The large and small groups, the late last read, the damaged
  rows, the unlistable runs and the lowered scan cap are all in the store that the request reads.

I also broke the fix by hand in 11 ways and ran each through `run-verify.sh`; every one turned at least
one test red. They include both defects of the last attempt and the fault that passed its tests. Not
covered by a test: that a late failure keeps its own message, which shows only in the log. I did not
run `cargo mutants`; Check's C5 row does.

## Gates

`engine/xtask.sh ci` on the final tree: all checks passed, the madsim DST tier included. The
`host-tikv` clippy commands pass. `gitleaks`, the commit hook's scanner, finds nothing in the changed
files. `crates/server/tests/s3_list_objects.rs` is unchanged and passes. No dependency was added.
`run-verify.sh` ran against a scratch clone at `7ad0390`, because my sandbox cannot write
`../wyrd-verify`.
