# Build notes — #939 (743.3): validate `smoke`, iteration 2

## Base

- Worktree `$PDCA_WORKTREE` = `/home/eddie/wyrd/wyrd.pdca-wt-l1`, detached at **`60e5d2c`**
  (`60e5d2c9e152a432a68690ac1e7e8bb1a2644904`), the tip of `pdca-integration/main-rdfeb36496b2d`
  (bundle `stack-base` / `stack-base-tip`), the same base iteration 1 used. It carries main
  `fd64faf` plus the integrated #956 (`a47826c`), #1006 (`5a718fa`) and #1027.
- **C4-diff-cov "patch.diff does not apply on origin/main" (iteration-1 failing gate) is a base-state
  fact, not a patch defect.** Checked read-only against the local `origin/main` ref (`fd64faf`):
  `a47826c`, `5a718fa`, `3ef3a03` and `5e8aa24` are not ancestors of it, and `origin/main`'s
  `crates/validate/src/s3/verbs.rs` has no `Probe` type at all. This patch calls #956's `Probe`
  and bulk delete, so it can only apply on the integration line. Nothing in the patch can change
  that; the gate will report the same until #956/#1006 merge into `main` (or the gate is pointed at
  `$PDCA_VERIFY_BASE`).
- **#508 check (brief (A), "stop and record"):** the (A) leg passes on this base, which proves the
  gateway answers all six multipart probes as `pre-0.1` declares them (`unsupported`): no
  `unexpected-support`, no item for the human. Neither `matrix.rs` nor `capability_matrix*.rs` is
  edited (`git diff --quiet HEAD --` on all three: clean).
- **(B)(iv) class:** #937's classifier names `integrity` for one wrong byte in a 206 (the leg
  asserts `fatal: integrity on GetObjectRanged:`), as the brief expects. No item for the human.

## What I read, and one deviation from "brief only"

The brief, and — because its `Iteration 1 — carry-forward` block cites the previous attempt's code
by line (`smoke.rs:597-606`, `:634`, `:645`, `:680`, `observe.rs:155`, …) and says the full attempt
is preserved in `iteration-v1/` — the previous `patch.diff` and the review findings it was rejected
on (`review-batch.md`, `iteration-v1/check-review.md`, `check-advisory-code-review.md`, and the C5
mutants log for the missed-mutant list). I started from the iteration-1 patch (it applies cleanly on
`60e5d2c`) and changed what the carry-forward and the eight batch-review findings name; I did not
re-derive the parts no finding touched (args, client additions, lib wiring). Flagging it so the
human can judge that reading the rejected attempt was within the carry-forward's intent.

## What changed in this iteration (patched tree, `$PDCA_WORKTREE`)

All production changes are in `crates/validate/src/smoke.rs` and `crates/validate/src/smoke/observe.rs`
plus one sentence-level update of the docs paragraph; `args.rs`, `lib.rs`, `s3.rs`, `s3/verbs.rs`,
`s3/answer.rs` and `Cargo.toml` are byte-identical to iteration 1.

### Carry-forward (1): one shared absence check

- `proves_absent` `crates/validate/src/smoke.rs:790`: a key is forgotten only on a `HEAD` answer
  that is `404` **and** `Body::Empty`. `observe` reports a HEAD's empty answer as `Body::Empty` and
  nothing else; a 404 with bytes after its head (client `BodyFailed(Overrun)`) is
  `Body::Unreadable`, a cut is `Body::Cut`, so neither forgets anything.
- It asks exactly what the matrix asks of a delete's follow-up `HEAD` of a requested key (status
  404, then `no_body`: `crates/validate/src/matrix.rs:1413-1447`) and no less. I could not call the
  matrix's own `follow_up` — it is private and `matrix.rs` is off-limits — so the check is stated
  in `smoke.rs` and documented as mirroring it. Rejected alternative: get the matrix's judgment by
  classifying a synthetic one-key `DeleteObject` exercise around the follow-up. That needs a
  made-up delete answer (and for the bulk path the real `<DeleteResult>` names every key, so a
  one-key exercise fails `delete_result` for the wrong reason); a fabricated answer is the thing
  the rubric forbids.
- Used in both places: probe keys `probe_key_absent` `smoke.rs:624` (a 2xx stays `oracle`; any other
  answer, a malformed 404 included, stops the run INCONCLUSIVE via `halt`, key kept) and delete
  follow-ups `followed` `smoke.rs:681` (`:694-697`).
- Description of a non-proving answer for the halt line: `described` `smoke.rs:798`.

### Carry-forward (2): stop at the first fatal answer

