Assets: published documentation JavaScript integrity; boundaries: CDN / local cache / `MERMAID_JS` → docs build → readers' browsers (supply chain, §14.5).

- Threat-model currency — `docs/publishing/tools/render_site.py:608` and `docs/publishing/tools/render_site.py:618` add digest verification for all three Mermaid sources, but §14.5 **Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and §14.7 **Supply-chain** (`docs/design/architecture/14-threat-model.md:160`) omit this new mitigation and its regression coverage. Record the committed-digest requirement before publication and link `xtask/tests/docs_render_mermaid_digest.rs:212`, `xtask/tests/docs_render_mermaid_digest.rs:251`, and `xtask/tests/docs_render_mermaid_digest.rs:283` for the override, download, and cache cases. This is a documentation update, not a weakened defence.

No defence-weakening implementation findings or missing abuse-case tests identified. The patch strengthens supply-chain integrity: it publishes the same bytes it verified, rejects mismatches before publication, and replaces cached content atomically only after verification. It adds no third-party dependency or workflow permission.

Reading-only review of the diff and target source against SECURITY.md, threat-model §§14.1–14.9, and the relevant ADRs. Frozen `gate-logs/C4-verify.log` records seven passing tests with the fix and five failures without it; `gate-logs/C4-ci.log` records a successful real-library render. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
