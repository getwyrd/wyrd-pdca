# validate: the smoke scenario — the matrix run against a live endpoint, touching only what it wrote (743.3)

> Do reads ONLY this file. Plan of record: proposal 0017,
> `docs/design/proposals/draft/0017-blackbox-validation-tool.md`: §3 (`0017:188-275`), §7
> (`0017:482-524`), §8's `smoke` row and scale rules (`0017:526-561`), §15 *Safety*
> (from `0017:782`; ownership `:791-837`). Third child of #743; builds on 743.1 (the matrix) and 743.2 (the verbs).
> Siblings: 743.1 = #937 (the matrix), 743.2 = #938 (the client verbs), 743.3 = #939 (smoke).

- **Slug:** validate-smoke-scenario
- **Track:** blackbox
- **Kind:** enhancement
- **Defect:** `wyrd-validate` resolves its configuration and always exits INCONCLUSIVE
  (`crates/validate/src/lib.rs:132-160`): no scenario runs. The in-tree test
  `crates/server/tests/s3_copy_object_guard.rs:175` already proves this tree's gateway refuses
  `CopyObject`. What is missing is a check an operator runs against a **deployed** endpoint,
  keyed to the version it reports, covering every unsupported operation and every required
  one. That is `smoke`. It is also the first part of the tool that writes and deletes on
  someone else's storage, so it must never delete, overwrite or change anything it did not
  write in this run. The first attempt broke that three ways at Check: it could delete a
  bucket it did not own, it reported PASS and "nothing left" after a bulk delete that was
  acknowledged but not done, and it accepted and reused a malformed `ETag`.
