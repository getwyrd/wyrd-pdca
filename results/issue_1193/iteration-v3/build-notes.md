# Build notes — #1193, s3: ListMultipartUploads (508.4b), iteration 3

Withheld from the reviewer. For the human at sign-off.

## Base

- Worktree base: `f3bca21` ("pdca-integrate: issue_668", the bundle's `stack-base-tip`, ref
  `pdca-integration/main-rc66e359f574e`). It carries #668's commit `f69e011` ("s3: serve
  CreateMultipartUpload and AbortMultipartUpload", PR #1187, still open) on `origin/main`
  `20d7937`.
- `patch.diff` is `git diff HEAD` of the worktree against `f3bca21` (new files added with
  `git add -N`): 21 files, +1987 / −114. It applies to `main` only once #668 is on it
  (`Depends on: 668`).

## What this iteration changes

I applied iteration 2's patch (`iteration-v2/patch.diff`, clean on `f3bca21`) and fixed the one
build finding in the round-2 carry-forward. **Only the test file changed.** I checked each of the
other 20 files' hunks against v2's patch (ignoring `index` lines): all 20 are identical. No
production line moved, so every `path:line` in `crates/gateway-s3` and `crates/server/src` below
is the same as in v2.

### The finding

No test read the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` was
read only in the plain case. Three mutants survived: (1) the two marker echoes swapped
(`crates/gateway-s3/src/multipart_listing.rs:309`), (2) `<MaxUploads>` hard-coded to `1000`
(`:322`), (3) the raw prefix sent under `encoding-type=url` (`:321`), which puts a raw U+0001 in
the document.

### The fix, all in `crates/server/tests/s3_multipart_uploads_listing.rs`

1. **Every listing reply is XML 1.0 text.** New `Reply::expect_xml10` (`:371`) fails if the body
   is not UTF-8 or holds a character XML 1.0 cannot carry (a C0 control other than tab, LF, CR,
   or U+FFFE / U+FFFF). `Served::uploads` (`:302`) calls it on every `?uploads` reply, so any leg
   whose request would make the answer leak such a character goes red, whichever element it lands
   in.
2. **`page_through` checks the echoes on every page** (`:607`, assertion at `:624-637`):
   `KeyMarker` / `UploadIdMarker` equal the pair the page resumed after (empty on the first page),
   and `MaxUploads` equals `per_page`. Its four callers (legs B and C) page at 3 and at 1, so a
   hard-coded `1000` and swapped markers both fail. In leg C the resumed marker is the
   percent-encoded `k%01`, so this also checks the key-marker echo under `encoding-type=url`.
3. **New leg (B) `a_page_echoes_the_markers_prefix_and_page_size_it_answers`** (`:948`), the
   reviewer's first ask. A resumed, clamped page,
   `key-marker=logs%2Fa&max-uploads=5000&prefix=logs%2F&upload-id-marker=<first logs/a id>`
   (`:959`), must echo `KeyMarker=logs/a`, `UploadIdMarker=<that id>`, `Prefix=logs/`,
   `MaxUploads=1000`, no `EncodingType`, and list exactly the second `logs/a` upload and `logs/b`
   (not `data/c`), not truncated. Then `max-uploads=2` must echo `2` (`:986`), and a request with
   no parameters must echo empty markers and prefix and `1000` (`:998`).
4. **Leg C, the encoded prefix** (`:1050`), the reviewer's second ask:
   `encoding-type=url&prefix=k%01` must answer `200` with `<Prefix>k%01</Prefix>` and list only
   the `k%01` upload. Then `prefix=z%01` and `key-marker=k%01` without `encoding-type=url` must
   each be `400 InvalidArgument` whose message names the parameter and `encoding-type=url`
   (`:1070`).

   I first wrote that refusal check with `prefix=k%01`. A mutant that stopped refusing an
   unencodable prefix (`:224`, `ok_or_else(..)?` → `unwrap_or_default()`) **survived** it: that
   prefix selects the upload keyed `k\u{1}`, so the page is refused for naming that key anyway.
   I changed it to `prefix=z%01`, which no key starts with, so the only reason left to refuse is
   the echo. `key-marker=k%01` has the same property: the page past `k\u{1}` holds only `z`.
   Checking the parameter's name in the message (`` `prefix` ``, `` `key-marker` ``) ties the
   `400` to the echo rule and not to the key rule.

Doc comments updated to match: the file's module doc ("and every listing answer as XML 1.0
text", `:15-16`; the new test in the (B) list, `:20-22`), `page_through`'s doc, and leg C's doc.

### Mutants, run one at a time against the named test, then restored

Each was a hand edit to `crates/gateway-s3/src/multipart_listing.rs`; the file was restored from
a copy after each run and compared byte for byte (`cmp`) at the end.

| # | Mutant | Result |
|---|---|---|
| M1 | swap the marker echoes (`:309`) | red: 4 tests, e.g. `:962` `left: [Some("07cc…"), Some("logs/a"), …]` |
| M2 | `<MaxUploads>` hard-coded `1000` (`:322`) | red: 4 tests, e.g. `:988` `left: Some("1000")`, `right: Some("2")` |
| M3 | raw prefix under `encoding-type=url` (`:321`) | red: leg C, the XML 1.0 check (`:377`) finds `'\u{1}'` in `<Prefix>` |
| M4 | no clamp (`:115`, `.map(\|size\| size.min(MAX_PAGE))` removed) | red: `:962`, `MaxUploads` `5000` vs `1000` |
| M5 | raw key-marker echo under `encoding-type=url` (`:213-214` → `xml_escape(..)`) | red: leg C, the XML 1.0 check |
| M6 | unencodable prefix not refused (`:224`) | red after the `prefix=z%01` change (survived with `prefix=k%01`, see above) |
| M7 | unencodable key-marker not refused (`:213-214`) | red: leg C |

M3's literal form (render `xml_escape(&asked.prefix)` always) does not compile: `echoed.prefix`
is then never read and the workspace denies `dead_code`. That is how the reviewer saw it die
"through `dead_code`, not through any test". I wrote it as `if asked.encode {
xml_escape(&asked.prefix) } else { asked.echoed.prefix.clone() }` so it builds, and the test
kills it.

## Red → green (the named test)

Test: `crates/server/tests/s3_multipart_uploads_listing.rs` (NEW; the bundle's copy is byte-equal
to the worktree's).

- **GREEN, fix applied:** `cargo test -p wyrd-server --test s3_multipart_uploads_listing` →
  `8 passed; 0 failed` (v2's 7 plus the new (B) leg).
- **RED, fix reverted, test kept:** `git apply -R --exclude=<the test file> patch.diff` (the same
  split C4-verify makes), then the same command → the file **compiled** and ran
  `0 passed; 8 failed`, every failure an assertion. Seven fail at `:349` (`Reply::expect`) with
  `left: (501, Some("NotImplemented"))` against `right: (200, None)`, or `right: (503,
  Some("ServiceUnavailable"))` for E's undeclared half. Leg D fails at `:362`
  (`expect_message_naming`): its first case's `501` matches, but the base's message names
  `uploads`, not `` `delimiter` ``.
- Re-applied with `git apply --exclude=<test file>`; `git diff HEAD | cmp - patch.diff` matched
  byte for byte, and the file ran `8 passed` again.
- `./engine/scripts/run-verify.sh --classify results/issue_1193/patch.diff` → `ADDED_TEST
  crates/server/tests/s3_multipart_uploads_listing.rs`; `CRATE crates/gateway-s3`,
  `crates/server`, `crates/validate`.

The project has no single-test subcommand (`cargo xtask` offers `ci`, `dst`, `integration`, …;
`engine/xtask.sh` only forwards to it). So I ran the `cargo test` command `run-verify.sh` runs,
bounded with `timeout 1500`. I did not run `run-verify.sh` itself: it resets the lane's shared
verify worktree and branch that Check's C4-verify uses.

## Refute your own test

- **(a) Genuine red?** Yes. With the fix reverted, all 8 tests fail by assertion and the file
  builds (above). The seven mutants in the table each go red with the fix otherwise in place, so
  the new assertions bind the echo fields themselves, not just the `501` → `200` change.
- **(b) Production path?** Yes. Every request goes over TCP to a gateway started by
  `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`), through the real router,
  SigV4 verifier, reaper gate, the listing's parameter parse, paging and XML rendering
  (`crates/gateway-s3/src/multipart_listing.rs:168`, `:286`), and the composition root's
  `list_uploads` (`crates/server/src/multipart.rs:189`, reached from
  `crates/server/src/lib.rs:917`). The echo checks read the bytes the gateway sent. The only
  double is the metadata backend, `RedbMetadataStore::in_memory`, behind a forwarding `Shared`
  that counts commits.
- **(c) Fixture includes the fault?** Yes. The new leg sends a resumed page whose key marker and
  upload-id marker differ (so a swap shows), a `max-uploads` past the clamp and one within it (so
  a constant or an unclamped echo shows), and a prefix. Leg C sends a U+0001 prefix under
  `encoding-type=url`, and U+0001 in `prefix` and `key-marker` without it, on pages that name no
  U+0001 key (so the echo rule is the only thing that can refuse). The v1/v2 faults stay: Completed
  and Aborting sessions, a second bucket with a session on the same key, undecodable records,
  a session under a non-root parent, page boundaries inside one key's uploads, the U+0001 key
  between two plain keys, repeated empty delimiters, and a gateway with the reaper variable unset.

## Gate status and a harness note

- `C4-diff-cov` failed both earlier rounds with "patch.diff does not apply on origin/main". That
  is not a patch defect: this patch needs #668 (PR #1187, open), and that row does not get the
  stacked base (`verifies_base = false` in `pdca.toml`, so `run-diff-cov.sh` takes `origin/main`
  from `run-verify.sh --print-base`). C4-verify, which does get the stacked base, passed both
  rounds. The row will keep failing this way until #668 merges or the row gets the stacked base.
  This is a harness/config question for the human, not build work.
- `cargo fmt --all -- --check`: clean. `typos` on the test file: clean. `cargo clippy -p
  wyrd-server --all-targets -- -D warnings`: clean.
- Full gate result is at the end of this file.

## Deferred findings (not build work)

`deferred-findings.json` holds items for the human, none asking for a code change here:

- The release-ordering obligation (#1187 must merge first; #625 still open; the brief's sign-off
  obligation).
- Two plan-level items the brief's revision pass already answered (second bucket and `prefix`
  legs are in A/B; `Conflicts with: 1194` is set).
- `<Initiated>` is the session's `created_at_millis()` whatever its `clock_source()`
  (`crates/server/src/multipart.rs:222`). A session stamped under another clock would list a
  1970-era time. Today the only production writer stamps `WALL_CLOCK_SOURCE`. The clean fix makes
  `ListedUpload::initiated` optional (`crates/gateway-core/src/lib.rs:613`), a seam change the
  brief keeps out of scope. The human decides: file a follow-up, or accept wall-only stamping as
  the stated invariant (the module doc states it, `crates/server/src/multipart.rs:71-73`).

## Decisions carried from iterations 1 and 2 (unchanged)

1. Parameters are read before the reaper gate, as #668's Create key-length check is. So
   `?uploads&delimiter=/` is `501` and a bad `max-uploads` is `400` whatever the deployment
   declares.
2. Parameters come from the decoded query (`DecodedQuery::values`), not ListObjects' raw
   `query_param`, so `d%65limiter=/` is not silently ignored.
3. `delimiter` goes through `single()` like every other parameter
   (`crates/gateway-s3/src/multipart_listing.rs:173`): sent twice is `400`, empty values included;
   one non-empty value is `501`.
4. `max-uploads=0` is refused `400`: an empty page would claim "no uploads" while uploads exist.
5. A torn record fails every bucket's listing (`500`), never skipped (ADR-0045, rubric "absent or
   unsupported entries"). Tested by `a_session_record_the_listing_cannot_read_fails_it`.
6. `scan(MPU_PREFIX)`, not `scan_page`: admission bounds live sessions under `SCAN_CAP / 2`, and
   `scan` fails loud past the cap.
7. Clock: `<Initiated>` is the session's `created_at_millis` (stamped under `WALL_CLOCK_SOURCE` by
   `create`), capped at the response's one `epoch_secs_now()` reading, which also renders `Date`.
8. The read path needs no spawned task: it sends no commit, so a dropped request leaves nothing
   behind (`05-building-block-view.md:137` says so).

## For #1194 (the sibling that adds ListParts)

`multipart_listing.rs` holds the reusable pieces: `ParameterRefusal`, `single` (`:90`),
`page_size` (takes the parameter name, so `max-parts` reuses it) and the generic `page`. Shared
surface with #1194: `MULTIPART_FORMS`, the router table, the smoke probe, the matrix rows, and
`Served` / `served` in `crates/gateway-s3/src/multipart.rs`. The test file's `Reply::expect_xml10`
is a good model for ListParts' own answers.

## Full gate result

`PDCA_WORKTREE=<this worktree> ./engine/xtask.sh ci` (= `cargo xtask ci`), run on the final tree:
`xtask ci: all checks passed`, exit 0. Steps it ran: `typos`, `lint_docs: OK`, `render_site`
(100 pages, link audit OK), the gitlink / unsafe / blackbox guards, `cargo clippy --workspace`,
build, `cargo test --workspace` (the named file: `8 passed`), `cargo-machete`, `cargo deny`
(advisories, bans, licenses, sources; the all-features advisories run too), `xtask conformance`,
`xtask statics`, `deploy-guard`, and the DST crate under `--cfg madsim` (clippy + tests). After
the run, `git diff HEAD | cmp - patch.diff` matched, and the bundle's test copy equals the
worktree's.
