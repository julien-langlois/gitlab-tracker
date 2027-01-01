//! Team › Code knowledge: by folder, who knows the code from the MRs merged in
//! the last 90 days (wrote, reviewed or approved one that changed it), as a
//! tree to unfold down to each module, the folders only one person knows
//! first and each parent saying how many it hides; the folder picked in the
//! inspector, with who could learn it and a `CODEOWNERS` line. What is
//! unfolded is kept per project. Never a ranking of people.

use super::*;
use crate::gui::icons::Icon;
use crate::gui::tip::TipExt;
use crate::gui::widgets::spinner;
use crate::owners::{Area, Knowledge, Spread};

/// What the view works from, or why it cannot yet.
pub(in crate::gui) enum Read {
    Loading,
    Ready(std::rc::Rc<Knowledge>),
}

/// The analysis, from the merged MRs and `CODEOWNERS` read for reviewer
/// suggestions; kept between frames.
pub(in crate::gui) fn read(g: &mut GuiApp, ctx: &egui::Context) -> Read {
    // `CODEOWNERS` as on the branch at the end of the flow, as GitLab reads it
    // for the MRs into it.
    let branch = g
        .app
        .branch_flow()
        .in_order()
        .last()
        .map(|b| b.name.clone())
        .or_else(|| g.app.mrs.first().map(|m| m.target_branch.clone()))
        .unwrap_or_default();
    let declared = match g.details.declared(&g.app, &branch, ctx) {
        None => return Read::Loading,
        Some(Ok(declared)) => declared.clone(),
        Some(Err(_)) => crate::owners::Declared::Absent,
    };
    let Some(history) = g.details.owner_history(&g.app, ctx) else {
        return Read::Loading;
    };
    let open: Vec<(String, Vec<String>)> = g
        .app
        .mrs
        .iter()
        .filter(|m| m.state == GitlabMrState::Opened)
        .filter_map(|m| {
            let stats = m.diff_stats.as_ref()?;
            Some((
                m.id.clone(),
                stats.files.iter().map(|f| f.path.clone()).collect(),
            ))
        })
        .collect();
    let key = (
        history.merges.len(),
        history.read_at.clone(),
        matches!(declared, crate::owners::Declared::Found(_)),
    );
    let knowledge = g.memo.knowledge.get(&g.app.project_id, key, || {
        crate::owners::knowledge(&crate::owners::KnowledgeInput {
            history,
            declared: &declared,
            open: &open,
            is_bot: &gitlab_tracker_gitlab::is_bot,
        })
    });
    Read::Ready(knowledge)
}

pub(super) fn spread_label(spread: Spread) -> &'static str {
    match spread {
        Spread::One => tl("One person"),
        Spread::Two => tl("Two people"),
        Spread::Shared => tl("Shared"),
    }
}

pub(super) fn spread_tone(spread: Spread, theme: &Theme) -> Tone {
    match spread {
        Spread::One => theme.tones.red,
        Spread::Two => theme.tones.amber,
        Spread::Shared => theme.tones.green,
    }
}

fn folder_text(area: &Area) -> String {
    if area.folder.is_empty() {
        tl("(root files)").to_string()
    } else {
        area.folder.clone()
    }
}

/// Its name in the tree: under its parent, the part below it.
fn tree_text(area: &Area) -> String {
    if area.folder.is_empty() {
        tl("(root files)").to_string()
    } else {
        area.name().to_string()
    }
}

/// The preferences' copy of what is unfolded.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SavedUnfolded {
    /// The project's id.
    pub project: String,
    pub folders: Vec<String>,
}

pub fn saved(state: &State) -> Vec<SavedUnfolded> {
    let mut out: Vec<SavedUnfolded> = state
        .unfolded
        .iter()
        .filter(|(_, f)| !f.is_empty())
        .map(|(project, folders)| SavedUnfolded {
            project: project.clone(),
            folders: folders.iter().cloned().collect(),
        })
        .collect();
    out.sort_by(|a, b| a.project.cmp(&b.project));
    out
}

