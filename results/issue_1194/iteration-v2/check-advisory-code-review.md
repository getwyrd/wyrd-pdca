- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_body.rs:142`: Ready nonempty data clears an already-armed idle deadline without checking whether it expired; ready EOF bypasses it too at `crates/gateway-s3/src/multipart_body.rs:150`. If the task resumes after the deadline with either result ready, a body can finish and commit instead of answering `400 RequestTimeout`. The new deadline check covers only ready empty pieces and pending reads. Check an existing deadline before accepting data or EOF, preserving the exemption for time spent not reading, and add regression coverage for both late-ready branches. This confirms the frozen T4 timeout finding.

No additional reuse, simplification, or efficiency findings. The frozen T4 ListParts body-deadline finding is explicitly deferred to #1191 in the brief and is not re-raised.

Validation used the frozen gate evidence: CI passed; all 21 integration tests passed with the patch and failed by assertion without it. Diff coverage was not measured. No builds were rerun and the target was not modified.

<!-- pdca:leaf-complete -->
