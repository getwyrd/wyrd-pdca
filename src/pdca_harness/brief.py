"""Parsing the Plan artifact, ``brief.md`` (docs 02 §PLAN).

The brief is human-authored Markdown following ``templates/brief.md.tpl``. The
driver and the leaves need a few fields out of it (the test file path so iterate
can clear it; the spec fields so SUMMARY can be assembled). Parsing is
deliberately lenient: a field is read from a ``- **Label:** value`` or
``- Label: value`` bullet, case-insensitive on the label.
"""

from __future__ import annotations

import re
import textwrap
from pathlib import Path

# The colon may sit INSIDE the bold (`**Label:**`, as `brief.md.tpl` and every real
# brief write it) or outside (`**Label**:`), or there may be no bold (`Label:`). The
# trailing `\*{0,2}` after the colon absorbs the closing markers in the first shape
# so they never leak into the value; the label group excludes `*`/`:` so no marker
# leaks into the key either.
_FIELD_RE = re.compile(r"^\s*-\s*\*{0,2}([^:*]+?)\*{0,2}:\*{0,2}\s*(.*?)\s*$")


def parse_fields(brief_path: Path) -> dict[str, str]:
    """Return ``{lowercased label: value}`` for every bullet field in the brief."""
    fields: dict[str, str] = {}
    for line in brief_path.read_text(encoding="utf-8").splitlines():
        m = _FIELD_RE.match(line)
        if m:
            key = m.group(1).strip().lower()
            fields.setdefault(key, m.group(2).strip())
    return fields


# NOTE (v0.56.0 merge): upstream #336 shipped its own `whole_field`; the instance's
# #174 implementation below is kept as the single copy — it passes upstream's whole
# test_whole_field.py suite (relative indentation preserved, nested lists, ordered
# lists) and additionally anchors headings at column 0, the guard for the indented
# `#442`-in-prose corpus bug that truncated two committed briefs.


def _is_placeholder(value: str) -> bool:
    """True if a value is still the template's unfilled ``<…>`` placeholder, so a
    consumer treats it as absent. Without this, a substring gate matches the placeholder
    text itself — e.g. an untouched ``Difficulty: <low | medium | high>`` would fire a
    ``substring="high"`` advisory/variant, defeating the absent-is-safe default (#133).

    A field value is parsed line-by-line, so a *multi-line* placeholder yields only its
    first line — which opens with ``<`` but never closes. So a value counts as a
    placeholder when it opens with ``<`` and either closes with ``>`` (a single-line
    placeholder) or has no ``>`` at all (the unterminated first line of a multi-line one).
    A partly-filled value (no leading ``<``, or a closed ``<x>`` mid-text) is kept."""
    v = value.strip()
    return v.startswith("<") and (v.endswith(">") or ">" not in v)


def field(brief_path: Path, *labels: str, default: str = "") -> str:
    """First matching field value among ``labels`` (lowercased), else ``default``. A field
    left as its ``<…>`` template placeholder reads as absent (falls through to ``default``)."""
    fields = parse_fields(brief_path)
    for label in labels:
        val = fields.get(label.lower())
        if val and not _is_placeholder(val):
            return val
    return default


# The label synonyms ONE field has been authored under across the brief-shaped
# templates (issue #214): `templates/brief.md.tpl` says `Defect:` / `Scope:`, but the
# splitter and plan-pointer templates spelled the same fields `Defect / goal:` and
# `Scope (one logical fix) / out of scope:` — and a label lookup is exact, so a third
# of the corpus (30/112 briefs, measured 2026-08-15) resolved `defect` to "" and
# SUMMARY §1 adjudicated those cycles against a spec block with no defect statement.
# The templates are converged on the short spellings going forward; these tuples are
# the BACK-COMPAT read side, shared by every reader (assemble §1, the /handoff
# planner contract) so the two verdicts cannot drift apart. Order matters: the
# canonical spelling first, the historical ones after.
DEFECT_LABELS = ("defect", "goal", "defect / goal")
SCOPE_LABELS = ("scope", "scope (one logical fix) / out of scope")