pub fn load(state: &mut State, saved: &[SavedUnfolded]) {
    state.unfolded = saved
        .iter()
        .map(|s| (s.project.clone(), s.folders.iter().cloned().collect()))
        .collect();
}

/// Keeps what is unfolded now: a tiny local save.
pub(super) fn save(g: &GuiApp) {
    if !g.demo {
        crate::gui::prefs::save(&crate::gui::prefs::current(g));
    }
}

/// The demo opens on its carriers unfolded: shared at the top, each carrier
/// kept by one person inside.
pub fn seed_demo(state: &mut State, project: &str) {
    state.unfolded.insert(
        project.to_string(),
        ["src/".to_string(), "src/carriers/".to_string()].into(),
    );
    state.area = Some("src/carriers/".to_string());
}

/// A row of the tree: a folder and whether it is unfolded.
struct Row<'a> {
    area: &'a Area,
    open: bool,
}

/// The rows shown: the top folders and, under each unfolded one, its
/// children. Where to dig: only the folders at risk, those hiding some
/// unfolded down to them.
fn rows<'a>(
    knowledge: &'a Knowledge,
    unfolded: Option<&std::collections::BTreeSet<String>>,
    at_risk: bool,
) -> Vec<Row<'a>> {
    fn visit<'a>(
        knowledge: &'a Knowledge,
        folder: &str,
        unfolded: Option<&std::collections::BTreeSet<String>>,
        at_risk: bool,
        out: &mut Vec<Row<'a>>,
    ) {
        let Some(area) = knowledge.get(folder) else {
            return;
        };
        if at_risk && !area.at_risk() {
            return;
        }
        let open = if at_risk {
            // Down to the folders few people know; those open when unfolded.
            (area.spread == Spread::Shared && area.below_one + area.below_two > 0)
                || unfolded.is_some_and(|u| u.contains(folder))
        } else {
            unfolded.is_some_and(|u| u.contains(folder))
        } && !area.children.is_empty();
        out.push(Row { area, open });
        if open {
            for child in &area.children {
                visit(knowledge, child, unfolded, at_risk, out);
            }
        }
    }
    let mut out = Vec::new();
    for folder in &knowledge.top {
        visit(knowledge, folder, unfolded, at_risk, &mut out);
    }
    out
}

/// The area picked: the one clicked, else the first shown.
pub(super) fn picked<'a>(knowledge: &'a Knowledge, g: &GuiApp) -> Option<&'a Area> {
    g.team
        .area
        .as_deref()
        .and_then(|f| knowledge.get(f))
        .or_else(|| {
            rows(
                knowledge,
                g.team.unfolded.get(&g.app.project_id),
                g.team.at_risk,
            )
            .first()
            .map(|r| r.area)
        })
}

const FOLDER_W: f32 = 0.34;
const MRS_W: f32 = 56.0;
const RISK_W: f32 = 170.0;
/// Each level of the tree, its indent.
const INDENT: f32 = 18.0;
const OWNERS_W: f32 = 140.0;

