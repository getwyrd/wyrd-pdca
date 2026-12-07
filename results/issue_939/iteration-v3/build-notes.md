# Build notes — #939 (743.3): validate `smoke`, iteration 3

## Base

- Worktree `$PDCA_WORKTREE` = `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at **`60e5d2c`**
  (`60e5d2c9e152a432a68690ac1e7e8bb1a2644904`), the tip of `pdca-integration/main-rdfeb36496b2d`
  (bundle `stack-base` / `stack-base-tip`), the same base iterations 1 and 2 used.
- `patch.diff` is against that commit. Checked: applied to a throwaway index built from `HEAD`, it
  reproduces the worktree byte for byte (`git diff` of that index against the worktree is empty).
- C4-diff-cov's "patch.diff does not apply on origin/main" is the same base-state fact iteration 2
  recorded: this patch calls #956's client verbs, which are not on `origin/main`. No change here can
  fix that; it clears when #956/#1006 merge or the gate uses `$PDCA_VERIFY_BASE`.
- #508 check (brief (A)): (A) passes on this base, so the six multipart rows answer as `pre-0.1`
  declares. No `unexpected-support`, no item for the human. `matrix.rs`, `capability_matrix*.rs`
  and `cli_surface.rs` are untouched (`git diff --quiet HEAD --` on all four: clean).

## What I read

The brief; then, because its iteration-2 carry-forward cites the previous attempt by line
(`smoke.rs:481`, `observe.rs:97`, `:211`, `:223`, `smoke_loopback.rs:1981`, …), the preserved
attempt in `iteration-v2/` (`patch.diff`, `build-notes.md`, `check-review.md`,
`check-advisory-adversary.md`, `check-advisory-code-review.md`, `session-carry-forward`). I started
from the iteration-2 patch (applies cleanly on `60e5d2c`) and changed only what the four
carry-forward items name. To decide how to test item (2) I also read the verify script
(`engine/scripts/run-verify.sh` in the harness project), since its red-leg rules decide what the
test file may call. `args.rs`, `lib.rs`, `s3/answer.rs` and `Cargo.toml` are byte-identical to
iteration 2.

## The four carry-forward items

### (1) Judge each listing page before following it (both forms)

The cause was that `smoke` asked the client for the whole listing (`list_objects_v2` /
`list_objects_v1` follow every page internally) and judged it after; a later page's failure
replaced an earlier page's 201. The fix removes the cause: `smoke` now asks for one page at a time
and looks at each before it asks for the next.

- Client: `list_objects_v2_page` (this patch's own one-page call) takes a continuation and returns
  the next one (`crates/validate/src/s3/verbs.rs:332`); new `list_objects_v1_page` with a marker
  (`verbs.rs:359`). Both send exactly the request the full listings send per page and read it with
  the same `page` reader. #955's `list_objects_v2`/`v1` are untouched.
- `observe::Pages` (`crates/validate/src/smoke/observe.rs:226`, `add` at `:249`): the listing goes
  on only from a `200` page that names a continuation (`:267`). Any other page is the listing's
  answer at once: a non-`200` 2xx keeps its own status with the entries read so far (the matrix's
  status stage comes before its body stage, `matrix.rs:861-886`, so that answer is `protocol`); a
  page with no listing is that page's answer. Past `MAX_LISTING_PAGES` (100, the client's own
  limit) it is no answer.
- `Smoke::listing` (`crates/validate/src/smoke.rs:518`) drives the loop for `ListForm::V2` and
  `ListForm::V1` (`:439`); the sweep calls it at `:491` and below. The two guard listings pass
  `None` (`smoke.rs:257`, `:387`).
- Declined, for the human: a later page that fails after earlier `200` pages still makes the
  listing INCONCLUSIVE, and the earlier pages' *entries* are not judged on their own. A partial
  listing can already prove an `oracle` fact (a key never written, a wrong size), but the matrix
  judges a listing only whole (`matrix.rs:1342-1355`) and is off-limits, so doing it would mean a
  second copy of that rule in `smoke`. The carry-forward names the status, so I left this out.

### (2) A PUT/DELETE head that arrived before a deadline is kept

- `of_error` (`observe.rs:87`) now matches `(S3Error::Timeout, Some(head))` (`:100`) and hands
  the matrix that head with its body cut (`cut_after`, `:112`). The SDK does not report how many
  body bytes came before its deadline, so the count is 0, the one it can vouch for. Every matrix
  check reads a zero-count cut as "body not seen" (`no_body`, `object_bytes`,
  `not_the_document`), so it can never create a fatal fact that did not arrive. The status and
  headers are judged as usual: a 500 is `protocol`.
- `put`'s doc (`observe.rs:127`) says why `request_body_ended` stays `true` in this one case.
- **The test is not a relay leg.** The carry-forward asked for one; I could not build an honest
  one under the brief's own rules:
  - Through the binary, the only deadline that ends a PUT or DELETE whose head arrived and whose
    body stalls is the SDK's operation deadline, **15 minutes** by default (`crates/validate/src/
    s3.rs:134` on the base; the binary has no flag for it). A relay leg would wait 15 minutes.
  - The test file must compile on the base (brief, *Falsifiability*). `run-verify.sh` keeps every
    added `*/tests/*.rs`, reverts production, and builds them all in one `cargo test` for the red
    leg. I first wrote a `pub fn smoke::run_with_deadlines(config, Deadlines, out, err)` (about 20
    lines) so a leg could shorten the deadline, and removed it: a leg calling it does not compile
    on the base, which turns the **whole** red leg UNVERIFIABLE, all 29 legs, not just that one.
    A second test file has the same problem.
  - An environment variable or hidden flag for the deadline would be new configuration surface,
    a docs-currency item, and outside "no other scope change".
  - What ships instead: three unit tests in `observe.rs`'s `mod tests` (`:318`), each against a
    real loopback socket with the **real client** (`S3Client::with_deadlines`, operation deadline
    1 s) and the real matrix: a PUT answered `500` + `Content-Length: 100` and then nothing
    (`:426`), the same for a DELETE (`:453`), both `protocol` with "answered 500"; and the control,
    a PUT with no head before the deadline, still no answer (`:482`). They prove the SDK really
    returns `Timeout` with the head recorded, and that the head then reaches the matrix. They do
    not run the binary's sweep around it; `smoke` hands the PUT's and DELETE's answers to the
    matrix exactly as the tests do (`smoke.rs` `object`, `delete_one`), and the FAIL/no-follow-up
    path for a fatal delete answer is pinned by the existing `d_a_fatal_delete_answer_gets_no_
    follow_up` leg.
  - C4-verify will not see these (they are not in `tests/`); C4-ci runs them. Red shown by hand,
    below.

### (3) A probe key's HEAD is judged like a delete's follow-up

- One rule for both: `absence` (`smoke.rs:830`, result type `Absence` `:810`) reads a `HEAD`
  answer as the matrix reads a delete's follow-up `HEAD` of a requested key (`matrix.rs:1413-1447`
  plus `no_body` `:1307-1328`): 404 with no body is `Proved`; a 2xx is `oracle`; any other status,
  or a 404 with bytes or a malformed body, is `protocol`; no answer, or a cut before any byte, is
  `Unproved`. The matrix's `follow_up` is private and `matrix.rs` is off-limits, so this is stated
  in `smoke.rs` and documented as mirroring it.
- `probe_key_absent` (`smoke.rs:655`): `Proved` forgets the key; `Fatal` becomes the run's own
  fatal fact on the probe's operation (FAIL); `Unproved` stops it INCONCLUSIVE. Before, a 500 or a
  404-with-bytes stopped it INCONCLUSIVE.
- Delete follow-ups use the same function to decide what is forgotten and when to stop
  (`smoke.rs:719`); the matrix still judges the delete with its follow-ups, as before. Iteration
  2's `proves_absent` and `described` are gone.

### (4) Legs for the surviving mutants

| Mutant (iteration-2 line) | Leg (`crates/validate/tests/smoke_loopback.rs`) |
|---|---|
| probe-key HEAD 2xx guard → `false` (`smoke.rs:631`) | `d_a_probe_key_found_after_its_refused_probe_is_oracle` `:2222` (helper `probe_key_head_answered` `:2185`): exit 4, `fatal: oracle on CopyObject`, the HEAD is the last request, `<run-id>/s1/probe-CopyObject` left in place, the sweep's objects still there |
| `keep - held.len()` → `+` (`observe.rs:168`); `last - first + 1` → `+` (`smoke.rs:556`) | `b_a_get_body_past_the_object_is_integrity_and_read_no_further` `:1715`, rewritten: floods the **64 KiB** object's whole GET and its **206**, keeps `!relay.delivered`, and asserts the matrix saw exactly one byte past the bound (`65537 bytes before the cut … 65536`, `16386 bytes before the cut … 16385`). The flood is now chunked (`Act::Flood` `:639`, writer `:787`) so no `Content-Length` finding hides the body finding |
| listing status `!=` → `==` (`observe.rs:211`) | `b_a_later_listing_page_answered_203_is_protocol` `:1859` (page 2 rewritten to 203 with `Edit::Status`, `:631`, `:1104`) |
| (new code) page limit `<` → `<=` | `b_a_listing_that_never_ends_is_inconclusive_at_the_page_limit` `:1896`: exactly 100 page requests, INCONCLUSIVE |

Plus the carry-forward's own legs: `b_a_list_objects_v2_page_answered_201_…` `:1849` and
`…_v1_…` `:1854` (helper `listing_page_answered_201` `:1798`: first page 201 with a continuation,
the next page would be cut; FAIL `protocol … answered 201`, the 201 page is the last request, no
request carries `continuation-token`/`marker`); `d_a_probe_key_head_answered_500_is_protocol`
`:2237` and `…_a_malformed_404_is_protocol` `:2243` (replace iteration 2's INCONCLUSIVE leg at
`:1981`). Each case is its own test, so one red does not hide the other.

## Docs

`docs/design/architecture/05-building-block-view.md:307`, the paragraph this patch adds after the
`validate` paragraph (line 305 untouched): one clause on page-by-page listings and on a head cut by
a deadline still being an answer; the absence sentence now says how a non-proving `HEAD` is judged
after a delete and a probe alike. No new flag, port, RPC or persisted field this iteration.

## Tests and gates

- `cargo test -p wyrd-validate`: lib 10 (7 + 3 new), capability_matrix 30,
  capability_matrix_required 42, **cli_surface 21 (unmodified)**, payload_and_sizes 26,
  s3_client_nonconforming_responses 28, s3_client_roundtrip 15, s3_client_smoke_verbs 55,
  s3_client_upload_peers 12, **smoke_loopback 29**. smoke_loopback run three times, green each time
  (7.2 s).
- `cargo fmt --all -- --check`: clean. `cargo clippy -p wyrd-validate --all-targets -- -D
  warnings`: clean. `typos crates/validate docs/design/architecture/05-building-block-view.md`:
  clean. `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check`: 101 pages,
  link audit OK. No pre-commit hook config in the repo.
- Not run here: the full `cargo xtask ci` (workspace, DST, cargo-deny). The patch touches only
  `crates/validate/` and one docs file.

### Refute-your-own-test

- **(a) Genuine red? Yes.**
  - *Base:* production reverted to `60e5d2c` (six tracked files checked out, `smoke.rs` and
    `smoke/` removed), test kept, as `run-verify.sh` does: it compiles, and **0 passed, 29
    failed**, every one by assertion (exit 3 where 0/2/4 was expected, or "the relay saw no …"),
    none by a build error.
  - *Iteration 2's production with this test:* 25 pass, 4 fail, exactly the carry-forward legs:
    v2 201, v1 201, probe-key 500, probe-key malformed 404, each "exit status" (3 where 4 was
    expected).
  - *Item (2) unit tests:* with `cut_after` made to return no answer (the old behaviour), both
    500-then-stall tests fail and the no-head control passes. (Deleting the match arm instead does
    not compile under the workspace's deny-warnings, so that is not a usable red.)
  - *Mutations:* 21 runs below, all red, none a build error.
- **(b) Production path? Yes.** Every `smoke_loopback` leg spawns `env!("CARGO_BIN_EXE_wyrd-
  validate")` against a real `S3Gateway` (redb + `MemCoordination` + `FsChunkStore`) on loopback;
  the relay only forwards, edits or answers on the wire. The unit tests call the real
  `S3Client::put_object_seen` / `delete_object_seen` over a real socket, then the production
  `observe::put` / `observe::deleted` and `matrix::classify`. Nothing is copied or mocked.
- **(c) Fixture includes the fault? Yes.** Each fault is injected on the wire and the test checks
  it was served: the 201/203 status rewrites (`reply(...).status == 201/203`, the 201 page says
  `<IsTruncated>true</IsTruncated>`), the probe-key HEAD answered by the relay (`e.by ==
  By::Relay`), the flood (and that it was **not** delivered whole), the endless pages (exactly
  100 seen). In the unit tests the endpoint really sends the 500 head and then nothing, and the
  test asserts the client returned `Timeout` with that head recorded before judging it.

### Demonstrated reds on this patch

Each: one exact-string mutation of production, the named leg(s) run with `timeout 900 cargo test
-p wyrd-validate --test smoke_loopback -- <legs>`, then the file restored (checked by sha256 after
the batch). Script and logs were in scratch (`pdca-builder-939-mut`).

| # | Mutation | Leg | Red by |
|---|---|---|---|
| 1 | `delete_many` forgets every `<Deleted>` key | (D) acknowledged-not-done | `left in place: "smoke-d-ack/s1/1"` not in the output |
| 2 | `PROBE_BUCKET_STEM` = `wyrd-validate-probe-` | (D) bucket probes, both runs | "the probe named \"wyrd-validate-probe-5029c93de61107ce\", which S3's bucket-naming rules allow" |
| 3 | PutObject's verdict ignored | (D) malformed ETag | "the malformed tag was sent back: If-None-Match \"*\"" |
| 4 | `observe::answered` reads a body failure as no answer | (B)(ii) | exit status |
| 5 | `--scenario` check never refuses | (E) | `--scenario endurance`: exit status |
| 6 | `'d'` = `24 + 60 * 60` | (E) | "--duration 1d is not echoed as 86400 s" |
| 7 | `+git.unknown` rewritten to `+git.0` before selection | (C) | `Server "0.0.0+git.unknown"`: exit status |
| 8 | occupied-prefix entry ignored | (D) occupied prefix | exit status |
| 9 | loop stops after one sweep | (E) duration | exit status |
| 10 | whole-GET expected bytes replaced by the received ones when lengths match | (B)(iii) | exit status |
| 11 | single DELETE never sent | (A) | exit status |
| 12 | ranged expected span replaced by the received span when lengths match | (B)(iv) | exit status |
| 13 | `probe_bucket_absent` returns `Ok` without a request | (D) absence check | "the run listed no probe bucket" |
| CF1 | `Pages::add` follows any 2xx page | v2 and v1 201 legs | exit status |
| CF3 | a probe key's `protocol` stops INCONCLUSIVE | probe-key 500 / malformed 404 | exit status |
| CF3s | `absence` proves any 404 | faked-delete 404; probe-key malformed 404 | "the run sent requests after the answer that ended it: [HEAD …/s1/4096, HEAD …/s1/65536]" |
| CF4a | probe-key 2xx guard `false` | probe-key 200 | "fatal: oracle on CopyObject: " not in the output |
| CF4b | `keep - held.len()` → `+` | flood | "65537 bytes before the cut …" not in the output |
| CF4c | `last - first + 1` → `+` | flood (206) | "16386 bytes before the cut …" not in the output |
| CF4d | a listing's answer always `200` | 203 leg | exit status |
| CF4e | page limit `<` → `<=` | endless listing | "the run asked for 101 pages" |

## For the human

- **Item (2) has unit tests, not the relay leg the carry-forward asked for** (reasons above). If a
  binary-level leg is wanted, it needs a way to shorten the operation deadline that the test file
  can reach without new API at compile time, for example an environment variable the binary
  reads. That is new configuration surface, so it is a decision for you, not this slice.
- **Declined:** keeping a partial listing's entries as evidence when a later page fails (item (1)
  above). It would need a partial-listing rule outside the matrix.
- **Expected surviving mutants (equivalent in practice):** in `absence`, the `Bytes` empty guard,
  the cut-before-any-byte arm (`arrived_none`) and the document arm. The client never hands back a
  body for a `HEAD`, so these arms only keep the rule identical to the matrix's. In `Pages::add`,
  the no-head branch (the client always records a page's head). `cut_after`'s message text.
- The two ⚑ items from the brief (exclusive use of `<run-id>/`; the probe-bucket absence check)
  are unchanged, and the sign-off accepted them as stated deployment conditions.
- No new external dependency; `typos` and the docs renderer were present. No NEEDS-HUMAN
  external-dependency marker.