# What ends a field's value: the NEXT top-level field, at column 0. Deliberately not
# `_FIELD_RE`, which tolerates leading whitespace — a brief's value routinely continues as an
# INDENTED sub-bullet (`  - **BINDING (demonstrable at Check):** …`, the shape every pointer
# brief uses), and treating that as a new field truncated the value to nothing (issue #174).
_NEXT_FIELD_RE = re.compile(r"^-[ \t]*\*{0,2}[^:*]+?\*{0,2}[ \t]*:")

# A Markdown heading ends a value — but only a real one. `line.lstrip().startswith("#")` also
# matched an indented ISSUE REFERENCE in prose (`  #442 rule`, `results/issue_407/brief.md:24`),
# which stopped extraction mid-criterion and truncated two committed briefs to roughly half.
# A heading is at column 0, is one-to-six hashes, and is followed by whitespace; `#442` fails
# both the anchor and the space.
_HEADING_RE = re.compile(r"^#{1,6}\s")


def whole_field(brief_path: Path, *labels: str, default: str = "") -> str:
    """First matching field among ``labels``, as its COMPLETE value (issue #174).

    :func:`parse_fields` is line-based, so :func:`field` returns only a field's first line. On a
    real brief that is most of the value missing — `issue_508`'s success criterion is 13,357
    characters and `field` returns 69 of them, cut mid-clause — and for a value written on the
    lines *beneath* its label it returns nothing at all. The template invites exactly that
    shape: `templates/brief.md.tpl` wraps the Success criterion placeholder over two lines.

    This returns the inline remainder plus every continuation line, stopping at the next
    ``- **Field:**`` or a Markdown heading, with internal newlines PRESERVED so a caller can
    re-indent it.

    Two deliberate differences from :func:`field`:

    * The value is **raw** — no ``_is_placeholder`` filtering. The renderer must keep showing an
      unfilled field exactly as it does today, and a caller that wants the filtering (the
      `/handoff` gate does) applies it to the reassembled value itself.
    * :func:`field` is left alone rather than widened. `publish._resolve_target` partitions its
      value on ``@``, :func:`test_files` pulls path tokens out of one line, and
      :func:`depends_on` parses an id list while ignoring trailing prose — all of them read a
      first line on purpose. Widening the accessor would reach every one; widening the callers
      that want the whole value reaches only them.
    """
    text = brief_path.read_text(encoding="utf-8")
    for label in labels:
        m = re.search(rf"^-[ \t]*\*{{0,2}}{re.escape(label)}\*{{0,2}}[ \t]*:\*{{0,2}}[ \t]*(.*)$",
                      text, re.MULTILINE | re.IGNORECASE)
        if not m:
            continue
        value = [m.group(1)]
        for line in text[m.end():].splitlines()[1:]:
            # A continuation is blank or INDENTED. Anything else at column 0 ends the value
            # (PR #175 review round 3). Two special cases had accumulated — the next field,
            # then ATX headings — and each was a guess at what else might appear there. The
            # general rule subsumes both and catches what they missed: `results/issue_256`
            # ends with a `</content>` wrapper line, which my special cases let through, so
            # §2 rendered `likely-fix </content>` where it had been a clean `likely-fix`.
            # Indentation is what distinguishes "part of this value" from "something else",
            # and every real continuation in the corpus is indented.
            if line.strip() and not line[:1].isspace():
                break
            value.append(line)
        # Dedent CONSISTENTLY (PR #175 review). The inline remainder sits at column 0 by
        # construction while every continuation carries the brief's own indentation, so a
        # plain `.strip()` dedented the first line alone. A caller re-indenting uniformly then
        # pushed the rest one level deeper — turning a value's sibling sub-bullets into
        # children of the first and changing the structure the human reads at sign-off
        # (`results/issue_364/brief.md:48-62`). Removing the continuations' COMMON indent
        # keeps their relative nesting while putting the whole value on one baseline.
        head, rest = value[0].strip(), textwrap.dedent("\n".join(value[1:])).rstrip()
        whole = "\n".join(x for x in (head, rest) if x)
        if whole:
            return whole
    return default


def disposition_hint(brief_path: Path) -> str:
    """The brief's ``- **Disposition hint:** value`` field, or "" if absent.

    The one place the disposition label is spelled, so the driver's close-fast-path
    classifier (issue #60) and any other reader share it.
    """
    return field(brief_path, "disposition hint", "disposition")