pub(super) fn main(g: &mut GuiApp, ui: &mut Ui, read: &Read) {
    let theme = g.theme;
    let days = crate::owners::HISTORY_DAYS.to_string();
    board::heading(
        ui,
        &theme,
        tl("Code knowledge"),
        &tf(
            "Who knows each folder, from the MRs merged in the last {days} days",
            &[("days", &days)],
        ),
        |_| {},
    );
    ui.add_space(14.0);
    let knowledge = match read {
        Read::Loading => {
            board::card(ui, &theme, "", "", 0.0, |ui| {
                ui.horizontal(|ui| {
                    spinner(ui, 12.0, theme.palette.accent);
                    ui.label(muted(&theme, tl("Reading CODEOWNERS and the merged MRs…")));
                });
            });
            return;
        }
        Read::Ready(k) => k.clone(),
    };
    let unfolded = g.team.unfolded.get(&g.app.project_id).cloned();
    let list = rows(&knowledge, unfolded.as_ref(), g.team.at_risk);
    let current = picked(&knowledge, g).map(|a| a.folder.clone());
    let mut pick = None;
    let mut toggle = None;
    board::card(
        ui,
        &theme,
        tl("Folders few people know"),
        tl("Knowing one: having written, reviewed or approved an MR that changed it"),
        0.0,
        |ui| {
            if knowledge.areas.is_empty() {
                board::empty(
                    ui,
                    &theme,
                    &tf(
                        "No folder was changed by {n} merged MRs or more in the period.",
                        &[("n", &crate::owners::MIN_MRS.to_string())],
                    ),
                );
                return;
            }
            let counts = [
                (Spread::One, knowledge.count(Spread::One)),
                (Spread::Two, knowledge.count(Spread::Two)),
                (Spread::Shared, knowledge.count(Spread::Shared)),
            ];
            let parts: Vec<(f32, Color32)> = counts
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|(s, n)| (*n as f32, spread_tone(*s, &theme).fg))
                .collect();
            board::stacked_bar(ui, &theme, &parts, 8.0, 3.0);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for (spread, n) in counts {
                    super::super::widgets::dot_label(
                        ui,
                        &theme,
                        spread_tone(spread, &theme).fg,
                        format!("{} · {n}", spread_label(spread)),
                    );
                }
            });
            ui.add_space(8.0);
            period_note(ui, &theme);
            ui.add_space(10.0);
            header_row(ui, &theme);
            if list.is_empty() {
                board::empty(
                    ui,
                    &theme,
                    tl("Every folder is known by three people or more."),
                );
            }
            for row in &list {
                let (clicked, toggled) = area_row(
                    ui,
                    &theme,
                    row,
                    current.as_deref() == Some(row.area.folder.as_str()),
                );
                if clicked {
                    pick = Some(row.area.folder.clone());
                }
                if toggled {
                    toggle = Some((row.area.folder.clone(), row.open));
                }
            }
            ui.add_space(6.0);
            ui.label(
                muted(
                    &theme,
                    tl("By folder, never a ranking of people. Bots are left out; a top folder needs three merged MRs to show, a folder inside it two."),
                )
                .size(theme.text_size - 1.5),
            );
        },
    );
    if let Some(folder) = pick {
        g.team.area = Some(folder);
    }
    if let Some((folder, open)) = toggle {
        let set = g.team.unfolded.entry(g.app.project_id.clone()).or_default();
        if open {
            // Folding a folder folds what is under it too.
            set.retain(|f| !f.starts_with(folder.as_str()));
        } else {
            set.insert(folder);
        }
        save(g);
    }
}

/// What the period leaves out: said once, calmly, above the folders.
fn period_note(ui: &mut Ui, theme: &Theme) {
    let days = crate::owners::HISTORY_DAYS.to_string();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (icon, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        crate::gui::icons::paint(ui.painter(), icon, Icon::Info, theme.palette.text_muted);
        ui.add(
            egui::Label::new(
                muted(
                    theme,
                    tf(
                        "Only the MRs merged in the last {days} days are read: a folder changed less often does not show, and someone who knew it before is not counted.",
                        &[("days", &days)],
                    ),
                )
                .size(theme.text_size - 1.5),
            )
            .wrap(),
        );
    });
}

/// The columns' positions in a row's rectangle: folder, MRs, people, owners, risk.
fn columns(rect: Rect) -> [Rect; 5] {
    let w = rect.width();
    let folder_w = (w * FOLDER_W).max(140.0);
    let people_w = (w - folder_w - MRS_W - OWNERS_W - RISK_W - 32.0).max(80.0);
    let mut x = rect.left();
    let mut take = |width: f32| {
        let r = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(width, rect.height()));
        x += width + 8.0;
        r
    };
    [
        take(folder_w),
        take(MRS_W),
        take(people_w),
        take(OWNERS_W),
        take(RISK_W),
    ]
}

