- NEEDS-HUMAN [impl] — `crates/core/src/multipart/stage.rs:1500`: The new claim that “nothing looks after the last chunk” is too strong. When the body length is an exact multiple of `chunk_size`, `run` stages the final full chunk at `crates/core/src/multipart/stage.rs:2142`, then awaits EOF through `renewing` at `crates/core/src/multipart/stage.rs:2115`. If EOF remains pending until renewal is due, that renewal can observe an Abort and return `NoSuchUpload` after all fragments have been written. Say that there is no unconditional final session check, while renewals can still observe the session until staging returns.

No introduced runtime correctness defects or material reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; did not rerun builds. The evidence records passing CI, both abort tests, and the zero-bound tests failing before the fix and passing afterward.

<!-- pdca:leaf-complete -->
