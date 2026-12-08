//! Settings › About: this build (version, commit, how it was built), what it
//! runs on and where it keeps its data. "Copy details" puts it all on the
//! clipboard as Markdown, for an issue: never a token, a GitLab address, a
//! project or a person's name.
//!
//! The local data (file sizes, crash reports) is read off the window's thread,
//! each time the page is opened.

use super::*;
use crate::build_info::{Build, Kind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// The About entry's key in `settings_tab`: not a settings section.
pub(in crate::gui) const ABOUT: &str = "About";

const CHANGELOG: &str = "https://github.com/julien-langlois/gitlab-tracker/blob/main/CHANGELOG.md";
const REPOSITORY: &str = "https://github.com/julien-langlois/gitlab-tracker";

/// The width of the rows' captions.
const CAPTION: f32 = 150.0;

/// The page's state, kept by the window.
#[derive(Default)]
pub(in crate::gui) struct State {
    /// The OpenGL version and renderer, read when the window opened.
    renderer: Option<String>,
    local: Local,
}

#[derive(Default)]
enum Local {
    #[default]
    Unread,
    Reading(Receiver<LocalData>),
    Read(LocalData),
}

impl State {
    pub(in crate::gui) fn new(gl: Option<&eframe::glow::Context>) -> State {
        State {
            renderer: gl.and_then(gl_renderer),
            local: Local::Unread,
        }
    }

    /// Reads the local data again the next time the page shows.
    pub(in crate::gui) fn forget(&mut self) {
        self.local = Local::Unread;
    }

    /// The local data once read; starts reading it (off this thread) first.
    fn local(&mut self, ctx: &egui::Context) -> Option<&LocalData> {
        if let Local::Unread = self.local {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let dir = crate::storage::get_save_dir();
            std::thread::spawn(move || {
                let _ = tx.send(LocalData::read(dir.as_deref()));
                ctx.request_repaint();
            });
            self.local = Local::Reading(rx);
        }
        if let Local::Reading(rx) = &self.local {
            match rx.try_recv() {
                Ok(data) => self.local = Local::Read(data),
                // The reading thread died: nothing to show, not an error.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.local = Local::Read(LocalData::default());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        match &self.local {
            Local::Read(data) => Some(data),
            _ => None,
        }
    }
}

/// `OpenGL 4.6 (Core Profile) Mesa 24.0.9 · Mesa Intel(R) UHD Graphics`.
fn gl_renderer(gl: &eframe::glow::Context) -> Option<String> {
    use eframe::glow::{self, HasContext as _};
    // SAFETY: eframe made this context current before creating the window's
    // state; reading two of its strings takes no other input.
    let (version, renderer) = unsafe {
        (
            gl.get_parameter_string(glow::VERSION),
            gl.get_parameter_string(glow::RENDERER),
        )
    };
    let version = version.trim();
    let renderer = renderer.trim();
    (!version.is_empty()).then(|| {
        if renderer.is_empty() {
            format!("OpenGL {version}")
        } else {
            format!("OpenGL {version} · {renderer}")
        }
    })
}

/// What the page reads from the disk and the system.
#[derive(Clone, Debug, Default, PartialEq)]
struct LocalData {
    /// The config directory, the home folder shortened to `~`.
    settings_dir: Option<String>,
    /// To open it.
    settings_path: Option<PathBuf>,
    /// The databases' sizes in bytes, their write-ahead log included.
    tracker_db: Option<u64>,
    stats_db: Option<u64>,
    crash_reports: usize,
    /// `Linux 6.8.0-149-generic`.
    system: String,
    /// Wayland or X11.
    display: Option<&'static str>,
}

impl LocalData {
    fn read(dir: Option<&Path>) -> LocalData {
        let home = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf());
        let size = |name: &str| -> Option<u64> {
            let dir = dir?;
            let main = std::fs::metadata(dir.join(name)).ok()?.len();
            let wal = std::fs::metadata(dir.join(format!("{name}-wal"))).map_or(0, |m| m.len());
            Some(main + wal)
        };
        let crash_reports = dir
            .and_then(|d| std::fs::read_dir(d).ok())
            .map_or(0, |entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| crate::crash::is_report(&e.file_name().to_string_lossy()))
                    .count()
            });
        LocalData {
            settings_dir: dir.map(|d| tilde(d, home.as_deref())),
            settings_path: dir.map(Path::to_path_buf),
            tracker_db: size(gitlab_tracker_store::state_db::DB_FILE),
            stats_db: size("stats.db"),
            crash_reports,
            system: system(),
            display: display_server(),
        }
    }
}

