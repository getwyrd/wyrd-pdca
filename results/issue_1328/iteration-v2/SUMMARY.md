# Result — issue 1328 / listing-page-reads-bounded

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: every ListObjects request reads the whole bucket. `Gateway::list_container`
  (`crates/server/src/lib.rs:1284`) scans every directory entry under the bucket in one `scan`
  (`:1298`) and reads every object's record (`:1316-1343`). Only then does the S3 layer cut one page
  out of the result (`crates/gateway-s3/src/listing.rs:310`, `compute_page` at `:73`). Listing a
  bucket page by page therefore costs work quadratic in the number of keys, and a bucket with more
  than `SCAN_CAP` (1,048,576) keys cannot be listed at all, because `scan` fails past its cap.
  Part of the issue is already fixed: PR #1349 made the record reads one `get_many` per 1,000 names
  instead of one `get` per name. The whole-bucket scan and the unbounded number of records read remain.
- Success criterion: the metadata a listing page reads is bounded by the page and by the unlistable
  names it has to step over, not by the bucket, and every listing that succeeds today answers exactly what
  it answers today. An *unlistable* name is one with no object record or an unpublished one. Only the
  record shows that, since the directory entry holds nothing but an id
  (`crates/core/src/metadata/inode.rs:304-307`). The fixed bounds in (a) to (c) are for buckets where every
  name is a published object. A new test,
  `crates/server/tests/listing_page_reads_are_bounded.rs`, drives the S3 HTTP surface over the
  production gateway and a metadata store that counts what it returns:
  (a) in a bucket of 3,000 keys, a page of `max-keys=10` from the start, from the middle
  (`continuation-token`, `start-after`, v1 `marker`) and at the end reads at most a small fixed number
  of directory entries and object records beyond the ten. The test states the bound as a literal, and
  the same bound holds in a bucket four times the size;
  (b) with a `prefix`, entries outside the prefix are not read;
  (c) with a `delimiter`, a page of common prefixes over groups of 1,000 keys each does not read the
  groups through: the same kind of literal bound per prefix returned;
  (d) a bucket holding more keys than the store's scan cap lists completely, page by page, each key
  once and in order (`RedbMetadataStore::with_scan_cap`, `crates/metadata-redb/src/lib.rs:179`, lowers
  the cap so the test can reach it);
  (e) names with no record, or with an unpublished one, are left out, do not count towards
  `max-keys`, never make `IsTruncated` true on their own, and never produce a common prefix on their own.
  Shown with exact answers for ten published keys followed by 2,500 unlistable names and then nothing
  (`IsTruncated` false), or then one published key (`IsTruncated` true, and that key is the next page); and
  for a delimiter group of only unlistable names, and one whose only published key is its last. No fixed
  bound on the total reads is asked for here: they grow with the names stepped over. But the request reads
  them a window of at most 1,000 at a time, never holds more than one window, and stops at the first name
  that settles the answer;
  (f) damage counts where it is read. A directory entry or a record that does not decode under `z/` does
  not fail a request for `prefix=a/`. One on the page that is asked for fails the request, as today
  (`500 InternalError`), and is never skipped.
  `crates/server/tests/s3_list_objects.rs` passes **unchanged**. The seeded listing race
  (`crates/dst/tests/listing.rs`) also walks a listing in several pages while its writers run: each
  object present throughout is listed exactly once, in order, with its own size. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: what a ListObjects v1 or v2 request reads: the container listing seam carries what a page
  asks for, and neither the gateway nor the S3 layer ever holds a whole bucket. This changes the seam
  of ADR-0046 decision 6, so it includes every implementer of `list_container` (`crates/server/src/lib.rs`,
  the doubles in `crates/gateway-s3/src/tests/responses.rs:540` and
  `crates/server/tests/multipart_gateway_seam.rs:426`) and the tests that call it
  (`crates/server/tests/listing_reads_inodes_together.rs`, `crates/dst/tests/listing.rs`). The seam keeps
  no S3 vocabulary (ADR-0010, ADR-0046 decision 6). Docs in the same PR: the seam's doc comment, and the
  last sentence of the point-reads section of `docs/design/architecture/05-building-block-view.md`
  ("paging that scan is open (#1328)"). / out of scope: keeping size, ETag and modified time in the
  directory entry (a format change); a listing reporting a re-issued inode's metadata (#1244: keep the
  `deferred: #1244` marker at the record read); paging ListBuckets (#1239) or ListMultipartUploads;
  the emptiness check of DeleteBucket.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran, 11 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 182 of 185 instrumentable changed lines executed (floor 80%); 185 of 454 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.94s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

One reproducible cursor defect remains in #1328's change to bound S3 ListObjects page reads while preserving listing responses.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The page/read bounds, compatibility cases, and accepted damage/consistency changes are falsifiable without an external service; `brief.md:13`, `brief.md:78`, `brief.md:98`. |
| C2 Reproduction (red pre-fix) | PASS | Independent stashing reproduces the defect: a ten-key page reads 3,000 entries and records; 11 of 14 tests fail before the fix; `reviewer-red.log:70`, `reviewer-red.log:113`. |
| C3 Change | PASS | The changes address the listing seam and its consumers, preserve the unchanged SDK suite, and update living architecture documentation; `crates/server/src/lib.rs:1287`, `docs/design/architecture/05-building-block-view.md:137`, `reviewer-grounding.log:5`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 14/14 regression, 5/5 record-read, and 24/24 unchanged S3 tests passing independently; full CI has the snapshot-only caveat below, and the counterexample concerns C5; `reviewer-restored-green.log:25`, `reviewer-restored-green.log:36`, `reviewer-restored-green.log:66`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make consumed-group isolation hold for raw metadata names — `a/\xFFx` sorts past the cursor and causes HTTP 500 after `a/1` has settled the group; add coverage for both initial and resumed listings; `crates/server/src/container_listing.rs:139`, `crates/gateway-core/src/lib.rs:793`, `reviewer-adversarial.log:9`. |
| T1 Structure | PASS | Paging remains at the composition root behind protocol-neutral types, preserving dependency direction; `crates/gateway-core/src/lib.rs:266`, `crates/server/src/container_listing.rs:31`, `crates/gateway-s3/src/listing.rs:226`. |
| T2 Shape | PASS | The request/page contract explicitly covers ordering, group resumes, missing buckets, exact truncation, and scoped damage; living docs describe the changed API; `crates/gateway-core/src/lib.rs:280`, `crates/gateway-core/src/lib.rs:772`, `docs/design/architecture/05-building-block-view.md:297`. |
| T3 Runtime | PASS | Independent tests establish the published-key bounds, small-group call bound, and bounded unlistable-name windows; the seeded listing race tests also pass independently; the corruption exception is recorded under C5; `crates/server/tests/listing_page_reads_are_bounded.rs:432`, `crates/server/tests/listing_page_reads_are_bounded.rs:568`, `reviewer-ci.log:6056`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by affected path across merged and closed/rejected work — the brief asserts that check, but the supplied target has only one synthetic commit and no remote, so it cannot substantiate the history claim; `brief.md:86`, `reviewer-grounding.log:7`. |
| T5 Judgment | NEEDS-HUMAN | Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational tradeoff of range-local damage visibility and listings read at multiple times — a successful page no longer demonstrates whole-bucket health or one consistent cut; `brief.md:101`, `crates/gateway-core/src/lib.rs:793`, `crates/gateway-core/src/lib.rs:799`. |

Source citations are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. The patch reverse-checks cleanly against the supplied target, and stash/pop restored every patch file byte-for-byte (`reviewer-grounding.log:1`, `reviewer-stash.log:1`). No stale-target citation or external checkout was used.

The implementation finding is one P2 defect under raw-name corruption, not two distinct defects. With published keys `a/1`, `a0`, and `z`, insert a valid directory-entry value and committed inode under the raw name `a/\xFFx`. `past_group` returns `a/\xFF`, so the damaged name survives the cursor comparison and fails UTF-8 decoding at `crates/server/src/container_listing.rs:84`. Both `GET /bkt?list-type=2&delimiter=/` and resuming a previously issued `a/` group token without a delimiter return `500 InternalError`; both should skip that consumed group and still return `a0` and `z`. This contradicts the explicit damage-isolation contract at `crates/gateway-core/src/lib.rs:793`.

The separate review harness uses the supplied HTTP fixture and the compiled production crates; it does not modify the target source. It reproduces both failures (`reviewer-adversarial.log:9`, `reviewer-adversarial.log:10`). Raw suffixes `0xFE` and exactly `0xFF` are skipped successfully, while a request directly listing `prefix=a/` correctly fails for every corrupt suffix. Re-run it from this directory with:

```sh
TMPDIR="$PWD" ./reviewer-adversarial --exact reviewer_consumed_group_ignores_raw_name_damage --nocapture
```

The existing regression covers a malformed name outside a consumed group (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), which explains why all 14 supplied tests remain green. The fix needs a regression crossing these two conditions and must preserve the neighboring valid key `a0`. The two entries in the frozen batch-review failure describe this same defect (`gate-logs/T4-batch-review.log:13`).

Verification and gate adjudication:

- **C4-verify — PASS, independently reproduced.** The new HTTP test was retained while tracked changes were stashed; pre-fix results were 3 pass/11 fail, followed by 14 pass after restoration. The unchanged stock-SDK listing suite and existing batching suite also pass. This agrees with `gate-logs/C4-verify.log:124`.
- **C4-ci — frozen PASS; independent rerun has a snapshot caveat.** Formatting, clippy, compilation, docs lint/render, repository scanners, metadata conformance, and DST ran. The listing race passed both tests (`reviewer-ci.log:6056`). The aggregate rerun exited 1 because the snapshot omits the `.github/advisory-db` gitlink: the unchanged index assertion fails, stopping the workspace test command, and the dependency audit cannot obtain its pin (`reviewer-ci.log:5398`, `reviewer-ci.log:5416`, `reviewer-grounding.log:15`). This is one snapshot limitation reported by two checks, not a patch defect or an independently green full CI run. The frozen log supplies the actual pinned dependency audit, successful remaining checks, and final CI PASS (`gate-logs/C4-ci.log:6066`, `gate-logs/C4-ci.log:6111`, `gate-logs/C4-ci.log:6845`).
- **host-tikv — PASS, independently reproduced.** Both real feature checks completed, without an alias or substitute compiler: `reviewer-tikv.log:105`, `reviewer-tikv.log:204`.
- **C4-diff-cov — PASS from frozen evidence.** The instance-scoped wrapper is not supplied here. Its captured run reports 182/185 instrumentable changed lines executed (98.4%); 269 changed production lines were unscored, so this is not coverage of all changed code (`gate-logs/C4-diff-cov.log:1619`, `gate-logs/C4-diff-cov.log:1635`).
- **T4-batch-review — FAIL as recorded, one distinct concern independently confirmed.** The captured output contains two overlapping cursor findings; this report consolidates them under C5 (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A.** Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish. This is not a missing-evidence finding (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending, not verified.** The settled-round run has not occurred in this bundle, and neither its instance-scoped oracle nor a result log is supplied. This is an evidence decision under T5, not a claim that a mutant survived (`check-gates.json:69`).

The previous implementation findings are addressed: numeric response-length equality, server-task abort on drop, a small-group call bound, and an explicit exhausted-group token with the maximum-Unicode regression (`crates/server/tests/listing_page_reads_are_bounded.rs:315`, `crates/server/tests/listing_page_reads_are_bounded.rs:182`, `crates/server/tests/listing_page_reads_are_bounded.rs:579`, `crates/server/tests/listing_page_reads_are_bounded.rs:937`). The patch removes whole-bucket work rather than adding a capability probe around it. The tracked `#1244` deferral remains settled (`crates/server/src/container_listing.rs:174`). There is no `INTEGRATION.md` in the supplied target; the supplied standing rubric was applied (`reviewer-grounding.log:14`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1328, listing-page-reads-bounded

I re-ran both legs in a scratch clone, added probes of my own, and ran one narrow mutation sweep. Two defects reproduce; the rest held.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:138`: **a delimiter listing that answered 200 before the patch now answers 500.** This confirms the blocking T4 finding, and it is a regression, not only a broken doc promise. Bucket: `a`, `b/1`, `c`, plus an entry with the raw name `b/\xFFx`. For `GET ?list-type=2&delimiter=/`, the base answers 200 with `a`, `c` and the prefix `b/`; the patch answers `500 InternalError`. `past_group` ends the cursor at `b/\xFF`, and `b/\xFFx` sorts after that. So the walk meets a name of a group it has already listed and fails at the UTF-8 check (`:84`). `b/\xFF` and `b/\x80` in the same place answer 200, so the outcome depends on which byte is damaged. That contradicts the seam doc, which says a page that lists its group by an earlier name does not fail. The doc comment at `:134` ("past every name of `group`") is false for such names. One fix: skip raw keys that start with the listed group's bytes before decoding them, both within a window and after a resume. The existing test plants only `b\xFF` and never sends a `delimiter` (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), so it cannot catch this.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:

  | Keys per group | Calls, base | Calls, patch | Entries read, base | Entries read, patch |
  |---|---|---|---|---|
  | 7 | 10 | 106 | 8,400 | 6,846 |
  | 8 | 11 | 2,002 | 9,600 | 7,980 |
  | 16 | 21 | 2,002 | 19,200 | 7,980 |
  | 50 | 61 | 2,002 | 60,000 | 7,980 |

  A window of 8 names that falls inside one group finds one entry, so the next window is 8 again (`:120`) and never grows. At 1 ms per call that is about 2 s for one page, and on TiKV each `scan_page` also opens its own transaction (`crates/metadata-tikv/src/lib.rs:1353`). Listing "directories" this way is an ordinary use of `delimiter=/`. The brief bounds names read per prefix, not calls, so criterion (c) passes. The module doc says small groups make the windows grow, and `docs/design/adr/0051-multi-key-read-on-the-metadata-seam.md:163` planned one record read per page. **Decision:** accept this cost, or trade more rows for fewer calls. A larger `NAMES_PER_ENTRY` only moves the jump to a larger group size. If it is accepted, add a case of 8 or more keys to the test so the cost is on record.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.

## Weaker claim, for information

- `crates/server/tests/listing_page_reads_are_bounded.rs:783`: the gate's "11 red without the fix" includes this test, whose red is the behaviour change above and not the reported defect. The other ten do show the defect or its bound.
- `crates/gateway-s3/src/listing.rs:284`: a token that ends on a common prefix now carries the byte 0xFF, which a gateway from before this change refuses with `400 InvalidArgument`, since it requires UTF-8. A delimiter walk that moves from a new gateway to an old one during a rolling upgrade or a rollback fails. The brief asks only for the other direction, old token to new gateway, and that works.

## Tried and could not refute

- **Red to green.** Reproduced: 14 pass with the fix; 11 fail and 3 pass without it. The test goes through signed HTTP over the production `Gateway`, not a copy of it.
- **Exact answers.** 150 random buckets (nested and repeated separators, `é`, U+10FFFF, many unlistable names), walked by token with random prefix, delimiter, `start-after` and page size: 12,723 pages all match the test's whole-bucket model, which the base also matches.
- **Resume points on other backends.** By reading only, not run: a cursor before or past the prefix is handled by the shared `page_start` rule in redb, FoundationDB and TiKV (`crates/metadata-fdb/src/lib.rs:2079`, `crates/metadata-tikv/src/lib.rs:1345`), so no inverted range is built.
- **Weak tests.** `C5-mutants` is still pending, so I swept `container_listing.rs` alone against the two listing test files: 29 mutants, 19 caught, 9 unviable, 1 timed out (`:79`, `<=` to `>`), none survived.
- **Iteration 1 findings.** The group token, the exact `Content-Length` check, the server abort on drop and the call bound for small groups are all in place. The call bound is incomplete, as the second finding says.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:139`: **[P2] The group cursor does not pass every raw name in the group.** A malformed name such as `a/\xFFx` sorts after the synthetic `a/\xFF` cursor. After a published `a/1` establishes the `a/` common prefix, that malformed name survives the skip at line 79 and fails UTF-8 decoding at line 84, producing `500 InternalError` for damage in an already-consumed group. This violates the new damage-isolation contract. Advance past the full raw-byte prefix range while preserving its first neighboring key (such as `a0`), and extend `crates/server/tests/listing_page_reads_are_bounded.rs:783` to cover damage inside a consumed group. This is the single defect reported twice by the frozen T4 review gate.

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:191`: **[P3] Reuse the admissible records from an oversized-read error.** The new recovery branch issues another `get_many` for every id before the first oversized record, although `ValueCeilingExceeded.admissible` already contains the other present records from that same read (`crates/traits/src/lib.rs:786`). This needlessly repeats up to 999 record reads and adds a serial backend round trip. Decode and associate the carried rows with the requested ids, retaining absent positions and per-record errors, preferably in the shared inode-reading helper.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and gateway/metadata availability; boundaries: external client → L1 gateway → metadata, including container namespace isolation (§14.1–§14.4).

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:74`: removing the whole-bucket `SCAN_CAP` also removes the aggregate work ceiling for a single listing. Missing or unpublished records advance the cursor without filling the page, so the loop can issue arbitrarily many successful metadata calls; the 1,000-row limit bounds each window only. The caller awaits the entire walk without a deadline (`crates/gateway-s3/src/listing.rs:232`, `crates/gateway-s3/src/lib.rs:500`). A signed request against a sufficiently long run of unlistable names can therefore occupy the gateway and consume metadata work without an overall service budget. Add a deadline spanning the complete listing and return an error when it expires. The brief permits work proportional to unlistable names; failing on deadline exhaustion preserves exact answers for successful requests. Add a regression asserting that many individually successful windows cannot keep extending that deadline: the current timeout is only in the test client (`crates/server/tests/listing_page_reads_are_bounded.rs:229`). Threat model: §14.2 access-layer boundary, §14.4 Denial of service / per-tenant fairness, and §14.6 abuse-case regression principle.

No other defence weakening identified. Bucket scoping, page validation, metadata value ceilings, committed-only visibility and generic client-facing errors remain enforced. The inode-reuse gap remains explicitly deferred to #1244. No dependency, build-script or CI-action changes occur.

Reading review only; no builds or tests run. Frozen evidence reports the 14 new HTTP tests, 24 existing listing tests and seeded listing race passing. The T4 malformed-name grouping finding remains recorded by that gate; it does not establish an additional security-defence regression here.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The consumed-group cursor \(\`group\` + 0xFF\) does not pass every raw name in the group, so a non-UTF-8 name such as \`a/\\xFFx\` in an already-listed group makes a delimiter listing, or a resumed group token, answer 500 instead of skipping it; this is the defect that turns the gating T4 batch review red. | crates/server/src/container\_listing.rs:139 | T4 batched multi-pass rubric review \(gating, both entries\); reviewer C5 Causal adequacy; advisory adversary; advisory code review |
| HUMAN | P2 | Once every delimiter group holds 8 or more keys, a 1,000-prefix page makes about 2,002 sequential store calls where the base made about a dozen, and the new call-bound test stops at 7 keys per group, one short of the jump. | crates/server/src/container\_listing.rs:40 | advisory adversary \(also deferred HUMAN from round 1; build-notes item 3\) |
| HUMAN | P2 | An entry whose name is not UTF-8 is now refused with 500 where the base listed it under a lossy replacement name with 200, an explicit exception to 'every listing that succeeds today answers exactly the same'. | crates/server/src/container\_listing.rs:84 | advisory adversary \(also deferred HUMAN from round 1; build-notes item 2\) |
| IMPL | P3 | The oversized-read recovery branch issues a second \`get\_many\` for the ids before the first oversized record, although \`ValueCeilingExceeded.admissible\` already carries those rows. | crates/server/src/container\_listing.rs:191 | advisory code review |
| IMPL | P3 | No overall deadline or work budget spans one listing walk, so a long run of unlistable names can keep a signed request issuing successful metadata windows indefinitely. | crates/server/src/container\_listing.rs:74 | advisory security review |
| HUMAN | P3 | A v2 token that ends on a common prefix now carries byte 0xFF, which a pre-change gateway rejects with 400, so a delimiter walk that crosses from a new gateway to an old one during a rolling upgrade or rollback fails. | crates/gateway-s3/src/listing.rs:284 | advisory adversary \(weaker claim\); build-notes item 4 |
| HUMAN | P3 | The brief's prior-art claim \(by affected path, across merged and closed/rejected work\) could not be substantiated, because the supplied target has one synthetic commit and no remote. | brief.md:86 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Reuse ValueCeilingExceeded.admissible rows instead of re-reading them in the listing walk
* Add a request-wide deadline to ListObjects walks over long unlistable runs \(§14.4\)

Notes: The gating T4 review is red on a single real defect: four sources report one cursor bug, consolidated here. Its fix should skip raw keys carrying the listed group's byte prefix before decoding, both within a window and after a resume, keep the neighbouring key \`a0\`, and add a regression for damage inside a consumed group. C5-mutants is pending \(not a finding\), so the reviewer's T5 row is omitted; the adversary's narrow sweep of container\_listing.rs caught or found unviable every mutant \(none survived, one timed out\). The reviewer's independent full-CI rerun failed only on a snapshot gap \(missing advisory-db gitlink\); the frozen C4-ci run is green. The two HUMAN items deferred from round 1 \(the 8-key call cliff and the non-UTF-8 name exception\) are still open and should be decided at handover, together with the rolling-upgrade token gap. Range-local damage visibility and the loss of a single consistent cut were decided in the brief and are not listed.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Make consumed-group isolation hold for raw metadata names — `a/\xFFx` sorts past the cursor and causes HTTP 500 after `a/1` has settled the group; add coverage for both initial and resumed listings; `crates/server/src/container_listing.rs:139`, `crates/gateway-core/src/lib.rs:793`, `reviewer-adversarial.log:9`.
- [ ] T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work — the brief asserts that check, but the supplied target has only one synthetic commit and no remote, so it cannot substantiate the history claim; `brief.md:86`, `reviewer-grounding.log:7`.
- [ ] T5 Judgment — Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`.
- [ ] Validation — fitness-to-purpose — Accept the operational tradeoff of range-local damage visibility and listings read at multiple times — a successful page no longer demonstrates whole-bucket health or one consistent cut; `brief.md:101`, `crates/gateway-core/src/lib.rs:793`, `crates/gateway-core/src/lib.rs:799`.
- [ ] `crates/server/src/container_listing.rs:138`: **a delimiter listing that answered 200 before the patch now answers 500.** This confirms the blocking T4 finding, and it is a regression, not only a broken doc promise. Bucket: `a`, `b/1`, `c`, plus an entry with the raw name `b/\xFFx`. For `GET ?list-type=2&delimiter=/`, the base answers 200 with `a`, `c` and the prefix `b/`; the patch answers `500 InternalError`. `past_group` ends the cursor at `b/\xFF`, and `b/\xFFx` sorts after that. So the walk meets a name of a group it has already listed and fails at the UTF-8 check (`:84`). `b/\xFF` and `b/\x80` in the same place answer 200, so the outcome depends on which byte is damaged. That contradicts the seam doc, which says a page that lists its group by an earlier name does not fail. The doc comment at `:134` ("past every name of `group`") is false for such names. One fix: skip raw keys that start with the listed group's bytes before decoding them, both within a window and after a resume. The existing test plants only `b\xFF` and never sends a `delimiter` (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), so it cannot catch this.
- [ ] `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:
- [ ] `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.
- [ ] `crates/server/src/container_listing.rs:139`: **[P2] The group cursor does not pass every raw name in the group.** A malformed name such as `a/\xFFx` sorts after the synthetic `a/\xFF` cursor. After a published `a/1` establishes the `a/` common prefix, that malformed name survives the skip at line 79 and fails UTF-8 decoding at line 84, producing `500 InternalError` for damage in an already-consumed group. This violates the new damage-isolation contract. Advance past the full raw-byte prefix range while preserving its first neighboring key (such as `a0`), and extend `crates/server/tests/listing_page_reads_are_bounded.rs:783` to cover damage inside a consumed group. This is the single defect reported twice by the frozen T4 review gate.
- [ ] `crates/server/src/container_listing.rs:191`: **[P3] Reuse the admissible records from an oversized-read error.** The new recovery branch issues another `get_many` for every id before the first oversized record, although `ValueCeilingExceeded.admissible` already contains the other present records from that same read (`crates/traits/src/lib.rs:786`). This needlessly repeats up to 999 record reads and adds a serial backend round trip. Decode and associate the carried rows with the requested ids, retaining absent positions and per-record errors, preferably in the shared inode-reading helper.
- [ ] `crates/server/src/container_listing.rs:74`: removing the whole-bucket `SCAN_CAP` also removes the aggregate work ceiling for a single listing. Missing or unpublished records advance the cursor without filling the page, so the loop can issue arbitrarily many successful metadata calls; the 1,000-row limit bounds each window only. The caller awaits the entire walk without a deadline (`crates/gateway-s3/src/listing.rs:232`, `crates/gateway-s3/src/lib.rs:500`). A signed request against a sufficiently long run of unlistable names can therefore occupy the gateway and consume metadata work without an overall service budget. Add a deadline spanning the complete listing and return an error when it expires. The brief permits work proportional to unlistable names; failing on deadline exhaustion preserves exact answers for successful requests. Add a regression asserting that many individually successful windows cannot keep extending that deadline: the current timeout is only in the test client (`crates/server/tests/listing_page_reads_are_bounded.rs:229`). Threat model: §14.2 access-layer boundary, §14.4 Denial of service / per-tenant fairness, and §14.6 abuse-case regression principle.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- [ ] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [ ] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.
- [ ] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [ ] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Make consumed-group isolation hold for raw metadata names — `a/\xFFx` sorts past the cursor and causes HTTP 500 after `a/1` has settled the group; add coverage for both initial and resumed listings; `crates/server/src/container_listing.rs:139`, `crates/gateway-core/src/lib.rs:793`, `reviewer-adversarial.log:9`.; T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work — the brief asserts that check, but the supplied target has only one synthetic commit and no remote, so it cannot substantiate the history claim; `brief.md:86`, `reviewer-grounding.log:7`.; `crates/server/src/container_listing.rs:138`: **a delimiter listing that answered 200 before the patch now answers 500.** This confirms the blocking T4 finding, and it is a regression, not only a broken doc promise. Bucket: `a`, `b/1`, `c`, plus an entry with the raw name `b/\xFFx`. For `GET ?list-type=2&delimiter=/`, the base answers 200 with `a`, `c` and the prefix `b/`; the patch answers `500 InternalError`. `past_group` ends the cursor at `b/\xFF`, and `b/\xFFx` sorts after that. So the walk meets a name of a group it has already listed and fails at the UTF-8 check (`:84`). `b/\xFF` and `b/\x80` in the same place answer 200, so the outcome depends on which byte is damaged. That contradicts the seam doc, which says a page that lists its group by an earlier name does not fail. The doc comment at `:134` ("past every name of `group`") is false for such names. One fix: skip raw keys that start with the listed group's bytes before decoding them, both within a window and after a resume. The existing test plants only `b\xFF` and never sends a `delimiter` (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), so it cannot catch this.; `crates/server/src/container_listing.rs:139`: **[P2] The group cursor does not pass every raw name in the group.** A malformed name such as `a/\xFFx` sorts after the synthetic `a/\xFF` cursor. After a published `a/1` establishes the `a/` common prefix, that malformed name survives the skip at line 79 and fails UTF-8 decoding at line 84, producing `500 InternalError` for damage in an already-consumed group. This violates the new damage-isolation contract. Advance past the full raw-byte prefix range while preserving its first neighboring key (such as `a0`), and extend `crates/server/tests/listing_page_reads_are_bounded.rs:783` to cover damage inside a consumed group. This is the single defect reported twice by the frozen T4 review gate.; `crates/server/src/container_listing.rs:191`: **[P3] Reuse the admissible records from an oversized-read error.** The new recovery branch issues another `get_many` for every id before the first oversized record, although `ValueCeilingExceeded.admissible` already contains the other present records from that same read (`crates/traits/src/lib.rs:786`). This needlessly repeats up to 999 record reads and adds a serial backend round trip. Decode and associate the carried rows with the requested ids, retaining absent positions and per-record errors, preferably in the shared inode-reading helper.; `crates/server/src/container_listing.rs:74`: removing the whole-bucket `SCAN_CAP` also removes the aggregate work ceiling for a single listing. Missing or unpublished records advance the cursor without filling the page, so the loop can issue arbitrarily many successful metadata calls; the 1,000-row limit bounds each window only. The caller awaits the entire walk without a deadline (`crates/gateway-s3/src/listing.rs:232`, `crates/gateway-s3/src/lib.rs:500`). A signed request against a sufficiently long run of unlistable names can therefore occupy the gateway and consume metadata work without an overall service budget. Add a deadline spanning the complete listing and return an error when it expires. The brief permits work proportional to unlistable names; failing on deadline exhaustion preserves exact answers for successful requests. Add a regression asserting that many individually successful windows cannot keep extending that deadline: the current timeout is only in the test client (`crates/server/tests/listing_page_reads_are_bounded.rs:229`). Threat model: §14.2 access-layer boundary, §14.4 Denial of service / per-tenant fairness, and §14.6 abuse-case regression principle.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