- `followed` `smoke.rs:681-704`, shared by `delete_one` `:652` and `delete_many` `:666`. The delete's
  own answer is classified first with **no** follow-ups (`ends_the_run` `:723`): the missing
  follow-ups only add `Unproved` findings in the follow-up stage, so a `Fatal` from the status,
  headers or body stage, or `NoAnswer`, shows through, and then no `HEAD` is sent (`:686-689`).
  Otherwise one `HEAD` per key, and the first that does not prove its key absent is the last
  (`:699-701`); then the whole exercise is judged.
- Chosen boundary: stop after the first follow-up that does not prove its key absent, not only
  after a *fatal* one. A follow-up that got no answer would otherwise cost one client deadline per
  remaining key before the run could report, which is the delay the review named.
- A delete answer that is only *unsettled* (e.g. a `<DeleteResult>` cut mid-body) still gets its
  follow-ups: they are read-only, and a clean 404 lets the run forget a key it really deleted. The
  exercise is then judged unsettled and the run stops INCONCLUSIVE (leg
  `d_a_delete_result_cut_after_the_deadline_…`).
- Probes were already judged one at a time (`probes` `smoke.rs:594-618`); unchanged.

### Carry-forward (3): bounded memory

- **GET cap.** `observe::fetched` `crates/validate/src/smoke/observe.rs:151` now takes `most`, the
  most bytes the answer may carry (`size` for the whole and both conditional GETs, `last - first + 1`
  for the range: `smoke.rs:541`, `:556`, and the two conditional calls below). It keeps at most
  `most + 1` bytes (`observe.rs:163-178`); once it has them it stops reading, drops the body (which
  closes the connection) and reports `Body::Cut { arrived: Bytes(first most+1 bytes) }`. The matrix
  then finds those bytes longer than the object (`object_bytes`, `matrix.rs:1279-1282`):
  `integrity`. Nothing is made up: every byte held arrived.
  Rejected: a byte budget on `ObjectBody` in `s3/body.rs`. `ObjectBody` deliberately has no budget
  (`crates/validate/src/s3/body.rs:388-390`, it streams), other scenarios will read large objects
  through it, and the bound that matters here is per-answer, which only the caller knows.
- **Sweeps folded.** `Smoke::witnesses: BTreeMap<Operation, Exercise>` `smoke.rs:453` replaces the
  `Vec<Exercise>` of every exercise. `judge` `smoke.rs:734-755` keeps the first exercise that went on
  per operation (`or_insert`, `:747`) and replaces it with the one that stopped the run (`:752`);
  every other exercise, with its object bytes, is dropped at the end of `judge`. Passes are counted
  in `passes` as before. `finish` `smoke.rs:767` hands `matrix::verdict` (unchanged) the witnesses.
  Why the verdict is the same as on the full list: every exercise but the last one judged went on
  (Pass or NotChecked), the run stops at the first that does not, and `matrix::verdict`
  (`matrix.rs:1530-1603`) proves a row whose every exercise passed — a row's further passes add
  nothing. The reviewer's other point ("classifies all those already-judged exercises again",
  old `:701`) is answered too: `finish` now re-classifies at most one exercise per operation
  (≤ 22), not every exercise of every sweep.
  Rejected: re-deriving `RunVerdict` from per-row counts in `smoke.rs`. That is a second copy of
  the verdict rule (`matrix.rs:1530-1603`, 74 lines) that could drift from the matrix; the witness
  map is one field and about ten lines in `judge`, and keeps the matrix the only judge.
- Measured (leg `e_what_a_run_holds_does_not_grow_with_its_duration`, resident set of the child
  between 2.0 s and 6.5 s of a 7 s run): with this fix +196 KiB, +32 KiB, +≤1 KiB over 54 sweeps
  (three runs); with iteration 1's production code +16.4 MiB (24 256 → 41 024 KiB, 54 sweeps); with
  only the fold mutated back to retention (CF3b below) +13.4 MiB. The leg's threshold is 4 MiB.

### Carry-forward (4): the surviving mutants that matter

- **INCONCLUSIVE after sweeps.** `Ran::verdict` and `why_inconclusive` are replaced by one
  `shortfall` `smoke.rs:959` (why a run with no fatal fact is not PASS) and the outcome match
  `smoke.rs:1036`. Each condition is now read once; the old `Verdict` enum is gone. New leg
  `d_a_delete_result_cut_after_the_deadline_is_inconclusive_with_nothing_left`
  (`smoke_loopback.rs:2045`): the relay forwards the bulk delete and returns its `<DeleteResult>`
  1.5 s late and cut in half (`Edit::CutLate`, `smoke_loopback.rs:620`, `:1075`). The run has then
  lasted its 1 s, every key is proved deleted by its 404 HEAD, and only `DeleteObjects` is
  unproved: exit 3, the outcome line `INCONCLUSIVE — DeleteObjects not proved: the <DeleteResult>
  was cut off`, `left in place: nothing`, `sweeps = 1`, nothing under the prefix.
