"""Leaf task prompts, loaded from files (getwyrd/wyrd-pdca#316; upstream eduralph/pdca-harness#1058).

Each leaf's per-run task prompt lives in ``prompts/<name>.md`` beside this module. The
driver still decides WHAT goes in (which optional pieces apply, the paths, the ids); the
files hold the WORDS, so an instance can change them without touching driver code.

File format
-----------
* An optional leading ``<!-- … -->`` comment documents the file; it is not sent.
* The text up to the first section marker is the ``main`` prompt.
* ``<!-- section: <name> -->`` on a line of its own starts a named piece the driver
  inserts into ``main`` only when it applies (e.g. the tracker link in ``publish``).
* ``{{name}}`` is a parameter. The driver fills its own; ``[prompts.params]`` in
  pdca.toml adds the instance's. An unknown name is an error, never left in the text.
* Leading and trailing blank lines of each piece are dropped; everything else is sent
  exactly as written (a paragraph is one line — the prompt does not re-wrap).

Instance overrides
------------------
``[prompts] dir`` (default ``prompts/`` in the instance root) may hold its own
``<name>.md``. A leaf's run mode picks a more specific file first:
``<name>.headless.md`` or ``<name>.interactive.md``. An override replaces only the
pieces it contains; any piece it leaves out comes from the default file.
"""
from __future__ import annotations

import re
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:  # pragma: no cover
    from .config import Config, LeafConfig

DEFAULT_DIR = Path(__file__).parent / "prompts"

_SECTION = re.compile(r"^<!-- section: ([A-Za-z0-9_]+) -->$", re.M)
_PARAM = re.compile(r"\{\{\s*([A-Za-z_][A-Za-z0-9_]*)\s*\}\}")
_DOC = re.compile(r"\A<!--(?! section:).*?-->[ \t]*\n", re.S)


class PromptError(ValueError):
    """A prompt file is missing a piece, or names a parameter nobody supplies."""


def _parse(path: Path) -> dict[str, str]:
    text = path.read_text(encoding="utf-8")
    text = _DOC.sub("", text, count=1)
    parts = _SECTION.split(text)
    # An override that only changes a section has no `main` text before its first marker:
    # leave `main` out then, so the default's survives the overlay in load().
    sections = {"main": parts[0]} if parts[0].strip() else {}
    for name, body in zip(parts[1::2], parts[2::2]):
        sections[name] = body
    return {k: v.strip("\n") for k, v in sections.items()}


def _mode(cfg: "Config | None", leaf: "LeafConfig | str | None") -> str | None:
    # `leaf` may name the Config attribute ("publisher") so a caller holding a partial
    # config (tests pass stand-ins without every leaf) needs no attribute of its own.
    if isinstance(leaf, str):
        leaf = getattr(cfg, leaf, None)
    interactive = getattr(leaf, "interactive", None)
    if interactive is None:
        return None
    return "interactive" if interactive else "headless"


def candidates(name: str, cfg: "Config | None",
               leaf: "LeafConfig | str | None" = None) -> list[Path]:
    """Override files that would apply, most specific first (existing or not)."""
    base = getattr(cfg, "prompts_dir", None)
    if base is None:
        return []
    mode = _mode(cfg, leaf)
    names = ([f"{name}.{mode}.md"] if mode else []) + [f"{name}.md"]
    return [base / n for n in names]


class Prompt:
    def __init__(self, name: str, sections: dict[str, str], sources: list[Path],
                 params: dict[str, str]):
        self.name = name
        self.sections = sections
        self.sources = sources
        self._params = params

    def render(self, section: str = "main", **params: str) -> str:
        if section not in self.sections:
            raise PromptError(f"prompt '{self.name}' has no section '{section}' "
                              f"(read from {', '.join(map(str, self.sources))})")
        clash = sorted(set(params) & set(self._params))
        if clash:
            raise PromptError(f"[prompts.params] {', '.join(clash)} shadows a value the "
                              f"driver fills in prompt '{self.name}' — rename it")
        values = {**self._params, **params}

        def sub(m: re.Match) -> str:
            key = m.group(1)
            if key not in values:
                raise PromptError(
                    f"prompt '{self.name}' section '{section}' uses {{{{{key}}}}}, which "
                    f"neither the driver nor [prompts.params] supplies "
                    f"(available: {', '.join(sorted(values)) or 'none'})")
            return str(values[key])

        return _PARAM.sub(sub, self.sections[section])


def load(name: str, cfg: "Config | None" = None,
         leaf: "LeafConfig | str | None" = None) -> Prompt:
    """The prompt ``name``: the default file, overlaid by the instance's override, if any."""
    default = DEFAULT_DIR / f"{name}.md"
    sections = _parse(default)
    sources = [default]
    for path in candidates(name, cfg, leaf):
        if path.is_file():
            sections.update(_parse(path))
            sources.append(path)
            break
    params = dict(getattr(cfg, "prompt_params", None) or {})
    return Prompt(name, sections, sources, params)
