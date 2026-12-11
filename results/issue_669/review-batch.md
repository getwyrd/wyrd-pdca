# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `64b8811282243f9413542a8e9a9e093a88f9e1ee3f3acc3267c270d2c38c853e`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 223.8 | 1465624 | 5408 | 19 | 3 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 276.5 | 3182982 | 5436 | 27 | 2 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 257.5 | 1485688 | 6421 | 25 | 1 finding(s) |

- [ ] `crates/server/src/multipart.rs:519` **BUG** (seen by 1 pass): Building the topology from only one k+m placement excludes spare servers, so draining any selected server makes UploadPart fail with InsufficientDomains even when sufficient healthy servers remain.
- [ ] `crates/server/src/multipart.rs:321` **BUG** (seen by 1 pass): Checking clock_source before session state makes UploadPart return 500 for an aborted foreign-clock session instead of the required 404 NoSuchUpload, although no timestamp would be written.
- [ ] `crates/server/src/multipart.rs:519` **BUG** (seen by 1 pass): Building the topology from only `placement(fragments)` excludes spare servers, so draining one of the first nine servers in a ten-server RS(6,3) fleet makes every UploadPart fail despite nine eligible servers remaining.
- [ ] `crates/server/src/multipart.rs:343` **BUG** (seen by 1 pass): Applying the RS(6,3)-sized `MAX_PART_CHUNKS` to arbitrary `part.scheme` admits oversized records—for example, 158 RS(200,40) chunks exceed FoundationDB’s 100 KB value limit—causing commit failures after staging instead of enforcing a safe part ceiling.
- [ ] `crates/server/src/multipart.rs:519` **BUG** (seen by 1 pass): Building staging’s topology from only `placement(k + m)` omits spare servers, so draining any selected server makes UploadPart return InternalError even when enough non-draining servers remain in the fleet.
- [ ] `crates/gateway-s3/src/multipart.rs:263` **CONVENTION** (seen by 1 pass): The newly served listings enter intact_body without a body-read deadline, allowing a stalled client to hold either handler indefinitely in violation of await discipline.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