def do_model(brief_path: Path) -> str:
    """The Do backend the brief pins explicitly via ``- **Do model:** <name>`` (issue #167).

    The name is matched against a ``[[leaves.builder_variant]]`` ``model`` key to select the
    Do builder directly, bypassing the ``when`` routing. "" ⇒ unset ⇒ the ``when`` routing /
    default builder (the common case)."""
    return field(brief_path, "do model", "do_model", "builder model")


def planning_artifact(brief_path: Path) -> str:
    """The host planning artifact this brief points at, or "" if it's a self-contained brief.

    The optional ``- **Planning artifact:** <path|url>`` field (issue #67, ``plan-pointer``
    template): a reference to the host's OWN plan (an ADR / proposal / spec) that Do treats
    as authoritative. Absent ⇒ an ordinary brief that carries its own spec.
    """
    return field(brief_path, "planning artifact", "plan artifact", "plan source")


def is_placeholder(brief_path: Path) -> bool:
    """True if the brief is still an unfilled template — Slug missing or a ``<…>`` token.

    A ``brief.md`` copied from ``brief.md.tpl`` but never authored *looks* PLANNED (the
    file exists) yet carries no ticket content; ``state`` treats it as UNPLANNED so the
    Plan beat re-plans it instead of the planner being silently skipped (issue #113). The
    Slug — the first, always-filled field of any real brief — is the cheap, reliable
    sentinel: an authored slug is kebab-case, never an angle-bracket placeholder.

    Read through :func:`whole_field`, not :func:`field` (#336/#334): a brief that writes
    its Slug on the line BENEATH the label — a shape `brief.md.tpl` itself teaches and four
    briefs in one measured corpus use — reads as *placeholder* under the line-based
    accessor. That misreading is load-bearing beyond re-planning: `state()` consults the
    tracker's terminal `resolved` marker for a placeholder brief, so a live, authored,
    reopened bundle carrying a stale marker would be classified RESOLVED and abandoned.
    """
    slug = whole_field(brief_path, "slug").strip()
    return not slug or slug.startswith("<")


def test_files(brief_path: Path) -> list[Path]:
    """Paths named by the brief's test-requirement field, relative to the bundle.

    Used by the iterate transitions to unlink the shipped test (docs 03
    §clear_downstream_of_brief). Returns bundle-relative paths; the driver
    resolves them against the bundle dir.
    """
    raw = field(brief_path, "test file", "test path", "test requirement")
    if not raw:
        return []
    # Pull anything that looks like a path token out of the field value.
    tokens = re.findall(r"[\w./-]+\.\w+", raw)
    return [Path(t) for t in tokens]


def depends_on(brief_path: Path) -> list[str]:
    """Issue ids this bundle must wait for — each must be COMPLETE before it runs.

    The optional ``- **Depends on:** <id>[, <id>…]`` field (docs 09). Absent ⇒
    ``[]`` ⇒ today's sort-by-name scheduling, unaffected.
    """
    return _id_list(field(brief_path, "depends on", "depends_on"))


def depends_on_merged(brief_path: Path) -> list[str]:
    """Issue ids whose PR must be **merged** before this bundle runs (issue #107).

    The optional ``- **Depends on (merged):** <id>[, <id>…]`` field (docs 09): a stricter
    ``Depends on`` for a dependent that edits files a prerequisite also edits. Plain
    ``Depends on`` only waits for the prereq to reach COMPLETE — a draft PR, **not
    merged** — so a dependent built off the target base misses the prereq's diff and
    conflicts at merge. This gate holds the dependent until the prereq is merged into the
    base, so Do genuinely builds on the predecessor. Absent ⇒ ``[]``.
    """
    return _id_list(field(brief_path, "depends on (merged)", "depends_on_merged"))


def conflicts_with(brief_path: Path) -> list[str]:
    """Issue ids that must never run in the same concurrent wave as this bundle.

    The optional ``- **Conflicts with:** <id>[, <id>…]`` field (docs 09): a pair
    that edits a shared resource and so cannot be co-scheduled across lanes.
    """
    return _id_list(field(brief_path, "conflicts with", "conflicts_with"))