fn header_row(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let cols = columns(rect.shrink2(Vec2::new(8.0, 0.0)));
    let font = fonts::medium(theme.text_size - 2.5);
    for (col, text) in cols.iter().zip([
        tl("Folder"),
        tl("MRs"),
        tl("Who knows it"),
        "CODEOWNERS",
        tl("Spread"),
    ]) {
        board::paint_text(
            ui,
            egui::pos2(col.left(), col.center().y),
            Align2::LEFT_CENTER,
            &text.to_uppercase(),
            font.clone(),
            theme.palette.text_muted,
            col.width(),
        );
    }
}

/// A folder's row: whether it was clicked, and whether it asks to fold or
/// unfold (its chevron, a double click).
fn area_row(ui: &mut Ui, theme: &Theme, row: &Row, selected: bool) -> (bool, bool) {
    let p = &theme.palette;
    let area = row.area;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let inner = rect.shrink2(Vec2::new(8.0, 0.0));
    let cols = columns(inner);
    let indent = area.depth as f32 * INDENT;
    let chevron = Rect::from_center_size(
        egui::pos2(cols[0].left() + indent + 7.0, rect.center().y),
        Vec2::splat(18.0),
    );
    let folds = !area.children.is_empty();
    let chevron_response = folds.then(|| {
        let r = ui.interact(chevron, response.id.with("fold"), Sense::click());
        let name = if row.open {
            tf("Fold {folder}", &[("folder", &folder_text(area))])
        } else {
            tf("Unfold {folder}", &[("folder", &folder_text(area))])
        };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            p.selection
        } else if response.hovered() {
            p.raised
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme.radii.medium), fill);
        let y = rect.center().y;
        if folds {
            let hot = chevron_response.as_ref().is_some_and(|r| r.hovered());
            let color = if hot { p.text } else { p.text_muted };
            let c = chevron.center();
            let points = if row.open {
                vec![
                    egui::pos2(c.x - 4.0, c.y - 2.0),
                    egui::pos2(c.x + 4.0, c.y - 2.0),
                    egui::pos2(c.x, c.y + 3.0),
                ]
            } else {
                vec![
                    egui::pos2(c.x - 2.0, c.y - 4.0),
                    egui::pos2(c.x + 3.0, c.y),
                    egui::pos2(c.x - 2.0, c.y + 4.0),
                ]
            };
            ui.painter().add(egui::Shape::convex_polygon(
                points,
                color,
                egui::Stroke::NONE,
            ));
        }
        let text_left = cols[0].left() + indent + 18.0;
        board::paint_text(
            ui,
            egui::pos2(text_left, y),
            Align2::LEFT_CENTER,
            &tree_text(area),
            FontId::monospace(theme.text_size - 1.5),
            p.text,
            (cols[0].right() - text_left).max(20.0),
        );
        board::paint_text(
            ui,
            egui::pos2(cols[1].left(), y),
            Align2::LEFT_CENTER,
            &area.mrs.to_string(),
            fonts::medium(theme.text_size - 1.0),
            p.text_secondary,
            cols[1].width(),
        );
        let people = match area.knowers.len() {
            0..=2 => area
                .knowers
                .iter()
                .map(|k| k.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            n => tn(n as u64, "{n} person", "{n} people"),
        };
        board::paint_text(
            ui,
            egui::pos2(cols[2].left(), y),
            Align2::LEFT_CENTER,
            &people,
            fonts::medium(theme.text_size - 1.0),
            p.text,
            cols[2].width(),
        );
        let owners = if area.declared.is_empty() {
            board::dash().to_string()
        } else {
            area.declared.join(" ")
        };
        board::paint_text(
            ui,
            egui::pos2(cols[3].left(), y),
            Align2::LEFT_CENTER,
            &owners,
            fonts::medium(theme.text_size - 1.5),
            p.text_muted,
            cols[3].width(),
        );
        let mut chips = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cols[4])
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        chips.spacing_mut().item_spacing.x = 4.0;
        chips.add(bevel_widgets::kit::Badge::new(
            spread_label(area.spread),
            spread_tone(area.spread, theme),
        ));
        for (n, tone) in [
            (area.below_one, theme.tones.red),
            (area.below_two, theme.tones.amber),
        ] {
            if n > 0 {
                chips.add(bevel_widgets::kit::Badge::new(&format!("+{n}"), tone));
            }
        }
    }
    let mut name = format!("{} · {}", folder_text(area), spread_label(area.spread));
    if area.below_one + area.below_two > 0 {
        name.push_str(" · ");
        name.push_str(&hidden_text(area));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
    super::super::widgets::focus_ring(ui, theme, &response, theme.radii.medium);
    let mut tip = Tip::new().text(tf(
        "{folder}: who knows it",
        &[("folder", &folder_text(area))],
    ));
    if area.below_one + area.below_two > 0 {
        tip = tip.text(hidden_text(area));
    }
    if folds {
        tip = tip.hint(tl("Double click or the arrow: fold / unfold"));
    }
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .rich(tip);
    let toggled =
        folds && (response.double_clicked() || chevron_response.is_some_and(|r| r.clicked()));
    (response.clicked() && !toggled, toggled)
}

