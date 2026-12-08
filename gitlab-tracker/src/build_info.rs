//! What this build is: its version, the commit it comes from and how it was
//! built (see `build.rs`). Settings › About shows it, the crash reports start
//! with it.

/// The facts `build.rs` recorded, as text; empty when unknown.
#[derive(Clone, Copy, Debug)]
pub struct Raw {
    pub version: &'static str,
    pub sha: &'static str,
    pub tag: &'static str,
    pub ahead: &'static str,
    pub dirty: &'static str,
    pub ci_tag: &'static str,
    /// Set for a package from crates.io (published from a release's tag).
    pub packaged: &'static str,
    pub target: &'static str,
    pub profile: &'static str,
    pub rustc: &'static str,
    pub built_at: &'static str,
    pub egui: &'static str,
    pub bevel: &'static str,
}

/// This binary's.
pub const RAW: Raw = Raw {
    version: env!("CARGO_PKG_VERSION"),
    sha: env!("GT_GIT_SHA"),
    tag: env!("GT_GIT_TAG"),
    ahead: env!("GT_GIT_AHEAD"),
    dirty: env!("GT_GIT_DIRTY"),
    ci_tag: env!("GT_CI_TAG"),
    packaged: env!("GT_PACKAGED"),
    target: env!("GT_TARGET"),
    profile: env!("GT_PROFILE"),
    rustc: env!("GT_RUSTC"),
    built_at: env!("GT_BUILT_AT"),
    egui: env!("GT_EGUI"),
    bevel: env!("GT_BEVEL"),
};

/// Where a build comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The released version: built from its tag, nothing changed (or the
    /// package published from it on crates.io).
    Release,
    /// Built from a checkout, after the last release or with changes.
    Local,
    /// Built without git (a source archive): the commit is unknown.
    Source,
}

/// This build, read from [`Raw`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// `Cargo.toml`'s version: the last release, for a local build.
    pub version: &'static str,
    pub sha: Option<&'static str>,
    /// The newest `v*` tag before the commit, and the commits since it.
    pub tag: Option<&'static str>,
    pub ahead: Option<u32>,
    /// Tracked files changed and not committed.
    pub dirty: bool,
    pub kind: Kind,
    pub target: &'static str,
    pub profile: &'static str,
    pub rustc: Option<&'static str>,
    pub built_at: Option<chrono::DateTime<chrono::Utc>>,
    pub egui: Option<&'static str>,
    pub bevel: Option<&'static str>,
}

