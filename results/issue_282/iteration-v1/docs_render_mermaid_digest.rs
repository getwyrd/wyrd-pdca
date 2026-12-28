//! #282: the docs renderer publishes the Mermaid library only when its bytes match the
//! SHA-256 committed next to the pinned version.
//!
//! Every reader's browser runs `assets/mermaid.min.js`, and the job that renders the site also
//! deploys it. The bytes reach `ensure_mermaid` (`docs/publishing/tools/render_site.py`) three
//! ways: the `MERMAID_JS` file, the `.cache/` file and the download. Each has a leg here that
//! feeds it wrong bytes. No leg uses the network or the checkout's own `.cache/`.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAMPERED: &str = "tampered";
const TAMPERED_SHA256: &str = "d121be3103007b41edf96f8262925f8c7d61894afe9a041843b631f69445bc57";
/// Stands in for the library in the cache and download legs, which set the module's expected
/// digest to that of these bytes.
const GENUINE: &str = "genuine";

/// Points the real module at a temp root (`argv[2]`) holding `cdn.js`, then publishes into
/// `<root>/out`.
const DRIVER: &str = r#"
import hashlib, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import render_site
root = Path(sys.argv[2])
render_site.REPO_ROOT = root
render_site.MERMAID_URL = (root / "cdn.js").as_uri()
render_site.MERMAID_SHA256 = hashlib.sha256(sys.argv[3].encode()).hexdigest()
renderer = render_site.Renderer(root / "out")
renderer.needs_mermaid = True
renderer.ensure_mermaid()
"#;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask crate is nested under the workspace root")
        .to_path_buf()
}

/// The value `render_site.py` commits for a string constant.
fn pinned(name: &str) -> String {
    let script = workspace_root().join("docs/publishing/tools/render_site.py");
    let source = std::fs::read_to_string(script).expect("read render_site.py");
    let prefix = format!("{name} = \"");
    source
        .lines()
        .find_map(|l| l.strip_prefix(prefix.as_str())?.strip_suffix('"'))
        .unwrap_or_else(|| panic!("render_site.py has no {name}"))
        .to_string()
}

/// Whether the renderer's packages are installed. The same rule as `docs_check`
/// (`xtask/src/main.rs`): required in CI, warn and skip locally.
fn renderer_deps_present() -> bool {
    let present = Command::new("python3")
        .args(["-c", "import markdown_it, yaml"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !present {
        assert!(
            std::env::var_os("CI").is_none(),
            "the docs renderer deps (markdown-it-py, PyYAML) are not installed but are \
             required in CI"
        );
        eprintln!(
            "warning: docs renderer deps not installed; skipping the Mermaid digest test. \
             Install them with `pip install \"markdown-it-py[linkify]==3.0.0\" \"PyYAML==6.0.2\"`."
        );
    }
    present
}

/// A temp root for one leg, removed on drop so a failed assertion leaves nothing behind.
struct Root(PathBuf);

impl Root {
    fn new(leg: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("wyrd-mermaid-digest-{leg}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".cache")).expect("create temp root");
        Self(dir)
    }

    fn cdn(&self) -> PathBuf {
        self.0.join("cdn.js")
    }

    fn cache(&self) -> PathBuf {
        let version = pinned("MERMAID_VERSION");
        self.0.join(format!(".cache/mermaid-{version}.min.js"))
    }

    fn published(&self) -> PathBuf {
        self.0.join("out/assets/mermaid.min.js")
    }

    /// Run `ensure_mermaid` against this root, expecting the digest of [`GENUINE`].
    fn ensure_mermaid(&self) -> Output {
        Command::new("python3")
            .args(["-B", "-c", DRIVER])
            .arg(workspace_root().join("docs/publishing/tools"))
            .arg(&self.0)
            .arg(GENUINE)
            .env_remove("MERMAID_JS")
            .output()
            .expect("spawn python3")
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

/// The file's content, or `None` when there is no such file.
fn content(path: &Path) -> Option<String> {
    match std::fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => panic!("read {}: {e}", path.display()),
    }
}

/// The run failed because of the digest, naming where the bytes came from and what they were.
fn assert_rejected(output: &Output, source: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "wrong bytes accepted: {stderr}");
    for part in ["ERROR", source, TAMPERED_SHA256] {
        assert!(stderr.contains(part), "no {part:?} in: {stderr}");
    }
}

#[test]
fn a_mermaid_js_file_with_other_bytes_fails_the_render() {
    if !renderer_deps_present() {
        return;
    }
    let root = Root::new("override");
    let file = root.0.join("mine.js");
    write(&file, TAMPERED);

    let output = Command::new("python3")
        .args(["-B", "docs/publishing/tools/render_site.py", "--out"])
        .arg(root.0.join("out"))
        .current_dir(workspace_root())
        .env("MERMAID_JS", &file)
        .output()
        .expect("spawn python3");

    assert_rejected(&output, &file.to_string_lossy());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&pinned("MERMAID_SHA256")), "{stderr}");
    assert_eq!(content(&root.published()), None);
    // The file is the user's: neither deleted nor overwritten.
    assert_eq!(content(&file).as_deref(), Some(TAMPERED));
}

#[test]
fn a_download_with_other_bytes_is_neither_published_nor_cached() {
    if !renderer_deps_present() {
        return;
    }
    let root = Root::new("download");
    write(&root.cdn(), TAMPERED);

    assert_rejected(&root.ensure_mermaid(), "cdn.js");
    assert_eq!(content(&root.published()), None);
    assert_eq!(content(&root.cache()), None);
}

#[test]
fn a_cached_file_with_other_bytes_is_replaced_by_a_checked_download() {
    if !renderer_deps_present() {
        return;
    }
    let root = Root::new("cache");
    write(&root.cache(), TAMPERED);
    write(&root.cdn(), GENUINE);

    let output = root.ensure_mermaid();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(content(&root.published()).as_deref(), Some(GENUINE));
    assert_eq!(content(&root.cache()).as_deref(), Some(GENUINE));
}

#[test]
fn a_bad_cached_file_is_not_published_when_the_download_is_bad_too() {
    if !renderer_deps_present() {
        return;
    }
    let root = Root::new("cache-and-download");
    write(&root.cache(), TAMPERED);
    write(&root.cdn(), TAMPERED);

    assert_rejected(&root.ensure_mermaid(), "cdn.js");
    assert_eq!(content(&root.published()), None);
    assert_eq!(content(&root.cache()), None);
}

#[test]
fn the_genuine_file_is_published_and_then_reused_from_the_cache() {
    if !renderer_deps_present() {
        return;
    }
    let root = Root::new("genuine");
    write(&root.cdn(), GENUINE);

    let output = root.ensure_mermaid();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(content(&root.published()).as_deref(), Some(GENUINE));

    // Nothing to download any more, so the second run can only use the cache.
    std::fs::remove_file(root.cdn()).expect("remove the download source");
    std::fs::remove_file(root.published()).expect("remove the published copy");
    let output = root.ensure_mermaid();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(content(&root.published()).as_deref(), Some(GENUINE));
}