def merges_with(brief_path: Path) -> list[str]:
    """Issue ids that must land on the base together with this bundle, never alone (#412).

    The optional ``- **Merges with:** <id>[, <id>…]`` field: an atomic merge group — a
    caller-first pair, or issues planned to merge as one unit. Parsed like
    :func:`conflicts_with` (ids only on the value line, a trailing note ignored). Either
    side's declaration binds both (``waves.merge_groups``). Absent ⇒ ``[]``.
    """
    return _id_list(field(brief_path, "merges with", "merges_with"))


def stacks_on(brief_path: Path) -> list[str]:
    """Issue ids whose just-produced branch this bundle stacks on (issue #123).

    The optional ``- **Stacks on:** <id>[, <id>…]`` field: build this bundle on top of a
    prerequisite's *produced patch branch* within the SAME ``flow`` run — not waiting for
    a merge (unlike ``Depends on (merged)``) — and publish it as a separate stacked PR
    (``gh pr create --base <prereq-branch>``). Use for a planned, file-overlapping refactor
    sequence so the whole chain completes in one run. Names the immediate parent(s); the
    worktree + PR base derive from the parent's ``publish.json`` (never hand-written — the
    branch doesn't exist at Plan time). Absent ⇒ ``[]``.
    """
    return _id_list(field(brief_path, "stacks on", "stacks_on"))


# A backticked dependency token, plus any immediately-following parenthetical annotation:
#   `protoc` (build)                 → checkable, id must be "protoc"
#   `partition-cluster` (no-check: …) → exempt, nothing can detect it
_DEP_TOKEN_RE = re.compile(r"`([^`]+)`\s*(\([^)]*\))?")

# Annotations that mark a declared dependency as having no possible detect command.
_NO_CHECK_MARKERS = ("no-check", "topology")


def external_dependency_tokens(brief_path: Path) -> list[str]:
    """Backticked tokens in ``External dependencies`` that MUST each name a registered
    ``[[doctor.checks]]`` row ``id`` (issue #263).

    Registration is a forcing function, not best-effort: a dependency a human installs or
    provides is written as a **backticked token equal to that row's id** (`` `protoc` `` ↔
    ``id = "protoc"``), and the driver reconciles the two at Check. A dependency with no
    possible detect command — a topology / environment shape (a ≥3-replica cluster, a
    partition-capable stack) — is written in plain prose, or annotated ``(no-check: <why>)``
    / ``(topology …)``; either is exempt and yields no token. ``none``, and an unfilled
    ``<…>`` placeholder (``field`` reads it as absent), yield ``[]``.

    Deliberately conservative: only an explicitly-backticked token is checkable, so free
    prose can never manufacture a false "unregistered dependency". Like every brief field
    this reads the label's own line, so a token on a wrapped continuation line is missed —
    a false NEGATIVE, never a false positive.
    """
    raw = field(brief_path, "external dependencies", "external deps")
    if not raw or raw.strip().lower().rstrip(".") == "none":
        return []
    tokens: list[str] = []
    for token, annotation in _DEP_TOKEN_RE.findall(raw):
        note = (annotation or "").lower()
        if any(marker in note for marker in _NO_CHECK_MARKERS):
            continue
        token = token.strip()
        if token and token not in tokens:
            tokens.append(token)
    return tokens


def onto_branch(brief_path: Path) -> tuple[str, str] | None:
    """``(remote, branch)`` of an existing PR's head to stack a commit onto, or ``None``.

    The optional ``- **Onto branch:** <remote>/<branch>`` field (issue #54). Present ⇒
    publish contributes the fix as a commit on that branch instead of a new PR, and the
    same branch is the test base (Check's ``PDCA_BASE``), the commit base, and the push
    target. Absent ⇒ ``None`` ⇒ today's new-branch → new-PR flow. The documented shape is
    ``<remote>/<branch>``; a value with no ``/`` is treated as a branch on ``origin``.
    """
    raw = field(brief_path, "onto branch", "onto_branch").strip().strip("`").strip()
    if not raw:
        return None
    if "/" not in raw:
        return ("origin", raw)
    remote, _, branch = raw.partition("/")
    return (remote or "origin", branch)