/// `path` with the home folder written `~`: the user's name stays out of an issue.
fn tilde(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

/// The system's name, and the kernel's release on Linux.
fn system() -> String {
    let name = match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        "freebsd" => "FreeBSD",
        other => other,
    };
    let release = if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty())
    } else {
        None
    };
    match release {
        Some(release) => format!("{name} {release}"),
        None => name.to_string(),
    }
}

/// Wayland or X11, as the window was opened on (Unix desktops).
fn display_server() -> Option<&'static str> {
    if !cfg!(all(unix, not(target_os = "macos"))) {
        return None;
    }
    let set = |key: &str| std::env::var_os(key).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") {
        Some("Wayland")
    } else if set("DISPLAY") {
        Some("X11")
    } else {
        None
    }
}

/// `1.4 MB`: a size in decimal units, the unit apart to be translated.
fn size_parts(bytes: u64) -> (String, &'static str) {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return (bytes.to_string(), "B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let number = if value < 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    (number, UNITS[unit])
}

fn size_en(bytes: u64) -> String {
    let (number, unit) = size_parts(bytes);
    format!("{number} {unit}")
}

fn size_shown(bytes: u64) -> String {
    let (number, unit) = size_parts(bytes);
    format!("{number} {}", tc("file size unit", unit))
}

/// Everything "Copy details" writes.
struct Facts<'a> {
    build: &'a Build,
    features: &'a [&'static str],
    renderer: Option<&'a str>,
    language: &'a str,
    local: Option<&'a LocalData>,
}

/// The details as Markdown, in English (they go to an issue): the version on
/// the first line, then a table.
fn markdown(f: &Facts<'_>) -> String {
    let b = f.build;
    let cell = |s: &str| s.replace('|', "\\|");
    let unknown = "unknown".to_string();
    let mut rows: Vec<(&str, String)> = Vec::new();
    let mut build = vec![b.profile.to_string(), b.target.to_string()];
    if let Some(rustc) = b.rustc {
        build.push(format!("rustc {rustc}"));
    }
    if let Some(at) = b.built_at {
        build.push(at.format("%Y-%m-%d %H:%M UTC").to_string());
    }
    rows.push(("Build", build.join(" · ")));
    rows.push(("Features", f.features.join(", ")));
    match f.local {
        Some(local) => {
            let mut system = vec![local.system.clone(), std::env::consts::ARCH.to_string()];
            system.extend(local.display.map(str::to_string));
            rows.push(("System", system.join(" · ")));
        }
        None => rows.push(("System", std::env::consts::ARCH.to_string())),
    }
    rows.push((
        "Renderer",
        f.renderer.map_or(unknown.clone(), str::to_string),
    ));
    let mut interface = Vec::new();
    interface.extend(b.egui.map(|v| format!("egui {v}")));
    interface.extend(b.bevel.map(|v| format!("bevel {v}")));
    interface.push(f.language.to_string());
    rows.push(("Interface", interface.join(" · ")));
    let db = |schema: usize, bytes: Option<u64>| match bytes {
        Some(bytes) => format!("schema {schema} · {}", size_en(bytes)),
        None => format!("schema {schema} · no file"),
    };
    let local = f.local;
    rows.push((
        "tracker.db",
        db(
            gitlab_tracker_store::state_db::SCHEMA_VERSION,
            local.and_then(|l| l.tracker_db),
        ),
    ));
    #[cfg(feature = "stats")]
    rows.push((
        "stats.db",
        db(
            gitlab_tracker_stats::db::SCHEMA_VERSION,
            local.and_then(|l| l.stats_db),
        ),
    ));
    rows.push((
        "Settings",
        local
            .and_then(|l| l.settings_dir.clone())
            .unwrap_or(unknown),
    ));
    rows.push((
        "Crash reports",
        match local.map_or(0, |l| l.crash_reports) {
            0 => "none".into(),
            n => n.to_string(),
        },
    ));
    let mut text = format!("**gitlab-tracker {}**", b.version_label());
    if let Some(commit) = b.commit_line() {
        text.push_str(&format!(" ({commit})"));
    }
    text.push_str("\n\n| | |\n|---|---|\n");
    for (name, value) in rows {
        text.push_str(&format!("| {name} | {} |\n", cell(&value)));
    }
    text
}

