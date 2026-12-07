# Build notes — #939 (743.3): validate `smoke`, iteration 4

## Base

- Worktree `$PDCA_WORKTREE` = `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at **`60e5d2c`**
  (`60e5d2c9e152a432a68690ac1e7e8bb1a2644904`), the tip of `pdca-integration/main-rdfeb36496b2d`
  (bundle `stack-base` / `stack-base-tip`), the same base iterations 1 to 3 used.
- `patch.diff` is against that commit. Checked: applied with `git apply --cached` to a throwaway
  index read from `HEAD`, it reproduces the worktree exactly (`git diff --stat` of that index
  against the worktree is empty), and it reverse-applies cleanly.
- C4-diff-cov's "patch.diff does not apply on origin/main" is the same base fact iterations 2 and
  3 recorded: the patch calls #956's client verbs, which are not on `origin/main`. No change here
  fixes that; it clears when #956/#1006 merge or the gate uses `$PDCA_VERIFY_BASE`.
- #508 check (brief (A)): (A) passes on this base, so the six multipart rows answer as `pre-0.1`
  declares. No `unexpected-support`, no item for the human. `matrix.rs`, `capability_matrix*.rs`
  and `cli_surface.rs` are untouched.

## What I read

The brief; then, because its iteration-3 carry-forward cites the previous attempt by line
(`smoke.rs:257-258`, `observe.rs:253`, `:261-273`), the preserved attempt in `iteration-v3/`
(`patch.diff`, `build-notes.md`, `session-carry-forward`). I started from the iteration-3 patch
(applies cleanly on `60e5d2c`) and changed only what the two carry-forward items name.
`Cargo.toml`, `args.rs`, `lib.rs`, `s3.rs`, `s3/answer.rs` and `s3/verbs.rs` are byte-identical
to iteration 3 (checked blob by blob against a temp index with the iteration-3 patch applied).
Against iteration 3: `smoke.rs` +112/−59, `smoke/observe.rs` +111/−26, `smoke_loopback.rs`
+275/−21, one docs paragraph edited in two places. The reviewer's reproduction files
(`reviewer-probes.log`, `reviewer_cases.rs`) were not on disk, so the legs below are my own.

## Item (1): the occupied-prefix guard's listing is judged as a `ListObjectsV2` answer

**What was wrong.** Iteration 3 read only the guard page's entries and continuation
(`iteration-v3` `smoke.rs:257-258`) and never looked at its status. Confirmed on this test: with
the guard rewritten to `201`, iteration 3's binary printed `smoke PASS — every row proved over 5
sweeps` and exited **0**.

**The fix** (`crates/validate/src/smoke.rs:261-332`):

- The guard page is read (`:268`). No answer at all still stops the run INCONCLUSIVE, as before
  (`:272-274`).
- The profile is selected next (`:276-282`), from `--server-version` or from the head of the
  guard's answer, whatever its status (an error answer's head counts too: `:271`). It has to come
  first because judging needs the profile's row.
- The page becomes the matrix's answer through the new `observe::single_page`
  (`crates/validate/src/smoke/observe.rs:348`), built exactly as `Pages` ends a listing: the
  page's own status and its entries (`:358-364`). That answer is classified as
  `Exercise::ListObjectsV2` by the profile's row (`smoke.rs:289-306`, via the new free
  `judged`, `:838`, which `Smoke::result_of` now also calls). A `Fatal` result ends the run
  there: `Report::failed` (`:1121`), new `End::Failed` (`:1035`), written at `:1149` as
  `written: nothing (stopped before any write)` plus the `fatal:` line, exit **4**. No request
  follows.
- Only after that does the occupied-prefix check run (`:307-331`), unchanged in what it refuses.
- **How the content is kept out of the row's judgment:** the guard exercise's `expected` is the
  page's own entries (`:290-296`). The run has written nothing yet, so a key under the prefix is
  another writer's, which 0017 §15 says refuses the run (exit 2), not a wrong listing (`oracle`).
  With `expected` equal to what was listed, the row's content comparison
  (`matrix.rs:1342-1355`) agrees by construction, and the row judges everything else: the
  status (`defined_status`, `matrix.rs:1149`), the undeclared-5xx rule (`shared_facts`, `:927`),
  and that a 2xx body is a listing at all (`not_the_document`, `:1332`). The comment at
  `smoke.rs:283-288` says this.
- `fact` (`smoke.rs:1093`) now formats every `fatal:` line and the FAIL outcome, so the new end
  and the sweep's ends print the same text.

**Rejected alternatives.**

- *Check `status == 200` in `smoke.rs` before the occupied check, keeping the old order.* About
  6 lines, and it would keep the occupied refusal ahead of version selection. Rejected: it is a
  second copy of the row's defined status outside the matrix, skips the 5xx rule and the
  "2xx with no listing" rule, and ignores the selected profile. The carry-forward asks for the
  guard to be judged "as a `ListObjectsV2` exercise".
- *Classify the guard with `expected: vec![]`.* Then an occupied prefix is `oracle` (FAIL), not
  the brief's (D) exit 2. Telling the two apart would mean reading the fatal's class after the
  fact. Rejected as fragile.

**Behaviour changes that follow from it (⚑ for the human):**

1. Any non-`200` guard answer is now FAIL `protocol`, as the carry-forward says ("a 201 (or any
   non-200) there is FAIL `protocol`"). That includes non-2xx answers that iteration 3 called
   INCONCLUSIVE ("could not establish that the run prefix holds nothing"): a `403` for wrong
   credentials, a `404 NoSuchBucket` for a mistyped `--bucket`, a `503`. Each is now `FAIL —
   protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the
   row defines 200`, exit 4, nothing written. It is what the matrix's row says, and what the
   sweep already does for the same answer to a PUT. A FAIL does blame the endpoint for what may
   be an operator mistake (credentials). Authentication handling is #745's, out of scope here. If
   you want non-2xx guard answers kept INCONCLUSIVE, it is a small change: judge only 2xx
   statuses at the guard. Say so at sign-off.
2. With no usable `Server` header and no `--server-version`, an occupied prefix now ends
   INCONCLUSIVE naming `--server-version` (exit 3) instead of refused (exit 2), because the
   profile is chosen before the occupied check. Both send no write. The (D) occupied-prefix leg
   uses a real build version and still gets exit 2.
3. Refused runs now print the `server-version = … (from Server header)` line in the report,
   since the release is known by then.

## Item (2): `Pages` gets the expected list and stops on a disagreement it can already see

**What was wrong.** `Pages::add` (iteration 3, `observe.rs:249-281`) followed any `200` page
with a continuation, whatever it listed, so a later page cut off replaced an `oracle` fact the
earlier pages already showed. Confirmed on this test: each of the five new listing legs ended
`INCONCLUSIVE — ListObjectsV2 not proved: the listing was cut off`, exit **3**. This was also
the item iteration 3 declined ("keeping a partial listing's entries as evidence"); this
iteration does it.

**The fix** (`crates/validate/src/smoke/observe.rs`):

- `Pages::new(expected)` (`:247`); `Pages` holds `expected` beside the entries read
  (`:228-234`). `Smoke::listing` passes the sweep's own `expected`, the same list the exercise
  is judged against (`smoke.rs:526`, `:531`, `:555`).
- `Pages::add` (`:268`) follows a continuation only from a `200` page **whose entries, together
  with every earlier page's, do not already disagree** (`:280`). Otherwise the pages read so far
  are the listing's answer: status `200`, `Body::Listing(entries so far)`. The matrix's own
  listing rule then finds them unequal to `expected` and says `oracle` (`matrix.rs:1349-1353`).
- `Pages::disagrees` (`:308`): true when some entry read so far is not an expected entry (a key
  never written, or a written key with another size), or is listed more often than expected (on
  one page or across pages). It is a sub-multiset test: the exact condition under which no later
  page can make the listing equal `expected`, since later pages only add entries. A key not
  listed yet is not a disagreement, so missing keys stay undecided until the last page, as the
  carry-forward says.
- The disagreement check sits before the page-limit check, so a disagreeing page 100 is answered
  `oracle`, not "still truncated" (the cap case the carry-forward names). A later page's `Err`
  cannot follow a disagreeing page, because no request is sent after one; so that case needs no
  code of its own (the carry-forward's "on a later page's Err").
- `status_and_entries` (`:327`) is the page reading `add` did inline, shared with `single_page`.

**Rejected alternative.** *Run the matrix's `classify` on each partial listing and stop on
`oracle`.* It cannot work: on a partial listing the matrix's equality check also fires on keys
not listed **yet**, which must stay undecided. A prefix test is needed, and `matrix.rs` is
off-limits, so it lives in `observe.rs` and is documented as the matrix's rule read on a prefix
(`:300-307`).

## Docs

`docs/design/architecture/05-building-block-view.md:307`, the paragraph this patch adds after
the `validate` paragraph (line 305 untouched): the guard listing is first judged as a
`ListObjectsV2` answer (a fatal one is FAIL with nothing written), and a listing page whose
entries already disagree is the listing's answer before the next page. No new flag, port, RPC or
persisted field this iteration.

Also two doc links in `smoke.rs`'s own module doc (`:31`, `:56`) changed from intra-doc links to
plain code spans: they linked public docs to private items, which made `cargo doc -p
wyrd-validate` fail under the workspace's deny-warnings. `cargo doc` still fails on the **base**
for an unrelated link (`crates/validate/src/sizes.rs:340`, `Tuning::check`); `cargo xtask ci`
does not run `cargo doc`.

## Tests and gates

- `cargo test -p wyrd-validate` (each run under `timeout`): lib 10, capability_matrix 30,
  capability_matrix_required 42, **cli_surface 21 (unmodified)**, payload_and_sizes 26,
  s3_client_nonconforming_responses 28, s3_client_roundtrip 15, s3_client_smoke_verbs 55,
  s3_client_upload_peers 12, **smoke_loopback 35** (29 + 6 new), all green. smoke_loopback green
  on three separate runs (7.3 s each).
- `cargo fmt --all -- --check`: clean. `cargo clippy -p wyrd-validate --all-targets -- -D
  warnings`: clean. `typos crates/validate docs/design/architecture/05-building-block-view.md`:
  clean. `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check`: 101 pages,
  link audit OK. No pre-commit hook config in the repo.
- Not run here: the full `cargo xtask ci` (workspace, DST, cargo-deny). The patch touches only
  `crates/validate/` and one docs file.

### New legs (`crates/validate/tests/smoke_loopback.rs`)

| Leg | What the relay does | Asserts |
|---|---|---|
| `d_a_prefix_guard_listing_answered_201_is_protocol_and_nothing_follows` `:2260` | rewrites only the guard listing (`--bucket`, `max-keys=1`, `prefix_guard` `:2253`) to `201`, body and headers kept | exit 4; `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 201; the row defines 200`; `written: nothing`; the guard is the first **and last** request; no write; nothing under the prefix on the gateway |
| `b_a_list_objects_v2_page_naming_a_key_never_written_…` `:1983` | page 1 from the gateway with `s1/1` renamed `s1/7`; page 2 cut | for each of these four, through `first_listing_page_disagrees` `:1933`: exit 4; `fatal: oracle on <op>: listed `; page 1 was the gateway's, edited, `200`, `IsTruncated` true, the old text gone; page 1 is the last request; no request carries the continuation parameter; every object the run PUT still on the gateway as PUT and listed as left in place |
| `…_v2_page_naming_a_key_twice_…` `:1994` | page 1 with `s1/1` renamed `s1/0` and its size `1`→`0` | same |
| `…_v2_page_with_a_wrong_size_…` `:2008` | page 1 with `<Size>1</Size>`→`<Size>7</Size>` | same |
| `b_a_list_objects_v1_page_naming_a_key_never_written_…` `:2016` | the v1 page 1, `s1/1` renamed `s1/7`; next page (`marker`) cut | same |
| `b_a_key_listed_again_on_a_later_page_…` `:2027` | page 1 untouched from the gateway; page 2 is the relay's: `s1/1` again, truncated, with a token of the relay's whose page is cut | exit 4, `oracle`; page 2 (the relay's) is the last request; the relay's token is never sent; objects left in place |

Test helpers added: `Edit::Replace` (`:639`, applied at `:1118`; same-length body edits, so
`Content-Length` still frames the body, and it refuses a chunked body or a missing string) and
`cut_listing_page` (`:1822`, factored out of the existing 201 legs, same bytes).

### Refute-your-own-test

- **(a) Genuine red? Yes.**
  - *Base:* production reverted to `60e5d2c` in place (the seven tracked files checked out, the
    two new source files moved to scratch), the test kept, as `run-verify.sh` does: it
    compiles, and **0 passed, 35 failed**, every one by assertion ("exit status", or "the relay
    saw no listing of the probe bucket"), none by a build error. Restored with `git apply`
    and every file's sha256 checked.
  - *Iteration 3's production with this test:* 29 pass, 6 fail, exactly the new legs: the guard
    leg got exit **0** (iteration 3 printed PASS), the five listing legs exit **3**
    (INCONCLUSIVE, "the listing was cut off").
  - *Mutations:* 17 runs below, all red, none a build error.
- **(b) Production path? Yes.** Every `smoke_loopback` leg spawns
  `env!("CARGO_BIN_EXE_wyrd-validate")` against a real `S3Gateway` (redb + `MemCoordination` +
  `FsChunkStore`) on loopback. The relay only forwards, edits bytes on the wire, or answers.
  The guard leg's `201` carries the gateway's own listing and `Server` header; the listing legs
  edit the gateway's own page.
- **(c) Fixture includes the fault? Yes.** Each leg checks that its fault was served: the guard
  reply is `201` and is the gateway's listing; each edited page is marked `flipped`, is `200`,
  says `IsTruncated` true, and no longer holds the replaced text; the cross-page leg's page 2 is
  `By::Relay`. Each listing leg's cut page is there to be asked for; the assertion is that it
  never is.

### Demonstrated reds on this patch

Each: one exact-string mutation of production (the script refuses a string that is not found
exactly once), the named leg(s) run with `timeout 900 cargo test -p wyrd-validate --test
smoke_loopback -- --exact <legs>`, then the file restored and its sha256 checked. A mutation
counts as red only if it built and exactly its named legs failed. Script and logs were in
scratch (`pdca-builder-939-red`).

| # | Mutation | Leg(s) | Red by |
|---|---|---|---|
| 1 | `delete_many` forgets every key on the `<DeleteResult>` alone | (D) acknowledged-not-done | `left in place: "smoke-d-ack/s1/1"` not in the output |
| 2 | `PROBE_BUCKET_STEM` = `wyrd-validate-probe-` | (D) bucket probes, both runs | "the probe named \"wyrd-validate-probe-5029c93de61107ce\", which S3's bucket-naming rules allow" (and the DeleteBucket run's name) |
| 3 | PutObject's verdict ignored | (D) malformed ETag | "the malformed tag was sent back: If-None-Match \"*\"" |
| 4 | `observe::answered` reads a 2xx whose body failed as no answer | (B)(ii) | exit status |
| 5 | `--scenario` check never refuses | (E) | `--scenario endurance`: exit status |
| 6 | `'d'` = `24 + 60 * 60` | (E) | "--duration 1d is not echoed as 86400 s" |
| 7 | `+git.unknown` rewritten to `+git.0` before selection | (C) | `Server "0.0.0+git.unknown"`: exit status |
| 8 | occupied-prefix entry ignored | (D) occupied prefix | exit status |
| 9 | loop stops after one sweep | (E) duration | `--duration 2s`: exit status |
| 10 | whole GET: expected bytes replaced by the received ones when lengths match | (B)(iii) | exit status |
| 11 | single DELETE never sent (cleanup by bulk delete only) | (A) | exit status |
| 12 | ranged GET: expected span replaced by the received one when lengths match | (B)(iv) | exit status |
| 13 | `probe_bucket_absent` returns `Ok` without a request | (D) absence check | "the relay saw no listing of the probe bucket" |
| G1 | the guard's row judgment replaced by "unsettled" | guard 201 | exit status |
| P1 | pages followed whatever they list (`|| true` on the disagreement test) | all five listing legs | exit status |
| P2 | a listed entry never used up (`*left -= 0`) | twice, listed-again | exit status |
| P3 | a listed size not compared (entry looked up by key with the expected size) | wrong size | exit status |

## For the human

- ⚑ The three behaviour changes under item (1) above, mainly: a non-2xx answer to the guard
  listing (wrong credentials, a missing bucket, a 5xx) is now FAIL `protocol`, no longer
  INCONCLUSIVE. That follows the carry-forward's "any non-200", but you may want auth-type
  refusals treated differently. Decide at sign-off.
- **Expected surviving mutants (equivalent in practice):** the no-head branches of
  `status_and_entries` and `single_page` (the client always records a page's head), and the
  text of their messages. A disagreeing page that is also page 100 has no leg of its own; it
  goes through the same `add` arm the five listing legs cover.
- Still standing from iteration 3, unchanged: the iteration-2 item (a PUT/DELETE head that
  arrived before the deadline) is covered by unit tests in `observe.rs` (`mod tests`, `:403`),
  not a relay leg, because the binary's operation deadline is 15 minutes.
- The two ⚑ items from the brief (exclusive use of `<run-id>/`; the probe-bucket absence check)
  are unchanged; the sign-off accepted them as stated deployment conditions.
- No new external dependency; `typos` and the docs renderer were present. No NEEDS-HUMAN
  external-dependency marker.
