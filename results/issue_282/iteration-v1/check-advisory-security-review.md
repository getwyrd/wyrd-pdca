Assets: published documentation JavaScript integrity; boundaries: CDN/cache/`MERMAID_JS` bytes → docs publisher → readers' browsers (supply chain). No storage-runtime assets or boundaries change.

- Threat-model update — `docs/publishing/tools/render_site.py:600` and `docs/publishing/tools/render_site.py:611` introduce digest enforcement for all three Mermaid sources, but `docs/design/architecture/14-threat-model.md:115` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:158` (§14.7 Supply-chain) omit this mitigation and its regression coverage. Record the publication boundary, the repository-pinned digest requirement, and the tampering tests in `xtask/tests/docs_render_mermaid_digest.rs:142`. This is a documentation finding, not a weakened defence or a missing test.

No weakened defence found. Verification precedes publication, and `docs/publishing/tools/render_site.py:616` writes the same verified buffer; rejected downloads are never cached, and mismatching override files remain untouched. The patch adds no external dependency, unsafe code, or workflow permission.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-verify.log` records five passing tests with the fix and four tampering tests failing without it. `gate-logs/C4-ci.log` records a successful full render on retry. The cache-deletion race recorded in `gate-logs/T4-batch-review.log` aborts the build; it does not bypass verification and is already covered by the correctness review.

<!-- pdca:leaf-complete -->