- **Probe-key recording.** (A) now asserts, for each of the six probes that name a key, that the
  key is under the run prefix and a later HEAD of it was answered 404 by the gateway, and that
  CopyObject's `x-amz-copy-source` is `<bucket>/<a key the run PUT>` as sent
  (`smoke_loopback.rs:1485-1533`). (B)(i) asserts `<run-id>/s1/probe-CopyObject` is listed as left in
  place, the outcome line `smoke FAIL — unexpected-support on CopyObject: answered 200`, and that the
  CopyObject is the last request (`smoke_loopback.rs:1590-1606`).
- **Probe-bucket legs.** `d_only_no_such_bucket_or_invalid_bucket_name_lets_the_run_write`
  (`smoke_loopback.rs:2206`): `400 InvalidRequest` and `404 NoSuchKey` → exit 3, the probe bucket
  named, no write; `400 InvalidBucketName` → the run goes on, writes, exit 0.
- **Smaller ones.** `--duration +5s` and `--duration s` are usage errors (`smoke_loopback.rs:2394`;
  kills iteration 1's `args.rs:328` `||`→`&&`). `of_head`'s redundant `!value.is_empty()`
  removed (`observe.rs:31`; `parse` refuses an empty value), which removes that mutant rather than
  testing around it. `fetched`'s `held.is_empty()` guard is gone (`observe.rs:180`, an empty body is
  `Bytes(vec![])`, which every matrix check reads as it reads `Empty`).
- **Left as equivalent / not killed (with reason):** `HeadSeen::name` (never observed);
  the range's `size / 4` → `size % 4` (still an in-range span that tests the row; asserting the
  exact span would pin an implementation constant); `other_tag`'s `==` (only differs when the
  object's ETag equals the constant); `of_answer`'s empty-body guard (every matrix check reads
  empty `Bytes` and `Empty` alike, and any 2xx to a probe is `unexpected-support` whatever its
  body); `observe::listing`'s `!=` (differs only for a listing page answered with a 2xx other than
  200); `shortfall`'s `elapsed < duration` as `==`/`<=` (the sweep loop never ends early without a
  stop, so a short run always has an earlier reason). The `halt` reason is also always paired with
  a key left recorded, so `halt` first vs `left` first only changes which reason is printed.

### Batch-review findings (T4, iteration 1) → fix

All eight are fixed; none is recorded-rejected.

| Finding (iteration-1 line) | Fix |
|---|---|
| `smoke.rs:680` / `:674` / `:680` (×3) sweeps retain exercises and bodies | witnesses + counts, `smoke.rs:453`, `:734-755`, `:767` |
| `observe.rs:155` unbounded GET accumulator | `most` cap, `observe.rs:151-178` |
| `smoke.rs:593` / `:599` / `:601` probe HEAD status-only absence | `proves_absent` `smoke.rs:790`, used at `:626` |
| `smoke.rs:648` delete answers judged after all follow-ups | `followed` `smoke.rs:681-704` |

### Report wording

The left-in-place header now says the run "sent nothing more for it, so it is left in place and
may still be on the endpoint" (`smoke.rs:1116-1118`): a key whose delete was refused or not proved
may in fact be gone, and the report should not claim it is there.

### Docs

`docs/design/architecture/05-building-block-view.md:307` (the paragraph iteration 1 added after
the `validate` paragraph; line 305 is untouched): the delete/follow-up order, the 404-with-no-body
rule after a delete and a probe alike, "judged before the next request is sent", and one sentence
on bounded memory. No new flag, port or field in this iteration.

## Tests

`crates/validate/tests/smoke_loopback.rs` (NEW, 2429 lines; copied to the bundle root as
`smoke_loopback.rs` and to `crates/validate/tests/smoke_loopback.rs` in the bundle). 23 legs, each
driving the real binary against the in-process gateway, most through the recording relay.

New relay abilities: `Exchange::delivered` (`:604`, whether every byte of the answer reached the
client's socket, polled by `Relay::delivered` `:697`); `Act::Flood` (head, then N zero bytes for as
long as the client reads); `Edit::CutLate` (delay, then head + half the body). New helpers
`assert_last` `:1201` (nothing after the answer that ended the run), `position` `:1214`,
`assert_still_there_and_listed` `:1223`, `malformed_404` `:1248`, and `run_watched` `:384` with
`resident_set_kib` `:440` (Linux `/proc/<pid>/status`).

