//! The docs source cannot put markup that runs code on the published site (#284): raw HTML
//! in its text comes out escaped, and a script link in a YAML `href` field fails the build.
//!
//! Every leg drives `docs/publishing/tools/render_site.py` itself.

#![forbid(unsafe_code)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{json, Value};

const SCRIPT: &str = "<script>alert(1)</script>";
const SCRIPT_ESCAPED: &str = "&lt;script&gt;alert(1)&lt;/script&gt;";
const IMG: &str = "<img src=x onerror=alert(1)>";
const IMG_ESCAPED: &str = "&lt;img src=x onerror=alert(1)&gt;";

/// Evaluates one expression over the renderer and prints the string it returns.
/// argv: tools directory, scratch directory, expression, its JSON input (`data`).
const DRIVER: &str = r#"
import json
import sys
from pathlib import Path

tools, scratch, expression, data = sys.argv[1:]
sys.path.insert(0, tools)
try:
    import render_site
except Exception as e:
    sys.exit(f"setup: cannot import render_site: {e!r}")

scratch = Path(scratch)
data = json.loads(data)
renderer = render_site.Renderer(scratch / "site")


def published(url):
    return render_site.url_to_path(renderer.out, url).read_text(encoding="utf-8")


def document(text):
    # The page published for a Markdown document.
    source = scratch / "page.md"
    source.write_text(text, encoding="utf-8")
    renderer.render_source("design/adr/page.md", source, "/adr/page.html")
    return published("/adr/page.html")


def landing(content):
    # The page published for an index.yml (JSON is YAML).
    render_site.HOME_DATA = scratch / "index.yml"
    render_site.HOME_DATA.write_text(json.dumps(content), encoding="utf-8")
    renderer.out.mkdir()
    renderer.render_home()
    return published("/")


def indexes(titles):
    # The generated lists of pages, for these page URLs and titles.
    renderer.titles = titles
    renderer.build_indexes()
    return published("/architecture/diagrams/") + renderer.section_list_html("adr", set())


sys.stdout.reconfigure(encoding="utf-8")
sys.stdout.write(eval(expression))
"#;

fn tools_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask crate is nested under the workspace root")
        .join("docs/publishing/tools")
}

/// Whether the renderer's packages are installed, by the rule `docs_check`
/// (`xtask/src/main.rs`) follows: without them the test fails in CI and is skipped with a
/// warning locally.
fn renderer_deps_present() -> bool {
    static PRESENT: OnceLock<bool> = OnceLock::new();
    let present = *PRESENT.get_or_init(|| {
        let present = Command::new("python3")
            .args(["-B", "-c", "import markdown_it, yaml"])
            .output()
            .is_ok_and(|o| o.status.success());
        if !present && std::env::var_os("CI").is_none() {
            // Not `eprintln!`: the test harness hides that output when a test passes, so a
            // run that checked nothing would look like a full pass.
            writeln!(
                std::io::stderr(),
                "\nwarning: docs renderer deps not installed; every docs_render_raw_html test \
                 is SKIPPED and proves nothing, although it reports `ok`. Install them with \
                 `pip install \"markdown-it-py[linkify]==3.0.0\" \"PyYAML==6.0.2\"`."
            )
            .expect("write the skip warning");
        }
        present
    });
    assert!(
        present || std::env::var_os("CI").is_none(),
        "setup: the docs renderer deps (markdown-it-py, PyYAML) are not installed but are \
         required in CI"
    );
    present
}

/// A scratch directory for one leg, removed on drop.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `expression` returned for `data`, or the renderer's error if it refused.
fn evaluate(leg: &str, expression: &str, data: &Value) -> Result<String, String> {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("wyrd-docs-html-{leg}-{}", std::process::id())));
    // A killed run leaves its directory behind, and process ids are reused.
    let _ = std::fs::remove_dir_all(&scratch.0);
    std::fs::create_dir_all(&scratch.0).expect("setup: create the scratch directory");
    let output = Command::new("python3")
        .args(["-B", "-c", DRIVER])
        .arg(tools_dir())
        .arg(&scratch.0)
        .arg(expression)
        .arg(data.to_string())
        .output()
        .expect("setup: spawn python3");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!stderr.starts_with("setup:"), "{stderr}");
    if output.status.success() {
        Ok(String::from_utf8(output.stdout).expect("the renderer returns UTF-8"))
    } else {
        Err(stderr)
    }
}

