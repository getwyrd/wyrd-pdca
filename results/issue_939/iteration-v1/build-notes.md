# Build notes — #939 (743.3): validate `smoke`

## Base

- Worktree `$PDCA_WORKTREE` = `/home/eddie/wyrd/wyrd.pdca-wt-l0`, detached at
  **`60e5d2c`** = tip of `pdca-integration/main-rdfeb36496b2d` (bundle `stack-base` /
  `stack-base-tip`; `origin/pdca-integration/main-rdfeb36496b2d` resolves to the same commit in
  `../wyrd`). It carries main `fd64faf` (with #1005 = PR #1031 and #955 = PR #1034 merged) plus
  the integrated #956 (`a47826c`), #1006 and #1027. #744's payloads/sizes and #853's response
  reading are on it (`crates/validate/src/payload.rs`, `sizes.rs`, `s3/response.rs`).
- The brief's line citations were taken on an older line; on this base the same things sit at:
  exit statuses `crates/validate/src/lib.rs:44-55` (base), `run` `lib.rs:133-168` (base), the
  `validate` paragraph is `docs/design/architecture/05-building-block-view.md:305` (the last line
  of the file, 15.7 KB, not 8.9 KB), gateway `Server` value `crates/gateway-s3/src/lib.rs:126-145`,
  default `:121`, `S3Config::new` `:175-183`.
- **#508 check (brief (A), "stop and record"):** multipart is still refused on this base. Every
  multipart arm answers `501 NotImplemented` (`crates/gateway-s3/src/lib.rs:2256-2280`,
  `multipart_response` / `multipart_not_implemented`), and `pre-0.1` still declares the six rows
  `unsupported(#508)` (`crates/validate/src/matrix.rs:309-322`). (A) passes with no
  `unexpected-support`; no item for the human here. The matrix was not edited.
- **(B)(iv) class:** #937's classifier names `integrity` for a 206 with one wrong byte
  (`matrix.rs:1246-1303`, `object_bytes`), as the brief expects. No item for the human.

## What changed (cite: patched tree at `$PDCA_WORKTREE`)

`patch.diff`: 10 files, 7 modified + 3 new. All target-source edits are in `crates/validate/`
and the one docs file.

1. **`smoke` scenario** — new `crates/validate/src/smoke.rs` (1045 lines incl. docs):
   - `probe_bucket` `smoke.rs:88` — `wyrd-validate~probe~` + 16 hex of SHA-256(`--run-id`). The
     `~` breaks both today's S3 rules and the legacy us-east-1 rules (which allow upper case and
     `_`, so those alone would not); `~` is URI-unreserved, so it reaches the gateway unencoded.
   - `run` `smoke.rs:105` — offline refusals in the brief's order: `--workers` ≠ 1 → 3;
     `--bucket` == probe name → 2; `--server-version` selecting no profile → 3 (no request).
   - `on_own_thread` `:181` — a current-thread runtime on its own thread, so `run` keeps its
     signature and can be called from an async context (the cli tests call it from sync tests;
     `put_object` already runs each PUT on its own runtime, `s3.rs:on_own_runtime`).
   - `go` `:230` — prefix guard with one `ListObjectsV2` page, `max-keys=1` (`:242`), which also
     carries the `Server` header; `from_server_header` `:325` (exactly one field line, UTF-8,
     `wyrd/<v>`, then the matrix's own `select_reported`); `probe_bucket_absent` `:371` (only
     `404 NoSuchBucket` / `400 InvalidBucketName` pass); then the sweep loop `:306-314`.
   - `Smoke::sweep` `:453`, `object` `:499`, `probes` `:568`, `probe_key_absent` `:597`,
     `delete_one` `:631`, `delete_many` `:644`, `follow_up` `:659`, `judge` `:669`.
   - Report `:927` (stdout) and one-line outcome (stderr); `Ran::verdict` `:857`.
2. **Client results → matrix observations** — new `crates/validate/src/smoke/observe.rs`
   (238 lines). One function per client result shape (`of_answer` `:36`, `answered` `:71`,
   `put` `:107`, `deleted` `:128`, `fetched` `:142`, `listing` `:181`, `delete_result` `:209`).
   S3 errors become `error_code` + `Body::Empty`, the convention #937's own tests use for a
   refusal (`crates/validate/tests/capability_matrix.rs:65-66`).