/// The About entry at the foot of the settings' side: its name, the version
/// below it.
pub(super) fn about_entry(g: &mut GuiApp, ui: &mut Ui, build: &Build) -> bool {
    let theme = g.theme;
    let selected = g.settings_search.is_empty() && g.settings_tab == ABOUT;
    let title = tl("About");
    let version = build.short_label();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
    let response =
        bevel_widgets::tabs::Tab::new(ui.scope_id().with("settings_about"), title, selected)
            .focus_stroke(Stroke::new(2.0, theme.palette.accent))
            .show_at(ui, rect, |ui, response| {
                let p = &theme.palette;
                let painter = ui.painter();
                if selected {
                    painter.rect_filled(rect, CornerRadius::same(theme.radii.medium), p.selection);
                    painter.rect_filled(
                        Rect::from_min_size(
                            rect.left_top() + Vec2::new(0.0, 9.0),
                            Vec2::new(3.0, rect.height() - 18.0),
                        ),
                        CornerRadius::same(2),
                        p.accent,
                    );
                } else if response.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(theme.radii.medium), p.raised);
                }
                let color = if selected || response.hovered() {
                    p.text
                } else {
                    p.text_secondary
                };
                let icon_rect = Rect::from_center_size(
                    egui::pos2(rect.left() + 21.0, rect.center().y),
                    Vec2::splat(16.0),
                );
                let icon_color = if selected { p.accent } else { color };
                icons::paint(painter, icon_rect, Icon::Info, icon_color);
                let left = rect.left() + 38.0;
                let room = rect.right() - 10.0 - left;
                let font = if selected {
                    bevel_theme::fonts::semibold(theme.text_size - 0.5)
                } else {
                    bevel_theme::fonts::medium(theme.text_size - 0.5)
                };
                let name = one_line(ui, title, font, color, room);
                let line = one_line(
                    ui,
                    &version,
                    egui::FontId::monospace(theme.text_size - 2.5),
                    p.text_muted,
                    room,
                );
                let top = rect.center().y - (name.size().y + line.size().y + 1.0) / 2.0;
                let below = top + name.size().y + 1.0;
                painter.galley(egui::pos2(left, top), name, color);
                painter.galley(egui::pos2(left, below), line, p.text_muted);
            });
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.clicked()
}

