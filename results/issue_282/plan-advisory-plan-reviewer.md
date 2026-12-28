Attempted to fault the root cause, criterion and scope; could not. No actionable NEEDS-HUMAN findings.

The tracker asks to “record an expected SHA-256 for the pinned Mermaid version and verify fetched bytes” (`notes.json`, body, Suggested fix). The remaining defect is supported by `$PDCA_TARGET/docs/publishing/tools/render_site.py:581–588`: the override and default cache share an unchecked read, and a download is cached before publication. The action-pinning half is already satisfied: all 67 workflow `uses:` references have full commit hashes; the publishing actions are at `.github/workflows/docs.yml:36`, `:40`, and `:55`.

The criterion in `brief.md:15–26` is falsifiable: exit status, output bytes, cache contents, and acceptance of matching bytes are observable. The proposed isolated test seams exist at `docs/publishing/tools/render_site.py:68`, `:78`, and `:574–588`. The existing CI installs the renderer packages (`.github/workflows/ci.yml:116–117`), runs workspace tests (`xtask/src/main.rs:1696`), and invokes the real renderer through `docs_check` (`xtask/src/main.rs:2229–2239`). The digest, regression test, and README update form one logical fix; no unrelated implementation change is required by the brief.

The target checkout's origin is `https://github.com/getwyrd/wyrd.git`; HEAD, main, and origin/main all resolve to `e343dac513e6a2908fc2078859f56b74cea8630b`, matching `brief.md:3` and `:31`. No Depends on or Stacks on prerequisite is declared. The sole supplied thread comment is automated label triage, with no failed attempt, maintainer constraint, or overlooked fixed-in hint. Neither sources/ nor dependency-state.json was supplied.

<!-- pdca:leaf-complete -->
