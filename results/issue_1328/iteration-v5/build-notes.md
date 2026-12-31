# Build notes — issue 1328 / listing-page-reads-bounded (iteration 5)

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

I started from the previous attempt (`iteration-v4/`, which the brief's carry-forward names): its
patch, test, notes and reviews. I also read `deferred-findings.json`; nothing here was built for the
items it holds for the human. The design is kept. Only the next table has changed since that attempt.

## The findings, and what was done

| Finding | Fix |
|---|---|
| A refused `get_many` was checked only for the refused keys it names, so a foreign key among the rows it *read* was dropped and the key asked for was answered as absent (the blocking T4 finding, also in C5) | `refuses_only` (`crates/core/src/metadata/stored_value.rs:213`, used at `:199`) checks both lists. It also refuses two other replies the `get_many` contract rules out, which could lose or change a record in the same way: a key named twice, and a cursor, which would mean the read is partial. Each is now the store's own error, unchanged. Test: `a_refused_read_of_several_keys_answers_each_of_them` (`:430`), with six new bad refusals, the one from the reviews among them. |
| No test held the look-ahead in the first window (P3, not blocking) | The ten-key and 1,000-key pages now have a call bound: two calls a window (`crates/server/tests/listing_page_reads_are_bounded.rs:541`). |
| Prior art cannot be checked from the review snapshot | Checked again on GitHub, see below. |

None of the three production stores can send the bad refusals: they build theirs with one shared helper. So this
closes a gap in what the new function promises, not a fault seen in a listing.

## Decisions for the human at sign-off

None of these is new in this round.

1. **A page of 1,000 large groups can fail on a slow store.** From 32 keys a group, each prefix costs
   two calls, one after another, so the page reaches the 60-second limit at about 30 ms a call. The
   old code answered such a page, so this is an exception to "every listing that succeeds today
   answers the same". A client gets through with a smaller `max-keys`. Raising
   `NAMES_PER_ENTRY` (`crates/server/src/container_listing.rs:62`) moves the jump to larger groups,
   and each large group then costs that many more reads.
2. **The 60-second limit is new behaviour, and the number is a choice.** It is above TiKV's own
   50-second limit on one call. A run of unlistable names too long to cross in that time hides the
   keys after it, except from a `start-after` or a prefix beyond it.
3. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
4. **An object whose name is not text fails the page that would list it by that name.** Before, it was
   listed under a made-up name. No S3 request can write such a name.
5. **A gateway from before this change refuses the new token after a common prefix** (`400`). The other
   way round works: tokens issued before the change are still accepted. It matters only while two
   versions run side by side, or after a rollback.

## The whole change

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266`, `:282`, `:296`, `:808` | `list_container` takes a `ListingRequest` and answers a `ListingPage`. Its doc says what a page reads, that its time is bounded, and when damage fails it. |
| `crates/server/src/lib.rs:1287-1301` *base* → `:1287` | The whole-bucket `scan` is gone. |
| `crates/server/src/container_listing.rs` (new) | The walk (`:99`) and its time limit (`:73`). The `deferred: #1244` marker is kept at the record read (`:257`). |
| `crates/gateway-s3/src/listing.rs:73` *base* → `:69`, `:288`, `:302` | `compute_page` is gone; the wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:84`, `crates/core/src/metadata/stored_value.rs:190` | `read_inodes` gives each id its own result, from one read. The listing is its only production caller. |
| `crates/core/src/metadata/paging.rs:32` | `checked_page` is public, so the walk cannot loop on a store page that goes backwards. |
| `crates/server/src/lib.rs:2211`, one unit test | It lists a bucket, so it runs on a tokio runtime with a timer, not on `pollster`. |
| `crates/dst/tests/listing.rs` | Listers walk in pages while the writers run. |
| Docs | `05` (the point-reads passage and the seam), `06` (one clause), two rows in `14-threat-model.md`. |

## Prior art, by path

Checked on GitHub, read only and without a login.

- **Merged:** the history of the listing paths shows one earlier slice of this issue, #1349, which the
  brief names.
- **Closed without merging:** 31 pull requests. All but three are dependency or CI bumps. Of the
  three, only #647 (segmented chunk maps) is code, and it is not about listings.
- **Open:** the two about listings, #1413 and #1408, change `crates/validate` and
  `05-building-block-view.md`. Expect at most a small conflict in that document. I did not compare
  the other open pull requests again; the last round did and found no overlap in the listing code.

## Refuting my own test

- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh` reverted everything but the test and ran
  it: 15 of 18 fail, all 18 pass with the fix. For example, a page that should read at most 5 names
  read 3,000 entries and 3,000 records. The three that pass on the base are meant to: two hold answers
  to a model of the old rule, and one covers refused tokens, which did not change.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb.
  The only wrapper is the counting store, which forwards every call and, in two tests, lets time pass.
  The refusal check is the exception: it is a unit test of the production function over a store that
  answers badly, since no real store does.
- **(c) Fixture includes the fault? Yes.** The large and small groups, the late last read, the damaged
  rows, the unlistable runs and the lowered scan cap are all in the store that the request reads.

I broke this round's changes by hand in five ways: the last attempt's check, no check of the refused
keys, no check for a repeated key, no check for a cursor, and no look-ahead. Each turned a test red.
The last attempt's 11 such changes were not run again, as that code is the same. I did not run
`cargo mutants`; Check's C5 row does. Still not covered by a test: that a late *failure* keeps its own
message, which shows only in the log.

## Gates

`engine/xtask.sh ci` on the final tree: all checks passed, the seeded listing race included. Both
`host-tikv` clippy commands pass. `gitleaks`, the commit hook's scanner, finds nothing in the changed
files. `crates/server/tests/s3_list_objects.rs` is unchanged and passes. No dependency was added.
`run-verify.sh` ran against a scratch clone at `7ad0390`, because my sandbox cannot write
`../wyrd-verify`.