/// The About page.
pub(super) fn about_page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let build = Build::current();
    let features = Build::features();
    let language = match g.language.as_deref() {
        None => super::super::i18n::system_language_name().to_string(),
        Some(code) => super::super::i18n::languages()
            .into_iter()
            .find(|(c, _)| *c == code)
            .map_or_else(|| code.to_string(), |(_, name)| name.to_string()),
    };
    let ctx = ui.ctx().clone();
    let local = g.about.local(&ctx).cloned();
    let renderer = g.about.renderer.clone();

    ui.label(semibold(tl("About"), theme.text_size + 5.0));
    ui.add_space(4.0);
    ui.label(muted(
        &theme,
        tl("This build of gitlab-tracker, what it was built with, and where it keeps its data."),
    ));
    ui.add_space(16.0);

    let mut copy = false;
    egui::Frame::new()
        .fill(theme.palette.panel)
        .stroke(crate::gui::widgets::hairline(ui.ctx(), theme.palette.border))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .inner_margin(Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(semibold(
                    format!("gitlab-tracker {}", build.version_label()),
                    theme.text_size + 9.0,
                ));
                let (text, tone) = match build.kind {
                    Kind::Release => (tl("Release"), theme.tones.blue),
                    Kind::Local => (tl("Local build"), theme.tones.amber),
                    Kind::Source => (tl("Source build"), theme.tones.gray),
                };
                crate::gui::widgets::badge(ui, &theme, &text.to_uppercase(), tone);
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let secondary = |s: String| {
                    RichText::new(s)
                        .size(theme.text_size - 0.5)
                        .color(theme.palette.text_secondary)
                };
                let dot = || secondary(" · ".into());
                match build.sha {
                    Some(sha) => {
                        ui.label(secondary(format!("{} ", tl("Commit"))));
                        ui.label(crate::gui::widgets::mono(sha, theme.text_size - 1.0));
                        if let (Some(tag), Some(ahead)) = (build.tag, build.ahead) {
                            if ahead > 0 {
                                ui.label(secondary(format!(
                                    ", {}",
                                    tn(
                                        u64::from(ahead),
                                        "{n} commit after {tag}",
                                        "{n} commits after {tag}",
                                    )
                                    .replace("{tag}", tag)
                                )));
                            }
                        }
                    }
                    None => {
                        ui.label(secondary(tl("Commit unknown").into()));
                    }
                }
                if build.dirty {
                    ui.label(dot());
                    ui.label(
                        RichText::new(tl("uncommitted changes"))
                            .size(theme.text_size - 0.5)
                            .color(theme.tones.amber.fg),
                    );
                }
                if let Some(at) = build.built_at {
                    ui.label(dot());
                    let date = at
                        .with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string();
                    ui.label(secondary(tf("built {date}", &[("date", &date)])));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                copy = button(ui, &theme, Some(Icon::Copy), tl("Copy details"), true).clicked();
                if crate::gui::widgets::link_button(ui, Icon::Document, tl("Changelog")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(CHANGELOG));
                }
                if crate::gui::widgets::link_button(ui, Icon::Bug, tl("Report an issue")).clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(crate::crash::ISSUES));
                }
            });
            ui.label(muted(
                &theme,
                tl("Copies this page as Markdown for an issue. It never holds a token, a GitLab address or a project name."),
            ));
        });

    if copy {
        let text = markdown(&Facts {
            build: &build,
            features: &features,
            renderer: renderer.as_deref(),
            language: &language,
            local: local.as_ref(),
        });
        ui.ctx().copy_text(text);
        g.app.flash(tl("Details copied"), false);
    }

    ui.add_space(16.0);
    let unknown = tl("unknown");
    facts_card(ui, &theme, tl("Build"), |ui| {
        let mut rows = Rows::new(ui, &theme);
        rows.text(tl("Version"), &build.version_label(), false);
        rows.text(tl("Commit"), &commit_shown(&build), false);
        rows.text(
            tl("Built"),
            &build.built_at.map_or_else(
                || unknown.to_string(),
                |at| {
                    at.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                },
            ),
            false,
        );
        rows.text(tl("Profile"), build.profile, false);
        rows.text(tl("Target"), build.target, true);
        rows.text(
            tl("Rust"),
            &build
                .rustc
                .map_or_else(|| unknown.to_string(), |v| format!("rustc {v}")),
            true,
        );
        rows.row(tl("Features"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for feature in &features {
                    super::super::board::chip(ui, &theme, feature, theme.tones.gray);
                }
                for feature in Build::missing_features() {
                    super::super::board::chip(
                        ui,
                        &theme,
                        &tf("{feature} · not built in", &[("feature", feature)]),
                        theme.tones.gray,
                    )
                    .tip(tl("This build was compiled without it."));
                }
            });
        });
    });

    ui.add_space(14.0);
    facts_card(ui, &theme, tl("Running on"), |ui| {
        let mut rows = Rows::new(ui, &theme);
        let system = local.as_ref().map_or_else(
            || std::env::consts::ARCH.to_string(),
            |l| format!("{} · {}", l.system, std::env::consts::ARCH),
        );
        rows.text(tl("System"), &system, false);
        if let Some(display) = local.as_ref().and_then(|l| l.display) {
            rows.text(tl("Display"), display, false);
        }
        rows.text(
            tl("Renderer"),
            renderer.as_deref().unwrap_or(unknown),
            false,
        );
        let mut toolkit = Vec::new();
        toolkit.extend(build.egui.map(|v| format!("egui {v}")));
        toolkit.extend(build.bevel.map(|v| format!("bevel {v}")));
        if !toolkit.is_empty() {
            rows.text(tl("Interface"), &toolkit.join(" · "), false);
        }
        rows.text(tl("Language"), &language, false);
    });

    ui.add_space(14.0);
    facts_card(ui, &theme, tl("Local data"), |ui| {
        let mut rows = Rows::new(ui, &theme);
        let Some(local) = &local else {
            rows.row(tl("Settings"), |ui| {
                ui.horizontal(|ui| {
                    spinner(ui, 12.0, theme.palette.accent);
                    ui.label(muted(&theme, tl("Reading…")));
                });
            });
            return;
        };
        let path = local.settings_path.clone();
        rows.row(tl("Settings"), |ui| {
            ui.horizontal(|ui| {
                let shown = local.settings_dir.as_deref().unwrap_or(unknown);
                ui.add(
                    egui::Label::new(crate::gui::widgets::mono(shown, theme.text_size - 1.0))
                        .truncate()
                        .show_tooltip_when_elided(false),
                )
                .tip(shown);
                if let Some(path) = path.filter(|p| p.exists()) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if crate::gui::widgets::ghost_button(ui, tl("Open folder")).clicked() {
                            if let Err(e) = open::that_detached(&path) {
                                tracing::warn!(error = %e, "could not open the settings folder");
                            }
                        }
                    });
                }
            });
        });
        let db = |schema: usize, bytes: Option<u64>| match bytes {
            Some(bytes) => tf(
                "schema {schema} · {size}",
                &[
                    ("schema", &schema.to_string()),
                    ("size", &size_shown(bytes)),
                ],
            ),
            None => tf(
                "schema {schema} · not created yet",
                &[("schema", &schema.to_string())],
            ),
        };
        rows.text(
            "tracker.db",
            &db(
                gitlab_tracker_store::state_db::SCHEMA_VERSION,
                local.tracker_db,
            ),
            false,
        );
        #[cfg(feature = "stats")]
        rows.text(
            "stats.db",
            &db(gitlab_tracker_stats::db::SCHEMA_VERSION, local.stats_db),
            false,
        );
        let crashes = match local.crash_reports {
            0 => tl("None").to_string(),
            n => tn(n as u64, "{n} report", "{n} reports"),
        };
        rows.text(tl("Crash reports"), &crashes, false);
    });

    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(muted(&theme, format!("{} · ", tl("MIT licence"))));
        if ui
            .add(
                egui::Label::new(
                    RichText::new(REPOSITORY.trim_start_matches("https://"))
                        .size(theme.text_size - 1.0)
                        .color(theme.palette.accent),
                )
                .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPOSITORY));
        }
    });
}