def _clean_ref(raw: str) -> str:
    """Isolate a git ref / repo spec from a brief field side, tolerating markdown
    backticks and trailing prose. A ref / ``owner/repo`` has no spaces, so a
    fully-backtick-quoted ref (``\\`main\\``` / ``\\`owner/repo\\```) wins, else the first
    whitespace token; strip stray backticks and trailing sentence punctuation.

    The backtick span is honored only when it is the START of the field (``re.match``),
    NOT anywhere in it (#235): a base written ``main (feature branch \\`feat/x\\`)`` names
    the base ``main`` — the backticked span is a parenthetical aside about a *different*
    branch, and taking it silently resolves the wrong base (whose ref doesn't exist →
    worktree isolation was falling back to mutating the operator's checkout in place).

    **THE one parse of the target field** (issue #387). It lived in ``publish`` while the
    base-resolution ladder the harness publishes to gate scripts
    (``engine/scripts/run-verify.sh``) ends in "the brief's ``Repo + branch target``" — a
    rung reachable only from Python, so every instance re-derived this rule in bash and
    inherited the pre-#235 unanchored version. It sits here, with the other per-field
    accessors, so ``publish`` and ``gates`` (which exports the resolved value as
    ``$PDCA_BRIEF_BASE``) share one implementation and no consumer re-derives it."""
    raw = raw.strip()
    m = re.match(r"`([^`]+)`", raw)               # a fully-backtick-quoted ref at the start wins
    token = m.group(1) if m else (raw.split()[0] if raw.split() else "")
    return token.strip("`").rstrip(",.;:")


def repo_target(brief_path: Path) -> tuple[str, str]:
    """``(repo_spec, base_branch)`` of the brief's ``- **Repo + branch target:**`` field,
    e.g. ``("example-org/example-repo", "main")``; ``("", "")`` when the field is absent.

    The field is commonly written with markdown backticks and/or trailing prose after the
    branch (``owner/repo @ main (feature branch \\`feat/x\\`)``); the two sides are split on
    ``@`` and each isolated by :func:`_clean_ref`, so that style cannot corrupt the resolved
    checkout/base (see #25, #235, #262)."""
    target = field(brief_path, "repo + branch target", "repo + branch", "target")
    repo_spec, _, base = target.partition("@")
    return _clean_ref(repo_spec), _clean_ref(base)


def base_branch(brief_path: Path, default: str = "") -> str:
    """The brief's OWN base branch — the ``@`` side of ``Repo + branch target`` — or
    ``default`` (the project's default branch) when the brief names none (issue #387).

    The value publish will commit against, so a bundle-scoped verify gate that must
    establish red→green on the deploy base can be *told* it (``$PDCA_BRIEF_BASE``,
    ``gates._run_one``) instead of parsing ``brief.md`` itself."""
    return repo_target(brief_path)[1] or default


def _id_list(raw: str) -> list[str]:
    """Issue ids out of the **leading id-list** of a field value, normalised to bare ids.

    Tolerates a leading ``#`` and the ``issue_`` bundle prefix so a brief may write
    ``#36`` / ``36`` / ``issue_36`` interchangeably; matches how ``cfg.bundle(id)``
    keys bundles.

    Parses only the leading run of id tokens and **stops at the first non-id token**, so
    a trailing rationale is ignored (issue #103). ``Depends on:`` / ``Conflicts with:``
    are the only list-parsed brief fields, yet authors and the headless planner routinely
    append a note — a parenthetical, or an em-dash meaning "none" — mirroring the
    template's own ``value (explanation)`` hint; left whole, that prose parsed into bogus
    ids and crashed the whole batch in ``_check_dep_graph``. An id is a bare reference
    (an issue number ``139``, or a tracker key ``PROJ-12`` / ``AA``); a natural-language
    rationale word — lowercase letters and no digit (``no``, ``kept``, ``PR-order``) —
    ends the run, so a value of pure prose or a bare ``—`` for "none" yields ``[]``.
    """
    ids: list[str] = []
    for tok in re.findall(r"#?[\w./-]+", raw or ""):
        bare = tok.lstrip("#").removeprefix("issue_")
        is_id = any(ch.isdigit() for ch in bare) or not any(ch.islower() for ch in bare)
        if not is_id:
            break  # a rationale word — the id-list has ended
        ids.append(bare)
    return ids