New legs this iteration:

| Leg | What it pins |
|---|---|
| `b_a_get_body_past_the_object_is_integrity_and_read_no_further` `:1690` | 64 MiB correctly framed body to the first whole GET: FAIL `integrity` on GetObject, the relay could **not** deliver it all, nothing after it, objects kept and listed |
| `d_a_malformed_404_after_a_faked_delete_…` `:1892` | faked bulk delete then 404+junk HEADs: FAIL `protocol` on DeleteObjects, exactly one HEAD after the POST, every key still there and listed, never "nothing left"; same for a faked single DELETE |
| `d_a_malformed_404_never_proves_a_probe_key_absent` `:1966` | 404+junk to the HEAD of `probe-CopyObject`: INCONCLUSIVE naming the key and the malformed answer, that HEAD is the last request, key listed |
| `d_a_fatal_delete_answer_gets_no_follow_up` `:2002` | bulk and single delete answered 500 `InternalError`: FAIL `protocol`, the delete is the last request, keys still there and listed |
| `d_a_delete_result_cut_after_the_deadline_…` `:2045` | INCONCLUSIVE after sweeps (above) |
| `d_only_no_such_bucket_or_invalid_bucket_name_lets_the_run_write` `:2206` | probe-bucket answers (above) |
| `e_what_a_run_holds_does_not_grow_with_its_duration` `:2356` (Linux only) | resident set grows < 4 MiB between 2.0 s and 6.5 s of a 7 s PASS run |

Changed legs: (A) probe-key and copy-source asserts; (B)(i) as above; (D) acknowledged-not-done now
asserts the single follow-up HEAD of the first key is the last request and that the outcome names
that key (`"<key>" answered 200`). The brief's "FAIL naming `oracle` for `DeleteObjects` and the keys
still present": with the stop-at-first rule the FAIL line names the first key found present (the
only one proved present); every key of the bulk delete is named in the report as left in place,
and each is asserted still on the gateway byte-identical.

### Refute-your-own-test (forced)

- **(a) Genuine red? Yes.** Production reverted to `60e5d2c` (the six tracked files checked out,
  `smoke.rs` and `smoke/` moved aside), test kept: **0 passed, 23 failed**, every one by assertion
  (exit status 3 where 0/4/2 was expected, or "the relay saw no …"), none by a build error — the
  test compiles on the base (it uses only the binary, `wyrd_validate::matrix`/`s3` types that exist
  there, and test-local relays). With
  **iteration 1's production code** and this test: 17 pass, the six carry-forward legs fail —
  flood read in full, HEADs after a 500 bulk delete (`[s1/1, s1/4096, s1/65536]`), two extra HEADs
  after the acknowledged-not-done one, two after the malformed 404, a malformed 404 to a probe key
  giving exit 0, and memory 24 256 → 41 024 KiB. Then each targeted mutation below.
- **(b) Production path? Yes.** Every leg spawns `env!("CARGO_BIN_EXE_wyrd-validate")`, the real
  binary, against a real `S3Gateway` (redb + `MemCoordination` + `FsChunkStore`) on loopback. No
  smoke code is copied or mocked; the relay only forwards, edits or answers on the wire.
- **(c) Fixture includes the fault? Yes.** Each fault is injected on the wire by the relay and the
  test asserts the relay actually saw/served it (`position(...)` panics if not; `e.by == By::Relay`
  where the relay answered): the faked `<DeleteResult>`, the 500s, the malformed 404s, the 64 MiB
  flood (and that it was **not** delivered), the late cut, the probe-bucket error answers. The
  memory leg runs against the real gateway with no relay, so its sweeps are real.

### Demonstrated reds (brief items 1-13, plus the carry-forward), on this patch

Each: one exact-string mutation of production, the named leg run through `cargo test -p
wyrd-validate --test smoke_loopback <leg>` under `timeout 900`, then the file restored by a
scratch script (removed with the scratch dir; the results are this table). All 31 runs went red
on an assertion; none was a build failure.