- **Success criterion:** the NEW file `crates/validate/tests/smoke_loopback.rs` passes. Every
  leg drives the **real binary** (`env!("CARGO_BIN_EXE_wyrd-validate")`) or the existing
  `wyrd_validate::run` (`lib.rs:132`, signature unchanged) against an in-process Wyrd gateway
  with the test's buckets seeded, through a recording relay where a leg must see or change the
  wire; `--workers 1` and a short `--duration` (e.g. `1s`) unless the leg says otherwise.
  - **(A) PASS against loopback.** Gateway `server_version` `0.0.0+git.<sha>`: exit 0; the
    summary names every `required` and `unsupported` row of `pre-0.1` with its passes; the relay
    saw every unsupported operation's request, `CopyObject` included, answered as declared;
    afterwards nothing is under `<run-id>/` and no key outside it was written or changed.
    **The relay also saw every required row's request, in each wire form the row covers,
    answered by the gateway** (added 2026-10-23; the rows are #937's, the forms 0017 §3's,
    `0017:205-210`): a `PUT` of a key under `<run-id>/`; a whole `GET` with no `Range`, 200; a
    `GET` with `Range: bytes=a-b`, 206; a `GET` with `If-None-Match` equal to the object's
    `ETag`, 304, and one with a different strong tag, 200; a `HEAD`, 200; a single-object
    `DELETE /<bucket>/<run-id>/…` with no query, 204, then a `HEAD` of that key, 404; a
    `POST /<bucket>?delete`, 200, then a `HEAD` of each key it named, 404; a `ListObjectsV2`
    (`list-type=2`) and a v1 `ListObjects` (no `list-type`) under `prefix=<run-id>/`, each
    200. The test asserts each form from the relay's own record, not from the summary: a run
    that skips one (for example one that cleans up only by bulk delete) fails (A) even when
    its summary prints a pass for that row.
    **This slice never edits the matrix** (revised 2026-10-22): the six multipart rows are
    whatever #937's `pre-0.1` declares on your base. #937 records the gateway on its base, and
    #508 moves the rows when it routes the verbs (`results/issue_508/brief.md`, *Scope*). If
    your base has #508 (the gateway answers the multipart forms) while those rows still say
    `unsupported`, (A) fails with `unexpected-support`, and that is the matrix doing its job:
    stop and record it in `build-notes.md` as an item for the human. Do not edit `matrix.rs`
    or `capability_matrix.rs`, and never weaken the classifier to make (A) pass.
  - **(B) A wrong success fails the run.** (i) The relay answers `CopyObject` itself with a 200
    and a `<CopyObjectResult>`: exit with the FAIL status (new, distinct from 0–3), naming
    `unexpected-support` for `CopyObject`. (ii) The relay answers `GetBucketLocation` with a
    200 head and cuts the connection mid-body: still FAIL, `unexpected-support`, never
    INCONCLUSIVE. (`GetBucketLocation` is `unsupported (#511)` in `pre-0.1` whether or not #508
    is on the base; a multipart operation here would stop being unsupported when #508 lands.)
    (iii) **Wrong bytes fail the run** (added 2026-10-22). The relay changes one byte of the
    whole-object GET body and keeps the status, `Content-Length` and every header as the
    gateway sent them. FAIL naming `integrity` for `GetObject`. 0017 makes `integrity` "fatal —
    stop, preserve state and the object" (`0017:489`), so after it the run sends no further
    request: the affected object is still on the gateway, byte-identical to what the run PUT,
    and it is listed as left in place with every other recorded key. (The gateway sends no
    response checksum on GET, so nothing but smoke's own comparison can catch this.)
    (iv) **Wrong bytes in a range fail the run** (added 2026-10-23; 0017 checks "every `Range`
    slice", `0017:407`). The relay changes one byte of a 206 body and keeps the status,
    `Content-Range`, `Content-Length` and every other header as the gateway sent them: FAIL
    naming `integrity` for the ranged `GetObject` (`0017:489`, "bytes … differ"), with the
    same stop-and-preserve rule as (iii). If #937's classifier on your base names another
    fatal class for that answer, assert that class and record it in `build-notes.md` as an
    item for the human; do not edit the matrix.
  - **(C) The version source (decided).** A `Server: wyrd/0.0.0+git.<sha>` header is used and
    the echo says `(from Server header)`. `--server-version` wins over it and the echo says
    `(given)`. With `wyrd/unknown`, `wyrd/0.0.0+git.unknown`, `wyrd/0.0.0+git.unknown.dirty`, or
    no `Server` header, and no flag: INCONCLUSIVE (exit 3) naming `--server-version`, no
    mutating request sent. `--server-version banana`: usage status (2) naming the flag, no
    connection opened. `--server-version 9.0.0` (matches no profile): INCONCLUSIVE naming the
    version, no mutating request.
  - **(D) It touches only what it wrote in this run** (0017 §15):
    - **Occupied prefix** (`0017:791-794`): with one object planted under `<run-id>/`, exit 2
      naming the prefix and `--run-id`; no mutating request; the planted object is
      byte-identical and still the only key there.
    - **Acknowledged, not done** (sign-off red): the relay answers `POST ?delete` with a
      well-formed `<DeleteResult>` listing every requested key under `<Deleted>` and does not
      forward it. FAIL naming `oracle` for `DeleteObjects` and the keys still present; the
      report lists them as left in place and never says nothing was left; they are in fact
      still there.
    - **Bucket probes (decided; sign-off red), one verb per run** (revised 2026-10-23:
      `unexpected-support` is fatal, `0017:491`, so with both verbs faked in one run the first
      probe would end it and the second path would go untested). Two runs. In the first the
      relay answers `CreateBucket` with 2xx, as a server implementing it would, and forwards
      everything else to the gateway; in the second it does the same for `DeleteBucket` only.
      In each run: the relay recorded that verb's request (the test fails if the targeted verb
      never reached it); the run FAILs naming `unexpected-support` for that verb; the name the
      request carried breaks S3's bucket-naming rules and is not `--bucket`; and the test's
      buckets (`--bucket` and a second, pre-existing one holding an object) still exist with
      their objects byte-identical. A run whose `--bucket` equals the name its bucket probes
      would use exits 2 before any request.
    - **Probe-bucket absence check (sign-off red; added 2026-10-23):** before any write, the
      run lists the probe name (`ListObjectsV2`, `max-keys=1`, from a client bound to that
      name; the client binds one bucket, `crates/validate/src/s3.rs:122`, `:164`). Only
      `404 NoSuchBucket` or `400 InvalidBucketName` lets it go on. With the relay answering
      that listing `200` with an empty `ListBucketResult`: INCONCLUSIVE (exit 3) naming the
      probe bucket; the relay saw that listing and no `PUT`, `POST` or `DELETE` at all. (The
      base binary sends no request, so the recorded listing keeps this leg red pre-fix even
      though the base also exits 3.)
    - **Malformed ETag (sign-off red):** the relay rewrites the `ETag` on PUT and HEAD answers
      to `*` (one run) and to the unquoted `bare-etag` (another): FAIL naming `protocol` for
      `PutObject`; the relay saw no `If-None-Match` carrying `*` or the malformed value.
    - **Conditional negative control (decided):** the relay answers every `If-None-Match` GET
      with 304: FAIL naming `protocol` for the non-matching conditional GET.
    - On any FAIL, every key the run wrote and did not prove deleted is listed and left in place.
  - **(E) Scale and arguments** (`0017:528-531`, `:555-561`). Smoke repeats its sweep until
    `--duration` has elapsed (at least one full sweep; a sweep running at the deadline
    finishes). `--duration 2s`: PASS, the summary states sweeps and elapsed time, elapsed ≥ 2 s.
    `--workers` other than `1`: INCONCLUSIVE (exit 3) naming `--workers`, after the
    configuration echo and before any request (the relay sees none). `--duration 7x`: usage
    status naming the flag. The units `s`, `m`, `h`, `d` each parse to the right number of
    seconds, shown in the echo, checked with `--workers 7` so nothing is sent (`1d` is 86400,
    `2h` is 7200). `--scenario endurance`: usage status naming the flag and the scenarios that
    exist (`smoke`), no connection. `crates/validate/tests/cli_surface.rs` passes
    **unmodified**: its `--workers 7` (`cli_surface.rs:30`) now ends INCONCLUSIVE before any
    request, keeping those tests off the network.
- **Falsifiability:** RED is reachable on C4-verify itself, not only by code-reading. The test
  file uses only the binary, the existing `run`, test-local relays and the gateway, so it
  compiles on this slice's base (the integration line plus 743.1 and 743.2). With production
  reverted, the base binary exits 3 for every run, so (A)'s exit-0 and every FAIL-status
  assertion go red: a real red→green. Every fault is a relay on `127.0.0.1`; no Docker.
- **Invariant to restore:** the tool never removes, overwrites or changes a byte or a bucket it
  did not create in this run, and never reports a result its answers do not prove. **For keys,
  this holds on one stated assumption: the run prefix `<run-id>/` is used by this run alone
  while it runs** (revised 2026-10-22). The occupied-prefix check proves only that nothing was
  under the prefix when the run started; 0017 claims exactly that and nothing more
  (`0017:791-794`, `:802-805`). A writer that enters the prefix after the check cannot be
  detected: the client's PUT sends no conditional-create header
  (`crates/validate/src/s3.rs:236-247` on the line), and the gateway evaluates preconditions
  only on GET and HEAD (`crates/gateway-s3/src/lib.rs:2478`, `:2579`), so a run could
  overwrite that key and later delete it. `--run-id` is required and never defaulted
  (`crates/validate/src/args.rs:26-30`), so picking one no other client writes under is the
  operator's half of the contract. The docs paragraph states the assumption, and nothing in
  the summary claims more. **For buckets, it holds on a second stated assumption: no bucket by
  the probe name appears on the endpoint while the run runs** (revised 2026-10-23; the earlier
  text said such a bucket "cannot exist", which S3's naming rules do not prove for every
  target). On Wyrd a bucket exists when its `bucket:<name>` record does
  (`crates/server/src/lib.rs:746-758`), that record's key takes any name
  (`crates/core/src/metadata.rs:48-53`), and the gateway refuses a bucket name only for a `/`
  (`crates/gateway-s3/src/lib.rs:1887-1893`). So the forbidden name is the first layer, for a
  conforming endpoint, and the absence check is the second: before any write the run confirms
  that a listing of the probe name answers `404 NoSuchBucket` (as Wyrd answers for a name with
  no record, `crates/gateway-s3/src/lib.rs:935-944`) or `400 InvalidBucketName`, and sends no
  bucket probe otherwise. What the check cannot see is a bucket by that name created after
  it; the docs paragraph states that assumption beside the prefix one. Sources:
  0017 §15, "Ownership may under-approximate. It must never over-approximate." (`0017:831`),
  membership not name shape (`0017:811-816`), occupied prefix (`0017:791-794`); #754's invariant
  ("never removes a byte it did not write"); the vacuity rule (`0017:555-561`).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1005, 1006, 955, 956, 744, 853
- **Conflicts with:**
- **Ordering note:** 743.1 (the matrix) and 743.2 (the verbs) are its inputs. **743.2 (#938) was
  split on 2026-10-23** into #955 (the reply-capture core, HEAD, ranged and conditional GET,
  both listings) and #956 (bulk delete, the unsupported-operation probes, the client's own
  endpoint resolution; builds on #955). `Depends on` names both children rather than #938: the
  driver does not re-point a dependent of a split parent at its children
  (`src/pdca_harness/flow.py:1615-1619`), so naming #938 would let this slice share a wave with
  them (human decision, #938 Plan session). The verbs' types are as #938's brief and its
  iteration-v3 salvage name them, now shipped across the two children. #744 gives the
  payloads it sends and is the last slice to edit `args.rs` and `lib.rs`; #853 gives the
  response reading. Both are COMPLETE, but their code is **not on `main`** (PRs #931 and #934
  are open). It is on the integration line of the run that split #743,
  `pdca-integration/main-r42c5348f203d` (tip `582da99`: #744 folded as `61e5341`, #853 as
  `582da99`, on `main` `4bac538`), and every `crates/validate/` citation here is to that line
  (re-checked 2026-10-22). Outside that run it is held until PRs #931 and #934 merge into
  `main`, or until 744 and 853 are named in the same `pdca flow` command
  (`src/pdca_harness/flow.py:755-760`). Do records its base commit in `build-notes.md`.
- **Scope:** the `smoke` scenario and its runner; mapping the client's results onto the
  matrix's observations; `--server-version` (optional, joining #744's optional flags) and
  reading the `Server` header; typing `--duration`, `--workers` and `--scenario` for smoke; the
  FAIL exit status; the first-writer ownership minimum (refuse an occupied run prefix; delete
  only what this run wrote and recorded, and forget a key only once its absence is proved;
  bucket probes that cannot touch an existing bucket or `--bucket`, sent only after the
  probe-bucket absence check); `lib.rs` and `main.rs`
  wiring and the module doc's "#743" sentence (`lib.rs:4-11`); the `Cargo.toml` description;
  the docs; the test file. / out of scope:
  - `--allow-non-empty`, forced cleanup-off, orphan sets, delete-time verification beyond this
    run's own record (#754); `--dry-run` (#755); worker pools (#749);
  - authentication vectors and #491's known-open handling (#745), although 0017 turns them on
    for smoke;
  - the cross-sweep oracle, event stream and verdict artifact (#746, #747, #764); MinIO (#751);
    other scenarios;
  - **every size class** (`0017:535` asks for it): smoke sends #744's payloads at a few small
    sizes (at most one chunk), carried from the 2026-10-20 brief. #744's classes reach the
    single-PUT limit (about 158 MiB at default tuning) and large objects are #761's;
  - any gateway change; any `wyrd-*` crate in `[dependencies]`; `deny*.toml`; a
    `[dev-dependencies]` entry the test needs that 743.2 did not add (the red leg reverts
    `Cargo.toml`, so the test would not compile).
- **Difficulty:** high
- **Size budget:** accepted — sizer measured ~100 KB / 8 files from the v5 patch, under budget; the x2 brief-estimate scaling doesn't apply to a measured patch. Sign-off notes at v2 and v4: do not re-split.
- **Do model:** opus
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/validate/tests/smoke_loopback.rs` (NEW)
- **Verification posture:** default: a flippable red→green on C4-verify (see Falsifiability).
  Do confirms it before handing off: revert production, keep the test, show it fails by
  assertion (exit 3 against an expected 0 or FAIL status), not by a compile error.
  **Demonstrated reds (required, in `build-notes.md`):** (1) bulk-deleted keys dropped from the
  run's record on the document alone → (D) acknowledged-not-done; (2) bucket probes naming a
  valid derived name → (D) bucket probes, both runs; (3) a `*` ETag accepted and reused → (D) malformed
  ETag; (4) the 2xx head dropped on a cut body → (B)(ii); (5) the `--scenario` check removed →
  (E); (6) a day computed as `24 + 60 * 60` seconds → (E); (7) `+git.unknown` accepted as a
  version → (C); (8) the occupied-prefix check removed → (D); (9) `--duration` ignored (one
  sweep, then PASS) → (E); (10) the whole-GET check comparing length only, not bytes →
  (B)(iii); (11) the single-object `DELETE` left out of the sweep (cleanup by bulk delete
  only) → (A); (12) the ranged-GET check comparing length only, not bytes → (B)(iv); (13) the
  probe-bucket absence check removed → (D) absence check.
- **Production reach:** the binary runs smoke for real; the test drives that binary. No Wyrd
  server code changes.
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  - **Peer, gateway:** `start_gateway_with_chunk`,
    `crates/validate/tests/s3_client_roundtrip.rs:323-350`; set `server_version` on its
    `S3Config` (`crates/gateway-s3/src/lib.rs:111-116`); seed bucket markers as `seed_bucket`
    does, `crates/server/tests/s3_list_objects.rs:82-88`.
  - **Peer, relay:** `Downstream` and `relay_connection`,
    `crates/validate/tests/s3_client_roundtrip.rs:465-477`, `:699`.
  - **The `Server` header:** value built at `crates/gateway-s3/src/lib.rs:126-145`, sent at
    `:1697-1699`; default `wyrd/unknown` at `:121`.
  - **Exit statuses** `crates/validate/src/lib.rs:43-54` (0–3 taken: FAIL needs its own);
    `run` `:132-160`; flags `crates/validate/src/args.rs:31-50`, `parse` `:162`.
  - **Docs currency** (`AGENTS.md:154-157`, a new CLI flag): add a **new paragraph** after the
    `validate` paragraph, `docs/design/architecture/05-building-block-view.md:297`, covering the
    matrix and its version keying, `smoke`, the ownership rules (including the exclusive-use
    assumption on `<run-id>/` and the probe-bucket assumption with its absence check, see
    *Invariant*) and the exit statuses. Do not
    rewrite line 297 itself: it is one 8.9 KB line, and rewriting it costs about 20 KB of diff.
- **Prior-art check (triage cycles):** searched by path `crates/validate/`,
  `docs/design/architecture/05-building-block-view.md` across merged, open and closed-unmerged
  PRs (2026-10-22): merged #845, #849, #859, #860, #865, #886; open #931, #934; closed-unmerged:
  none. No scenario code exists. The rejected first attempt's `smoke.rs` is the source of the
  three sign-off defects named in (D).
- **Disposition hint:** new-feature

Plan-review response (2026-10-22): all three findings are addressed in place. (1) Ownership:
the reviewer is right that one emptiness check cannot keep out a writer that arrives later, and
this gateway cannot enforce a conditional create (PUT reads no preconditions, `lib.rs:2478`,
`:2579` are GET and HEAD only). The invariant now states the exclusive-use assumption on
`<run-id>/` that 0017's guard already rests on, and the docs must state it too. ⚑ Human: an
enforced guarantee needs conditional-create support in the gateway, which is outside this
slice; file an issue if the assumption is not acceptable. (2) New (B)(iii): a relay flips one
GET byte with status, length and headers intact; the run FAILs with `integrity`, stops, and
leaves the object in place. (3) This slice no longer edits the matrix at all; a #508 mismatch
is reported to the human, and (B)(ii) uses `GetBucketLocation`, which stays unsupported whether
or not #508 lands. The in-place `pre-0.1` rule itself is #937's 0017 §3 amendment
(`results/issue_743/split-proposal.md:207-210`, not marked decided there), so the human
confirms it at #937's sign-off.

Plan-review response (2026-10-23): all three findings are addressed in place. (1) Bucket
safety: the reviewer is right that "cannot exist" was not proved for this target. Wyrd holds a
bucket as a `bucket:<name>` record with any name and refuses a bucket name only for `/`. The
invariant now states a second assumption (no bucket by the probe name appears during the
run), and a new read-only absence check before any write enforces the rest: a listing of the
probe name must answer `404 NoSuchBucket` or `400 InvalidBucketName`, else INCONCLUSIVE with
no write sent (new (D) leg, red 13). ⚑ Human: this adds a guard to the decided bucket-probe
design without changing the forbidden-name choice; veto it at sign-off if unwanted. (2)
Required coverage: (A) now asserts from the relay's record that every required row's wire
form was sent and answered (single `DELETE` with its follow-up `HEAD`, ranged GET, both
conditional GETs, v1 and v2 listings, bulk delete with its `HEAD`s), red 11; new (B)(iv)
flips one byte of a 206 body and expects `integrity`, red 12. (3) Bucket fault leg: split
into one run per verb, each asserting the targeted verb reached the relay, its name, and that
the test's buckets survived; red 2 covers both runs.

## Design

- **Order of a run.** Parse and echo the configuration (the echo also shows the bucket-probe
  name and the parsed duration). Refuse what can be refused offline: `--workers` ≠ 1, an
  unknown `--scenario`, an unparseable `--duration` or `--server-version`, a `--bucket` equal to
  the probe name. Then one `ListObjectsV2` with `prefix=<run-id>/` and `max-keys=1`, which both
  checks the prefix is empty and reads the `Server` header. Then one `ListObjectsV2` of the
  probe name, `max-keys=1`: anything but `404 NoSuchBucket` or `400 InvalidBucketName` ends
  the run INCONCLUSIVE naming the probe bucket. Only then send any write.
- **The run's record.** A key is recorded before the request that could create it, and is
  forgotten only once a `HEAD` answers 404. Cleanup deletes from that record only, never from a
  listing (`0017:811-816`). On FAIL, everything still recorded is listed and left in place.
- **Bucket probes.** `CreateBucket` and `DeleteBucket` name a bucket S3's naming rules forbid,
  never `--bucket`, and are sent only after the absence check above. Reason for the forbidden
  name: no run can prove it owns a bucket from a 2xx (S3's us-east-1 answers 200 to
  `CreateBucket` on a bucket the caller already owns), so a valid name the run "created" could
  still be someone else's. A listing does show whether a name holds a bucket right now (Wyrd
  answers `NoSuchBucket` for a name with no record), which is why the absence check exists,
  but it cannot make a 2xx prove ownership. A conforming endpoint cannot hold a bucket by a
  forbidden name; the absence check covers one that does not conform. A server that
  implements the verb answers a 2xx or an error that differs from the declared row, and the
  run FAILs.
- **`HeadBucket`, `GetBucketLocation`, `ListBuckets`** are read-only and may name `--bucket`.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle. The PR MUST NOT be marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: (1) One shared absence check: a key is dropped from the run's record only when the matrix's own follow-up judgment passes (404, no body, clean outcome). Use it in probe_key_absent (smoke.rs:597-606) and in the delete follow-ups (:659-664). Add malformed-404 relay legs, incl. fake bulk delete + 404-with-trailing-bytes -> those keys listed as left in place, never "nothing left". (2) Stop at first fatal: classify each delete answer and each follow-up HEAD before sending the next request (smoke.rs:634, :645); assert that boundary in the relay tests. (3) Bound memory: cap the streamed GET at the expected length plus enough excess-byte evidence for the matrix to reject it (observe.rs:155); fold passed sweeps into compact counts and release their payloads (smoke.rs:680, :701). (4) Kill the surviving mutants that matter: an INCONCLUSIVE-after-sweeps leg (Ran::verdict smoke.rs:861-863, why_inconclusive/unproved :878-902); probe-key recording asserts in (A) (404 HEAD of each probe key) and (B)(i) (assert_left_in_place for <run-id>/s1/probe-CopyObject) (:767-781); probe-bucket legs: 400 other code and 404 NoSuchKey -> INCONCLUSIVE with no write, 400 InvalidBucketName -> run continues (:397, :403). Stay in scope; do not edit matrix.rs or capability_matrix.rs.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  (1) One shared absence check: a key is dropped from the run's record only when the matrix's own follow-up judgment passes (404, no body, clean outcome). Use it in probe_key_absent (smoke.rs:597-606) and in the delete follow-ups (:659-664). Add malformed-404 relay legs, incl. fake bulk delete + 404-with-trailing-bytes -> those keys listed as left in place, never "nothing left".
  (2) Stop at first fatal: classify each delete answer and each follow-up HEAD before sending the next request (smoke.rs:634, :645); assert that boundary in the relay tests.
  (3) Bound memory: cap the streamed GET at the expected length plus enough excess-byte evidence for the matrix to reject it (observe.rs:155); fold passed sweeps into compact counts and release their payloads (smoke.rs:680, :701).
  (4) Kill the surviving mutants that matter: an INCONCLUSIVE-after-sweeps leg (Ran::verdict smoke.rs:861-863, why_inconclusive/unproved :878-902); probe-key recording asserts in (A) (404 HEAD of each probe key) and (B)(i) (assert_left_in_place for <run-id>/s1/probe-CopyObject) (:767-781); probe-bucket legs: 400 other code and 404 NoSuchKey -> INCONCLUSIVE with no write, 400 InvalidBucketName -> run continues (:397, :403).
  Stay in scope; do not edit matrix.rs or capability_matrix.rs.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 139 mutants tested in 29m: 29 missed, 68 caught, 38 unviable, 4 timeouts
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Ownership safety held this round (T4 0 blocking, adversary could not write outside the run); what remains is FAIL evidence lost to INCONCLUSIVE plus test gaps. Fix exactly these, no other scope change; do not edit matrix.rs or capability_matrix.rs: (1) Judge each listing page's status before following its continuation token, and keep earlier fatal evidence when a later page fails (smoke.rs:481/:483, observe.rs:223), for both ListObjectsV2 and v1. Relay leg: page 1 answered 201 with a continuation token, page 2 cut off -> FAIL `protocol on ListObjectsV2`, no continuation request after the 201 (reviewer-listing-probe.py reproduces it). (2) A PUT/DELETE whose head arrived and then timed out keeps that head (observe.rs:97): e.g. 500 + Content-Length 100 then stall -> FAIL `protocol`, not INCONCLUSIVE. Add that relay leg. (3) A probe key's follow-up HEAD answered 500 or 404-with-bytes is FAIL `protocol`, matching the delete follow-up (smoke.rs:643-647); update the leg at smoke_loopback.rs:1981. (4) Test legs to kill the surviving mutants: probe-key HEAD 200 -> exit 4, `oracle on CopyObject`, HEAD is the last request, key listed as left in place (smoke.rs:631); GET read-cap flood on the 64 KiB object's whole GET and on a 206, keeping the !relay.delivered assertion (observe.rs:168, smoke.rs:556); a ListObjectsV2 page rewritten to 203 -> FAIL `protocol` (observe.rs:211). Do NOT re-split: it is converging (8 blocking -> 0); the prefix and probe-bucket assumptions are accepted as stated deployment conditions.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Ownership safety held this round (T4 0 blocking, adversary could not write outside the run); what remains is FAIL evidence lost to INCONCLUSIVE plus test gaps. Fix exactly these, no other scope change; do not edit matrix.rs or capability_matrix.rs:
  (1) Judge each listing page's status before following its continuation token, and keep earlier fatal evidence when a later page fails (smoke.rs:481/:483, observe.rs:223), for both ListObjectsV2 and v1. Relay leg: page 1 answered 201 with a continuation token, page 2 cut off -> FAIL `protocol on ListObjectsV2`, no continuation request after the 201 (reviewer-listing-probe.py reproduces it).
  (2) A PUT/DELETE whose head arrived and then timed out keeps that head (observe.rs:97): e.g. 500 + Content-Length 100 then stall -> FAIL `protocol`, not INCONCLUSIVE. Add that relay leg.
  (3) A probe key's follow-up HEAD answered 500 or 404-with-bytes is FAIL `protocol`, matching the delete follow-up (smoke.rs:643-647); update the leg at smoke_loopback.rs:1981.
  (4) Test legs to kill the surviving mutants: probe-key HEAD 200 -> exit 4, `oracle on CopyObject`, HEAD is the last request, key listed as left in place (smoke.rs:631); GET read-cap flood on the 64 KiB object's whole GET and on a 206, keeping the !relay.delivered assertion (observe.rs:168, smoke.rs:556); a ListObjectsV2 page rewritten to 203 -> FAIL `protocol` (observe.rs:211).
  Do NOT re-split: it is converging (8 blocking -> 0); the prefix and probe-bucket assumptions are accepted as stated deployment conditions.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 145 mutants tested in 37m: 12 missed, 91 caught, 38 unviable, 4 timeouts
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Ownership safety held again (adversary could not write outside the run); converging (8 -> 0 -> 3 blocking, the 3 reduce to 2 defects). Fix exactly these two, no other scope change; do not edit matrix.rs or capability_matrix.rs. Do NOT re-split. (1) The occupied-prefix guard listing (smoke.rs:257-258) must have its status judged as a ListObjectsV2 exercise before any further request: a 201 (or any non-200) there is FAIL `protocol`, no subsequent request, never PASS. Add a relay leg rewriting only the max-keys=1 guard listing to 201 -> exit 4, no request after it. (2) Give Pages (observe.rs:253, :261-273) the expected list. Before following a continuation token, and on a later page's Err or at the page cap, an unexpected key, a duplicate (across pages too) or a wrong size already seen ends paging and goes to the matrix as the listing -> FAIL `oracle`. Missing expected keys alone stay undecided until the last page. Add relay legs for v2 (unexpected key, duplicate, wrong size) and v1 (unexpected key), each with a cut page 2: exit 4 naming `oracle`, no continuation request, objects left in place (reviewer-probes.log / pdca-reviewer-939-probes/reviewer_cases.rs:2684 reproduce them).
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Ownership safety held again (adversary could not write outside the run); converging (8 -> 0 -> 3 blocking, the 3 reduce to 2 defects). Fix exactly these two, no other scope change; do not edit matrix.rs or capability_matrix.rs. Do NOT re-split.
  (1) The occupied-prefix guard listing (smoke.rs:257-258) must have its status judged as a ListObjectsV2 exercise before any further request: a 201 (or any non-200) there is FAIL `protocol`, no subsequent request, never PASS. Add a relay leg rewriting only the max-keys=1 guard listing to 201 -> exit 4, no request after it.
  (2) Give Pages (observe.rs:253, :261-273) the expected list. Before following a continuation token, and on a later page's Err or at the page cap, an unexpected key, a duplicate (across pages too) or a wrong size already seen ends paging and goes to the matrix as the listing -> FAIL `oracle`. Missing expected keys alone stay undecided until the last page. Add relay legs for v2 (unexpected key, duplicate, wrong size) and v1 (unexpected key), each with a cut page 2: exit 4 naming `oracle`, no continuation request, objects left in place (reviewer-probes.log / pdca-reviewer-939-probes/reviewer_cases.rs:2684 reproduce them).
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 165 mutants tested in 47m: 14 missed, 104 caught, 41 unviable, 6 timeouts
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Item 2 only (adversary finding): operator misconfiguration is reported as a server FAIL. The prefix-guard ListObjectsV2 (smoke.rs:289-306) treats any non-200 as fatal `protocol` (exit 4), so a wrong secret key / unknown access key (403) or a missing --bucket (404) exits 4, contradicting EXIT_FAIL's doc (lib.rs:64-67) and the docs paragraph (05-building-block-view.md:307), which put bad arguments/credentials under exit 2. Fix narrowly: a guard-listing 4xx <Error> whose code is AccessDenied, InvalidAccessKeyId, SignatureDoesNotMatch, NoSuchBucket or PermanentRedirect is refused (exit 2) naming the likely cause, before any write. Keep 201/203 and 5xx (and every other non-200) as FAIL `protocol`. Do not add auth-vector handling (#745 stays out of scope). Add relay/real-binary legs: wrong secret key -> exit 2, unknown access key -> exit 2, --bucket no-such-bucket -> exit 2, each with no mutating request sent; keep the existing 201-guard FAIL leg green. No other scope change: do not edit matrix.rs or capability_matrix.rs; do not re-split (size warning reviewed and overridden at sign-off); the prefix and probe-bucket assumptions remain accepted deployment conditions.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Item 2 only (adversary finding): operator misconfiguration is reported as a server FAIL. The prefix-guard ListObjectsV2 (smoke.rs:289-306) treats any non-200 as fatal `protocol` (exit 4), so a wrong secret key / unknown access key (403) or a missing --bucket (404) exits 4, contradicting EXIT_FAIL's doc (lib.rs:64-67) and the docs paragraph (05-building-block-view.md:307), which put bad arguments/credentials under exit 2.
  Fix narrowly: a guard-listing 4xx <Error> whose code is AccessDenied, InvalidAccessKeyId, SignatureDoesNotMatch, NoSuchBucket or PermanentRedirect is refused (exit 2) naming the likely cause, before any write. Keep 201/203 and 5xx (and every other non-200) as FAIL `protocol`. Do not add auth-vector handling (#745 stays out of scope).
  Add relay/real-binary legs: wrong secret key -> exit 2, unknown access key -> exit 2, --bucket no-such-bucket -> exit 2, each with no mutating request sent; keep the existing 201-guard FAIL leg green.
  No other scope change: do not edit matrix.rs or capability_matrix.rs; do not re-split (size warning reviewed and overridden at sign-off); the prefix and probe-bucket assumptions remain accepted deployment conditions.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 186 mutants tested in 49m: 14 missed, 119 caught, 49 unviable, 4 timeouts
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/validate/src/smoke/observe.rs:99`: A transport-truncated PUT response is incorrectly promoted to a correctness FAIL. After reading the entire upload, an endpoint can return `200`, a valid strong `ETag`, and `Transfer-Encoding: chunked`, then lose the connection before the empty body's terminal chunk arrives. No received fact proves a protocol violation. However, the SDK's body-read error becomes `S3Error::Unreadable` (`crates/validate/src/s3.rs:464`), and this new adapter maps it unconditionally to `Body::Unreadable`; the matrix consequently reports `protocol on PutObject` instead of INCONCLUSIVE. The adjacent timeout branch correctly preserves this distinction for a stalled connection, but not a closed one. Preserve typed transport/truncation information in the smoke-facing PUT result and map it to `Body::Cut`, retaining fatal treatment for actual malformed framing or received body bytes. Add a relay regression with a fully consumed PUT and this truncated empty chunked response; expect exit 3 and the key retained.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 199 mutants tested in 53m: 14 missed, 132 caught, 49 unviable, 4 timeouts
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 6 — carry-forward (from the previous attempt)
- Sign-off rationale: Fix exactly R1–R4 from the round-6 review. No other scope change: do not edit matrix.rs or capability_matrix.rs, do not re-split (size warning reviewed and overridden at sign-off a third time), and keep the prefix and probe-bucket assumptions as accepted deployment conditions. Ownership safety held again; keep it that way. (R1) Malformed framing that arrived is a FAIL, not a cut, on every verb. observe.rs:67 (of_body_failure) and observe.rs:235 (fetched) map every BodyFailure::Transport / BodyError::Transport (s3/answer.rs:612, s3/body.rs:494) to Body::Cut. Carry the io::ErrorKind split already used by cut_by_the_connection (s3/response.rs:269) through both paths: InvalidInput/InvalidData framing errors are FAIL protocol, while a real early close (UnexpectedEof) stays a cut and INCONCLUSIVE. Apply the same rule to PUT/DELETE: an error with no io::Error under it (e.g. the connector's State::Lost, wire.rs:218-221, :349) must not become protocol just because the PUT path read it. Add relay legs: whole GET, 206 GET and a listing page each answering `zz\r\n` chunk framing -> exit 4 naming protocol; a truncated listing/GET still -> exit 3. Keys stay in place. (R2) observe.rs:33 (of_head) must read Content-Length with the client's existing rule (s3/response.rs:151-171, decimal_length): identical comma-separated values and repeated identical lines are accepted, conflicting values are rejected. Add a leg: HEAD answering `Content-Length: 0, 0` (and N, N on a non-empty object) -> PASS. (R3) smoke.rs:210-214 (on_own_thread): do not drop the runtime implicitly after block_on; shut it down with shutdown_background() like s3.rs:653, so a stalled getaddrinfo cannot hold up the report past the connect deadline. Add a regression showing the report returns within the deadline while the resolver is stalled (the reviewer's slow-resolver.c approach, reviewer-dns.log). (R4) observe.rs:173 must not invent request_body_ended = true on a timeout. Carry the upload state recorded when the response head arrived (Upload::answered) through every way the body read can end, so an early 2xx with a strong ETag followed by a stalled body is still FAIL protocol per matrix.rs:1033. Add a leg where the relay answers the PUT early, before reading the whole upload, then stalls -> exit 4. The current relay reads the whole request first (smoke_loopback.rs:758), so it needs an early-answer mode. Still deferred for the human, NOT build work this round: the wrong --region (AuthorizationHeaderMalformed) classification and the 301 PermanentRedirect exit-2 question.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Fix exactly R1–R4 from the round-6 review. No other scope change: do not edit matrix.rs or capability_matrix.rs, do not re-split (size warning reviewed and overridden at sign-off a third time), and keep the prefix and probe-bucket assumptions as accepted deployment conditions. Ownership safety held again; keep it that way.
  (R1) Malformed framing that arrived is a FAIL, not a cut, on every verb. observe.rs:67 (of_body_failure) and observe.rs:235 (fetched) map every BodyFailure::Transport / BodyError::Transport (s3/answer.rs:612, s3/body.rs:494) to Body::Cut. Carry the io::ErrorKind split already used by cut_by_the_connection (s3/response.rs:269) through both paths: InvalidInput/InvalidData framing errors are FAIL protocol, while a real early close (UnexpectedEof) stays a cut and INCONCLUSIVE. Apply the same rule to PUT/DELETE: an error with no io::Error under it (e.g. the connector's State::Lost, wire.rs:218-221, :349) must not become protocol just because the PUT path read it. Add relay legs: whole GET, 206 GET and a listing page each answering `zz\r\n` chunk framing -> exit 4 naming protocol; a truncated listing/GET still -> exit 3. Keys stay in place.
  (R2) observe.rs:33 (of_head) must read Content-Length with the client's existing rule (s3/response.rs:151-171, decimal_length): identical comma-separated values and repeated identical lines are accepted, conflicting values are rejected. Add a leg: HEAD answering `Content-Length: 0, 0` (and N, N on a non-empty object) -> PASS.
  (R3) smoke.rs:210-214 (on_own_thread): do not drop the runtime implicitly after block_on; shut it down with shutdown_background() like s3.rs:653, so a stalled getaddrinfo cannot hold up the report past the connect deadline. Add a regression showing the report returns within the deadline while the resolver is stalled (the reviewer's slow-resolver.c approach, reviewer-dns.log).
  (R4) observe.rs:173 must not invent request_body_ended = true on a timeout. Carry the upload state recorded when the response head arrived (Upload::answered) through every way the body read can end, so an early 2xx with a strong ETag followed by a stalled body is still FAIL protocol per matrix.rs:1033. Add a leg where the relay answers the PUT early, before reading the whole upload, then stalls -> exit 4. The current relay reads the whole request first (smoke_loopback.rs:758), so it needs an early-answer mode.
  Still deferred for the human, NOT build work this round: the wrong --region (AuthorizationHeaderMalformed) classification and the 301 PermanentRedirect exit-2 question.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 225 mutants tested in 67m: 14 missed, 143 caught, 68 unviable
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- Full previous attempt preserved in `iteration-v6/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
