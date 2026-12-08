//! Build facts for Settings › About and the crash reports: the commit a build
//! comes from (when built from a git checkout), its target, the compiler and
//! the window toolkit's versions. Nothing here fails the build: a fact that
//! cannot be read is left empty and the app says "unknown".

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let root = manifest.parent().map(Path::to_path_buf).unwrap_or_default();

    let git = Git::read(&root);
    // A package from crates.io has no `.git`: cargo wrote the commit it was
    // published from (the release's tag) beside its manifest.
    let packaged = git
        .is_none()
        .then(|| std::fs::read_to_string(manifest.join(".cargo_vcs_info.json")).ok())
        .flatten()
        .and_then(|info| packaged_sha(&info));
    set(
        "GT_GIT_SHA",
        git.as_ref()
            .map(|g| g.sha.as_str())
            .or(packaged.as_deref())
            .unwrap_or(""),
    );
    set("GT_PACKAGED", if packaged.is_some() { "1" } else { "" });
    set(
        "GT_GIT_AHEAD",
        &git.as_ref()
            .and_then(|g| g.ahead)
            .map_or(String::new(), |n| n.to_string()),
    );
    set(
        "GT_GIT_TAG",
        git.as_ref().and_then(|g| g.tag.as_deref()).unwrap_or(""),
    );
    set(
        "GT_GIT_DIRTY",
        if git.as_ref().is_some_and(|g| g.dirty) {
            "1"
        } else {
            ""
        },
    );
    // A release workflow runs on the tag's push: a shallow checkout may hold
    // no tag to describe, the ref says it.
    let ci_tag = (env("GITHUB_REF_TYPE") == "tag").then(|| env("GITHUB_REF_NAME"));
    set("GT_CI_TAG", ci_tag.as_deref().unwrap_or(""));

    set("GT_TARGET", &env("TARGET"));
    set("GT_PROFILE", &env("PROFILE"));
    set("GT_RUSTC", &rustc_version());
    set("GT_BUILT_AT", &built_at());
    // The workspace's lock file, or the package's own (crates.io).
    let lock = std::fs::read_to_string(root.join("Cargo.lock"))
        .or_else(|_| std::fs::read_to_string(manifest.join("Cargo.lock")))
        .unwrap_or_default();
    set(
        "GT_EGUI",
        &locked_version(&lock, "egui").unwrap_or_default(),
    );
    set(
        "GT_BEVEL",
        &locked_version(&lock, "bevel-widgets").unwrap_or_default(),
    );

    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_NAME");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=build.rs");
    println!(
        "cargo:rerun-if-changed={}",
        root.join("Cargo.lock").display()
    );
    if let Some(git) = &git {
        // A new commit or a checkout: another commit. (Not the index: a plain
        // `git status` rewrites it, and would rebuild the binary each time.)
        for path in &git.watch {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        // An edited source changes "uncommitted changes": the workspace's sources.
        for dir in WATCHED_SOURCES {
            let path = root.join(dir);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

/// The workspace's folders whose edits make a build "modified".
const WATCHED_SOURCES: &[&str] = &[
    "gitlab-tracker/src",
    "gitlab-tracker/i18n",
    "gitlab-tracker/assets",
    "gitlab-tracker/Cargo.toml",
    "gitlab-tracker-core/src",
    "gitlab-tracker-gitlab/src",
    "gitlab-tracker-redmine/src",
    "gitlab-tracker-stats/src",
    "gitlab-tracker-store/src",
    "Cargo.toml",
];

fn set(key: &str, value: &str) {
    println!("cargo:rustc-env={key}={value}");
}

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

/// What git says of the checkout the build comes from.
struct Git {
    sha: String,
    /// The newest `v*` tag reachable, and the commits since it.
    tag: Option<String>,
    ahead: Option<u32>,
    /// Tracked files changed and not committed.
    dirty: bool,
    /// The files whose change means another commit or state.
    watch: Vec<PathBuf>,
}

impl Git {
    /// `None` without git, outside a checkout, or in a checkout that is not
    /// this workspace's (a source archive unpacked in another repository).
    fn read(root: &Path) -> Option<Git> {
        let top = git(root, &["rev-parse", "--show-toplevel"])?;
        let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same(Path::new(&top), root) {
            return None;
        }
        let sha = git(root, &["rev-parse", "--short=7", "HEAD"])?;
        let dirty = git(root, &["status", "--porcelain", "--untracked-files=no"])
            .is_some_and(|s| !s.is_empty());
        // `v0.6.0-276-ge07eeac`: the tag, then the commits since it.
        let (tag, ahead) = git(
            root,
            &["describe", "--tags", "--long", "--match", "v[0-9]*", "HEAD"],
        )
        .and_then(|d| {
            let mut parts = d.rsplitn(3, '-');
            let _hash = parts.next()?;
            let ahead = parts.next()?.parse().ok()?;
            Some((Some(parts.next()?.to_string()), Some(ahead)))
        })
        .unwrap_or((None, None));
        let mut watch = Vec::new();
        for name in ["HEAD", "packed-refs"] {
            if let Some(path) = git(root, &["rev-parse", "--git-path", name]) {
                watch.push(root.join(path));
            }
        }
        if let Some(branch) = git(root, &["symbolic-ref", "-q", "HEAD"]) {
            if let Some(path) = git(root, &["rev-parse", "--git-path", &branch]) {
                watch.push(root.join(path));
            }
        }
        Some(Git {
            sha,
            tag,
            ahead,
            dirty,
            watch,
        })
    }
}

/// `git <args>` run in `dir`, its output trimmed; `None` if it fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    // No optional locks: `git status` leaves the index as it is.
    let out = Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string())
}

/// The commit of `.cargo_vcs_info.json` (`"sha1": "e07eeac…"`), shortened;
/// `None` when the package was published with uncommitted changes.
fn packaged_sha(info: &str) -> Option<String> {
    let compact: String = info.split_whitespace().collect();
    if compact.contains("\"dirty\":true") {
        return None;
    }
    let rest = &compact[compact.find("\"sha1\":\"")? + 8..];
    let sha = &rest[..rest.find('"')?];
    (sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit())).then(|| sha[..7].to_string())
}

/// `rustc 1.97.1 (8bab26f4f 2026-07-14)` → `1.97.1`.
fn rustc_version() -> String {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_string))
        .unwrap_or_default()
}

/// When the build ran, in seconds since 1970 (UTC); `SOURCE_DATE_EPOCH` wins,
/// for reproducible builds.
fn built_at() -> String {
    if let Ok(epoch) = std::env::var("SOURCE_DATE_EPOCH") {
        return epoch;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(String::new(), |d| d.as_secs().to_string())
}

/// The version `Cargo.lock` holds for the package `name`.
fn locked_version(lock: &str, name: &str) -> Option<String> {
    let wanted = format!("name = \"{name}\"");
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line.trim() == wanted {
            let version = lines.next()?.trim();
            return Some(
                version
                    .strip_prefix("version = \"")?
                    .strip_suffix('"')?
                    .to_string(),
            );
        }
    }
    None
}