| # | Mutation | Leg | Red by |
|---|---|---|---|
| 1 | `delete_many` forgets every `<Deleted>` key of the result | (D) acknowledged-not-done | `left in place: "smoke-d-ack/s1/1"` not in the output |
| 2 | `PROBE_BUCKET_STEM` = `wyrd-validate-probe-` (valid name) | (D) bucket probes, both runs | "the probe named \"wyrd-validate-probe-5029…\", which S3's bucket-naming rules allow" (and `…af35…` for DeleteBucket) |
| 3 | PutObject's verdict ignored (`let _ = self.judge(…)`) | (D) malformed ETag | "the malformed tag was sent back: If-None-Match \"*\"" |
| 4 | `observe::answered` reads a body failure as no answer | (B)(ii) | exit status |
| 5 | `--scenario` check never refuses | (E) | `--scenario endurance`: exit status |
| 6 | `'d'` = `24 + 60 * 60` | (E) | "--duration 1d is not echoed as 86400 s" |
| 7 | `+git.unknown` rewritten to `+git.0` before selection | (C) | `Server "0.0.0+git.unknown"`: exit status |
| 8 | occupied-prefix entry ignored | (D) occupied prefix | exit status |
| 9 | loop stops after one sweep | (E) duration | exit status (INCONCLUSIVE, short run) |
| 9b | 9 plus the elapsed check removed from `shortfall` | (E) duration | "the run stated 0.2 s of the 2 s asked" |
| 10 | whole-GET expected bytes replaced by the received ones when lengths match | (B)(iii) | exit status |
| 11 | single DELETE never sent, every key by bulk delete | (A) | exit status (DeleteObject not exercised) |
| 12 | ranged expected span replaced by the received span when lengths match | (B)(iv) | exit status |
| 13 | `probe_bucket_absent` returns `Ok` without a request | (D) absence check | "the run listed no probe bucket" |
| CF1 | `proves_absent` reads the status only | probe-key 404; faked-delete 404 | probe leg exit status 0; requests after the malformed HEAD |
| CF2a | delete answer not judged before follow-ups | fatal delete answer | HEADs after the 500 `POST ?delete` |
| CF2b | follow-ups go on past one that did not prove absence | acknowledged-not-done; faked-delete 404 | requests after the answer that ended the run |
| CF3a | GET body read without a bound | flood | "the client read all 67108864 bytes …" |
| CF3b | every passing exercise retained (`mem::forget` of a clone) | memory | "grew from 22924 KiB to 36596 KiB over 48 sweeps" |
| CF4a | probe keys never recorded | (A); (B)(i) | "no HEAD of \"smoke-a/s1/probe-CopyObject\" … answered 404"; `probe-CopyObject` not left in place |
| CF4b | `400 InvalidBucketName` refused, others accepted | probe-bucket answers | `400 InvalidRequest`: exit status |
| CF4c | an unproved row's reason dropped | cut after deadline | "the outcome does not say why" |
| CF4d | an unproved row not taken as a reason | cut after deadline | "the outcome does not say why" |
| CF4e | keys-left check inverted | (A) | exit status |
| CF4f | `--duration` digit check `||`→`&&` | (E) | `--duration +5s`: exit status |
| CF4g | CopyObject copies from a key the run did not write | (A) | "CopyObject copies from \"validate/xyzzy\" …" |

## Gates run here (target's own tools)

- `cargo fmt --all -- --check`: clean (formatter run over every touched file).
- `cargo clippy -p wyrd-validate --all-targets`: clean (`[workspace.lints.rust] warnings = "deny"`).
- `typos`: clean (one hit, "HEADed", reworded).
- `python3 docs/publishing/tools/lint_docs.py`: clean; `render_site.py --check`: 101 pages, link
  audit OK.
- `cargo test -p wyrd-validate`: every target green — lib 7, capability_matrix 30,
  capability_matrix_required 42, **cli_surface 21 (unmodified)**, payload_and_sizes 26,
  s3_client_nonconforming_responses 28, s3_client_roundtrip 15, s3_client_smoke_verbs 55,
  s3_client_upload_peers 12, **smoke_loopback 23**. smoke_loopback re-run three more times: green
  each time (7.2 s).
- Not run here: the full `cargo xtask ci` (workspace build/test incl. DST, cargo-deny, conformance).
  Check runs it; this patch touches only `crates/validate/` and one docs file.

## For the human

- No new external dependency; `typos` and the docs renderer were present. No NEEDS-HUMAN marker.
- The two ⚑ items in the brief (exclusive use of `<run-id>/`; the probe-bucket absence check added
  to the decided design) are unchanged by this iteration.
- The memory leg is Linux-only (`#[cfg(target_os = "linux")]`, reads `/proc`) and takes 7 s. Its
  margin: ≤ 0.2 MiB growth with the fix vs ≥ 13 MiB without, against a 4 MiB threshold. On a much
  slower host the red would weaken (fewer sweeps in the window); the green does not.
- The flood leg's red allocates 64 MiB in the child (only when the cap is missing).
