Assets and boundaries: published documentation integrity and visitors’ browser execution context; Markdown/YAML/filenames → generated HTML; contributor changes → CI validation. Storage-system assets and boundaries are unchanged.

No weakened defence, new disclosure, fail-open path, supply-chain expansion, or missing abuse-case test identified in this diff. The patch strengthens rendering protections and expands CI coverage for renderer changes.

- Threat-model update — `docs/publishing/tools/render_site.py:221` and `docs/publishing/tools/render_site.py:382` establish documentation-source validation, alongside single-pass template substitution and filename escaping. However, `docs/design/architecture/14-threat-model.md:35` (§14.2 Trust boundaries), §14.1 Assets, §14.5 Attack catalog, and §14.7 Threat → test map omit this publishing surface. Record the source-to-browser boundary, its trusted templates/scripts, these mitigations, and the regression coverage in `xtask/tests/docs_render_raw_html.rs:247`. This is a model-currency finding, not an implementation weakening.

Reading-only review of the target and frozen gate evidence: C4-verify records eight passing tests with the fix and six failures without it; C4-ci records a successful rendered-site link audit. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->
