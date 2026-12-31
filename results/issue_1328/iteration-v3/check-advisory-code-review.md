- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:63`: A listing can succeed after its 60-second deadline. Tokio polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking the clock. A final synchronous metadata window can therefore cross `PAGE_BOUND` and return success; the yield at `crates/server/src/container_listing.rs:157` only helps unfinished walks. Capture one monotonic deadline and check it before accepting success. Extend the paused-clock regression at `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a final non-suspending window that finishes past the deadline: its current long-run cases expire between windows and miss this branch. This consolidates the three duplicate findings in the frozen T4 review log.

No additional correctness or reuse/simplification/efficiency findings. Validation evidence was read from the frozen gate logs; tests were not rerun and the target was not modified.

<!-- pdca:leaf-complete -->