/// "3 folders inside only one person knows · 1 two people".
fn hidden_text(area: &Area) -> String {
    let mut parts = Vec::new();
    if area.below_one > 0 {
        parts.push(tn(
            area.below_one as u64,
            "{n} folder inside only one person knows",
            "{n} folders inside only one person knows",
        ));
    }
    if area.below_two > 0 {
        parts.push(tn(
            area.below_two as u64,
            "{n} folder inside only two people know",
            "{n} folders inside only two people know",
        ));
    }
    parts.join(" · ")
}

/// What one says of a folder's spread.
fn story(area: &Area) -> String {
    let days = crate::owners::HISTORY_DAYS.to_string();
    match area.knowers.as_slice() {
        [only] => tf(
            "Only {name} wrote, reviewed or approved its {n} MRs merged in the last {days} days.",
            &[
                ("name", &only.name),
                ("n", &area.mrs.to_string()),
                ("days", &days),
            ],
        ),
        [a, b] => tf(
            "Two people know it: {a} and {b}.",
            &[("a", &a.name), ("b", &b.name)],
        ),
        all => tf(
            "{n} people know it: its reviews can go round.",
            &[("n", &all.len().to_string())],
        ),
    }
}

pub(super) fn inspector(g: &mut GuiApp, ui: &mut Ui, read: &Read) {
    let theme = g.theme;
    let Read::Ready(knowledge) = read else {
        board::inspector_empty(ui, &theme, tl("Reading CODEOWNERS and the merged MRs…"));
        return;
    };
    let Some(area) = picked(knowledge, g) else {
        board::inspector_empty(ui, &theme, tl("Pick a folder to see who knows it."));
        return;
    };
    let mut open_mr = None;
    let mut copy = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.add(
                egui::Label::new(
                    RichText::new(folder_text(area)).font(FontId::monospace(theme.text_size + 1.0)),
                )
                .wrap(),
            );
            board::chip(ui, &theme, spread_label(area.spread), spread_tone(area.spread, &theme));
            ui.add(egui::Label::new(muted(&theme, story(area))).wrap());
            if area.below_one + area.below_two > 0 {
                ui.add(
                    egui::Label::new(
                        RichText::new(tf(
                            "{what}. Unfold it to see them.",
                            &[("what", &hidden_text(area))],
                        ))
                        .color(if area.below_one > 0 {
                            theme.tones.red.fg
                        } else {
                            theme.tones.amber.fg
                        }),
                    )
                    .wrap(),
                );
            }
            // Owners in CODEOWNERS who have not been near it.
            let away: Vec<&str> = area
                .declared
                .iter()
                .map(String::as_str)
                .filter(|o| {
                    crate::owners::owner_login(o)
                        .is_some_and(|l| !area.knowers.iter().any(|k| k.login == l))
                })
                .collect();
            if !away.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(tf(
                            "CODEOWNERS gives it to {owners}, who did not work on it in the period.",
                            &[("owners", &away.join(", "))],
                        ))
                        .color(theme.tones.amber.fg),
                    )
                    .wrap(),
                );
            }
        });
    super::super::widgets::rule(ui, &theme);
    board::section(
        ui,
        &theme,
        tl("Who knows it"),
        &area.knowers.len().to_string(),
        |ui| {
            for k in &area.knowers {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    avatar(ui, &theme, &k.name, 24.0).rich(Tip::new().person(&k.name));
                    ui.add(egui::Label::new(RichText::new(&k.name)).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut parts = Vec::new();
                        if k.authored > 0 {
                            parts.push(tf("wrote {n}", &[("n", &k.authored.to_string())]));
                        }
                        if k.reviewed > 0 {
                            parts.push(tf("reviewed {n}", &[("n", &k.reviewed.to_string())]));
                        }
                        ui.label(muted(&theme, parts.join(" · ")).size(theme.text_size - 1.5));
                    });
                });
            }
        },
    );
    if area.spread != Spread::Shared {
        board::section(ui, &theme, tl("To share what they know"), "", |ui| {
            let names: Vec<&str> = area.helpers.iter().map(|(_, n)| n.as_str()).collect();
            let advice = match names.as_slice() {
                [] => tl("Nobody else has been near it: pair on its next MR.").to_string(),
                [one] => tf(
                    "Ask {names} to review its next MRs: they know the code around it.",
                    &[("names", one)],
                ),
                [a, b, ..] => tf(
                    "Ask {names} to review its next MRs: they know the code around it.",
                    &[("names", &tf("{a} or {b}", &[("a", a), ("b", b)]))],
                ),
            };
            ui.add(egui::Label::new(RichText::new(advice).color(theme.palette.text)).wrap());
            if area.declared.is_empty() {
                let line = crate::owners::codeowners_line(area);
                ui.add_space(4.0);
                ui.label(muted(
                    &theme,
                    tl("No owner in CODEOWNERS; a line to start from:"),
                ));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(super::super::widgets::mono(&line, theme.text_size - 1.5))
                            .truncate()
                            .show_tooltip_when_elided(false),
                    );
                    let style = theme.icon_button();
                    if super::super::widgets::icon_button_tip(
                        ui,
                        tl("Copy the CODEOWNERS line"),
                        Icon::Copy,
                        &style,
                        24.0,
                        Tip::new().text(tl("Copy the CODEOWNERS line")),
                    )
                    .clicked()
                    {
                        copy = Some(line.clone());
                    }
                });
            }
        });
    }
    if !area.open.is_empty() {
        board::section(
            ui,
            &theme,
            tl("Open MRs that change it"),
            &area.open.len().to_string(),
            |ui| {
                for id in &area.open {
                    let title = g
                        .app
                        .mrs
                        .iter()
                        .find(|m| &m.id == id)
                        .map(|m| m.title.clone())
                        .unwrap_or_default();
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(format!("!{id}  {title}"))
                                .color(theme.palette.text_secondary),
                        )
                        .truncate()
                        .show_tooltip_when_elided(false)
                        .sense(Sense::click()),
                    );
                    let r = r
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .rich(Tip::new().mr(id, &title).hint(tl("Open its page")));
                    if r.clicked() {
                        open_mr = Some(id.clone());
                    }
                }
            },
        );
    }
    if let Some(line) = copy {
        ui.ctx().copy_text(line.clone());
        g.app.flash(tf("Copied: {text}", &[("text", &line)]), false);
    }
    if let Some(id) = open_mr {
        g.open_mr(&id);
    }
}