fn known(s: &'static str) -> Option<&'static str> {
    (!s.is_empty()).then_some(s)
}

impl Build {
    pub fn current() -> Build {
        Build::from_raw(RAW)
    }

    pub fn from_raw(raw: Raw) -> Build {
        let sha = known(raw.sha);
        let tag = known(raw.tag);
        let ahead = raw.ahead.parse().ok();
        let dirty = !raw.dirty.is_empty();
        let released = format!("v{}", raw.version);
        let on_release_tag = tag == Some(released.as_str()) && ahead == Some(0) && !dirty;
        let packaged = !raw.packaged.is_empty();
        let kind = if raw.ci_tag == released || on_release_tag || packaged {
            Kind::Release
        } else if sha.is_some() {
            Kind::Local
        } else {
            Kind::Source
        };
        Build {
            version: raw.version,
            sha,
            tag,
            ahead,
            dirty,
            kind,
            target: raw.target,
            profile: raw.profile,
            rustc: known(raw.rustc),
            built_at: raw
                .built_at
                .parse()
                .ok()
                .and_then(|secs| chrono::DateTime::from_timestamp(secs, 0)),
            egui: known(raw.egui),
            bevel: known(raw.bevel),
        }
    }

    /// The version as the window shows it: `0.6.0` for a release, `0.6.0-dev`
    /// for a local build after it (or changed).
    pub fn version_label(&self) -> String {
        match self.kind {
            Kind::Release | Kind::Source => self.version.to_string(),
            Kind::Local => format!("{}-dev", self.version),
        }
    }

    /// One line, under the About entry: `0.6.0`, `0.6.0-dev · e07eeac`, with a
    /// `*` for uncommitted changes.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))] // Settings › About
    pub fn short_label(&self) -> String {
        match (self.kind, self.sha) {
            (Kind::Local, Some(sha)) => format!(
                "{} · {sha}{}",
                self.version_label(),
                if self.dirty { "*" } else { "" }
            ),
            _ => self.version_label(),
        }
    }

    /// The commit, in English (issues, crash reports): `e07eeac, 276 commits
    /// after v0.6.0, modified`; `None` when unknown.
    pub fn commit_line(&self) -> Option<String> {
        let sha = self.sha?;
        let mut parts = vec![sha.to_string()];
        if let (Some(tag), Some(ahead)) = (self.tag, self.ahead) {
            if ahead > 0 {
                let commits = if ahead == 1 { "commit" } else { "commits" };
                parts.push(format!("{ahead} {commits} after {tag}"));
            }
        }
        if self.dirty {
            parts.push("modified".into());
        }
        Some(parts.join(", "))
    }

    /// `0.6.0-dev (e07eeac, 276 commits after v0.6.0, modified)`: the first
    /// line of a crash report and of the copied details.
    pub fn long_label(&self) -> String {
        match self.commit_line() {
            Some(commit) => format!("{} ({commit})", self.version_label()),
            None => self.version_label(),
        }
    }

    /// The optional parts built in.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))] // Settings › About
    pub fn features() -> Vec<&'static str> {
        [
            ("gui", cfg!(feature = "gui")),
            ("notifications", cfg!(feature = "notifications")),
            ("redmine", cfg!(feature = "redmine")),
            ("stats", cfg!(feature = "stats")),
        ]
        .into_iter()
        .filter_map(|(name, on)| on.then_some(name))
        .collect()
    }

    /// The optional parts left out of this build.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))] // Settings › About
    pub fn missing_features() -> Vec<&'static str> {
        let built = Build::features();
        ["gui", "notifications", "redmine", "stats"]
            .into_iter()
            .filter(|f| !built.contains(f))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> Raw {
        Raw {
            version: "0.6.0",
            sha: "e07eeac",
            tag: "v0.6.0",
            ahead: "276",
            dirty: "",
            ci_tag: "",
            packaged: "",
            target: "x86_64-unknown-linux-gnu",
            profile: "release",
            rustc: "1.97.1",
            built_at: "1796734800",
            egui: "0.37.0",
            bevel: "0.1.2",
        }
    }

    #[test]
    fn a_checkout_after_the_tag_is_a_dev_build_of_the_last_release() {
        let build = Build::from_raw(raw());
        assert_eq!(build.kind, Kind::Local);
        assert_eq!(build.short_label(), "0.6.0-dev · e07eeac");
        assert_eq!(
            build.long_label(),
            "0.6.0-dev (e07eeac, 276 commits after v0.6.0)"
        );
    }

    #[test]
    fn uncommitted_changes_are_marked() {
        let build = Build::from_raw(Raw {
            dirty: "1",
            ..raw()
        });
        assert_eq!(build.short_label(), "0.6.0-dev · e07eeac*");
        assert_eq!(
            build.commit_line().as_deref(),
            Some("e07eeac, 276 commits after v0.6.0, modified")
        );
    }

    #[test]
    fn the_release_tag_itself_is_the_release() {
        let build = Build::from_raw(Raw {
            ahead: "0",
            ..raw()
        });
        assert_eq!(build.kind, Kind::Release);
        assert_eq!(build.short_label(), "0.6.0");
        assert_eq!(build.long_label(), "0.6.0 (e07eeac)");
        // Changed on top of the tag: no longer the release.
        let changed = Build::from_raw(Raw {
            ahead: "0",
            dirty: "1",
            ..raw()
        });
        assert_eq!(changed.kind, Kind::Local);
    }

    /// The release workflow's shallow checkout may describe no tag: its ref says it.
    #[test]
    fn the_release_workflow_builds_the_release() {
        let build = Build::from_raw(Raw {
            tag: "",
            ahead: "",
            ci_tag: "v0.6.0",
            ..raw()
        });
        assert_eq!(build.kind, Kind::Release);
        assert_eq!(build.short_label(), "0.6.0");
    }

    /// `cargo install gitlab-tracker` from crates.io: no git, the package's commit.
    #[test]
    fn a_package_from_crates_io_is_the_release() {
        let build = Build::from_raw(Raw {
            tag: "",
            ahead: "",
            packaged: "1",
            ..raw()
        });
        assert_eq!(build.kind, Kind::Release);
        assert_eq!(build.long_label(), "0.6.0 (e07eeac)");
    }

    #[test]
    fn without_git_the_commit_is_unknown_and_nothing_fails() {
        let build = Build::from_raw(Raw {
            sha: "",
            tag: "",
            ahead: "",
            built_at: "",
            rustc: "",
            ..raw()
        });
        assert_eq!(build.kind, Kind::Source);
        assert_eq!(build.long_label(), "0.6.0");
        assert_eq!(build.commit_line(), None);
        assert_eq!(build.built_at, None);
        assert_eq!(build.rustc, None);
    }

    #[test]
    fn one_commit_after_the_tag_reads_in_the_singular() {
        let build = Build::from_raw(Raw {
            ahead: "1",
            ..raw()
        });
        assert_eq!(
            build.commit_line().as_deref(),
            Some("e07eeac, 1 commit after v0.6.0")
        );
    }

    #[test]
    fn this_binary_has_a_version() {
        let build = Build::current();
        assert!(build.version_label().starts_with(env!("CARGO_PKG_VERSION")));
        assert!(!build.target.is_empty());
    }
}
