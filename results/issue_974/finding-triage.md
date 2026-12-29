**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The new comment names three paths that adopt a landed intent without reading the session, but only the slot-read path is pinned by a test; adding a session read to the \`Committed\` or entry-read path leaves all suites green. | crates/core/src/multipart/stage.rs:2431-2437 | check-advisory-adversary |
| IMPL | P3 | E′4 pins the NoSuchUpload answer but not the second entry read its doc comment describes; deleting that re-read block leaves E′4 green. | crates/core/tests/multipart\_upload\_part\_stage.rs:4206 | check-advisory-adversary |
| IMPL | P3 | The module doc says reserve, intent and renewal "adopt the batch if it is there" after seeing the session move, but an intent under a non-Open session is recognised as landed and then refused. | crates/core/src/multipart/stage.rs:171-174 | build-notes \(left for judgment\) |

Proposed follow-up issues (IMPL P3):

* Pin the Committed and entry-read adopt paths of stage.rs intent with regression tests
* Align E′4 doc comment with what it asserts or make it bind the re-read entry path
* Tighten stage.rs module doc on adopt-vs-refuse after an observed session move

Notes: All gating gates pass, and C5 mutants show pass \(2 caught, 1 unviable\). The reviewer's and adversary's "pending" remark about C5 is stale. The T4 contribution row is deferred to publish. When the PR description is drafted, present \(a\) as hardening of the core API, not as a user-visible failure: no deployed path sends max\_part\_chunks = 0 \(the server passes MAX\_PART\_CHUNKS\). The two \[human\] §6 items from plan review \(stage\_part rustdoc scope; read ordering for criterion \(b\)\) were folded into the revised brief, and the patch implements them; reviewers confirm both. The deferred prior-art item \(T5/T4\) now has evidence: the reviewer ran live GitHub queries and checked the file lists of all 31 closed or unmerged candidates, and the builder did its own history search. The human can tick these three rows rather than treat them as open.
