# Recorded rejections for #1194: one decision, "the placement topology staging is given is #1189's".
#
# Source of the decision: brief.md Scope, out-of-scope list ("the placement topology staging is
# given, drain records included (#1189)"), and the iteration-1 sign-off carry-forward ("Record the
# store_topology / spare-server finding (crates/server/src/multipart.rs:612) as rejected in
# review-rejected.md, citing #1189 (out of scope per the brief)").
#
# Three lines for one decision: the gate binds each line to the ONE finding nearest its recorded
# line, and a pass may anchor the same finding at the function (:606), at the in-code
# `// deferred: #1189` marker this iteration adds (:611-612, where iteration 1's finding sat) or
# at the placement loop (:614). Class BUG and the phrase "spare servers" only: a finding of
# another class, or without that phrase, is not cleared by any of them.
crates/server/src/multipart.rs:614 | BUG | spare servers | Out of scope by the brief ("the placement topology staging is given, drain records included (#1189)", brief.md Scope) and by the iteration-1 sign-off. Declined with issue reference #1189 (open: "multipart: staging places on one chunk's placement, not the fleet, so a drain record stops every UploadPart or does nothing"), which names this exact case: a drain record for a placed server leaves too few domains, and "spare servers are never offered". It is latent: nothing shipped writes a drain record. This slice builds the topology from the placement a single PUT records (`write::plan_write`), so a part lands where a PUT of the same bytes would. The in-code `// deferred: #1189` marker above the loop (:611) records the same deferral.
crates/server/src/multipart.rs:612 | BUG | spare servers | Same decision as multipart.rs:614 (the line iteration 1's finding cited, now the `// deferred: #1189` marker): out of scope by the brief and the iteration-1 sign-off, declined with issue reference #1189.
crates/server/src/multipart.rs:606 | BUG | spare servers | Same decision as multipart.rs:614 (the finding anchored at `store_topology` itself): out of scope by the brief and the iteration-1 sign-off, declined with issue reference #1189.

# Recorded rejection for #1194, iteration 3: "a request-body deadline for ListParts' body check is #1191's".
#
# Source of the decision: brief.md Scope, out-of-scope list ("a request-body deadline for
# ListParts' body check (#1191)"), and the iteration-2 sign-off carry-forward ("ListParts
# body-read deadline finding (crates/gateway-s3/src/multipart.rs:201/:297): out of scope (#1191,
# brief Scope). Record it as rejected in review-rejected.md citing #1191 and add a
# `// deferred: #1191` marker at the ListParts body check").
#
# One decision, recorded at each line a pass may anchor it: the ListParts arm of `served` (:201,
# where iteration 2's finding sat), the `// deferred: #1191` marker this iteration adds above the
# body check (:300) and the body check itself (:301, iteration 2's :297 before the marker's four
# comment lines). The phrase is "deadline", which every wording of this finding carries.
crates/gateway-s3/src/multipart.rs:201 | CONVENTION | deadline | Out of scope by the brief ("a request-body deadline for ListParts' body check (#1191)", brief.md Scope) and by the iteration-2 sign-off. Declined with issue reference #1191 (open: "s3: the front door has no request-body deadline, so a stalled client holds a handler until it disconnects"), which names ListParts and ListMultipartUploads' `intact_body` read and asks for one bound on every route but UploadPart. UploadPart has its own bound in this slice (`PartBody`, crates/gateway-s3/src/multipart_body.rs). The in-code `// deferred: #1191` marker at the body check (:300) records the same deferral.
crates/gateway-s3/src/multipart.rs:300 | CONVENTION | deadline | Same decision as multipart.rs:201 (the `// deferred: #1191` marker itself): out of scope by the brief and the iteration-2 sign-off, declined with issue reference #1191.
crates/gateway-s3/src/multipart.rs:301 | CONVENTION | deadline | Same decision as multipart.rs:201 (the `intact_body` call ListParts reaches, iteration 2's :297): out of scope by the brief and the iteration-2 sign-off, declined with issue reference #1191.
