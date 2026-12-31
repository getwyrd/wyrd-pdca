Assets: metadata/namespace and its availability; boundaries: Internet → gateway (L1), gateway → zonal metadata (L4), and bucket namespace isolation (§14.1–§14.2).

No security findings in this diff. The patch strengthens listing resource bounds without an identified weakening of an existing defence.

- `crates/server/src/container_listing.rs:77` rejects pages that finish at or after the monotonic deadline; `crates/server/src/container_listing.rs:183` caps each window at 1,000 names and yields between windows. The abuse cases at `crates/server/tests/listing_page_reads_are_bounded.rs:978` and `:1027` assert errors for unfinished and late-completing reads, including non-suspending reads. This implements §14.5 “One S3 listing request…” and §14.7 “Endless object listing”.
- `crates/server/src/container_listing.rs:110` preserves the bucket prefix boundary, and `:240` uses the existing checked-page validator before consuming rows. `crates/core/src/metadata/stored_value.rs:213` rejects malformed refusal envelopes; required damaged or oversized records remain errors, covered at `crates/server/tests/listing_page_reads_are_bounded.rs:815`. No weakening found against §14.2 namespace boundaries or §14.5 “One oversized metadata value…”.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` reports all 18 new listing tests and the seeded listing race passing. `gate-logs/C4-verify.log` records 15 failures before the fix and all 18 passing afterward. The threat model includes the new mitigation and test mapping. The existing listing id-reuse deferral (#1244, §14.5) is preserved and is not a new finding.
<!-- pdca:leaf-complete -->