/// The commit in the window's language: `e07eeac, 276 commits after v0.6.0,
/// uncommitted changes`.
fn commit_shown(build: &Build) -> String {
    let Some(sha) = build.sha else {
        return tl("unknown").to_string();
    };
    let mut parts = vec![sha.to_string()];
    if let (Some(tag), Some(ahead)) = (build.tag, build.ahead) {
        if ahead > 0 {
            parts.push(
                tn(
                    u64::from(ahead),
                    "{n} commit after {tag}",
                    "{n} commits after {tag}",
                )
                .replace("{tag}", tag),
            );
        }
    }
    if build.dirty {
        parts.push(tl("uncommitted changes").to_string());
    }
    parts.join(", ")
}

/// A card of facts: its title, then a row per fact.
fn facts_card(ui: &mut Ui, theme: &Theme, title: &str, rows: impl FnOnce(&mut Ui)) {
    card(ui, theme, |ui| {
        egui::Frame::new()
            .inner_margin(Margin {
                left: 18,
                right: 16,
                top: 12,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.label(semibold(title, theme.text_size));
            });
        rows(ui);
    });
}

/// The rows of a [`facts_card`]: a rule above each, the caption in a column.
struct Rows<'u, 't> {
    ui: &'u mut Ui,
    theme: &'t Theme,
}

impl<'u, 't> Rows<'u, 't> {
    fn new(ui: &'u mut Ui, theme: &'t Theme) -> Self {
        Rows { ui, theme }
    }

