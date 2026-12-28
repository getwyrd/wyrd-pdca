//! `render_site.py` publishes the Mermaid library only when its bytes match the SHA-256
//! committed next to the pinned version (issue #282).
//!
//! Every reader of the docs site runs that script, and the job that renders the site also
//! deploys it. The bytes can arrive three ways (the download, the `.cache/` file, the file
//! `MERMAID_JS` names), and each has a leg here for wrong bytes and one for the right ones.
//!
//! No leg uses the network or the checkout's own `.cache/`. That the committed digest is
//! the real library's is checked by `cargo xtask ci`, whose docs step renders the site with
//! the real file.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Stands in for the real library: [`DRIVER`] sets the expected digest to this text's.
const GENUINE: &str = "genuine mermaid";
const TAMPERED: &str = "tampered";
const TAMPERED_SHA256: &str = "d121be3103007b41edf96f8262925f8c7d61894afe9a041843b631f69445bc57";

/// Calls the real `Renderer.ensure_mermaid` with a temp directory as the repo root and a
/// local file as the download. Arguments: tools dir, repo root, download file, genuine
/// text, and when the cached file disappears (`never`, `before-read` or `after-read`).
///
/// A file that disappears is what a second render sharing the cache can cause. Removing it
/// from inside the read puts that at a fixed point instead of leaving it to timing.
const DRIVER: &str = r#"
import hashlib, sys
from pathlib import Path

tools, root, download, genuine, vanish = sys.argv[1:]
sys.path.insert(0, tools)
import render_site

render_site.REPO_ROOT = Path(root)
render_site.MERMAID_URL = Path(download).as_uri()
render_site.MERMAID_SHA256 = hashlib.sha256(genuine.encode()).hexdigest()

vanished = []
if vanish != "never":
    read_bytes = Path.read_bytes

    def racing_read(path):
        if path.parent.name != ".cache" or vanished:
            return read_bytes(path)
        vanished.append(path)
        if vanish == "before-read":
            path.unlink()
            return read_bytes(path)
        data = read_bytes(path)
        path.unlink()
        return data

    Path.read_bytes = racing_read

renderer = render_site.Renderer(Path(root) / "out")
renderer.needs_mermaid = True
renderer.ensure_mermaid()
if vanish != "never" and not vanished:
    sys.exit("the cached file was never read, so this leg proves nothing")
"#;

/// The workspace root (`<root>/xtask` is this crate's manifest dir).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask crate is nested under the workspace root")
        .to_path_buf()
}

/// The value `render_site.py` pins for `name`, so a Mermaid upgrade leaves this test alone.
fn pinned(name: &str) -> String {
    let path = workspace_root().join("docs/publishing/tools/render_site.py");
    let script = std::fs::read_to_string(path).expect("read render_site.py");
    let prefix = format!("{name} = \"");
    script
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.strip_suffix('"'))
        .unwrap_or_else(|| panic!("render_site.py does not set {name}"))
        .to_string()
}

fn cache_name() -> String {
    format!("mermaid-{}.min.js", pinned("MERMAID_VERSION"))
}

/// Whether the renderer's Python packages are installed. The rule is `docs_check`'s
/// (`xtask/src/main.rs`): without them, warn and skip locally, fail in CI.
fn renderer_available() -> bool {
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
            "warning: docs renderer deps not installed; the Mermaid digest is NOT tested. \
             Install them with \
             `pip install \"markdown-it-py[linkify]==3.0.0\" \"PyYAML==6.0.2\"`."
        );
    }
    present
}

