# Advisory review — NOT COMPLETED

The reviewer did not produce a verdict table (reviewer leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=16G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.).

<!-- pdca:leaf-status infra-empty -->

Failure class: **transient infra — safe to re-run.** The leaf exited non-zero either before emitting any work or on its own report of a transient API error (a lost connection, an overload or 5xx, a passing rate-limit rejection), and retries did not recover it — so it hit a rate limit or a transient API/network error rather than finishing its review of the diff; a sibling advisory leaf of a different family may already have covered it. See `check-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.