3. **Client additions needed to report honestly** (`s3.rs` +79/−13, `s3/verbs.rs` +47,
   `s3/answer.rs` 1 line):
   - `S3Client::put_object_seen` `s3.rs:278` and `delete_object_seen` `s3.rs:383`, with a
     read-only `HeadSeen` interceptor `s3.rs:700` at `read_after_transmit`. `put_object`
     (`:269`) and `delete_object` (`:375`) now delegate and keep their signatures.
   - `get_object_fetched` `s3/verbs.rs:222` (whole GET reported as a `Fetched`, head kept) and
     `list_objects_v2_page` `s3/verbs.rs:331` (one page, never followed).
   - `Head::of` made `pub(super)` `s3/answer.rs:84`.
   - All four are `pub(crate)`: no public API growth.
4. **Arguments** (`args.rs` +131/−12): `OPTIONAL_FLAGS = ["server-version"]` `args.rs:68`
   (kept out of `TUNING_FLAGS`, whose test loops byte-count refusals over every entry,
   `tests/payload_and_sizes.rs:1112`), `SCENARIOS` `:71`, `DURATION_UNITS` `:74`, typed at
   parse `:252-263`, `duration` `:315`, `workers` `:342`, usage gains two lines `:375` (the
   first line, which `cli_surface.rs` and the dist smoke grep, is unchanged).
5. **lib.rs**: module doc's "#743" sentence replaced (`lib.rs:5-13`), `EXIT_FAIL = 4`
   `lib.rs:67`, echo gains `--server-version`, `duration-seconds`, `bucket-probe`
   (`lib.rs:96-107`), `run` hands over to `smoke::run` (`lib.rs:185`). `main.rs` needed no
   change: it already hands argv/env/stdio to `run`.
6. **Cargo.toml** description; **docs**: one new paragraph appended after line 305 of
   `05-building-block-view.md` (line 305 not rewritten, per the brief). Line 305's last sentence
   ("echoes … and exits without issuing a request; scenarios arrive with #743") is now stale;
   the new paragraph opens by saying so, which costs 1 line instead of a ~31 KB rewrite of
   line 305.

## Why the client additions, and the rejected cheaper option

The matrix's `PutObject`, `GetObject` and `DeleteObject` rows check the **status** (200 / 200 /
204), `Content-Length` and headers (`matrix.rs:1028-1094`). The existing verbs return only
`PutOutcome { etag }`, an `ObjectBody`, and `()`: the SDK calls any 2xx a success, so a 201 or a
200-for-a-DELETE is invisible. The cheaper option was to map every success to
`Response::new(200)` (PUT/GET) or `Response::new(204)` (DELETE) in `observe.rs` — zero client
lines, about 6 lines in `observe.rs`. Rejected: it fabricates a fact the client never measured,
so a server answering `201` to a PUT or `200` to a DELETE would pass a row whose whole check is
"the defined status". That is exactly "reports a result its answers do not prove" (the brief's
invariant) and the rubric's "never fabricated" class. The honest version costs +79/−13 in
`s3.rs` and +47 in `verbs.rs`, all `pub(crate)`, no change to any existing signature (checked:
`tests/s3_client_upload_peers.rs:1364` builds `PutOutcome { etag: None }` literally, so adding a
field to `PutOutcome` instead would have broken that file).

`list_objects_v2_page`: `list_objects_v2(prefix, 1)` follows every continuation (up to 100
pages), so the "one ListObjectsV2 with max-keys=1" guard of 0017 §15 would become up to 100
requests on an occupied prefix. 22 lines in `verbs.rs` make it one request.

## Design choices worth the human's eye

- **Stop rule:** the run stops at the first exercise that is not `Pass` (fatal → FAIL;
  `NoAnswer`/`Unsettled` → INCONCLUSIVE) and sends nothing more; nothing is deleted after that.
  Simple, and it gives (B)(iii)/(iv)'s "no further request" for every fatal class, not only
  `integrity`. Consequence: a FAIL report lists every row not yet reached as `unproved: … not
  exercised`. Verbose but true.