#[track_caller]
fn render(leg: &str, expression: &str, data: &Value) -> String {
    evaluate(leg, expression, data)
        .unwrap_or_else(|e| panic!("{expression} must render {data}: {e}"))
}

const RENDER_MARKDOWN: &str = "renderer.render_markdown('design/page.md', data)[0]";
const INLINE: &str = "renderer.inline(data)";
const HOME_CONTENT: &str = "renderer.home_content(data)";
const REFERENCES_CONTENT: &str = "renderer.references_content(data)";

// ─── raw HTML in text ───────────────────────────────────────────────────────────

#[test]
fn raw_html_in_a_markdown_document_is_escaped() {
    if !renderer_deps_present() {
        return;
    }
    for (source, expected) in [
        (SCRIPT.to_string(), format!("<p>{SCRIPT_ESCAPED}</p>\n")),
        (
            format!("before {IMG} after"),
            format!("<p>before {IMG_ESCAPED} after</p>\n"),
        ),
    ] {
        assert_eq!(render("md", RENDER_MARKDOWN, &json!(source)), expected);
    }
}

#[test]
fn raw_html_in_a_yaml_text_field_is_escaped() {
    if !renderer_deps_present() {
        return;
    }
    for (source, expected) in [(SCRIPT, SCRIPT_ESCAPED), (IMG, IMG_ESCAPED)] {
        assert_eq!(render("inline", INLINE, &json!(source)), expected);

        // Every text field of the two files, so none can bypass the shared parser.
        let home = json!({
            "hero": {
                "status": source, "title": source, "lede": source, "pron": source,
                "ctas": [{ "label": source, "href": "/adr/" }],
            },
            "sections": [{
                "eyebrow": source, "heading": source, "body": [source],
                "props": [{ "term": source, "desc": source }],
                "norns": [{ "name": source, "gloss": source, "role": source }],
                "note": source, "quote": source,
            }],
        });
        let references = json!({
            "meta": { "title": source },
            "intro": source,
            "groups": [{
                "heading": source, "intro": source,
                "items": [
                    { "title": source, "href": "/adr/", "note": source },
                    { "title": source },
                ],
            }],
        });
        for (expression, data, fields) in [
            (HOME_CONTENT, home, 15),
            (REFERENCES_CONTENT, references, 7),
        ] {
            let page = render("fields", expression, &data);
            assert!(!page.contains(source), "live tag from {expression}: {page}");
            assert_eq!(page.matches(expected).count(), fields, "{page}");
        }
    }
}

// ─── `href` fields ──────────────────────────────────────────────────────────────

fn home_link(href: &str) -> Value {
    json!({ "hero": { "ctas": [{ "label": "x", "href": href }] } })
}

fn references_link(href: &str) -> Value {
    json!({ "groups": [{ "items": [{ "title": "x", "href": href }] }] })
}

#[test]
fn script_link_in_a_yaml_href_field_fails_the_build() {
    if !renderer_deps_present() {
        return;
    }
    // A browser runs all of these: it ignores case, leading control characters and
    // spaces, and tabs and newlines anywhere. The second value is how the error shows it.
    for (href, named) in [
        ("javascript:alert(1)", "'javascript:alert(1)'"),
        ("JavaScript:alert(1)", "'JavaScript:alert(1)'"),
        (" javascript:alert(1)", "' javascript:alert(1)'"),
        ("\u{1}javascript:alert(1)", r"'\x01javascript:alert(1)'"),
        ("java\tscript:alert(1)", r"'java\tscript:alert(1)'"),
        ("java\nscript:alert(1)", r"'java\nscript:alert(1)'"),
        ("data:text/html,x", "'data:text/html,x'"),
    ] {
        for (expression, data) in [
            (HOME_CONTENT, home_link(href)),
            (REFERENCES_CONTENT, references_link(href)),
        ] {
            match evaluate("href-bad", expression, &data) {
                Ok(page) => panic!("{expression} published the script link {href:?}: {page}"),
                Err(error) => assert!(
                    error.contains(&format!("ERROR href {named}")),
                    "the error must name {named}: {error}"
                ),
            }
        }
    }
}

