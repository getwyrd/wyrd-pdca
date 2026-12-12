# Rejected review findings — #1193

# One decision, the human's, made at the iteration-6 sign-off and carried in brief.md
# ("Iteration 6 — carry-forward", settled item 1). The builder of iteration 7 wrote these rows
# from that text; it made no rejection of its own. Each row is the same decision, recorded once
# per wording the reviewers have used for it (rounds 5 and 6) and once per file the order is
# made in, because the gate matches a row by file, class and phrase.
#
# Format: <file:line> | <CLASS> | <MATCH> | <reason>

crates/gateway-s3/src/multipart_listing.rs:317 | BUG | older uploads | Settled by the human at the iteration-6 sign-off: uploads on the same key stay in key-then-upload-id order, the seam's contract (crates/gateway-core/src/lib.rs:835) and the order the marker pair resumes by. It is an accepted deviation from AWS's initiation-time order, stated in docs/design/architecture/06-runtime-view.md:100. Time-ordered upload ids are tracked in a separate issue.
crates/gateway-s3/src/multipart_listing.rs:317 | BUG | ordered by initiation time | Same decision as the row above (human, iteration-6 sign-off): key-then-upload-id order is the seam's contract (crates/gateway-core/src/lib.rs:835); accepted, documented deviation (docs/design/architecture/06-runtime-view.md:100); time-ordered upload ids tracked separately.
crates/gateway-s3/src/multipart_listing.rs:317 | BUG | initiation-time order | Same decision as the row above (human, iteration-6 sign-off): key-then-upload-id order is the seam's contract (crates/gateway-core/src/lib.rs:835); accepted, documented deviation (docs/design/architecture/06-runtime-view.md:100); time-ordered upload ids tracked separately.
crates/server/src/multipart.rs:272 | BUG | older uploads | Same decision (human, iteration-6 sign-off), for the sort the composition root does: key-then-upload-id order is the seam's contract (crates/gateway-core/src/lib.rs:835); accepted, documented deviation (docs/design/architecture/06-runtime-view.md:100); time-ordered upload ids tracked separately.
crates/server/src/multipart.rs:272 | BUG | ordered by initiation time | Same decision (human, iteration-6 sign-off), for the sort the composition root does: key-then-upload-id order is the seam's contract (crates/gateway-core/src/lib.rs:835); accepted, documented deviation (docs/design/architecture/06-runtime-view.md:100); time-ordered upload ids tracked separately.
crates/server/src/multipart.rs:272 | BUG | initiation-time order | Same decision (human, iteration-6 sign-off), for the sort the composition root does: key-then-upload-id order is the seam's contract (crates/gateway-core/src/lib.rs:835); accepted, documented deviation (docs/design/architecture/06-runtime-view.md:100); time-ordered upload ids tracked separately.
