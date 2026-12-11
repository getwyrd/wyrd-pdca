# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 6

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (new files added with
  `git add -N`): 21 files, 3,041 lines. It applies to `main` only once #668 is on it
  (`Depends on: 668`).

## What this iteration changes

I applied iteration 5's patch (`iteration-v5/patch.diff`, clean on `f3bca21`) and fixed the
round-5 carry-forward. Compared file by file with v5's patch (ignoring `index` lines), 17 of 21
files are identical. Four changed:

| File | Change |
|---|---|
| `crates/gateway-s3/src/multipart_listing.rs` | `<Initiated>` rendered from the stored time alone (`:343-346`); the clock read and the `Date` header are gone (`:350`); the `use crate::dates::…` line is gone; doc comment rewritten (`:280-297`) |
| `crates/server/src/multipart.rs` | two doc sentences in *One clock* (`:92-94`); no code line moved |
| `docs/design/architecture/06-runtime-view.md` | two sentences added to the ListMultipartUploads paragraph (`:100`) |
| `crates/server/tests/s3_multipart_uploads_listing.rs` | one new test (`:1161`), helpers that can see a missing `<Initiated>` |

### The finding (C5 + T4 + adversary, one defect): `<Initiated>` moved with the gateway's clock

v5 rendered `<Initiated>` as `shown_modified(Some(upload.initiated), now_secs)`, which is
`min(stored, the response's clock)` (`crates/gateway-s3/src/dates.rs:94-96`). That helper is the
rule for `Last-Modified` (RFC 9110 §8.8.2.1: never later than `Date`). On an upload stamped ahead
of the answering gateway's clock it showed "now", so the same unchanged upload showed a later
creation time on each listing. The seam says `initiated` is when the upload was created
(`crates/gateway-core/src/lib.rs:612`).

Fix (`crates/gateway-s3/src/multipart_listing.rs:343-346`):

```rust
// The stored creation time, never capped at a clock read here (doc above).
if let Some(initiated) = iso8601(upload.initiated) {
    xml.push_str(&format!("<Initiated>{initiated}</Initiated>"));
}
```

This is what the carry-forward asked for: "Render the validated wall-clock initiation timestamp
directly with `iso8601`; add a future-stamped wall-clock session case asserting the stored time
survives rendering."

Three things follow from it:

