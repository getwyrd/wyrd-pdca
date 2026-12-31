# Build notes — issue 1328 / listing-page-reads-bounded (iteration 3)

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

I started from the previous attempt (`iteration-v2/`, which the brief's carry-forward names): its
patch, test, notes and the three review files that hold the findings. I also opened
`deferred-findings.json` while looking those up; nothing here was built for it. The design is kept.

## The findings, and what was done

| Finding | Fix |
|---|---|
| A damaged name such as `b/\xFFx` sorts past the group's cursor, so a page that had already listed `b/` answered `500` | The walk now remembers the group itself and passes over every name whose bytes start with it, before looking at anything under that name (`crates/server/src/container_listing.rs:73`). It holds within a window, across windows and after a resume. Groups are found on bytes (`:166`), so `a0` after `a/` is still listed. Test: `damage_in_a_group_that_is_dealt_with_fails_no_page` (test file `:843`), for six kinds of row, first pages and resumed ones. |
| An oversized record made the page read up to 999 records again | The refusal already carries the other rows. A new helper beside the existing ones, `metadata::stored_values_at` (`crates/core/src/metadata/stored_value.rs:188`), puts them back in place, and `read_inodes` (`crates/core/src/read.rs:84`) uses it. The recovery branch in the walk is gone. Tests: one in `read_inodes_together.rs`, one unit test, and the HTTP test now fails if any request asks for more records than it read entries. |
| One listing had no limit on its total time | A whole page, the bucket read included, has 60 seconds (`container_listing.rs:55`, `:59`). After that the answer is `500 InternalError`, logged with the bucket's name, never a short page. Test: `a_page_of_many_quick_reads_ends_at_its_time_bound` (`:945`), on a paused clock. |
| Prior art could not be checked from the review snapshot | Checked again, see below. |

## Decisions for the human at sign-off

1. **The 60-second limit is new behaviour, and the number is my choice.** It is above TiKV's own
   50-second limit on one call, so an unreachable store still reports its own error. It can turn a
   listing that succeeds today into a `500`: one that takes over a minute. A run of unlistable names
   too long to cross in that time also hides the keys after it, since a retry meets the same run; a
   client can get past it only with `start-after` or a narrower prefix. It is a constant, not a flag.
2. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
3. **An object whose name is not text still fails the page that would list it by that name.** Before,
   it was listed under a made-up name. This is narrower than in the last attempt: such a name no
   longer fails a page that lists only its group, steps over it as unpublished, or ends before it.
   No S3 request can write such a name.
4. **A page of common prefixes over groups of 8 or more keys makes about two store calls for each
   prefix, one after another**: by the window rule about 2,000 for a full page of 1,000. I did not
   change this and have not measured it on a networked store. The new time limit applies to it too,
   so at 30 ms a call such a page would reach 60 seconds. `NAMES_PER_ENTRY` (`:48`) is the knob.
5. **During a rolling upgrade, an older gateway refuses a new token that follows a common prefix**
   (`400`). Old tokens work on the new gateway (tested).

## The whole change

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266-300`, `:808` | `list_container` takes a `ListingRequest` and answers a `ListingPage`. Its doc says what a page reads, that its time is bounded, and when damage fails it. |
| `crates/server/src/lib.rs:1287-1301` *base* → `:1287` | The whole-bucket `scan` is gone. |
| `crates/server/src/container_listing.rs` (new) | The walk. The `deferred: #1244` marker is kept at the record read (`:228`). |
| `crates/gateway-s3/src/listing.rs:73`, `:323` *base* → `:79`, `:288`, `:302` | `compute_page` is gone; the wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:84` | `read_inodes` gives each id its own result. The listing is its only production caller. |
| `crates/core/src/metadata/paging.rs:32` | `checked_page` is public, so the walk cannot loop on a store page that goes backwards. |
| `crates/server/src/lib.rs`, one unit test | It lists a bucket, so it now runs on a tokio runtime with a timer, not on `pollster`. |
| `crates/dst/tests/listing.rs` | Listers walk in pages while the writers run (unchanged since the last attempt). |
| Docs | `05` (the point-reads passage and the seam), `06` (one clause), and two rows in `14-threat-model.md` for the time limit, which the security finding cited. |

## Prior art, by path

Checked on GitHub, read only and without a login. Merged: `git log` on the listing paths, and #1349,
which the brief names. Closed without merging: 31 pull requests, 28 of them dependency or CI bumps.
Of the other three, only #647 (segmented chunk maps) is code, and it touches `core/src/read.rs` and
`server/src/lib.rs` for another purpose. Open: 12; none touches the listing code. #1417 also edits
`server/src/lib.rs`, and several edit `05` or `06`, so expect small merge conflicts there.

## Alternatives ruled out

- **A cursor at the group with its last byte raised.** The cursor is exclusive and that byte string
  may be a real key (`a0` after `a/`), so the page would lose it. Reading that one key separately
  would add a store call for each group listed.
- **A longer run of 0xFF after the group.** A damaged name can always be longer.
- **Only checking the clock between windows.** A read that hangs would not be bounded by the page's
  limit. The timeout covers both; the walk yields between windows so that the
  timer is seen over an in-process store, whose reads never suspend.

## Refuting my own test

- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh` reverted everything but the test and ran
  it: 13 of 16 tests fail, for example `3000 keys, ?list-type=2&max-keys=10: read 3000 entries and
  3000 records, over 14`. The three that pass on the base are meant to: two hold answers to a model
  of the old rule, and one covers refused tokens, which did not change.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb.
  The only wrapper is the counting store, which forwards every call and, in one test, lets time pass.
- **(c) Fixture includes the fault? Yes.** The damaged rows, the unlistable runs, the lowered scan
  cap and the slow and hanging reads are all in the store that the request reads.

I also changed the fix by hand in eight ways and ran each through `run-verify.sh`. Every one turned
at least one test red: the group skipped by cursor only (the last attempt's bug), no yield, no time
limit, groups read through, windows that do not grow, a resumed group not widened, one
cut to its first byte, and a made-up name. I did not run `cargo mutants`; Check's C5 row does.

## Gates

`engine/xtask.sh ci` on the final tree: all checks passed, the madsim DST tier included.
`crates/server/tests/s3_list_objects.rs` is unchanged and passes. No dependency was added.
`run-verify.sh` ran against a scratch clone at `7ad0390`, because my sandbox cannot write
`../wyrd-verify`.
