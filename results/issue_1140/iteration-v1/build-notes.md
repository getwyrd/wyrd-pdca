# Build notes — issue 1140 / gateway-s3-lib-split

Target: getwyrd/wyrd @ main, base **c4644a2** (the brief's line numbers). Every `lib.rs:N` below
is a line of `crates/gateway-s3/src/lib.rs` **on c4644a2**; every `<file>:N` without a `lib.rs:`
prefix is a line of the patched tree (`crates/gateway-s3/src/<file>`).

## 1. What the patch does

`crates/gateway-s3/src/lib.rs` (7,294 lines) is split, move-only, into:

| file | lines | holds (base source) |
|---|---:|---|
| `lib.rs` | 526 | crate docs, `forbid`, pub mods (`lib.rs:1-65`); `TlsIdentity`/`S3Config`/`S3Gateway`/`AppState`/`Server` header (`lib.rs:86-282`); the request plane's RED metrics (`lib.rs:283-404`); `handle` (`lib.rs:1786-1895`); `#[cfg(test)] mod tests;` |
| `routing.rs` | 350 | query decoding + route classification + path parsing (`lib.rs:406-509`, `555-696`, `759-830`, `3773-3797`) |
| `multipart.rs` | 79 | `MultipartOp` + its 501 arms (`lib.rs:511-553`, `2252-2280`) |
| `dispatch.rs` | 421 | `MAX_KEY_BYTES`, `dispatch`, `query_route_response`, `invalid_bucket_name`, `declared_content_length` (`lib.rs:698-710`, `1897-2250`, `2282-2310`) |
| `listing.rs` | 640 | ListObjects v1/v2 (`lib.rs:832-1454`) |
| `bulk_delete.rs` | 461 | DeleteObjects: its constants + handler (`lib.rs:712-757`, `2312-2710`) |
| `access_log.rs` | 339 | `PartialFailure`, `worst_class`, `AccessLogged`, `record_access`, `finish_response` (`lib.rs:1456-1784`) |
| `object.rs` | 693 | GET/HEAD serving, conditionals, `Range`, PUT/ETag/Content-Type responses (`lib.rs:2712-3300`, `3625-3712`) |
| `dates.rs` | 385 | HTTP-date parse/format, the shown-time clock (`lib.rs:3302-3623`, `3714-3771`) |
| `error.rs` | 281 | `xml_escape`, `error_response`, `CauseChain`, `record_gateway_error`, `gateway_error_response`, `classify` (`lib.rs:3799-4070`) |
| `tests.rs` | 934 | test module head + error-plane/access-row tests and their fixtures (`lib.rs:4074-4077`, `4079-4986`) |
| `tests/routing.rs` | 807 | path/op-label/key-limit/query-classifier/router tests (`lib.rs:4988-5801`) |
| `tests/responses.rs` | 1,468 | formatter, listing/header time, stored-metadata, conditional and range-seam tests (`lib.rs:5803-7293`) |

Success-criterion numbers (measured with `wc -l` on the patched tree): largest file in
`crates/gateway-s3/src/` is `tests/responses.rs` at 1,468 (≤ 2,500; `streaming.rs` 1,300 and
`sigv4.rs` 1,270 are untouched); `lib.rs` is 526 (< 1,000); `lib.rs` carries no inline test
module any more (`lib.rs:525-526` is `#[cfg(test)] mod tests;`). On base the same measurements
are RED: `lib.rs` 7,294 lines with a 3,223-line inline `mod tests` (`lib.rs:4072-7294`).
`patch.diff` touches 13 files, all under `crates/gateway-s3/src/` (1 modified, 12 added).

## 2. Design decisions and what I ruled out

**Seams follow the brief** (bucket / object / multipart / routing / access logging), with these
deliberate refinements:

- **Bucket operations are two files, `listing.rs` and `bulk_delete.rs`**, not one `bucket.rs`.
  The bulk-delete constants `MAX_DELETE_BODY_BYTES`/`DELETE_FANOUT` sit at `lib.rs:712-757`, far
  from their handler (`lib.rs:2312-2710`) and *before* the listing block (`lib.rs:832`). In one
  `bucket.rs`, source order would put them above the whole listing, detached from the handler;
  putting them next to it would reorder blocks. Two files keep each block in source order and
  adjacent to its user, at no edit cost. (`bucket.rs` would have been ~1,090 lines; either size
  is within limit.)
- **`dispatch.rs` separate from `routing.rs`**: `routing.rs` is the pure query/path
  classification (unit-tested in isolation); `dispatch.rs` is the async verb table that
  consumes it. One file would be ~770 lines; the split keeps the pure classifier readable alone.
- **`dates.rs` separate from `object.rs`**: the date helpers are shared by listing and object
  serving (`shown_modified`, `epoch_secs_now`, `date_header`, `civil_from_days`), so a neutral
  module avoids listing→object coupling for date code.
- **`error.rs`** holds the error-response plane (`lib.rs:3799-4070`), used by every handler.
  `percent_decode_utf8` (`lib.rs:3773-3797`), which sat just above it, is request *decoding* and
  went to `routing.rs` with `DecodedQuery`, its main user.

**What stays in `lib.rs`, and why (behaviour invariant).** `tracing` events/spans with no
explicit `target:` take their target from `module_path!()`. Four such callsites exist: the three
RED metric events (`lib.rs:368`, `lib.rs:395`, `lib.rs:397`) and the `s3.request` span in
`handle` (`lib.rs:1805`). My first cut moved them to `metrics.rs`/`dispatch.rs`; that would have
changed their target from `wyrd_gateway_s3` to `wyrd_gateway_s3::metrics` /
`wyrd_gateway_s3::dispatch` — observable in a JSON log's `target` and by any exact-target
filter. Nothing in the workspace keys on the exact string today (grep for `"wyrd_gateway_s3`
and `wyrd_gateway_s3=`: no hits; `EnvFilter` prefix directives would still match), but the
invariant is "no behaviour changes", so I kept the RED block (`lib.rs:283-404`) and `handle`
(`lib.rs:1786-1895`) in the crate root. Cost: zero code edits; `lib.rs` is 526 lines instead of
~300. The rejected alternative — moving them and pinning `target: "wyrd_gateway_s3"` — is 4 code
edits, which Scope does not permit. Every other `tracing` callsite in the moved code has an
explicit `target:` (`lib.rs:135`, `1576`, `1927`, `3916`, `3928`), so its target is unchanged.
No other module-path-sensitive construct exists (no `module_path!`, `type_name`,
`#[instrument]`, `file!`/`line!` in `lib.rs:1-4071`).

**Tests are three files, not the brief's one `tests.rs`.** The brief names `tests.rs` "from
`lib.rs:4072-7294`", but that body is 3,220 lines, which breaks the brief's own "no file over
2,500 lines" criterion. So `tests.rs` keeps the module head and the first section, with two
child modules: `tests/routing.rs` and `tests/responses.rs`. I split at section boundaries
(`lib.rs:4987`, the blank before `split_bucket_key_parses_object_paths`; `lib.rs:5802`, the
blank before `percent_decode_recovers_the_true_key`), after checking that no test helper is used
before the point where it is defined: every fixture defined after a cut is used only after it
(the `Capture`, `NoGateway`, `RecordingGateway`, `StoredMetaGateway`, signed-request helper and
range-double definitions all checked). So the children reach `tests.rs` fixtures through
`use super::*`, and no test line needed a visibility change. Effect on test paths: 15 tests
become `tests::routing::…` and 23 become `tests::responses::…`; 11 stay `tests::…`. Nothing in
the repo names these paths (grepped the test names: only `lib.rs` itself). The inner
`#![allow(clippy::disallowed_methods)]` and its `// wall-clock exempt:` comment stay at the top
of `tests.rs` (`tests.rs:1-3`); lint levels are inherited by the child modules (clippy is clean).

**Imports for the tests mirror the original single-module shape.** The test module used to get
every name through `use super::*` from the crate root. The crate root now imports only what its
own code uses, so `tests.rs` gets one import block (`tests.rs:6-28`) for the names that left the
root namespace, and each child carries only `use super::*;`. rustc counts a `tests.rs` import
that is used only through a child's glob as used (zero `unused_imports` warnings). Rejected:
(i) a `#[cfg(test)] use …` block in `lib.rs` — same line count but puts test-only imports in the
production root; (ii) explicit imports in each child — about 25 more `use` lines duplicating
`tests.rs`'s for no gain.

**Visibility.** Items that moved into a sibling module and are still reached from another
module (or from the tests) are widened to `pub(crate)`. Nothing is `pub`; no `pub use` re-export
is needed because no public item moved (`TlsIdentity`, `S3Config`, `UNKNOWN_SERVER_VERSION`,
`S3Gateway` and the five `pub mod`s stay at `lib.rs:61-65`, `lib.rs:86-281`). Items that stayed
in the root (`AppState`, `emit_request_red`, …) need no widening: child modules see the root's
private items. I chose `pub(crate)` over `pub(super)` because they are equivalent for direct
children of the root and the repo uses `pub(crate)` more (108 vs 59 occurrences across
`crates/*/src`). **Minimality is proven, not asserted:** a leave-one-out run removed each of the
65 widenings in turn and rebuilt `-p wyrd-gateway-s3 --all-targets`; every removal broke the
build (`unneeded: []`). Rejected: keeping `AccessLogged` in `lib.rs` to avoid widening its 12
fields (the tests build `AccessLogged { … }` literals at `tests.rs:678` and `tests.rs:780`). The
brief names `AccessLogged` as the access-logging seam, and field widening is a permitted edit;
the cost is 12 one-token lines.

## 3. The procedure (mechanical, replayable)

1. `python3 -I split.py <base lib.rs from c4644a2> crates/gateway-s3/src headers.py`. The script
   builds every destination file from exact base line spans in source order, joined by one
   blank line. It de-indents the test-module body by exactly 4 spaces; `rustlex.line_states`
   asserts that every multi-line string in the body is a `\`-newline continuation, whose leading
   whitespace the compiler skips (45 such lines, no literal newlines). It prefixes `pub(crate) `
   on the listed definition lines (each asserted to be a unique column-0 definition, or the
   exact member line), and inserts the `mod`/`use` header text from `headers.py`. It asserts
   that every base line 1-7294 is kept, moved or replaced exactly once. No other byte is written.
2. `cargo fmt -p wyrd-gateway-s3` (equivalently `rustfmt --edition 2021 crates/gateway-s3/src/lib.rs`).

Replay check (done): `git archive c4644a2 crates/gateway-s3/src` into scratch, then step 1, then
step 2, then `diff -r` against the patched tree → **identical**. `git apply --cached --check
patch.diff` on a fresh index of c4644a2 → applies cleanly, and the resulting blobs match the
worktree byte for byte.

The three files, verbatim (run from one directory; `split.py` imports `rustlex.py` beside it):

**`split.py`**

```python
#!/usr/bin/env python3
"""Mechanical, replayable split of crates/gateway-s3/src/lib.rs (getwyrd/wyrd#1140).

Usage: split.py <base lib.rs> <crate src dir> <headers.py>

Every destination file is built ONLY from:
  * exact line spans of the base lib.rs (1-indexed, inclusive), in base order, joined by one
    blank line where two spans meet;
  * the test-module body de-indented by exactly 4 spaces (it leaves its `mod tests { }`
    wrapper; every one of its lines is blank or starts with 4 spaces, and the only multi-line
    string literals in it are `\\`-newline continuations, whose leading whitespace the compiler
    skips -- checked by rustlex.line_states, asserted below);
  * `pub(crate) ` prefixed onto the definition line of each item in WIDEN (asserted to be a
    unique column-0 definition in the base);
  * the hand-written `mod` / `use` header text from headers.py.
No other byte is produced.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rustlex  # noqa: E402

base_path, src_dir, headers_path = sys.argv[1:4]
BASE_TEXT = open(base_path).read()
BASE = [None] + BASE_TEXT.split("\n")  # BASE[n] is line n
assert len(BASE) - 1 == 7295 and BASE[7295] == "", "unexpected base (want origin/main c4644a2)"
STATES = [None] + rustlex.line_states(BASE_TEXT)

H = {}
exec(open(headers_path).read(), H)
WIDEN = H["WIDEN"]

# ---- production spans: destination -> base line spans (source order) -------------------------
SPANS = {
    "routing.rs": [(406, 509), (555, 696), (759, 830), (3773, 3797)],
    "multipart.rs": [(511, 553), (2252, 2280)],
    "dispatch.rs": [(698, 710), (1897, 2250), (2282, 2310)],
    "bulk_delete.rs": [(712, 757), (2312, 2710)],
    "listing.rs": [(832, 1454)],
    "access_log.rs": [(1456, 1784)],
    "object.rs": [(2712, 3300), (3625, 3712)],
    "dates.rs": [(3302, 3623), (3714, 3771)],
    "error.rs": [(3799, 4070)],
}
# ---- test spans: the body of `mod tests { ... }` (base 4073..7294), de-indented ---------------
TEST_SPANS = {
    "tests.rs": [(4074, 4077), (4079, 4986)],
    "tests/routing.rs": [(4988, 5801)],
    "tests/responses.rs": [(5803, 7293)],
}
# lib.rs keeps base 1-65 (crate docs, forbid, pub mods), 85-282 (config, state, S3Gateway),
# 283-404 (the request plane's RED metrics) and 1786-1895 (`handle`): the four `tracing`
# callsites that take their target from `module_path!()` (lib.rs:368, 395, 397, 1805) stay in
# the crate root so their target stays `wyrd_gateway_s3`. Its `use` block (67-84) and the inline
# test module (4073-7294) are replaced by headers.
LIB_SPANS = [(85, 404), (1786, 1895)]

# ---- visibility widening ---------------------------------------------------------------------
DEF_RE = re.compile(r"^(async fn|fn|struct|enum|const|type) ([A-Za-z_][A-Za-z0-9_]*)\b")
defs = {}
for n in range(1, 4072):
    m = DEF_RE.match(BASE[n] or "")
    if m:
        defs.setdefault(m.group(2), []).append(n)
edited = {}
for name in WIDEN:
    lines = defs.get(name, [])
    assert len(lines) == 1, f"{name}: want one column-0 definition, found {lines}"
    edited[lines[0]] = "pub(crate) " + BASE[lines[0]]
# Associated fns / struct fields reached from another module: (base line, expected prefix,
# which is the member's 4-space indent followed by `fn <name>(` or `<field>:`).
for n, prefix in H.get("WIDEN_MEMBERS", []):
    assert BASE[n].startswith(prefix), (n, prefix, BASE[n])
    assert re.match(r"^    (fn [a-z_]+\(|[a-z_]+:)$", prefix), prefix
    assert n not in edited
    edited[n] = "    pub(crate) " + BASE[n][4:]


def line(n):
    return edited.get(n, BASE[n])


def take(spans, dedent=False):
    chunks = []
    for start, end in spans:
        out = []
        for n in range(start, end + 1):
            text = line(n)
            if dedent and text:
                assert text.startswith("    "), (n, text)
                assert STATES[n] in (None, "cont"), (n, STATES[n])
                text = text[4:]
            out.append(text)
        chunks.append("\n".join(out))
    return "\n\n".join(chunks) + "\n"


def write(rel, text):
    path = os.path.join(src_dir, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


# Every base line 1..7294 is accounted for exactly once (kept, moved, or a replaced header /
# wrapper / blank separator), so nothing is dropped or duplicated.
REPLACED = set(range(66, 85)) | {4071, 4072, 4073, 4078, 4987, 5802, 7294}
claimed = {}
for dest, spans in list(SPANS.items()) + list(TEST_SPANS.items()) + [("lib.rs", [(1, 65)] + LIB_SPANS)]:
    for s, e in spans:
        for n in range(s, e + 1):
            assert n not in claimed, (n, dest, claimed[n])
            claimed[n] = dest
blank_gaps = [n for n in range(1, 7295) if n not in claimed and n not in REPLACED]
assert all(BASE[n] == "" for n in blank_gaps), [n for n in blank_gaps if BASE[n] != ""]
assert BASE[4071] == "" and BASE[4072] == "#[cfg(test)]" and BASE[4073] == "mod tests {"
assert BASE[4078] == BASE[4987] == BASE[5802] == "" and BASE[7294] == "}"

for dest, spans in SPANS.items():
    write(dest, H["HEADERS"][dest] + "\n" + take(spans))

write("tests.rs", take([TEST_SPANS["tests.rs"][0]], dedent=True) + H["HEADERS"]["tests.rs"]
      + "\n" + take([TEST_SPANS["tests.rs"][1]], dedent=True))
for dest in ("tests/routing.rs", "tests/responses.rs"):
    write(dest, H["HEADERS"][dest] + "\n" + take(TEST_SPANS[dest], dedent=True))

lib = (take([(1, 65)]) + "\n" + H["HEADERS"]["lib.rs:mods"] + "\n" + H["HEADERS"]["lib.rs:uses"]
       + take(LIB_SPANS) + "\n" + BASE[4072] + "\nmod tests;\n")
write("lib.rs", lib)
```

**`rustlex.py`**

```python
r"""Minimal Rust lexer: enough to know, for each line, whether it STARTS inside a string
literal (and of which kind), and to blank out comments + literals for identifier scans.

line_states(text) -> list per line of one of:
    None            line starts in code (or inside a comment)
    "cont"          line starts inside a non-raw string literal right after a `\`-newline
                    escape (leading whitespace is skipped by the compiler)
    "literal"       line starts inside a string literal whose newline is PART of the value
"""


def _scan(text):
    """Yield (kind, start, end) spans: kind in {'code','comment','string','char'}."""
    i, n = 0, len(text)
    out = []
    code_start = 0

    def flush(upto):
        if upto > code_start:
            out.append(("code", code_start, upto))

    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            flush(i)
            j = text.find("\n", i)
            j = n if j == -1 else j
            out.append(("comment", i, j))
            i = code_start = j
            continue
        if two == "/*":
            flush(i)
            depth, j = 1, i + 2
            while j < n and depth:
                if text[j:j + 2] == "/*":
                    depth, j = depth + 1, j + 2
                elif text[j:j + 2] == "*/":
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            out.append(("comment", i, j))
            i = code_start = j
            continue
        # raw strings: r"..", r#".."#, br#".."#
        prev_ident = i > 0 and (text[i - 1].isalnum() or text[i - 1] == "_")
        if not prev_ident and (c == "r" or (two == "br")):
            k = i + (2 if two == "br" else 1)
            hashes = 0
            while k < n and text[k] == "#":
                hashes += 1
                k += 1
            if k < n and text[k] == '"':
                flush(i)
                close = '"' + "#" * hashes
                j = text.find(close, k + 1)
                assert j != -1, "unterminated raw string"
                j += len(close)
                out.append(("rawstring", i, j))
                i = code_start = j
                continue
        if c == '"' or (two == 'b"' and not prev_ident):
            flush(i)
            j = i + (2 if c == "b" else 1)
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(("string", i, j))
            i = code_start = j
            continue
        if c == "'" or (two == "b'" and not prev_ident):
            s = i + (2 if c == "b" else 1)
            # char literal: 'x' or '\..' ; otherwise a lifetime / label
            if s < n and text[s] == "\\":
                j = text.find("'", s + 2)
                # handle '\'' : escape then quote
                if text[s + 1] == "'":
                    j = s + 2
                flush(i)
                out.append(("char", i, j + 1))
                i = code_start = j + 1
                continue
            if s + 1 < n and text[s + 1] == "'":
                flush(i)
                out.append(("char", i, s + 2))
                i = code_start = s + 2
                continue
            # multi-byte char like '\u{e9}' handled above; 'é' (2+ bytes in str is 1 char)
            i += 1
            continue
        i += 1
    flush(n)
    return out


def line_states(text):
    spans = _scan(text)
    line_starts = [0]
    for idx, ch in enumerate(text):
        if ch == "\n":
            line_starts.append(idx + 1)
    states = [None] * len(line_starts)
    for kind, s, e in spans:
        if kind not in ("string", "rawstring"):
            continue
        for li, ls in enumerate(line_starts):
            if s < ls < e:
                # the newline just before this line is inside the literal
                prev = text[s:ls - 1]
                # count trailing backslashes of the previous physical line
                bs = len(prev) - len(prev.rstrip("\\"))
                if kind == "string" and bs % 2 == 1:
                    states[li] = "cont"
                else:
                    states[li] = "literal"
    return states


def code_only(text):
    """Text with comments and literals blanked to spaces (newlines kept)."""
    chars = list(text)
    for kind, s, e in _scan(text):
        if kind != "code":
            for k in range(s, e):
                if chars[k] != "\n":
                    chars[k] = " "
    return "".join(chars)
```

**`headers.py`**

```python
HEADERS = {}
HEADERS['routing.rs'] = """\
use axum::http::Method;

use crate::multipart::MultipartOp;
"""
HEADERS['multipart.rs'] = """\
use axum::http::StatusCode;
use axum::response::Response;

use crate::error::error_response;
use crate::request_id::RequestId;
"""
HEADERS['dispatch.rs'] = """\
use std::time::SystemTime;

use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use futures_util::StreamExt;
use wyrd_gateway_core::{ContainerGateway, ContentHash, MultipartGateway, ObjectGateway};
use wyrd_traits::BoxError;

use crate::bulk_delete::delete_objects;
use crate::error::{error_response, gateway_error_response};
use crate::listing::list_objects;
use crate::multipart::multipart_response;
use crate::object::{empty_response, put_object_response, serve_get, serve_head};
use crate::request_id::RequestId;
use crate::routing::{
    bucket_scoped_path, classify_query, foreign_subresource_on_delete, is_delete_subresource,
    percent_decode_utf8, split_bucket_key, DecodedQuery, QueryRoute, QueryTarget,
};
use crate::sigv4;
use crate::streaming;
use crate::AppState;
"""
HEADERS['bulk_delete.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::StreamExt;
use wyrd_gateway_core::{ContainerGateway, MultipartGateway, ObjectGateway};
use wyrd_traits::{BoxError, ErrorClass};

use crate::access_log::{worst_class, PartialFailure};
use crate::crypto;
use crate::error::{classify, error_response, record_gateway_error, xml_escape};
use crate::listing::list_response;
use crate::request_id::RequestId;
use crate::sigv4;
use crate::AppState;
"""
HEADERS['listing.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use wyrd_gateway_core::{ContainerGateway, ListedObject, MultipartGateway, ObjectGateway};

use crate::dates::{civil_from_days, date_header, epoch_secs_now, shown_modified};
use crate::error::{error_response, gateway_error_response, xml_escape};
use crate::object::{etag_header, quote_etag};
use crate::request_id::RequestId;
use crate::routing::query_param;
use crate::AppState;
"""
HEADERS['access_log.rs'] = """\
use std::time::SystemTime;

use axum::body::Body;
use axum::http::Method;
use axum::response::Response;
use wyrd_traits::ErrorClass;

use crate::emit_request_red;
use crate::request_id::RequestId;
"""
HEADERS['object.rs'] = """\
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use wyrd_gateway_core::{
    resolve_byte_range, ByteRange, ObjectGateway, ObjectMeta, ObjectRead, ObjectStream,
    RangeOutcome, RangeRead,
};

use crate::dates::{date_header, epoch_secs_now, http_date, parse_http_date, shown_modified};
use crate::error::{error_response, gateway_error_response};
use crate::request_id::RequestId;
use crate::AppState;
"""
HEADERS['dates.rs'] = """\
use std::time::SystemTime;

use axum::http::HeaderValue;
"""
HEADERS['error.rs'] = """\
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use wyrd_gateway_core::GatewayError;
use wyrd_traits::BoxError;

use crate::request_id::RequestId;
use crate::streaming;
"""
HEADERS['lib.rs:uses'] = """\
use std::sync::Arc;
use std::time::SystemTime;

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method};
use axum::response::Response;
use axum::Router;
use tracing::Instrument;
use wyrd_gateway_core::{ContainerGateway, MultipartGateway, ObjectGateway};
use wyrd_traits::ErrorClass;

use crate::access_log::{finish_response, PartialFailure};
use crate::dispatch::dispatch;
use crate::request_id::RequestIds;
use crate::routing::{bucket_scoped_path, is_delete_subresource, DecodedQuery};
use crate::sigv4::Credentials;
"""
HEADERS['tests.rs'] = """\

use axum::body::Body;
use axum::http::StatusCode;
use wyrd_gateway_core::{
    ByteRange, ContentHash, GatewayError, ListedObject, ObjectMeta, ObjectRead, ObjectStream,
    RangeOutcome, RangeRead,
};
use wyrd_traits::BoxError;

use crate::access_log::AccessLogged;
use crate::bulk_delete::MAX_DELETE_BODY_BYTES;
use crate::dates::{date_header, http_date, parse_imf_fixdate, parse_rfc850_date, shown_modified};
use crate::dispatch::MAX_KEY_BYTES;
use crate::error::{classify, error_response, gateway_error_response, xml_escape};
use crate::listing::{iso8601, render_contents};
use crate::multipart::MultipartOp;
use crate::object::{
    apply_object_headers, content_type_header, empty_response, etag_header, etag_matches,
    evaluate_conditionals, not_modified_response, Conditionals, Precondition,
};
use crate::routing::{
    classify_query, foreign_subresource_on_delete, parse_part_number, percent_decode_utf8,
    split_bucket_key, QueryRoute, QueryTarget,
};

mod responses;
mod routing;
"""
HEADERS['tests/routing.rs'] = """\
use super::*;
"""
HEADERS['tests/responses.rs'] = """\
use super::*;
"""
HEADERS['lib.rs:mods'] = """\
mod access_log;
mod bulk_delete;
mod dates;
mod dispatch;
mod error;
mod listing;
mod multipart;
mod object;
mod routing;
"""
WIDEN = [
    'AccessLogged',
    'Conditionals',
    'DecodedQuery',
    'MAX_DELETE_BODY_BYTES',
    'MAX_KEY_BYTES',
    'MultipartOp',
    'PartialFailure',
    'Precondition',
    'QueryRoute',
    'QueryTarget',
    'apply_object_headers',
    'bucket_scoped_path',
    'civil_from_days',
    'classify',
    'classify_query',
    'content_type_header',
    'date_header',
    'delete_objects',
    'dispatch',
    'empty_response',
    'epoch_secs_now',
    'error_response',
    'etag_header',
    'etag_matches',
    'evaluate_conditionals',
    'finish_response',
    'foreign_subresource_on_delete',
    'gateway_error_response',
    'http_date',
    'is_delete_subresource',
    'iso8601',
    'list_objects',
    'list_response',
    'multipart_response',
    'not_modified_response',
    'parse_http_date',
    'parse_imf_fixdate',
    'parse_part_number',
    'parse_rfc850_date',
    'percent_decode_utf8',
    'put_object_response',
    'query_param',
    'quote_etag',
    'record_gateway_error',
    'render_contents',
    'serve_get',
    'serve_head',
    'shown_modified',
    'split_bucket_key',
    'worst_class',
    'xml_escape',
]
WIDEN_MEMBERS = [
    (478, '    fn decode('),
    (1520, '    inner:'),
    (1521, '    request_id:'),
    (1522, '    started:'),
    (1523, '    status:'),
    (1524, '    bytes:'),
    (1530, '    declared:'),
    (1531, '    finished:'),
    (1532, '    span:'),
    (1536, '    op:'),
    (1537, '    class:'),
    (1541, '    partial_failure:'),
    (1542, '    metrics:'),
    (3183, '    fn from_headers('),
]
```

## 4. Move map (base span → destination), the citations for every moved block

```
lib.rs:1-65 -> lib.rs:1-65
lib.rs:86-404 -> lib.rs:94-412  [TlsIdentity, S3Config, UNKNOWN_SERVER_VERSION, SERVER_PRODUCT, server_header_value, is_token, impl S3Config, S3Gateway, AppState, impl Clone for AppState<G>, impl S3Gateway<G>, OPS, op_label, emit_into, preregister_red, emit_request_red]
lib.rs:1786-1895 -> lib.rs:414-523  [handle]
lib.rs:406-509 -> routing.rs:5-108  [UNSUPPORTED_SUBRESOURCES, MULTIPART_KEYS, DecodedQuery, impl DecodedQuery, QueryTarget]
lib.rs:555-696 -> routing.rs:110-251  [QueryRoute, parse_part_number, classify_query, is_delete_subresource]
lib.rs:759-830 -> routing.rs:253-324  [foreign_subresource_on_delete, split_bucket_key, bucket_scoped_path, query_param]
lib.rs:3773-3797 -> routing.rs:326-350  [percent_decode_utf8]
lib.rs:511-553 -> multipart.rs:7-49  [MultipartOp, impl MultipartOp]
lib.rs:2252-2280 -> multipart.rs:51-79  [multipart_response, multipart_not_implemented]
lib.rs:698-710 -> dispatch.rs:24-36  [MAX_KEY_BYTES]
lib.rs:1897-2250 -> dispatch.rs:38-391  [dispatch, query_route_response]
lib.rs:2282-2310 -> dispatch.rs:393-421  [invalid_bucket_name, declared_content_length]
lib.rs:712-757 -> bulk_delete.rs:16-61  [MAX_DELETE_BODY_BYTES, DELETE_FANOUT, _]
lib.rs:2312-2710 -> bulk_delete.rs:63-461  [BufferError, buffer_capped, DeleteRequest, DeleteRequestError, UNHONOURABLE_OBJECT_FIELDS, impl From<()> for DeleteRequestError, malformed_xml, delete_objects, parse_delete_request, char_data, render_delete_result]
lib.rs:832-1454 -> listing.rs:13-640  [iso8601, ListPage, compute_page, list_objects, decode_continuation_token, encode_continuation_token, url_encode_value, project_value, render_contents, render_common_prefixes, ListView, render_list_v2, render_list_v1, list_response]
lib.rs:1456-1784 -> access_log.rs:11-339  [PartialFailure, worst_class, AccessLogged, record_access, impl AccessLogged<S>, impl futures_util::Stream for AccessLogged<S>, impl Drop for AccessLogged<S>, finish_response]
lib.rs:2712-3300 -> object.rs:16-604  [serve_get, serve_head, apply_object_headers, full_object_response, partial_content_response, precondition_response, head_partial_content_response, not_modified_response, precondition_failed, range_not_satisfiable, no_such_key, honoured_range, parse_range, digits_or_empty, Conditionals, impl Conditionals<'a>, Precondition, evaluate_conditionals, etag_matches]
lib.rs:3625-3712 -> object.rs:606-693  [empty_response, put_object_response, quote_etag, etag_header, content_type_header]
lib.rs:3302-3623 -> dates.rs:5-326  [parse_http_date, epoch_secs_now, shown_modified, date_header, parse_date_field, parse_imf_fixdate, parse_rfc850_date, parse_asctime_date, month_index, is_weekday_abbrev, is_weekday_full, ymd_hms_to_epoch, days_from_civil, days_in_month, is_leap_year]
lib.rs:3714-3771 -> dates.rs:328-385  [http_date, civil_from_days]
lib.rs:3799-4070 -> error.rs:10-281  [xml_escape, error_response, CauseChain, impl std::fmt::Display for CauseChain<'_>, record_gateway_error, gateway_error_response, classify]
lib.rs:4074-4077 -> tests.rs:1-4
lib.rs:4079-4986 -> tests.rs:33-934
lib.rs:4988-5801 -> tests/routing.rs:3-807
lib.rs:5803-7293 -> tests/responses.rs:3-1468
```

(`lib.rs:86-404` is one contiguous kept block: config/state/`S3Gateway` at `lib.rs:86-281`,
then the RED block at `lib.rs:283-404`.)

## 5. Every non-moved hunk, with its reason

From `git diff --color-moved=plain --color-moved-ws=allow-indentation-change c4644a2`: 12,694
moved lines, 700 blank, and 270 non-moved +/- lines (189 added, 81 removed). Every one is in
one of these classes:

**(a) `mod` declarations (13 lines).** `lib.rs:67-75` adds the nine private modules; `mod tests
{` (`lib.rs:4073`) becomes `mod tests;` (`lib.rs:526`), and its closing `}` (`lib.rs:7294`) goes
away; `tests.rs:30-31` adds `mod responses; mod routing;`.

**(b) `use` declarations (~92 lines).** The `lib.rs` use block (`lib.rs:67-84`) is rewritten to
what the retained code uses (`lib.rs:77-92`). Each new module has its own import header (std /
external / crate groups, in rustfmt order). `tests.rs:6-28` is the test import block described
above, and `tests/routing.rs:1` and `tests/responses.rs:1` are `use super::*;`. Several old
use-block lines show as "moved" because the same `use` reappears in a new file.

**(c) Visibility widened to `pub(crate)` (65 added lines; the matching base lines show as
removed).**
- 51 items: `AccessLogged`, `Conditionals`, `DecodedQuery`, `MAX_DELETE_BODY_BYTES`,
  `MAX_KEY_BYTES`, `MultipartOp`, `PartialFailure`, `Precondition`, `QueryRoute`, `QueryTarget`,
  `apply_object_headers`, `bucket_scoped_path`, `civil_from_days`, `classify`, `classify_query`,
  `content_type_header`, `date_header`, `delete_objects`, `dispatch`, `empty_response`,
  `epoch_secs_now`, `error_response`, `etag_header`, `etag_matches`, `evaluate_conditionals`,
  `finish_response`, `foreign_subresource_on_delete`, `gateway_error_response`, `http_date`,
  `is_delete_subresource`, `iso8601`, `list_objects`, `list_response`, `multipart_response`,
  `not_modified_response`, `parse_http_date`, `parse_imf_fixdate`, `parse_part_number`,
  `parse_rfc850_date`, `percent_decode_utf8`, `put_object_response`, `query_param`,
  `quote_etag`, `record_gateway_error`, `render_contents`, `serve_get`, `serve_head`,
  `shown_modified`, `split_bucket_key`, `worst_class`, `xml_escape`.
- 2 associated fns: `DecodedQuery::decode` (`lib.rs:478` → `routing.rs:77`), called from
  `op_label` in the root and from the tests; and `Conditionals::from_headers` (`lib.rs:3183` →
  `object.rs:487`), called from the tests.
- 12 fields of `AccessLogged` (`lib.rs:1520-1524`, `1530-1532`, `1536-1537`, `1541-1542`),
  because the tests build the struct literally.

**(d) rustfmt-forced layout (20 hunks, step 2).** These are needed for `cargo fmt --check`, a
`cargo xtask ci` step. Each one is a consequence of a permitted edit, not a free reformat:
- `listing.rs:453-458`: adding `pub(crate) ` pushes `render_contents`' one-line signature
  (`lib.rs:1272`, 95 columns) to 106, so rustfmt wraps it.
- 19 hunks in the tests. The 4-space de-indent leaves 4 more columns, so rustfmt re-joins lines
  it had wrapped at the deeper indent: `tests.rs:392`, `:528`, `:907`; `tests/routing.rs:71`,
  `:341`, `:391`, `:434`, `:754`, `:761`, `:779`; `tests/responses.rs:467`, `:625`, `:709`,
  `:715`, `:734`, `:1175`, `:1225`, `:1260`, `:1293`.

  Proof that they are layout only: a token comparison of the step-1 output against the step-2
  output (comments whitespace-normalised, `\`-continuations normalised, trailing commas before a
  closing bracket ignored) is **token-identical for every file but one**. The exception is one
  rustfmt rewrite at `tests.rs:392`: `with_default(&dispatch, || { gateway_error_response(…) })`
  becomes `with_default(&dispatch, || gateway_error_response(…))`. That drops a redundant block
  around a single-expression closure body, so behaviour is the same. With that single
  substitution applied, `tests.rs` is token-identical too.

No other edits: no rename, no signature or body change, no comment change, no reordering
within a block, and no `#[allow]`.

## 6. Verification evidence

- `./engine/xtask.sh ci` (the project's gate, which runs `cargo xtask ci` in the worktree):
  **GREEN — \`xtask ci: all checks passed\`, exit 0 (log: typos, lint_docs + render_site, gitlink/unsafe/blackbox guards, \`cargo fmt --check\`, workspace clippy \`--all-targets\`, workspace build \`--all-targets\`, workspace test (231 test binaries, 0 failures; the \`wyrd_gateway_s3\` unit binary ran 97 = the 49 moved + the 48 already in checksum/crypto/request_id/sigv4/streaming, same as base), cargo-machete, cargo-deny (offline, incl. all-features advisories), conformance, statics, deploy-guard, DST clippy + 50-seed madsim run). No step skipped.**
- `cargo clippy -p wyrd-gateway-s3 --all-targets`: 0 findings. Workspace clippy inside the gate
  is green too, including the dependents `wyrd-server`, `wyrd-validate` and
  `wyrd-chunkstore-grpc`, so no public path broke and no crate outside
  `crates/gateway-s3/src/` needed an edit.
- Test inventory: 49 test fns in base `lib.rs:4073-7294` and 49 across `tests.rs` (11),
  `tests/routing.rs` (15) and `tests/responses.rs` (23). The (name, attribute set) pairs match
  exactly.
- rustdoc: the public API docs (`cargo doc -p wyrd-gateway-s3 --no-deps`) show the **same 7
  errors as base** (pre-existing: `lib.rs:5-6` `Gateway::…` links, `sigv4.rs:365`,
  `streaming.rs:35`, `:137`, `:190`). `cargo doc` is not part of `cargo xtask ci`.
- The target's pre-commit hooks: `gitleaks stdin --ignore-gitleaks-allow` over every changed
  file, as the staged-blob hook runs it, is clean. The base `lib.rs` is clean too. No filename
  matches the machine-local-file guard.

## 7. Refute-your-own-test (forced)

The brief's verification posture is (a) "net-new structure, no red to flip". A move-only
refactor has no failing assertion that the patch turns green, so I answer each question against
what *can* go red here.

- **(a) Genuine red?** The success criterion's structural checks are genuinely red on base and
  green after: on c4644a2, `wc -l crates/gateway-s3/src/lib.rs` = 7,294 (limit 1,000), and
  `grep -n 'cfg(test)' lib.rs` → `:4072` opens a 3,223-line inline module (limit 300). On the
  patch they are 526 and none. The behavioural regression net (the 49 moved tests plus the
  workspace's S3 integration tests) is green both before and after, which is the point of a
  move: there is no behavioural red to revert to. The red I could produce and did: every
  widening, removed alone, turns the build red (65 of 65). And the first-cut layout would have
  changed four tracing targets, which I caught by reading, not by a test. I name that as the
  gap in (c).
- **(b) Production path?** Yes. The tests are the original test code, compiled against the
  moved production items (not copies), via `use super::*` plus `tests.rs:6-28`. A test can only
  pass by calling the production fn, because no parallel definition exists: every item is
  defined exactly once, and `split.py` asserts each base line is claimed exactly once.
- **(c) Fixture includes the fault?** Not applicable in the usual sense, since no fault is
  injected. The honest residual: no existing test asserts the `tracing` target of the RED
  events or the `s3.request` span. A move that changed those targets would have stayed green,
  which is why I kept those four callsites in the crate root by construction (§2) instead of
  relying on the suite.

## 8. For the human at sign-off

- **Private-item rustdoc links.** 16 intra-doc links in *private* items' docs now point at
  items in a sibling module and no longer resolve under `cargo doc --document-private-items`.
  That command is run by no gate, and base already fails it with 7 unrelated errors. Measured
  on the final tree: `[gateway_error_response]` `access_log.rs:162`; `[MAX_KEY_BYTES]`
  `bulk_delete.rs:23`, `:33`; `[evaluate_conditionals]` `dates.rs:58`; `[iso8601]`
  `dates.rs:85`, `:334`; `[digits_or_empty]` `dates.rs:121`; `[MAX_DELETE_BODY_BYTES]`
  `dispatch.rs:33`; `[http_date]` `listing.rs:15`, `:19`, `:28`, `:442`;
  `[AccessLogged]` and `[empty_response]` `listing.rs:632`; `[parse_part_number]`
  `multipart.rs:10`; `[sigv4::canonical_query]` `routing.rs:66`. The public API docs are
  unaffected (§6). rustc flags a plain `use` that only a doc link uses as `unused_imports`
  (tried it: hard error under `warnings = "deny"`). The fix that stays in Scope is 10
  `#[cfg(doc)] use …;` lines across 7 files (`access_log`, `bulk_delete`, `dates` ×2,
  `dispatch`, `listing` ×3, `multipart`, `routing`), plus widening `digits_or_empty`
  (`object.rs`) for its one link. I left it out because nothing gates private docs, Scope asks
  for minimal non-move hunks, and the widening would serve a doc link rather than code. It is
  cheap to add if you want it.
- **Callsite metadata.** The relocated `tracing` callsites keep their `target` (explicit, or
  root-pinned per §2). Their `file`, `line` and `module_path` metadata change, as any edit that
  shifts lines does. The server's log layers (`crates/server/src/logging.rs:246-253`: JSON with
  `with_current_span`, or default text) emit `target` but not file, line or module path, so this
  is invisible in production logs.
- **Pre-existing inline test modules over 300 lines**, untouched: `streaming.rs:614-1300` (~686
  lines) and `sigv4.rs:817-1270` (~453 lines). I read "no inline `#[cfg(test)]` module over 300
  lines left in a production file" as applying to the split's products. The sibling #1139
  briefs (1141/1142/1143) scope the same clause to the split file family, and moving these is
  exactly the "while I'm here" change Scope forbids. They are a natural follow-up under #1139.
- **Stale cross-file citations.** `crates/validate/src/matrix.rs:250-253` (`gw!` macro),
  `crates/validate/tests/capability_matrix.rs:318-342` and a few doc comments cite
  `crates/gateway-s3/src/lib.rs:<n>`. Those line numbers were already stale on base (e.g.
  `:1865-1871` for the CopyObject refusal, which is at `lib.rs:2049-2056` on c4644a2). They now
  point into `dispatch.rs`. The tests only check the string prefix, so nothing breaks. Fixing
  them touches files outside `crates/gateway-s3/src/`, which the brief forbids, so it is a
  follow-up.
- **Ordering:** as the brief says, this conflicts with #939 (it edits `lib.rs`). Land them in
  different waves.
- No new dependency, no `Cargo.toml` change, no new crate root (the `forbid(unsafe_code)`
  guard passed in the gate).

## Appendix — `tokeq.py` (the §5(d) layout-only proof)

Usage: `python3 -I tokeq.py <dir holding rustlex.py> <step-1 file> <step-2 file>`; run per file over a copy of the tree taken between step 1 and step 2.

```python
"""Assert two Rust sources are token-identical modulo whitespace and trailing commas."""
import re, sys
sys.path.insert(0, sys.argv[1])
import rustlex

def toks(path):
    text = open(path).read()
    out = []
    for kind, s, e in rustlex._scan(text):
        seg = text[s:e]
        if kind == "comment":
            out.append(("comment", re.sub(r"\s+", " ", seg).strip()))
        elif kind in ("string", "rawstring", "char"):
            # `\`-newline continuations: the compiler skips the newline + leading whitespace
            out.append((kind, re.sub(r"\\\n\s*", "\\\n", seg) if kind == "string" else seg))
        else:
            for t in re.findall(r"[A-Za-z_0-9]+|::|->|=>|\S", seg):
                out.append(("code", t))
    # drop trailing commas (a comma directly before a closing bracket)
    res = []
    for i, t in enumerate(out):
        if t == ("code", ",") and i + 1 < len(out) and out[i + 1][0] == "code" and out[i + 1][1] in ")]}":
            continue
        res.append(t)
    return res

a, b = toks(sys.argv[2]), toks(sys.argv[3])
assert a == b, next((i, a[i], b[i]) for i in range(min(len(a), len(b))) if a[i] != b[i])
print("token-identical:", sys.argv[3], len(a), "tokens")
```

## Appendix — housekeeping observation (target-side, out of scope)

Running `cargo xtask ci` left two fixture trees, `wyrd-repo-guard-fixture-attr-strings-<pid>-8`
and `wyrd-repo-guard-fixture-nested-attr-<pid>-14` (52 KB each), in `$TMPDIR`. They come from
xtask's repo-guard tests, which do not clean up after themselves. This is unrelated to this
patch, and I removed both after the run. A possible small follow-up on the target.