    fn row(&mut self, caption: &str, value: impl FnOnce(&mut Ui)) {
        let theme = self.theme;
        rule(self.ui, theme);
        egui::Frame::new()
            .inner_margin(Margin {
                left: 18,
                right: 16,
                top: 8,
                bottom: 8,
            })
            .show(self.ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(CAPTION, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(CAPTION);
                            ui.label(muted(theme, caption));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 18.0),
                        Layout::left_to_right(Align::Center),
                        value,
                    );
                });
            });
    }

    fn text(&mut self, caption: &str, value: &str, mono: bool) {
        let size = self.theme.text_size - 0.5;
        let font = if mono {
            egui::FontId::monospace(size - 0.5)
        } else {
            egui::FontId::proportional(size)
        };
        self.row(caption, |ui| {
            let full = ui
                .painter()
                .layout_no_wrap(value.to_owned(), font.clone(), Color32::PLACEHOLDER)
                .size()
                .x;
            let cut = full > ui.available_width();
            // Cut to the card's width; the whole value on hover.
            let response = ui.add(
                egui::Label::new(RichText::new(value).font(font))
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
            if cut {
                response.tip(value);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_info::Raw;

    fn build() -> Build {
        Build::from_raw(Raw {
            version: "0.6.0",
            sha: "e07eeac",
            tag: "v0.6.0",
            ahead: "276",
            dirty: "1",
            ci_tag: "",
            packaged: "",
            target: "x86_64-unknown-linux-gnu",
            profile: "release",
            rustc: "1.97.1",
            built_at: "1796734800",
            egui: "0.37.0",
            bevel: "0.1.2",
        })
    }

    fn local() -> LocalData {
        LocalData {
            settings_dir: Some("~/.config/gitlab-tracker".into()),
            settings_path: None,
            tracker_db: Some(1_400_000),
            stats_db: Some(8_900_000),
            crash_reports: 0,
            system: "Linux 6.8.0".into(),
            display: Some("Wayland"),
        }
    }

    #[test]
    fn the_details_are_markdown_with_the_version_first_and_the_database_sizes() {
        let build = build();
        let local = local();
        let text = markdown(&Facts {
            build: &build,
            features: &["gui", "stats"],
            renderer: Some("OpenGL 4.6 · Mesa"),
            language: "English",
            local: Some(&local),
        });
        assert!(text.starts_with(
            "**gitlab-tracker 0.6.0-dev** (e07eeac, 276 commits after v0.6.0, modified)\n\n| | |\n|---|---|\n"
        ));
        assert!(text.contains("| Build | release · x86_64-unknown-linux-gnu · rustc 1.97.1 · "));
        assert!(text.contains("| Features | gui, stats |"));
        assert!(text.contains("| System | Linux 6.8.0 · "));
        assert!(text.contains("· Wayland |"));
        assert!(text.contains("| Renderer | OpenGL 4.6 · Mesa |"));
        assert!(text.contains("| Interface | egui 0.37.0 · bevel 0.1.2 · English |"));
        assert!(text.contains(&format!(
            "| tracker.db | schema {} · 1.4 MB |",
            gitlab_tracker_store::state_db::SCHEMA_VERSION
        )));
        #[cfg(feature = "stats")]
        assert!(text.contains(&format!(
            "| stats.db | schema {} · 8.9 MB |",
            gitlab_tracker_stats::db::SCHEMA_VERSION
        )));
        assert!(text.contains("| Settings | ~/.config/gitlab-tracker |"));
        assert!(text.contains("| Crash reports | none |"));
    }

    #[test]
    fn a_pipe_in_a_value_does_not_break_the_table() {
        let build = build();
        let text = markdown(&Facts {
            build: &build,
            features: &[],
            renderer: Some("GPU | driver"),
            language: "English",
            local: None,
        });
        assert!(text.contains("| Renderer | GPU \\| driver |"));
        assert!(text.contains("| Settings | unknown |"));
    }

    #[test]
    fn the_home_folder_is_written_as_a_tilde() {
        let home = Path::new("/home/someone");
        assert_eq!(
            tilde(
                Path::new("/home/someone/.config/gitlab-tracker"),
                Some(home)
            ),
            format!("~{}.config/gitlab-tracker", std::path::MAIN_SEPARATOR)
        );
        assert_eq!(tilde(home, Some(home)), "~");
        assert_eq!(tilde(Path::new("/srv/cfg"), Some(home)), "/srv/cfg");
        assert_eq!(tilde(Path::new("/srv/cfg"), None), "/srv/cfg");
    }

    #[test]
    fn sizes_read_in_decimal_units() {
        assert_eq!(size_en(0), "0 B");
        assert_eq!(size_en(999), "999 B");
        assert_eq!(size_en(1_400), "1.4 kB");
        assert_eq!(size_en(1_400_000), "1.4 MB");
        assert_eq!(size_en(89_000_000), "89 MB");
        assert_eq!(size_en(2_000_000_000), "2.0 GB");
    }

    /// A database's write-ahead log counts in its size; a missing file is none.
    #[test]
    fn the_local_data_counts_the_write_ahead_log_and_the_crash_reports() {
        let dir = std::env::temp_dir().join(format!("gt-about-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tracker.db"), vec![0; 300]).unwrap();
        std::fs::write(dir.join("tracker.db-wal"), vec![0; 200]).unwrap();
        std::fs::write(dir.join("crash-20261208-120000000.txt"), "x").unwrap();
        std::fs::write(dir.join("crash-seen"), "x").unwrap();
        let data = LocalData::read(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(data.tracker_db, Some(500));
        assert_eq!(data.stats_db, None);
        assert_eq!(data.crash_reports, 1);
        assert!(!data.system.is_empty());
    }
}
