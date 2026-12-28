- NEEDS-HUMAN [impl] — `docs/publishing/tools/render_site.py:605`: Concurrent renders with separate output directories still share the repository cache. If both read the same corrupt entry, the first removes it and the second's unconditional `cache.unlink()` raises `FileNotFoundError`, aborting recovery even when a valid replacement is available. The new deletion also allows the entry to disappear between `exists()` and `read_bytes()`. Treat disappearance during cache reading/invalidation as a cache miss and add regression coverage for concurrent recovery. This agrees with the finding recorded in `gate-logs/T4-batch-review.log`.

No additional correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no gates were rerun. The recorded validation shows five tests passing, four failing without the fix, and the full CI gate passing after a download connection-reset retry.

<!-- pdca:leaf-complete -->
