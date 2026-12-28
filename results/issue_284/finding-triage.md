**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Mermaid diagrams can still run script on a published page, because the pinned Mermaid 11.4.1 renders architecture-beta icon text and $$…$$ sequence-participant labels without sanitizing them. | docs/publishing/tools/render\_site.py:77 | check-advisory-adversary |
| HUMAN | P2 | The gates ran on e343dac plus #282 rather than on main plus this patch, so the green xtask ci result depends on merge order, and the test comment at :39 names a #282 test file. | xtask/tests/docs\_render\_raw\_html.rs:39 | check-advisory-adversary |
| IMPL | P3 | With html: False, the guidance comments \(&lt;\!-- … --&gt;\) in the docs authoring templates now publish as visible text when an author leaves them in a new page, and lint\_docs strips comments, so nothing warns the author. | docs/design/templates/adr.md:13 | check-advisory-adversary |
| IMPL | P3 | The threat model \(§14.1, §14.2, §14.5, §14.7\) does not record the docs source-to-browser publishing boundary, its mitigations or its regression test. | docs/design/architecture/14-threat-model.md:35 | check-advisory-security-review |
| IMPL | P3 | The ci.yml docs filter still skips the Rust job for files that Rust code reads: the conformance vectors under docs/design/specs/conformance/ and the restore runbook. | xtask/src/vectors.rs:20 | build-notes |

Proposed follow-up issues (IMPL P3):

* Remove or lint HTML guidance comments in docs/design/templates now that raw HTML renders as text
* Add the docs publishing surface \(source → published HTML\) and its mitigations to the threat model §14
* CI filter: count conformance vectors and the restore runbook under docs/ as code for the Rust job

Notes: All gating gates pass. C4-verify shows 6 red → 8 green, and the adversary reproduced it with no setup: failures; the before/after site render is byte-identical. The reviewer also confirmed the prior-art search of 28 closed PRs that the builder could not run. The adversary's Mermaid and merge-order items are already open in §6. The other two §6 human items \(the proof command passing without CI, and the regression not running on renderer-only changes\) appear resolved by the revised brief and patch: the brief now requires CI=1 and setup:-prefixed failures, the reviewer verified the CI filter gives true/false/false/true, and the builder simulated setup failures. The human can likely tick those two after a check. The brief's ordering note already puts #282 in a separate wave, so merging #282 first is the natural answer to the merge-order item.
