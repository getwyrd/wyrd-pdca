# Build notes: issue 1328 / listing-page-reads-bounded (iteration 6)

Lines marked *base* are on the target branch as given (`7ad0390`). Other lines are in the patched
tree.

I started from the previous attempt (`iteration-v5/`, which the brief's carry-forward names): its
patch, test, notes and reviews. It passed every gating check, and the one finding that sent it back
was about prior art, not code. The design is kept. The items in `deferred-findings.json` are for the
human, and nothing was built for them.

## What changed since iteration 5

| Finding | What was done |
|---|---|
| T4: prior art by path cannot be checked from the review snapshot | Checked on GitHub and in the local history, path by path (next section). No code change can close this row. |
| Adversary, low severity: a `delimiter` page over sparsely published names takes some 3,000 calls (67 on the base), and the module doc's "two kinds of page take many" left it out | Fixed, not just documented. The window limit counted only the entries found, so stepping over unlistable names shrank the window again. It now adds two names for each one stepped over (`crates/server/src/container_listing.rs:143`, `:153`, `:185`). With one name in 65 published, a page of 100 took 308 calls and now takes at most 40. A second test shows this does not make the page read large groups through. |
| C5: the mutation result was never seen | Run here (see Gates). It found four survivors in `crates/gateway-s3/src/listing.rs`, because that crate's listing tests live in `wyrd-server`. A new unit test in the crate catches all four (`crates/gateway-s3/src/tests/responses.rs:871`). |

Two sentences were made exact to match: in the seam's doc (`crates/gateway-core/src/lib.rs:787`) and in
`05-building-block-view.md:297`.

## Prior art, by path

GitHub was read without a login on 2026-12-31. Merged history is from `git log` on the base.

- **Merged:** the only earlier work on this issue is `dd7693c` (#1349), which the brief names. The other
  commits that touch the listing seam or its S3 code are the original listing work (#507), refactors and
  bucket features.
- **Closed without merging:** 31 pull requests, 28 of them dependency or CI bumps. #400 and #336 are docs
  and touch none of these files. #647 (segmented chunk maps) touches `crates/server/src/lib.rs` and
  `crates/core/src/read.rs`, but its only paging change there is a `scan_page` test double.
- **Open:** 12, two of them dependency bumps. I compared the file lists of the other ten. None changes the
  listing code:

| Open PR | Files shared with this patch |
|---|---|
| #1417 (brief 1288) | `core/src/metadata.rs`, `server/src/lib.rs` (two hunks near lines 375 and 477, not the listing), docs 05, 06, 14 |
| #1416, #1414 | `core/src/metadata.rs`, docs 05, 06, 14 |
| #1409 | `core/src/metadata.rs`, docs 05, 06 |
| #1415, #1413, #1408 | doc 05 |
| #1411 | doc 06 |
| #1412, #1410 | none |

`git log` shows briefs 1288, 1274, 1181, 1173 and 1180 already merged into this base.

## Decisions for the human at sign-off

None of these is new in this round.

1. **A page of 1,000 large groups can fail on a slow store.** From 32 keys a group, each prefix costs two
   calls, one after the other. At about 30 ms a call the page reaches the 60-second limit and answers
   `500`, where the base answered in about a second. A smaller `max-keys` gets through. There is an exact
   alternative: at the limit, return the entries found except the last, with `IsTruncated` true. The
   dropped entry proves that more follows. In the walk's loop that is about five lines, with the
   deadline passed in:

   ```rust
   if Instant::now() >= deadline && page.entries.len() > 1 {
       page.entries.pop();
       page.more = true;
       return Ok(page);
   }
   ```

   It also needs the seam's "never a short page" rule, two docs and the time-bound tests changed. I did
   not build it: rounds 2 and 3 asked for an error at the limit, and this item is held for you.
2. **The 60-second limit is new behaviour, and the number is a choice.** It is above TiKV's own 50-second
   limit on one call. A run of unlistable names too long to cross in that time hides the keys after it,
   except from a `start-after` or a prefix beyond it.
3. **A damaged entry or record no longer fails every listing of its bucket** (decided in the brief).
4. **An object whose name is not text fails the page that would list it by that name.** Before, it was
   listed under a made-up name. No S3 request can write such a name.
5. **A gateway from before this change refuses the new token after a common prefix** (`400`). Tokens
   issued before the change are still accepted. It matters while two versions run side by side, or after
   a rollback.

## The whole change

| Where | Change |
|---|---|
| `crates/gateway-core/src/lib.rs:746` *base* → `:266`, `:282`, `:296`, `:808` | `list_container` takes a `ListingRequest` and answers a `ListingPage`. Its doc says what a page reads, that its time is bounded, and when damage fails it. |
| `crates/server/src/lib.rs:1287-1301` *base* → `:1287` | The whole-bucket `scan` is gone. |
| `crates/server/src/container_listing.rs` (new) | The walk (`:101`) and its time limit (`:75`). The `deferred: #1244` marker is kept at the record read (`:261`). |
| `crates/gateway-s3/src/listing.rs:73` *base* → `:79`, `:288`, `:302` | `compute_page` is gone. The wire maps its parameters onto the request and renders the page. |
| `crates/core/src/read.rs:77` *base* → `:84`, `crates/core/src/metadata/stored_value.rs:190` | `read_inodes` gives each id its own result, from one read. |
| `crates/core/src/metadata/paging.rs:32` | `checked_page` is public, so the walk cannot loop on a store page that goes backwards. |
| `crates/dst/tests/listing.rs` | Listers walk in pages while the writers run. |
| Docs | `05` (the point-reads passage and the seam), `06` (one clause), two rows in `14-threat-model.md`. |

## Refuting my own test

- **(a) Genuine red? Yes.** `engine/scripts/run-verify.sh` reverted everything but the test and ran it:
  17 of 20 fail, and all 20 pass with the fix. A page that may read 14 names read 3,000 entries and 3,000
  records. The three that pass on the base are meant to: two hold answers to a model of the old rule, and
  one covers refused tokens. I also ran it with last round's production code as the base: only the new
  sparse-names test fails there (308 calls). The other new test passes there and guards the new rule.
- **(b) Production path? Yes.** Signed HTTP to the real `S3Gateway` over the real `Gateway` and redb. The
  only wrapper is the counting store, which forwards every call and, in two tests, lets time pass. The new
  unit test in `gateway-s3` runs the real router over that crate's existing test double, since what it
  checks is the request the wire makes.
- **(c) Fixture includes the fault? Yes.** The large and small groups, the sparse names, the late last
  read, the damaged rows, the unlistable runs and the lowered scan cap are all in the store that the
  request reads.

## Gates

- `engine/xtask.sh ci` on the final tree: all checks passed, the seeded listing race included.
- `run-verify.sh` on the final patch: pass. It ran in a scratch clone at `7ad0390`, because my sandbox
  cannot write `../wyrd-verify`.
- Both `host-tikv` clippy commands: clean, run before the last change, which only touched `gateway-s3`
  tests.
- `scripts/mutants-in-diff`: 66 mutants, 55 caught, 7 did not compile, 4 missed. After the new unit test
  the `gateway-s3` part was run again: 11 mutants, 9 caught, 2 did not compile, none missed. The first run
  took 28 minutes with three jobs, so Check's C5 row may stop at its 30-minute budget and report PARTIAL.
- `gitleaks`, the commit hook's scanner, finds nothing in the changed files.
- `crates/server/tests/s3_list_objects.rs` is unchanged and passes. No dependency was added.

Not covered by a test: that a late *failure* keeps its own message, which shows only in the log.
