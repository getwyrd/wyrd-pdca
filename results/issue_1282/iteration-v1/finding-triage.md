**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched multi-pass rubric review is a red gating gate with 2 unchecked blocking findings: the short-page assertion at lib.rs:1753 and the scan-order comparison at lib.rs:1742. | crates/metadata-conformance/src/lib.rs:1742 | T4 batched multi-pass rubric review \(gate\) |
| HUMAN | P0 | A plain \`wyrd put\` \(any file over about 800 MiB at default chunk size, or a small file with a small --chunk-size\) now writes an inode record redb accepts but refuses to read. The object is acknowledged yet unreadable, and the custodian halts reclamation store-wide. | crates/server/src/cli/put\_get.rs:44-49 | advisory adversary |
| IMPL | P1 | The new run\_all value-ceiling clause requires a single scan\_page call at limit 4 or 5 to return K and all of A, B and C, so it rejects conforming stores that return short pages with a correct continuation cursor. | crates/metadata-conformance/src/lib.rs:1752-1753 | reviewer C5 + T4 batch review + advisory adversary + advisory code review |
| DESIGN | P2 | T4 \(and the reviewer\) say the clauses compare scan-refusal admissible rows against an ascending sequence although scan order is unspecified; both advisories dispute this, because ValueCeilingExceeded::admissible is documented as key-ordered. | crates/metadata-conformance/src/lib.rs:1742 | T4 batch review + reviewer C5 \(disputed by advisory adversary and advisory code review\) |
| IMPL | P3 | Live TiKV runtime evidence is missing: no TiKV cluster ran the read-refusal clause, only sim-TiKV and native compile/lint. | crates/metadata-tikv/tests/conformance.rs:27 | reviewer T3 Runtime |
| IMPL | P3 | The threat model's §14.4, §14.5 and §14.7 do not record the new 100,000-byte read ceiling, its stated limits, or its conformance coverage. | docs/design/architecture/14-threat-model.md:90 | advisory security review |

AI-decided (DESIGN P2/P3):

* T4 \(and the reviewer\) say the clauses compare scan-refusal admissible rows against an ascending sequence although scan order is unspecified; both advisories dispute this, because ValueCeilingExceeded::admissible is documented as key-ordered. → Keep the key-order obligation on ValueCeilingExceeded::admissible and record-reject the finding in review-rejected.md, citing traits/src/lib.rs:362-363. Stores already hold their rows in key order, and sorting before comparing would weaken a documented guarantee; the same applies at :1841.

Proposed follow-up issues (IMPL P3):

* Run live TiKV conformance \(trait\_contract\_against\_tikv\) for the metadata value ceiling
* Record the metadata read value ceiling in the threat model §14.4/§14.5/§14.7

Notes: Criteria \(a\)–\(e\) are met by the gates and reviewers. ci is green, red→green holds, all three madsim drivers pass, all four feature clippy commands pass, and the reviewer also ran live FDB conformance successfully. The open problems are the conformance clause rejecting legal short pages and the adversary's \`wyrd put\` finding, which shows the brief's premise that over-ceiling rows are only corrupt or hostile is false; that one needs a human scope decision before merge. The four \[human\] §6 items about definite refusal, feature-build evidence, the cap-precedence falsifier and simulator write scope appear to be earlier plan-review objections that the current brief already resolves \(§3 step 4, criterion \(e\), the run\_all\_cap\_scoped clause, §2's per-sim split\). They should be ticked rather than reworked. The reviewer's independent full ci failed only because the target copy omits the advisory-db gitlink, which is not a patch issue. The validation row's asks \(ratify the ceiling, file the scan\_page byte-budget follow-up, decide on draining\_servers\) are already in the brief's sign-off list. The patch also deliberately requires write refusals to classify as Terminal, which is stricter than the brief; that choice looks defensible.