1. **The listing reads no clock any more.** v5 read `epoch_secs_now()` once for the cap and set
   the response's `Date` header from the same reading, so the two could not disagree. With no cap
   there is nothing for a `Date` to agree with, so both are removed and the `Date` header is the
   server's own (hyper writes it, as for every response that sets none). The reviewer's second
   point was that no test covered the cap or the `Date` header ("if the cap stays, that `Date` ≥
   `<Initiated>`"). The cap does not stay, so those lines no longer exist; there is nothing left
   to cover.
2. **A stored time past year 9999 has no ISO-8601 form** (`iso8601` returns `None`,
   `crates/gateway-s3/src/listing.rs:32-46`). v5's cap hid this case by showing "now". Now the
   upload is still listed, by key and upload id, with `<Initiated>` left out. This follows the
   rubric line "absent timestamps … are omitted from responses, never fabricated … or emitted
   unvalidated against their grammar", and it is what `iso8601`'s own doc tells a caller to do.
   **A product call you may want to make differently:** the other choice is to fail the bucket's
   listing with `500`, as a foreign-clock upload does (round 4). I chose omission because such a
   stamp *is* a wall-clock reading (a badly wrong one), the upload can still be named and aborted
   by a client that lists it, and one absurd record should not block a bucket's listing. Switching
   is a 3-line change at `:344` (return an error in place of the `if let`), and the new test's
   `beyond` assertions (`:1241-1246`, and its place in the expected list at `:1198`) would become
   a `500` expectation.
3. **Clock rule (ADR-0009).** The session's creation stamp is one reading of the wall clock, made
   by Create. The composition root hands it on only when the record names the wall clock
   (round 4). The front door now shows it as stored and compares it with nothing. So one clock
   owns the value from stamp to wire, and no second clock is mixed in.

Docs now say this: the response doc (`multipart_listing.rs:280-297`), the module's *One clock*
section (`crates/server/src/multipart.rs:92-94`) and the runtime view
(`docs/design/architecture/06-runtime-view.md:100`: "shown as stored, cut to whole seconds, and
is not capped at the answering gateway's clock as an object's modification time is (#768) … A
time past year 9999 … is left out of its entry, and the upload is still listed").

### The test

`crates/server/tests/s3_multipart_uploads_listing.rs` (the bundle's copy is byte-equal to the
worktree's), 10 tests (was 9).

New test `an_upload_stamped_ahead_of_the_clock_shows_its_stored_time_in_every_listing` (`:1161`).
It opens five uploads through the real CreateMultipartUpload and restamps four of them with
`restamp` (`:167`) under the wall clock's name:

| Upload | Planted creation time | Expected `<Initiated>` |
|---|---|---|
| `hour-ahead` | the test's clock reading + 1 hour | that time, to the second (`:1223-1228`) |
| `year-2100` | `4_102_444_800_123` ms | `2100-01-01T00:00:00.000Z` (`:1229-1234`) |
| `last` | `253_402_300_799_999` ms, the last one ISO-8601 can name | `9999-12-31T23:59:59.000Z` (`:1235-1240`) |
| `beyond` | one millisecond later (year 10000) | listed, no `<Initiated>` (`:1241-1246`) |
| `as-created` | untouched, as Create stamped it | its stored time (`:1248-1249`) |

It also checks:

- the planted times really are ahead of the clock, before and after the listing is answered
  (`:1173-1178`, `:1206-1212`);
- all five uploads are listed, in key order (`:1194-1205`);
- a second listing, sent 1.1 s later so the gateway answers it in a later second, shows exactly
  the same `(upload id, Initiated)` list (`:1254-1262`). This is the reviewer's observation
  turned around: under v5 the capped values moved forward by a second here;
- paging two at a time gives the same uploads on 3 pages, and `page_through` checks every page's
  times against the store (`:1264-1265`);
- no listing sent a commit (`:1266`).

Helper changes, so that a missing `<Initiated>` is a value the test can assert and not a panic:

- `initiated_of` (`:518`) now returns `Option<String>` per upload. `upload_entries` (`:494`) and
  `upload_field` (`:503`) replace `upload_fields`; `uploads_of` (`:509`) still requires a key and
  an upload id on every `<Upload>`.
- `shown_created` (`:533`) is the expected `<Initiated>` for a stored time: the ISO-8601 second,
  or `None` past `LAST_ISO8601_MILLIS` (`:79`).
- `expect_initiated_as_created` (`:390`) compares against `shown_created`. It still runs on every
  `listed()` call and every page `page_through` reads, so every listing in the file is checked
  for "the stored time and no other".
- `wall_millis_now` (`:539`) is the test's own clock reading, with the same "wall-clock exempt
  (test crate)" note and `#[allow(clippy::disallowed_methods)]` the file's `send` already uses.

The 1.1 s sleep is real time (`tokio::time::sleep`); the gateway is a real server on loopback, so
there is no virtual clock to advance. It makes the whole file take about 1.2 s.

### Mutants, run one at a time against the test file, then restored

Each was a scripted edit to `crates/gateway-s3/src/multipart_listing.rs`. The file was restored
after the batch and its SHA-256 compared with the original ("restored byte-equal: True"). Line
numbers below are from that run; one comment line was added to the test afterwards, so `:1222`
and `:1240` are `:1223` and `:1241` in the final file. `:400` and `:1194` did not move.

| # | Mutant | Result |
|---|---|---|
| M1 | cap at the response clock again (v5's code) | red at `:1222`: `left: Some("2026-12-11T16:14:31.000Z")` (now), `right: Some("2026-12-11T17:14:31.000Z")` (stored). 9 passed, 1 failed |
| M2 | empty `<Initiated></Initiated>` when there is no rendering | red at `:1240`: `left: Some("")`, `right: None` |
| M3 | leave the upload out when there is no rendering | red at `:1194`: `beyond` missing from the listed set |
| M4 | never show `<Initiated>` | red in 7 tests: `left: None`, `right: Some(…)` at `:400` (`expect_initiated_as_created`) and `:1222` |
| M5 | show "now" when there is no rendering | red at `:1240`: `left: Some("2026-12-11T16:14:36.000Z")`, `right: None` |

M1 is exactly the code this round was sent back for, and only the new test catches it: the other
nine tests pass under it. That is the gap the reviewer named.

Mutants from rounds 3 to 5 (the `<Initiated>` value at the composition root, the sort keys, the
clock-source check) were not rerun. Those lines are unchanged and their tests are green.

## Red → green (the named test)

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `10 passed; 0 failed`.
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the split
  C4-verify makes), then the same command. The file **compiled** on the base and ran
  `0 passed; 10 failed`, every failure an assertion. Nine fail at `:439` (`Reply::expect`) with
  `left: (501, Some("NotImplemented"))` against `right: (200, None)` (eight tests) or `right:
  (503, Some("ServiceUnavailable"))` (E's undeclared half). Leg D fails at `:452`
  (`expect_message_naming`): its first `501` matches, but the base's message names `uploads`, not
  `` `delimiter` ``.
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched.
- `./engine/scripts/run-verify.sh --classify results/issue_1193/patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; `CRATE crates/gateway-s3`,
  `crates/server`, `crates/validate`.

The project has no single-test subcommand (`cargo xtask` offers `ci`, `dst`, `integration`, …;
`engine/xtask.sh` only forwards to it). So I ran the `cargo test` command `run-verify.sh` runs
(`engine/scripts/run-verify.sh:441`), bounded with `timeout 1500`. I did not run `run-verify.sh`
itself: it resets the lane's shared verify worktree and branch that Check's C4-verify uses. The
full gate did go through the project's runner (below).

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted the file builds and all 10 tests fail by
  assertion (above). On the base the new test fails at its first listing (`501`; the base serves
  no listing at all), so the base alone does not show that the new assertions bind. The mutants
  do: with everything else in place, M1 to M5 each turn the new test red, and M1 is the v5 code.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parse, paging and XML rendering
  (`list_uploads_response`, `crates/gateway-s3/src/multipart_listing.rs:298`), and the composition
  root's `list_uploads` (`crates/server/src/multipart.rs:202`). The only double is the metadata
  backend, `RedbMetadataStore::in_memory`, behind a forwarding `Shared` that counts commits and
  reverses scan order (an order the trait allows). The expected times are computed by the test
  from SigV4's date formatter (`iso8601_seconds`, `:553`) and from literals, not by the
  production `iso8601`.
- **(c) Fixture includes the fault?** Yes. The fault is a session whose wall-clock creation stamp
  is ahead of the answering gateway's clock. The fixture plants four of them as canonical bytes
  `decode_session_record` accepts (`restamp` asserts that), from one hour ahead to past year
  9999, and the test asserts that the nearest one is still ahead of the clock after the listing
  was answered. An upload stamped normally sits beside them, so "shown as stored" is checked for
  both kinds. The faults from rounds 1 to 5 stay: Completed and Aborting sessions, a second
  bucket with a session on the same key, undecodable records, a session under a non-root parent,
  page breaks inside one key's uploads, the U+0001 key, repeated empty delimiters, echoed
  markers, a backdated session, a reversed scan, foreign-clock sessions in every state, and a
  gateway with the reaper variable unset.

## Open review finding that is not build work: order within one key

`review-batch.md` (round 5) lists a second finding, at `multipart_listing.rs:294`: uploads on
the same key are paged in upload-id order, and S3 orders them by initiation time. The
carry-forward does not name it as build work, and v5's notes already listed it as deferred. I
left it unchanged. What you need to decide it:

- The order is the seam's contract, on the base and not in this patch: "sorted by key, then
  upload id" (`crates/gateway-core/src/lib.rs:682`, `:835`). The brief puts the trait out of
  scope.
- S3 documents both halves: uploads of one key come in initiation-time order, **and**
  `upload-id-marker` resumes at ids "lexicographically greater than" the marker. With ids that
  are random (ours are), those two rules cannot both hold across a page break inside one key.
  This listing keeps the resume rule, because the brief's invariant is "resume without loss or
  repetition".
- Changing only the sort (to key, then `initiated`, then id) would lose or repeat uploads across
  such a page break, because `wants` (`multipart_listing.rs:239`) resumes by comparing ids. A
  correct change needs the resume point to be the marker upload's `(initiated, id)` pair, looked
  up in the listed set, plus a rule for a marker that names no listed upload. That is a design
  choice, and it changes the seam's documented order.
- The T4 batch gate blocks while a finding in `review-batch.md` is neither fixed nor recorded in
  `review-rejected.md`. I did not write that file: rejecting a finding is your decision. If you
  reject it, the line format the gate asks for would be:
  `crates/gateway-s3/src/multipart_listing.rs:303 | BUG | ordered by initiation time | the seam's
  contract orders one key's uploads by upload id (gateway-core lib.rs:682, :835), which is what
  the key-marker / upload-id-marker pair resumes by; ordering by initiation time is a seam change
  outside #1193's scope`. (`:303` is where the `page(…)` call sits in this patch; it was `:294`
  in v5.)

## Gate status and a harness note

- `C4-diff-cov` has failed every round with "patch.diff does not apply on origin/main". That is
  not a patch defect: this patch needs #668 (PR #1187, open), and that row does not get the
  stacked base (`run-diff-cov.sh` takes `origin/main`). C4-verify, which does get the stacked
  base, passed every round. The row will keep failing this way until #668 merges or the row gets
  the stacked base. This is a harness/config question for the human, not build work.
- No external dependency was missing: `typos` and the docs renderer ran inside the full gate.
- Full gate result is at the end of this file.

## Deferred findings (not build work)

`deferred-findings.json` holds items for the human; I did not open it this round. From v5's
notes, none asked for a further code change beyond what the rounds fixed:

- The release-ordering obligation (#1187 must merge first; the brief's sign-off obligation on
  #625 and #633).
- Two plan-level items the brief's revision pass already answered.
- The `<Initiated>` items: the foreign clock was fixed in round 4 by an explicit error, and the
  cap is removed this round. The `Option<u64>` seam route from round 4 is still open as a product
  call (v5's notes, kept in `iteration-v5/build-notes.md`).
- Order within one key (above).
- C5's mutation-evidence row is scheduled for the settled round. The hand-run mutants above are
  not a substitute for it.

## Decisions carried from iterations 1–5 (unchanged unless marked)

1. Parameters are read before the reaper gate, as #668's Create key-length check is. So
   `?uploads&delimiter=/` is `501` and a bad `max-uploads` is `400` whatever the deployment
   declares.
2. Parameters come from the decoded query (`DecodedQuery::values`), not ListObjects' raw
   `query_param`, so `d%65limiter=/` is not silently ignored.
3. `delimiter` goes through `single()` like every other parameter: sent twice is `400`, empty
   values included; one non-empty value is `501`.
4. `max-uploads=0` is refused `400`: an empty page would claim "no uploads" while uploads exist.
5. A torn record fails every bucket's listing (`500`), never skipped (ADR-0045, rubric "absent or
   unsupported entries").
6. `scan(MPU_PREFIX)`, not `scan_page`: admission bounds live sessions under `SCAN_CAP / 2`, and
   `scan` fails loud past the cap.
7. **Changed this round.** `<Initiated>` is the session's `created_at_millis`, shown only for a
   session stamped under `WALL_CLOCK_SOURCE`, and shown as stored: no cap, no clock read, no
   `Date` header set by the listing. A time past year 9999 is left out.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind.
9. `<Initiated>` is pinned to the stored `created_at_millis` cut to whole seconds, with one upload
   backdated to 2001 and (new) four stamped ahead of the clock; the test's store scans in
   descending order so both sort keys matter.
10. A foreign-clock session the listing would name fails that bucket's listing `500` (round 4).

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single`, `page_size`
(takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared surface with
#1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and `Served` /
`served` in `crates/gateway-s3/src/multipart.rs`.

ListParts has both clock questions. `ListedPart::modified` is "epoch millis" too
(`crates/gateway-core/src/lib.rs:602`), and a part's `committed_at_millis` is stamped under its
session's clock, so it needs the `clock_source()` check `list_uploads` has
(`crates/server/src/multipart.rs:236`). And whether a part's `<LastModified>` is capped at the
response's clock is the question this round answered for `<Initiated>`: decide it once and test
it with a future-stamped part. The test file's `restamp`, `shown_created`,
`expect_initiated_as_created` and the reversed-scan `Shared` are models for it.

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), bounded with
`timeout 6600`, run once on the final tree: `xtask ci: all checks passed`, exit 0. Steps it
reported: `typos`, `lint_docs: OK`, `render_site` (100 pages, link audit OK), the gitlink / unsafe
/ blackbox guards, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`, build,
`cargo test --workspace` (247 `test result: ok` lines, 0 `FAILED`; the named file: `10 passed; 0
failed`, 1.14 s), `cargo-machete`, `cargo deny` (advisories, bans, licenses, sources; the
all-features advisories run too: `advisories ok`), `xtask conformance`, `xtask statics`,
`deploy-guard`, and the DST crate under `--cfg madsim` (clippy and tests).

Nothing changed after that run: `git diff HEAD | cmp - patch.diff` matched, `git apply --check -R
patch.diff` succeeded, `git diff HEAD --check` found no whitespace errors, and the bundle's test
copy equals the worktree's. `patch.diff` SHA-256:
`9bdbd414ab6d52ae8a6c077e970c1696968adc85db818d0aac2b6dab00dacb29`.

The commit hooks' formatter is `cargo fmt`, which the gate ran in check mode and which I also ran
after each edit.

Scratch: this round wrote nine log files and one script under `$PDCA_SCRATCH`, all named
`pdca-builder-1193-*` (the green run, the red run, the mutant report plus one full log per
mutant, the gate log of about 4,700 lines, and the mutant script). The gate also left its docs
render there (`wyrd-docs-build-*`), and `pdca-builder-1193-redleg` was already there from an
earlier round. I deleted nothing: the harness reclaims the scratch root.
The worktree's index holds two intent-to-add entries (`git add -N`) for the two new files, as in
earlier rounds; nothing is staged or committed.
