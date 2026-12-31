- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/listing.rs:113`: Appending `char::MAX` does not put the continuation token past every key in the consumed group. With keys `c/1`, `c/\u{10FFFF}z`, and `d`, a one-entry delimiter page returns `c/`; resuming its token with `prefix=c/` and no delimiter returns `c/\u{10FFFF}z` again. The previous last-key token returned no keys. Represent an exhausted group explicitly and add this case to the existing test that changes listing parameters between pages.

- NEEDS-HUMAN [impl] — `crates/server/tests/listing_page_reads_are_bounded.rs:294`: The response-length assertion uses substring matching: a 69-byte body passes a declared `content-length: 690`. A complete-looking XML prefix can therefore pass the listing assertions despite an incomplete HTTP response. Parse the Content-Length header value and compare its numeric value exactly with the received byte count.

- NEEDS-HUMAN [impl] — `crates/server/tests/listing_page_reads_are_bounded.rs:202`: Discarding the server's JoinHandle detaches it. Dropping `World` leaves its listener, gateway, and in-memory metadata alive until the test runtime shuts down, so successive worlds retain resources and violate the rubric's abort-on-drop requirement. Retain the handle and abort it on drop, following the existing fixture pattern at `crates/server/tests/multipart_gateway_seam.rs:289`.

No additional reuse, simplification, or efficiency findings. Source inspection and small boundary checks support these findings; full-suite results were taken from the frozen gate logs, not rerun.

<!-- pdca:leaf-complete -->