- **Probe keys:** every key a probe names (`<run-id>/s<n>/probe-<Operation>`) is recorded before
  the probe and proved absent by a `HEAD` after the probes (6 extra HEADs per sweep). A 2xx there
  is reported as `oracle` on that operation (`smoke.rs:597-628`); anything else stops the run
  INCONCLUSIVE with the key left recorded. Reason: a misrouted `UploadPart` overwriting the
  object (the #667 class) or a `CopyObject` that half-works could create the key while answering
  a refusal; "forgotten only once a HEAD answers 404" applies to them like any key.
- **Sizes:** the tuning's size classes ≤ 64 KiB (0, 1, 4096, 65536), stated in the report
  (`sizes = …`), larger ones named as #761's.
- **`--duration`:** digits + one unit of `s|m|h|d`; `0` refused ("a run of no time validates
  nothing"); overflow refused. `--workers`: positive decimal; non-numeric is a usage error
  (exit 2), any count ≠ 1 is INCONCLUSIVE after the echo, as the brief asks.
- **Clock:** the run's length reads `tokio::time::Instant`, the runtime clock every client
  deadline sleeps on (`smoke.rs:303-306` comment), per the rubric's one-clock rule.
- **Not probed:** a row the profile declares `supported, not checked` (could create state the
  run cannot clean up); the report lists it `not covered`. `pre-0.1` has none today.

## Rubric self-review

- One clock: stated above. Narrow seams / metadata / DST statics: untouched;
  `cargo xtask statics` and `cargo xtask blackbox-guard` pass.
- No new crate root; `smoke` is a module under the existing `#![forbid(unsafe_code)]` root.
- Docs currency: the new `--server-version` flag and the run's behaviour are in the new
  paragraph of `05-building-block-view.md`.
- Grammar strictness: `--duration`/`--workers` digits only (no `+`, which `u64::from_str`
  takes); `Server` header must be exactly one UTF-8 line `wyrd/<v>`, then the matrix's strict
  SemVer reader.
- Await discipline: every await is a client call under `Deadlines`; the sweep loop is bounded
  by `--duration`; the join in `on_own_thread` therefore ends.
- Test fidelity, "a new destructive or concurrent path lands with seeded Tier-0 DST coverage":
  judged not applicable — `wyrd-validate` is an out-of-process client with no madsim build;
  its destructive path (cleanup) is covered against the real gateway with injected faults
  (the relay). Flagging in case the reviewer reads it otherwise.
- Absent entries: no silent skip that a reader cannot see — unprobed `not checked` rows are
  listed `not covered`, unexercised rows are `unproved`, and the sizes left out are stated.

## Verification (red → green)

All runs wrapped in `timeout`; `cargo test -p wyrd-validate --test smoke_loopback` is exactly
the target `run-verify.sh --classify` selects for this patch (`ADDED_TEST
crates/validate/tests/smoke_loopback.rs`, `CRATE crates/validate`).

- **GREEN** (patched): 16/16 pass, 2.1-2.3 s; five consecutive runs green. Whole crate:
  every test target passes, `cli_surface.rs` (21) **unmodified**.
- **RED** (production reverted, test kept, in the worktree): 16/16 FAIL **by assertion**, none
  by compile error — the test uses only base APIs (`resolve_config`, `S3Client`, `PutSource`,
  `matrix::{PRE_0_1, Expected, DeclaredCode, Operation}`). Typical: `smoke_loopback.rs:306`
  (`expect_code`: base exits 3), the probe-bucket echo line missing, the targeted verb never
  reaching the relay.
- Not run: the full `run-verify.sh` (it adds a git worktree and a `pdca-verify` branch inside
  `../wyrd`, outside the roots I may write to) and the full `cargo xtask ci` (C4-ci runs it at
  Check). Run instead: `cargo fmt --all -- --check`, `cargo clippy -p wyrd-validate
  --all-targets -D warnings`, `cargo test -p wyrd-validate`, `typos`, `lint_docs.py`,
  `render_site.py --check`, `cargo xtask blackbox-guard`, `cargo xtask statics`,
  `cargo xtask ci-dry-run` guards, `cargo machete crates/validate`. All clean.
- `cargo doc -p wyrd-validate` fails on the **base** at `crates/validate/src/sizes.rs:340`
  (public doc links private `Tuning::check`); not in the gate, not this slice. One such link I
  had added (`probe_bucket` → private const) is fixed.

### Demonstrated reds (required by the brief)

Each: one production mutation, the named leg run, file restored (tree verified identical to
the change afterwards). All 13 RED, each by assertion:

| # | Mutation | Leg | Failure seen |
|---|---|---|---|
| 1 | `delete_many` forgets every `<Deleted>` key of the result | (D) acknowledged-not-done | `left in place: "smoke-d-ack/s1/1"` not in the output |
| 2 | `PROBE_BUCKET_STEM` = `wyrd-validate-probe-` (valid name) | (D) bucket probes, both runs | "the probe named \"wyrd-validate-probe-af35…\", which S3's bucket-naming rules allow" |
| 3 | PUT row's verdict ignored, run goes on | (D) malformed ETag | "the malformed tag was sent back: If-None-Match \"*\"" |
| 4 | `observe::answered` reads a body failure as no answer | (B)(ii) | exit status (3, not 4) |
| 5 | `--scenario` check removed | (E) | `--scenario endurance`: exit status |
| 6 | `'d'` = `24 + 60 * 60` | (E) | "--duration 1d is not echoed as 86400 s" |
| 7 | `+git.unknown` rewritten to `+git.0` before selection | (C) | `Server "0.0.0+git.unknown"`: exit status |
| 8 | occupied-prefix checks disabled | (D) occupied prefix | exit status |
| 9 | loop always stops after one sweep, PASS ignores elapsed | (E) duration | "the run stated 0.13 s of the 2 s asked" |
| 10 | whole-GET expected bytes replaced by the received bytes when lengths match | (B)(iii) | exit status (PASS-path, not FAIL) |
| 11 | single DELETE removed, all keys by bulk delete | (A) | exit status (DeleteObject not exercised) |
| 12 | ranged expected span replaced by the received span when lengths match | (B)(iv) | exit status |
| 13 | probe-bucket listing not sent | (D) absence check | "the run listed no probe bucket" |

The mutation script and its log are in the scratch dir
(`$PDCA_SCRATCH/pdca-builder-939-work/mutate.py`, `mutate.log`).

## Refute my own test (forced)

- **(a) Genuine red? Yes.** Reverting every production file (keeping the test) makes all 16
  tests fail by assertion (see RED above), and each of the 13 targeted mutations turns its leg
  red. The base binary exits 3 for every run, so every exit-0/exit-4 assertion and every
  relay-record assertion fails.
- **(b) Production path? Yes.** Every leg spawns the real binary
  (`env!("CARGO_BIN_EXE_wyrd-validate")`, `smoke_loopback.rs` `run`), which parses real argv and
  drives the production `S3Client` over TCP. The test's own `S3Client` is used only to plant and
  read back objects on the gateway directly, never as the subject.
- **(c) Fixture includes the fault? Yes.** The gateway is the real `S3Gateway` over redb +
  `FsChunkStore` + `MemCoordination`, seeded with both buckets and foreign objects (one sharing
  the run id's text, `smoke-a` vs `smoke-ax/neighbour`). Each fault is actually injected on the
  wire by the relay (a flipped body byte with headers untouched, a cut body, an ETag rewritten,
  a stripped `Server` header, a forged `<DeleteResult>` that is not forwarded, a 2xx bucket
  answer), and each fault leg asserts from the relay's record that the fault was hit (`flipped`,
  `By::Relay` exchange of the targeted verb) before judging the outcome.

## Test design notes

- The relay (`smoke_loopback.rs`, "the relay") reads one whole request per connection (the
  client opens one per request), records it, then forwards/edits/answers. It records the reply
  before writing it, so the record is in request order. It handles `Expect: 100-continue` and
  interim 1xx, though the SDK sent neither here.
- "No query" for the single DELETE / whole GET means no parameter but the SDK's `x-id`
  (`Request::has_operation_query`), as #956's test treats it.
- Run ids use only unreserved characters so request paths compare as keys without decoding
  ambiguity.

## Items for the human

- Line 305 of `05-building-block-view.md` still ends with the pre-#939 sentence; the new
  paragraph says it is superseded. A rewrite of 305 was out of scope per the brief (cost).
- A FAIL report lists every not-yet-reached row as `unproved: … not exercised`; accurate, but
  long. Easy to trim later if wanted.

No external dependency was missing: `typos` (1.48.0) and the docs renderer deps were present,
and both passed.
