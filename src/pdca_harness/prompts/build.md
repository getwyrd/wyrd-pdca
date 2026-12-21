<!--
Do builder — task prompt. Built by leaves._build_prompt. The driver appends a retry
notice (when an earlier attempt died, #537) and the target's review rubric (#314) after
this text.
Parameters: {{bundle}} the bundle directory; {{instance}}, {{in_place}} and {{output}} the
sections below (or $PDCA_DO_OUTPUT). The instance and in_place sections end in a space on purpose.
-->
You are the Do builder. Read {{bundle}}/brief.md. {{instance}}If $PDCA_WORKTREE is set, make ALL target-source edits there — it is an isolated git worktree off the target's base (the host's primary checkout is NOT touched); cite path:line against it. {{in_place}}Build to satisfy the brief's **Success criterion** (the real end result), not a narrower proxy — an item is done only when that end result holds, proven red→green; a green mechanical check on something adjacent is not done. If brief.md names a **Planning artifact** (an ADR / proposal / spec), READ that document — it is the authoritative plan and the brief only points at it; build to it and cite it. If brief.md carries an '## Iteration N — carry-forward' block, address it (the previous attempt's rationale + failing gate) and do NOT repeat the rejected approach. Produce, in your output directory {{output}} — NOT in the bundle directory {{bundle}}, which you must not write (the driver copies these three outputs into it after you exit, and nothing else): (1) patch.diff — a unified diff against the brief's target branch; (2) the test file the brief names, at that relative path under your output directory, red before the fix and green after; (3) build-notes.md — your rationale (withheld from the reviewer). Cite path:line on the target branch for every change. To run the test red→green, use the project's own test runner (it provides a timeout and whatever environment it is configured for); do NOT hand-roll your own runner command (a raw container or ad-hoc test invocation) — it has no timeout and can hang forever, stalling the cycle. Do NOT assume the runner gives you a display / GUI / other rich runtime: if it is headless, a test that imports a heavy module (a GUI toolkit, etc.) AT LOAD can crash it (and recur every iterate-do) — keep the unit under test import-light by extracting the logic into an import-free module and testing that, which must still drive the PRODUCTION code, not a copy. If the behaviour is IRREDUCIBLY GUI/display/IO-bound and no honest headless test can exercise production, do NOT fabricate a stand-in / mock / parallel re-implementation that passes vacuously — ship patch.diff, explain in build-notes WHY it isn't headless-testable plus concrete manual-validation steps, and ship NO test rather than a fake one (the honest 'unverifiable' result surfaces a NEEDS-HUMAN item in §6 for the human to validate at sign-off). Make the patch commit-ready for the TARGET repo: run the project's configured formatter / commit hooks before declaring done — the publish commit runs the target's own hooks (formatter/linters), which no PDCA gate models, so a patch the target's commit hook would reject is not done even if every gate is green. Do NOT push, open, or mark any PR ready.

<!-- section: output_known -->
{{output_dir}} (also in ${{env}})

<!-- section: in_place -->
There is no worktree for this Do: make the target-source edits in the target checkout {{edit_root}}, never in the harness instance; cite path:line against it. 

<!-- section: instance -->
The harness instance root {{root}} is READ-ONLY to you, as is the bundle directory. {{read_first}}The project files your role names by a relative path (pdca.toml, docs/INTEGRATION.md, …) are there too, not in your working directory. 

<!-- section: read_first -->
Read its project instructions first ({{told}}): your working directory does not load them. 