/// A scratch directory in the shape of a repo root, removed on drop.
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        // pid + per-process counter for uniqueness, no wall-clock read (#619).
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "wyrd-mermaid-digest-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("create fixture dir");
        Self(root)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("write fixture file");
        path
    }

    /// The file a download reads. Not written, it makes any download fail.
    fn download(&self) -> PathBuf {
        self.0.join("download.js")
    }

    fn cache(&self) -> PathBuf {
        self.0.join(".cache").join(cache_name())
    }

    fn seed_cache(&self, text: &str) {
        std::fs::create_dir_all(self.0.join(".cache")).expect("create fixture cache dir");
        std::fs::write(self.cache(), text).expect("write fixture cache file");
    }

    fn ensure_mermaid(&self, mermaid_js: Option<&Path>, vanish: &str) -> Output {
        let mut cmd = Command::new("python3");
        cmd.args(["-B", "-c", DRIVER])
            .arg(workspace_root().join("docs/publishing/tools"))
            .arg(&self.0)
            .arg(self.download())
            .args([GENUINE, vanish])
            .current_dir(&self.0)
            .env_remove("MERMAID_JS");
        if let Some(path) = mermaid_js {
            cmd.env("MERMAID_JS", path);
        }
        cmd.output().expect("spawn python3")
    }

    fn published(&self) -> Option<String> {
        std::fs::read_to_string(self.0.join("out/assets/mermaid.min.js")).ok()
    }

    /// The names in `.cache/`, so a leftover file of any name shows.
    fn cached_names(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.0.join(".cache")) else {
            return Vec::new();
        };
        entries
            .map(|e| e.expect("read cache entry").file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    fn assert_published_genuine(&self, out: &Output) {
        assert!(out.status.success(), "the render failed: {}", stderr(out));
        assert_eq!(self.published().as_deref(), Some(GENUINE));
    }

    fn assert_cached_genuine(&self) {
        assert_eq!(self.cached_names(), [cache_name()]);
        let cached = std::fs::read_to_string(self.cache()).expect("read fixture cache file");
        assert_eq!(cached, GENUINE);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The render failed because of the digest, not for some other reason: the error names
/// the source and the digest found there.
fn assert_refused(out: &Output, source: &str) {
    let err = stderr(out);
    assert!(!out.status.success(), "wrong bytes were accepted: {err}");
    for part in ["ERROR", source, "expected sha256", TAMPERED_SHA256] {
        assert!(
            err.contains(part),
            "the error does not name `{part}`: {err}"
        );
    }
}

#[test]
fn a_tampered_mermaid_js_file_fails_the_whole_render() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    let own = fx.write("own.js", TAMPERED);
    // The script itself, as the docs jobs run it, so its exit code is covered too.
    let out = Command::new("python3")
        .arg("-B")
        .arg(workspace_root().join("docs/publishing/tools/render_site.py"))
        .arg("--out")
        .arg(fx.0.join("out"))
        .env("MERMAID_JS", &own)
        .output()
        .expect("spawn python3");

    assert_refused(&out, &own.to_string_lossy());
    // The digest it wants is the committed one, not one this test supplies.
    let committed = pinned("MERMAID_SHA256");
    assert!(stderr(&out).contains(&committed), "{}", stderr(&out));
    assert_eq!(fx.published(), None);
    let kept = std::fs::read_to_string(&own).expect("the user's file is still there");
    assert_eq!(kept, TAMPERED, "the user's file was changed");
}

#[test]
fn a_genuine_mermaid_js_file_is_published_without_a_download() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    let own = fx.write("own.js", GENUINE);
    let out = fx.ensure_mermaid(Some(&own), "never");

    fx.assert_published_genuine(&out);
    assert_eq!(fx.cached_names(), [""; 0]);
}

#[test]
fn a_tampered_download_is_neither_published_nor_cached() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    fx.write("download.js", TAMPERED);
    let out = fx.ensure_mermaid(None, "never");

    assert_refused(&out, "download.js");
    assert_eq!(fx.published(), None);
    assert_eq!(fx.cached_names(), [""; 0]);
}

#[test]
fn a_genuine_download_is_published_and_cached_for_the_next_render() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    let download = fx.write("download.js", GENUINE);
    let out = fx.ensure_mermaid(None, "never");
    fx.assert_published_genuine(&out);
    fx.assert_cached_genuine();

    // With nothing left to download, only the cache can serve the second render.
    std::fs::remove_file(download).expect("remove the download");
    std::fs::remove_dir_all(fx.0.join("out")).expect("remove the first output");
    let out = fx.ensure_mermaid(None, "never");
    fx.assert_published_genuine(&out);
}

#[test]
fn a_tampered_cache_file_is_replaced_by_a_checked_download() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    fx.seed_cache(TAMPERED);
    fx.write("download.js", GENUINE);
    let out = fx.ensure_mermaid(None, "never");

    fx.assert_published_genuine(&out);
    fx.assert_cached_genuine();
}

#[test]
fn a_tampered_cache_file_is_not_published_when_the_download_is_wrong_too() {
    if !renderer_available() {
        return;
    }
    let fx = Fixture::new();
    fx.seed_cache("stale");
    fx.write("download.js", TAMPERED);
    let out = fx.ensure_mermaid(None, "never");

    assert_refused(&out, "download.js");
    assert_eq!(fx.published(), None);
    let cached = std::fs::read_to_string(fx.cache()).ok();
    assert_ne!(cached.as_deref(), Some(TAMPERED));
}

#[test]
fn a_cache_file_another_render_removes_is_downloaded_again() {
    if !renderer_available() {
        return;
    }
    for vanish in ["before-read", "after-read"] {
        let fx = Fixture::new();
        fx.seed_cache(TAMPERED);
        fx.write("download.js", GENUINE);
        let out = fx.ensure_mermaid(None, vanish);

        fx.assert_published_genuine(&out);
        fx.assert_cached_genuine();
    }
}
