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