#[test]
fn site_and_web_links_in_yaml_href_fields_are_published() {
    if !renderer_deps_present() {
        return;
    }
    for (href, escaped) in [
        ("/adr/", "/adr/"),
        (
            "https://example.org/a?b=1&c=2",
            "https://example.org/a?b=1&amp;c=2",
        ),
    ] {
        for (expression, data) in [
            (HOME_CONTENT, home_link(href)),
            (REFERENCES_CONTENT, references_link(href)),
        ] {
            let page = render("href-good", expression, &data);
            assert!(
                page.contains(&format!("href=\"{escaped}\">x</a>")),
                "{page}"
            );
        }
    }
}

// ─── text that reaches the page outside the parser ──────────────────────────────

/// A title that names a template placeholder is a title. Were the body pasted there, into
/// a `<meta>` attribute, the quotes of its own link would end the attribute and turn the
/// link's target into an event handler.
#[test]
fn template_placeholder_in_text_is_not_filled() {
    if !renderer_deps_present() {
        return;
    }
    let link = "[a](/contenteditable/autofocus/onfocus=alert(1)//)";
    let document = json!(format!("# {{{{CONTENT}}}}\n\n{{{{CONTENT}}}}\n\n{link}\n"));
    let landing = json!({
        "meta": { "title": "{{CONTENT}}", "description": "{{CONTENT}}" },
        "hero": { "lede": link },
    });
    for (expression, data) in [("document(data)", document), ("landing(data)", landing)] {
        let page = render("placeholder", expression, &data);
        assert!(
            page.contains("<meta name=\"description\" content=\"{{CONTENT}}\">"),
            "{expression} filled a placeholder in the source's text: {page}"
        );
        assert_eq!(page.matches("onfocus").count(), 1, "{page}");
    }
}

/// The generated lists link to pages by a URL made from the source file's name.
#[test]
fn quote_in_a_file_name_does_not_end_the_link_attribute() {
    if !renderer_deps_present() {
        return;
    }
    let titles = json!({
        "/architecture/diagrams/a\"onfocus=\"alert(1).html": "x",
        "/adr/a\"onfocus=\"alert(1).html": "x",
    });
    let lists = render("file-name", "indexes(data)", &titles);
    for url in [
        "/architecture/diagrams/a&quot;onfocus=&quot;alert(1).html",
        "/adr/a&quot;onfocus=&quot;alert(1).html",
    ] {
        assert!(
            lists.contains(&format!("<a href=\"{url}\">x</a>")),
            "{lists}"
        );
    }
}

// ─── controls: what the docs do use still renders ───────────────────────────────

#[test]
fn markdown_the_docs_use_renders_as_before() {
    if !renderer_deps_present() {
        return;
    }
    for (source, expected) in [
        (
            "**b** [l](https://example.org/) &mdash;",
            "<p><strong>b</strong> <a href=\"https://example.org/\">l</a> —</p>\n",
        ),
        (
            "| a |\n|---|\n| b |\n",
            "<table>\n<thead>\n<tr>\n<th>a</th>\n</tr>\n</thead>\n\
             <tbody>\n<tr>\n<td>b</td>\n</tr>\n</tbody>\n</table>\n",
        ),
        (
            "- [x] done\n- [ ] open\n",
            "<ul>\n<li class=\"task\"><input type=\"checkbox\" disabled checked> done</li>\n\
             <li class=\"task\"><input type=\"checkbox\" disabled> open</li>\n</ul>\n",
        ),
        (
            "```mermaid\ngraph TD; A-->B\n```\n",
            "<div class=\"mermaid\">\ngraph TD; A--&gt;B\n</div>\n",
        ),
    ] {
        assert_eq!(render("control", RENDER_MARKDOWN, &json!(source)), expected);
    }
    assert_eq!(
        render("control-inline", INLINE, &json!("**b** &mdash;")),
        "<strong>b</strong> —"
    );
}
